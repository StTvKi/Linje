//! Saved-file workflows shared by the source editors.
use super::*;
use crate::paper::Paper;
pub struct Output {
    pub paper: Paper,
    pub details: Value,
    pub issues: Vec<String>,
}
pub struct Editor {
    pub extensions: &'static [&'static str],
    pub guide: &'static str,
    pub example_source: &'static str,
    pub source_description: &'static str,
    pub inspect_description: &'static str,
    pub compose: fn(&str, &Path) -> io::Result<Output>,
}
impl Editor {
    pub fn catalog(&self) -> Vec<Value> {
        let s = json!({"type":"string"});
        let input = json!({
            "path":{"type":"string","description":"Workspace file path. With inline source, sets the document location for layout and relative links."},
            "revision":{"type":"string","description":"Saved file revision. Omit for new files. Required to replace an existing source."},
            "source":{"type":"string","description":self.source_description}
        });
        let mut tools = vec![
            tool(
                "guide",
                "Get a complete editable example_source, supported file types and the app guide. Adapt the example to the user's content and language.",
                json!({}),
                &[],
                true,
            ),
            tool(
                "read_document",
                "Read the exact UTF-8 source and revision.",
                json!({"path":s}),
                &["path"],
                true,
            ),
            tool(
                "inspect_document",
                self.inspect_description,
                input.clone(),
                &[],
                true,
            ),
            tool(
                "validate",
                "Check your draft in source before saving, or verify a saved path and revision before export. Review issues and details.",
                input.clone(),
                &[],
                true,
            ),
            tool(
                "save_document",
                "Create a new editable file from the complete source you write. Supply path and source. To replace a file, also pass its current revision. Use the returned path and revision for export_pdf.",
                input.clone(),
                &["path", "source"],
                false,
            ),
            tool(
                "patch_document",
                "Replace one unique literal in a saved revision. Set dry_run to check without saving.",
                json!({"path":s,"revision":s,"find":s,"replace":s,"dry_run":{"type":"boolean"}}),
                &["path", "revision", "find", "replace"],
                false,
            ),
        ];
        tools.push(fields::tool_definition());
        tools.extend(render_tools(input, &[]));
        tools
    }

    pub fn call(&self, root: &Path, name: &str, args: &Value) -> io::Result<Value> {
        let arg = |key: &str| args[key].as_str();
        if name == "guide" {
            return Ok(text(
                json!({"workspace":root,"extensions":self.extensions,"example_source":self.example_source,"guide":self.guide}),
            ));
        }
        if name == "fill_template" {
            return fields::fill(root, args, self.extensions, |op, data| {
                self.call(root, op, data)
            });
        }
        let path = arg("path")
            .map(|p| resolve(root, p, self.extensions))
            .transpose()?;
        let base = root.join(format!("Untitled.{}", self.extensions[0]));
        let file = path.as_deref().unwrap_or(&base);
        let expected = arg("revision");
        let mut report = json!({});
        if path.is_some() {
            report["path"] = json!(file);
        }
        let mut source = if let Some(source) = arg("source") {
            if expected.is_some() && name != "save_document" {
                return Err(Error::other(
                    "Omit inline source when checking a saved revision.",
                ));
            }
            source.to_owned()
        } else {
            let (source, stamp) = read(
                path.as_deref()
                    .ok_or_else(|| Error::other("Provide source or path."))?,
            )?;
            let token = stamp.token();
            if expected.is_some_and(|e| e != token) {
                return Err(file_io::changed());
            }
            report["revision"] = json!(token);
            source
        };
        if name == "read_document" {
            report["source"] = json!(source);
            return Ok(text(report));
        }
        let dry = args["dry_run"] == true;
        if name == "patch_document" {
            let find = arg("find").unwrap();
            if find.is_empty() || source.match_indices(find).take(2).count() != 1 {
                return Err(Error::other("Find text must occur exactly once."));
            }
            source = source.replacen(find, arg("replace").unwrap(), 1);
            report["dry_run"] = json!(dry);
        }
        if source.len() > MAX_SOURCE || source.contains('\0') {
            return Err(Error::other(
                "Expected up to 4 MiB of UTF-8 source without NULs.",
            ));
        }
        let Output {
            paper,
            details,
            mut issues,
        } = (self.compose)(&source, file)?;
        let mut margins = std::collections::BTreeSet::new();
        crate::export::margins(&paper, &mut margins);
        issues.extend(margins);
        report["details"] = details;
        report["pages"] = json!(paper.page_count());
        report["issues"] = json!(issues);
        report["valid"] = json!(issues.is_empty());
        match name {
            "inspect_layout" => {
                report["layout"] =
                    paper.inspect_layout(args["page"].as_u64().unwrap_or(1) as usize)?
            }
            "validate" | "inspect_document" => (),
            "preview" => return preview(&paper, report, args),
            _ if !issues.is_empty() => {
                let mut result = text(report);
                result["isError"] = json!(true);
                return Ok(result);
            }
            "export_pdf" => return export_pdf(root, &paper, report, args),
            "patch_document" if dry => report["source"] = json!(source),
            "save_document" | "patch_document" => {
                report["revision"] = json!(save(file, source.as_bytes(), expected)?);
                report["saved"] = json!(true);
            }
            _ => return Err(Error::other("Unknown editor command.")),
        }
        Ok(text(report))
    }
}
