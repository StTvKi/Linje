use std::{env, io};

fn main() -> io::Result<()> {
    let name = match env!("CARGO_PKG_NAME") {
        "linje-writer" => "Linje Writer",
        "linje-binder" => "Linje Binder",
        "linje-solve" => "Linje Solve",
        "linje-layout" => "Linje Layout",
        _ => unreachable!(),
    };
    let icon = match name {
        "Linje Writer" => "../Shared/assets/Writer.ico".to_owned(),
        _ => format!("assets/{name}.ico"),
    };
    println!("cargo:rerun-if-changed={icon}");
    println!("cargo:rerun-if-changed=../packaging/app.manifest");
    // The resource compiler is provided by the Windows SDK on the build host.
    if cfg!(windows) && env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        use winresource::{VersionInfo, WindowsResource};
        let parts = [
            env!("CARGO_PKG_VERSION_MAJOR"),
            env!("CARGO_PKG_VERSION_MINOR"),
            env!("CARGO_PKG_VERSION_PATCH"),
            env!("CARGO_PKG_VERSION_PRE")
                .rsplit('.')
                .next()
                .filter(|s| !s.is_empty())
                .unwrap_or("0"),
        ];
        let manifest = include_str!("app.manifest")
            .replace("@NAME@", &name.replace(' ', ""))
            .replace("@VERSION@", &parts.join("."));
        let version = parts.into_iter().fold(0u64, |v, p| {
            (v << 16) | u64::from(p.parse::<u16>().expect("Numeric build number"))
        });
        WindowsResource::new()
            .set_icon(&icon)
            .set_manifest(&manifest)
            .set("ProductName", name)
            .set("FileDescription", name)
            .set("OriginalFilename", &format!("{name}.exe"))
            .set("ProductVersion", env!("CARGO_PKG_VERSION"))
            .set("FileVersion", env!("CARGO_PKG_VERSION"))
            .set_version_info(VersionInfo::FILEVERSION, version)
            .set_version_info(VersionInfo::PRODUCTVERSION, version)
            .compile()?;
    }
    Ok(())
}
