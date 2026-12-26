//! Binder's scanner supplies every candidate. Never open a path from an edit request.
use super::*;
use crate::{
    categories::key, inventory::Problem, library::Source, membership::DocumentList, project::Rules,
};
use std::{collections::BTreeSet, io::Error};

pub(super) fn inspect(library: &Library) -> io::Result<Value> {
    let mode = if library.project.is_none() {
        "unconfigured"
    } else if library.fixed().is_some() {
        "fixed"
    } else {
        "follow_folder"
    };
    let outside = library
        .inventory
        .others
        .iter()
        .map(|s| key(&s.relative))
        .collect::<io::Result<Vec<_>>>()?;
    let mut missing = vec![];
    let mut unavailable = vec![];
    for gap in &library.inventory.gaps {
        if gap.problem == Problem::Missing {
            missing.push(key(&gap.path)?);
        } else {
            unavailable.push(key(&gap.path)?);
        }
    }
    Ok(json!({"mode":mode,"outside":outside,"missing":missing,"unavailable":unavailable}))
}

pub(super) fn can_repair(library: &Library, tool: &str) -> bool {
    let gaps = &library.inventory.gaps;
    if library.fixed().is_none()
        || !library.errors.is_empty()
        || gaps.is_empty()
        || gaps.iter().any(|gap| gap.problem != Problem::Missing)
    {
        return false;
    }
    // Removing a chapter requires moving its inserts first. The replacement
    // list must still pass the normal anchor, file and review checks.
    tool == "set_membership"
        || (tool == "set_inserts"
            && library.project.as_ref().is_some_and(|project| {
                project
                    .rules
                    .inserts
                    .iter()
                    .any(|item| gaps.iter().any(|gap| gap.path == Path::new(&item.before)))
            }))
}

pub(super) fn current(library: &Library) -> io::Result<DocumentList> {
    let files = library
        .entries
        .iter()
        .map(|entry| key(&entry.source.relative))
        .collect::<io::Result<Vec<_>>>()?;
    Ok(DocumentList::new(files))
}

fn paths(args: &Value, field: &str) -> io::Result<BTreeSet<String>> {
    let mut paths = BTreeSet::new();
    if let Some(items) = args.get(field) {
        for item in items
            .as_array()
            .ok_or_else(|| Error::other("Expected chapter paths."))?
        {
            let path = item.as_str().unwrap_or_default();
            if !crate::membership::valid(path) || !paths.insert(path.to_owned()) {
                return Err(Error::other(
                    "Use unique, relative Markdown paths with / separators.",
                ));
            }
        }
    }
    Ok(paths)
}

pub(super) fn propose<'a>(
    library: &'a Library,
    rules: &mut Rules,
    args: &Value,
) -> io::Result<(Value, Vec<&'a Source>)> {
    let mut add = paths(args, "add")?;
    let mut remove = paths(args, "remove")?;
    let outside = &library.inventory.others;
    match args["mode"].as_str() {
        Some("fixed") => {
            if rules.document_list.is_none() {
                rules.document_list = Some(current(library)?);
            }
            let list = rules.document_list.as_ref().unwrap();
            if remove.iter().any(|path| !list.contains(Path::new(path))) {
                return Err(Error::other(
                    "Remove only current or missing project chapters.",
                ));
            }
            rules.reconnect(&[], &remove, &add)?;
        }
        Some("follow_folder") => {
            if !add.is_empty() || !remove.is_empty() {
                return Err(Error::other("Use follow_folder without add or remove."));
            }
            for source in outside {
                add.insert(key(&source.relative)?);
            }
            for gap in &library.inventory.gaps {
                remove.insert(key(&gap.path)?);
            }
            rules.document_list = None;
        }
        _ => return Err(Error::other("Choose fixed or follow_folder.")),
    }
    if rules.document_list.as_ref() == library.fixed() {
        return Err(Error::other("No change to project membership."));
    }
    for item in &rules.inserts {
        if !item.before.is_empty()
            && remove
                .iter()
                .any(|path| Path::new(path) == Path::new(&item.before))
        {
            return Err(Error::other(format!(
                "Use set_inserts to move {} before removing its anchor {}.",
                item.path, item.before
            )));
        }
    }
    let mut sources = vec![];
    let mut added = vec![];
    for source in outside {
        let path = key(&source.relative)?;
        if add.contains(&path) {
            // Include the selected outside revisions in the review, without making
            // unrelated files part of every book or publication snapshot.
            added.push(json!({"path":path,"revision":source.stamp.token()}));
            sources.push(source);
        }
    }
    if added.len() != add.len() {
        return Err(Error::other(
            "Add only paths from inspect_project membership.outside.",
        ));
    }
    Ok((
        json!({"mode":args["mode"],"added":added,"removed":remove}),
        sources,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        history::Store,
        project::{FILE, Project},
        tests::Folder,
    };
    use std::fs;

    fn run(folder: &Folder, args: Value) -> io::Result<Value> {
        call(&folder.0, "set_membership", &args).map(|v| v["structuredContent"].clone())
    }

    fn reviewed(folder: &Folder, mut args: Value) -> Value {
        let plan = run(folder, args.clone()).unwrap();
        assert_eq!(plan["state"], "proposal");
        args["apply"] = json!(true);
        args["snapshot"] = plan["snapshot"].clone();
        args["review"] = plan["review"].clone();
        args
    }

    fn fixed(folder: &Folder, files: &[&str]) -> Project {
        let mut p = Project::open(&folder.0).unwrap();
        p.rules.reading_order = files.iter().map(|s| s.to_string()).collect();
        p.rules.document_list = Some(DocumentList::new(p.rules.reading_order.clone()));
        p.save().unwrap();
        p
    }

    #[test]
    fn first_chapter_needs_current_review_and_history() {
        let d = Folder::new("Empty project");
        let p = fixed(&d, &[]);
        let before = fs::read_to_string(&p.path).unwrap();
        let path = "Del 1/Øvelse.md";
        d.put(path, "# First");
        d.put("Utkast.md", "# Draft");
        let args = json!({"mode":"fixed","add":[path]});
        let plan = run(&d, args.clone()).unwrap();
        assert_eq!(plan["membership"]["outside"], json!([path, "Utkast.md"]));
        assert_eq!(plan["proposal"]["membership"]["added"][0]["path"], path);
        assert_eq!(plan["documents"], json!([]));
        let stale = reviewed(&d, args.clone());
        d.put(path, "# Updated");
        assert!(run(&d, stale).is_err());
        let request = reviewed(&d, args);
        let mut changed = request.clone();
        changed["add"] = json!(["Utkast.md"]);
        assert!(run(&d, changed).is_err());
        let store = Store::for_file(&p.path).unwrap();
        fs::write(&store.dir, "blocked").unwrap();
        assert!(run(&d, request.clone()).is_err());
        assert_eq!(fs::read_to_string(&p.path).unwrap(), before);
        fs::remove_file(&store.dir).unwrap();
        let saved = run(&d, request.clone()).unwrap();
        assert_eq!(saved["state"], "saved");
        assert_eq!(saved["membership"]["outside"], json!(["Utkast.md"]));
        assert_eq!(saved["settings"]["document_list"]["files"], json!([path]));
        assert_eq!(saved["documents"].as_array().unwrap().len(), 1);
        assert_eq!(store.list().unwrap()[0].original(0).unwrap(), before);
        assert!(run(&d, request).is_err());
    }

    #[test]
    fn keep_order_categories_and_insert_anchors_when_changing_membership() {
        let d = Folder::new("Change list");
        for file in ["A.md", "B.md", "C.md", "D.md"] {
            d.put(file, file);
        }
        let mut p = fixed(&d, &["C.md", "B.md", "A.md"]);
        let category = p.rules.categories.create("", "Manual").unwrap();
        for file in ["C.md", "B.md"] {
            p.rules
                .categories
                .documents
                .insert(file.into(), category.clone());
        }
        d.put("Budget.solve", "Total = 123");
        let mut insert = crate::inserts::Insert {
            path: "Budget.solve".into(),
            before: "C.md".into(),
            ..Default::default()
        };
        insert.sha256 = insert.digest(&d.0).unwrap();
        p.rules.inserts.push(insert);
        p.save().unwrap();
        assert!(run(&d, json!({"mode":"fixed","remove":["C.md"]})).is_err());
        let swap = reviewed(&d, json!({"mode":"fixed","add":["D.md"],"remove":["B.md"]}));
        let saved = run(&d, swap).unwrap();
        assert_eq!(
            saved["settings"]["reading_order"],
            json!(["C.md", "A.md", "D.md"])
        );
        let rules = Project::open(&d.0).unwrap().rules;
        assert_eq!(rules.categories.documents.len(), 1);
        assert_eq!(rules.categories.documents["C.md"], category);
        assert_eq!(rules.inserts[0].before, "C.md");
        assert_eq!(fs::read_to_string(d.0.join("B.md")).unwrap(), "B.md");
        let follow = json!({"mode":"follow_folder"});
        let stale = reviewed(&d, follow.clone());
        d.put("Extra.md", "new");
        assert!(run(&d, stale).is_err());
        let saved = run(&d, reviewed(&d, follow)).unwrap();
        assert_eq!(saved["membership"]["mode"], "follow_folder");
        assert_eq!(saved["documents"].as_array().unwrap().len(), 5);
        let freeze = reviewed(&d, json!({"mode":"fixed","remove":["Extra.md"]}));
        let saved = run(&d, freeze).unwrap();
        assert_eq!(saved["membership"]["outside"], json!(["Extra.md"]));
        assert_eq!(saved["membership"]["mode"], "fixed");
        d.put("Later.md", "new");
        assert_eq!(d.scan().entries.len(), 4);
    }

    #[test]
    fn missing_chapter_can_be_removed_but_errors_still_block_edits() {
        let d = Folder::new("Missing chapter");
        fixed(&d, &["Missing.md"]);
        let request = json!({"mode":"fixed","remove":["Missing.md"]});
        let plan = run(&d, request.clone()).unwrap();
        assert_eq!(plan["membership"]["missing"], json!(["Missing.md"]));
        assert_eq!(
            plan["proposal"]["membership"]["removed"],
            json!(["Missing.md"])
        );
        let stale = reviewed(&d, request.clone());
        let file = d.put("Missing.md", "# Returned");
        assert!(run(&d, stale).is_err());
        fs::write(&file, [0, 1, 2]).unwrap();
        assert!(run(&d, request.clone()).is_err());
        fs::remove_file(file).unwrap();
        let saved = run(&d, reviewed(&d, request)).unwrap();
        assert_eq!(saved["incomplete"], false);
        assert_eq!(saved["membership"]["missing"], json!([]));
        assert_eq!(saved["settings"]["document_list"]["files"], json!([]));
    }

    #[test]
    fn missing_anchor_allows_reviewed_insert_repair_before_chapter_removal() {
        let d = Folder::new("Missing anchor");
        d.put("A.md", "# First");
        d.put("Totals.solve", "2 + 2");
        let mut project = fixed(&d, &["A.md", "B.md"]);
        let move_insert =
            |args: &Value| call(&d.0, "set_inserts", args).map(|v| v["structuredContent"].clone());
        let mut args = json!({"items":[{"path":"Totals.solve","before":"A.md"}]});
        assert!(move_insert(&args).is_err());
        project.rules.inserts.push(crate::inserts::Insert {
            path: "Totals.solve".into(),
            before: "B.md".into(),
            ..Default::default()
        });
        project.save().unwrap();
        let remove = json!({"mode":"fixed","remove":["B.md"]});
        assert!(run(&d, remove.clone()).is_err());
        assert!(move_insert(&json!({"items":[{"path":"Totals.solve","before":"B.md"}]})).is_err());
        let before = fs::read(&project.path).unwrap();
        let plan = move_insert(&args).unwrap();
        args["apply"] = json!(true);
        args["snapshot"] = plan["snapshot"].clone();
        args["review"] = plan["review"].clone();
        let file = d.put("B.md", "# Returned");
        assert!(move_insert(&args).is_err());
        fs::write(&file, [0, 1, 2]).unwrap();
        assert!(move_insert(&json!({"items":[]})).is_err());
        fs::remove_file(file).unwrap();
        assert_eq!(fs::read(&project.path).unwrap(), before);
        let saved = move_insert(&args).unwrap();
        assert_eq!(saved["incomplete"], true);
        assert_eq!(saved["settings"]["inserts"][0]["before"], "A.md");
        assert!(move_insert(&json!({"items":[]})).is_err());
        let saved = run(&d, reviewed(&d, remove)).unwrap();
        assert_eq!(saved["incomplete"], false);
        assert_eq!(saved["settings"]["inserts"][0]["before"], "A.md");
    }

    #[test]
    fn reject_invalid_or_unscanned_chapters_and_ambiguous_requests() {
        let d = Folder::new("Invalid membership");
        d.put("A.md", "A");
        d.put(".private.md", "private");
        d.put("Draft.md", "draft");
        fixed(&d, &["A.md"]);
        let path = d.0.join(FILE);
        let before = fs::read(&path).unwrap();
        for name in [
            "../A.md",
            "/A.md",
            ".private.md",
            "A.md",
            "Missing.md",
            "./Draft.md",
            "Draft.pdf",
            "bad\\name.md",
        ] {
            assert!(
                run(&d, json!({"mode":"fixed","add":[name]})).is_err(),
                "{name}"
            );
        }
        for args in [
            json!({"mode":"fixed","add":["Draft.md","Draft.md"]}),
            json!({"mode":"fixed","remove":["Draft.md"]}),
            json!({"mode":"fixed"}),
            json!({"mode":"follow_folder","add":["Draft.md"]}),
            json!({"mode":"follow_folder","remove":["A.md"]}),
        ] {
            assert!(run(&d, args).is_err());
        }
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(d.0.join("Draft.md"), d.0.join("Link.md")).unwrap();
            assert!(run(&d, json!({"mode":"fixed","add":["Link.md"]})).is_err());
        }
        assert_eq!(fs::read(path).unwrap(), before);
    }
}
