//! A publication is a fresh directory. The manifest is its final commit marker.
//! Store text snapshots as .txt so a package never adds chapters to a project.
use super::*;
use sha2::{Digest, Sha256};
use std::{fs, io::Error, path::PathBuf};

pub(super) fn tools() -> [Value; 2] {
    let s = json!({"type":"string"});
    [
        mcp::tool(
            "compare_revisions",
            "Compare the saved project with a previous publication folder, including changed lines, metadata and chapter order.",
            json!({"folder":s,"previous":s}),
            &["previous"],
            true,
        ),
        mcp::tool(
            "publish",
            "Publish a validated snapshot to a NEW package folder. Includes book PDF, Markdown register as text, UTF-8 source snapshots, checksums and optional changes since previous. Use draft=true only for a Draft.pdf review package. Never approves documents.",
            json!({"folder":s,"previous":s,"package":s,"draft":{"type":"boolean"},"pdf_x_icc":ark_desktop::mcp::press_schema(),"pdf_a":{"type":"boolean","description":"Use PDF/A-2b for the book PDF."},"snapshot":s}),
            &["package", "snapshot"],
            false,
        ),
    ]
}
fn hash(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}
fn source(i: usize) -> String {
    format!("Chapter-{:04}.txt", i + 1)
}

// Report a bounded replacement range even for very large unrelated versions.
fn lines(old: &str, new: &str) -> Value {
    let a = old.split_inclusive('\n').collect::<Vec<_>>();
    let b = new.split_inclusive('\n').collect::<Vec<_>>();
    let skip = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    let same = a[skip..]
        .iter()
        .rev()
        .zip(b[skip..].iter().rev())
        .take_while(|(x, y)| x == y)
        .count();
    let range = |v: &[&str]| {
        let changed = &v[skip..v.len() - same];
        let mut text = changed.iter().flat_map(|s| s.chars());
        let excerpt = text.by_ref().take(1200).collect::<String>();
        json!({"lines":changed.len(),"excerpt":excerpt,"truncated":text.next().is_some()})
    };
    json!({"start_line":skip+1,"before":range(&a),"after":range(&b)})
}

pub(super) fn compare(
    root: &Path,
    previous: &str,
    entries: &[&crate::Entry],
    report: &Value,
) -> io::Result<Value> {
    let dir = mcp::folder(root, previous)?;
    let manifest = mcp::resolve(&dir, "Manifest.json", &["json"])?;
    let old: Value = serde_json::from_str(&mcp::read(&manifest)?.0)?;
    let invalid = || Error::other("This is not an intact Binder package.");
    let chapters = old["documents"]
        .as_array()
        .filter(|v| v.len() <= 1000 && old["ark_package"] == 1)
        .ok_or_else(invalid)?;
    let current = report["documents"].as_array().unwrap();
    let mut changes = vec![];
    for (i, item) in chapters.iter().enumerate() {
        let path = item["path"].as_str().ok_or_else(invalid)?;
        let (text, _) = mcp::read(&mcp::resolve(&dir, &source(i), &["txt"])?)?;
        if item["sha256"] != hash(text.as_bytes()) {
            return Err(invalid());
        }
        let Some(j) = current.iter().position(|e| e["path"] == path) else {
            changes.push(json!({"path":path,"change":"removed"}));
            continue;
        };
        let new = entries[j].source.read()?;
        if text != new || i != j {
            let mut change = json!({"path":path,"from":i+1,"to":j+1,"change":"moved"});
            if text != new {
                change["change"] = json!("edited");
                change["replacement"] = lines(&text, &new);
                change["fields_changed"] = json!(item["fields"] != current[j]["fields"]);
            }
            changes.push(change)
        }
    }
    for (i, item) in current.iter().enumerate() {
        if !chapters.iter().any(|e| e["path"] == item["path"]) {
            changes.push(json!({"path":item["path"],"change":"added","to":i+1}))
        }
    }
    Ok(
        json!({"previous_snapshot":old["snapshot"],"project_changed":old["settings"]!=report["settings"]||old["values"]!=report["values"],"chapters":changes}),
    )
}

struct Package {
    dir: PathBuf,
    written: Vec<PathBuf>,
    done: bool,
}
impl Package {
    fn add(&mut self, name: &str, data: &[u8]) -> io::Result<String> {
        let path = self.dir.join(name);
        mcp::save(&path, data, None)?;
        self.written.push(path);
        Ok(hash(data))
    }
}
impl Drop for Package {
    fn drop(&mut self) {
        if !self.done {
            for path in &self.written {
                let _ = fs::remove_file(path);
            }
            let _ = fs::remove_dir(&self.dir);
        }
    }
}

pub(super) fn write(
    root: &Path,
    args: &Value,
    mut report: Value,
    entries: &[&crate::Entry],
    pdf: &[u8],
) -> io::Result<Value> {
    let draft = args["draft"] == true;
    if args["snapshot"] != report["snapshot"]
        || entries.is_empty()
        || !entries
            .iter()
            .all(|e| e.fields.can_publish(e.changed, draft))
    {
        return Err(Error::other(
            "Validate the current project and resolve publication holds in Binder.",
        ));
    }
    let dir = mcp::new_folder(root, args["package"].as_str().unwrap())?;
    fs::create_dir(&dir)?;
    let mut package = Package {
        dir,
        written: vec![],
        done: false,
    };
    report["ark_package"] = json!(1);
    report["published"] = json!(library::today());
    report["studio"] = json!(env!("CARGO_PKG_VERSION"));
    report["folder"] = Value::Null;
    let mut files = json!({});
    let book = if draft { "Draft.pdf" } else { "Book.pdf" };
    report["draft"] = json!(draft);
    files[book] = json!(package.add(book, pdf)?);
    let register = publish::register(entries.iter().copied());
    files["Register.txt"] = json!(package.add("Register.txt", register.as_bytes())?);
    if !report["changes"].is_null() {
        files["Changes.json"] = json!(package.add(
            "Changes.json",
            &serde_json::to_vec_pretty(&report["changes"])?
        )?);
    }
    for (i, e) in entries.iter().enumerate() {
        let name = source(i);
        let text = mcp::read(&e.source.path)?.0;
        let digest = package.add(&name, text.as_bytes())?;
        report["documents"][i]["sha256"] = json!(digest);
        files[name] = json!(digest);
    }
    if let Some(p) = entries[0]
        .source
        .project
        .as_ref()
        .filter(|p| p.stamp.is_some())
    {
        files["Project.txt"] = json!(package.add("Project.txt", mcp::read(&p.path)?.0.as_bytes())?);
    }
    report["files"] = files.clone();
    let data = serde_json::to_vec_pretty(&report)?;
    if data.len() > mcp::MAX_SOURCE {
        return Err(Error::other("The package manifest exceeds 4 MiB."));
    }
    for e in entries {
        e.source.verify()?
    }
    package.add("Manifest.json", &data)?;
    package.done = true;
    Ok(mcp::text(
        json!({"package":package.dir,"snapshot":report["snapshot"],"pages":report["pages"],"files":files,"manifest":"Manifest.json"}),
    ))
}

#[test]
fn comparison_preserves_line_numbers_and_unicode() {
    let change = lines("A\nÅ\nC\n", "A\nØ\nB\nC\n");
    assert_eq!(change["start_line"], 2);
    assert_eq!(change["after"]["excerpt"], "Ø\nB\n");
    assert_eq!(change["before"]["lines"], 1);
}
