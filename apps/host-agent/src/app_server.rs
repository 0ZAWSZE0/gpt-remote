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
use tokio::time::{Duration, sleep, timeout};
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
    shutdown_tx: Mutex<Option<oneshot::Sender<()>>>,
    pending: Arc<Mutex<HashMap<u64, oneshot::Sender<PendingResult>>>>,
    server_request_ids: Arc<Mutex<HashMap<String, Value>>>,
    next_id: AtomicU64,
    user_agent: Arc<Mutex<Option<String>>>,
    server_capabilities: Arc<Mutex<Option<Value>>>,
    _child: Arc<Mutex<Child>>,
    _job: AppServerJob,
}

impl AppServer {
    pub async fn start(codex_command: &str) -> Result<(Arc<Self>, broadcast::Receiver<AppEvent>)> {
        let mut command = build_command(codex_command, "app-server");
        #[cfg(windows)]
        {
            use windows_sys::Win32::System::Threading::CREATE_SUSPENDED;
            command.creation_flags(CREATE_SUSPENDED);
        }
        command
            .arg("--listen")
            .arg("stdio://")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        let mut child = command.spawn().context("spawn codex app-server")?;
        let job = AppServerJob::create_and_assign(&child)?;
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
        let (shutdown_tx, mut shutdown_rx) = oneshot::channel::<()>();
        let pending = Arc::new(Mutex::new(
            HashMap::<u64, oneshot::Sender<PendingResult>>::new(),
        ));
        let server_request_ids = Arc::new(Mutex::new(HashMap::<String, Value>::new()));
        let (event_tx, event_rx) = broadcast::channel::<AppEvent>(4096);

        tokio::spawn(async move {
            let mut stdin = stdin;
            loop {
                tokio::select! {
                    _ = &mut shutdown_rx => break,
                    message = writer_rx.recv() => {
                        let Some(message) = message else {
                            break;
                        };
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
            pending_for_reader.lock().await.clear();
        });

        tokio::spawn(async move {
            let mut lines = BufReader::new(stderr).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                debug!(target: "app_server_stderr", "{line}");
            }
        });

        let child = Arc::new(Mutex::new(child));
        let child_for_exit = Arc::clone(&child);
        let events_for_exit = event_tx.clone();
        tokio::spawn(async move {
            loop {
                let status = {
                    let mut child = child_for_exit.lock().await;
                    match child.try_wait() {
                        Ok(status) => status,
                        Err(error) => {
                            error!(%error, "failed to inspect app-server process");
                            None
                        }
                    }
                };
                if let Some(status) = status {
                    let _ = events_for_exit.send(AppEvent::Exited {
                        status: status.to_string(),
                    });
                    break;
                }
                sleep(Duration::from_millis(100)).await;
            }
        });

        let server = Arc::new(Self {
            writer_tx,
            shutdown_tx: Mutex::new(Some(shutdown_tx)),
            pending,
            server_request_ids,
            next_id: AtomicU64::new(1),
            user_agent: Arc::new(Mutex::new(None)),
            server_capabilities: Arc::new(Mutex::new(None)),
            _child: child,
            _job: job,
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
            .map(ToString::to_string);
        let server_capabilities = initialize.get("capabilities").cloned();
        *server.user_agent.lock().await = user_agent;
        *server.server_capabilities.lock().await = server_capabilities;
        let user_agent = server.user_agent();
        info!(
            user_agent = user_agent.as_deref().unwrap_or("unknown"),
            "app-server initialized"
        );
        Ok((server, event_rx))
    }

    pub fn user_agent(&self) -> Option<String> {
        self.user_agent
            .try_lock()
            .expect("app-server user agent lock poisoned")
            .clone()
    }

    pub fn server_capabilities(&self) -> Option<Value> {
        self.server_capabilities
            .try_lock()
            .expect("app-server capabilities lock poisoned")
            .clone()
    }

    pub async fn request_shutdown(&self) -> Result<()> {
        let shutdown = self
            .shutdown_tx
            .lock()
            .await
            .take()
            .context("app-server shutdown was already requested")?;
        shutdown
            .send(())
            .map_err(|()| anyhow!("app-server writer task is no longer available"))
    }

    pub async fn is_running(&self) -> Result<bool> {
        let mut child = self._child.lock().await;
        Ok(child
            .try_wait()
            .context("query app-server process status")?
            .is_none())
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

#[cfg(windows)]
struct AppServerJob {
    handle: usize,
}

#[cfg(windows)]
impl AppServerJob {
    fn create_and_assign(child: &Child) -> Result<Self> {
        use std::ffi::c_void;
        use std::mem::{size_of, zeroed};
        use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
        use windows_sys::Win32::System::JobObjects::{
            AssignProcessToJobObject, CreateJobObjectW, IsProcessInJob,
            JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
            JobObjectExtendedLimitInformation, SetInformationJobObject,
        };

        let job = unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) };
        if job.is_null() {
            return Err(std::io::Error::last_os_error())
                .context("create app-server Windows Job Object");
        }
        let mut information: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = unsafe { zeroed() };
        information.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        let configured = unsafe {
            SetInformationJobObject(
                job,
                JobObjectExtendedLimitInformation,
                &information as *const _ as *const c_void,
                size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            )
        };
        if configured == 0 {
            unsafe { CloseHandle(job) };
            return Err(std::io::Error::last_os_error())
                .context("configure app-server Windows Job Object");
        }

        let process = child
            .raw_handle()
            .ok_or_else(|| anyhow!("app-server process handle is unavailable"))?
            as HANDLE;
        if unsafe { AssignProcessToJobObject(job, process) } == 0 {
            unsafe { CloseHandle(job) };
            return Err(std::io::Error::last_os_error())
                .context("assign app-server to its Host Agent Job Object");
        }
        let mut in_job = 0;
        if unsafe { IsProcessInJob(process, job, &mut in_job) } == 0 || in_job == 0 {
            unsafe { CloseHandle(job) };
            return Err(anyhow!("app-server did not join its Host Agent Job Object"));
        }
        let process_id = child
            .id()
            .ok_or_else(|| anyhow!("app-server process ID is unavailable"))?;
        if let Err(error) = resume_process_threads(process_id) {
            unsafe { CloseHandle(job) };
            return Err(error).context("resume app-server after Job Object assignment");
        }
        Ok(Self {
            handle: job as usize,
        })
    }
}

#[cfg(windows)]
impl Drop for AppServerJob {
    fn drop(&mut self) {
        unsafe {
            windows_sys::Win32::Foundation::CloseHandle(
                self.handle as windows_sys::Win32::Foundation::HANDLE,
            );
        }
    }
}

#[cfg(windows)]
fn resume_process_threads(process_id: u32) -> Result<()> {
    use std::mem::{size_of, zeroed};
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, TH32CS_SNAPTHREAD, THREADENTRY32, Thread32First, Thread32Next,
    };
    use windows_sys::Win32::System::Threading::{OpenThread, ResumeThread, THREAD_SUSPEND_RESUME};

    let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0) };
    if snapshot == INVALID_HANDLE_VALUE {
        return Err(std::io::Error::last_os_error())
            .context("snapshot app-server threads before resume");
    }

    let result = (|| {
        let mut entry: THREADENTRY32 = unsafe { zeroed() };
        entry.dwSize = size_of::<THREADENTRY32>() as u32;
        let mut has_entry = unsafe { Thread32First(snapshot, &mut entry) };
        let mut resumed = false;
        while has_entry != 0 {
            if entry.th32OwnerProcessID == process_id {
                let thread = unsafe { OpenThread(THREAD_SUSPEND_RESUME, 0, entry.th32ThreadID) };
                if thread.is_null() {
                    return Err(std::io::Error::last_os_error())
                        .context("open suspended app-server thread");
                }
                let resume_result = unsafe { ResumeThread(thread) };
                let resume_error = std::io::Error::last_os_error();
                unsafe { CloseHandle(thread) };
                if resume_result == u32::MAX {
                    return Err(resume_error).context("resume suspended app-server thread");
                }
                resumed = true;
            }
            has_entry = unsafe { Thread32Next(snapshot, &mut entry) };
        }
        if !resumed {
            return Err(anyhow!("suspended app-server has no resumable thread"));
        }
        Ok(())
    })();

    unsafe { CloseHandle(snapshot) };
    result
}

#[cfg(not(windows))]
struct AppServerJob;

#[cfg(not(windows))]
impl AppServerJob {
    fn create_and_assign(_child: &Child) -> Result<Self> {
        Ok(Self)
    }
}

fn build_command(codex_command: &str, subcommand: &str) -> Command {
    #[cfg(windows)]
    let mut command = {
        if codex_command.to_ascii_lowercase().ends_with(".exe") {
            let mut command = Command::new(codex_command);
            command.arg(subcommand);
            command
        } else {
            let mut command = Command::new("cmd.exe");
            command.args(["/C", codex_command, subcommand]);
            command
        }
    };
    #[cfg(not(windows))]
    let mut command = {
        let mut command = Command::new(codex_command);
        command.arg(subcommand);
        command
    };

    // Nested Codex must inherit the Owner profile, not the Host Agent control capability.
    command
        .env_remove("GPT_REMOTE_MANAGEMENT_PORT")
        .env_remove("GPT_REMOTE_MANAGEMENT_TOKEN")
        .env_remove("GPT_REMOTE_SUPERVISED")
        .env_remove("GPT_REMOTE_INSTANCE_ID");
    command
}
