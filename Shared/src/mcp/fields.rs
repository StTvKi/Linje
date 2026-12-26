//! Published fields are materialised, never executable instructions or file references.
use super::*;
use std::collections::{BTreeMap, BTreeSet};

pub type Fields = BTreeMap<String, String>;
pub fn validate(values: &Fields) -> io::Result<()> {
    if values.len() > 1024
        || values.iter().any(|(k, v)| {
            k.is_empty()
                || k.len() > 160
                || k.contains(['{', '}'])
                || k.chars().any(char::is_control)
                || v.len() > 4096
                || v.chars().any(char::is_control)
        })
    {
        return Err(Error::other(
            "Use short single-line fields without braces in their names.",
        ));
    }
    Ok(())
}

pub fn publish(root: &Path, args: &Value, values: &Fields, mut result: Value) -> io::Result<Value> {
    validate(values)?;
    result["fields"] = json!(values);
    if let Some(path) = args["fields_path"].as_str() {
        let output = resolve(root, path, &["json"])?;
        let bytes = serde_json::to_vec_pretty(
            &json!({"ark_fields":1,"fields":values,"origin":result["origin"]}),
        )?;
        if bytes.len() > MAX_SOURCE {
            return Err(Error::other("Too many published fields."));
        }
        result["fields_revision"] = json!(save(&output, &bytes, args["fields_revision"].as_str())?);
        result["fields_path"] = json!(output);
    }
    Ok(text(result))
}
pub fn tool_definition() -> Value {
    let s = json!({"type":"string"});
    tool(
        "fill_template",
        "Resolve {{project.name}}, {{document.owner}} or {{tall.Total}} in a saved template. Check the proposed source and field revisions first. To save a separate copy repeat with apply=true, review and matching output_revision for replacements.",
        json!({
            "path":s,"output_path":s,"output_revision":s,"apply":{"type":"boolean"},"review":s,
            "sources":{"type":"array","minItems":1,"maxItems":8,"items":s,"description":"Workspace JSON field sets exported by Binder or Linje Solve."}
        }),
        &["path", "output_path", "sources"],
        false,
    )
}

fn expand(src: &str, fields: &Fields) -> io::Result<(String, BTreeSet<String>)> {
    let mut out = String::new();
    let mut used = BTreeSet::new();
    let mut tail = src;
    while let Some((lead, rest)) = tail.split_once("{{") {
        out.push_str(lead);
        let Some((key, after)) = rest.split_once("}}") else {
            out.push_str("{{");
            tail = rest;
            break;
        };
        if ["project.", "document.", "tall."]
            .iter()
            .any(|p| key.starts_with(p))
        {
            let value = fields
                .get(key)
                .ok_or_else(|| Error::other(format!("Missing field {key}.")))?;
            used.insert(key.to_owned());
            out.push_str(value);
            tail = after;
        } else {
            out.push_str("{{");
            tail = rest;
        }
        if out.len() > MAX_SOURCE {
            return Err(Error::other("Filled document exceeds 4 MiB."));
        }
    }
    out.push_str(tail);
    if used.is_empty() {
        return Err(Error::other(
            "No project, document or Linje Solve fields in the template.",
        ));
    }
    if out.len() > MAX_SOURCE {
        return Err(Error::other("Filled document exceeds 4 MiB."));
    }
    Ok((out, used))
}

pub fn fill(
    root: &Path,
    args: &Value,
    extensions: &[&str],
    call: impl Fn(&str, &Value) -> io::Result<Value>,
) -> io::Result<Value> {
    use sha2::{Digest, Sha256};
    let mut ext = extensions.to_vec();
    ext.push("txt");
    let path = resolve(root, args["path"].as_str().unwrap(), &ext)?;
    let output = resolve(root, args["output_path"].as_str().unwrap(), extensions)?;
    if file_io::same_path(&path, &output) {
        return Err(Error::other("Keep the editable template separate."));
    }
    let (src, version) = read(&path)?;
    let mut inputs = vec![(path, version)];
    let mut values = Fields::new();
    let mut origins = vec![];
    for name in args["sources"].as_array().unwrap() {
        let path = resolve(root, name.as_str().unwrap(), &["json"])?;
        let (data, rev) = read(&path)?;
        let obj: Value = serde_json::from_str(&data)?;
        if obj["ark_fields"] != 1 {
            return Err(Error::other("Expected a Linje field set."));
        }
        if let Some(name) = obj["origin"]["notebook"].as_str() {
            let book = resolve(root, name, &["solve", "tall"])?;
            let revision = file_io::revision(&book)?;
            if obj["origin"]["revision"] != revision.token()
                && obj["origin"]["sha256"] != links::digest(&book)?
            {
                return Err(Error::other(
                    "Notebook changed. Run export_results again and review the new values.",
                ));
            }
            inputs.push((book, revision));
        }
        let fields: Fields = serde_json::from_value(obj["fields"].clone())?;
        validate(&fields)?;
        for (k, v) in fields {
            if values.insert(k.clone(), v).is_some() {
                return Err(Error::other(format!("Duplicate field {k}.")));
            }
        }
        origins.push(json!({"path":path,"revision":rev.token(),"origin":obj["origin"]}));
        inputs.push((path, rev));
    }
    let (source, used) = expand(&src, &values)?;
    // Bind a Linje Solve template to the same named style without exposing its JSON header.
    let source = if extensions.contains(&"solve")
        && let Some((style, body)) = source
            .strip_prefix("// @project-style ")
            .and_then(|s| s.split_once('\n'))
    {
        let (body, mut layout) =
            crate::calculations::notebook::Layout::decode(body).map_err(Error::other)?;
        layout.page.document_style = Some(
            crate::document::DocumentStyle::ALL
                .into_iter()
                .find(|s| s.label() == style.trim())
                .ok_or_else(|| Error::other("Unknown project style."))?,
        );
        layout.encode(&body)
    } else {
        source
    };
    let proposal = json!({"source":source,"path":output});
    let mut report = call("validate", &proposal)?["structuredContent"].clone();
    if report["valid"] != true {
        return Err(Error::other(format!(
            "Check the filled template: {}",
            report["issues"]
        )));
    }
    let old = file_io::destination(&output)?.map(|s| s.token());
    let token = format!(
        "{:x}",
        Sha256::digest(serde_json::to_vec(&json!([
            proposal,
            origins,
            old,
            inputs[0].1.token()
        ]))?)
    );
    report["review"] = json!(token);
    report["source"] = json!(source);
    report["used"] = json!(used);
    report["sources"] = json!(origins);
    report["output_revision"] = json!(old);
    report["saved"] = json!(false);
    if args["apply"] == true {
        if args["review"] != token || old.as_deref() != args["output_revision"].as_str() {
            return Err(file_io::changed());
        }
        for (p, v) in inputs {
            if file_io::revision(&p)? != v {
                return Err(file_io::changed());
            }
        }
        report["output_revision"] = json!(save(&output, source.as_bytes(), old.as_deref())?);
        report["saved"] = json!(true);
    }
    Ok(text(report))
}
#[test]
fn substitution_is_single_pass_and_stops_on_missing_values() {
    let vals = Fields::from([("project.title".into(), "Å {{project.test}}".into())]);
    assert_eq!(
        expand("{{page}} {{project.title}}", &vals).unwrap().0,
        "{{page}} Å {{project.test}}"
    );
    assert!(expand("{{document.owner}}", &vals).is_err());
}
