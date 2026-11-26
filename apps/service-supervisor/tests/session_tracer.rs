use serde_json::Value;
use std::fs;
use std::io::{Read, Write};
use std::net::{IpAddr, SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};
use tempfile::TempDir;

const DESCRIPTOR_NAME: &str = "supervisor-session.json";

struct RunningSupervisor {
    child: Child,
    runtime: Option<TempDir>,
    runtime_path: PathBuf,
    descriptor_path: PathBuf,
}

impl RunningSupervisor {
    fn start() -> Self {
        let runtime = tempfile::tempdir().expect("runtime directory");
        let runtime_path = runtime.path().to_path_buf();
        let child = spawn_supervisor(&runtime_path);
        Self {
            child,
            runtime: Some(runtime),
            descriptor_path: runtime_path.join(DESCRIPTOR_NAME),
            runtime_path,
        }
    }

    fn wait_for_descriptor(&self) -> Value {
        wait_for_descriptor(&self.descriptor_path, None)
    }
}

impl Drop for RunningSupervisor {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = fs::remove_file(&self.descriptor_path);
        let _ = &self.runtime;
        let _ = &self.runtime_path;
    }
}

fn spawn_supervisor(runtime: &Path) -> Child {
    Command::new(env!("CARGO_BIN_EXE_gpt-remote-service-supervisor"))
        .env("GPT_REMOTE_OPERATIONS_RUNTIME_DIR", runtime)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn supervisor")
}

fn wait_for_descriptor(path: &Path, different_instance: Option<&str>) -> Value {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        if let Ok(contents) = fs::read_to_string(path)
            && let Ok(value) = serde_json::from_str::<Value>(&contents)
        {
            let instance_matches = different_instance
                .map(|previous| value["instanceId"].as_str() != Some(previous))
                .unwrap_or(true);
            if instance_matches {
                return value;
            }
        }
        if Instant::now() >= deadline {
            panic!("timed out waiting for {}", path.display());
        }
        thread::sleep(Duration::from_millis(25));
    }
}

fn request(
    port: u16,
    bearer: Option<&str>,
    protocol_major: Option<u16>,
    origin: Option<&str>,
) -> (u16, Value) {
    let mut stream =
        TcpStream::connect(("127.0.0.1", port)).expect("connect to supervisor loopback");
    stream
        .set_read_timeout(Some(Duration::from_secs(3)))
        .expect("read timeout");
    stream
        .set_write_timeout(Some(Duration::from_secs(3)))
        .expect("write timeout");

    let mut request = format!(
        "GET /v1/session HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\nAccept: application/json\r\n"
    );
    if let Some(token) = bearer {
        request.push_str(&format!("Authorization: Bearer {token}\r\n"));
    }
    if let Some(major) = protocol_major {
        request.push_str(&format!("X-Operations-Protocol-Major: {major}\r\n"));
    }
    if let Some(origin) = origin {
        request.push_str(&format!("Origin: {origin}\r\n"));
    }
    request.push_str("\r\n");
    stream.write_all(request.as_bytes()).expect("write request");

    let mut response = Vec::new();
    stream.read_to_end(&mut response).expect("read response");
    let split = response
        .windows(4)
        .position(|window| window == b"\r\n\r\n")
        .expect("HTTP header terminator");
    let headers = String::from_utf8_lossy(&response[..split]);
    let status = headers
        .split_whitespace()
        .nth(1)
        .expect("HTTP status")
        .parse()
        .expect("numeric HTTP status");
    let body: Value = serde_json::from_slice(&response[split + 4..]).expect("JSON body");
    (status, body)
}

fn read_string<'a>(value: &'a Value, field: &str) -> &'a str {
    value[field].as_str().expect(field)
}

#[cfg(windows)]
fn descriptor_sddl(path: &Path) -> String {
    use windows_permissions::constants::{SeObjectType, SecurityInformation};
    use windows_permissions::wrappers::GetNamedSecurityInfo;

    let descriptor = GetNamedSecurityInfo(
        path,
        SeObjectType::SE_FILE_OBJECT,
        SecurityInformation::Dacl,
    )
    .expect("read descriptor DACL");
    descriptor
        .as_sddl()
        .expect("serialize descriptor DACL")
        .to_string_lossy()
        .into_owned()
}

#[test]
fn authenticated_loopback_handshake_rejects_unauthorized_and_mismatched_clients() {
    let supervisor = RunningSupervisor::start();
    let descriptor = supervisor.wait_for_descriptor();

    assert_eq!(descriptor["protocolVersion"], "1.0.0");
    assert_eq!(descriptor["protocolMajor"], 1);
    assert_eq!(descriptor["pid"], supervisor.child.id());
    assert!(descriptor["port"].as_u64().unwrap() > 0);
    assert!(read_string(&descriptor, "token").len() >= 32);

    let port = descriptor["port"].as_u64().unwrap() as u16;
    let token = read_string(&descriptor, "token");

    let (status, body) = request(port, None, Some(1), None);
    assert_eq!(status, 401);
    assert_eq!(body["error"]["code"], "not_authorized");

    let (status, body) = request(port, Some("wrong-token"), Some(1), None);
    assert_eq!(status, 401);
    assert_eq!(body["error"]["code"], "not_authorized");

    let (status, body) = request(port, Some(token), Some(1), Some("https://example.com"));
    assert_eq!(status, 403);
    assert_eq!(body["error"]["code"], "not_authorized");

    let (status, body) = request(port, Some(token), Some(2), None);
    assert_eq!(status, 426);
    assert_eq!(body["error"]["code"], "protocol_incompatible");

    let (status, body) = request(port, Some(token), Some(1), None);
    assert_eq!(status, 200);
    assert_eq!(body["protocolVersion"], "1.0.0");
    assert_eq!(body["protocolMajor"], 1);
    assert_eq!(body["instanceId"], descriptor["instanceId"]);
    assert_eq!(body["pid"], descriptor["pid"]);
    assert_eq!(body["startedAt"], descriptor["startedAt"]);
    assert_eq!(body["supervisorVersion"], env!("CARGO_PKG_VERSION"));
}

#[test]
fn supervisor_is_single_instance_and_never_listens_on_lan_interfaces() {
    let supervisor = RunningSupervisor::start();
    let descriptor = supervisor.wait_for_descriptor();
    let original = fs::read(&supervisor.descriptor_path).expect("original descriptor");

    let second = Command::new(env!("CARGO_BIN_EXE_gpt-remote-service-supervisor"))
        .env(
            "GPT_REMOTE_OPERATIONS_RUNTIME_DIR",
            &supervisor.runtime_path,
        )
        .output()
        .expect("run second supervisor");
    assert!(!second.status.success());
    assert!(
        String::from_utf8_lossy(&second.stderr).contains("already running"),
        "{}",
        String::from_utf8_lossy(&second.stderr)
    );
    assert_eq!(
        fs::read(&supervisor.descriptor_path).expect("descriptor after second start"),
        original
    );

    let port = descriptor["port"].as_u64().unwrap() as u16;
    let interfaces = if_addrs::get_if_addrs().unwrap_or_default();
    for interface in interfaces {
        let IpAddr::V4(address) = interface.ip() else {
            continue;
        };
        if address.is_loopback() {
            continue;
        }

        let lan_address = SocketAddr::new(IpAddr::V4(address), port);
        assert!(
            TcpStream::connect_timeout(&lan_address, Duration::from_millis(500)).is_err(),
            "Supervisor unexpectedly accepted a connection on {lan_address}"
        );
    }

    #[cfg(windows)]
    {
        use windows_permissions::utilities::current_process_sid;

        let sddl = descriptor_sddl(&supervisor.descriptor_path);
        let owner = current_process_sid()
            .expect("current Owner SID")
            .to_string();
        assert!(
            sddl.contains("D:P"),
            "descriptor DACL is not protected: {sddl}"
        );
        assert!(sddl.contains(&owner), "Owner SID missing from DACL: {sddl}");
        for broad_identity in ["WD", "BU", "AU"] {
            assert!(
                !sddl.contains(broad_identity),
                "broad identity {broad_identity} present in DACL: {sddl}"
            );
        }
    }
}

#[test]
fn stale_descriptor_token_is_rejected_after_supervisor_restart() {
    let runtime = tempfile::tempdir().expect("runtime directory");
    let descriptor_path = runtime.path().join(DESCRIPTOR_NAME);
    let mut first = spawn_supervisor(runtime.path());
    let stale = wait_for_descriptor(&descriptor_path, None);

    first.kill().expect("terminate first supervisor");
    first.wait().expect("wait for first supervisor");
    assert!(
        descriptor_path.is_file(),
        "abrupt termination should leave a stale descriptor for this test"
    );

    let mut second = spawn_supervisor(runtime.path());
    let fresh = wait_for_descriptor(&descriptor_path, stale["instanceId"].as_str());
    assert_ne!(stale["instanceId"], fresh["instanceId"]);
    assert_ne!(stale["token"], fresh["token"]);

    let fresh_port = fresh["port"].as_u64().unwrap() as u16;
    let stale_token = read_string(&stale, "token");
    match TcpStream::connect(("127.0.0.1", fresh_port)) {
        Ok(_) => {
            let (status, body) = request(fresh_port, Some(stale_token), Some(1), None);
            assert_eq!(status, 401);
            assert_eq!(body["error"]["code"], "not_authorized");
        }
        Err(_) => {
            // A stale port disappearing is also fail-closed.
        }
    }

    let _ = second.kill();
    let _ = second.wait();
}
