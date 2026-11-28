use service_supervisor::security::secure_directory;
use std::fs;
#[cfg(windows)]
use windows_permissions::constants::{AceFlags, SeObjectType, SecurityInformation};
#[cfg(windows)]
use windows_permissions::wrappers::GetNamedSecurityInfo;

#[cfg(windows)]
#[test]
fn secured_directories_grant_the_owner_and_system_to_descendants() {
    let root = tempfile::tempdir().expect("test root");
    let secured = root.path().join("secured");
    fs::create_dir(&secured).expect("create secured root");

    secure_directory(&secured).expect("secure directory");

    let descriptor = GetNamedSecurityInfo(
        &secured,
        SeObjectType::SE_FILE_OBJECT,
        SecurityInformation::Dacl,
    )
    .expect("read secured DACL");
    let acl = descriptor.dacl().expect("secured DACL");
    assert_eq!(acl.len(), 2);
    for index in 0..acl.len() {
        let flags = acl.get_ace(index).expect("ACE").flags();
        assert!(flags.contains(AceFlags::ObjectInherit));
        assert!(flags.contains(AceFlags::ContainerInherit));
    }

    let child = secured.join("child");
    fs::create_dir(&child).expect("create child under secured root");
    fs::write(child.join("data.txt"), b"data").expect("write child under secured root");
}

#[cfg(windows)]
#[test]
fn secured_files_grant_the_owner_and_system() {
    use service_supervisor::security::secure_file;

    let root = tempfile::tempdir().expect("test root");
    let secured = root.path().join("secured.txt");
    fs::write(&secured, b"secret").expect("create secured file");

    secure_file(&secured).expect("secure file");

    let descriptor = GetNamedSecurityInfo(
        &secured,
        SeObjectType::SE_FILE_OBJECT,
        SecurityInformation::Dacl,
    )
    .expect("read secured file DACL");
    let acl = descriptor.dacl().expect("secured file DACL");
    assert_eq!(acl.len(), 2);
    for index in 0..acl.len() {
        let flags = acl.get_ace(index).expect("ACE").flags();
        assert!(!flags.contains(AceFlags::ObjectInherit));
        assert!(!flags.contains(AceFlags::ContainerInherit));
    }
}
