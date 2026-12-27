//! A portable project is independent of a review package. Keep originals and
//! their paths, including the single project configuration file. Never walk
//! arbitrary folders into an archive.
use super::*;
use ark_desktop::{
    document::Document,
    file_io,
    markdown::{self, ImageSource},
    zip_store::Store,
};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::Error,
    path::PathBuf,
};

pub(super) fn tool() -> Value {
    let s = json!({"type":"string"});
    mcp::tool(
        "archive_project",
        "Review the exact source tree before writing a new ZIP. Includes project, chapters, inserts, local assets and their Linje links. List additional originals or templates in include. Repeat with review, snapshot and apply=true.",
        json!({"folder":s,"zip_path":s,"include":{"type":"array","items":s,"minItems":0,"maxItems":256},"snapshot":s,"review":s,"apply":{"type":"boolean"}}),
        &["zip_path"],
        false,
    )
}
const TYPES: &[&str] = &[
    "md", "markdown", "mdown", "mkd", "solve", "tall", "layout", "folio", "json", "txt", "pdf",
    "png", "jpg", "jpeg", "webp", "gif", "bmp", "tiff", "tif", "csv",
];
fn hash(data: &[u8]) -> String {
    format!("{:x}", Sha256::digest(data))
}
fn local(folder: &Path, path: &Path) -> io::Result<PathBuf> {
    let p = mcp::resolve(folder, &path.to_string_lossy(), TYPES)?;
    if !p.is_file() {
        return Err(Error::other(format!("Missing {}", p.display())));
    }
    Ok(p)
}
fn assets(p: &Path, queue: &mut Vec<PathBuf>) -> io::Result<()> {
    let ext = p
        .extension()
        .unwrap_or_default()
        .to_string_lossy()
        .to_ascii_lowercase();
    if library::markdown(p) {
        let doc = Document::from_markdown(&mcp::read(p)?.0);
        for pdf in doc.settings.titles().filter_map(|page| page.pdf.as_ref()) {
            if Path::new(&pdf.path).is_absolute() {
                return Err(Error::other("Choose a project-relative chapter cover."));
            }
            queue.push(pdf.resolve(Some(p))?);
        }
        for b in markdown::parse(&doc.text, Some(p)) {
            let mut spans = b.spans;
            if let markdown::BlockKind::TableRow { cells, .. } = b.kind {
                spans.extend(cells.into_iter().flatten());
            }
            for span in spans {
                match span.image {
                    Some(ImageSource::Local(file)) => {
                        if doc.text.contains(file.to_string_lossy().as_ref()) {
                            return Err(Error::other("Use relative paths for local images."));
                        }
                        queue.push(file)
                    }
                    Some(_) => {
                        return Err(Error::other(
                            "Save remote or unavailable images in the project before archiving.",
                        ));
                    }
                    None => (),
                }
            }
        }
    } else if ext == "layout" || ext == "folio" {
        for line in mcp::read(p)?.0.lines() {
            if let Some((k, v)) = line.split_once(':')
                && k.trim().eq_ignore_ascii_case("image")
                && !v.trim().is_empty()
            {
                if Path::new(v.trim()).is_absolute() {
                    return Err(Error::other("Use project-relative images in Linje Layout."));
                }
                queue.push(p.parent().unwrap().join(v.trim()));
            }
        }
    }
    Ok(())
}

// Limit publication holds to the selected book. Experiments, unrelated
// generated files and older editions may coexist in the project folder.
pub(super) fn affected(
    folder: &Path,
    entries: &[&crate::Entry],
    project: Option<&crate::project::Project>,
    links: &Value,
) -> Vec<String> {
    let mut stale: BTreeSet<_> = links["stale"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(|s| folder.join(s))
        .collect();
    if stale.is_empty() {
        return vec![];
    }
    let mut files: Vec<_> = entries.iter().map(|e| e.source.path.clone()).collect();
    if let Some(p) = project {
        files.extend(p.rules.inserts.iter().map(|i| folder.join(&i.path)));
        if let Some(cover) = p
            .rules
            .publication
            .as_ref()
            .and_then(|r| r.cover.pdf.as_ref())
            && let Ok(path) = cover.resolve(Some(&p.path))
        {
            files.push(path);
        }
    }
    let mut affected = vec![];
    for file in files {
        let mut inputs = vec![];
        if local(folder, &file).is_ok() {
            let _ = assets(&file, &mut inputs);
        }
        let uses_stale = |path: &Path| {
            // Windows file URLs lose the verbatim prefix of the MCP root.
            // Resolve through the workspace checks before comparing paths.
            #[cfg(windows)]
            if !path.starts_with(folder)
                && let Ok(resolved) = mcp::resolve(folder, &path.to_string_lossy(), TYPES)
            {
                return stale.contains(&resolved);
            }
            stale.contains(path)
        };
        if uses_stale(&file) || inputs.iter().any(|p| uses_stale(p)) {
            affected.push(
                file.strip_prefix(folder)
                    .unwrap_or(&file)
                    .to_string_lossy()
                    .into_owned(),
            );
            stale.insert(file);
        }
    }
    affected.sort();
    affected.dedup();
    affected
}

pub(super) fn create(
    root: &Path,
    folder: &Path,
    entries: &[&crate::Entry],
    args: &Value,
    report: &Value,
) -> io::Result<Value> {
    let target = mcp::resolve(root, args["zip_path"].as_str().unwrap(), &["zip"])?;
    if target.try_exists()? {
        return Err(Error::other("Choose a new archive name."));
    }
    let config = crate::project::config_path(folder)?;
    let mut queue: Vec<_> = entries.iter().map(|e| e.source.path.clone()).collect();
    if config.is_file() {
        let p = crate::project::Project::open(folder)?;
        if let Some(pdf) = p.rules.publication.and_then(|f| f.cover.pdf) {
            if Path::new(&pdf.path).is_absolute() {
                return Err(Error::other("Use a relative cover path."));
            }
            let file = pdf.resolve(Some(&config))?;
            if let Some(original) = ["layout", "folio"]
                .map(|ext| file.with_extension(ext))
                .into_iter()
                .find(|p| p.is_file())
            {
                queue.push(original);
            }
            queue.push(file);
        }
        for item in &p.rules.inserts {
            queue.push(item.source(folder)?);
        }
    }
    for value in args["include"].as_array().into_iter().flatten() {
        queue.push(PathBuf::from(value.as_str().unwrap()));
    }
    let links = mcp::links::scan(folder)?;
    let mut seen = BTreeSet::new();
    let mut sources = BTreeMap::new();
    if config.is_file() {
        sources.insert(
            config.file_name().unwrap().to_string_lossy().into_owned(),
            config,
        );
    }
    while let Some(file) = queue.pop() {
        let path = local(folder, &file)?;
        let name = path
            .strip_prefix(folder)
            .map_err(Error::other)?
            .to_str()
            .ok_or_else(file_io::changed)?
            .replace(std::path::MAIN_SEPARATOR, "/");
        if sources.contains_key(&name) {
            continue;
        }
        if name.len() > 1024
            || name.contains(['\\', ':'])
            || name.chars().any(char::is_control)
            || !seen.insert(name.to_lowercase())
            || sources.len() > 4096
        {
            return Err(Error::other(
                "Check duplicate names, non-portable paths or project size.",
            ));
        }
        assets(&path, &mut queue)?;
        let side = folder.join(format!("{name}.ark.json"));
        if side.try_exists()? {
            let link = links["links"]
                .as_array()
                .unwrap()
                .iter()
                .find(|v| v["path"] == name)
                .ok_or_else(|| Error::other(format!("Check link for {name}.")))?;
            queue.push(side);
            for input in link["inputs"].as_array().unwrap() {
                queue.push(PathBuf::from(input.as_str().unwrap()));
            }
        }
        sources.insert(name, path);
    }
    if sources.is_empty() {
        return Err(Error::other("Choose a saved project or add sources."));
    }
    let mut files = BTreeMap::new();
    let mut size = 0;
    for (name, path) in &sources {
        size += fs::symlink_metadata(path)?.len();
        if size > 256 * 1024 * 1024 {
            return Err(Error::other("Use up to 256 MiB of project sources."));
        }
        files.insert(name, mcp::links::digest(path)?);
    }
    let mut result = json!({"zip_path":target,"snapshot":report["snapshot"],"files":files,"bytes":size,"applied":false});
    let review = projects::digest(&result);
    result["review"] = json!(review);
    if args["apply"] == true {
        if args["review"] != review || args["snapshot"] != report["snapshot"] {
            return Err(file_io::changed());
        }
        let mut zip = Store::default();
        for (name, p) in &sources {
            if p.is_symlink() || !p.is_file() {
                return Err(file_io::changed());
            }
            let data = fs::read(p)?;
            if hash(&data) != files[name] {
                return Err(file_io::changed());
            }
            zip.add(name, &data)?;
        }
        for e in entries {
            e.source.verify()?;
        }
        let bytes = zip.finish();
        file_io::write_checked(&target, &bytes, None)?;
        result["sha256"] = json!(hash(&bytes));
        result["applied"] = json!(true);
    }
    Ok(mcp::text(result))
}
