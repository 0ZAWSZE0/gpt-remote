use serde_json::{Value, json};
use std::fs;
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener as StdTcpListener};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};
use tempfile::TempDir;

const DESCRIPTOR_NAME: &str = "supervisor-session.json";
const PROTOCOL_HEADER: &str = "x-operations-protocol-major";

struct RunningSupervisor {
    child: Child,
    _runtime: TempDir,
    descriptor_path: PathBuf,
}

impl RunningSupervisor {
    fn start() -> Self {
        let runtime = tempfile::tempdir().expect("runtime directory");
        let runtime_path = runtime.path().to_path_buf();
        let gateway_data_dir = runtime_path.join("gateway-data");
        let gateway_port = free_port();
        let entrypoint = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests")
            .join("fixtures")
            .join("gateway-fixture.mjs");
        let readiness_script = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests")
            .join("fixtures")
            .join("readiness-fixture.ps1");
        let child = Command::new(env!("CARGO_BIN_EXE_gpt-remote-service-supervisor"))
            .env("GPT_REMOTE_OPERATIONS_RUNTIME_DIR", &runtime_path)
            .env("GPT_REMOTE_OPERATIONS_GATEWAY_ENTRYPOINT", &entrypoint)
            .env("GPT_REMOTE_OPERATIONS_GATEWAY_DATA_DIR", &gateway_data_dir)
            .env(
                "GPT_REMOTE_OPERATIONS_GATEWAY_WEB_DIST",
                runtime_path.join("web-dist"),
            )
            .env(
                "GPT_REMOTE_OPERATIONS_GATEWAY_PORT",
                gateway_port.to_string(),
            )
            .env("GPT_REMOTE_OPERATIONS_NODE", "node")
            .env("GPT_REMOTE_OPERATIONS_HEALTH_INTERVAL_MS", "40")
            .env("GPT_REMOTE_OPERATIONS_HEALTH_STARTUP_INTERVAL_MS", "40")
            .env("GPT_REMOTE_OPERATIONS_HEALTH_TIMEOUT_MS", "150")
            .env("GPT_REMOTE_OPERATIONS_HEALTH_STALE_MS", "2000")
            .env("GPT_REMOTE_OPERATIONS_START_TIMEOUT_MS", "1000")
            .env("GPT_REMOTE_OPERATIONS_STOP_TIMEOUT_MS", "400")
            .env("GPT_REMOTE_OPERATIONS_PREFLIGHT_SCRIPT", readiness_script)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("spawn supervisor");
        Self {
            child,
            _runtime: runtime,
            descriptor_path: runtime_path.join(DESCRIPTOR_NAME),
        }
    }

    fn port(&self) -> u16 {
        self.descriptor()["port"].as_u64().unwrap() as u16
    }

    fn token(&self) -> String {
        self.descriptor()["token"].as_str().unwrap().to_string()
    }

    fn descriptor(&self) -> Value {
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            if let Ok(contents) = fs::read_to_string(&self.descriptor_path)
                && let Ok(value) = serde_json::from_str::<Value>(&contents)
            {
                return value;
            }
            assert!(
                Instant::now() < deadline,
                "timed out waiting for descriptor"
            );
            thread::sleep(Duration::from_millis(25));
        }
    }
}

impl Drop for RunningSupervisor {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = fs::remove_file(&self.descriptor_path);
    }
}

fn free_port() -> u16 {
    let listener = StdTcpListener::bind(SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 0))
        .expect("bind free port");
    listener.local_addr().unwrap().port()
}

fn client() -> reqwest::Client {
    reqwest::Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .unwrap()
}

#[tokio::test]
async fn network_readiness_requires_explicit_address_and_persists_structured_results() {
    let supervisor = RunningSupervisor::start();
    let client = client();
    let base = format!("http://127.0.0.1:{}", supervisor.port());

    let latest = client
        .get(format!("{base}/v1/network-readiness/latest"))
        .bearer_auth(supervisor.token())
        .header(PROTOCOL_HEADER, "1")
        .send()
        .await
        .unwrap();
    assert_eq!(latest.status(), reqwest::StatusCode::OK);
    let latest: Value = latest.json().await.unwrap();
    assert!(latest["result"].is_null());
    assert_eq!(latest["stale"], false);

    let missing_address = client
        .post(format!("{base}/v1/network-readiness/check"))
        .bearer_auth(supervisor.token())
        .header(PROTOCOL_HEADER, "1")
        .send()
        .await
        .unwrap();
    assert_eq!(missing_address.status(), reqwest::StatusCode::BAD_REQUEST);

    let saved = client
        .put(format!("{base}/v1/settings"))
        .bearer_auth(supervisor.token())
        .header(PROTOCOL_HEADER, "1")
        .json(&json!({
            "healthIntervalSeconds": 15,
            "logRetentionDays": 3,
            "lanAddress": "192.168.1.20",
            "supervisorLoginStart": false,
            "operationsAppLoginStart": false
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(saved.status(), reqwest::StatusCode::OK);
    let saved: Value = saved.json().await.unwrap();
    assert_eq!(saved["settings"]["lanAddress"], "192.168.1.20");
    assert!(saved["effects"]["supervisorLoginStart"]["status"].is_string());

    let checked = client
        .post(format!("{base}/v1/network-readiness/check"))
        .bearer_auth(supervisor.token())
        .header(PROTOCOL_HEADER, "1")
        .send()
        .await
        .unwrap();
    let checked_status = checked.status();
    let checked_body = checked.text().await.unwrap();
    assert_eq!(checked_status, reqwest::StatusCode::OK, "{checked_body}");
    let checked: Value = serde_json::from_str(&checked_body).unwrap();
    assert_eq!(checked["result"]["overall"], "pass");
    assert_eq!(checked["result"]["input"]["lanAddress"], "192.168.1.20");
    assert_eq!(checked["stale"], false);
    assert!(checked["sequence"].as_u64().unwrap() > 0);
    assert!(checked["inputHash"].as_str().unwrap().len() >= 16);

    let latest = client
        .get(format!("{base}/v1/network-readiness/latest"))
        .bearer_auth(supervisor.token())
        .header(PROTOCOL_HEADER, "1")
        .send()
        .await
        .unwrap();
    assert_eq!(latest.status(), reqwest::StatusCode::OK);
    let latest: Value = latest.json().await.unwrap();
    assert_eq!(latest["sequence"], checked["sequence"]);
    assert_eq!(latest["stale"], false);

    let audit = client
        .get(format!("{base}/v1/services/gateway/audit"))
        .bearer_auth(supervisor.token())
        .header(PROTOCOL_HEADER, "1")
        .send()
        .await
        .unwrap();
    assert_eq!(audit.status(), reqwest::StatusCode::OK);
    let audit: Value = audit.json().await.unwrap();
    assert!(audit["items"].as_array().unwrap().iter().any(|entry| {
        entry["message"]
            .as_str()
            .is_some_and(|message| message.contains("Network Readiness"))
    }));

    let changed = client
        .put(format!("{base}/v1/settings"))
        .bearer_auth(supervisor.token())
        .header(PROTOCOL_HEADER, "1")
        .json(&json!({
            "healthIntervalSeconds": 15,
            "logRetentionDays": 3,
            "lanAddress": "192.168.1.21",
            "supervisorLoginStart": false,
            "operationsAppLoginStart": false
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(changed.status(), reqwest::StatusCode::OK);

    let stale = client
        .get(format!("{base}/v1/network-readiness/latest"))
        .bearer_auth(supervisor.token())
        .header(PROTOCOL_HEADER, "1")
        .send()
        .await
        .unwrap();
    let stale: Value = stale.json().await.unwrap();
    assert_eq!(stale["sequence"], checked["sequence"]);
    assert_eq!(stale["stale"], true);
}
