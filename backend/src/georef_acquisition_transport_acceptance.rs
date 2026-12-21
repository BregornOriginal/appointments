use super::*;
use std::net::{TcpListener, TcpStream};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

struct TestServer {
    child: Child,
    _temp: TestTempDirectory,
    phase: std::path::PathBuf,
}

struct TestTempDirectory(std::path::PathBuf);

impl Drop for TestTempDirectory {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

impl Drop for TestServer {
    fn drop(&mut self) {
        if self.child.try_wait().ok().flatten().is_none() {
            let _ = self.child.kill();
        }
        let _ = self.child.wait();
    }
}

fn start_loopback_https_server(
    server_san: &str,
    mode: &str,
) -> (TestServer, std::path::PathBuf, u16) {
    let root = std::env::temp_dir().join(format!(
        "bookflow-georef-https-{}",
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let temp = TestTempDirectory(root.clone());
    let document_root = root.join("document");
    let data = document_root.join("georef/api/v2.0");
    std::fs::create_dir_all(&data).unwrap();
    std::fs::write(data.join("provincias.json"), b"[]").unwrap();
    std::fs::write(data.join("localidades.json"), b"[]").unwrap();
    let key = root.join("key.pem");
    let ca_key = root.join("ca-key.pem");
    let ca_cert = root.join("ca-cert.pem");
    let csr = root.join("server.csr");
    let ext = root.join("server.ext");
    let cert = root.join("cert.pem");
    let ca_generated = Command::new("openssl")
        .args([
            "req",
            "-x509",
            "-newkey",
            "rsa:2048",
            "-nodes",
            "-keyout",
            ca_key.to_str().unwrap(),
            "-out",
            ca_cert.to_str().unwrap(),
            "-days",
            "1",
            "-addext",
            "basicConstraints=critical,CA:TRUE",
            "-subj",
            "/CN=BookFlow test CA",
        ])
        .output()
        .unwrap();
    assert!(
        ca_generated.status.success(),
        "openssl CA generation failed: {ca_generated:?}"
    );
    let csr_generated = Command::new("openssl")
        .args([
            "req",
            "-new",
            "-newkey",
            "rsa:2048",
            "-nodes",
            "-keyout",
            key.to_str().unwrap(),
            "-out",
            csr.to_str().unwrap(),
            "-subj",
            "/CN=127.0.0.1",
        ])
        .output()
        .unwrap();
    assert!(
        csr_generated.status.success(),
        "openssl CSR generation failed: {csr_generated:?}"
    );
    std::fs::write(
        &ext,
        format!("subjectAltName=IP:{server_san}\nextendedKeyUsage=serverAuth\n"),
    )
    .unwrap();
    let signed = Command::new("openssl")
        .args([
            "x509",
            "-req",
            "-in",
            csr.to_str().unwrap(),
            "-CA",
            ca_cert.to_str().unwrap(),
            "-CAkey",
            ca_key.to_str().unwrap(),
            "-CAcreateserial",
            "-out",
            cert.to_str().unwrap(),
            "-days",
            "1",
            "-extfile",
            ext.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(
        signed.status.success(),
        "openssl server certificate signing failed: {signed:?}"
    );
    let port = TcpListener::bind(("127.0.0.1", 0))
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let script = r#"
import http.server, ssl, sys
import time
class Handler(http.server.SimpleHTTPRequestHandler):
    protocol_version = "HTTP/1.1"
    def do_GET(self):
        if mode == "redirect-path" and self.path == "/not-allowlisted":
            with open(phase_path, "w", encoding="ascii") as phase:
                phase.write("unexpected-target-requested")
                phase.flush()
            body = b"unexpected target request"
            self.send_response(200)
            self.send_header("Content-Type", "application/json")
            self.send_header("Content-Length", str(len(body)))
            self.end_headers()
            self.wfile.write(body)
            return
        if mode == "retry-probe":
            if self.server.seen == 0:
                self.server.seen += 1
                self.close_connection = True
                return
            body = b"[]"
            self.send_response(200)
            self.send_header("Content-Type", "application/json")
            self.send_header("Content-Length", str(len(body)))
            self.end_headers()
            self.wfile.write(body)
            return
        if mode == "slow":
            time.sleep(2)
            super().do_GET()
            return
        if mode == "slow-body":
            body = b"[]"
            self.send_response(200)
            self.send_header("Content-Type", "application/json")
            self.send_header("Content-Length", str(len(body)))
            self.end_headers()
            self.wfile.flush()
            with open(phase_path, "w", encoding="ascii") as phase:
                phase.write("headers-flushed-body-withheld")
                phase.flush()
            time.sleep(5)
            self.wfile.write(body)
            return
        if mode == "slow-localities" and "localidades" in self.path:
            time.sleep(2)
            super().do_GET()
            return
        if mode == "partial":
            body = b"[]"
            self.send_response(206)
            self.send_header("Content-Type", "application/json")
            self.send_header("Content-Length", str(len(body)))
            self.end_headers()
            self.wfile.write(body)
            return
        if mode == "redirect-http":
            self.send_response(302)
            self.send_header("Location", "http://127.0.0.1:" + str(port) + self.path)
            self.end_headers()
            return
        if mode == "redirect-evil":
            self.send_response(302)
            self.send_header("Location", "https://evil.example" + self.path)
            self.end_headers()
            return
        if mode == "redirect-loop":
            self.send_response(302)
            self.send_header("Location", "https://127.0.0.1:" + str(port) + self.path)
            self.end_headers()
            return
        if mode == "redirect-path":
            self.send_response(302)
            self.send_header("Location", "https://127.0.0.1:" + str(port) + "/not-allowlisted")
            self.end_headers()
            return
        if mode == "oversized":
            body = b"x" * (1024 * 1024 + 1)
            self.send_response(200)
            self.send_header("Content-Type", "application/json")
            self.send_header("Content-Length", str(len(body)))
            self.end_headers()
            self.wfile.write(body)
            return
        if mode == "invalid-media":
            body = b"[]"
            self.send_response(200)
            self.send_header("Content-Type", "text/plain")
            self.send_header("Content-Length", str(len(body)))
            self.end_headers()
            self.wfile.write(body)
            return
        if mode == "unsupported-encoding":
            body = b"[]"
            self.send_response(200)
            self.send_header("Content-Type", "application/json")
            self.send_header("Content-Encoding", "gzip")
            self.send_header("Content-Length", str(len(body)))
            self.end_headers()
            self.wfile.write(body)
            return
        if mode == "truncated":
            body = b"[]"
            self.send_response(200)
            self.send_header("Content-Type", "application/json")
            self.send_header("Content-Length", "100")
            self.end_headers()
            self.wfile.write(body)
            self.close_connection = True
            return
        super().do_GET()
port = int(sys.argv[3])
mode = sys.argv[4]
phase_path = sys.argv[5]
server = http.server.ThreadingHTTPServer(("127.0.0.1", port), Handler)
server.seen = 0
context = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
context.load_cert_chain(sys.argv[1], sys.argv[2])
server.socket = context.wrap_socket(server.socket, server_side=True)
server.serve_forever()
"#;
    let child = Command::new("python3")
        .arg("-c")
        .arg(script)
        .arg(cert.to_str().unwrap())
        .arg(key.to_str().unwrap())
        .arg(port.to_string())
        .arg(mode)
        .arg(root.join("phase").to_str().unwrap())
        .current_dir(&document_root)
        .stdout(Stdio::inherit())
        .stderr(Stdio::inherit())
        .spawn()
        .unwrap();
    let phase = root.join("phase");
    let mut server = TestServer {
        child,
        _temp: temp,
        phase,
    };
    let started = Instant::now();
    while TcpStream::connect(("127.0.0.1", port)).is_err() {
        assert!(
            started.elapsed() < Duration::from_secs(5),
            "loopback HTTPS server did not become ready within 5 seconds"
        );
        assert!(
            server.child.try_wait().unwrap().is_none(),
            "loopback HTTPS server exited before readiness"
        );
        std::thread::sleep(Duration::from_millis(25));
    }
    (server, ca_cert, port)
}

#[test]
fn transport_builder_uses_approved_policy_without_retries() {
    let transport = HttpsAcquisition::new(AcquisitionPolicy::approved_initial()).unwrap();
    assert_eq!(
        transport.policy.source_url(ArtifactRole::Provinces),
        "https://apis.datos.gob.ar/georef/api/v2.0/provincias.json"
    );
    assert!(!transport.policy.limits().automatic_retries());
    assert!(transport.policy.limits().identity_content_encoding());
}

#[test]
fn transport_policy_rejects_non_allowlisted_sources_before_request() {
    let policy = AcquisitionPolicy::approved_initial();
    assert!(
        policy
            .validate_source("http://127.0.0.1/provincias.json", ArtifactRole::Provinces)
            .is_err()
    );
    assert!(
        policy
            .validate_source(
                "https://apis.datos.gob.ar:8443/georef/api/v2.0/provincias.json",
                ArtifactRole::Provinces
            )
            .is_err()
    );
}

#[test]
fn loopback_https_acquisition_uses_test_root_without_weakening_production_tls() {
    let (_server, cert, port) = start_loopback_https_server("127.0.0.1", "normal");
    let root = reqwest::Certificate::from_pem(&std::fs::read(&cert).unwrap()).unwrap();
    let transport =
        HttpsAcquisition::new_with_test_root(AcquisitionPolicy::test_loopback(port), root).unwrap();
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let artifacts = runtime.block_on(transport.acquire()).unwrap();
    assert_eq!(
        artifacts[0].final_url,
        format!("https://127.0.0.1:{port}/georef/api/v2.0/provincias.json")
    );
    assert_eq!(
        artifacts[1].final_url,
        format!("https://127.0.0.1:{port}/georef/api/v2.0/localidades.json")
    );
    assert_eq!(artifacts[0].bytes, b"[]");
    assert_eq!(artifacts[1].bytes, b"[]");
    let client = reqwest::Client::builder()
        .no_proxy()
        .add_root_certificate(
            reqwest::Certificate::from_pem(&std::fs::read(&cert).unwrap()).unwrap(),
        )
        .build()
        .unwrap();
    for secret in ["ca-cert.pem", "key.pem"] {
        let response = runtime
            .block_on(
                client
                    .get(format!("https://127.0.0.1:{port}/{secret}"))
                    .send(),
            )
            .unwrap();
        assert_eq!(
            response.status(),
            reqwest::StatusCode::NOT_FOUND,
            "{secret}"
        );
    }
}

#[test]
fn production_constructor_rejects_untrusted_loopback_certificate() {
    let (_server, _cert, port) = start_loopback_https_server("127.0.0.1", "normal");
    let transport = HttpsAcquisition::new(AcquisitionPolicy::test_loopback(port)).unwrap();
    let result = tokio::runtime::Runtime::new()
        .unwrap()
        .block_on(transport.acquire());
    assert!(matches!(
        result,
        Err(AcquisitionFailure::Request {
            role: ArtifactRole::Provinces,
            ..
        })
    ));
}

#[test]
fn trusted_test_ca_does_not_bypass_hostname_or_ip_validation() {
    let (_server, cert, port) = start_loopback_https_server("127.0.0.2", "normal");
    let root = reqwest::Certificate::from_pem(&std::fs::read(cert).unwrap()).unwrap();
    let transport =
        HttpsAcquisition::new_with_test_root(AcquisitionPolicy::test_loopback(port), root).unwrap();
    let result = tokio::runtime::Runtime::new()
        .unwrap()
        .block_on(transport.acquire());
    assert!(matches!(
        result,
        Err(AcquisitionFailure::Request {
            role: ArtifactRole::Provinces,
            ..
        })
    ));
}

#[test]
fn redirect_downgrade_unallowlisted_target_and_loop_are_rejected() {
    for mode in ["redirect-http", "redirect-evil", "redirect-loop"] {
        let (_server, cert, port) = start_loopback_https_server("127.0.0.1", mode);
        let root = reqwest::Certificate::from_pem(&std::fs::read(cert).unwrap()).unwrap();
        let transport =
            HttpsAcquisition::new_with_test_root(AcquisitionPolicy::test_loopback(port), root)
                .unwrap();
        let result = tokio::runtime::Runtime::new()
            .unwrap()
            .block_on(transport.acquire());
        assert!(
            matches!(
                result,
                Err(AcquisitionFailure::Redirect {
                    role: ArtifactRole::Provinces,
                    ..
                })
            ),
            "{mode}: {result:?}"
        );
    }
}

#[test]
fn rejected_redirect_reports_target_and_never_requests_it() {
    let (server, cert, port) = start_loopback_https_server("127.0.0.1", "redirect-path");
    let root = reqwest::Certificate::from_pem(&std::fs::read(cert).unwrap()).unwrap();
    let transport =
        HttpsAcquisition::new_with_test_root(AcquisitionPolicy::test_loopback(port), root).unwrap();
    let result = tokio::runtime::Runtime::new()
        .unwrap()
        .block_on(transport.acquire());
    let detail = match result {
        Err(AcquisitionFailure::Redirect {
            role: ArtifactRole::Provinces,
            detail,
        }) => detail,
        other => panic!("unexpected result: {other:?}"),
    };
    assert!(detail.contains("status=302"), "{detail}");
    assert!(
        detail.contains("current_url=https://127.0.0.1:"),
        "{detail}"
    );
    assert!(
        detail.contains("observed_location=https://127.0.0.1:"),
        "{detail}"
    );
    assert!(
        detail.contains("resolved_target=https://127.0.0.1:"),
        "{detail}"
    );
    assert!(detail.contains("reason=source policy rejected"), "{detail}");
    assert!(
        !server.phase.exists(),
        "rejected redirect target was requested"
    );
}

#[test]
fn streamed_size_media_encoding_and_truncation_failures_are_typed() {
    for (mode, expected) in [
        ("oversized", "limit"),
        ("invalid-media", "response"),
        ("unsupported-encoding", "response"),
        ("truncated", "body"),
    ] {
        let (_server, cert, port) = start_loopback_https_server("127.0.0.1", mode);
        let root = reqwest::Certificate::from_pem(&std::fs::read(cert).unwrap()).unwrap();
        let transport =
            HttpsAcquisition::new_with_test_root(AcquisitionPolicy::test_loopback(port), root)
                .unwrap();
        let result = tokio::runtime::Runtime::new()
            .unwrap()
            .block_on(transport.acquire());
        match (expected, result) {
            (
                "limit",
                Err(AcquisitionFailure::BodyLimit {
                    role: ArtifactRole::Provinces,
                }),
            )
            | (
                "response",
                Err(AcquisitionFailure::Response {
                    role: ArtifactRole::Provinces,
                    ..
                }),
            )
            | (
                "body",
                Err(AcquisitionFailure::Body {
                    role: ArtifactRole::Provinces,
                    ..
                }),
            ) => {}
            (expected, result) => panic!("{mode}: expected {expected}, observed {result:?}"),
        }
    }
}

#[test]
fn total_deadline_and_inactivity_limits_are_non_restarting() {
    let (_server, cert, port) = start_loopback_https_server("127.0.0.1", "slow");
    let root = reqwest::Certificate::from_pem(&std::fs::read(cert).unwrap()).unwrap();
    let limits = AcquisitionPolicy::test_limits(1, 1, 1);
    let transport = HttpsAcquisition::new_with_test_root(
        AcquisitionPolicy::test_loopback_with_limits(port, limits),
        root,
    )
    .unwrap();
    let result = tokio::runtime::Runtime::new()
        .unwrap()
        .block_on(transport.acquire());
    assert!(matches!(
        result,
        Err(AcquisitionFailure::Deadline {
            role: ArtifactRole::Provinces
        })
    ));
}

#[test]
fn inactivity_deadline_is_independent_from_combined_deadline() {
    let (server, cert, port) = start_loopback_https_server("127.0.0.1", "slow-body");
    let root = reqwest::Certificate::from_pem(&std::fs::read(cert).unwrap()).unwrap();
    let limits = AcquisitionPolicy::test_limits(1, 1, 5);
    let transport = HttpsAcquisition::new_with_test_root(
        AcquisitionPolicy::test_loopback_with_limits(port, limits),
        root,
    )
    .unwrap();
    let started = Instant::now();
    let result = tokio::runtime::Runtime::new()
        .unwrap()
        .block_on(transport.acquire());
    let phase = std::fs::read_to_string(&server.phase).unwrap_or_default();
    let elapsed = started.elapsed();
    eprintln!(
        "T009.1-R2 diagnostic: phase={phase:?} elapsed_ms={} result={result:?}",
        elapsed.as_millis()
    );
    assert_eq!(phase, "headers-flushed-body-withheld");
    assert!(
        elapsed < Duration::from_secs(3),
        "not body-inactivity bounded: {elapsed:?}"
    );
    assert!(matches!(
        result,
        Err(AcquisitionFailure::Deadline {
            role: ArtifactRole::Provinces
        })
    ));
}

#[test]
fn partial_content_is_not_accepted_as_a_complete_artifact() {
    let (_server, cert, port) = start_loopback_https_server("127.0.0.1", "partial");
    let root = reqwest::Certificate::from_pem(&std::fs::read(cert).unwrap()).unwrap();
    let transport =
        HttpsAcquisition::new_with_test_root(AcquisitionPolicy::test_loopback(port), root).unwrap();
    let result = tokio::runtime::Runtime::new()
        .unwrap()
        .block_on(transport.acquire());
    assert!(matches!(
        result,
        Err(AcquisitionFailure::Response {
            role: ArtifactRole::Provinces,
            ..
        })
    ));
}

#[test]
fn combined_deadline_expires_on_second_artifact_without_restart() {
    let (_server, cert, port) = start_loopback_https_server("127.0.0.1", "slow-localities");
    let root = reqwest::Certificate::from_pem(&std::fs::read(cert).unwrap()).unwrap();
    let limits = AcquisitionPolicy::test_limits(5, 5, 1);
    let transport = HttpsAcquisition::new_with_test_root(
        AcquisitionPolicy::test_loopback_with_limits(port, limits),
        root,
    )
    .unwrap();
    let result = tokio::runtime::Runtime::new()
        .unwrap()
        .block_on(transport.acquire());
    assert!(matches!(
        result,
        Err(AcquisitionFailure::Deadline {
            role: ArtifactRole::Localities
        })
    ));
}

#[test]
fn automatic_retry_is_absent_after_a_protocol_failure() {
    let (_server, cert, port) = start_loopback_https_server("127.0.0.1", "retry-probe");
    let root = reqwest::Certificate::from_pem(&std::fs::read(cert).unwrap()).unwrap();
    let transport =
        HttpsAcquisition::new_with_test_root(AcquisitionPolicy::test_loopback(port), root).unwrap();
    let result = tokio::runtime::Runtime::new()
        .unwrap()
        .block_on(transport.acquire());
    assert!(matches!(
        result,
        Err(AcquisitionFailure::Request {
            role: ArtifactRole::Provinces,
            ..
        })
    ));
}
