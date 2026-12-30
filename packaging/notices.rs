//! Run from the workspace root. Copy complete entries from the reviewed inventory.
//! Both packaging scripts compile this helper for the host using only the standard library.
use std::{collections::BTreeSet, env, fs, process::Command};

fn main() {
    let [product, target, destination]: [String; 3] = env::args()
        .skip(1)
        .collect::<Vec<_>>()
        .try_into()
        .expect("Usage: notices PRODUCT TARGET OUTPUT");
    assert!(matches!(
        product.as_str(),
        "Linje Writer" | "Linje Binder" | "Linje Solve" | "Linje Layout"
    ));
    let mut cargo = Command::new("cargo");
    cargo.args([
        "tree",
        "--locked",
        "-p",
        &product.to_lowercase().replace(' ', "-"),
        "--target",
        &target,
        "-e",
        "normal,no-proc-macro",
        "--prefix",
        "none",
        "--format",
        "{p}",
        "--color",
        "never",
    ]);
    let graph = cargo.output().expect("Run cargo tree");
    assert!(
        graph.status.success(),
        "{}",
        String::from_utf8_lossy(&graph.stderr)
    );
    let mut needed = BTreeSet::new();
    for line in String::from_utf8(graph.stdout).unwrap().lines() {
        let mut parts = line.split_whitespace();
        let name = parts.next().expect("Cargo package");
        if matches!(
            name,
            "linje-writer"
                | "linje-binder"
                | "linje-solve"
                | "linje-layout"
                | "ark-desktop"
                | "ark-core"
        ) {
            continue;
        }
        let version = parts
            .next()
            .and_then(|v| v.strip_prefix('v'))
            .expect("Cargo version");
        needed.insert(format!("{name} {version}"));
        match name {
            "accesskit" => {
                needed.insert("Chromium (via AccessKit)".into());
            }
            "epaint_default_fonts" => {
                for face in ["Hack", "Noto Emoji", "Ubuntu Light", "emoji-icon-font"] {
                    needed.insert(format!("{face} (font)"));
                }
            }
            _ => {}
        }
    }
    needed.insert("Adobe Mapping Resources for PDF".into());
    needed.insert("Latin Modern Math (font)".into());
    needed.insert("Compact ICC Profiles (sRGB-v2-magic.icc)".into());
    let count = needed.len();
    assert!(count > 0, "No runtime components found");
    const SEP: &str = "\n==========\n";
    let source = fs::read_to_string("legal/THIRD-PARTY.txt")
        .unwrap()
        .replace("\r\n", "\n");
    let mut output = format!(
        "{product} third-party notices ({target})\n\nFor the Rust standard library, see Rust-Copyright.html and Rust-Licenses."
    );
    let mut seen = BTreeSet::new();
    for entry in source.split(SEP).skip(1) {
        let (name, body) = entry.split_once('\n').expect("License heading");
        assert!(seen.insert(name), "Duplicate third-party notice for {name}");
        assert!(!body.trim().is_empty(), "Empty notice for {name}");
        if needed.remove(name) {
            output.push_str(SEP);
            output.push_str(entry);
        }
    }
    assert!(needed.is_empty(), "Missing third-party notices: {needed:?}");
    output.push('\n');
    fs::write(destination, output).unwrap();
    println!("{product} ({target}): {count} third-party notices");
}
