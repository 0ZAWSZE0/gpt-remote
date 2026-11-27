use futures_util::StreamExt;
use serde_json::{Value, json};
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

struct SupervisorHarness {
    child: Option<Child>,
    _root: TempDir,
    runtime_dir: PathBuf,
    gateway_data_dir: PathBuf,
    control_file: PathBuf,
    gateway_port: u16,
}

impl SupervisorHarness {
    fn new() -> Self {
        let root = tempfile::tempdir().expect("runtime root");
        let runtime_dir = root.path().join("run");
        fs::create_dir_all(&runtime_dir).expect("runtime directory");
        let gateway_data_dir = root.path().join("gateway-data");
        let control_file = root.path().join("gateway-fixture-control.txt");
        let gateway_port = free_port();
        let mut harness = Self {
            child: None,
            _root: root,
            runtime_dir,
            gateway_data_dir,
            control_file,
            gateway_port,
        };
        harness.spawn();
        harness
    }

    fn spawn(&mut self) {
        let entrypoint = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests")
            .join("fixtures")
            .join("gateway-fixture.mjs");
        let child = Command::new(env!("CARGO_BIN_EXE_gpt-remote-service-supervisor"))
            .env("GPT_REMOTE_OPERATIONS_RUNTIME_DIR", &self.runtime_dir)
            .env("GPT_REMOTE_OPERATIONS_GATEWAY_ENTRYPOINT", entrypoint)
            .env(
                "GPT_REMOTE_OPERATIONS_GATEWAY_DATA_DIR",
                &self.gateway_data_dir,
            )
            .env(
                "GPT_REMOTE_OPERATIONS_GATEWAY_WEB_DIST",
                self.runtime_dir.join("web-dist"),
            )
            .env(
                "GPT_REMOTE_OPERATIONS_GATEWAY_PORT",
                self.gateway_port.to_string(),
            )
            .env("GPT_REMOTE_OPERATIONS_NODE", "node")
            .env("GPT_REMOTE_OPERATIONS_HEALTH_INTERVAL_MS", "40")
            .env("GPT_REMOTE_OPERATIONS_HEALTH_TIMEOUT_MS", "100")
            .env("GPT_REMOTE_OPERATIONS_HEALTH_STALE_MS", "500")
            .env("GPT_REMOTE_OPERATIONS_START_TIMEOUT_MS", "800")
            .env("GPT_REMOTE_OPERATIONS_STOP_TIMEOUT_MS", "500")
            .env("GPT_REMOTE_FIXTURE_MODE", "healthy")
            .env("GPT_REMOTE_FIXTURE_CONTROL_FILE", &self.control_file)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("spawn supervisor");
        self.child = Some(child);
    }

    fn descriptor(&self) -> Value {
        wait_for_json(
            &self.runtime_dir.join(DESCRIPTOR_NAME),
            Duration::from_secs(10),
        )
    }

    fn port(&self) -> u16 {
        self.descriptor()["port"].as_u64().expect("Supervisor port") as u16
    }

    fn token(&self) -> String {
        self.descriptor()["token"]
            .as_str()
            .expect("Supervisor token")
            .to_string()
    }

    fn restart(&mut self) {
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
        let _ = fs::remove_file(self.runtime_dir.join(DESCRIPTOR_NAME));
        self.spawn();
    }
}

impl Drop for SupervisorHarness {
    fn drop(&mut self) {
        if let Some(child) = &mut self.child {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

fn free_port() -> u16 {
    let listener = StdTcpListener::bind(SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 0))
        .expect("bind free port");
    listener.local_addr().expect("free port address").port()
}

fn wait_for_json(path: &Path, timeout: Duration) -> Value {
    let deadline = Instant::now() + timeout;
    loop {
        if let Ok(contents) = fs::read_to_string(path)
            && let Ok(value) = serde_json::from_str::<Value>(&contents)
        {
            return value;
        }
        if Instant::now() >= deadline {
            panic!("timed out waiting for {}", path.display());
        }
        std::thread::sleep(Duration::from_millis(25));
    }
}

async fn wait_for_health(client: &reqwest::Client, port: u16, token: &str) {
    for _ in 0..160 {
        let response = client
            .get(format!("http://127.0.0.1:{port}/v1/services/gateway"))
            .bearer_auth(token)
            .header(PROTOCOL_HEADER, "1")
            .send()
            .await
            .expect("GET gateway");
        if response.status() == reqwest::StatusCode::OK {
            let value: Value = response.json().await.expect("gateway JSON");
            if value["healthState"] == "healthy" {
                return;
            }
        }
        sleep(Duration::from_millis(40)).await;
    }
    panic!("Gateway did not become healthy");
}

async fn submit_force_stop(client: &reqwest::Client, port: u16, token: &str) -> Value {
    for _ in 0..160 {
        let response = client
            .post(format!(
                "http://127.0.0.1:{port}/v1/services/gateway/operations"
            ))
            .bearer_auth(token)
            .header(PROTOCOL_HEADER, "1")
            .json(&json!({
                "clientOperationId": "history-force-stop-001",
                "action": "force-stop",
                "confirmation": "force-stop:gateway"
            }))
            .send()
            .await
            .expect("POST Force Stop");
        if response.status() == reqwest::StatusCode::CONFLICT {
            // Startup reconciliation may expose healthy evidence just before
            // it releases the Gateway operation gate. Retry the same request
            // until admission is available, while still failing on a stuck gate.
            sleep(Duration::from_millis(40)).await;
            continue;
        }
        let status = response.status();
        let body = response.text().await.expect("Force Stop response body");
        assert_eq!(status, reqwest::StatusCode::ACCEPTED, "{body}");
        let operation: Value = serde_json::from_str(&body).expect("operation JSON");
        return wait_for_terminal(client, port, token, operation["id"].as_str().unwrap()).await;
    }
    panic!("Gateway operation gate did not admit Force Stop");
}

async fn wait_for_terminal(
    client: &reqwest::Client,
    port: u16,
    token: &str,
    operation_id: &str,
) -> Value {
    for _ in 0..160 {
        let operation: Value = client
            .get(format!(
                "http://127.0.0.1:{port}/v1/operations/{operation_id}"
            ))
            .bearer_auth(token)
            .header(PROTOCOL_HEADER, "1")
            .send()
            .await
            .expect("GET operation")
            .json()
            .await
            .expect("operation JSON");
        if matches!(
            operation["status"].as_str(),
            Some("succeeded" | "failed" | "cancelled" | "stop-timed-out")
        ) {
            return operation;
        }
        sleep(Duration::from_millis(40)).await;
    }
    panic!("operation did not finish");
}

async fn connect_events(
    port: u16,
    token: &str,
    after: u64,
) -> tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>> {
    let mut request = format!("ws://127.0.0.1:{port}/v1/events?after={after}")
        .into_client_request()
        .expect("websocket request");
    request
        .headers_mut()
        .insert("authorization", format!("Bearer {token}").parse().unwrap());
    request
        .headers_mut()
        .insert(PROTOCOL_HEADER, "1".parse().unwrap());
    let (websocket, response) = connect_async(request)
        .await
        .expect("connect events websocket");
    assert_eq!(response.status(), 101);
    websocket
}

async fn next_json(
    websocket: &mut tokio_tungstenite::WebSocketStream<
        tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>,
    >,
) -> Value {
    loop {
        let message = tokio::time::timeout(Duration::from_secs(3), websocket.next())
            .await
            .expect("websocket timeout")
            .expect("websocket closed")
            .expect("websocket message");
        match message {
            Message::Text(text) => return serde_json::from_str(text.as_ref()).expect("event JSON"),
            Message::Ping(_) | Message::Pong(_) => {}
            other => panic!("unexpected websocket message: {other:?}"),
        }
    }
}

async fn get_json(client: &reqwest::Client, url: String, token: &str) -> Value {
    let response = client
        .get(url)
        .bearer_auth(token)
        .header(PROTOCOL_HEADER, "1")
        .send()
        .await
        .expect("GET history");
    assert_eq!(response.status(), reqwest::StatusCode::OK);
    response.json().await.expect("history JSON")
}

#[tokio::test]
async fn durable_history_replays_after_disconnect_and_survives_supervisor_restart() {
    let mut supervisor = SupervisorHarness::new();
    let client = reqwest::Client::builder().no_proxy().build().unwrap();
    let mut port = supervisor.port();
    let mut token = supervisor.token();
    wait_for_health(&client, port, &token).await;

    let mut websocket = connect_events(port, &token, 0).await;
    let snapshot = next_json(&mut websocket).await;
    assert_eq!(snapshot["type"], "snapshot");
    assert_eq!(snapshot["sequence"], 0);
    assert!(snapshot["payload"]["asOfSequence"].as_u64().is_some());
    let mut start_cursor = None;
    for _ in 0..80 {
        let envelope = next_json(&mut websocket).await;
        if envelope["type"] == "service.event" {
            start_cursor = envelope["sequence"].as_u64();
            break;
        }
    }
    let start_cursor = start_cursor.expect("startup Service Event");
    drop(websocket);

    let operation = submit_force_stop(&client, port, &token).await;
    assert_eq!(operation["status"], "succeeded");
    let operation_id = operation["id"].as_str().unwrap();

    let mut websocket = connect_events(port, &token, start_cursor).await;
    let replay_snapshot = next_json(&mut websocket).await;
    assert_eq!(replay_snapshot["type"], "snapshot");
    assert_eq!(replay_snapshot["sequence"], 0);
    let mut saw_service_event = false;
    let mut saw_audit = false;
    let mut replayed_audit_sequence = None;
    let mut last_sequence = start_cursor;
    for _ in 0..120 {
        let envelope = next_json(&mut websocket).await;
        let sequence = envelope["sequence"].as_u64().expect("sequence");
        assert!(sequence > start_cursor);
        last_sequence = last_sequence.max(sequence);
        if envelope["type"] == "service.event" && envelope["payload"]["operationId"] == operation_id
        {
            saw_service_event = true;
            assert_eq!(envelope["sequence"], envelope["payload"]["eventId"]);
        }
        if envelope["type"] == "audit.entry" && envelope["payload"]["operationId"] == operation_id {
            saw_audit = true;
            assert_eq!(envelope["sequence"], envelope["payload"]["sequence"]);
            replayed_audit_sequence = envelope["sequence"].as_u64();
            break;
        }
    }
    assert!(
        saw_service_event,
        "force stop Service Event was not replayed"
    );
    assert!(saw_audit, "force stop Audit Entry was not replayed");
    drop(websocket);

    let first_page = get_json(
        &client,
        format!("http://127.0.0.1:{port}/v1/services/gateway/events?after=0&limit=1"),
        &token,
    )
    .await;
    assert_eq!(first_page["items"].as_array().unwrap().len(), 1);
    assert!(first_page["nextCursor"].as_u64().is_some());
    let second_page = get_json(
        &client,
        format!(
            "http://127.0.0.1:{port}/v1/services/gateway/events?after={}&limit=1",
            first_page["nextCursor"].as_u64().unwrap()
        ),
        &token,
    )
    .await;
    assert!(
        second_page["items"][0]["eventId"].as_u64().unwrap()
            > first_page["items"][0]["eventId"].as_u64().unwrap()
    );

    let audit = get_json(
        &client,
        format!(
            "http://127.0.0.1:{port}/v1/services/gateway/audit?action=force-stop&outcome=succeeded&operationId={operation_id}"
        ),
        &token,
    )
    .await;
    assert_eq!(audit["items"][0]["operationId"], operation_id);
    assert_eq!(
        audit["items"][0]["sequence"].as_u64(),
        replayed_audit_sequence
    );

    supervisor.restart();
    port = supervisor.port();
    token = supervisor.token();

    let events = get_json(
        &client,
        format!("http://127.0.0.1:{port}/v1/services/gateway/events?after=0&limit=200"),
        &token,
    )
    .await;
    assert!(
        events["items"]
            .as_array()
            .unwrap()
            .iter()
            .any(|event| event["operationId"] == operation_id)
    );
    let audit = get_json(
        &client,
        format!("http://127.0.0.1:{port}/v1/services/gateway/audit?after=0&limit=200"),
        &token,
    )
    .await;
    assert!(
        audit["items"]
            .as_array()
            .unwrap()
            .iter()
            .any(|entry| entry["operationId"] == operation_id)
    );

    let mut websocket = connect_events(port, &token, start_cursor).await;
    let snapshot = next_json(&mut websocket).await;
    assert_eq!(snapshot["type"], "snapshot");
    assert!(snapshot["payload"]["asOfSequence"].as_u64().unwrap() >= last_sequence);
    let mut replayed_after_restart = false;
    for _ in 0..120 {
        let envelope = next_json(&mut websocket).await;
        if envelope["type"] == "audit.entry" && envelope["payload"]["operationId"] == operation_id {
            replayed_after_restart = true;
            break;
        }
    }
    assert!(replayed_after_restart);
}
