//! Portable provenance beside generated files. Recipes are untrusted data.
//! A scan never runs a recipe. A refresh uses its owning product's normal checks.
use super::*;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Link {
    ark_link: u8,
    app: String,
    tool: String,
    args: Value,
    depth: usize,
    inputs: BTreeMap<String, String>,
    sha256: String,
}
fn hash(data: &[u8]) -> String {
    format!("{:x}", Sha256::digest(data))
}
pub fn digest(path: &Path) -> io::Result<String> {
    let mut file = file_io::open_regular(path)?;
    if file.metadata()?.len() > 128 * 1024 * 1024 {
        return Err(Error::other("File exceeds 128 MiB."));
    }
    let mut h = Sha256::new();
    io::copy(&mut file, &mut h)?;
    Ok(format!("{:x}", h.finalize()))
}
pub fn tools() -> [Value; 2] {
    let s = json!({"type":"string"});
    [
        tool(
            "inspect_links",
            "List generated files, changed inputs and downstream effects in a folder. Refresh upstream files first.",
            json!({"folder":s}),
            &[],
            true,
        ),
        tool(
            "refresh_link",
            "Review a generated file using its own app. Pass path to the output. Repeat with review and apply=true. Edited outputs require a separate manual decision.",
            json!({"path":s,"review":s,"apply":{"type":"boolean"}}),
            &["path"],
            false,
        ),
    ]
}
fn destination(name: &str, args: &Value) -> Option<(&'static str, &'static str)> {
    match name {
        "fill_template" => Some(("output_path", "output_revision")),
        "chart" if args["png_path"].is_string() => Some(("png_path", "png_revision")),
        "chart" => Some(("pdf_path", "pdf_revision")),
        "export_fields" | "export_results" => Some(("fields_path", "fields_revision")),
        _ => None,
    }
}
fn sidecar(p: &Path) -> PathBuf {
    let mut name = p.as_os_str().to_owned();
    name.push(".ark.json");
    name.into()
}
fn relative(root: &Path, p: &Path) -> io::Result<String> {
    Ok(p.strip_prefix(root)
        .map_err(Error::other)?
        .to_string_lossy()
        .replace('\\', "/"))
}
fn load(root: &Path, out: &Path) -> io::Result<(PathBuf, Link, Revision)> {
    let side = visible(root, &sidecar(out))?;
    let (data, rev) = read(&side)?;
    let mut link: Link = serde_json::from_str(&data)?;
    // Previously saved provenance identifies each tool by its old Cargo package.
    link.app = match link.app.as_str() {
        "linje" => "linje-writer".into(),
        "linje-studio" => "linje-binder".into(),
        "tall" => "linje-solve".into(),
        "folio" => "linje-layout".into(),
        _ => link.app,
    };
    let base = out
        .parent()
        .and_then(|p| p.ancestors().nth(link.depth))
        .filter(|p| p.starts_with(root))
        .ok_or_else(|| Error::other("Open the parent project workspace."))?;
    if link.ark_link != 1 || link.inputs.len() > 16 {
        return Err(Error::other("Invalid link."));
    }
    Ok((base.to_owned(), link, rev))
}
fn recipe(
    root: &Path,
    out: &Path,
    app: &str,
    name: &str,
    args: &Value,
) -> io::Result<(PathBuf, Link)> {
    let mut a = args.clone();
    let obj = a.as_object_mut().unwrap();
    for key in [
        "review",
        "apply",
        "output_revision",
        "revision",
        "fields_revision",
        "pdf_revision",
        "png_revision",
    ] {
        obj.remove(key);
    }
    let mut paths = vec![];
    let mut project = None;
    if name == "export_fields" {
        let dir = folder(root, args["folder"].as_str().unwrap_or("."))?;
        if let Some(s) = args["path"].as_str() {
            paths.push(visible(&dir, Path::new(s))?);
        }
        project = Some(dir);
    } else {
        paths.push(visible(root, Path::new(args["path"].as_str().unwrap()))?);
        for s in args["sources"].as_array().into_iter().flatten() {
            paths.push(visible(root, Path::new(s.as_str().unwrap()))?);
        }
    }
    let base = out
        .parent()
        .unwrap()
        .ancestors()
        .find(|p| paths.iter().chain(project.iter()).all(|f| f.starts_with(p)))
        .ok_or_else(file_io::changed)?;
    let mut inputs = BTreeMap::new();
    for p in &paths {
        if file_io::same_path(p, out) {
            return Err(Error::other("Choose a separate output."));
        }
        inputs.insert(relative(base, p)?, digest(p)?);
    }
    if let Some(dir) = project {
        let rel = relative(base, &dir)?;
        a["folder"] = json!(if rel.is_empty() { "." } else { &rel });
    } else {
        a["path"] = json!(relative(base, &paths[0])?);
        if paths.len() > 1 {
            a["sources"] = json!(
                paths[1..]
                    .iter()
                    .map(|p| relative(base, p))
                    .collect::<io::Result<Vec<_>>>()?
            );
        }
    }
    a[destination(name, args).unwrap().0] = json!(relative(base, out)?);
    Ok((
        base.to_owned(),
        Link {
            ark_link: 1,
            app: app.into(),
            tool: name.into(),
            args: a,
            depth: out
                .parent()
                .unwrap()
                .strip_prefix(base)
                .unwrap()
                .components()
                .count(),
            inputs,
            sha256: String::new(),
        },
    ))
}
fn wrap(mut response: Value, extra: Value) -> Value {
    let report = &mut response["structuredContent"];
    for (k, v) in extra.as_object().unwrap() {
        report[k] = v.clone();
    }
    response["content"][0]["text"] = json!(response["structuredContent"].to_string());
    response
}
pub(super) fn dispatch(s: &Server, root: &Path, name: &str, args: &Value) -> io::Result<Value> {
    if matches!(name, "inspect_pdf" | "preview_pdf") {
        return super::proof::read_pdf(root, name, args);
    }
    if name == "inspect_links" {
        return Ok(text(scan(&folder(
            root,
            args["folder"].as_str().unwrap_or("."),
        )?)?));
    }
    if name == "refresh_link" {
        return refresh(s, root, args);
    }
    let Some((key, revision)) = destination(name, args) else {
        return live::dispatch(s, root, name, args);
    };
    let Some(target) = args[key]
        .as_str()
        .filter(|_| name != "fill_template" || args["apply"] == true)
    else {
        return (s.call)(root, name, args);
    };
    let out = visible(root, Path::new(target))?;
    let side = visible(root, &sidecar(&out))?;
    let previous = if side.try_exists()? {
        let (_, previous, rev) = load(root, &out)?;
        if previous.app != s.name || previous.tool != name {
            return Err(Error::other("This output belongs to another linked tool."));
        }
        Some(rev)
    } else {
        None
    };
    let (_, mut link) = recipe(root, &out, s.name, name, args)?;
    let result = (s.call)(root, name, args)?;
    let mut record = || -> io::Result<()> {
        link.sha256 = digest(&out)?;
        if result["structuredContent"][revision] != file_io::revision(&out)?.token() {
            return Err(file_io::changed());
        }
        file_io::write_checked(&side, &serde_json::to_vec_pretty(&link)?, previous.as_ref())?;
        Ok(())
    };
    let extra = match record() {
        Ok(()) => json!({"link":side}),
        Err(e) => json!({"link_warning":e.to_string()}),
    };
    Ok(wrap(result, extra))
}

fn refresh(s: &Server, root: &Path, args: &Value) -> io::Result<Value> {
    let out = visible(root, Path::new(args["path"].as_str().unwrap()))?;
    let (base, link, stamp) = load(root, &out)?;
    let mut a = link.args;
    let name = &link.tool;
    let (key, revision) = destination(name, &a).ok_or_else(file_io::changed)?;
    if s.name != link.app {
        return Err(Error::other(format!("Use {} to refresh.", link.app)));
    }
    let schema = &s
        .catalog
        .iter()
        .find(|t| t["name"] == *name)
        .ok_or_else(file_io::changed)?["inputSchema"];
    check(schema, &a)?;
    if a[key] != relative(&base, &out)?
        || a.get("apply").is_some()
        || (a.get("png_path").is_some() && a.get("pdf_path").is_some())
        || digest(&out)? != link.sha256
    {
        return Err(Error::other(
            "Edited output or invalid recipe. Review separately.",
        ));
    }
    let current = file_io::revision(&out)?.token();
    a[revision] = json!(current);
    let (_, plan) = recipe(&base, &out, s.name, name, &a)?;
    let mut preview = a.clone();
    if name != "fill_template" {
        preview.as_object_mut().unwrap().remove(key);
        preview.as_object_mut().unwrap().remove(revision);
    }
    let result = (s.call)(&base, name, &preview)?;
    let token = hash(&serde_json::to_vec(&json!([
        stamp.token(),
        current,
        plan.inputs,
        result["structuredContent"]
    ]))?);
    if args["apply"] != true {
        return Ok(wrap(
            result,
            json!({"review":token,"recipe":plan.args,"applied":false}),
        ));
    }
    if args["review"] != token {
        return Err(file_io::changed());
    }
    if name == "fill_template" {
        a["apply"] = json!(true);
        a["review"] = result["structuredContent"]["review"].clone();
    }
    check(schema, &a)?;
    Ok(wrap(dispatch(s, &base, name, &a)?, json!({"applied":true})))
}

pub fn scan(root: &Path) -> io::Result<Value> {
    scan_project(root, None)
}
pub fn scan_project(root: &Path, project: Option<&str>) -> io::Result<Value> {
    let mut folders = vec![root.to_owned()];
    let mut rows = BTreeMap::new();
    let mut stale = BTreeSet::new();
    let mut budget = 10000;
    while let Some(dir) = folders.pop() {
        for entry in fs::read_dir(dir)? {
            if budget == 0 {
                return Err(Error::other(
                    "Select a smaller project for dependency inspection.",
                ));
            }
            budget -= 1;
            let entry = entry?;
            let p = entry.path();
            if visible(root, &p).is_err() {
                continue;
            }
            let t = entry.file_type()?;
            if t.is_dir() {
                folders.push(p);
                continue;
            }
            if !t.is_file() {
                continue;
            }
            let rel = relative(root, &p)?;
            let Some(target) = rel.strip_suffix(".ark.json") else {
                continue;
            };
            let out = root.join(target);
            let Ok((base, link, _)) = load(root, &out) else {
                continue;
            };
            let out = visible(root, &out)?;
            let edited = digest(&out).ok().as_ref() != Some(&link.sha256);
            let mut changed = vec![];
            if link.tool == "export_fields"
                && let Some(signature) = project
                && folder(&base, link.args["folder"].as_str().unwrap_or("."))?.as_path() == root
                && let Ok((src, _)) = read(&out)
                && let Ok(fields) = serde_json::from_str::<Value>(&src)
                && fields["origin"]["identity"] != signature
            {
                changed.push("Project fields".to_string());
            }
            let mut inputs = vec![];
            for (key, old) in &link.inputs {
                let path = visible(&base, Path::new(key))?;
                let k = relative(root, &path)?;
                if digest(&path).ok().as_ref() != Some(old) {
                    changed.push(k.clone());
                }
                inputs.push(k);
            }
            if edited || !changed.is_empty() {
                stale.insert(target.to_owned());
            }
            rows.insert(target.to_owned(),json!({"path":target,"app":link.app,"tool":link.tool,"inputs":inputs,"changed":changed,"edited":edited}));
        }
    }
    loop {
        let n = stale.len();
        for (k, row) in &rows {
            if row["inputs"]
                .as_array()
                .unwrap()
                .iter()
                .any(|s| stale.contains(s.as_str().unwrap()))
            {
                stale.insert(k.clone());
            }
        }
        if stale.len() == n {
            break;
        }
    }
    for (k, v) in &mut rows {
        v["stale"] = json!(stale.contains(k));
    }
    Ok(json!({"links":rows.into_values().collect::<Vec<_>>(),"stale":stale}))
}
