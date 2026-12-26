//! Host-side helper for both packaging scripts. No extra runtime in the apps.
use std::{env, fs, path::PathBuf, process::Command};

fn roots(sysroot: &str) -> Vec<(String, &'static str)> {
    let home = env::home_dir().expect("Cannot determine the build user's home directory");
    let mut paths = Vec::new();
    // rustc applies the last matching rule. Keep the specific prefixes last.
    for (root, label) in [
        (home, "home"),
        (env::current_dir().unwrap(), "workspace"),
        (sysroot.into(), "rust"),
    ]
    .into_iter()
    .chain(["CARGO_HOME", "RUSTUP_HOME"].into_iter().filter_map(|key| {
        env::var_os(key)
            .filter(|s| !s.is_empty())
            .map(|s| (PathBuf::from(s), key))
    })) {
        let path = std::path::absolute(root).unwrap();
        for variant in [Some(path.clone()), path.canonicalize().ok()]
            .into_iter()
            .flatten()
        {
            let prefix = variant
                .into_os_string()
                .into_string()
                .expect("Non-Unicode build path");
            if !paths.iter().any(|(p, _)| p == &prefix) {
                paths.push((prefix, label));
            }
        }
    }
    paths.sort_by_key(|(prefix, _)| prefix.len());
    paths
}

fn flags(target: &str, paths: &[(String, &str)]) -> String {
    // Append to Cargo's target flags, including the workspace's static Windows CRT.
    // Each TOML array element is one argument, even for a path with spaces.
    let flags: Vec<_> = paths
        .iter()
        .map(|(prefix, label)| {
            let escaped = prefix.replace('\\', "\\\\").replace('"', "\\\"");
            format!("\"--remap-path-prefix={escaped}={label}\"")
        })
        .collect();
    format!("target.{target}.rustflags=[{}]", flags.join(","))
}

fn normalize(data: &mut [u8]) {
    for byte in data {
        if *byte == b'\\' {
            *byte = b'/';
        }
        byte.make_ascii_lowercase();
    }
}

fn private_path(data: &mut [u8], paths: &[(String, &str)]) -> bool {
    // Normalize the same bytes on both sides, including UTF-16LE on Windows.
    normalize(data);
    paths
        .iter()
        .map(|(path, _)| path.as_str())
        .chain(["/Users", "/home"])
        .any(|prefix| {
            let path = format!("{}/", prefix.trim_end_matches(['/', '\\']));
            let wide: Vec<_> = path.encode_utf16().flat_map(u16::to_le_bytes).collect();
            [path.into_bytes(), wide].into_iter().any(|mut needle| {
                normalize(&mut needle);
                data.windows(needle.len()).any(|w| w == needle)
            })
        })
}

fn main() {
    let args: Vec<_> = env::args().skip(1).collect();
    match args.as_slice() {
        [mode, sysroot, target, build_args @ ..] if mode == "build" => {
            let status = Command::new("cargo")
                .args([
                    "build",
                    "--locked",
                    "--release",
                    "--config",
                    &flags(target, &roots(sysroot)),
                ])
                .args(build_args)
                .status()
                .expect("Run cargo build");
            if !status.success() {
                std::process::exit(status.code().unwrap_or(1));
            }
        }
        [mode, sysroot, file] if mode == "check" => {
            let mut data = fs::read(file).expect("Read packaged executable");
            if private_path(&mut data, &roots(sysroot)) {
                eprintln!(
                    "Packaging stopped. Executable contains a private build path. Check Rust flags and dependencies."
                );
                std::process::exit(1);
            }
        }
        _ => panic!("Expected build SYSROOT TARGET [cargo arguments] or check SYSROOT EXECUTABLE"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flags_keep_spaces_unicode_and_windows_separators() {
        assert_eq!(
            flags(
                "host",
                &[
                    (r"D:\Mina Ø\Rust".into(), "rust"),
                    ("/build src".into(), "workspace")
                ]
            ),
            r#"target.host.rustflags=["--remap-path-prefix=D:\\Mina Ø\\Rust=rust","--remap-path-prefix=/build src=workspace"]"#
        );
    }

    #[test]
    fn rejects_build_paths_in_executable_bytes() {
        let paths = [
            (r"D:\Mina Ø".to_owned(), "home"),
            ("/build src".into(), "workspace"),
        ];
        for sample in [
            "/Users/test/.cargo/registry",
            "/home/test/.rustup/toolchains",
            "/build src/Shared/src/lib.rs",
            r"C:\USERS\test\src",
            "d:/Mina Ø/src",
        ] {
            let text = format!("\0\x01{sample}\0");
            let mut wide = vec![0xff];
            wide.extend(text.encode_utf16().flat_map(u16::to_le_bytes));
            assert!(private_path(&mut wide, &paths), "{sample}");
            assert!(private_path(&mut text.into_bytes(), &paths), "{sample}");
        }
        assert!(!private_path(
            &mut b"home/.cargo/registry\0workspace/src\0/build src2/lib.rs".to_vec(),
            &paths
        ));
    }
}
