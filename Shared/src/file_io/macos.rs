//! macOS metadata and exclusive installation. Never copy bytes over the new contents.
use std::{
    ffi::{CString, c_char, c_int, c_void},
    fs::{self, File},
    io,
    os::{fd::AsRawFd, unix::ffi::OsStrExt},
    path::Path,
};

unsafe extern "C" {
    fn fcopyfile(from: c_int, to: c_int, state: *mut c_void, flags: u32) -> c_int;
    fn renamex_np(from: *const c_char, to: *const c_char, flags: u32) -> c_int;
}

pub(super) fn copy_metadata(from: &File, to: &File) -> io::Result<()> {
    // copyfile.h: ACL, stat and extended attributes, including Finder tags.
    const COPYFILE_METADATA: u32 = 1 | 2 | 4;
    let modified = to.metadata()?.modified()?;
    // Both descriptors remain open throughout this synchronous call.
    if unsafe {
        fcopyfile(
            from.as_raw_fd(),
            to.as_raw_fd(),
            std::ptr::null_mut(),
            COPYFILE_METADATA,
        )
    } != 0
    {
        return Err(io::Error::last_os_error());
    }
    to.set_modified(modified)
}

pub(super) fn install_new(stage: &Path, path: &Path) -> io::Result<()> {
    const RENAME_EXCL: u32 = 4;
    let from = CString::new(stage.as_os_str().as_bytes())?;
    let to = CString::new(path.as_os_str().as_bytes())?;
    // Both strings live through the call. Never fall back to a replacing rename.
    if unsafe { renamex_np(from.as_ptr(), to.as_ptr(), RENAME_EXCL) } == 0 {
        return Ok(());
    }
    let e = io::Error::last_os_error();
    if matches!(
        e.kind(),
        io::ErrorKind::Unsupported | io::ErrorKind::InvalidInput
    ) {
        fs::hard_link(stage, path)
    } else {
        Err(e)
    }
}

#[test]
fn replacement_keeps_finder_tags_custom_attributes_and_mode() {
    use std::{os::unix::fs::PermissionsExt, process::Command};
    let path = std::env::temp_dir().join(format!("Linje tag ø {}.md", std::process::id()));
    fs::write(&path, "Old").unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o640)).unwrap();
    let attrs = [
        (
            "com.apple.metadata:_kMDItemUserTags",
            "<plist version=\"1.0\"><array><string>Linje</string></array></plist>",
        ),
        ("com.ark.test", "Blå"),
    ];
    for (name, value) in attrs {
        assert!(
            Command::new("/usr/bin/xattr")
                .args(["-w", name, value])
                .arg(&path)
                .status()
                .unwrap()
                .success()
        );
    }
    let mut doc = crate::document::Document::load(path.clone()).unwrap();
    doc.text = "Updated".into();
    doc.save(path.clone()).unwrap();
    for (name, value) in attrs {
        let out = Command::new("/usr/bin/xattr")
            .args(["-p", name])
            .arg(&path)
            .output()
            .unwrap();
        assert!(out.status.success());
        assert_eq!(String::from_utf8(out.stdout).unwrap().trim(), value);
    }
    assert_eq!(
        fs::metadata(&path).unwrap().permissions().mode() & 0o777,
        0o640
    );
    assert_eq!(fs::read_to_string(&path).unwrap(), "Updated");
    fs::remove_file(path).unwrap();
}
