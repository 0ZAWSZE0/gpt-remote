use anyhow::{Context, Result};
use std::path::Path;

pub fn secure_directory(path: &Path) -> Result<()> {
    secure_path(path, true)
}

pub fn secure_file(path: &Path) -> Result<()> {
    secure_path(path, false)
}

#[cfg(windows)]
fn secure_path(path: &Path, directory: bool) -> Result<()> {
    use windows_permissions::constants::{SeObjectType, SecurityInformation};
    use windows_permissions::utilities::current_process_sid;
    use windows_permissions::wrappers::SetNamedSecurityInfo;
    use windows_permissions::{LocalBox, SecurityDescriptor};

    let owner_sid = current_process_sid().context("read current Owner SID")?;
    let inheritance = if directory { "OICI" } else { "" };
    let sddl = format!("D:P(A;{inheritance};FA;;;{owner_sid})(A;{inheritance};FA;;;SY)");
    let descriptor: LocalBox<SecurityDescriptor> =
        sddl.parse().context("build current-Owner-only DACL")?;
    let dacl = descriptor
        .dacl()
        .context("current-Owner-only security descriptor has no DACL")?;

    SetNamedSecurityInfo(
        path,
        SeObjectType::SE_FILE_OBJECT,
        SecurityInformation::Dacl | SecurityInformation::ProtectedDacl,
        None,
        None,
        Some(dacl),
        None,
    )
    .with_context(|| format!("set current-Owner-only ACL on {}", path.display()))
}

#[cfg(not(windows))]
fn secure_path(path: &Path, directory: bool) -> Result<()> {
    use std::fs;
    use std::os::unix::fs::PermissionsExt;

    let mode = if directory { 0o700 } else { 0o600 };
    fs::set_permissions(path, fs::Permissions::from_mode(mode))
        .with_context(|| format!("set {mode:o} permissions on {}", path.display()))
}
