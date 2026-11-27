use crate::security::secure_directory;
use anyhow::{Context, Result};
use fs2::FileExt;
use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

const LOCK_FILE_NAME: &str = "service-supervisor.lock";

pub struct InstanceGuard {
    file: File,
    #[cfg(windows)]
    _mutex: NamedMutexGuard,
}

impl InstanceGuard {
    pub fn acquire(runtime_dir: &Path) -> Result<Self> {
        std::fs::create_dir_all(runtime_dir)
            .with_context(|| format!("create {}", runtime_dir.display()))?;
        secure_directory(runtime_dir)?;

        #[cfg(windows)]
        let mutex = NamedMutexGuard::acquire(runtime_dir)?;

        let lock_path = runtime_dir.join(LOCK_FILE_NAME);
        let mut file = OpenOptions::new()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(&lock_path)
            .with_context(|| format!("open {}", lock_path.display()))?;

        FileExt::try_lock_exclusive(&file)
            .with_context(|| "Service Supervisor is already running for this Owner session")?;

        file.set_len(0)
            .with_context(|| format!("truncate {}", lock_path.display()))?;
        writeln!(file, "pid={}", std::process::id())
            .with_context(|| format!("write {}", lock_path.display()))?;
        file.flush()
            .with_context(|| format!("flush {}", lock_path.display()))?;

        Ok(Self {
            file,
            #[cfg(windows)]
            _mutex: mutex,
        })
    }

    pub fn path(runtime_dir: &Path) -> PathBuf {
        runtime_dir.join(LOCK_FILE_NAME)
    }
}

#[cfg(windows)]
struct NamedMutexGuard {
    handle: windows_sys::Win32::Foundation::HANDLE,
}

#[cfg(windows)]
impl NamedMutexGuard {
    fn acquire(runtime_dir: &Path) -> Result<Self> {
        use std::ffi::OsStr;
        use std::mem::size_of;
        use std::os::windows::ffi::OsStrExt;
        use windows_permissions::utilities::current_process_sid;
        use windows_permissions::{LocalBox, SecurityDescriptor};
        use windows_sys::Win32::Foundation::{
            CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, SetLastError,
        };
        use windows_sys::Win32::Security::SECURITY_ATTRIBUTES;
        use windows_sys::Win32::System::RemoteDesktop::ProcessIdToSessionId;
        use windows_sys::Win32::System::Threading::CreateMutexW;

        let sid = current_process_sid().context("read current Owner SID")?;
        let mut session_id = 0_u32;
        if unsafe { ProcessIdToSessionId(std::process::id(), &mut session_id) } == 0 {
            return Err(std::io::Error::last_os_error())
                .context("read current interactive session ID");
        }
        let mut name = format!("Local\\GPTRemoteOperations.ServiceSupervisor.{sid}.{session_id}");
        if std::env::var_os("GPT_REMOTE_OPERATIONS_RUNTIME_DIR").is_some() {
            use std::hash::{Hash, Hasher};
            let mut hasher = std::collections::hash_map::DefaultHasher::new();
            runtime_dir.hash(&mut hasher);
            name.push_str(&format!(".{:016x}", hasher.finish()));
        }
        let wide_name: Vec<u16> = OsStr::new(&name).encode_wide().chain(Some(0)).collect();
        let sddl = format!("D:P(A;;GA;;;{sid})(A;;GA;;;SY)");
        let descriptor: LocalBox<SecurityDescriptor> =
            sddl.parse().context("build Supervisor mutex DACL")?;
        let attributes = SECURITY_ATTRIBUTES {
            nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: descriptor.as_ptr().cast(),
            bInheritHandle: 0,
        };

        unsafe { SetLastError(0) };
        let handle = unsafe { CreateMutexW(&attributes, 0, wide_name.as_ptr()) };
        if handle.is_null() {
            return Err(std::io::Error::last_os_error())
                .context("create Service Supervisor named mutex");
        }
        if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
            unsafe {
                let _ = CloseHandle(handle);
            }
            anyhow::bail!("Service Supervisor is already running for this Owner session");
        }
        Ok(Self { handle })
    }
}

#[cfg(windows)]
impl Drop for NamedMutexGuard {
    fn drop(&mut self) {
        unsafe {
            let _ = windows_sys::Win32::Foundation::CloseHandle(self.handle);
        }
    }
}

impl Drop for InstanceGuard {
    fn drop(&mut self) {
        let _ = FileExt::unlock(&self.file);
    }
}
