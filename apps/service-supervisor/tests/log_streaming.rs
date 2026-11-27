use futures_util::StreamExt;
use serde_json::Value;
use std::fs;
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener as StdTcpListener};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};
use tempfile::TempDir;
use tokio::time::sleep;
use tokio_tungstenite::connect_async;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;

const DESCRIPTOR_NAME: &str = "supervisor-session.json";
const PROTOCOL_HEADER: &str = "x-operations-protocol-major";

struct Harness {
    child: Child,
    root: TempDir,
    runtime_dir: PathBuf,
    gateway_port: u16,
}

impl Harness {
    fn start() -> Self {
        let root = tempfile::tempdir().expect("temp root");
        let runtime_dir = root.path().join("run");
        fs::create_dir_all(&runtime_dir).expect("runtime directory");
        let gateway_port = free_port();
        let entrypoint = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests")
            .join("fixtures")
            .join("gateway-fixture.mjs");
        let child = Command::new(env!("CARGO_BIN_EXE_gpt-remote-service-supervisor"))
            .env("GPT_REMOTE_OPERATIONS_RUNTIME_DIR", &runtime_dir)
            .env("GPT_REMOTE_OPERATIONS_GATEWAY_ENTRYPOINT", entrypoint)
            .env(
                "GPT_REMOTE_OPERATIONS_GATEWAY_DATA_DIR",
                root.path().join("gateway-data"),
            )
            .env(
                "GPT_REMOTE_OPERATIONS_GATEWAY_WEB_DIST",
                root.path().join("web-dist"),
            )
            .env(
                "GPT_REMOTE_OPERATIONS_GATEWAY_PORT",
                gateway_port.to_string(),
            )
            .env("GPT_REMOTE_OPERATIONS_NODE", "node")
            .env("GPT_REMOTE_OPERATIONS_HEALTH_INTERVAL_MS", "40")
            .env("GPT_REMOTE_OPERATIONS_HEALTH_TIMEOUT_MS", "100")
            .env("GPT_REMOTE_OPERATIONS_HEALTH_STALE_MS", "500")
            .env("GPT_REMOTE_OPERATIONS_START_TIMEOUT_MS", "1000")
            .env("GPT_REMOTE_OPERATIONS_STOP_TIMEOUT_MS", "500")
            .env("GPT_REMOTE_FIXTURE_MODE", "healthy")
            .env("GPT_REMOTE_FIXTURE_LOG_SECRET", "1")
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("spawn supervisor");
        Self {
            child,
            root,
            runtime_dir,
            gateway_port,
        }
    }

    fn descriptor(&self) -> Value {
        wait_for_json(
            &self.runtime_dir.join(DESCRIPTOR_NAME),
            Duration::from_secs(10),
        )
    }

    async fn wait_for_logs(&self, client: &reqwest::Client, token: &str) -> Value {
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            let response = client
                .get(format!(
                    "http://127.0.0.1:{}/v1/services/gateway/logs?after=0&limit=200&maxBytes=65536",
                    self.descriptor()["port"].as_u64().unwrap()
                ))
                .bearer_auth(token)
                .header(PROTOCOL_HEADER, "1")
                .send()
                .await
                .expect("logs request");
            if response.status().is_success() {
                let page = response.json::<Value>().await.expect("log page json");
                let items = page["items"].as_array();
                let has_listening = items.is_some_and(|items| {
                    items.iter().any(|item| {
                        item["text"].as_str().is_some_and(|text| {
                            text.contains("gateway fixture listening")
                                && !text.contains("fixture-bearer-secret")
                        })
                    })
                });
                let has_invalid_utf8 = items
                    .is_some_and(|items| items.iter().any(|item| item["hadInvalidUtf8"] == true));
                if has_listening && has_invalid_utf8 {
                    return page;
                }
            }
            if Instant::now() >= deadline {
                panic!("timed out waiting for captured logs");
            }
            sleep(Duration::from_millis(50)).await;
        }
    }
}

impl Drop for Harness {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = &self.root;
        let _ = self.gateway_port;
    }
}

fn free_port() -> u16 {
    let listener = StdTcpListener::bind(SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 0))
        .expect("free port");
    listener.local_addr().expect("address").port()
}

fn wait_for_json(path: &Path, timeout: Duration) -> Value {
    let deadline = Instant::now() + timeout;
    loop {
        if let Ok(contents) = fs::read_to_string(path)
            && let Ok(value) = serde_json::from_str(&contents)
        {
            return value;
        }
        if Instant::now() >= deadline {
            panic!("timed out waiting for {}", path.display());
        }
        std::thread::sleep(Duration::from_millis(25));
    }
}

#[tokio::test]
async fn gateway_output_is_redacted_and_replayed_over_the_log_stream() {
    let harness = Harness::start();
    let descriptor = harness.descriptor();
    let port = descriptor["port"].as_u64().expect("port") as u16;
    let token = descriptor["token"].as_str().expect("token").to_string();
    let client = reqwest::Client::builder().no_proxy().build().unwrap();
    let page = harness.wait_for_logs(&client, &token).await;
    let serialized = page.to_string();
    assert!(!serialized.contains("fixture-bearer-secret"));
    assert!(!serialized.contains("fixture-folded-secret"));
    assert!(!serialized.contains("fixture-password-secret"));
    assert!(page["items"].as_array().unwrap().iter().any(|item| {
        item["hadInvalidUtf8"] == true
            && item["text"]
                .as_str()
                .is_some_and(|text| text.contains("invalid"))
    }));

    let first_log_sequence = page["items"]
        .as_array()
        .expect("log items")
        .iter()
        .filter_map(|item| item["sequence"].as_u64())
        .min()
        .expect("at least one log sequence");
    let request = format!("ws://127.0.0.1:{port}/v1/events?after=0")
        .into_client_request()
        .expect("ws request");
    let mut request = request;
    request
        .headers_mut()
        .insert("authorization", format!("Bearer {token}").parse().unwrap());
    request
        .headers_mut()
        .insert(PROTOCOL_HEADER, "1".parse().unwrap());
    let (mut socket, _) = connect_async(request).await.expect("websocket");
    let mut saw_snapshot = false;
    let mut saw_initial_log = false;
    for _ in 0..50 {
        let Some(Ok(Message::Text(text))) = socket.next().await else {
            break;
        };
        let envelope: Value = serde_json::from_str(&text).expect("ws json");
        if envelope["type"] == "snapshot" {
            saw_snapshot = true;
        }
        if envelope["type"] == "log.excerpt"
            && envelope["sequence"].as_u64() == Some(first_log_sequence)
        {
            saw_initial_log = true;
        }
        if saw_snapshot && saw_initial_log {
            break;
        }
    }
    assert!(saw_snapshot);
    assert!(saw_initial_log);
    drop(socket);

    let request = format!("ws://127.0.0.1:{port}/v1/events?after={first_log_sequence}")
        .into_client_request()
        .expect("reconnect ws request");
    let mut request = request;
    request
        .headers_mut()
        .insert("authorization", format!("Bearer {token}").parse().unwrap());
    request
        .headers_mut()
        .insert(PROTOCOL_HEADER, "1".parse().unwrap());
    let (mut socket, _) = connect_async(request).await.expect("reconnect websocket");
    let mut saw_later_log = false;
    for _ in 0..50 {
        let Some(Ok(Message::Text(text))) = socket.next().await else {
            break;
        };
        let envelope: Value = serde_json::from_str(&text).expect("reconnect ws json");
        if envelope["type"] == "log.excerpt" {
            let sequence = envelope["sequence"].as_u64().unwrap();
            assert!(sequence > first_log_sequence);
            saw_later_log = true;
            break;
        }
    }
    assert!(saw_later_log);
}
