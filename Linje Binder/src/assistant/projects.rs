//! Project operations use Binder's own serializers, revision checks and undo history.
use super::*;
use crate::{history::Transaction, project::Project, publication::Publication, update};
use ark_desktop::{
    document::{DocumentStyle, PaperSize, PdfCover, Settings},
    file_io,
};
use std::{collections::BTreeSet, io::Error};

pub(super) fn tools(project: &Value) -> Vec<Value> {
    let s = json!({"type":"string"});
    let flag = json!({"type":"boolean"});
    let order = json!({"type":"array","items":s,"minItems":1,"maxItems":1000,"description":"All chapter paths relative to the project, in reading order."});
    let mut config = json!({"name":s,"company":s,"author":s,"client":s,"website":s,"on_pages":flag,
        "variables":{"type":"object","additionalProperties":{"type":"string"},"description":"Named publication fields such as revision, owner and number. Empty values remove fields."},
        "style":{"type":"string","enum":DocumentStyle::ALL.map(|v|v.label())},
        "paper":{"type":"string","enum":["A4","A5","Letter"]},"landscape":flag,"numbered":flag,
        "contents_depth":{"type":"integer","minimum":1,"maximum":6},"contents":flag,"contents_title":s,"own_page":flag,"add_missing_titles":flag});
    let export = mcp::tool(
        "export_fields",
        "Return project and optional chapter fields for fill_template. Supply fields_path to write a portable JSON field set.",
        json!({"folder":s,"path":s,"fields_path":s,"fields_revision":s}),
        &[],
        false,
    );
    let mut out = vec![export];
    let mut add = |name, desc, mut fields: Value, required: &[&str]| {
        fields["folder"] = project["folder"].clone();
        fields["snapshot"] = json!({"type":"string","description":"Snapshot returned by inspect_project or the proposed change."});
        fields["apply"] = json!({"type":"boolean","description":"Default false. Review first, then set true with the same arguments, snapshot and review token."});
        fields["review"] = s.clone();
        out.push(mcp::tool(name, desc, fields, required, false));
    };
    add(
        "configure_project",
        "Propose project details, defaults and publication settings. Existing chapter overrides are preserved.",
        config.clone(),
        &[],
    );
    config["order"] = order.clone();
    config["follow_folder"] = json!({"type":"boolean","description":"Include future Markdown files automatically. Omit order when true."});
    add(
        "create_project",
        "Propose a Binder project in an existing folder. By default fix membership to all current chapters. Use order for a specific list or follow_folder=true to include future files. For an empty project, save chapters in Linje Writer then add them with set_membership. Review before applying.",
        config,
        &["name"],
    );
    let paths = |description: &str| json!({"type":"array","items":s,"minItems":1,"maxItems":1000,"description":description});
    add(
        "set_membership",
        "Review changes to a saved project's chapter list without changing chapter files. Use mode=fixed with add and/or remove arrays of exact project-relative paths using /. When switching to fixed, start with current chapters. Use mode=follow_folder alone to include all readable chapters now and on future scans. Review proposal.membership before applying.",
        json!({
            "mode":{"type":"string","enum":["fixed","follow_folder"]},
            "add":paths("Paths from inspect_project membership.outside."),
            "remove":paths("Current or missing chapters to exclude. Clears their category and reading order positions.")
        }),
        &["mode"],
    );
    add(
        "set_reading_order",
        "Reorder the complete project without moving source files.",
        json!({"order":order}),
        &["order"],
    );
    add(
        "set_inserts",
        "Replace the ordered list of project inserts. Place each before a Markdown chapter or omit before to append. Move inserts from a missing chapter before removing it with set_membership. A title adds a contents entry. Linje Solve flows in book style. PDF and Linje Layout count without margins unless show_margins fits them inside the text area. Reapply after reviewing changed files.",
        json!({"items":{"type":"array","minItems":0,"maxItems":128,"items":{"type":"object","properties":{"path":s,"before":s,"title":s,"show_margins":flag},"required":["path"],"additionalProperties":false}}}),
        &["items"],
    );
    add(
        "set_cover",
        "Choose a one-page PDF relative to the project. Supply its pdf_revision when applying, or use generated=true to restore a text cover.",
        json!({"pdf":s,"pdf_revision":s,"generated":flag,"title":s,"subtitle":s,"details":s}),
        &[],
    );
    add(
        "update_metadata",
        "Propose changes to one chapter. document_revision is the human-readable revision. Approval is only available in Binder.",
        json!({"path":s,"name":s,"number":s,"author":s,"owner":s,"tags":s,"document_revision":s,"revision_date":s,"valid_from":s,"review_date":s,"status":{"type":"string","enum":["Draft","Review"]}}),
        &["path"],
    );
    out.push(mcp::tool(
        "validate_project",
        "Check membership, publication layout, assets and document control without writing.",
        project.clone(),
        &[],
        true,
    ));
    out
}

pub(super) fn digest(value: &Value) -> String {
    use sha2::{Digest, Sha256};
    format!("{:x}", Sha256::digest(value.to_string()))
}

fn confirm(args: &Value, report: &mut Value, changes: Value) -> io::Result<bool> {
    let token = digest(&json!([report["snapshot"], changes]));
    report["review"] = json!(token);
    report["proposal"] = changes;
    report["applied"] = json!(false);
    if args["apply"] != true {
        return Ok(false);
    }
    if args["snapshot"] != report["snapshot"] || args["review"] != token {
        return Err(Error::other(
            "The review or project has changed. Review this proposal again.",
        ));
    }
    Ok(true)
}

pub(super) fn edit(
    folder: &Path,
    library: &Library,
    entries: &[&crate::Entry],
    name: &str,
    args: &Value,
    mut report: Value,
) -> io::Result<Value> {
    let arg = |k: &str| args[k].as_str();
    let get = |k: &str| arg(k).map(str::to_owned);
    for value in args.as_object().unwrap().values().filter_map(Value::as_str) {
        if value.len() > 2048 || value.chars().any(char::is_control) {
            return Err(Error::other("Use short, single-line values."));
        }
    }
    let mut project = library
        .project
        .as_deref()
        .cloned()
        .map(Ok)
        .unwrap_or_else(|| Project::open(folder))?;
    if name == "update_metadata" {
        let entry = entries
            .iter()
            .find(|e| e.source.relative == Path::new(arg("path").unwrap()))
            .ok_or_else(|| Error::other("Choose a project chapter."))?;
        let edit = update::Changes {
            name: get("name"),
            number: get("number"),
            author: get("author"),
            owner: get("owner"),
            tags: get("tags"),
            revision: get("document_revision"),
            revision_date: get("revision_date"),
            valid_from: get("valid_from"),
            review_date: get("review_date"),
            status: arg("status").map(|s| {
                if s == "Draft" {
                    library::Stage::Draft
                } else {
                    library::Stage::Review
                }
            }),
            ..Default::default()
        };
        edit.validate()?;
        let file = &entry.source;
        let change = edit
            .propose(file)?
            .ok_or_else(|| Error::other("No metadata changes."))?;
        if change.approval == update::Approval::Granted {
            return Err(Error::other("Approve in Binder."));
        }
        if confirm(
            args,
            &mut report,
            json!({"path":file.relative,"details":change.details,"requires_new_approval":change.approval==update::Approval::Needed,"source":change.text}),
        )? {
            let mut tx = Transaction::update(std::slice::from_ref(file), &edit, None)?;
            let result = update::apply_in(file, &edit, &mut tx, 0);
            tx.finish()?;
            report["revision"] = json!(result?.source.stamp.token());
            report["applied"] = json!(true);
        }
        return Ok(mcp::text(report));
    }
    if (name == "create_project") == project.saved() {
        return Err(Error::other(
            "Use create_project only for a new project and configure_project for an existing one.",
        ));
    }
    if name == "set_inserts" {
        let mut items: Vec<crate::inserts::Insert> = serde_json::from_value(args["items"].clone())?;
        for item in &mut items {
            if !item.before.is_empty()
                && !entries
                    .iter()
                    .any(|e| e.source.relative == Path::new(&item.before))
            {
                return Err(Error::other("Choose an existing chapter."));
            }
            item.sha256 = item.digest(folder)?;
        }
        project.rules.inserts = items;
    }
    let vals = &mut project.values;
    let r = &mut project.rules;
    for (key, dst) in [
        ("name", &mut vals.name),
        ("company", &mut vals.company),
        ("author", &mut vals.author),
        ("client", &mut vals.client),
        ("website", &mut vals.website),
    ] {
        if let Some(value) = get(key) {
            *dst = value
        }
    }
    if vals.name.trim().is_empty() && name != "set_membership" {
        return Err(Error::other("Enter a project name."));
    }
    if let Some(v) = args["on_pages"].as_bool() {
        vals.on_pages = v
    }
    if let Some(fields) = args["variables"].as_object() {
        for (key, value) in fields {
            if ["title", "name", "company", "client", "website", "author"].contains(&key.as_str())
                || !key
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-'))
            {
                return Err(Error::other(
                    "Use a unique field name with letters, numbers, - or _.",
                ));
            }
            let text = value.as_str().unwrap();
            if text.is_empty() {
                r.variables.remove(key);
            } else {
                r.variables.insert(key.to_owned(), text.to_owned());
            }
        }
        mcp::fields::validate(&r.variables)?;
    }
    if name == "create_project" && library.entries.is_empty() {
        r.style = Some(DocumentStyle::default());
    }
    if let Some(style) = arg("style") {
        r.style = DocumentStyle::ALL.into_iter().find(|s| s.label() == style)
    }
    if let Some(v) = arg("paper") {
        r.paper = Some(match v {
            "Letter" => PaperSize::Letter,
            "A5" => PaperSize::A5,
            _ => PaperSize::A4,
        })
    }
    if let Some(v) = args["landscape"].as_bool() {
        r.landscape = Some(v)
    }
    if let Some(v) = args["numbered"].as_bool() {
        r.numbered = Some(v)
    }
    if name == "create_project" {
        if args["follow_folder"] == true {
            if args.get("order").is_some() {
                return Err(Error::other(
                    "Choose either a fixed order or follow_folder.",
                ));
            }
        } else if args.get("order").is_none() {
            let list = membership::current(library)?;
            list.validate()?;
            r.document_list = Some(list);
        }
    }
    if let Some(order) = args["order"].as_array() {
        let keys: Vec<_> = order
            .iter()
            .map(|v| v.as_str().unwrap().to_owned())
            .collect();
        let known: BTreeSet<_> = entries
            .iter()
            .map(|e| e.source.relative.to_string_lossy().replace('\\', "/"))
            .collect();
        let list = crate::membership::DocumentList::new(keys.clone());
        list.validate()?;
        if list.files.len() != keys.len()
            || keys.iter().any(|k| !known.contains(k))
            || (name != "create_project" && keys.len() != known.len())
        {
            return Err(Error::other(
                "Choose existing chapters exactly once. Reordering requires all chapters.",
            ));
        }
        if name == "create_project" {
            r.document_list = Some(list)
        }
        r.reading_order = keys;
    }
    let first = r
        .reading_order
        .first()
        .and_then(|k| entries.iter().find(|e| e.source.relative == Path::new(k)))
        .or_else(|| entries.first());
    if name == "set_cover"
        || [
            "contents",
            "contents_depth",
            "contents_title",
            "own_page",
            "add_missing_titles",
        ]
        .iter()
        .any(|k| args.get(k).is_some())
    {
        let front = r.publication.get_or_insert_with(|| {
            first
                .map(|e| e.front.book_defaults())
                .unwrap_or_else(|| Publication::from_settings(&Settings::default()))
        });
        if let Some(v) = args["contents_depth"].as_u64() {
            front.contents_depth =
                ark_desktop::document::ContentsDepth::try_from(v as usize).map_err(Error::other)?;
        }
        if let Some(v) = args["contents"].as_bool() {
            front.contents = v
        }
        if let Some(v) = get("contents_title") {
            front.contents_title = v
        }
        if let Some(v) = args["own_page"].as_bool() {
            front.own_page = v
        }
        if let Some(v) = args["add_missing_titles"].as_bool() {
            front.add_missing_titles = v
        }
        if name == "set_cover" {
            let cover = &mut front.cover;
            if arg("pdf").is_some() == (args["generated"] == true) {
                return Err(Error::other("Choose either pdf or generated."));
            }
            cover.enabled = true;
            if let Some(title) = get("title") {
                cover.title = title;
                front.project_title = false;
            }
            if let Some(subtitle) = get("subtitle") {
                cover.subtitle = subtitle;
            }
            if let Some(details) = get("details") {
                cover.details = details;
            }
            cover.pdf = if let Some(pdf) = arg("pdf") {
                let path = mcp::resolve(folder, pdf, &["pdf"])?;
                let stamp = file_io::revision(&path)?;
                if (args["apply"] == true || arg("pdf_revision").is_some())
                    && arg("pdf_revision") != Some(&stamp.token())
                {
                    return Err(file_io::changed());
                }
                let mut layout = first.map(|e| e.layout.clone()).unwrap_or_default();
                if first.is_none() {
                    layout.paper = r.paper.unwrap_or_default();
                    layout.landscape = r.landscape.unwrap_or_default();
                }
                let link = PdfCover::select(&path, Some(&project.path), &layout)?;
                if file_io::revision(&path)? != stamp {
                    return Err(file_io::changed());
                }
                report["pdf_revision"] = json!(stamp.token());
                Some(link)
            } else {
                None
            };
        }
    }
    let mut extra = vec![];
    let mut proposal = json!({"values":project.values});
    if name == "set_membership" {
        let (change, sources) = membership::propose(library, r, args)?;
        proposal["membership"] = change;
        extra = sources;
    }
    proposal["settings"] = json!(project.rules);
    if confirm(args, &mut report, proposal)? {
        for source in entries.iter().map(|entry| &entry.source).chain(extra) {
            source.verify()?
        }
        project.save()?;
        report["applied"] = json!(true);
        report["project_revision"] = json!(project.stamp.map(|s| s.token()));
    }
    Ok(mcp::text(report))
}

#[test]
fn new_project_proposals_fix_membership_unless_following_the_folder() {
    let dir = crate::tests::Folder::new("New MCP project");
    let run = |args: Value| {
        call(&dir.0, "create_project", &args)
            .map(|v| v["structuredContent"]["proposal"]["settings"].clone())
    };
    let empty = run(json!({"name":"Book"})).unwrap();
    assert_eq!(empty["document_list"]["files"], json!([]));
    dir.put("A/Del ø.md", "# Chapter");
    let fixed = run(json!({"name":"Book"})).unwrap();
    assert_eq!(fixed["document_list"]["files"], json!(["A/Del ø.md"]));
    let follow = run(json!({"name":"Book","follow_folder":true})).unwrap();
    assert!(follow["document_list"].is_null());
    assert!(run(json!({"name":"Book","follow_folder":true,"order":["A/Del ø.md"]})).is_err());
    assert!(!dir.0.join(crate::project::FILE).exists());
}

#[test]
fn project_edits_require_a_current_review_and_preserve_order() {
    use std::fs;
    let dir = std::env::temp_dir().join(format!("Binder MCP ø {}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let dir = dir.canonicalize().unwrap();
    for k in ["A.md", "Ø.md"] {
        fs::write(dir.join(k), "# Title").unwrap()
    }
    let run =
        |name: &str, args: Value| call(&dir, name, &args).map(|v| v["structuredContent"].clone());
    let reviewed = |name: &str, mut args: Value| {
        let proposal = run(name, args.clone()).unwrap();
        args["apply"] = json!(true);
        args["review"] = proposal["review"].clone();
        args["snapshot"] = proposal["snapshot"].clone();
        args
    };
    let create = reviewed(
        "create_project",
        json!({"name":"Book","order":["Ø.md","A.md"],"style":"Corporate","contents":true}),
    );
    assert!(!dir.join(crate::project::FILE).exists());
    run("create_project", create.clone()).unwrap();
    assert!(run("create_project", create).is_err());
    let info = run("inspect_project", json!({})).unwrap();
    assert_eq!(info["documents"][0]["path"], "Ø.md");
    assert_eq!(info["settings"]["publication"]["contents_depth"], 2);
    let deep = reviewed("configure_project", json!({"contents_depth":4}));
    run("configure_project", deep).unwrap();
    assert_eq!(
        run("inspect_project", json!({})).unwrap()["settings"]["publication"]["contents_depth"],
        4
    );
    let palette = run("export_fields", json!({})).unwrap();
    assert_eq!(palette["fields"]["project.style"], "Corporate");
    assert!(
        palette["fields"]["project.accent"]
            .as_str()
            .unwrap()
            .starts_with('#')
    );
    let update = reviewed("configure_project", json!({"company":"Ås"}));
    assert!(run("set_reading_order", json!({"order":["A.md","A.md"]})).is_err());
    let order = reviewed("set_reading_order", json!({"order":["A.md","Ø.md"]}));
    run("set_reading_order", order).unwrap();
    assert!(run("configure_project", update).is_err());
    let meta = reviewed(
        "update_metadata",
        json!({"path":"A.md","owner":"Åse","number":"B-1"}),
    );
    run("update_metadata", meta.clone()).unwrap();
    assert!(run("update_metadata", meta).is_err());
    assert!(
        fs::read_to_string(dir.join("A.md"))
            .unwrap()
            .contains("Åse")
    );
    let info = run("validate_project", json!({})).unwrap();
    assert_eq!(info["valid"], true);
    let pages = info["pages"].as_u64().unwrap();
    run("export_pdf", json!({"pdf_path":"Original.pdf"})).unwrap();
    fs::write(dir.join("Måling.solve"), "Length = 2 m").unwrap();
    let items = json!({"items":[{"path":"Måling.solve","before":"Ø.md","title":"Measure"},{"path":"Original.pdf","title":"Annex"}]});
    run("set_inserts", reviewed("set_inserts", items)).unwrap();
    let mixed = run("validate_project", json!({})).unwrap();
    assert_eq!(mixed["pages"], pages * 2 + 1);
    run("export_pdf", json!({"pdf_path":"Mixed.pdf"})).unwrap();
    fs::write(dir.join("Måling.solve"), "Length = 4 m").unwrap();
    assert!(run("export_pdf", json!({"pdf_path":"Stale.pdf"})).is_err());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn two_tall_inserts_require_history_and_can_retry_the_same_review() {
    let folder = crate::tests::Folder::new("MCP inserts");
    folder.put("Body.md", "# Report");
    folder.put("One.solve", "A = 2");
    folder.put("Two.solve", "B = 3");
    let run = |name: &str, args: Value| {
        call(&folder.0, name, &args).map(|v| v["structuredContent"].clone())
    };
    let review = |name: &str, mut args: Value| {
        let plan = run(name, args.clone()).unwrap();
        args["apply"] = json!(true);
        args["review"] = plan["review"].clone();
        args["snapshot"] = plan["snapshot"].clone();
        args
    };
    run(
        "create_project",
        review(
            "create_project",
            json!({"name":"Report","style":"Technical"}),
        ),
    )
    .unwrap();
    let path = folder.0.join(crate::project::FILE);
    let before = std::fs::read(&path).unwrap();
    let args = review(
        "set_inserts",
        json!({"items":[{"path":"One.solve"},{"path":"Two.solve"}]}),
    );
    let store = crate::history::Store::for_file(&path).unwrap();
    std::fs::write(&store.dir, b"blocked").unwrap();
    assert!(run("set_inserts", args.clone()).is_err());
    assert_eq!(std::fs::read(&path).unwrap(), before);
    std::fs::remove_file(&store.dir).unwrap();
    run("set_inserts", args.clone()).unwrap();
    assert!(run("set_inserts", args).is_err());
    assert_eq!(
        store.list().unwrap()[0].original(0).unwrap().as_bytes(),
        before
    );
    let reopened = Project::open(&folder.0).unwrap();
    assert_eq!(reopened.rules.inserts.len(), 2);
    assert_eq!(run("validate_project", json!({})).unwrap()["valid"], true);
}
