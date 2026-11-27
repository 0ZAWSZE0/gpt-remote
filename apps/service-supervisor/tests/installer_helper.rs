use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use tempfile::TempDir;

struct FreshFixture {
    _root: TempDir,
    install_root: PathBuf,
    data_root: PathBuf,
    local_app_data: PathBuf,
    version_root: PathBuf,
    result_path: PathBuf,
    request_path: PathBuf,
}

impl FreshFixture {
    fn new() -> Self {
        let root = tempfile::tempdir().expect("fixture root");
        let install_root = root.path().join("Programs/GPT Remote Operations");
        let data_root = root.path().join("local/GPT Remote Operations");
        let local_app_data = root.path().join("local");
        let version_root = install_root.join("versions/0.1.0");
        fs::create_dir_all(&version_root).unwrap();
        fs::create_dir_all(&data_root).unwrap();
        let result_dir = root.path().join("result");
        fs::create_dir_all(&result_dir).unwrap();
        let mut artifacts = Vec::new();
        for (relative, bytes) in [
            (
                "gpt-remote-service-supervisor.exe",
                b"supervisor".as_slice(),
            ),
            ("gpt-remote-operations-recovery.exe", b"recovery".as_slice()),
            ("gpt_remote_operations.exe", b"app".as_slice()),
            ("node/node.exe", b"node".as_slice()),
            ("gateway/dist/index.js", b"gateway".as_slice()),
        ] {
            let path = version_root.join(relative);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, bytes).unwrap();
            artifacts.push(json!({
                "path": relative.replace('\\', "/"),
                "size": bytes.len(),
                "sha256": sha256(bytes)
            }));
        }
        let manifest = json!({
            "schemaVersion": 1,
            "productId": "GPTRemote.Operations",
            "productName": "GPT Remote Operations",
            "version": "0.1.0",
            "protocolMajor": 1,
            "nodeVersion": "22.23.5",
            "nodeArchiveSha256": "4a191082e9706866830379d577d2cc8a50c776fcd9436a8d061b063ed0d9a0e3",
            "supervisorSchemaVersion": 7,
            "gatewayMigrations": [{
                "tag": "0000_initial",
                "sha256": "1111111111111111111111111111111111111111111111111111111111111111"
            }],
            "artifacts": artifacts
        });
        write_json(&version_root.join("install-manifest.json"), &manifest);
        Self {
            _root: root,
            install_root,
            data_root,
            local_app_data,
            version_root,
            result_path: result_dir.join("preflight-result.json"),
            request_path: result_dir.join("preflight-request.json"),
        }
    }

    fn write_request(&self, manifest_path: &Path) {
        write_json(
            &self.request_path,
            &json!({
                "installRoot": self.install_root,
                "dataRoot": self.data_root,
                "newVersionRoot": self.version_root,
                "newManifestPath": manifest_path,
                "backupRoot": self.data_root.join("backups"),
                "resultPath": self.result_path,
                "migrationSource": null,
                "migrationConfirmed": false
            }),
        );
    }

    fn run(&self) -> std::process::Output {
        Command::new(env!("CARGO_BIN_EXE_gpt-remote-operations-recovery"))
            .arg("preflight-upgrade")
            .arg(&self.request_path)
            .env("LOCALAPPDATA", &self.local_app_data)
            .output()
            .expect("run recovery helper")
    }

    fn result(&self) -> Value {
        serde_json::from_slice(&fs::read(&self.result_path).expect("helper result")).unwrap()
    }
}

fn sha256(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn write_json(path: &Path, value: &Value) {
    fs::write(path, serde_json::to_vec_pretty(value).unwrap()).unwrap();
}

#[test]
fn helper_preflight_accepts_a_complete_fresh_package_without_activating_it() {
    let fixture = FreshFixture::new();
    fixture.write_request(&fixture.version_root.join("install-manifest.json"));

    let output = fixture.run();

    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let result = fixture.result();
    assert_eq!(result["code"], "preflight_passed");
    assert_eq!(result["state"], "validated");
    assert!(!fixture.install_root.join("active-version.json").exists());
    assert!(fixture.result_path.with_extension("txt").is_file());
}

#[test]
fn helper_preflight_refuses_incompatible_protocol_before_activation() {
    let fixture = FreshFixture::new();
    let manifest_path = fixture.version_root.join("install-manifest.json");
    let mut manifest: Value = serde_json::from_slice(&fs::read(&manifest_path).unwrap()).unwrap();
    manifest["protocolMajor"] = json!(2);
    write_json(&manifest_path, &manifest);
    fixture.write_request(&manifest_path);

    let output = fixture.run();

    assert!(!output.status.success());
    let result = fixture.result();
    assert_eq!(result["code"], "protocol_major_incompatible");
    assert!(
        result["remediation"].as_str().unwrap().contains("bridge")
            || result["remediation"]
                .as_str()
                .unwrap()
                .contains("newer suite")
    );
    assert!(!fixture.install_root.join("active-version.json").exists());
}

struct ProcessFixture {
    _root: TempDir,
    supervisor: std::process::Child,
    runtime_dir: PathBuf,
    local_app_data: PathBuf,
    gateway_pid: u32,
    grandchild_pid: u32,
}

impl ProcessFixture {
    fn start() -> Self {
        let root = tempfile::tempdir().expect("process fixture root");
        let runtime_dir = root.path().join("runtime");
        let data_dir = root.path().join("operations-data");
        let gateway_data = root.path().join("gateway-data");
        let local_app_data = root.path().join("local");
        fs::create_dir_all(data_dir.join("data")).unwrap();
        fs::create_dir_all(&gateway_data).unwrap();
        fs::create_dir_all(&local_app_data).unwrap();
        let database = rusqlite::Connection::open(data_dir.join("data/supervisor.db")).unwrap();
        database
            .execute_batch(
                "CREATE TABLE service_desired_state (
                    service_id TEXT PRIMARY KEY,
                    desired_state TEXT NOT NULL,
                    updated_at_ms INTEGER NOT NULL
                );
                INSERT INTO service_desired_state VALUES ('gateway', 'running', 1);
                INSERT INTO service_desired_state VALUES ('host-agent', 'stopped', 2);",
            )
            .unwrap();
        drop(database);
        let fixture_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
        let gateway_port = free_port();
        let management_port = free_port();
        let mut supervisor = Command::new(env!("CARGO_BIN_EXE_gpt-remote-service-supervisor"));
        supervisor
            .env("GPT_REMOTE_OPERATIONS_RUNTIME_DIR", &runtime_dir)
            .env("GPT_REMOTE_OPERATIONS_DATA_DIR", data_dir)
            .env(
                "GPT_REMOTE_OPERATIONS_GATEWAY_ENTRYPOINT",
                fixture_dir.join("gateway-fixture.mjs"),
            )
            .env("GPT_REMOTE_OPERATIONS_GATEWAY_DATA_DIR", &gateway_data)
            .env(
                "GPT_REMOTE_OPERATIONS_GATEWAY_WEB_DIST",
                runtime_dir.join("web-dist"),
            )
            .env(
                "GPT_REMOTE_OPERATIONS_GATEWAY_PORT",
                gateway_port.to_string(),
            )
            .env("GPT_REMOTE_OPERATIONS_NODE", "node")
            .env("GPT_REMOTE_OPERATIONS_HOST_AGENT_PROGRAM", "node")
            .env(
                "GPT_REMOTE_OPERATIONS_HOST_AGENT_ENTRYPOINT",
                fixture_dir.join("host-agent-fixture.mjs"),
            )
            .env(
                "GPT_REMOTE_OPERATIONS_HOST_AGENT_MANAGEMENT_PORT",
                management_port.to_string(),
            )
            .env(
                "GPT_REMOTE_OPERATIONS_HOST_AGENT_DATA_DIR",
                runtime_dir.join("host-data"),
            )
            .env("GPT_REMOTE_OPERATIONS_CODEX_PATH", "codex")
            .env("GPT_REMOTE_OPERATIONS_HEALTH_INTERVAL_MS", "30")
            .env("GPT_REMOTE_OPERATIONS_HEALTH_TIMEOUT_MS", "150")
            .env("GPT_REMOTE_OPERATIONS_HEALTH_STALE_MS", "1500")
            .env("GPT_REMOTE_OPERATIONS_START_TIMEOUT_MS", "2000")
            .env("GPT_REMOTE_OPERATIONS_STOP_TIMEOUT_MS", "500")
            .env("GPT_REMOTE_FIXTURE_MODE", "tree")
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::piped());
        let supervisor = supervisor.spawn().expect("spawn supervisor fixture");
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        let launch_file = gateway_data.join("gateway-fixture-launch.json");
        loop {
            if launch_file.is_file() && runtime_dir.join("supervisor-session.json").is_file() {
                break;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "gateway fixture did not start"
            );
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        let launch: Value = serde_json::from_slice(&fs::read(launch_file).unwrap()).unwrap();
        let gateway_pid = launch["pid"].as_u64().unwrap() as u32;
        let grandchild_pid = launch["grandchildPid"].as_u64().unwrap() as u32;
        Self {
            _root: root,
            supervisor,
            runtime_dir,
            local_app_data,
            gateway_pid,
            grandchild_pid,
        }
    }

    fn shutdown_helper(&self) -> std::process::Output {
        Command::new(env!("CARGO_BIN_EXE_gpt-remote-operations-recovery"))
            .arg("shutdown")
            .env("GPT_REMOTE_OPERATIONS_RUNTIME_DIR", &self.runtime_dir)
            .env("LOCALAPPDATA", &self.local_app_data)
            .env("GPT_REMOTE_RECOVERY_SHUTDOWN_TIMEOUT_MS", "5000")
            .output()
            .expect("run helper shutdown")
    }
}

impl Drop for ProcessFixture {
    fn drop(&mut self) {
        let _ = self.supervisor.kill();
        let _ = self.supervisor.wait();
    }
}

fn free_port() -> u16 {
    std::net::TcpListener::bind(("127.0.0.1", 0))
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
}

fn process_exists(pid: u32) -> bool {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::Foundation::CloseHandle;
        use windows_sys::Win32::System::Threading::{
            OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
        };
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if process.is_null() {
            return false;
        }
        CloseHandle(process);
        true
    }
    #[cfg(not(windows))]
    {
        Path::new(&format!("/proc/{pid}")).exists()
    }
}

#[test]
fn helper_shutdown_waits_for_supervisor_and_managed_descendant_tree_exit() {
    let fixture = ProcessFixture::start();
    assert!(process_exists(fixture.gateway_pid));
    assert!(process_exists(fixture.grandchild_pid));

    let output = fixture.shutdown_helper();

    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(!fixture.runtime_dir.join("supervisor-session.json").exists());
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while process_exists(fixture.gateway_pid) || process_exists(fixture.grandchild_pid) {
        assert!(
            std::time::Instant::now() < deadline,
            "managed gateway fixture tree remained alive after graceful shutdown"
        );
        std::thread::sleep(std::time::Duration::from_millis(25));
    }
}

#[test]
fn helper_shutdown_timeout_never_force_kills_or_removes_the_descriptor() {
    use service_supervisor::control::{ControlAction, start_control_server_for_runtime};
    let root = tempfile::tempdir().unwrap();
    let runtime_dir = root.path().join("runtime");
    let local_app_data = root.path().join("local");
    fs::create_dir_all(&runtime_dir).unwrap();
    fs::create_dir_all(&local_app_data).unwrap();
    let instance_id = uuid::Uuid::new_v4().to_string();
    let (_server, mut actions) =
        start_control_server_for_runtime(instance_id.clone(), &runtime_dir).unwrap();
    write_json(
        &runtime_dir.join("supervisor-session.json"),
        &json!({
            "protocolVersion": "1.0.0",
            "protocolMajor": 1,
            "instanceId": instance_id,
            "pid": std::process::id(),
            "port": 9,
            "token": "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
            "startedAt": "2026-01-01T00:00:00.000Z"
        }),
    );

    let output = Command::new(env!("CARGO_BIN_EXE_gpt-remote-operations-recovery"))
        .arg("shutdown")
        .env("GPT_REMOTE_OPERATIONS_RUNTIME_DIR", &runtime_dir)
        .env("LOCALAPPDATA", &local_app_data)
        .env("GPT_REMOTE_RECOVERY_SHUTDOWN_TIMEOUT_MS", "150")
        .output()
        .expect("run helper shutdown timeout");

    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("No Force Stop was attempted") || stderr.contains("not force-killed"));
    assert!(runtime_dir.join("supervisor-session.json").exists());
    assert!(matches!(actions.try_recv(), Ok(ControlAction::Shutdown)));
}

#[test]
fn helper_migrates_wal_backed_gateway_data_without_touching_source() {
    let root = tempfile::tempdir().unwrap();
    let source = root.path().join("legacy-gateway-data");
    let data_root = root.path().join("local/GPT Remote Operations");
    let install_root = root.path().join("Programs/GPT Remote Operations");
    let version_root = install_root.join("versions/0.1.0");
    let local_app_data = root.path().join("local");
    fs::create_dir_all(&source).unwrap();
    fs::create_dir_all(&version_root).unwrap();
    assert!(!data_root.exists());
    let writer = rusqlite::Connection::open(source.join("gpt-remote.db")).unwrap();
    writer
        .execute_batch(
            "PRAGMA journal_mode = WAL;
             PRAGMA wal_autocheckpoint = 0;
             PRAGMA foreign_keys = ON;",
        )
        .unwrap();
    writer
        .execute_batch(include_str!("../../gateway/drizzle/0000_initial.sql"))
        .unwrap();
    writer
        .execute_batch(
            "CREATE TABLE __drizzle_migrations (
                id INTEGER PRIMARY KEY,
                hash TEXT NOT NULL,
                created_at INTEGER NOT NULL
            );
            INSERT INTO __drizzle_migrations(id, hash, created_at)
            VALUES (1, '1111111111111111111111111111111111111111111111111111111111111111', 1);
            PRAGMA wal_checkpoint(TRUNCATE);
            INSERT INTO settings(key, value) VALUES ('wal-only', 'present');",
        )
        .unwrap();
    fs::write(source.join("bootstrap-token"), b"fixture-token").unwrap();
    let manifest_path = version_root.join("install-manifest.json");
    write_json(
        &manifest_path,
        &json!({
            "schemaVersion": 1,
            "productId": "GPTRemote.Operations",
            "productName": "GPT Remote Operations",
            "version": "0.1.0",
            "protocolMajor": 1,
            "nodeVersion": "22.23.5",
            "nodeArchiveSha256": "4a191082e9706866830379d577d2cc8a50c776fcd9436a8d061b063ed0d9a0e3",
            "supervisorSchemaVersion": 7,
            "gatewayMigrations": [{
                "tag": "0000_initial",
                "sha256": "1111111111111111111111111111111111111111111111111111111111111111"
            }],
            "artifacts": []
        }),
    );
    let request_path = root.path().join("migration-request.json");
    let result_path = root.path().join("migration-result.json");
    write_json(
        &request_path,
        &json!({
            "sourceDir": source,
            "dataRoot": data_root,
            "confirmed": true,
            "manifestPath": manifest_path,
            "expectedMigrationHashes": [],
            "resultPath": result_path
        }),
    );
    let primary_before = sha256(&fs::read(source.join("gpt-remote.db")).unwrap());
    let wal_before = sha256(&fs::read(source.join("gpt-remote.db-wal")).unwrap());

    let output = Command::new(env!("CARGO_BIN_EXE_gpt-remote-operations-recovery"))
        .arg("migrate-gateway-data")
        .arg(&request_path)
        .env("LOCALAPPDATA", &local_app_data)
        .output()
        .unwrap();

    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(
        data_root.is_dir(),
        "migration helper must create the data root"
    );
    let result: Value = serde_json::from_slice(&fs::read(result_path).unwrap()).unwrap();
    assert_eq!(result["code"], "migration_complete");
    let destination =
        rusqlite::Connection::open(data_root.join("gateway-data/gpt-remote.db")).unwrap();
    let value: String = destination
        .query_row(
            "SELECT value FROM settings WHERE key = 'wal-only'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(value, "present");
    assert_eq!(
        sha256(&fs::read(source.join("gpt-remote.db")).unwrap()),
        primary_before
    );
    assert_eq!(
        sha256(&fs::read(source.join("gpt-remote.db-wal")).unwrap()),
        wal_before
    );
    drop(destination);
    drop(writer);
}

#[test]
fn helper_deletes_only_the_fixed_operations_data_root() {
    let root = tempfile::tempdir().unwrap();
    let local_app_data = root.path().join("local");
    let data_root = local_app_data.join("GPT Remote Operations");
    let install_root = root.path().join("Programs/GPT Remote Operations");
    let codex_home = root.path().join("profile/.codex");
    fs::create_dir_all(data_root.join("gateway-data")).unwrap();
    fs::create_dir_all(&install_root).unwrap();
    fs::create_dir_all(&codex_home).unwrap();
    fs::write(data_root.join("gateway-data/gpt-remote.db"), b"operations").unwrap();
    fs::write(codex_home.join("auth.json"), b"external").unwrap();
    let request_path = root.path().join("delete-request.json");
    let result_path = root.path().join("delete-result.json");
    write_json(
        &request_path,
        &json!({
            "dataRoot": data_root,
            "installRoot": install_root,
            "confirmed": true,
            "resultPath": result_path
        }),
    );

    let output = Command::new(env!("CARGO_BIN_EXE_gpt-remote-operations-recovery"))
        .arg("delete-operations-data")
        .arg(&request_path)
        .env("LOCALAPPDATA", &local_app_data)
        .output()
        .unwrap();

    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let result: Value = serde_json::from_slice(&fs::read(result_path).unwrap()).unwrap();
    assert_eq!(result["code"], "operations_data_deleted");
    assert!(!data_root.exists());
    assert!(install_root.exists());
    assert_eq!(fs::read(codex_home.join("auth.json")).unwrap(), b"external");
}

#[test]
fn helper_rejects_a_same_named_delete_target_outside_local_app_data() {
    let root = tempfile::tempdir().unwrap();
    let local_app_data = root.path().join("local");
    let data_root = root.path().join("victim/GPT Remote Operations");
    let install_root = root.path().join("Programs/GPT Remote Operations");
    fs::create_dir_all(&data_root).unwrap();
    fs::create_dir_all(&install_root).unwrap();
    let marker = data_root.join("must-remain.txt");
    fs::write(&marker, b"keep").unwrap();
    let request_path = root.path().join("delete-request.json");
    let result_path = root.path().join("delete-result.json");
    write_json(
        &request_path,
        &json!({
            "dataRoot": data_root,
            "installRoot": install_root,
            "confirmed": true,
            "resultPath": result_path
        }),
    );

    let output = Command::new(env!("CARGO_BIN_EXE_gpt-remote-operations-recovery"))
        .arg("delete-operations-data")
        .arg(&request_path)
        .env("LOCALAPPDATA", &local_app_data)
        .output()
        .unwrap();

    assert!(!output.status.success());
    let result: Value = serde_json::from_slice(&fs::read(result_path).unwrap()).unwrap();
    assert_eq!(result["code"], "operations_data_target_invalid");
    assert_eq!(fs::read(marker).unwrap(), b"keep");
}
