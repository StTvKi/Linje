// Build the AppKit controllers with the same local SDK as the application.
mod resources {
    include!("../packaging/resources.rs");
    pub fn build() {
        main().expect("Build application resources");
    }
}

fn main() {
    resources::build();
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("macos") {
        return;
    }
    println!("cargo:rerun-if-changed=macOS/Panels.m");
    let out = std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap()).join("Panels.o");
    let arch = match std::env::var("CARGO_CFG_TARGET_ARCH").unwrap().as_str() {
        "aarch64" => "arm64",
        "x86_64" => "x86_64",
        other => panic!("Unsupported macOS architecture: {other}"),
    };
    let status = std::process::Command::new("xcrun")
        .args([
            "clang",
            "-arch",
            arch,
            "-fobjc-arc",
            "-Wall",
            "-c",
            "macOS/Panels.m",
            "-o",
        ])
        .arg(&out)
        .status()
        .expect("Compile the Linje Layout AppKit panels");
    assert!(
        status.success(),
        "Could not build the Linje Layout AppKit panels"
    );
    println!("cargo:rustc-link-arg={}", out.display());
}
