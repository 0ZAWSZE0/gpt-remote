use anyhow::{Context, Result, anyhow};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::process::Stdio;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, Command};
use tokio::sync::{Mutex, broadcast, mpsc, oneshot};
use tokio::time::{Duration, timeout};
use tracing::{debug, error, info, warn};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RpcError {
    pub code: i64,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub data: Option<Value>,
}

#[derive(Debug, Clone)]
pub enum AppEvent {
    Notification {
        method: String,
        params: Value,
    },
    ServerRequest {
        id: String,
        method: String,
        params: Value,
    },
    Exited {
        status: String,
    },
}

type PendingResult = Result<Value, RpcError>;

pub struct AppServer {
    writer_tx: mpsc::Sender<Value>,
    pending: Arc<Mutex<HashMap<u64, oneshot::Sender<PendingResult>>>>,
    server_request_ids: Arc<Mutex<HashMap<String, Value>>>,
    next_id: AtomicU64,
    event_tx: broadcast::Sender<AppEvent>,
    _child: Arc<Mutex<Child>>,
}

impl AppServer {
    pub async fn start(codex_command: &str) -> Result<Arc<Self>> {
        let mut command = build_command(codex_command, "app-server");
        command
            .arg("--listen")
            .arg("stdio://")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        let mut child = command.spawn().context("spawn codex app-server")?;
        let stdin = child.stdin.take().context("app-server stdin unavailable")?;
        let stdout = child
            .stdout
            .take()
            .context("app-server stdout unavailable")?;
        let stderr = child
            .stderr
            .take()
            .context("app-server stderr unavailable")?;

        let (writer_tx, mut writer_rx) = mpsc::channel::<Value>(512);
        let pending = Arc::new(Mutex::new(
            HashMap::<u64, oneshot::Sender<PendingResult>>::new(),
        ));
        let server_request_ids = Arc::new(Mutex::new(HashMap::<String, Value>::new()));
        let (event_tx, _) = broadcast::channel::<AppEvent>(4096);

        tokio::spawn(async move {
            let mut stdin = stdin;
            while let Some(message) = writer_rx.recv().await {
                let mut line = serde_json::to_vec(&message)?;
                line.push(b'\n');
                if let Err(error) = stdin.write_all(&line).await {
                    warn!(%error, "failed writing to app-server stdin");
                    break;
                }
                if let Err(error) = stdin.flush().await {
                    warn!(%error, "failed flushing app-server stdin");
                    break;
                }
            }
            Ok::<(), anyhow::Error>(())
        });

        let pending_for_reader = Arc::clone(&pending);
        let server_ids_for_reader = Arc::clone(&server_request_ids);
        let events_for_reader = event_tx.clone();
        tokio::spawn(async move {
            let mut lines = BufReader::new(stdout).lines();
            loop {
                match lines.next_line().await {
                    Ok(Some(line)) => {
                        if line.trim().is_empty() {
                            continue;
                        }
                        let message: Value = match serde_json::from_str(&line) {
                            Ok(value) => value,
                            Err(error) => {
                                warn!(%error, "invalid app-server JSON");
                                continue;
                            }
                        };
                        let id = message.get("id").cloned();
                        let method = message.get("method").and_then(Value::as_str);
                        if let (Some(id_value), Some(method_name)) = (id.clone(), method) {
                            let id_string = id_value
                                .as_str()
                                .map(ToString::to_string)
                                .unwrap_or_else(|| id_value.to_string());
                            server_ids_for_reader
                                .lock()
                                .await
                                .insert(id_string.clone(), id_value);
                            let params = message.get("params").cloned().unwrap_or(Value::Null);
                            let _ = events_for_reader.send(AppEvent::ServerRequest {
                                id: id_string,
                                method: method_name.to_string(),
                                params,
                            });
                            continue;
                        }
                        if let Some(id_value) = id {
                            if let Some(id) = id_value.as_u64() {
                                let sender = pending_for_reader.lock().await.remove(&id);
                                if let Some(sender) = sender {
                                    if let Some(error) = message.get("error") {
                                        let rpc_error = parse_rpc_error(error);
                                        let _ = sender.send(Err(rpc_error));
                                    } else {
                                        let _ = sender.send(Ok(message
                                            .get("result")
                                            .cloned()
                                            .unwrap_or(Value::Null)));
                                    }
                                }
                            }
                            continue;
                        }
                        if let Some(method_name) = method {
                            let params = message.get("params").cloned().unwrap_or(Value::Null);
                            let _ = events_for_reader.send(AppEvent::Notification {
                                method: method_name.to_string(),
                                params,
                            });
                        }
                    }
                    Ok(None) => break,
                    Err(error) => {
                        error!(%error, "failed reading app-server stdout");
                        break;
                    }
                }
            }
            let _ = events_for_reader.send(AppEvent::Exited {
                status: "app-server stdout closed".to_string(),
            });
        });

        tokio::spawn(async move {
            let mut lines = BufReader::new(stderr).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                debug!(target: "app_server_stderr", "{line}");
            }
        });

        let server = Arc::new(Self {
            writer_tx,
            pending,
            server_request_ids,
            next_id: AtomicU64::new(1),
            event_tx,
            _child: Arc::new(Mutex::new(child)),
        });

        let initialize = server
            .request(
                "initialize",
                json!({
                    "clientInfo": {
                        "name": "gpt-remote-host-agent",
                        "title": "GPT Remote Host Agent",
                        "version": env!("CARGO_PKG_VERSION")
                    },
                    "capabilities": {
                        "experimentalApi": true,
                        "requestAttestation": false,
                        "requiredHumanApproval": true
                    }
                }),
                Duration::from_secs(30),
            )
            .await
            .context("initialize app-server")?;
        let user_agent = initialize
            .get("userAgent")
            .and_then(Value::as_str)
            .unwrap_or("unknown");
        info!(user_agent, "app-server initialized");
        Ok(server)
    }

    pub fn subscribe(&self) -> broadcast::Receiver<AppEvent> {
        self.event_tx.subscribe()
    }

    pub async fn request(&self, method: &str, params: Value, wait: Duration) -> Result<Value> {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let (sender, receiver) = oneshot::channel();
        self.pending.lock().await.insert(id, sender);
        let message = json!({"id": id, "method": method, "params": params});
        self.writer_tx
            .send(message)
            .await
            .map_err(|_| anyhow!("app-server writer is closed"))?;
        match timeout(wait, receiver).await {
            Ok(Ok(Ok(result))) => Ok(result),
            Ok(Ok(Err(error))) => Err(anyhow!(
                "app-server error {}: {}",
                error.code,
                error.message
            )),
            Ok(Err(_)) => Err(anyhow!("app-server response channel closed")),
            Err(_) => {
                self.pending.lock().await.remove(&id);
                Err(anyhow!("app-server request timed out"))
            }
        }
    }

    pub async fn request_result(
        &self,
        method: &str,
        params: Value,
        wait: Duration,
    ) -> PendingResult {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let (sender, receiver) = oneshot::channel();
        self.pending.lock().await.insert(id, sender);
        let message = json!({"id": id, "method": method, "params": params});
        if self.writer_tx.send(message).await.is_err() {
            return Err(RpcError {
                code: -32001,
                message: "app-server writer is closed".to_string(),
                data: None,
            });
        }
        match timeout(wait, receiver).await {
            Ok(Ok(result)) => result,
            Ok(Err(_)) => Err(RpcError {
                code: -32002,
                message: "app-server response channel closed".to_string(),
                data: None,
            }),
            Err(_) => {
                self.pending.lock().await.remove(&id);
                Err(RpcError {
                    code: -32003,
                    message: "app-server request timed out".to_string(),
                    data: None,
                })
            }
        }
    }

    pub async fn send_server_response(
        &self,
        id: &str,
        result: Option<Value>,
        error: Option<RpcError>,
    ) -> Result<()> {
        let original_id = self
            .server_request_ids
            .lock()
            .await
            .remove(id)
            .unwrap_or_else(|| Value::String(id.to_string()));
        let message = if let Some(error) = error {
            json!({"id": original_id, "error": error})
        } else {
            json!({"id": original_id, "result": result.unwrap_or(Value::Null)})
        };
        self.writer_tx
            .send(message)
            .await
            .map_err(|_| anyhow!("app-server writer is closed"))
    }
}

fn parse_rpc_error(value: &Value) -> RpcError {
    RpcError {
        code: value.get("code").and_then(Value::as_i64).unwrap_or(-32000),
        message: value
            .get("message")
            .and_then(Value::as_str)
            .unwrap_or("app-server error")
            .to_string(),
        data: value.get("data").cloned(),
    }
}

fn build_command(codex_command: &str, subcommand: &str) -> Command {
    #[cfg(windows)]
    {
        if codex_command.to_ascii_lowercase().ends_with(".exe") {
            let mut command = Command::new(codex_command);
            command.arg(subcommand);
            command
        } else {
            let mut command = Command::new("cmd.exe");
            command.args(["/C", codex_command, subcommand]);
            command
        }
    }
    #[cfg(not(windows))]
    {
        let mut command = Command::new(codex_command);
        command.arg(subcommand);
        command
    }
}
