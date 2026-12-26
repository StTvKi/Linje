use ark_desktop::mcp::tool;
use serde_json::{Value, json};
pub(super) fn catalog() -> Vec<Value> {
    let string = |description: &str| json!({"type":"string","description":description});
    let path = string(
        "Workspace path to a .layout, .md, .markdown or .txt file. With inline source this only sets the base for local images.",
    );
    let source =
        string("Complete UTF-8 Linje Layout source with actual newlines. Omit to load path.");
    let revision = string(
        "Revision from inspect_document, read_document or the last successful write. Required for edits to a saved .layout. Omit with inline source except when saving.",
    );
    let page = json!({"type":"integer","minimum":1,"description":"One-based page number."});
    let element = string("ID from inspect_document for the same revision, e.g. box-12.");
    let distance = json!({"type":"number","minimum":0,"maximum":1000});
    // A0 is 1189 mm on the long side.
    let coordinate = json!({"type":"number","minimum":0,"maximum":1189});
    let size = json!({"type":"number","minimum":0.01,"maximum":1189});
    let change = json!({
        "type":"object","additionalProperties":false,"required":["element"],
        "properties":{
            "element":element,
            "set":{"type":"object","additionalProperties":{"type":["string","number"]},"description":"Use lowercase property keys. Set $name on Defaults to change a shared value. Use $name as a property value to link it."},
            "remove":{"type":"array","items":{"type":"string"},"minItems":1,"maxItems":64},
            "find":string("Exact unique substring of the story, with source indentation."),
            "replace":string("Replacement for find."),
            "insert_before":string("One complete sibling Box in Linje Layout source."),
            "insert_after":string("One complete sibling Box in Linje Layout source."),
            "move_before":string("ID of another Box in the same group or at top level."),
            "move_after":string("ID of another Box in the same group or at top level."),
            "delete":{"type":"boolean","description":"Use true to delete a Box."}
        }
    });
    vec![
        ark_desktop::mcp::fields::tool_definition(),
        tool(
            "guide",
            "Get Linje Layout syntax, layout rules, available font families and faces, colors, shapes, layers, anchors, opacity, rotation, vertical text, workspace and optionally a complete editable example.",
            json!({"template":{"type":"string","enum":["Tour","Corporate","Editorial","Minimal"]}}),
            &[],
            true,
        ),
        tool(
            "read_document",
            "Read saved source and its revision before editing. Unsaved editor changes are separate.",
            json!({"path":path}),
            &["path"],
            true,
        ),
        tool(
            "validate",
            "Check inline source or a saved path. Returns page count, sheet size and line diagnostics without writing.",
            json!({"source":source,"path":path}),
            &[],
            true,
        ),
        tool(
            "inspect_document",
            "List source elements, groups, headings, local properties and page spans in source order. Filter by element to read just its source. IDs are revision-specific.",
            json!({"source":source,"path":path,"revision":revision,"element":element,
                "offset":{"type":"integer","minimum":0},"limit":{"type":"integer","minimum":1,"maximum":500}}),
            &[],
            true,
        ),
        tool(
            "inspect_layout",
            "Inspect final page geometry and typography in mm. Page defaults to 1.",
            json!({"source":source,"path":path,"revision":revision,"page":page}),
            &[],
            true,
        ),
        tool(
            "get_layout",
            "Measured frames, text areas, typography and group bounds in mm from the top left. Defaults to page 1. With element alone returns all its fragments. Check valid and issues before using partial results.",
            json!({"source":source,"path":path,"revision":revision,"page":page,"element":element}),
            &[],
            true,
        ),
        tool(
            "measure_text",
            "Measure Markdown with the local typesetter. Supply width in mm or a box/story element with path or source to inherit its settings. Checks fit against height in mm or the selected fragment’s current height. Font size in points.",
            json!({"text":string("Markdown story to measure."),"width":size,"height":size,
                "font":{"type":"number","minimum":5,"maximum":120},"family":string("Body font family or face."),
                "columns":{"type":"integer","minimum":1,"maximum":6},"gap":distance,"pad":distance,
                "source":source,"path":path,"revision":revision,"element":element}),
            &["text"],
            true,
        ),
        tool(
            "patch_document",
            "Apply changes to an existing .layout in one validated write. All IDs refer to the original revision. Combine set/remove and find/replace or use one structural operation per change. Use dry_run to compare without saving.",
            json!({"path":path,"revision":revision,"dry_run":{"type":"boolean"},
                "changes":{"type":"array","minItems":1,"maxItems":128,"items":change}}),
            &["path", "revision", "changes"],
            false,
        ),
        tool(
            "preview",
            "Render a page (default 1), region [x,y,width,height] in mm, or an element with optional padding in mm. For a split story specify page or use its first page.",
            json!({"source":source,"path":path,"revision":revision,"page":page,"element":element,"padding":distance,
                "region":{"type":"array","minItems":4,"maxItems":4,"items":coordinate},
                "width":{"type":"integer","minimum":128,"maximum":1600,"description":"Target width in pixels, default 900."}}),
            &[],
            true,
        ),
        tool(
            "save_document",
            "Create a new editable .layout file from the complete text and layout you write. Replacing an existing file requires its current revision. Returns the revision to export.",
            json!({"path":string("New or existing .layout path in an existing workspace folder."),
                "source":string("Complete Linje Layout source to save verbatim."),"revision":revision}),
            &["path", "source"],
            false,
        ),
        tool(
            "export_pdf",
            "Export a searchable PDF from saved path or inline source. Requires a valid layout. A new file is the default.",
            json!({"path":path,"source":source,"revision":revision,
                "pdf_x_icc":ark_desktop::mcp::press_schema(),"pdf_a":{"type":"boolean","description":"Use PDF/A-2b for this export. Defaults to false."},
                "pdf_path":string("Output .pdf path. Defaults to the source path with .pdf extension. Required without path."),
                "pdf_revision":string("Only to replace a PDF produced earlier, pass its returned pdf_revision.")}),
            &[],
            false,
        ),
    ]
}
