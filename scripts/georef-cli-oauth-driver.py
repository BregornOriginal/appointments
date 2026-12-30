"""Disposable Keycloak browser-equivalent driver for the focused Quality job."""

import argparse
import base64
import hashlib
import html.parser
import http.cookiejar
import json
import os
import re
import select
import secrets
import socket
import stat
import subprocess
import sys
import time
import urllib.error
import urllib.parse
import urllib.request


PUBLIC = "http://localhost:8180"
ISSUER = PUBLIC + "/realms/bookflow-local"
AUTH = ISSUER + "/protocol/openid-connect/auth"
TOKEN = ISSUER + "/protocol/openid-connect/token"
CERTS = ISSUER + "/protocol/openid-connect/certs"
DISCOVERY = ISSUER + "/.well-known/openid-configuration"
CALLBACK = "http://127.0.0.1:18082/callback"
CLIENT = "bookflow-georef-cli"
SUBJECT = "10000000-0000-4000-8000-000000000002"
LOGIN_PATH = "/realms/bookflow-local/login-actions/authenticate"
MAX_BODY = 256 * 1024
PKCE_MISMATCH = "PKCE verification failed: Code mismatch"


class DriverFailure(Exception):
    pass


DIAGNOSTIC_CATEGORIES = {
    "none", "url_validation", "connection_failure", "request_timeout",
    "unexpected_http_response", "response_size_violation", "invalid_html_form",
    "invalid_form_action", "redirect_validation",
    "callback_parameter_validation", "callback_delivery_failure",
    "producer_lifecycle_failure", "fifo_validation_failure",
    "fifo_framing_failure", "fifo_open_failure", "fifo_io_failure",
    "fifo_timeout",
    "negative_pkce_rejection_failure",
    "unexpected_internal_failure",
}
RUST_PHASES = {
    "test_execution", "configuration", "database_connection",
    "database_identity", "migrations", "identity_fixture",
    "protected_baseline", "internal_discovery", "production_authentication",
    "fifo_handoff", "identity_mapping", "protected_state_comparison",
}
PYTHON_PHASES = {
    "positive_driver", "negative_driver", "login_flow", "authorization_url",
    "authorization_navigation", "navigation_request", "navigation_response",
    "login_form_parse", "login_form", "login_action", "login_request",
    "login_response", "login_submission", "redirect_validation",
    "callback_parameters", "callback_request", "callback_response",
    "callback_delivery", "fifo_validation", "fifo_descriptor",
    "fifo_handoff", "token_request", "token_response", "driver",
}
SCENARIOS = {"setup", "positive", "negative"}
OUTCOMES = {"started", "succeeded", "failed"}
MAX_DIAGNOSTIC_INPUT = 64 * 1024
MAX_DIAGNOSTIC_FILE = 32 * 1024
MAX_DIAGNOSTIC_RECORD = 256
MAX_PUBLISHED_MARKERS = 60
DIAGNOSTIC_SCENARIO = "setup"
DIAGNOSTIC_SEEN = set()
NEGATIVE_DIAGNOSTIC_PHASES = {
    "negative_driver", "login_flow", "authorization_url", "login_action",
    "callback_parameters", "token_request", "token_response", "driver",
}
LEGACY_SUCCESS_MARKERS = {
    "positive": {"callback_200", "login_completed"},
    "negative": {"invalid_verifier_rejected"},
}


def diagnostic(phase, outcome, category="none"):
    if not (
        phase in PYTHON_PHASES and outcome in OUTCOMES
        and category in DIAGNOSTIC_CATEGORIES and DIAGNOSTIC_SCENARIO in SCENARIOS
    ):
        raise DriverFailure("diagnostic_contract_invalid")
    if DIAGNOSTIC_SCENARIO == "negative" and phase not in NEGATIVE_DIAGNOSTIC_PHASES:
        return
    record_key = (DIAGNOSTIC_SCENARIO, phase, outcome, category)
    if category == "none" and record_key in DIAGNOSTIC_SEEN:
        return
    DIAGNOSTIC_SEEN.add(record_key)
    print(
        f"oauth_diag component=python_driver scenario={DIAGNOSTIC_SCENARIO} "
        f"phase={phase} outcome={outcome} category={category}",
        flush=True,
    )


FAILURE_CATEGORIES = {
    "url_validation": {
        "invalid_destination", "keycloak_destination_invalid",
        "keycloak_path_invalid", "client_parameter_invalid",
        "redirect_parameter_invalid", "authorization_navigation_invalid",
        "authorization_url_invalid", "authorization_parameters_invalid",
        "authorization_client_invalid", "authorization_flow_invalid",
        "authorization_redirect_invalid", "authorization_pkce_method_invalid",
        "authorization_challenge_invalid", "authorization_state_invalid",
        "duplicate_query_parameter", "endpoint_query_invalid",
    },
    "request_timeout": {"http_deadline_exceeded", "http_request_timeout"},
    "connection_failure": {"http_connection_failure"},
    "unexpected_http_response": {
        "authorization_page_invalid", "unexpected_authentication_page",
        "login_not_completed",
    },
    "response_size_violation": {"response_too_large"},
    "invalid_html_form": {
        "login_form_ambiguous", "login_form_missing", "login_form_invalid",
        "login_form_parse_invalid",
    },
    "invalid_form_action": {"invalid_form_action", "login_action_invalid"},
    "redirect_validation": {
        "redirect_location_missing", "redirect_limit_exceeded",
        "redirect_resolution_invalid", "redirect_target_invalid",
    },
    "callback_parameter_validation": {
        "callback_destination_invalid", "callback_parameters_invalid",
        "callback_response_invalid", "callback_issuer_invalid",
    },
    "callback_delivery_failure": {
        "callback_delivery_failed", "callback_body_invalid",
    },
    "producer_lifecycle_failure": {
        "test_exited_during_login", "test_exited_before_callback",
        "test_exited_before_handoff", "test_exited_during_handoff",
        "producer_inspection_unavailable",
    },
    "fifo_validation_failure": {
        "fifo_directory_invalid", "fifo_metadata_invalid",
        "fifo_descriptor_invalid", "fifo_descriptor_replaced",
        "fifo_path_unavailable", "fifo_path_missing",
    },
    "fifo_framing_failure": {
        "fifo_incomplete_message", "fifo_message_too_large",
        "fifo_framing_invalid",
        "fifo_message_invalid",
    },
    "fifo_open_failure": {"fifo_open_failed"},
    "fifo_io_failure": {"fifo_read_failed", "fifo_select_failed", "fifo_descriptor_unavailable"},
    "fifo_timeout": {"fifo_deadline_exceeded"},
    "negative_pkce_rejection_failure": {
        "pkce_rejection_inconclusive", "negative_code_stale",
        "negative_verifier_invalid",
    },
    "fixture_validation_failure": {
        "fixture_path_missing", "fixture_audience_invalid",
        "fixture_client_invalid", "fixture_credential_invalid",
        "fixture_direct_grant_invalid", "fixture_flow_invalid",
        "fixture_mapper_invalid", "fixture_mapper_target_invalid",
        "fixture_pkce_invalid", "fixture_protocol_invalid",
        "fixture_realm_invalid", "fixture_redirect_invalid",
        "fixture_subject_invalid",
    },
    "topology_validation_failure": {
        "database_alias_invalid", "database_publication_invalid",
        "host_binding_invalid", "keycloak_alias_invalid",
        "network_membership_invalid", "topology_arguments_missing",
        "topology_inspection_failed", "unexpected_publication",
    },
    "provider_readiness_failure": {
        "discovery_invalid", "negative_provider_unhealthy",
        "public_authorization_endpoint_invalid", "public_endpoints_invalid",
        "public_issuer_invalid", "public_jwks_invalid",
        "realm_readiness_failed",
    },
    "artifact_validation_failure": {
        "artifact_path_missing", "test_artifact_ambiguous",
        "test_artifact_invalid",
    },
    "rust_log_validation_failure": {
        "log_path_missing", "rust_diagnostics_missing",
        "rust_output_not_allowlisted", "rust_test_count_invalid",
        "rust_test_outcome_invalid",
    },
    "diagnostic_protocol_failure": {
        "diagnostic_contract_invalid", "diagnostic_input_limit",
        "diagnostic_log_unavailable", "diagnostic_record_too_long",
    },
}
DIAGNOSTIC_CATEGORIES.update(FAILURE_CATEGORIES)
DIAGNOSTIC_RECORD = re.compile(
    r"oauth_diag component=(rust_test|python_driver) scenario=(setup|positive|negative) phase=("
    + "|".join(sorted(RUST_PHASES | PYTHON_PHASES))
    + r") outcome=(started|succeeded|failed) category=("
    + "|".join(sorted(DIAGNOSTIC_CATEGORIES))
    + r")"
)
LOGIN_RESPONSE_CONTENT_TYPES = {"html", "json", "plain_text", "other", "absent", "unknown"}
LOGIN_RESPONSE_PRESENCE = {"present", "absent", "unknown"}
LOGIN_RESPONSE_FORMS = {"kc-otp-login-form", "kc-passwd-update-form"}
LOGIN_RESPONSE_RECORD = re.compile(
    r"oauth_diag component=python_driver scenario=(positive|negative) "
    r"phase=login_response_metadata outcome=observed "
    r"status=([1-5][0-9]{2}) location=(present|absent|unknown) "
    r"content_type=(html|json|plain_text|other|absent|unknown) "
    r"login_form=(present|absent|unknown) "
    r"additional_form=(present|absent|unknown) error=unknown"
)


def failure_category(identifier):
    for category, identifiers in FAILURE_CATEGORIES.items():
        if identifier in identifiers:
            return category
    return "unexpected_internal_failure"


def require(condition, category):
    if not condition:
        raise DriverFailure(category)


def parameters(query):
    try:
        pairs = urllib.parse.parse_qsl(query, keep_blank_values=True, strict_parsing=True)
    except ValueError as error:
        raise DriverFailure("invalid_destination") from error
    names = [key for key, _ in pairs]
    require(len(names) == len(set(names)), "duplicate_query_parameter")
    return dict(pairs)


def destination(url, purpose):
    """Validate every request target and every resolved Location before I/O."""
    try:
        parts = urllib.parse.urlsplit(url)
        port = parts.port
    except ValueError as exc:
        raise DriverFailure("invalid_destination") from exc
    require(parts.scheme == "http" and not parts.fragment, "invalid_destination")
    require(parts.username is None and parts.password is None, "invalid_destination")
    require("%" not in parts.path and "//" not in parts.path, "invalid_destination")
    if purpose == "callback":
        require(parts.netloc == "127.0.0.1:18082" and port == 18082, "callback_destination_invalid")
        require(parts.path == "/callback", "callback_destination_invalid")
    else:
        require(parts.netloc == "localhost:8180" and port == 8180, "keycloak_destination_invalid")
        allowed = {
            "authorization": {urllib.parse.urlsplit(AUTH).path},
            "navigation": {urllib.parse.urlsplit(AUTH).path, LOGIN_PATH},
            "login": {LOGIN_PATH},
            "token": {urllib.parse.urlsplit(TOKEN).path},
            "discovery": {urllib.parse.urlsplit(DISCOVERY).path},
            "certs": {urllib.parse.urlsplit(CERTS).path},
        }
        require(parts.path in allowed[purpose], "keycloak_path_invalid")
    values = parameters(parts.query) if parts.query else {}
    if purpose in {"authorization", "navigation", "login"}:
        if "client_id" in values:
            require(values["client_id"] == CLIENT, "client_parameter_invalid")
        if "redirect_uri" in values:
            require(values["redirect_uri"] == CALLBACK, "redirect_parameter_invalid")
        if parts.path == urllib.parse.urlsplit(AUTH).path:
            require(values.get("client_id") == CLIENT and values.get("redirect_uri") == CALLBACK, "authorization_navigation_invalid")
            require(values.get("response_type") == "code" and values.get("code_challenge_method") == "S256", "authorization_navigation_invalid")
            require(values.get("state") and values.get("code_challenge"), "authorization_navigation_invalid")
        if purpose == "login":
            require(values.get("session_code") and values.get("execution"), "login_action_invalid")
    if purpose in {"token", "discovery", "certs"}:
        require(not values, "endpoint_query_invalid")
    return parts, values


def authorization_url(url):
    parts, values = destination(url, "authorization")
    require(parts.geturl() == url, "authorization_url_invalid")
    require(set(values) == {
        "client_id", "response_type", "scope", "redirect_uri", "state",
        "code_challenge", "code_challenge_method"
    }, "authorization_parameters_invalid")
    require(values["client_id"] == CLIENT, "authorization_client_invalid")
    require(values["response_type"] == "code" and values["scope"] == "openid", "authorization_flow_invalid")
    require(values["redirect_uri"] == CALLBACK, "authorization_redirect_invalid")
    require(values["code_challenge_method"] == "S256", "authorization_pkce_method_invalid")
    require(re.fullmatch(r"[A-Za-z0-9_-]{43}", values["code_challenge"]), "authorization_challenge_invalid")
    require(re.fullmatch(r"[A-Za-z0-9._~-]{16,128}", values["state"]), "authorization_state_invalid")
    return values["state"]


class NoRedirect(urllib.request.HTTPRedirectHandler):
    def redirect_request(self, request, fp, code, msg, headers, newurl):
        return None


def opener(cookies=False):
    handlers = [urllib.request.ProxyHandler({}), NoRedirect()]
    if cookies:
        handlers.append(urllib.request.HTTPCookieProcessor(http.cookiejar.CookieJar()))
    return urllib.request.build_opener(*handlers)


def fetch(client, url, purpose, deadline, data=None, response_observer=None):
    destination(url, purpose)
    remaining = deadline - time.monotonic()
    require(remaining > 0, "http_deadline_exceeded")
    request = urllib.request.Request(
        url,
        data=data,
        headers={"Content-Type": "application/x-www-form-urlencoded"} if data is not None else {},
        method="POST" if data is not None else "GET",
    )
    traced = DIAGNOSTIC_SCENARIO in {"positive", "negative"} and purpose in {"navigation", "login", "callback", "token"}
    if traced:
        diagnostic(purpose + "_request", "started")
    try:
        response = client.open(request, timeout=min(5.0, remaining))
    except urllib.error.HTTPError as error:
        response = error
    except urllib.error.URLError as error:
        if isinstance(error.reason, (TimeoutError, socket.timeout)):
            raise DriverFailure("http_request_timeout") from error
        if isinstance(error.reason, OSError):
            raise DriverFailure("http_connection_failure") from error
        raise DriverFailure("http_transport_unclassified") from error
    except (TimeoutError, socket.timeout) as error:
        raise DriverFailure("http_request_timeout") from error
    except OSError as error:
        raise DriverFailure("http_connection_failure") from error
    try:
        with response:
            status = response.code
            location = response.headers.get("Location")
            content_type_present = response.headers.get("Content-Type") is not None
            content_type = response.headers.get_content_type()
            body = response.read(MAX_BODY + 1)
    except (TimeoutError, socket.timeout) as error:
        raise DriverFailure("http_request_timeout") from error
    except OSError as error:
        raise DriverFailure("http_connection_failure") from error
    require(len(body) <= MAX_BODY, "response_too_large")
    if response_observer is not None:
        try:
            response_observer(status, location is not None, content_type_present, content_type, body)
        except Exception:
            # Diagnostics cannot replace the authentication result.
            pass
    if traced:
        diagnostic(purpose + "_response", "succeeded")
    return status, location, content_type, body


class LoginForm(html.parser.HTMLParser):
    def __init__(self):
        super().__init__(convert_charrefs=True)
        self.forms = []
        self.current = None

    def handle_starttag(self, tag, attrs):
        attrs = dict(attrs)
        if tag == "form" and attrs.get("id") == "kc-form-login":
            require(self.current is None, "login_form_ambiguous")
            self.current = {"action": attrs.get("action"), "method": attrs.get("method"), "hidden": {}, "inputs": set()}
        elif tag == "input" and self.current is not None:
            name = attrs.get("name")
            if name:
                require(name not in self.current["inputs"], "login_form_ambiguous")
                self.current["inputs"].add(name)
            if attrs.get("type") == "hidden":
                require(name, "login_form_ambiguous")
                self.current["hidden"][name] = attrs.get("value", "")

    def handle_endtag(self, tag):
        if tag == "form" and self.current is not None:
            self.forms.append(self.current)
            self.current = None


class LoginResponseForms(html.parser.HTMLParser):
    def __init__(self):
        super().__init__(convert_charrefs=True)
        self.identifiers = set()

    def handle_starttag(self, tag, attrs):
        if tag == "form":
            self.identifiers.add(dict(attrs).get("id"))


def login_response_metadata(status, has_location, has_content_type, content_type, body):
    if type(status) is not int or not 100 <= status <= 599:
        return
    kind = "absent" if not has_content_type else {
        "text/html": "html", "application/json": "json", "text/plain": "plain_text",
    }.get(content_type, "other")
    if kind not in LOGIN_RESPONSE_CONTENT_TYPES:
        kind = "unknown"
    login_form = additional_form = "unknown"
    if kind == "html":
        try:
            forms = LoginResponseForms()
            forms.feed(body.decode("utf-8", errors="strict"))
            forms.close()
            login_form = "present" if "kc-form-login" in forms.identifiers else "absent"
            additional_form = "present" if forms.identifiers & LOGIN_RESPONSE_FORMS else "absent"
        except (UnicodeError, ValueError):
            pass
    location = "present" if has_location else "absent"
    if location not in LOGIN_RESPONSE_PRESENCE or login_form not in LOGIN_RESPONSE_PRESENCE or additional_form not in LOGIN_RESPONSE_PRESENCE:
        return
    record = (
        f"oauth_diag component=python_driver scenario={DIAGNOSTIC_SCENARIO} "
        f"phase=login_response_metadata outcome=observed status={status} "
        f"location={location} content_type={kind} login_form={login_form} "
        f"additional_form={additional_form} error=unknown"
    )
    if len(record.encode("utf-8")) <= MAX_DIAGNOSTIC_RECORD and diagnostic_record(record, "python_driver", DIAGNOSTIC_SCENARIO):
        print(record, flush=True)


def fixture(path):
    with open(path, "r", encoding="utf-8") as stream:
        realm = json.load(stream)
    require(realm.get("realm") == "bookflow-local", "fixture_realm_invalid")
    clients = [client for client in realm.get("clients", []) if client.get("clientId") == CLIENT]
    require(len(clients) == 1, "fixture_client_invalid")
    client = clients[0]
    require(client.get("protocol") == "openid-connect", "fixture_protocol_invalid")
    require(client.get("publicClient") is True and client.get("standardFlowEnabled") is True, "fixture_flow_invalid")
    require(client.get("directAccessGrantsEnabled") is False, "fixture_direct_grant_invalid")
    require(client.get("redirectUris") == [CALLBACK] and client.get("webOrigins") == [], "fixture_redirect_invalid")
    require(client.get("attributes", {}).get("pkce.code.challenge.method") == "S256", "fixture_pkce_invalid")
    mapper = client.get("protocolMappers", [])
    require(len(mapper) == 1 and mapper[0].get("protocolMapper") == "oidc-audience-mapper", "fixture_mapper_invalid")
    require(mapper[0].get("name") == "bookflow-api-audience" and mapper[0].get("protocol") == "openid-connect", "fixture_mapper_invalid")
    config = mapper[0].get("config", {})
    require(config.get("included.custom.audience") == "bookflow-api", "fixture_audience_invalid")
    require(config.get("access.token.claim") == "true" and config.get("id.token.claim") == "false", "fixture_mapper_target_invalid")
    users = [user for user in realm.get("users", []) if user.get("id") == SUBJECT]
    require(len(users) == 1 and users[0].get("enabled") is True, "fixture_subject_invalid")
    credentials = [item for item in users[0].get("credentials", []) if item.get("type") == "password"]
    require(len(credentials) == 1 and credentials[0].get("temporary") is False, "fixture_credential_invalid")
    require(isinstance(credentials[0].get("value"), str) and credentials[0]["value"], "fixture_credential_invalid")
    return users[0]["username"], credentials[0]["value"]


def callback_response(url, expected_state):
    diagnostic("callback_parameters", "started")
    _, values = destination(url, "callback")
    require(set(values) <= {"code", "state", "session_state", "iss"}, "callback_parameters_invalid")
    require("error" not in values and values.get("code") and values.get("state") == expected_state, "callback_response_invalid")
    if "iss" in values:
        require(values["iss"] == ISSUER, "callback_issuer_invalid")
    diagnostic("callback_parameters", "succeeded")
    return values["code"]


def login(auth_url, username, password, deadline, deliver, producer=None):
    diagnostic("login_flow", "started")
    expected_state = authorization_url(auth_url)
    diagnostic("authorization_url", "succeeded")
    browser = opener(cookies=True)
    url = auth_url
    submitted = False
    first_request = True
    for _ in range(8):
        if producer is not None:
            require(producer_running(producer), "test_exited_during_login")
        if first_request:
            diagnostic("authorization_navigation", "started")
        status, location, content_type, body = fetch(browser, url, "navigation", deadline)
        if first_request:
            diagnostic("authorization_navigation", "succeeded")
            first_request = False
        if status in {301, 302, 303}:
            require(location is not None, "redirect_location_missing")
            diagnostic("redirect_validation", "started")
            try:
                url = urllib.parse.urljoin(url, location)
                callback_target = urllib.parse.urlsplit(url).path == "/callback"
            except ValueError as error:
                raise DriverFailure("redirect_resolution_invalid") from error
            if callback_target:
                require(submitted, "login_not_completed")
                code = callback_response(url, expected_state)
                diagnostic("redirect_validation", "succeeded")
                if deliver:
                    diagnostic("callback_delivery", "started")
                    require(producer_running(producer), "test_exited_before_callback")
                    callback_status, callback_location, _, callback_body = fetch(opener(), url, "callback", deadline)
                    require(callback_status == 200 and callback_location is None, "callback_delivery_failed")
                    require(callback_body == b"Authentication received. Return to the CLI.", "callback_body_invalid")
                    print("callback_200", flush=True)
                    diagnostic("callback_delivery", "succeeded")
                diagnostic("login_flow", "succeeded")
                return code
            try:
                destination(url, "navigation")
            except DriverFailure as error:
                raise DriverFailure("redirect_target_invalid") from error
            diagnostic("redirect_validation", "succeeded")
            continue
        require(status == 200 and content_type == "text/html", "authorization_page_invalid")
        require(not submitted, "unexpected_authentication_page")
        diagnostic("login_form_parse", "started")
        parser = LoginForm()
        try:
            parser.feed(body.decode("utf-8", errors="strict"))
        except (UnicodeError, ValueError) as error:
            raise DriverFailure("login_form_parse_invalid") from error
        diagnostic("login_form_parse", "succeeded")
        require(len(parser.forms) == 1, "login_form_missing")
        form = parser.forms[0]
        require((form["method"] or "").lower() == "post" and form["action"], "login_form_invalid")
        require({"username", "password"} <= form["inputs"], "login_form_invalid")
        diagnostic("login_form", "succeeded")
        try:
            action = urllib.parse.urljoin(url, form["action"])
        except ValueError as error:
            raise DriverFailure("invalid_form_action") from error
        try:
            destination(action, "login")
        except DriverFailure as error:
            raise DriverFailure("invalid_form_action") from error
        require(not ({"username", "password"} & set(form["hidden"])), "login_form_ambiguous")
        diagnostic("login_action", "succeeded")
        fields = dict(form["hidden"])
        fields.update(username=username, password=password)
        payload = urllib.parse.urlencode(fields).encode("utf-8")
        submitted = True
        diagnostic("login_submission", "started")
        status, location, _, _ = fetch(
            browser, action, "login", deadline, payload,
            response_observer=login_response_metadata,
        )
        require(status in {302, 303} and location is not None, "login_not_completed")
        diagnostic("login_submission", "succeeded")
        diagnostic("redirect_validation", "started")
        try:
            url = urllib.parse.urljoin(action, location)
            callback_target = urllib.parse.urlsplit(url).path == "/callback"
        except ValueError as error:
            raise DriverFailure("redirect_resolution_invalid") from error
        if callback_target:
            code = callback_response(url, expected_state)
            diagnostic("redirect_validation", "succeeded")
            if deliver:
                diagnostic("callback_delivery", "started")
                require(producer_running(producer), "test_exited_before_callback")
                callback_status, callback_location, _, callback_body = fetch(opener(), url, "callback", deadline)
                require(callback_status == 200 and callback_location is None, "callback_delivery_failed")
                require(callback_body == b"Authentication received. Return to the CLI.", "callback_body_invalid")
                print("callback_200", flush=True)
                diagnostic("callback_delivery", "succeeded")
            diagnostic("login_flow", "succeeded")
            return code
        try:
            destination(url, "navigation")
        except DriverFailure as error:
            raise DriverFailure("redirect_target_invalid") from error
        diagnostic("redirect_validation", "succeeded")
    raise DriverFailure("redirect_limit_exceeded")


def producer_running(name):
    try:
        outcome = subprocess.run(
            ["docker", "inspect", "--format", "{{.State.Running}}", name],
            capture_output=True, text=True, timeout=3, check=False,
        )
    except (OSError, subprocess.TimeoutExpired) as error:
        raise DriverFailure("producer_inspection_unavailable") from error
    if outcome.returncode != 0 or outcome.stdout.strip() not in {"true", "false"}:
        raise DriverFailure("producer_inspection_unavailable")
    return outcome.stdout.strip() == "true"


def fifo_url(path, container, seconds):
    diagnostic("fifo_handoff", "started")
    deadline = time.monotonic() + seconds
    expected_uid = os.getuid()
    directory = os.path.dirname(path)
    try:
        folder = os.stat(directory, follow_symlinks=False)
        item = os.stat(path, follow_symlinks=False)
    except OSError as error:
        raise DriverFailure("fifo_path_unavailable") from error
    require(stat.S_ISDIR(folder.st_mode) and folder.st_uid == expected_uid and stat.S_IMODE(folder.st_mode) == 0o700, "fifo_directory_invalid")
    require(stat.S_ISFIFO(item.st_mode) and item.st_uid == expected_uid and stat.S_IMODE(item.st_mode) == 0o600, "fifo_metadata_invalid")
    diagnostic("fifo_validation", "succeeded")
    while time.monotonic() < deadline:
        require(producer_running(container), "test_exited_before_handoff")
        try:
            fd = os.open(path, os.O_RDONLY | os.O_NONBLOCK | os.O_NOFOLLOW)
        except OSError as error:
            raise DriverFailure("fifo_open_failed") from error
        try:
            try:
                opened = os.fstat(fd)
            except OSError as error:
                raise DriverFailure("fifo_descriptor_unavailable") from error
            require(stat.S_ISFIFO(opened.st_mode) and opened.st_uid == expected_uid and stat.S_IMODE(opened.st_mode) == 0o600, "fifo_descriptor_invalid")
            require((opened.st_dev, opened.st_ino) == (item.st_dev, item.st_ino), "fifo_descriptor_replaced")
            diagnostic("fifo_descriptor", "succeeded")
            message = bytearray()
            while time.monotonic() < deadline:
                require(producer_running(container), "test_exited_during_handoff")
                remaining = deadline - time.monotonic()
                if remaining <= 0:
                    break
                try:
                    ready, _, _ = select.select([fd], [], [], min(0.25, remaining))
                except OSError as error:
                    raise DriverFailure("fifo_select_failed") from error
                if not ready:
                    continue
                try:
                    chunk = os.read(fd, 4097 - len(message))
                except OSError as error:
                    raise DriverFailure("fifo_read_failed") from error
                if not chunk and not message:
                    break  # Producer not open yet; reopen without retaining data.
                require(chunk, "fifo_incomplete_message")
                message.extend(chunk)
                require(len(message) <= 4096, "fifo_message_too_large")
                if b"\n" in message:
                    require(message.count(b"\n") == 1 and message.endswith(b"\n"), "fifo_framing_invalid")
                    try:
                        value = message[:-1].decode("ascii", errors="strict")
                    except UnicodeDecodeError as error:
                        raise DriverFailure("fifo_message_invalid") from error
                    diagnostic("fifo_handoff", "succeeded")
                    return value
        finally:
            try:
                os.close(fd)
            except OSError as error:
                raise DriverFailure("fifo_descriptor_unavailable") from error
        time.sleep(0.05)
    raise DriverFailure("fifo_deadline_exceeded")


def readiness(seconds):
    deadline = time.monotonic() + seconds
    client = opener()
    while time.monotonic() < deadline:
        try:
            status, location, content_type, body = fetch(client, DISCOVERY, "discovery", deadline)
            require(status == 200 and location is None and content_type == "application/json", "discovery_invalid")
            metadata = json.loads(body)
            require(metadata.get("issuer") == ISSUER, "public_issuer_invalid")
            require(metadata.get("authorization_endpoint") == AUTH, "public_authorization_endpoint_invalid")
            require(metadata.get("token_endpoint") == TOKEN and metadata.get("jwks_uri") == CERTS, "public_endpoints_invalid")
            status, location, _, body = fetch(client, CERTS, "certs", deadline)
            require(status == 200 and location is None and json.loads(body).get("keys"), "public_jwks_invalid")
            print("realm_ready", flush=True)
            return
        except (DriverFailure, OSError, ValueError):
            time.sleep(min(0.5, max(0, deadline - time.monotonic())))
    raise DriverFailure("realm_readiness_failed")


def negative(username, password, seconds):
    deadline = time.monotonic() + seconds
    verifier = secrets.token_urlsafe(32)
    wrong = secrets.token_urlsafe(32)
    require(verifier != wrong and len(verifier) == 43 and len(wrong) == 43, "negative_verifier_invalid")
    challenge = base64.urlsafe_b64encode(hashlib.sha256(verifier.encode("ascii")).digest()).rstrip(b"=").decode("ascii")
    state = secrets.token_urlsafe(32)
    query = urllib.parse.urlencode({
        "client_id": CLIENT,
        "response_type": "code",
        "scope": "openid",
        "redirect_uri": CALLBACK,
        "state": state,
        "code_challenge": challenge,
        "code_challenge_method": "S256",
    })
    started = time.monotonic()
    code = login(AUTH + "?" + query, username, password, deadline, deliver=False)
    require(time.monotonic() - started < 30, "negative_code_stale")
    health_status, health_location, _, health_body = fetch(opener(), DISCOVERY, "discovery", deadline)
    require(health_status == 200 and health_location is None, "negative_provider_unhealthy")
    health = json.loads(health_body)
    require(health.get("issuer") == ISSUER and health.get("token_endpoint") == TOKEN, "negative_provider_unhealthy")
    require(time.monotonic() - started < 30, "negative_code_stale")
    # A separate successful production exchange is required by the workflow before this mode.
    payload = urllib.parse.urlencode({
        "grant_type": "authorization_code",
        "client_id": CLIENT,
        "code": code,
        "redirect_uri": CALLBACK,
        "code_verifier": wrong,
    }).encode("ascii")
    status, location, _, body = fetch(opener(), TOKEN, "token", deadline, payload)
    require(status == 400 and location is None, "pkce_rejection_inconclusive")
    result = json.loads(body)
    require(isinstance(result, dict) and result.get("error") == "invalid_grant", "pkce_rejection_inconclusive")
    require(result.get("error_description") == PKCE_MISMATCH, "pkce_rejection_inconclusive")
    require("access_token" not in result and "refresh_token" not in result, "pkce_rejection_inconclusive")
    print("invalid_verifier_rejected", flush=True)


def selected_artifact(path):
    found = []
    with open(path, "r", encoding="utf-8") as stream:
        for line in stream:
            entry = json.loads(line)
            if entry.get("reason") == "compiler-artifact":
                target = entry.get("target", {})
                if target.get("name") == "georef_cli_oauth" and "test" in target.get("kind", []):
                    found.append(entry.get("executable"))
    require(len(found) == 1 and found[0], "test_artifact_ambiguous")
    prefix = "/build-target/"
    require(found[0].startswith(prefix), "test_artifact_invalid")
    relative = found[0][len(prefix):]
    require(re.fullmatch(r"debug/deps/georef_cli_oauth-[a-zA-Z0-9]+", relative), "test_artifact_invalid")
    print(relative)


TEST_PREFIX = "test georef_cli_authenticates_with_real_keycloak ... "
TEST_SUMMARY = re.compile(
    r"test result: ok\. 1 passed; 0 failed; 0 ignored; 0 measured; "
    r"0 filtered out; finished in [0-9]+(?:\.[0-9]+)?s"
)


def diagnostic_record(line, component=None, scenario=None):
    if len(line.encode("utf-8")) > MAX_DIAGNOSTIC_RECORD:
        return None
    metadata = LOGIN_RESPONSE_RECORD.fullmatch(line)
    if metadata is not None:
        actual_scenario = metadata.group(1)
        if component not in (None, "python_driver") or scenario not in (None, actual_scenario):
            return None
        return line
    match = DIAGNOSTIC_RECORD.fullmatch(line)
    if match is None:
        return None
    actual_component, actual_scenario, phase, outcome, category = match.groups()
    if component is not None and actual_component != component:
        return None
    if scenario is not None and actual_scenario != scenario:
        return None
    if actual_component == "rust_test":
        if actual_scenario != "positive" or phase not in RUST_PHASES:
            return None
        if outcome not in {"started", "succeeded"} or category != "none":
            return None
    elif phase not in PYTHON_PHASES or actual_scenario not in SCENARIOS:
        return None
    return line


def rust_marker_from_line(line):
    if line.startswith(TEST_PREFIX):
        line = line[len(TEST_PREFIX):]
    if line.endswith(" ok") and diagnostic_record(line[:-3], "rust_test", "positive"):
        line = line[:-3]
    return diagnostic_record(line, "rust_test", "positive")


def limited_text(path, limit):
    with open(path, "rb") as stream:
        raw = stream.read(limit + 1)
    require(len(raw) <= limit, "diagnostic_input_limit")
    return raw.decode("utf-8", errors="strict")


def check_log(path):
    lines = limited_text(path, MAX_DIAGNOSTIC_INPUT).splitlines()
    running = selected = succeeded = summarized = 0
    markers = set()
    for line in lines:
        require(len(line.encode("utf-8")) <= MAX_DIAGNOSTIC_RECORD, "rust_output_not_allowlisted")
        if not line:
            continue
        if line == "running 1 test":
            running += 1
            continue
        if TEST_SUMMARY.fullmatch(line):
            summarized += 1
            continue
        if line.startswith(TEST_PREFIX):
            selected += 1
            tail = line[len(TEST_PREFIX):]
        else:
            tail = line
        if tail == "ok":
            require(selected == 1 and succeeded == 0, "rust_test_outcome_invalid")
            succeeded += 1
        elif tail.endswith(" ok") and diagnostic_record(tail[:-3], "rust_test", "positive"):
            require(selected == 1 and succeeded == 0, "rust_test_outcome_invalid")
            markers.add(tail[:-3])
            succeeded += 1
        elif tail:
            marker = diagnostic_record(tail, "rust_test", "positive")
            require(marker is not None, "rust_output_not_allowlisted")
            markers.add(marker)
    require(running == 1 and selected == 1, "rust_test_count_invalid")
    require(succeeded == 1 and summarized == 1, "rust_test_outcome_invalid")
    require(
        "oauth_diag component=rust_test scenario=positive phase=test_execution outcome=started category=none" in markers
        and "oauth_diag component=rust_test scenario=positive phase=protected_state_comparison outcome=succeeded category=none" in markers,
        "rust_diagnostics_missing",
    )
    print("rust_test_passed", flush=True)


def extract_diagnostics(positive_log, negative_log, require_positive, require_negative):
    # Fixed markers are short; caps prevent malformed logs from exhausting memory or CI output.
    # Rust stdin: 64 KiB; each protected driver log: 32 KiB; records: 256 B; output: 60.
    records = []
    incomplete = False

    def collect(stream, limit, accept):
        nonlocal incomplete
        remaining = limit
        while remaining:
            try:
                raw = stream.readline(min(MAX_DIAGNOSTIC_RECORD + 1, remaining))
            except OSError:
                incomplete = True
                return
            if not raw:
                return
            remaining -= len(raw)
            if not raw.endswith(b"\n") or len(raw) > MAX_DIAGNOSTIC_RECORD:
                incomplete = True
                if not raw.endswith(b"\n"):
                    while remaining:
                        try:
                            chunk = stream.readline(min(MAX_DIAGNOSTIC_RECORD + 1, remaining))
                        except OSError:
                            incomplete = True
                            return
                        if not chunk:
                            return
                        remaining -= len(chunk)
                        if chunk.endswith(b"\n"):
                            break
                continue
            try:
                line = raw[:-1].removesuffix(b"\r").decode("utf-8", errors="strict")
            except UnicodeError:
                incomplete = True
                continue
            record = accept(line)
            if record is not None:
                records.append(record)
        try:
            if stream.read(1):
                incomplete = True
        except OSError:
            incomplete = True

    collect(sys.stdin.buffer, MAX_DIAGNOSTIC_INPUT, rust_marker_from_line)
    for scenario, path, required in (
        ("positive", positive_log, require_positive),
        ("negative", negative_log, require_negative),
    ):
        if path is None:
            if required:
                incomplete = True
            continue

        def accept_driver(line):
            record = diagnostic_record(line, "python_driver", scenario)
            if record is not None:
                return record
            if line in LEGACY_SUCCESS_MARKERS[scenario]:
                return line
            return None
        try:
            with open(path, "rb") as stream:
                collect(stream, MAX_DIAGNOSTIC_FILE, accept_driver)
        except OSError:
            incomplete = True
        if required:
            if f"oauth_diag component=python_driver scenario={scenario} phase={scenario}_driver outcome=started category=none" not in records:
                incomplete = True
    truncated = len(records) > MAX_PUBLISHED_MARKERS
    published = records[:30] + records[-30:] if truncated else records
    for record in published:
        print(record, flush=True)
    return incomplete, truncated


def topology(keycloak, postgres, test_container, private, edge):
    def selected(name, field):
        result = subprocess.run(
            ["docker", "inspect", "--format", "{{json ." + field + "}}", name],
            capture_output=True, text=True, timeout=5, check=False,
        )
        require(result.returncode == 0, "topology_inspection_failed")
        return json.loads(result.stdout)

    for name, expected in ((keycloak, {private, edge}), (test_container, {private, edge}), (postgres, {private})):
        networks = selected(name, "NetworkSettings.Networks")
        require(set(networks) == expected, "network_membership_invalid")
    require("keycloak" in selected(keycloak, "NetworkSettings.Networks")[private]["Aliases"], "keycloak_alias_invalid")
    require("database" in selected(postgres, "NetworkSettings.Networks")[private]["Aliases"], "database_alias_invalid")
    require(all(value in (None, []) for value in selected(postgres, "NetworkSettings.Ports").values()), "database_publication_invalid")
    for name, key, port in ((keycloak, "8080/tcp", "8180"), (test_container, "18082/tcp", "18082")):
        ports = selected(name, "NetworkSettings.Ports")
        bindings = ports.get(key)
        require(bindings == [{"HostIp": "127.0.0.1", "HostPort": port}], "host_binding_invalid")
        require(all(value in (None, []) for other, value in ports.items() if other != key), "unexpected_publication")
    print("binding_verified", flush=True)


def main():
    global DIAGNOSTIC_SCENARIO
    parser = argparse.ArgumentParser()
    parser.add_argument("mode", choices=("fixture", "ready", "positive", "negative", "artifact", "check-log", "topology", "extract"))
    parser.add_argument("--fixture")
    parser.add_argument("--fifo")
    parser.add_argument("--test-container")
    parser.add_argument("--file")
    parser.add_argument("--positive-log")
    parser.add_argument("--negative-log")
    parser.add_argument("--require-positive", action="store_true")
    parser.add_argument("--require-negative", action="store_true")
    parser.add_argument("--keycloak-container")
    parser.add_argument("--postgres-container")
    parser.add_argument("--private-network")
    parser.add_argument("--edge-network")
    args = parser.parse_args()
    DIAGNOSTIC_SCENARIO = args.mode if args.mode in {"positive", "negative"} else "setup"
    if args.mode == "artifact":
        require(args.file is not None, "artifact_path_missing")
        selected_artifact(args.file)
    elif args.mode == "check-log":
        require(args.file is not None, "log_path_missing")
        check_log(args.file)
    elif args.mode == "ready":
        readiness(120)
    elif args.mode == "topology":
        require(all((args.keycloak_container, args.postgres_container, args.test_container, args.private_network, args.edge_network)), "topology_arguments_missing")
        topology(args.keycloak_container, args.postgres_container, args.test_container, args.private_network, args.edge_network)
    elif args.mode == "extract":
        try:
            incomplete, truncated = extract_diagnostics(
                args.positive_log, args.negative_log,
                args.require_positive, args.require_negative,
            )
            if incomplete:
                sys.exit(2)
            if truncated:
                sys.exit(3)
        except (DriverFailure, OSError, UnicodeError):
            sys.exit(2)
    else:
        require(args.fixture is not None, "fixture_path_missing")
        username, password = fixture(args.fixture)
        if args.mode == "fixture":
            print("client_fixture_verified", flush=True)
        elif args.mode == "positive":
            diagnostic("positive_driver", "started")
            require(args.fifo is not None and args.test_container is not None, "fifo_path_missing")
            url = fifo_url(args.fifo, args.test_container, 30)
            login(url, username, password, time.monotonic() + 120, deliver=True, producer=args.test_container)
            diagnostic("positive_driver", "succeeded")
            print("login_completed", flush=True)
        else:
            diagnostic("negative_driver", "started")
            negative(username, password, 60)
            diagnostic("negative_driver", "succeeded")


if __name__ == "__main__":
    try:
        main()
    except DriverFailure as error:
        category = failure_category(str(error))
        diagnostic("driver", "failed", category)
        print("driver_failed=" + category, file=sys.stderr)
        sys.exit(1)
    except Exception:
        diagnostic("driver", "failed", "unexpected_internal_failure")
        print("driver_failed=unexpected_internal_failure", file=sys.stderr)
        sys.exit(1)
