use anyhow::{Result, bail};
use serde::{Deserialize, Serialize};
use std::path::Path;

pub const CONTROL_PROTOCOL_VERSION: &str = "1.0.0";
pub const MAX_CONTROL_FRAME_BYTES: usize = 1024;

#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(
    tag = "type",
    rename_all = "snake_case",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum ControlRequest {
    Status,
    Shutdown { instance_id: String },
    Restart { instance_id: String },
}

impl ControlRequest {
    pub fn parse(frame: &[u8]) -> Result<Self> {
        if frame.is_empty() || frame.len() > MAX_CONTROL_FRAME_BYTES {
            bail!("control frame must contain 1-{MAX_CONTROL_FRAME_BYTES} bytes");
        }
        let request: Self = serde_json::from_slice(frame)?;
        match &request {
            Self::Status => {}
            Self::Shutdown { instance_id } | Self::Restart { instance_id } => {
                if instance_id.is_empty()
                    || instance_id.len() > 128
                    || !instance_id.bytes().all(|byte| {
                        byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b':' | b'-')
                    })
                {
                    bail!("control request instanceId is invalid");
                }
            }
        }
        Ok(request)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ControlAction {
    Shutdown,
    Restart,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ControlStatus {
    pub ok: bool,
    pub instance_id: String,
    pub code: String,
}

pub fn control_pipe_name() -> Result<String> {
    platform::control_pipe_name()
}

pub fn control_pipe_name_for_runtime(runtime_dir: &Path) -> Result<String> {
    platform::control_pipe_name_for_runtime(runtime_dir)
}

pub fn start_control_server(
    instance_id: impl Into<String>,
) -> Result<(
    ControlServer,
    tokio::sync::mpsc::UnboundedReceiver<ControlAction>,
)> {
    platform::start_control_server(instance_id.into(), platform::control_pipe_name()?)
}

pub fn start_control_server_for_runtime(
    instance_id: impl Into<String>,
    runtime_dir: &Path,
) -> Result<(
    ControlServer,
    tokio::sync::mpsc::UnboundedReceiver<ControlAction>,
)> {
    platform::start_control_server(
        instance_id.into(),
        platform::control_pipe_name_for_runtime(runtime_dir)?,
    )
}

pub struct ControlServer {
    _inner: platform::ControlServer,
}

impl ControlServer {
    pub fn start(
        instance_id: impl Into<String>,
        pipe_name: impl Into<String>,
    ) -> Result<(Self, tokio::sync::mpsc::UnboundedReceiver<ControlAction>)> {
        platform::start_control_server(instance_id.into(), pipe_name.into())
    }
}

pub struct ControlClient {
    inner: platform::ControlClient,
}

impl ControlClient {
    pub fn new(pipe_name: impl Into<String>) -> Result<Self> {
        Ok(Self {
            inner: platform::ControlClient::new(pipe_name.into())?,
        })
    }

    pub fn current_user() -> Result<Self> {
        Self::new(control_pipe_name()?)
    }

    pub async fn status(&self) -> Result<ControlStatus> {
        self.inner.request(ControlRequest::Status).await
    }

    pub async fn restart(&self, instance_id: &str) -> Result<ControlStatus> {
        self.inner
            .request(ControlRequest::Restart {
                instance_id: instance_id.to_string(),
            })
            .await
    }

    pub async fn shutdown(&self, instance_id: &str) -> Result<ControlStatus> {
        self.inner
            .request(ControlRequest::Shutdown {
                instance_id: instance_id.to_string(),
            })
            .await
    }
}

#[cfg(windows)]
mod platform {
    use super::{ControlAction, ControlRequest, ControlStatus, MAX_CONTROL_FRAME_BYTES};
    use crate::task_scheduler::current_user_sid;
    use anyhow::{Context, Result, bail};
    use std::ffi::OsStr;
    use std::mem::size_of;
    use std::os::windows::ffi::OsStrExt;
    use std::sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    };
    use std::thread;
    use std::time::Duration;
    use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};
    use windows_permissions::utilities::current_process_sid;
    use windows_permissions::{LocalBox, SecurityDescriptor};
    use windows_sys::Win32::Foundation::{
        CloseHandle, ERROR_FILE_NOT_FOUND, ERROR_PIPE_BUSY, ERROR_PIPE_CONNECTED, GENERIC_READ,
        GENERIC_WRITE, HANDLE, INVALID_HANDLE_VALUE,
    };
    use windows_sys::Win32::Security::SECURITY_ATTRIBUTES;
    use windows_sys::Win32::Storage::FileSystem::{
        CreateFileW, FILE_ATTRIBUTE_NORMAL, FlushFileBuffers, OPEN_EXISTING, PIPE_ACCESS_DUPLEX,
        ReadFile, WriteFile,
    };
    use windows_sys::Win32::System::Pipes::{
        ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, PIPE_READMODE_MESSAGE,
        PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_MESSAGE, PIPE_WAIT, PeekNamedPipe, WaitNamedPipeW,
    };

    pub fn control_pipe_name() -> Result<String> {
        let sid = current_user_sid()?;
        Ok(format!(
            r"\\.\pipe\GPTRemoteOperations.{}.supervisor-control",
            sid.replace(' ', "_")
        ))
    }

    pub fn control_pipe_name_for_runtime(runtime_dir: &std::path::Path) -> Result<String> {
        if let Some(pipe_name) = std::env::var_os("GPT_REMOTE_OPERATIONS_CONTROL_PIPE") {
            let pipe_name = pipe_name.to_string_lossy().to_string();
            if !pipe_name.starts_with(r"\\.\pipe\") || pipe_name.len() > 200 {
                bail!("GPT_REMOTE_OPERATIONS_CONTROL_PIPE is invalid");
            }
            return Ok(pipe_name);
        }
        let production_runtime_dir = std::env::var_os("LOCALAPPDATA").map(|root| {
            std::path::PathBuf::from(root)
                .join("GPT Remote Operations")
                .join("run")
        });
        if production_runtime_dir.as_deref() == Some(runtime_dir) {
            return control_pipe_name();
        }
        use std::hash::{Hash, Hasher};
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        runtime_dir.hash(&mut hasher);
        Ok(format!("{}.{:016x}", control_pipe_name()?, hasher.finish()))
    }

    pub struct ControlServer {
        stop: Arc<AtomicBool>,
    }

    pub struct ControlClient {
        pipe_name: String,
    }

    impl ControlClient {
        pub fn new(pipe_name: String) -> Result<Self> {
            if !pipe_name.starts_with(r"\\.\pipe\") {
                bail!("control pipe name must use the local named-pipe namespace");
            }
            Ok(Self { pipe_name })
        }

        pub async fn request(&self, request: ControlRequest) -> Result<ControlStatus> {
            let pipe_name = self.pipe_name.clone();
            tokio::task::spawn_blocking(move || request_blocking(&pipe_name, &request))
                .await
                .context("join fixed Supervisor control request")?
        }
    }

    pub fn start_control_server(
        instance_id: String,
        pipe_name: String,
    ) -> Result<(super::ControlServer, UnboundedReceiver<ControlAction>)> {
        let first_pipe = create_pipe(&pipe_name)?;
        let (sender, receiver) = unbounded_channel();
        let stop = Arc::new(AtomicBool::new(false));
        let thread_stop = stop.clone();
        thread::Builder::new()
            .name("supervisor-control-pipe".to_string())
            .spawn(move || {
                serve_pipe_loop(pipe_name, instance_id, first_pipe, sender, thread_stop);
            })
            .context("start fixed Supervisor control pipe thread")?;
        Ok((
            super::ControlServer {
                _inner: ControlServer { stop },
            },
            receiver,
        ))
    }

    impl Drop for ControlServer {
        fn drop(&mut self) {
            self.stop.store(true, Ordering::Release);
        }
    }

    fn serve_pipe_loop(
        pipe_name: String,
        instance_id: String,
        first_pipe: OwnedHandle,
        sender: UnboundedSender<ControlAction>,
        stop: Arc<AtomicBool>,
    ) {
        let mut pipe = Some(first_pipe);
        while !stop.load(Ordering::Acquire) {
            let current_pipe = match pipe.take() {
                Some(pipe) => pipe,
                None => match create_pipe(&pipe_name) {
                    Ok(pipe) => pipe,
                    Err(_) => break,
                },
            };
            unsafe {
                let connected = ConnectNamedPipe(current_pipe.raw(), std::ptr::null_mut());
                if connected == 0
                    && std::io::Error::last_os_error().raw_os_error()
                        != Some(ERROR_PIPE_CONNECTED as i32)
                {
                    let _ = DisconnectNamedPipe(current_pipe.raw());
                    pipe = Some(current_pipe);
                    continue;
                }
            }
            handle_connection(&current_pipe, &instance_id, &sender);
            unsafe {
                let _ = DisconnectNamedPipe(current_pipe.raw());
            }
        }
    }

    fn handle_connection(
        pipe: &OwnedHandle,
        instance_id: &str,
        sender: &UnboundedSender<ControlAction>,
    ) {
        let mut buffer = [0_u8; MAX_CONTROL_FRAME_BYTES + 1];
        let mut read = 0_u32;
        let read_ok = unsafe {
            ReadFile(
                pipe.raw(),
                buffer.as_mut_ptr().cast(),
                buffer.len() as u32,
                &mut read,
                std::ptr::null_mut(),
            )
        } != 0;
        let (response, action) = if !read_ok || read == 0 || read as usize > MAX_CONTROL_FRAME_BYTES
        {
            (
                ControlStatus {
                    ok: false,
                    instance_id: instance_id.to_string(),
                    code: "invalid_frame".to_string(),
                },
                None,
            )
        } else {
            match ControlRequest::parse(&buffer[..read as usize]) {
                Ok(ControlRequest::Status) => (
                    ControlStatus {
                        ok: true,
                        instance_id: instance_id.to_string(),
                        code: "status".to_string(),
                    },
                    None,
                ),
                Ok(ControlRequest::Restart {
                    instance_id: requested,
                }) if requested == instance_id => (
                    ControlStatus {
                        ok: true,
                        instance_id: instance_id.to_string(),
                        code: "accepted".to_string(),
                    },
                    Some(ControlAction::Restart),
                ),
                Ok(ControlRequest::Shutdown {
                    instance_id: requested,
                }) if requested == instance_id => (
                    ControlStatus {
                        ok: true,
                        instance_id: instance_id.to_string(),
                        code: "accepted".to_string(),
                    },
                    Some(ControlAction::Shutdown),
                ),
                Ok(ControlRequest::Restart { .. } | ControlRequest::Shutdown { .. }) => (
                    ControlStatus {
                        ok: false,
                        instance_id: instance_id.to_string(),
                        code: "stale_instance".to_string(),
                    },
                    None,
                ),
                Err(_) => (
                    ControlStatus {
                        ok: false,
                        instance_id: instance_id.to_string(),
                        code: "invalid_request".to_string(),
                    },
                    None,
                ),
            }
        };

        let mut response = serde_json::to_vec(&response).expect("serialize control response");
        response.push(b'\n');
        let mut written = 0_u32;
        unsafe {
            let _ = WriteFile(
                pipe.raw(),
                response.as_ptr().cast(),
                response.len() as u32,
                &mut written,
                std::ptr::null_mut(),
            );
            let _ = FlushFileBuffers(pipe.raw());
        }
        if let Some(action) = action {
            let _ = sender.send(action);
        }
    }

    fn request_blocking(pipe_name: &str, request: &ControlRequest) -> Result<ControlStatus> {
        let pipe = connect_with_timeout(pipe_name, Duration::from_secs(2))?;
        let mut request = serde_json::to_vec(request).context("serialize control request")?;
        request.push(b'\n');
        let mut written = 0_u32;
        if unsafe {
            WriteFile(
                pipe.raw(),
                request.as_ptr().cast(),
                request.len() as u32,
                &mut written,
                std::ptr::null_mut(),
            )
        } == 0
        {
            return Err(std::io::Error::last_os_error()).context("write control request");
        }
        let mut buffer = [0_u8; MAX_CONTROL_FRAME_BYTES + 1];
        let deadline = std::time::Instant::now() + Duration::from_secs(2);
        loop {
            let mut available = 0_u32;
            if unsafe {
                PeekNamedPipe(
                    pipe.raw(),
                    std::ptr::null_mut(),
                    0,
                    std::ptr::null_mut(),
                    &mut available,
                    std::ptr::null_mut(),
                )
            } == 0
            {
                return Err(std::io::Error::last_os_error()).context("probe control response");
            }
            if available > 0 {
                break;
            }
            if std::time::Instant::now() >= deadline {
                bail!("control response timed out");
            }
            thread::sleep(Duration::from_millis(10));
        }
        let mut read = 0_u32;
        if unsafe {
            ReadFile(
                pipe.raw(),
                buffer.as_mut_ptr().cast(),
                buffer.len() as u32,
                &mut read,
                std::ptr::null_mut(),
            )
        } == 0
        {
            return Err(std::io::Error::last_os_error()).context("read control response");
        }
        if read == 0 || read as usize > MAX_CONTROL_FRAME_BYTES {
            bail!("control response was empty or oversized");
        }
        serde_json::from_slice(&buffer[..read as usize]).context("decode control response")
    }

    fn connect_with_timeout(pipe_name: &str, timeout: Duration) -> Result<OwnedHandle> {
        let wide = wide(pipe_name);
        let deadline = std::time::Instant::now() + timeout;
        loop {
            let handle = unsafe {
                CreateFileW(
                    wide.as_ptr(),
                    GENERIC_READ | GENERIC_WRITE,
                    0,
                    std::ptr::null(),
                    OPEN_EXISTING,
                    FILE_ATTRIBUTE_NORMAL,
                    std::ptr::null_mut(),
                )
            };
            if handle != INVALID_HANDLE_VALUE {
                return Ok(OwnedHandle(handle as usize));
            }
            let error = std::io::Error::last_os_error();
            let now = std::time::Instant::now();
            if now >= deadline {
                return Err(error).context("connect fixed Supervisor control pipe");
            }
            match error.raw_os_error().map(|value| value as u32) {
                Some(ERROR_PIPE_BUSY) => {
                    let remaining = deadline
                        .saturating_duration_since(now)
                        .as_millis()
                        .min(u32::MAX as u128) as u32;
                    unsafe { WaitNamedPipeW(wide.as_ptr(), remaining) };
                }
                Some(ERROR_FILE_NOT_FOUND) => thread::sleep(Duration::from_millis(25)),
                _ => return Err(error).context("connect fixed Supervisor control pipe"),
            }
        }
    }

    fn create_pipe(pipe_name: &str) -> Result<OwnedHandle> {
        let sid = current_process_sid().context("read current Owner SID")?;
        let sddl = format!("D:P(A;;GA;;;{sid})(A;;GA;;;SY)");
        let descriptor: LocalBox<SecurityDescriptor> =
            sddl.parse().context("build control pipe DACL")?;
        let attributes = SECURITY_ATTRIBUTES {
            nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: descriptor.as_ptr().cast(),
            bInheritHandle: 0,
        };
        let wide = wide(pipe_name);
        let handle = unsafe {
            CreateNamedPipeW(
                wide.as_ptr(),
                PIPE_ACCESS_DUPLEX,
                PIPE_TYPE_MESSAGE | PIPE_READMODE_MESSAGE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
                1,
                4096,
                4096,
                0,
                &attributes,
            )
        };
        if handle == INVALID_HANDLE_VALUE {
            return Err(std::io::Error::last_os_error())
                .context("create fixed Supervisor control pipe");
        }
        Ok(OwnedHandle(handle as usize))
    }

    fn wide(value: &str) -> Vec<u16> {
        OsStr::new(value).encode_wide().chain(Some(0)).collect()
    }

    struct OwnedHandle(usize);

    impl OwnedHandle {
        fn raw(&self) -> HANDLE {
            self.0 as HANDLE
        }
    }

    impl Drop for OwnedHandle {
        fn drop(&mut self) {
            unsafe {
                let _ = CloseHandle(self.0 as HANDLE);
            }
        }
    }

    unsafe impl Send for OwnedHandle {}
}

#[cfg(not(windows))]
mod platform {
    use super::{ControlAction, ControlRequest, ControlStatus};
    use anyhow::{Result, bail};

    pub struct ControlServer {
        _private: (),
    }

    pub struct ControlClient {
        _pipe_name: String,
    }

    impl ControlClient {
        pub fn new(pipe_name: String) -> Result<Self> {
            Ok(Self {
                _pipe_name: pipe_name,
            })
        }

        pub async fn request(&self, _request: ControlRequest) -> Result<ControlStatus> {
            bail!("Supervisor named-pipe control is only available on Windows")
        }
    }

    pub fn control_pipe_name() -> Result<String> {
        bail!("Supervisor named-pipe control is only available on Windows")
    }

    pub fn control_pipe_name_for_runtime(_runtime_dir: &std::path::Path) -> Result<String> {
        bail!("Supervisor named-pipe control is only available on Windows")
    }

    pub fn start_control_server(
        _instance_id: String,
        _pipe_name: String,
    ) -> Result<(
        super::ControlServer,
        tokio::sync::mpsc::UnboundedReceiver<ControlAction>,
    )> {
        bail!("Supervisor named-pipe control is only available on Windows")
    }
}
