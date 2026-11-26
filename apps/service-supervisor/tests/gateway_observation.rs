use futures_util::StreamExt;
use serde_json::Value;
use std::fs;
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener as StdTcpListener};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};
use tempfile::TempDir;
use tokio::time::sleep;
use tokio_tungstenite::connect_async;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;

const DESCRIPTOR_NAME: &str = "supervisor-session.json";
const PROTOCOL_HEADER: &str = "x-operations-protocol-major";

struct RunningSupervisor {
    child: Child,
    _runtime: TempDir,
    descriptor_path: PathBuf,
    gateway_data_dir: PathBuf,
    gateway_port: u16,
    control_file: PathBuf,
}

struct SupervisorOptions {
    fixture_mode: &'static str,
    host_fixture_mode: &'static str,
    health_timeout_ms: u64,
    health_stale_ms: u64,
}

impl Default for SupervisorOptions {
    fn default() -> Self {
        Self {
            fixture_mode: "healthy",
            host_fixture_mode: "connected-healthy",
            health_timeout_ms: 100,
            health_stale_ms: 250,
        }
    }
}

impl RunningSupervisor {
    fn start() -> Self {
        Self::start_with(SupervisorOptions::default())
    }

    fn start_with(options: SupervisorOptions) -> Self {
        let runtime = tempfile::tempdir().expect("runtime directory");
        let runtime_path = runtime.path().to_path_buf();
        let gateway_data_dir = runtime_path.join("gateway-data");
        let control_file = runtime_path.join("gateway-fixture-control.txt");
        let host_control_file = runtime_path.join("host-agent-fixture-control.txt");
        let host_launch_file = runtime_path.join("host-agent-fixture-launch.json");
        let gateway_port = free_port();
        let host_management_port = free_port();
        let fixture_dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests")
            .join("fixtures");
        let entrypoint = fixture_dir.join("gateway-fixture.mjs");
        let host_entrypoint = fixture_dir.join("host-agent-fixture.mjs");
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
            .env("GPT_REMOTE_OPERATIONS_HOST_AGENT_PROGRAM", "node")
            .env(
                "GPT_REMOTE_OPERATIONS_HOST_AGENT_ENTRYPOINT",
                &host_entrypoint,
            )
            .env(
                "GPT_REMOTE_OPERATIONS_HOST_AGENT_DATA_DIR",
                runtime_path.join("host-agent-data"),
            )
            .env("GPT_REMOTE_OPERATIONS_CODEX_PATH", "codex")
            .env(
                "GPT_REMOTE_OPERATIONS_HOST_AGENT_MANAGEMENT_PORT",
                host_management_port.to_string(),
            )
            .env("GPT_REMOTE_FIXTURE_HOST_MODE", options.host_fixture_mode)
            .env("GPT_REMOTE_FIXTURE_HOST_CONTROL_FILE", &host_control_file)
            .env("GPT_REMOTE_FIXTURE_HOST_LAUNCH_FILE", &host_launch_file)
            .env("GPT_REMOTE_OPERATIONS_HEALTH_INTERVAL_MS", "40")
            .env(
                "GPT_REMOTE_OPERATIONS_HEALTH_TIMEOUT_MS",
                options.health_timeout_ms.to_string(),
            )
            .env(
                "GPT_REMOTE_OPERATIONS_HEALTH_STALE_MS",
                options.health_stale_ms.to_string(),
            )
            .env("GPT_REMOTE_FIXTURE_MODE", options.fixture_mode)
            .env("GPT_REMOTE_FIXTURE_CONTROL_FILE", &control_file)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("spawn supervisor");
        Self {
            child,
            _runtime: runtime,
            descriptor_path: runtime_path.join(DESCRIPTOR_NAME),
            gateway_data_dir,
            gateway_port,
            control_file,
        }
    }

    fn wait_for_descriptor(&self) -> Value {
        wait_for_descriptor(&self.descriptor_path, Duration::from_secs(10))
    }

    fn set_fixture_mode(&self, mode: &str) {
        fs::write(&self.control_file, mode).expect("write gateway fixture control mode");
    }

    fn port(&self) -> u16 {
        self.wait_for_descriptor()["port"]
            .as_u64()
            .expect("Supervisor port") as u16
    }

    fn token(&self) -> String {
        self.wait_for_descriptor()["token"]
            .as_str()
            .expect("Supervisor token")
            .to_string()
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
    listener.local_addr().expect("free port address").port()
}

fn wait_for_descriptor(path: &Path, timeout: Duration) -> Value {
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
        thread::sleep(Duration::from_millis(25));
    }
}

#[tokio::test]
async fn gateway_process_fixture_streams_snapshot_and_ordered_health_observations() {
    let supervisor = RunningSupervisor::start();
    let token = supervisor.token();
    let supervisor_port = supervisor.port();
    let client = reqwest::Client::new();

    let services = client
        .get(format!("http://127.0.0.1:{supervisor_port}/v1/services"))
        .bearer_auth(&token)
        .header(PROTOCOL_HEADER, "1")
        .send()
        .await
        .expect("GET /v1/services");
    assert_eq!(services.status(), reqwest::StatusCode::OK);
    let services: Value = services.json().await.expect("services JSON");
    assert_eq!(services["services"][0]["serviceId"], "gateway");
    assert_eq!(services["services"][0]["desiredState"], "running");

    let mut request = format!("ws://127.0.0.1:{supervisor_port}/v1/events?after=0")
        .into_client_request()
        .expect("websocket request");
    request
        .headers_mut()
        .insert("authorization", format!("Bearer {token}").parse().unwrap());
    request
        .headers_mut()
        .insert(PROTOCOL_HEADER, "1".parse().unwrap());
    let (mut websocket, response) = connect_async(request)
        .await
        .expect("connect events websocket");
    assert_eq!(response.status(), 101);

    let first = next_json(&mut websocket).await;
    eprintln!("first envelope: {first}");
    assert_eq!(first["type"], "snapshot");
    assert_eq!(first["payload"]["services"][0]["serviceId"], "gateway");

    let mut last_sequence = first["sequence"].as_u64().expect("snapshot sequence");
    let mut healthy = None;
    let mut saw_service_event = false;
    for index in 0..120 {
        let envelope = next_json(&mut websocket).await;
        eprintln!("envelope {index}: {envelope}");
        let sequence = envelope["sequence"].as_u64().expect("event sequence");
        assert!(
            sequence > last_sequence,
            "WebSocket sequences must increase: {last_sequence} then {sequence}"
        );
        last_sequence = sequence;
        if envelope["type"] == "service.event" {
            saw_service_event = true;
        }
        if envelope["type"] == "service.observation"
            && envelope["payload"]["serviceId"] == "gateway"
            && envelope["payload"]["healthState"] == "healthy"
            && envelope["payload"]["healthEvidence"]["consecutiveSuccesses"]
                .as_u64()
                .unwrap_or(0)
                >= 3
        {
            healthy = Some(envelope["payload"].clone());
            break;
        }
    }
    let healthy = healthy.expect("three successful probes should make Gateway healthy");
    assert_eq!(healthy["lifecycleState"], "running");
    assert_eq!(healthy["healthEvidence"]["result"], "healthy");
    assert!(
        saw_service_event,
        "health transition must produce a Service Event"
    );

    let one = client
        .get(format!(
            "http://127.0.0.1:{supervisor_port}/v1/services/gateway"
        ))
        .bearer_auth(&token)
        .header(PROTOCOL_HEADER, "1")
        .send()
        .await
        .expect("GET /v1/services/gateway");
    assert_eq!(one.status(), reqwest::StatusCode::OK);
    let one: Value = one.json().await.expect("service JSON");
    assert_eq!(one["healthState"], "healthy");
    assert_eq!(one["instanceKind"], "managed");

    let launch: Value = serde_json::from_slice(
        &fs::read(
            supervisor
                .gateway_data_dir
                .join("gateway-fixture-launch.json"),
        )
        .expect("fixture launch metadata"),
    )
    .expect("launch metadata JSON");
    assert_eq!(
        launch["argv"][0],
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests")
            .join("fixtures")
            .join("gateway-fixture.mjs")
            .to_string_lossy()
            .as_ref()
    );
    assert_eq!(launch["port"], supervisor.gateway_port);
    assert_eq!(launch["host"], "0.0.0.0");
    assert_eq!(
        launch["dataDir"],
        supervisor.gateway_data_dir.to_string_lossy().as_ref()
    );
    assert!(
        launch["webDistDir"]
            .as_str()
            .unwrap_or("")
            .ends_with("web-dist")
    );
    assert_eq!(launch["nodeEnv"], "production");
    assert_eq!(launch["supervised"], "1");
    assert!(launch["instanceId"].as_str().unwrap_or("").len() >= 32);
    assert_eq!(one["instanceId"], launch["instanceId"]);
}

#[tokio::test]
async fn supervisor_exit_closes_the_gateway_job_and_its_descendant_tree() {
    let supervisor = RunningSupervisor::start_with(SupervisorOptions {
        fixture_mode: "tree",
        ..SupervisorOptions::default()
    });
    let port = supervisor.port();
    let token = supervisor.token();
    let client = reqwest::Client::new();
    wait_for_gateway_health(&client, port, &token, "healthy").await;

    let launch: Value = serde_json::from_slice(
        &fs::read(
            supervisor
                .gateway_data_dir
                .join("gateway-fixture-launch.json"),
        )
        .expect("tree fixture launch metadata"),
    )
    .expect("tree launch metadata JSON");
    let gateway_pid = launch["pid"].as_u64().expect("gateway pid") as u32;
    let grandchild_pid = launch["grandchildPid"].as_u64().expect("grandchild pid") as u32;
    assert!(process_exists(gateway_pid));
    assert!(process_exists(grandchild_pid));

    drop(supervisor);
    wait_for_process_exit(gateway_pid).await;
    wait_for_process_exit(grandchild_pid).await;
}

#[tokio::test]
async fn three_failures_are_required_before_gateway_becomes_unhealthy() {
    let supervisor = RunningSupervisor::start_with(SupervisorOptions {
        fixture_mode: "invalid-identity",
        ..SupervisorOptions::default()
    });
    let port = supervisor.port();
    let token = supervisor.token();
    let client = reqwest::Client::new();
    let mut websocket = connect_events(port, &token, Some(0)).await;
    assert_eq!(next_json(&mut websocket).await["type"], "snapshot");

    let mut evidence_states = Vec::new();
    let mut health_events = 0_u32;
    for _ in 0..120 {
        let envelope = next_json(&mut websocket).await;
        if envelope["type"] == "service.event"
            && envelope["payload"]["serviceId"] == "gateway"
            && envelope["payload"]["kind"] == "health"
            && envelope["payload"]["healthState"] == "unhealthy"
        {
            health_events += 1;
        }
        if envelope["type"] != "service.observation"
            || envelope["payload"]["serviceId"] != "gateway"
        {
            continue;
        }
        let failure_count = envelope["payload"]["healthEvidence"]["consecutiveFailures"]
            .as_u64()
            .unwrap_or(0);
        if (1..=3).contains(&failure_count) {
            evidence_states.push((
                failure_count,
                envelope["payload"]["healthState"].clone(),
                envelope["payload"]["failureCategory"].clone(),
            ));
        }
        if failure_count >= 3 {
            break;
        }
    }

    assert_eq!(evidence_states[0].0, 1);
    assert_eq!(evidence_states[0].1, "unknown");
    assert_eq!(evidence_states[0].2, Value::Null);
    assert_eq!(evidence_states[1].0, 2);
    assert_eq!(evidence_states[1].1, "unknown");
    assert_eq!(evidence_states[1].2, Value::Null);
    assert_eq!(evidence_states[2].0, 3);
    assert_eq!(evidence_states[2].1, "unhealthy");
    assert_eq!(evidence_states[2].2, "gateway_invalid_response");
    assert_eq!(health_events, 1);

    let observation: Value = client
        .get(format!("http://127.0.0.1:{port}/v1/services/gateway"))
        .bearer_auth(&token)
        .header(PROTOCOL_HEADER, "1")
        .send()
        .await
        .expect("GET failed Gateway observation")
        .json()
        .await
        .expect("Gateway observation JSON");
    assert_eq!(observation["lifecycleState"], "running");
    assert_eq!(observation["healthState"], "unhealthy");
    assert_eq!(observation["failureCategory"], "gateway_invalid_response");
}

#[tokio::test]
async fn unhealthy_gateway_tracks_the_latest_failure_category() {
    let supervisor = RunningSupervisor::start_with(SupervisorOptions {
        fixture_mode: "invalid-identity",
        health_timeout_ms: 100,
        health_stale_ms: 2_000,
        ..SupervisorOptions::default()
    });
    let port = supervisor.port();
    let token = supervisor.token();
    let client = reqwest::Client::new();
    wait_for_gateway_health(&client, port, &token, "unhealthy").await;

    supervisor.set_fixture_mode("hang");
    for _ in 0..120 {
        let observation = get_gateway(&client, port, &token).await;
        if observation["healthEvidence"]["failureCategory"] == "gateway_unreachable" {
            assert_eq!(observation["healthState"], "unhealthy");
            assert_eq!(observation["failureCategory"], "gateway_unreachable");
            return;
        }
        sleep(Duration::from_millis(50)).await;
    }
    panic!("Gateway unhealthy failure category did not track unreachable probes");
}

#[tokio::test]
async fn stale_health_evidence_becomes_unknown_without_hiding_the_running_process() {
    let supervisor = RunningSupervisor::start_with(SupervisorOptions {
        health_timeout_ms: 1_000,
        health_stale_ms: 250,
        ..SupervisorOptions::default()
    });
    let port = supervisor.port();
    let token = supervisor.token();
    let client = reqwest::Client::new();
    wait_for_gateway_health(&client, port, &token, "healthy").await;

    let mut websocket = connect_events(port, &token, Some(0)).await;
    let first = next_json(&mut websocket).await;
    let mut last_sequence = first["sequence"].as_u64().expect("snapshot sequence");
    supervisor.set_fixture_mode("hang");

    let mut stale_event = None;
    for _ in 0..120 {
        let envelope = next_json(&mut websocket).await;
        let sequence = envelope["sequence"].as_u64().expect("event sequence");
        assert!(sequence > last_sequence);
        last_sequence = sequence;
        if envelope["type"] == "service.event"
            && envelope["payload"]["serviceId"] == "gateway"
            && envelope["payload"]["kind"] == "health"
            && envelope["payload"]["healthState"] == "unknown"
            && envelope["payload"]["message"]
                .as_str()
                .unwrap_or_default()
                .contains("stale")
        {
            stale_event = Some(envelope);
            break;
        }
    }
    let stale_event = stale_event.expect("stale threshold should emit a health Service Event");
    assert_eq!(stale_event["payload"]["failureCategory"], Value::Null);

    let observation = get_gateway(&client, port, &token).await;
    assert_eq!(observation["lifecycleState"], "running");
    assert_eq!(observation["healthState"], "unknown");
    assert_eq!(observation["failureCategory"], Value::Null);
    assert_eq!(observation["instanceKind"], "managed");
    assert!(observation["instanceId"].as_str().unwrap_or("").len() >= 32);
    assert_eq!(observation["healthEvidence"]["result"], "healthy");
}

async fn connect_events(
    port: u16,
    token: &str,
    after: Option<u64>,
) -> tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>> {
    let query = after
        .map(|cursor| format!("?after={cursor}"))
        .unwrap_or_default();
    let mut request = format!("ws://127.0.0.1:{port}/v1/events{query}")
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

#[tokio::test]
async fn unexpected_gateway_exit_emits_an_ordered_process_event_and_clears_managed_identity() {
    let supervisor = RunningSupervisor::start();
    let port = supervisor.port();
    let token = supervisor.token();
    let client = reqwest::Client::new();
    wait_for_gateway_health(&client, port, &token, "healthy").await;

    let mut websocket = connect_events(port, &token, Some(0)).await;
    let first = next_json(&mut websocket).await;
    let mut last_sequence = first["sequence"].as_u64().expect("snapshot sequence");
    supervisor.set_fixture_mode("exit");

    let mut exit_event = None;
    for _ in 0..120 {
        let envelope = next_json(&mut websocket).await;
        let sequence = envelope["sequence"].as_u64().expect("event sequence");
        assert!(sequence > last_sequence);
        last_sequence = sequence;
        if envelope["type"] == "service.event"
            && envelope["payload"]["serviceId"] == "gateway"
            && envelope["payload"]["kind"] == "process"
            && envelope["payload"]["lifecycleState"] == "failed"
        {
            exit_event = Some(envelope);
            break;
        }
    }
    let exit_event = exit_event.expect("unexpected exit should emit a process Service Event");
    assert_eq!(exit_event["payload"]["healthState"], "unknown");
    assert_eq!(
        exit_event["payload"]["failureCategory"],
        "gateway_unreachable"
    );
    assert!(
        exit_event["payload"]["message"]
            .as_str()
            .unwrap_or_default()
            .contains("exit code 17")
    );

    sleep(Duration::from_millis(150)).await;
    let observation = get_gateway(&client, port, &token).await;
    assert_eq!(observation["lifecycleState"], "failed");
    assert_eq!(observation["healthState"], "unknown");
    assert_eq!(observation["desiredState"], "running");
    assert_eq!(observation["failureCategory"], "gateway_unreachable");
    assert_eq!(observation["instanceKind"], Value::Null);
    assert_eq!(observation["instanceId"], Value::Null);
}

#[tokio::test]
async fn observation_routes_remain_failure_closed_for_auth_origin_and_protocol() {
    let supervisor = RunningSupervisor::start();
    let port = supervisor.port();
    let token = supervisor.token();
    let client = reqwest::Client::new();
    let services_url = format!("http://127.0.0.1:{port}/v1/services");

    let missing = client
        .get(&services_url)
        .send()
        .await
        .expect("missing-auth request");
    assert_eq!(missing.status(), reqwest::StatusCode::UNAUTHORIZED);
    assert_eq!(
        missing.json::<Value>().await.expect("missing-auth body")["error"]["code"],
        "not_authorized"
    );

    let wrong = client
        .get(&services_url)
        .bearer_auth("wrong-token")
        .header(PROTOCOL_HEADER, "1")
        .send()
        .await
        .expect("wrong-token request");
    assert_eq!(wrong.status(), reqwest::StatusCode::UNAUTHORIZED);

    let origin = client
        .get(&services_url)
        .bearer_auth(&token)
        .header(PROTOCOL_HEADER, "1")
        .header("origin", "https://example.com")
        .send()
        .await
        .expect("origin request");
    assert_eq!(origin.status(), reqwest::StatusCode::FORBIDDEN);

    let protocol = client
        .get(&services_url)
        .bearer_auth(&token)
        .header(PROTOCOL_HEADER, "2")
        .send()
        .await
        .expect("protocol request");
    assert_eq!(protocol.status(), reqwest::StatusCode::UPGRADE_REQUIRED);
    assert_eq!(
        protocol.json::<Value>().await.expect("protocol body")["error"]["code"],
        "protocol_incompatible"
    );

    let unknown = client
        .get(format!("http://127.0.0.1:{port}/v1/services/not-a-service"))
        .bearer_auth(&token)
        .header(PROTOCOL_HEADER, "1")
        .send()
        .await
        .expect("unknown service request");
    assert_eq!(unknown.status(), reqwest::StatusCode::NOT_FOUND);
    assert_eq!(
        unknown.json::<Value>().await.expect("unknown service body")["error"]["code"],
        "service_not_found"
    );

    let mut origin_request = format!("ws://127.0.0.1:{port}/v1/events")
        .into_client_request()
        .expect("origin websocket request");
    origin_request
        .headers_mut()
        .insert("authorization", format!("Bearer {token}").parse().unwrap());
    origin_request
        .headers_mut()
        .insert(PROTOCOL_HEADER, "1".parse().unwrap());
    origin_request
        .headers_mut()
        .insert("origin", "https://example.com".parse().unwrap());
    match connect_async(origin_request).await {
        Err(tokio_tungstenite::tungstenite::Error::Http(response)) => {
            assert_eq!(response.status(), reqwest::StatusCode::FORBIDDEN);
        }
        other => panic!("origin WebSocket should fail closed, got {other:?}"),
    }
}

#[cfg(windows)]
fn process_exists(pid: u32) -> bool {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};

    let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    if process.is_null() {
        false
    } else {
        unsafe { CloseHandle(process) };
        true
    }
}

#[cfg(not(windows))]
fn process_exists(_pid: u32) -> bool {
    false
}

async fn wait_for_process_exit(pid: u32) {
    for _ in 0..100 {
        if !process_exists(pid) {
            return;
        }
        sleep(Duration::from_millis(50)).await;
    }
    panic!("process {pid} remained alive outside Supervisor ownership");
}

async fn wait_for_gateway_health(client: &reqwest::Client, port: u16, token: &str, expected: &str) {
    for _ in 0..120 {
        let observation = get_gateway(client, port, token).await;
        if observation["healthState"] == expected {
            return;
        }
        sleep(Duration::from_millis(50)).await;
    }
    panic!("Gateway did not reach health state {expected}");
}

async fn get_gateway(client: &reqwest::Client, port: u16, token: &str) -> Value {
    let response = client
        .get(format!("http://127.0.0.1:{port}/v1/services/gateway"))
        .bearer_auth(token)
        .header(PROTOCOL_HEADER, "1")
        .send()
        .await
        .expect("GET /v1/services/gateway");
    assert_eq!(response.status(), reqwest::StatusCode::OK);
    response.json().await.expect("Gateway observation JSON")
}

async fn next_json(
    websocket: &mut tokio_tungstenite::WebSocketStream<
        tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>,
    >,
) -> Value {
    loop {
        let message = tokio::time::timeout(Duration::from_secs(2), websocket.next())
            .await
            .expect("timed out waiting for websocket event")
            .expect("websocket closed")
            .expect("websocket message");
        match message {
            Message::Text(text) => return serde_json::from_str(text.as_ref()).expect("event JSON"),
            Message::Ping(_) | Message::Pong(_) => {}
            other => panic!("unexpected websocket message: {other:?}"),
        }
    }
}
