fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    // The library test executable uses rfd's TaskDialogIndirect but does
    // not inherit the application manifest from packaging/resources.rs.
    if std::env::var("TARGET").as_deref() == Ok("x86_64-pc-windows-msvc") {
        println!("cargo:rustc-link-arg=/MANIFEST:EMBED");
        println!(
            "cargo:rustc-link-arg=/MANIFESTDEPENDENCY:type='win32' name='Microsoft.Windows.Common-Controls' version='6.0.0.0' processorArchitecture='*' publicKeyToken='6595b64144ccf1df' language='*'"
        );
    }
}
