//! Review checked changes before writing. Approvals stay in the desktop app.
mod archive;
mod membership;
mod projects;
mod releases;
use crate::{Library, library, publish};
use ark_desktop::mcp;
use serde_json::{Value, json};
use std::{io, path::Path};

pub fn serve() -> io::Result<()> {
    let project = json!({"folder":{"type":"string","description":"Project folder, default ."}});
    let mut tools = vec![
        mcp::tool(
            "create_folder",
            "Create one new empty project folder under an existing workspace directory. Then use create_project.",
            project.clone(),
            &["folder"],
            false,
        ),
        mcp::tool(
            "guide",
            "Read the Linje Binder guide for organizing existing chapters and publishing a project. For standalone Markdown authoring use Linje Writer.",
            json!({}),
            &[],
            true,
        ),
        mcp::tool(
            "inspect_project",
            "List chapters in reading order. Check membership.mode, membership.outside for other saved Markdown files and membership.missing for absent chapters before using set_membership.",
            project.clone(),
            &[],
            true,
        ),
        mcp::tool(
            "register",
            "Generate a Markdown register without writing files.",
            project.clone(),
            &[],
            true,
        ),
    ];
    tools.push(archive::tool());
    tools.extend(releases::tools());
    tools.extend(projects::tools(&project));
    tools.extend(mcp::render_tools(project, &[]));
    mcp::Server {
        name: env!("CARGO_PKG_NAME"),
        version: env!("CARGO_PKG_VERSION"),
        instructions: "Linje Binder organizes and publishes projects from saved Markdown chapters. Linje Writer handles standalone writing and chapter text. \
            Use guide and inspect_project. Create a folder and project only when needed. Use set_membership to add saved chapters to a fixed list, then set_reading_order to reorder them. Combine Linje Solve, Linje Layout and PDF via set_inserts. Check dependencies, validate_project and preview before export_pdf. Use archive_project for editable sources. \
            Present proposed project changes to the user before repeating with apply, snapshot and review. Approve only in Linje Binder.",
        catalog: tools,
        call,
    }
    .serve()
}
pub(crate) fn identity(p: &crate::project::Project) -> String {
    projects::digest(&json!([p.values, p.rules.style, p.rules.variables]))
}
fn call(root: &Path, name: &str, args: &Value) -> io::Result<Value> {
    if name == "create_folder" {
        let folder = mcp::new_folder(root, args["folder"].as_str().unwrap())?;
        std::fs::create_dir(&folder)?;
        return Ok(mcp::text(json!({"folder":folder,"created":true})));
    }
    if name == "guide" {
        return Ok(mcp::text(
            json!({"workspace":root,"guide":include_str!("../help/user-guide.md")}),
        ));
    }
    let folder = mcp::folder(root, args["folder"].as_str().unwrap_or("."))?;
    let config = crate::project::config_path(&folder)?;
    if config.is_symlink() {
        return Err(io::Error::other("Use an ordinary project file."));
    }
    let library = Library::scan(&folder, |count| count <= 1000)?;
    let mut indices: Vec<_> = (0..library.entries.len()).collect();
    library.reading_order(&mut indices);
    let entries: Vec<_> = indices.iter().map(|&i| &library.entries[i]).collect();
    let incomplete = library
        .fixed()
        .is_some_and(|list| list.files.len() != entries.len())
        || !library.errors.is_empty();
    let documents: Vec<_> = entries
        .iter()
        .map(|entry| {
            json!({
                "path": entry.source.relative,
                "title": entry.title,
                "status": entry.status(),
                "fields":entry.fields,"style":entry.style.label(),"layout":entry.layout,
                "can_publish":entry.fields.can_publish(entry.changed,false),
                "changed": entry.changed,
                "revision": entry.source.stamp.token(),
            })
        })
        .collect();
    let mut report = json!({
        "folder": folder,
        "errors": library.errors,
        "incomplete": incomplete,
        "documents": documents,
    });
    let project = library.project.as_ref();
    if matches!(
        name,
        "inspect_project" | "set_membership" | "validate_project"
    ) {
        report["membership"] = membership::inspect(&library)?;
    }
    report["project_revision"] = json!(project.and_then(|p| p.stamp.as_ref()).map(|s| s.token()));
    report["snapshot"] = json!(projects::digest(&json!([
        report["project_revision"],
        report["documents"]
    ])));
    if let Some(p) = project {
        report["identity"] = json!(
            p.rules
                .style
                .or_else(|| entries.first().map(|e| e.style))
                .unwrap_or_default()
                .publication_fields()
        );
        report["values"] = json!(p.values);
        report["settings"] = json!(p.rules);
    }
    if matches!(
        name,
        "inspect_project" | "validate_project" | "publish" | "export_pdf"
    ) {
        let mut links = mcp::links::scan_project(&folder, project.map(|p| identity(p)).as_deref())
            .unwrap_or_else(|e| json!({"error":e.to_string()}));
        let affected = archive::affected(&folder, &entries, project.map(|p| p.as_ref()), &links);
        links["affected"] = json!(affected);
        if !affected.is_empty() && name == "publish" && args["draft"] != true {
            return Err(io::Error::other(format!(
                "Review outdated links before publishing: {}",
                affected.join(", ")
            )));
        }
        if let Some(p) = project {
            let mut changed = vec![];
            for item in &p.rules.inserts {
                if !item.before.is_empty()
                    && !entries
                        .iter()
                        .any(|e| e.source.relative == Path::new(&item.before))
                {
                    changed.push(format!("{} · Missing anchor {}", item.path, item.before));
                } else if let Err(err) = item.verify(&folder) {
                    changed.push(format!("{} · {err}", item.path));
                }
            }
            links["insert_issues"] = json!(changed);
            if !changed.is_empty() && name != "inspect_project" {
                if name == "validate_project" {
                    report["valid"] = json!(false);
                    report["issues"] = json!(changed);
                    report["dependencies"] = links;
                    return Ok(mcp::text(report));
                }
                return Err(io::Error::other(changed.join("\n")));
            }
        }
        report["dependencies"] = links;
    }
    match name {
        "inspect_project" => return Ok(mcp::text(report)),
        "register" => {
            report["markdown"] = json!(publish::register(entries.into_iter()));
            return Ok(mcp::text(report));
        }
        _ => (),
    }
    if name == "validate_project" && (incomplete || entries.is_empty()) {
        report["valid"] = json!(false);
        report["issues"] = if !incomplete && library.fixed().is_some() {
            json!([
                "Save a chapter with Linje Writer if needed, then use set_membership with mode=fixed and add paths from membership.outside."
            ])
        } else {
            json!(["Add chapters and resolve missing or unreadable files."])
        };
        return Ok(mcp::text(report));
    }
    // A known missing path can be removed from the list. Never infer removal
    // from a read error, an inaccessible directory or a skipped link.
    if incomplete && !membership::can_repair(&library, name) {
        return Err(io::Error::other(
            "Resolve missing or unreadable project files in Binder first.",
        ));
    }
    if name == "archive_project" {
        return archive::create(root, &folder, &entries, args, &report);
    }
    if let Some(previous) = args["previous"].as_str() {
        report["changes"] = releases::compare(root, previous, &entries, &report)?;
        if name == "compare_revisions" {
            return Ok(mcp::text(report));
        }
    }
    if name == "export_fields" {
        let mut values = project
            .and_then(|p| p.rules.style)
            .or_else(|| entries.first().map(|e| e.style))
            .unwrap_or_default()
            .publication_fields();
        if let Some(p) = project {
            for (key, val) in ["name", "company", "author", "client", "website"]
                .into_iter()
                .zip(p.values.fields())
            {
                values.insert(format!("project.{key}"), val.to_owned());
            }
            values.insert("project.title".into(), p.values.name.clone());
            for (k, v) in &p.rules.variables {
                values.insert(format!("project.{k}"), v.clone());
            }
            p.verify()?;
        }
        if let Some(path) = args["path"].as_str() {
            let e = entries
                .iter()
                .find(|e| e.source.relative == Path::new(path))
                .ok_or_else(|| io::Error::other("Choose a project chapter."))?;
            e.source.verify()?;
            let f = &e.fields;
            for (k, v) in [
                ("name", f.display_title()),
                ("number", &f.number),
                ("owner", &f.owner),
                ("author", f.author_name()),
                ("revision", &f.revision),
                ("status", e.status()),
                ("valid_from", &f.valid_from),
                ("review_date", &f.review_date),
            ] {
                values.insert(format!("document.{k}"), v.to_owned());
            }
        }
        return mcp::fields::publish(
            root,
            args,
            &values,
            json!({"origin":{"identity":project.map(|p|identity(p)),"project":report["snapshot"],"document":args["path"]}}),
        );
    }
    if !matches!(
        name,
        "publish" | "validate_project" | "inspect_layout" | "preview" | "export_pdf"
    ) {
        let mut result =
            projects::edit(&folder, &library, &entries, name, args, report)?["structuredContent"]
                .take();
        if result["applied"] == true {
            let old = result["snapshot"].take();
            result["reviewed_snapshot"] = old;
            result["state"] = json!("saved");
            match call(root, "inspect_project", &json!({"folder":folder})) {
                Ok(mut refreshed) => {
                    for key in [
                        "values",
                        "settings",
                        "documents",
                        "membership",
                        "snapshot",
                        "identity",
                        "project_revision",
                        "dependencies",
                        "incomplete",
                        "errors",
                    ] {
                        result[key] = refreshed["structuredContent"][key].take();
                    }
                }
                Err(err) => {
                    result["refresh_error"] = json!(err.to_string());
                    for key in ["values", "settings", "documents", "membership", "identity"] {
                        result[key] = Value::Null;
                    }
                }
            }
        } else {
            result["state"] = json!("proposal");
        }
        return Ok(mcp::text(result));
    }
    let sources: Vec<_> = entries.iter().map(|e| e.source.clone()).collect();
    let preview = publish::Export::default().book(&sources, &library::today(), |_| true)?;
    report["pages"] = json!(preview.paper.page_count());
    report["issues"] = json!(preview.issues);
    if name == "validate_project" {
        report["valid"] = json!(preview.issues.is_empty());
        report["ready_to_publish"] = json!(
            preview.issues.is_empty()
                && report["dependencies"]["affected"]
                    .as_array()
                    .is_none_or(Vec::is_empty)
                && entries
                    .iter()
                    .all(|e| e.fields.can_publish(e.changed, false))
        );
        return Ok(mcp::text(report));
    }
    if name == "inspect_layout" {
        report["layout"] = preview
            .paper
            .inspect_layout(args["page"].as_u64().unwrap_or(1) as usize)?;
        return Ok(mcp::text(report));
    }
    if name == "preview" {
        return mcp::preview(&preview.paper, report, args);
    }
    if !preview.issues.is_empty() {
        return Err(io::Error::other(preview.problems()));
    }
    crate::inserts::verify(&sources)?;
    for source in sources {
        source.verify()?;
        source.verify_project()?;
    }
    if name == "publish" {
        return releases::write(
            root,
            args,
            report,
            &entries,
            &preview.paper.pdf_with(mcp::pdf_profile(root, args)?)?,
        );
    }
    mcp::export_pdf(root, &preview.paper, report, args)
}
