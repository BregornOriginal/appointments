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


def require(condition, category):
    if not condition:
        raise DriverFailure(category)


def parameters(query):
    pairs = urllib.parse.parse_qsl(query, keep_blank_values=True, strict_parsing=True)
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


def fetch(client, url, purpose, deadline, data=None):
    destination(url, purpose)
    remaining = deadline - time.monotonic()
    require(remaining > 0, "http_deadline_exceeded")
    request = urllib.request.Request(
        url,
        data=data,
        headers={"Content-Type": "application/x-www-form-urlencoded"} if data is not None else {},
        method="POST" if data is not None else "GET",
    )
    try:
        response = client.open(request, timeout=min(5.0, remaining))
    except urllib.error.HTTPError as error:
        response = error
    with response:
        status = response.code
        location = response.headers.get("Location")
        content_type = response.headers.get_content_type()
        body = response.read(MAX_BODY + 1)
    require(len(body) <= MAX_BODY, "response_too_large")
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
    _, values = destination(url, "callback")
    require(set(values) <= {"code", "state", "session_state", "iss"}, "callback_parameters_invalid")
    require("error" not in values and values.get("code") and values.get("state") == expected_state, "callback_response_invalid")
    if "iss" in values:
        require(values["iss"] == ISSUER, "callback_issuer_invalid")
    return values["code"]


def login(auth_url, username, password, deadline, deliver, producer=None):
    expected_state = authorization_url(auth_url)
    browser = opener(cookies=True)
    url = auth_url
    submitted = False
    for _ in range(8):
        if producer is not None:
            require(producer_running(producer), "test_exited_during_login")
        status, location, content_type, body = fetch(browser, url, "navigation", deadline)
        if status in {301, 302, 303}:
            require(location is not None, "redirect_location_missing")
            url = urllib.parse.urljoin(url, location)
            if urllib.parse.urlsplit(url).path == "/callback":
                require(submitted, "login_not_completed")
                code = callback_response(url, expected_state)
                if deliver:
                    require(producer_running(producer), "test_exited_before_callback")
                    callback_status, callback_location, _, callback_body = fetch(opener(), url, "callback", deadline)
                    require(callback_status == 200 and callback_location is None, "callback_delivery_failed")
                    require(callback_body == b"Authentication received. Return to the CLI.", "callback_body_invalid")
                    print("callback_200", flush=True)
                return code
            destination(url, "navigation")
            continue
        require(status == 200 and content_type == "text/html", "authorization_page_invalid")
        require(not submitted, "unexpected_authentication_page")
        parser = LoginForm()
        parser.feed(body.decode("utf-8", errors="strict"))
        require(len(parser.forms) == 1, "login_form_missing")
        form = parser.forms[0]
        require(form["method"].lower() == "post" and form["action"], "login_form_invalid")
        require({"username", "password"} <= form["inputs"], "login_form_invalid")
        action = urllib.parse.urljoin(url, form["action"])
        destination(action, "login")
        require(not ({"username", "password"} & set(form["hidden"])), "login_form_ambiguous")
        fields = dict(form["hidden"])
        fields.update(username=username, password=password)
        payload = urllib.parse.urlencode(fields).encode("utf-8")
        submitted = True
        status, location, _, _ = fetch(browser, action, "login", deadline, payload)
        require(status in {302, 303} and location is not None, "login_not_completed")
        url = urllib.parse.urljoin(action, location)
        if urllib.parse.urlsplit(url).path == "/callback":
            code = callback_response(url, expected_state)
            if deliver:
                require(producer_running(producer), "test_exited_before_callback")
                callback_status, callback_location, _, callback_body = fetch(opener(), url, "callback", deadline)
                require(callback_status == 200 and callback_location is None, "callback_delivery_failed")
                require(callback_body == b"Authentication received. Return to the CLI.", "callback_body_invalid")
                print("callback_200", flush=True)
            return code
        destination(url, "navigation")
    raise DriverFailure("redirect_limit_exceeded")


def producer_running(name):
    outcome = subprocess.run(
        ["docker", "inspect", "--format", "{{.State.Running}}", name],
        capture_output=True, text=True, timeout=3, check=False,
    )
    return outcome.returncode == 0 and outcome.stdout.strip() == "true"


def fifo_url(path, container, seconds):
    deadline = time.monotonic() + seconds
    expected_uid = os.getuid()
    directory = os.path.dirname(path)
    folder = os.stat(directory, follow_symlinks=False)
    item = os.stat(path, follow_symlinks=False)
    require(stat.S_ISDIR(folder.st_mode) and folder.st_uid == expected_uid and stat.S_IMODE(folder.st_mode) == 0o700, "fifo_directory_invalid")
    require(stat.S_ISFIFO(item.st_mode) and item.st_uid == expected_uid and stat.S_IMODE(item.st_mode) == 0o600, "fifo_metadata_invalid")
    while time.monotonic() < deadline:
        require(producer_running(container), "test_exited_before_handoff")
        fd = os.open(path, os.O_RDONLY | os.O_NONBLOCK | os.O_NOFOLLOW)
        try:
            opened = os.fstat(fd)
            require(stat.S_ISFIFO(opened.st_mode) and opened.st_uid == expected_uid and stat.S_IMODE(opened.st_mode) == 0o600, "fifo_descriptor_invalid")
            require((opened.st_dev, opened.st_ino) == (item.st_dev, item.st_ino), "fifo_descriptor_replaced")
            message = bytearray()
            while time.monotonic() < deadline:
                require(producer_running(container), "test_exited_during_handoff")
                remaining = deadline - time.monotonic()
                if remaining <= 0:
                    break
                ready, _, _ = select.select([fd], [], [], min(0.25, remaining))
                if not ready:
                    continue
                chunk = os.read(fd, 4097 - len(message))
                if not chunk and not message:
                    break  # Producer not open yet; reopen without retaining data.
                require(chunk, "fifo_incomplete_message")
                message.extend(chunk)
                require(len(message) <= 4096, "fifo_message_too_large")
                if b"\n" in message:
                    require(message.count(b"\n") == 1 and message.endswith(b"\n"), "fifo_framing_invalid")
                    return message[:-1].decode("ascii", errors="strict")
        finally:
            os.close(fd)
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
    prefix = "/workspace/target/"
    require(found[0].startswith(prefix), "test_artifact_invalid")
    relative = found[0][len(prefix):]
    require(re.fullmatch(r"debug/deps/georef_cli_oauth-[a-zA-Z0-9]+", relative), "test_artifact_invalid")
    print(relative)


def check_log(path):
    with open(path, "r", encoding="utf-8") as stream:
        lines = [line.strip() for line in stream]
    allowed = {"", "running 1 test", "test georef_cli_authenticates_with_real_keycloak ... ok"}
    summary = re.compile(r"test result: ok\. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in [0-9.]+s")
    require(all(line in allowed or summary.fullmatch(line) for line in lines), "rust_output_not_allowlisted")
    require(lines.count("running 1 test") == 1, "rust_test_count_invalid")
    require(lines.count("test georef_cli_authenticates_with_real_keycloak ... ok") == 1, "rust_test_outcome_invalid")
    require(sum(bool(summary.fullmatch(line)) for line in lines) == 1, "rust_test_summary_invalid")
    print("rust_test_passed", flush=True)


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
    parser = argparse.ArgumentParser()
    parser.add_argument("mode", choices=("fixture", "ready", "positive", "negative", "artifact", "check-log", "topology"))
    parser.add_argument("--fixture")
    parser.add_argument("--fifo")
    parser.add_argument("--test-container")
    parser.add_argument("--file")
    parser.add_argument("--keycloak-container")
    parser.add_argument("--postgres-container")
    parser.add_argument("--private-network")
    parser.add_argument("--edge-network")
    args = parser.parse_args()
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
    else:
        require(args.fixture is not None, "fixture_path_missing")
        username, password = fixture(args.fixture)
        if args.mode == "fixture":
            print("client_fixture_verified", flush=True)
        elif args.mode == "positive":
            require(args.fifo is not None and args.test_container is not None, "fifo_path_missing")
            url = fifo_url(args.fifo, args.test_container, 30)
            login(url, username, password, time.monotonic() + 120, deliver=True, producer=args.test_container)
            print("login_completed", flush=True)
        else:
            negative(username, password, 60)


if __name__ == "__main__":
    try:
        main()
    except DriverFailure as error:
        print("driver_failed=" + str(error), file=sys.stderr)
        sys.exit(1)
    except Exception:
        print("driver_failed=unexpected", file=sys.stderr)
        sys.exit(1)
