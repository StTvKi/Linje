use super::*;
use crate::{native::pdfkit, paper::Paper};
use base64::{Engine, engine::general_purpose::STANDARD};
use serde_json::{Value, json};
use std::{fs, path::PathBuf};
use std::{io::BufRead, path::Path};

struct Workspace(PathBuf);

impl Workspace {
    fn new(name: &str) -> Self {
        let root = std::env::current_dir().unwrap().join("../target/review");
        fs::create_dir_all(&root).unwrap();
        let path = root.join(format!("mcp-{name}-{}", std::process::id()));
        fs::create_dir(&path).unwrap();
        Self(path)
    }

    fn call(&self, name: &str, args: Value) -> Value {
        let request = json!({"jsonrpc":"2.0","id":4,"method":"tools/call",
            "params":{"name":name,"arguments":args}});
        let mut reply = server().dispatch(&self.0, &mut true, request).unwrap();
        assert!(reply["error"].is_null(), "{reply}");
        reply["result"].take()
    }

    fn success(&self, name: &str, args: Value) -> Value {
        let mut reply = self.call(name, args);
        assert_ne!(reply["isError"], true, "{reply}");
        reply["structuredContent"].take()
    }
}

impl Drop for Workspace {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

#[test]
fn stdio_negotiates_tools_and_recovers_from_invalid_requests() {
    let input = br#"bad json
{"jsonrpc":"2.0","id":1,"method":"tools/list"}
{"jsonrpc":"2.0","id":"hello","method":"initialize","params":{"protocolVersion":"2025-06-18"}}
{"jsonrpc":"2.0","method":"notifications/initialized"}
{"jsonrpc":"2.0","id":2,"method":"tools/list"}
{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"missing"}}
{"jsonrpc":"2.0","id":4,"method":"ping"}
"#;
    let mut output = Vec::new();
    server()
        .run(Path::new("."), &input[..], &mut output)
        .unwrap();
    let replies: Vec<Value> = output
        .lines()
        .map(|line| serde_json::from_str(&line.unwrap()).unwrap())
        .collect();
    assert_eq!(replies.len(), 6);
    assert_eq!(replies[0]["error"]["code"], -32700);
    assert_eq!(replies[1]["error"]["code"], -32002);
    assert_eq!(replies[2]["id"], "hello");
    assert_eq!(replies[2]["result"]["protocolVersion"], "2025-06-18");
    let catalog = replies[3]["result"]["tools"].as_array().unwrap();
    assert_eq!(catalog.len(), 12);
    for tool in catalog {
        assert_eq!(tool["inputSchema"]["additionalProperties"], false);
        assert_eq!(
            tool["annotations"]["readOnlyHint"],
            !matches!(
                tool["name"].as_str(),
                Some("export_pdf" | "save_document" | "patch_document" | "fill_template")
            )
        );
    }
    assert_eq!(replies[4]["error"]["code"], -32602);
    assert_eq!(replies[5]["result"], json!({}));
}

#[test]
fn examples_are_usable_and_preview_matches_the_rendered_page() {
    let w = Workspace::new("preview");
    for template in ["Tour", "Corporate", "Editorial", "Minimal"] {
        let guide = w.success("guide", json!({"template":template}));
        for shape in ["arrow", "star"] {
            assert!(guide["shapes"].as_array().unwrap().contains(&json!(shape)));
        }
        assert_eq!(guide["anchors"], json!(crate::source::ANCHORS));
        assert_eq!(
            guide["fonts"],
            json!(crate::source::fonts::names().collect::<Vec<_>>())
        );
        for key in ["example", "source", "shape_example", "layers_example"] {
            let report = w.success("validate", json!({"source":guide[key]}));
            assert_eq!(report["pages"], 1);
        }
    }
    let source = format!(
        "Defaults\n  mode: flow\n  paper: A6\n\nBox\n{}",
        "A quiet crossing. ".repeat(350)
    );
    let preview = w.call("preview", json!({"source":source,"page":2,"width":320}));
    let image = &preview["content"][1];
    assert_eq!(image["mimeType"], "image/png");
    let bytes = STANDARD.decode(image["data"].as_str().unwrap()).unwrap();
    let actual = image::load_from_memory(&bytes).unwrap().to_rgb8();
    let paper = Paper::layout(&source);
    let expected = paper.preview_page(1, 320);
    assert_eq!(preview["structuredContent"]["pages"], paper.pages);
    assert_eq!(actual.dimensions(), (320, expected.resolution()[1] as u32));
    assert!(
        actual
            .pixels()
            .zip(expected.pixels())
            .all(|(a, b)| a.0 == [b.r(), b.g(), b.b()])
    );
    let result = w.success(
        "export_pdf",
        json!({"source":source,"pdf_path":"Inline.pdf"}),
    );
    let pdf = fs::read(w.0.join("Inline.pdf")).unwrap();
    assert_eq!(result["pages"], pdfkit::page_count(&pdf));
    assert!(pdfkit::pdf_page_text(&pdf, 1).contains("crossing"));
}

#[test]
fn source_and_pdf_writes_protect_the_last_good_revision() {
    let w = Workspace::new("save");
    let path = "Ålesund plan.layout";
    let source = "# Ålesund\n\nA walk by the water.\n";
    let save = json!({"path":path,"source":source});
    let saved = w.success("save_document", save.clone());
    let read = w.success("read_document", json!({"path":saved["path"]}));
    assert_eq!(read["source"], source);
    assert_eq!(read["revision"], saved["revision"]);
    assert_eq!(w.call("save_document", save)["isError"], true);
    let export = json!({"path":path,"revision":read["revision"]});
    let result = w.success("export_pdf", export.clone());
    let pdf = w.0.join("Ålesund plan.pdf");
    let bytes = fs::read(&pdf).unwrap();
    assert!(pdfkit::pdf_page_text(&bytes, 0).contains("Ålesund"));
    assert_eq!(w.call("export_pdf", export.clone())["isError"], true);
    let update = json!({"path":path,"revision":read["revision"],"source":"Revised"});
    let new = w.success("save_document", update.clone());
    assert_eq!(w.call("save_document", update)["isError"], true);
    assert_eq!(w.call("export_pdf", export)["isError"], true);
    assert_eq!(fs::read(&pdf).unwrap(), bytes);
    let replace =
        json!({"path":path,"revision":new["revision"],"pdf_revision":result["pdf_revision"]});
    w.success("export_pdf", replace.clone());
    assert_eq!(w.call("export_pdf", replace)["isError"], true);
    assert!(pdfkit::pdf_page_text(&fs::read(&pdf).unwrap(), 0).contains("Revised"));
    let invalid = w.call(
        "save_document",
        json!({"path":path,"revision":new["revision"],"source":"Box\n  fill: invalid"}),
    );
    assert_eq!(invalid["structuredContent"]["issues"][0]["line"], 2);
    assert_eq!(fs::read_to_string(w.0.join(path)).unwrap(), "Revised");
}

#[test]
fn invalid_layout_paths_and_arguments_leave_no_output() {
    let w = Workspace::new("errors");
    #[cfg(unix)]
    std::os::unix::fs::symlink(w.0.parent().unwrap(), w.0.join("outside")).unwrap();
    for path in [
        "../out.layout",
        "outside/out.layout",
        ".hidden.layout",
        "/out.layout",
        "out.pdf",
        "out.md",
    ] {
        assert_eq!(
            w.call("save_document", json!({"path":path,"source":"Hello"}))["isError"],
            true
        );
    }
    for args in [
        json!({}),
        json!({"source":"Hello","page":0}),
        json!({"source":"Hello","page":2}),
        json!({"source":"Hello","width":9999}),
        json!({"source":false}),
        json!({"source":"Hello","extra":1}),
    ] {
        assert_eq!(w.call("preview", args)["isError"], true);
    }
    for source in [
        "",
        "Box\n  image: missing.jpg",
        "Box\n  height: 1\n\nToo tall",
        "Row\nBox\nHello",
    ] {
        let reply = w.call("export_pdf", json!({"source":source,"pdf_path":"Bad.pdf"}));
        assert_eq!(reply["isError"], true);
        assert!(reply["structuredContent"]["issues"][0]["line"].is_number());
    }
    assert!(!w.0.join("Bad.pdf").exists());
}

#[test]
fn outline_and_layout_use_the_same_story_and_group_ids() {
    let w = Workspace::new("outline");
    let source = "Defaults\n  margin: 16\n\nStyle Card\n  font: 14\n\nRow\n  gap: 6\n  Box Card\n\n    # First\n  Box\n\n    Second\nEnd Row\n\nAfter\n\n~~~\nBox\n~~~";
    let summary = w.success("inspect_document", json!({"source":source,"limit":3}));
    assert_eq!(summary["total"], 6);
    assert_eq!(summary["next_offset"], 3);
    let more = w.success("inspect_document", json!({"source":source,"offset":3}));
    let first = &more["elements"][0];
    assert_eq!(first["id"], "box-9");
    assert_eq!(first["headings"][0]["level"], 1);
    assert_eq!(first["group"], "row-7");
    assert_eq!(more["elements"][2]["id"], "story-17");
    let selected = w.success(
        "inspect_document",
        json!({"source":source,"element":"row-7"}),
    );
    assert!(
        selected["elements"][0]["source"]
            .as_str()
            .unwrap()
            .ends_with("End Row\n")
    );
    let layout = w.success("get_layout", json!({"source":source,"element":"row-7"}));
    let a = &layout["elements"][0];
    assert_eq!(layout["elements"].as_array().unwrap().len(), 2);
    assert_eq!(a["type"]["font"], 14.);
    assert_eq!(a["bounds"][2], 86.);
    assert_eq!(a["group_bounds"][2], 178.);
    assert_eq!(layout["elements"][1]["bounds"][0], 108.);
    assert_eq!(a["id"], first["id"]);
    let invalid = w.success(
        "get_layout",
        json!({"source":"Box\n  height: 1\n\nToo tall"}),
    );
    assert_eq!(invalid["valid"], false);
    assert_eq!(invalid["issues"][0]["line"], 1);
    assert_eq!(invalid["elements"][0]["bounds"][3], 1.);
    assert_eq!(invalid["elements"][0]["overflow"], true);
    assert_eq!(invalid["elements"][0]["hidden_lines"], 1);
}

#[test]
fn split_story_keeps_one_id_across_pages() {
    let w = Workspace::new("split");
    let source = format!(
        "Defaults\n  mode: flow\n  paper: A6\n\n# Walk\n\n{}",
        "Among the hills. ".repeat(260)
    );
    let args = json!({"source":source,"element":"story-5"});
    let view = w.success("get_layout", args.clone());
    let info = w.success("inspect_document", args.clone());
    assert!(view["pages"].as_u64().unwrap() > 1);
    assert_eq!(
        view["elements"].as_array().unwrap().len() as u64,
        view["pages"]
    );
    assert_eq!(info["elements"][0]["pages"][1], view["pages"]);
    assert_eq!(view["elements"][1]["page"], 2);
    assert_eq!(view["elements"][1]["id"], "story-5");
    assert_eq!(info["elements"][0]["headings"].as_array().unwrap().len(), 1);
    let mut second = args;
    second["page"] = json!(2);
    assert_eq!(
        w.success("get_layout", second.clone())["elements"][0],
        view["elements"][1]
    );
    assert_eq!(w.success("preview", second)["page"], 2);
}

#[test]
fn measurement_uses_resolved_type_and_counts_hidden_lines() {
    let w = Workspace::new("measure");
    let text = "## Coast\n\nA **small** town near the sea. Ålesund and the islands. ".repeat(4);
    let source = format!(
        "Defaults\n  font: 12\nStyle Card\n  pad: 4\n  body: Georgia\nBox Card\n  columns: 2\n  width: 130\n\n{text}"
    );
    let layout = w.success("get_layout", json!({"source":source}));
    assert_eq!(layout["valid"], true);
    let b = &layout["elements"][0];
    for args in [
        json!({"text":text,"element":"box-6","source":source}),
        json!({"text":text,"columns":2,"font":12,"pad":4,"family":"Georgia","width":130}),
    ] {
        let measured = w.success("measure_text", args);
        assert_eq!(measured["lines"], b["lines"]);
        assert_eq!(measured["height"], b["bounds"][3]);
        assert_eq!(measured["max_line_width"], b["max_line_width"]);
        assert_eq!(measured["fits"], true);
    }
    let tiny = w.success("measure_text", json!({"text":text,"width":130,"height":1}));
    assert_eq!(tiny["fits"], false);
    assert!(tiny["height"].as_f64().unwrap() > 1.);
    assert_eq!(
        w.call("measure_text", json!({"text":"short"}))["isError"],
        true
    );
    assert_eq!(
        w.call("measure_text", json!({"text":"short","width":1,"pad":1}))["isError"],
        true
    );
}

#[test]
fn zoom_uses_top_left_mm_and_composites_all_layers() {
    let w = Workspace::new("zoom");
    let src = "Layers\n  height: 80\n  Box\n    height: 80\n    fill: navy\n  Box\n    width: 40\n    height: 20\n    fill: gold\n    anchor: bottom right\nEnd Layers";
    let image = |args| {
        let reply = w.call("preview", args);
        assert_ne!(reply["isError"], true, "{reply}");
        let bytes = STANDARD
            .decode(reply["content"][1]["data"].as_str().unwrap())
            .unwrap();
        image::load_from_memory(&bytes).unwrap().to_rgb8()
    };
    let area = image(json!({"source":src,"region":[152,78,40,20],"width":400}));
    let element = image(json!({"source":src,"element":"box-6","width":400}));
    assert_eq!(area, element);
    assert_eq!(area.get_pixel(200, 100).0, [243, 186, 76]);
    let group = image(json!({"source":src,"element":"layers-1","width":870}));
    assert_eq!(group.get_pixel(800, 360).0, [243, 186, 76]);
    assert_eq!(group.get_pixel(800, 40).0, crate::source::NAVY);
    for input in [
        json!({"region":[20,20,0,20]}),
        json!({"region":[20,20,300,20]}),
        json!({"region":[1,2,3]}),
        json!({"region":[0,0,1,1],"element":"box-1"}),
        json!({"padding":1}),
        json!({"element":"unknown"}),
    ] {
        let mut args = input;
        args["source"] = json!(src);
        assert_eq!(w.call("preview", args)["isError"], true);
    }
}

#[test]
fn shared_value_patches_restyle_the_saved_page_without_replacing_links() {
    let w = Workspace::new("values");
    let guide = w.success("guide", json!({}));
    let path = "Values.layout";
    let src = guide["shared_example"].as_str().unwrap();
    let saved = w.success("save_document", json!({"source":src,"path":path}));
    let inspect = w.success("inspect_document", json!({"path":path}));
    let defaults = &inspect["elements"][0];
    assert_eq!(defaults["properties"][0], "$brand: teal");
    let mut args = json!({"path":path,"revision":saved["revision"],"changes":[
        {"element":defaults["id"],"set":{"$brand":"blue"}}]});
    w.success("patch_document", args.clone());
    let edited = fs::read_to_string(w.0.join(path)).unwrap();
    assert_eq!(edited, src.replace("teal", "blue"));
    let layout = w.success("get_layout", json!({"path":path}));
    assert_eq!(layout["elements"][0]["ink"], "26629B");
    args["revision"] = layout["revision"].clone();
    args["changes"][0] = json!({"element":defaults["id"],"remove":["$brand"]});
    assert_eq!(w.call("patch_document", args)["isError"], true);
    assert_eq!(fs::read_to_string(w.0.join(path)).unwrap(), edited);
}

#[test]
fn patch_is_atomic_revision_checked_and_preserves_untouched_bytes() {
    let w = Workspace::new("patch");
    let path = "Sample.layout";
    let src = "\u{feff}Row\r\n  Box\r\n    fill: mint\r\n    pad: 2\r\n\r\n    Ålesund  \r\n    coast\r\n  Box\r\n\r\n    East\r\nEnd Row\r\n\r\n~~~\r\nBox\r\n~~~";
    let saved = w.success("save_document", json!({"source":src,"path":path}));
    let mut args = json!({"path":path,"revision":saved["revision"],"dry_run":true,"changes":[
        {"element":"box-2","set":{"font":13,"fill":"navy"},"remove":["pad"],"find":"Ålesund","replace":"Tromsø"},
        {"element":"box-8","find":"East","replace":"South east"}]});
    let dry = w.success("patch_document", args.clone());
    assert_eq!(dry["saved"], false);
    assert_eq!(dry["comparison"]["before"]["pages"], 1);
    assert_eq!(fs::read_to_string(w.0.join(path)).unwrap(), src);
    args["dry_run"] = json!(false);
    let after = w.success("patch_document", args.clone());
    assert_eq!(after["saved"], true);
    assert_eq!(after["comparison"], dry["comparison"]);
    assert_ne!(after["revision"], saved["revision"]);
    assert_eq!(w.call("patch_document", args)["isError"], true);
    let expected = src
        .replace("mint", "navy")
        .replace("pad: 2", "font: 13")
        .replace("Ålesund", "Tromsø")
        .replace("East", "South east");
    assert_eq!(fs::read_to_string(w.0.join(path)).unwrap(), expected);
    w.success(
        "export_pdf",
        json!({"path":path,"revision":after["revision"]}),
    );
}

#[test]
fn invalid_changes_never_replace_a_document() {
    let w = Workspace::new("invalid-patch");
    let path = "Draft.layout";
    let src = "Box\n\nRepeat Repeat\nBox\n\nOther";
    let saved = w.success("save_document", json!({"source":src,"path":path}));
    for changes in [
        json!([]),
        json!([{"element":"box-1","find":"Repeat","replace":"x"}]),
        json!([{"element":"box-1","set":{"font":14}},{"element":"box-4","set":{"height":1}}]),
        json!([{"element":"box-1","set":{"font":14}},{"element":"box-99","delete":true}]),
        json!([{"element":"box-1","set":{"font":null}}]),
        json!([{"element":"box-1","remove":[1]}]),
        json!([{"element":"box-1","set":{"font":"12\nBox"}}]),
        json!([{"element":"box-1","move_after":"box-1"}]),
        json!([{"element":"box-1","unexpected":true}]),
        json!([{"element":"box-4","find":"Other","replace":"Box\n\nNew"}]),
    ] {
        let bad = w.call(
            "patch_document",
            json!({"path":path,"revision":saved["revision"],"changes":changes}),
        );
        assert_eq!(bad["isError"], true, "{bad}");
        assert_eq!(fs::read_to_string(w.0.join(path)).unwrap(), src);
    }
    assert_eq!(
        w.call(
            "patch_document",
            json!({"path":path,"changes":[{"element":"box-1","delete":true}]})
        )["isError"],
        true
    );
}

#[test]
fn structural_edits_preserve_sibling_boxes_and_group_closers() {
    let w = Workspace::new("siblings");
    let path = "Cards.layout";
    let src = "Row\n  Box\n\n    East\n  Box\n\n    West\nEnd Row\nAfter";
    let mut revision =
        w.success("save_document", json!({"source":src,"path":path}))["revision"].clone();
    for (change, expected) in [
        (
            json!({"element":"box-5","move_before":"box-2"}),
            "Row\n  Box\n\n    West\n  Box\n\n    East\nEnd Row\nAfter",
        ),
        (
            json!({"element":"box-2","insert_after":"  Box\n\n    North"}),
            "Row\n  Box\n\n    West\n  Box\n\n    North\n  Box\n\n    East\nEnd Row\nAfter",
        ),
        (
            json!({"element":"box-2","delete":true}),
            "Row\n  Box\n\n    North\n  Box\n\n    East\nEnd Row\nAfter",
        ),
    ] {
        revision = w.success(
            "patch_document",
            json!({"path":path,"revision":revision,"changes":[change]}),
        )["revision"]
            .clone();
        assert_eq!(fs::read_to_string(w.0.join(path)).unwrap(), expected);
    }
}

#[test]
fn patch_rejects_prose_becoming_properties_and_compares_moved_stories() {
    let w = Workspace::new("boundaries");
    let path = "Revision.layout";
    let saved = w.success(
        "save_document",
        json!({"path":path,"source":"Box\nFirst\nBox\nSecond"}),
    );
    let mut args = json!({"path":path,"revision":saved["revision"],"changes":[{"element":"box-1","find":"First","replace":"font: 14"}]});
    assert_eq!(w.call("patch_document", args.clone())["isError"], true);
    args["changes"] = json!([{"element":"box-1","set":{"font":20}},{"element":"box-3","find":"Second","replace":"Third"}]);
    let saved = w.success("patch_document", args);
    assert_eq!(saved["comparison"]["moved_elements"], 1);
    assert_eq!(saved["comparison"]["resized_elements"], 1);
    assert_eq!(
        fs::read_to_string(w.0.join(path)).unwrap(),
        "Box\n  font: 20\nFirst\nBox\nThird"
    );
}

#[test]
fn text_changes_cannot_consume_a_closer_or_extend_defaults() {
    let w = Workspace::new("story-edges");
    for (path, src, id, find, replacement) in [
        (
            "Closed.layout",
            "Box\nTitle\nEnd Box\nBox\nMore",
            "box-1",
            "Title\n",
            "New",
        ),
        (
            "Fence.layout",
            "Box\nTitle\nEnd Box",
            "box-1",
            "Title",
            "~~~",
        ),
        (
            "Plain.layout",
            "Defaults\n  font: 11\nTitle\nMore",
            "story-3",
            "Title",
            "pad: 4",
        ),
    ] {
        let saved = w.success("save_document", json!({"path":path,"source":src}));
        let result = w.call(
            "patch_document",
            json!({"path":path,"revision":saved["revision"],
            "changes":[{"element":id,"find":find,"replace":replacement}]}),
        );
        assert_eq!(result["isError"], true, "{path}: {result}");
        assert_eq!(fs::read_to_string(w.0.join(path)).unwrap(), src);
    }
}

#[test]
fn measurement_distinguishes_explicit_headings_from_inherited_body() {
    let w = Workspace::new("heading-font");
    for (setting, expected) in [("Georgia", "Georgia"), ("auto", "Avenir Next")] {
        let source = format!("Box\n  body: Georgia\n  headings: {setting}\n\n# Heading");
        let measured = w.success(
            "measure_text",
            json!({"source":source,"element":"box-1",
            "family":"Avenir Next","text":"# Heading"}),
        );
        assert_eq!(measured["type"]["body"], "Avenir Next");
        assert_eq!(measured["type"]["headings"], expected);
    }
}

#[test]
fn preview_reaches_the_bottom_of_a0_paper() {
    let w = Workspace::new("a0");
    let crop = w.success(
        "preview",
        json!({"source":"Defaults\n  paper: A0\n\nMap",
        "region":[0,1089,100,100],"width":128}),
    );
    assert_eq!(crop["region"], json!([0., 1089., 100., 100.]));
}

#[test]
fn star_crop_stays_square_with_padding() {
    let w = Workspace::new("star");
    let source = include_str!("../../tests/fixtures/ShapeEdits.layout");
    let layout = w.success("get_layout", json!({"source":source}));
    let star = layout["elements"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["shape"] == "star")
        .unwrap();
    let image = w.success(
        "preview",
        json!({"source":source,"element":star["id"],"padding":3,"width":480}),
    );
    assert_eq!(image["pixels"], json!([480, 480]));
}
