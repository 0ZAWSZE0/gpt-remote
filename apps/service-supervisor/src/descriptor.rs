use crate::operations_contract::SessionDescriptor;
use crate::security::{secure_directory, secure_file};
use anyhow::{Context, Result};
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use uuid::Uuid;

pub const DESCRIPTOR_FILE_NAME: &str = "supervisor-session.json";

pub struct DescriptorGuard {
    path: PathBuf,
}

impl DescriptorGuard {
    pub fn publish(runtime_dir: &Path, descriptor: &SessionDescriptor) -> Result<Self> {
        std::fs::create_dir_all(runtime_dir)
            .with_context(|| format!("create {}", runtime_dir.display()))?;
        secure_directory(runtime_dir)?;

        let path = runtime_dir.join(DESCRIPTOR_FILE_NAME);
        let temporary_path =
            runtime_dir.join(format!(".supervisor-session-{}.tmp", Uuid::new_v4()));
        let encoded = serde_json::to_vec_pretty(descriptor)
            .context("serialize Supervisor session descriptor")?;

        let mut temporary = OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(&temporary_path)
            .with_context(|| format!("create {}", temporary_path.display()))?;
        secure_file(&temporary_path)?;
        temporary
            .write_all(&encoded)
            .with_context(|| format!("write {}", temporary_path.display()))?;
        temporary
            .sync_all()
            .with_context(|| format!("sync {}", temporary_path.display()))?;
        drop(temporary);

        if path.exists() {
            fs::remove_file(&path).with_context(|| format!("replace stale {}", path.display()))?;
        }
        fs::rename(&temporary_path, &path)
            .with_context(|| format!("publish {}", path.display()))?;
        secure_file(&path)?;

        Ok(Self { path })
    }
}

impl Drop for DescriptorGuard {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}
