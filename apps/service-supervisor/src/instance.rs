use crate::security::secure_directory;
use anyhow::{Context, Result};
use fs2::FileExt;
use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

const LOCK_FILE_NAME: &str = "service-supervisor.lock";

pub struct InstanceGuard {
    file: File,
}

impl InstanceGuard {
    pub fn acquire(runtime_dir: &Path) -> Result<Self> {
        std::fs::create_dir_all(runtime_dir)
            .with_context(|| format!("create {}", runtime_dir.display()))?;
        secure_directory(runtime_dir)?;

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

        Ok(Self { file })
    }

    pub fn path(runtime_dir: &Path) -> PathBuf {
        runtime_dir.join(LOCK_FILE_NAME)
    }
}

impl Drop for InstanceGuard {
    fn drop(&mut self) {
        let _ = FileExt::unlock(&self.file);
    }
}
