use crate::definition::ServiceDefinition;
use anyhow::{Context, Result, bail};
use std::ffi::OsString;
#[cfg(not(windows))]
use std::process::Stdio;
use uuid::Uuid;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ControlCommand {
    Shutdown,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ProcessIdentity {
    pub instance_id: String,
    pub pid: u32,
    pub creation_time_100ns: u64,
    pub session_id: u32,
    pub image_path: String,
}

#[cfg(windows)]
pub struct ManagedInstance {
    process: OwnedHandle,
    _job: OwnedHandle,
    control_pipe: OwnedHandle,
    stdout: Option<OwnedHandle>,
    stderr: Option<OwnedHandle>,
    identity: ProcessIdentity,
}

pub type OutputReader = Box<dyn tokio::io::AsyncRead + Unpin + Send>;

#[cfg(windows)]
impl ManagedInstance {
    pub fn spawn(definition: &ServiceDefinition) -> Result<Self> {
        use std::ffi::c_void;
        use std::mem::{size_of, zeroed};
        use windows_sys::Win32::Foundation::{HANDLE, HANDLE_FLAG_INHERIT, SetHandleInformation};
        use windows_sys::Win32::Security::SECURITY_ATTRIBUTES;
        use windows_sys::Win32::System::JobObjects::{AssignProcessToJobObject, IsProcessInJob};
        use windows_sys::Win32::System::Pipes::CreatePipe;
        use windows_sys::Win32::System::Threading::{
            CREATE_NO_WINDOW, CREATE_SUSPENDED, CREATE_UNICODE_ENVIRONMENT, CreateProcessW,
            PROCESS_INFORMATION, ResumeThread, STARTF_USESTDHANDLES, STARTUPINFOW,
            TerminateProcess,
        };

        let instance_id = Uuid::new_v4().to_string();
        let job = OwnedHandle::new(create_job()?);
        let inheritable = SECURITY_ATTRIBUTES {
            nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: std::ptr::null_mut(),
            bInheritHandle: 1,
        };

        let mut control_read: HANDLE = std::ptr::null_mut();
        let mut control_write: HANDLE = std::ptr::null_mut();
        if unsafe { CreatePipe(&mut control_read, &mut control_write, &inheritable, 0) } == 0 {
            return Err(std::io::Error::last_os_error())
                .context("create Managed Instance control pipe");
        }
        let control_read = OwnedHandle::new(control_read);
        let control_write = OwnedHandle::new(control_write);
        if unsafe { SetHandleInformation(control_write.raw(), HANDLE_FLAG_INHERIT, 0) } == 0 {
            return Err(std::io::Error::last_os_error())
                .context("restrict control pipe inheritance");
        }

        let (stdout_read, stdout_write) =
            create_output_pipe(&inheritable).context("create Managed Instance stdout pipe")?;
        let (stderr_read, stderr_write) =
            create_output_pipe(&inheritable).context("create Managed Instance stderr pipe")?;

        let mut command_line = build_command_line(definition)?;
        let environment = build_environment_block(definition, &instance_id)?;
        let mut startup: STARTUPINFOW = unsafe { zeroed() };
        startup.cb = size_of::<STARTUPINFOW>() as u32;
        startup.dwFlags = STARTF_USESTDHANDLES;
        startup.hStdInput = control_read.raw();
        startup.hStdOutput = stdout_write.raw();
        startup.hStdError = stderr_write.raw();
        let mut process_information: PROCESS_INFORMATION = unsafe { zeroed() };
        let created = unsafe {
            CreateProcessW(
                std::ptr::null(),
                command_line.as_mut_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                1,
                CREATE_SUSPENDED | CREATE_UNICODE_ENVIRONMENT | CREATE_NO_WINDOW,
                environment.as_ptr() as *const c_void,
                std::ptr::null(),
                &startup,
                &mut process_information,
            )
        };
        if created == 0 {
            return Err(std::io::Error::last_os_error()).context("create Managed Instance process");
        }

        let process = OwnedHandle::new(process_information.hProcess);
        let thread = OwnedHandle::new(process_information.hThread);
        drop(control_read);
        drop(stdout_write);
        drop(stderr_write);
        let assigned = unsafe { AssignProcessToJobObject(job.raw(), process.raw()) };
        if assigned == 0 {
            unsafe { TerminateProcess(process.raw(), 1) };
            return Err(std::io::Error::last_os_error())
                .context("assign Managed Instance to Windows Job Object");
        }
        let mut in_job = 0;
        let membership_checked = unsafe { IsProcessInJob(process.raw(), job.raw(), &mut in_job) };
        if membership_checked == 0 || in_job == 0 {
            unsafe { TerminateProcess(process.raw(), 1) };
            bail!("Managed Instance did not join its Windows Job Object");
        }
        let resumed = unsafe { ResumeThread(thread.raw()) };
        if resumed == u32::MAX {
            unsafe { TerminateProcess(process.raw(), 1) };
            return Err(std::io::Error::last_os_error()).context("resume Managed Instance process");
        }
        drop(thread);

        let pid = process_information.dwProcessId;
        let (creation_time_100ns, session_id, image_path) =
            read_process_identity(process.raw(), pid).unwrap_or_else(|_| (0, 0, String::new()));
        let identity = ProcessIdentity {
            instance_id,
            pid,
            creation_time_100ns,
            session_id,
            image_path,
        };
        Ok(Self {
            process,
            _job: job,
            control_pipe: control_write,
            stdout: Some(stdout_read),
            stderr: Some(stderr_read),
            identity,
        })
    }

    pub fn identity(&self) -> &ProcessIdentity {
        &self.identity
    }

    pub fn take_output_readers(&mut self) -> (Option<OutputReader>, Option<OutputReader>) {
        let stdout = self.stdout.take().map(OwnedHandle::into_async_reader);
        let stderr = self.stderr.take().map(OwnedHandle::into_async_reader);
        (stdout, stderr)
    }

    pub fn request_shutdown(&mut self) -> Result<()> {
        use windows_sys::Win32::Storage::FileSystem::WriteFile;

        let bytes: &[u8] = match ControlCommand::Shutdown {
            ControlCommand::Shutdown => b"{\"type\":\"shutdown\"}\n",
        };
        let mut written = 0_u32;
        let result = unsafe {
            WriteFile(
                self.control_pipe.raw(),
                bytes.as_ptr().cast(),
                bytes.len() as u32,
                &mut written,
                std::ptr::null_mut(),
            )
        };
        if result == 0 {
            return Err(std::io::Error::last_os_error())
                .context("write Managed Instance shutdown command");
        }
        if written as usize != bytes.len() {
            bail!("Managed Instance accepted only part of the shutdown command");
        }
        Ok(())
    }

    pub fn status(&self) -> Result<Option<String>> {
        use windows_sys::Win32::Foundation::{WAIT_OBJECT_0, WAIT_TIMEOUT};
        use windows_sys::Win32::System::Threading::{GetExitCodeProcess, WaitForSingleObject};

        let waited = unsafe { WaitForSingleObject(self.process.raw(), 0) };
        if waited == WAIT_TIMEOUT {
            return Ok(None);
        }
        if waited != WAIT_OBJECT_0 {
            bail!("query Managed Instance status failed with status {waited}");
        }
        let mut exit_code = 0_u32;
        if unsafe { GetExitCodeProcess(self.process.raw(), &mut exit_code) } == 0 {
            return Err(std::io::Error::last_os_error()).context("read Managed Instance exit code");
        }
        Ok(Some(format!("exit code {exit_code}")))
    }

    pub async fn force_terminate(&self) -> Result<()> {
        use windows_sys::Win32::System::JobObjects::TerminateJobObject;

        if unsafe { TerminateJobObject(self._job.raw(), 1) } == 0 {
            return Err(std::io::Error::last_os_error())
                .context("force stop Managed Instance Job Object");
        }
        Ok(())
    }

    pub async fn wait(&mut self) -> Result<String> {
        use windows_sys::Win32::Foundation::{HANDLE, WAIT_OBJECT_0};
        use windows_sys::Win32::System::Threading::{
            GetExitCodeProcess, INFINITE, WaitForSingleObject,
        };

        let process = self.process.0;
        let exit_code = tokio::task::spawn_blocking(move || -> Result<u32> {
            let process = process as HANDLE;
            let waited = unsafe { WaitForSingleObject(process, INFINITE) };
            if waited != WAIT_OBJECT_0 {
                bail!("wait for Managed Instance failed with status {waited}");
            }
            let mut exit_code = 0_u32;
            if unsafe { GetExitCodeProcess(process, &mut exit_code) } == 0 {
                return Err(std::io::Error::last_os_error())
                    .context("read Managed Instance exit code");
            }
            Ok(exit_code)
        })
        .await
        .context("join Managed Instance wait task")??;
        Ok(format!("exit code {exit_code}"))
    }
}

#[cfg(windows)]
fn create_output_pipe(
    inheritable: &windows_sys::Win32::Security::SECURITY_ATTRIBUTES,
) -> Result<(OwnedHandle, OwnedHandle)> {
    use windows_sys::Win32::Foundation::{HANDLE, HANDLE_FLAG_INHERIT, SetHandleInformation};
    use windows_sys::Win32::System::Pipes::CreatePipe;

    let mut read: HANDLE = std::ptr::null_mut();
    let mut write: HANDLE = std::ptr::null_mut();
    if unsafe { CreatePipe(&mut read, &mut write, inheritable, 0) } == 0 {
        return Err(std::io::Error::last_os_error()).context("create output pipe");
    }
    let read = OwnedHandle::new(read);
    let write = OwnedHandle::new(write);
    if unsafe { SetHandleInformation(read.raw(), HANDLE_FLAG_INHERIT, 0) } == 0 {
        return Err(std::io::Error::last_os_error())
            .context("restrict output read pipe inheritance");
    }
    Ok((read, write))
}
#[cfg(windows)]
fn create_job() -> Result<windows_sys::Win32::Foundation::HANDLE> {
    use std::ffi::c_void;
    use std::mem::{size_of, zeroed};
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::JobObjects::{
        CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
        JobObjectExtendedLimitInformation, SetInformationJobObject,
    };

    let job = unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) };
    if job.is_null() {
        bail!("create Windows Job Object for Managed Instance");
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
        return Err(std::io::Error::last_os_error()).context("configure Windows Job Object");
    }
    Ok(job)
}

#[cfg(windows)]
fn read_process_identity(
    process: windows_sys::Win32::Foundation::HANDLE,
    pid: u32,
) -> Result<(u64, u32, String)> {
    use windows_sys::Win32::System::RemoteDesktop::ProcessIdToSessionId;
    use windows_sys::Win32::System::Threading::{GetProcessTimes, QueryFullProcessImageNameW};

    use windows_sys::Win32::Foundation::FILETIME;

    let mut creation = FILETIME {
        dwLowDateTime: 0,
        dwHighDateTime: 0,
    };
    let mut exit = FILETIME {
        dwLowDateTime: 0,
        dwHighDateTime: 0,
    };
    let mut kernel = FILETIME {
        dwLowDateTime: 0,
        dwHighDateTime: 0,
    };
    let mut user = FILETIME {
        dwLowDateTime: 0,
        dwHighDateTime: 0,
    };
    let timestamps_available =
        unsafe { GetProcessTimes(process, &mut creation, &mut exit, &mut kernel, &mut user) } != 0;
    let creation_time_100ns =
        ((creation.dwHighDateTime as u64) << 32) | creation.dwLowDateTime as u64;
    let mut session_id = 0_u32;
    let session_available = unsafe { ProcessIdToSessionId(pid, &mut session_id) } != 0;
    let mut image = vec![0_u16; 32_768];
    let mut image_length = image.len() as u32;
    let image_available =
        unsafe { QueryFullProcessImageNameW(process, 0, image.as_mut_ptr(), &mut image_length) }
            != 0;
    let image = if image_available {
        String::from_utf16_lossy(&image[..image_length as usize])
    } else {
        String::new()
    };
    Ok((
        if timestamps_available {
            creation_time_100ns
        } else {
            0
        },
        if session_available { session_id } else { 0 },
        image,
    ))
}

#[cfg(windows)]
fn build_environment_block(definition: &ServiceDefinition, instance_id: &str) -> Result<Vec<u16>> {
    use std::os::windows::ffi::OsStrExt;

    let mut entries: Vec<(OsString, OsString)> = std::env::vars_os()
        .filter(|(name, _)| {
            !name
                .to_string_lossy()
                .eq_ignore_ascii_case("GPT_REMOTE_SUPERVISED")
                && !name
                    .to_string_lossy()
                    .eq_ignore_ascii_case("GPT_REMOTE_INSTANCE_ID")
        })
        .collect();
    for (name, value) in &definition.launch.environment {
        entries.retain(|(existing, _)| !existing.eq_ignore_ascii_case(name));
        entries.push((name.clone(), value.clone()));
    }
    entries.push((OsString::from("GPT_REMOTE_SUPERVISED"), OsString::from("1")));
    entries.push((
        OsString::from("GPT_REMOTE_INSTANCE_ID"),
        OsString::from(instance_id),
    ));
    entries.sort_by(|(left, _), (right, _)| {
        left.to_string_lossy()
            .to_ascii_lowercase()
            .cmp(&right.to_string_lossy().to_ascii_lowercase())
    });

    let mut block = Vec::<u16>::new();
    for (name, value) in entries {
        let mut entry = name.encode_wide().collect::<Vec<_>>();
        entry.push(u16::from(b'='));
        entry.extend(value.encode_wide());
        block.extend(entry);
        block.push(0);
    }
    block.push(0);
    if block.len() > 32_767 {
        bail!("Managed Instance environment block is too large");
    }
    Ok(block)
}

#[cfg(windows)]
fn build_command_line(definition: &ServiceDefinition) -> Result<Vec<u16>> {
    let mut command_line = Vec::<u16>::new();
    append_quoted(&mut command_line, definition.launch.program.as_os_str())?;
    for argument in &definition.launch.arguments {
        command_line.push(u16::from(b' '));
        append_quoted(&mut command_line, argument)?;
    }
    command_line.push(0);
    if command_line.len() > 32_767 {
        bail!("Managed Instance command line is too long");
    }
    Ok(command_line)
}

#[cfg(windows)]
fn append_quoted(output: &mut Vec<u16>, value: &std::ffi::OsStr) -> Result<()> {
    use std::os::windows::ffi::OsStrExt;

    let units = value.encode_wide().collect::<Vec<_>>();
    if units.contains(&0) {
        bail!("Managed Instance argument contains a NUL character");
    }
    output.push(u16::from(b'"'));
    let mut backslashes = 0;
    for unit in units {
        if unit == u16::from(b'\\') {
            backslashes += 1;
            continue;
        }
        if unit == u16::from(b'"') {
            output.extend(std::iter::repeat_n(u16::from(b'\\'), backslashes * 2 + 1));
            output.push(unit);
        } else {
            output.extend(std::iter::repeat_n(u16::from(b'\\'), backslashes));
            output.push(unit);
        }
        backslashes = 0;
    }
    output.extend(std::iter::repeat_n(u16::from(b'\\'), backslashes * 2));
    output.push(u16::from(b'"'));
    Ok(())
}

#[cfg(windows)]
struct OwnedHandle(usize);

#[cfg(windows)]
impl OwnedHandle {
    fn new(handle: windows_sys::Win32::Foundation::HANDLE) -> Self {
        Self(handle as usize)
    }

    fn raw(&self) -> windows_sys::Win32::Foundation::HANDLE {
        self.0 as windows_sys::Win32::Foundation::HANDLE
    }

    fn into_async_reader(self) -> OutputReader {
        use std::os::windows::io::{FromRawHandle, RawHandle};
        let raw = self.into_raw() as RawHandle;
        let file = unsafe { std::fs::File::from_raw_handle(raw) };
        Box::new(tokio::fs::File::from_std(file))
    }

    fn into_raw(self) -> usize {
        let raw = self.0;
        std::mem::forget(self);
        raw
    }
}

#[cfg(windows)]
impl Drop for OwnedHandle {
    fn drop(&mut self) {
        unsafe {
            windows_sys::Win32::Foundation::CloseHandle(
                self.0 as windows_sys::Win32::Foundation::HANDLE,
            );
        }
    }
}

#[cfg(not(windows))]
pub struct ManagedInstance {
    child: tokio::process::Child,
    identity: ProcessIdentity,
}

#[cfg(not(windows))]
impl ManagedInstance {
    pub fn spawn(definition: &ServiceDefinition) -> Result<Self> {
        let instance_id = Uuid::new_v4().to_string();
        let mut command = definition.command();
        command
            .env("GPT_REMOTE_SUPERVISED", "1")
            .env("GPT_REMOTE_INSTANCE_ID", &instance_id)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let child = command.spawn().context("create Managed Instance process")?;
        let identity = ProcessIdentity {
            instance_id,
            pid: child.id().unwrap_or_default(),
            creation_time_100ns: 0,
            session_id: 0,
            image_path: String::new(),
        };
        Ok(Self { child, identity })
    }

    pub fn identity(&self) -> &ProcessIdentity {
        &self.identity
    }

    pub fn take_output_readers(&mut self) -> (Option<OutputReader>, Option<OutputReader>) {
        (
            self.child
                .stdout
                .take()
                .map(|reader| Box::new(reader) as OutputReader),
            self.child
                .stderr
                .take()
                .map(|reader| Box::new(reader) as OutputReader),
        )
    }

    pub fn request_shutdown(&mut self) -> Result<()> {
        use std::io::Write;

        let control = match ControlCommand::Shutdown {
            ControlCommand::Shutdown => b"{\"type\":\"shutdown\"}\n",
        };
        let stdin = self
            .child
            .stdin
            .as_mut()
            .context("Managed Instance control pipe is unavailable")?;
        stdin
            .write_all(control)
            .and_then(|()| stdin.flush())
            .context("write Managed Instance shutdown command")
    }

    pub fn status(&mut self) -> Result<Option<String>> {
        let status = self
            .child
            .try_wait()
            .context("query Managed Instance status")?;
        Ok(status.map(|status| status.to_string()))
    }

    pub async fn force_terminate(&mut self) -> Result<()> {
        self.child
            .kill()
            .await
            .context("force stop Managed Instance")
    }

    pub async fn wait(&mut self) -> Result<String> {
        let status = self
            .child
            .wait()
            .await
            .context("wait for Managed Instance")?;
        Ok(status.to_string())
    }
}
