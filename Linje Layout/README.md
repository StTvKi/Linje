# Linje Layout

Version 0.16.2 · Development build · [Project status](../README.md#project-status)

Design covers, posters and page layouts.

[User guide](GUIDE.md) · [Brukerveiledning](GUIDE-nb.md) · [Syntax reference](SYNTAX.md) · [Kort om syntaks](SYNTAX-nb.md)

New designs use `.layout`. You can open an existing `.folio` file and save it in place. Use **Save As** for a separate `.layout` copy.

## Build and open

Build from the [Linje workspace](../README.md) with stable Rust and the [platform tools](../BUILD.md).

| System | Build from the workspace root | Open |
| --- | --- | --- |
| macOS 13 or later | `"./Linje Layout/build.sh"` | `dist/macos/Linje Layout.app` |
| Windows 11 x64 | `& ".\Linje Layout\BYGG.cmd" -Starttest -Eksempler` | Extract the Linje Layout ZIP in `dist/windows` and run `Linje Layout.exe`. |

## Try Linje Layout

Linje Layout starts with a blank page. The editable **Defaults** section sets up Contemporary with Georgia and 25 mm margins. Type below it or choose **Box** on the left. Linje Writer and Binder can request the matching [Contemporary cover](templates/covers/Contemporary.layout).

The shortcuts below use macOS names. On Windows use Ctrl in place of Command.

1. Choose **File → Open Example** to open an untitled copy of the
   [one-page tour](examples/Tour.layout).
2. Click **Dawn walk** in Preview. In the editor, change the heading to
   **Sunrise on the ridge**. The title wraps and the date moves down.
   Open **Styles** and click the swatch beside `$accent`. Choose **blue**
   to change the mountain and footer together. Press Command-Z to undo.
3. Choose **File → Save As…** to keep an editable `.layout` file.
   **File → Export PDF…** (Command-E) creates a separate PDF. Click a
   warning to visit its source line or press Command-4 for all errors.

Use **File → New** for a blank page or **File → New from Template** for
[Corporate](templates/Corporate.layout), [Editorial](templates/Editorial.layout)
or [Minimal](templates/Minimal.layout).

In [Settings → Appearance](GUIDE.md#appearance), try **Midnight** to distinguish property names, numbers and units in the tour source. **High contrast** gives you white text on black. **Office** uses a light editor with a proportional sans-serif font. Changing the theme preserves the fonts and colors in the design and its exports.

Open **Styles** (Command-5) to create and edit reusable colors, sizes,
fonts and box styles. Select a box and choose **Use** for one value or
**Apply** for a style. **Share…** links repeated settings on existing pages. See [Shared values](SYNTAX.md#shared-values). Use a shared value or style when settings should change together; keep a local override when a box needs its own value. A box inherits from Defaults, then its Row or Layers group and its named style; local settings apply to that box alone.

The [user guide](GUIDE.md) covers editing, shortcuts and recovery. The
[syntax reference](SYNTAX.md) has copyable examples for page settings,
styles, rows, layers, columns and images. Both are in the **Help** menu.

## Choose a layout

Choose **Box**, **Shape**, **Row**, **Layers**, **Columns** or **Line** on the left. Adjust the fields and check the page preview before inserting. Double-click an explicit box in Preview or Navigator to edit it. Use **Image** to check the crop. **Defaults** sets page layout, colors and PDF metadata. **Apply** updates the source in one undo step. Use **Type** for fonts and sizes at the cursor. Right-click **Type** and choose **Document fonts…** to set them for the design.

Use **Size & Position** for dimensions and distances from the page edges. **Appearance** changes the shape, fill and corner radius. Choose **Border & Accent** to place a colored stripe along any edge. For a label with upright letters stacked from top to bottom, choose **Content → Text direction → Vertical**. **Navigator** can show a tree or just one kind of item, in source order or alphabetically.

Use a **Row** for neighbouring boxes with independent content. Use columns inside one box when text should continue down the next column. Use **Layers** to overlap items in source order. Start with automatic sizes and set a fixed height only when the content has a fixed space. Click a box in Preview to find it in the source.

Try [a row of three boxes](GUIDE.md#make-a-row-of-three-boxes). Pick the distribution and gap under **Row layout**. Use **Shared settings** for common padding, colors and alignment. Click a box in the preview to edit only that box. The pencil in the left panel marks the current object. **Edit Row** and **Edit Box** open the same draft at different levels.

Use **Source**, **Split** or **PDF** to change the view. **Fit** follows the available space, while a percentage preserves the chosen scale. Set the starting paper and page mode in Settings for new designs. Edit **Defaults** to change the current file.

## Working with files

A `.layout` file is UTF-8 Markdown with optional layout instructions. Linje Layout
also opens `.md`, `.markdown` and `.txt` files. Keep local images beside the
document or in a subfolder and move them together. Choose **Image** in the
left panel or **Insert → Image…** to preview a file, copy an external image
beside the design or repair a missing link.

In **Images**, describe the picture for screen readers or mark it as decorative. You can edit the description without replacing the file. Older documents remain exportable without a choice. For each image Box, the source stores one literal `image alt` or `image decorative: yes` when chosen, and neither when undecided. See the [image properties](SYNTAX.md#local-images) before editing a file with an older version of Linje Layout. Removing an image reference or undoing an insertion does not delete the linked image file.

Fonts come from the operating system. Windows uses printable fonts from Linje’s catalog. Helvetica Neue and Avenir Next map to Arial, Baskerville and Gill Sans to Georgia, Menlo to Consolas and Palatino to Palatino Linotype. Review line breaks and overflow on the receiving computer.

## Design a cover

Start a cover with **Design in Linje Layout…** in Linje Writer or Linje Binder. Linje Layout opens the matching [cover template](templates/covers) for the requested style and page format. The Contemporary cover uses Georgia with warm gray text for the subtitle and credits. Save the editable `.layout` separately. Choose **Save & Insert in Linje Writer…** or **Save & Insert in Linje Binder…** and save the linked PDF. Confirm the returned PDF in Linje Writer’s title page editor. Binder fills the open form for review. **Export PDF Only** leaves the request open.

Check the style and paper in the cover bar before editing. The [seven templates](templates/covers) correspond to current document styles. If a chapter uses an older style, check the [style mapping](../README.md#files-and-compatibility). Replacing a linked PDF can affect several documents. Review the cover in each one.

## Export a page as an image

Use the arrow beside **Export PDF** in the desktop app. Choose PNG, JPEG or lossless WebP, check the page and select the output width. SVG retains vector artwork and text, embeds pictures as PNG and uses the reader's installed fonts. The main action exports all pages to PDF. Only **Save & Insert** hands a cover back to Writer or Binder.

## Check and export a design

Open **Document Errors** from the status bar to locate a problem, copy a message or save a report. For a long story, check the pages following an edit as well as the page you changed.

Documents default to one A4 portrait page. Set `mode: flow` in `Defaults`
for longer stories. Fixed heights stay fixed. Resolve overflow and missing
assets before exporting. To keep a draft with errors, use **Save As** with
a new name.

To export from Terminal, choose a new output path in an existing directory.

```sh
"dist/macos/Linje Layout.app/Contents/MacOS/linje-layout" --pdf "Linje Layout/examples/Tour.layout" target/sample.pdf
```

Save a new or recovered file manually first. Auto Save updates an eligible file after a short pause. Turning Auto Save off cancels pending automatic writes. Local recovery drafts stay active. Closing with unsaved changes gives you a choice to save, discard or keep editing. If the file changes on disk, compare versions and save a separate copy to keep both.

## PDF output in the current source

Use Markdown headings to create nested PDF bookmarks. A heading that spans several lines creates one bookmark at its first line. The bookmark retains the complete heading text.

Review the [PDF fields in Defaults](SYNTAX.md#pdf-metadata). Keep box order meaningful for readers who navigate without the page image. Translucent boxes group their text. Check the cover again in the receiving app and choose the final PDF format there. A fixed cover does not transfer its original tag tree.

Manual testing of exported PDFs with VoiceOver and NVDA is still pending. See the [screen reader test plan](../BUILD.md#manual-screen-reader-tests).

Use regular PDF for interactive reading, PDF/A-2b for an archive copy or PDF/X-4 with the printer’s CMYK profile. Review the PDF/X-4 preflight before saving. It lists the trim size, embedded fonts, detected colour spaces and image resolution at print size. Print copies have no active links or added bleed. Review the [output choices and limits](../README.md#choose-a-pdf).

## Optional Codex integration

The app includes a local MCP server that communicates over standard input
and output. To register it with Codex CLI, run these commands from the
Linje root after building Linje Layout.

```sh
codex mcp add linje-layout -- "$PWD/dist/macos/Linje Layout.app/Contents/MacOS/linje-layout" --mcp
codex mcp get linje-layout
```

Start a fresh session in your document folder. Ask Codex to use Linje Layout to
create an editable design, preview it and export a PDF, or try the [guided edit](GUIDE.md#review-a-saved-copy-with-codex).
The server works on saved files in its working directory. Enable sharing in Settings to review suggestions in the open editor. The client receives the requested source and previews. Use Layout's native structures, shared values and styles for settings that are intended to stay linked rather than repeating disconnected literal settings. Keep intentional local overrides.

- Use `guide` for syntax, templates and tool examples. Use `read_document`
  for source and revision, and `inspect_document` for element IDs.
- Check fit with `measure_text` and `get_layout`. Use `validate` and
  `preview` to check the full document and inspect individual pages.
- Use `save_document` for complete source or `patch_document` for edits.
  Set `dry_run` to `true` on a patch to compare layouts before saving.
  Refresh IDs after a write. Pass the saved path and revision to `export_pdf`.

Replacing an existing file requires its matching `revision` or
`pdf_revision`. Reconnect after rebuilding. Use `codex mcp remove linje-layout`
to remove the registration.

Sharing open text also shares unsaved changes in that window. See [Codex and MCP](../BUILD.md#codex-and-mcp) for setup and access to saved files.

## Development

Run `cargo test --locked -p linje-layout` from the workspace root. See [BUILD.md](../BUILD.md) for the full test suite and packaging checks.

From the Linje root run `./test.sh` and `"./Linje Layout/build.sh"`. Run `"./Linje Layout/tests/verify.sh"` to exercise the packaged CLI, MCP and PDFKit. The script places review files under `target/review/`. Run `"./Linje Layout/tests/panels.sh"` in a macOS desktop session for AppKit checks.

For source-editor work, start with `source::structure::scan` for navigation and completion and `Editor::transaction` for transactional visual edits. For changes to the syntax, check affected completion, tools, MCP schemas and both languages of the in-app guides and syntax references. Keep stable test inputs in `tests/fixtures/` and icon masters in `assets/`.

Use the current implementation and tests to select the applicable regression checks. When working on cover templates or cover handoff, verify the full template set on the supported paper sizes (including A4, A5 and Letter in both orientations), and check new and replaced links, revision changes, cancellation, overflow and a disconnected caller. The standalone export and Save & Insert flows remain distinct.

For relevant layout or rendering changes, compare cached and fresh composition after editing and compare preview with the exported file. Check affected Windows rendering, font aliases, text extraction, templates and keyboard interaction on a native Windows desktop; see [Windows verification](../BUILD.md#windows-verification). If a change affects the tour, update `examples/Tour.layout` only where it helps explain the change. Keep it a one-page editable A4 exercise, check reflow and inspect its built PDF.

For an authorized distribution build, `"./Linje Layout/build.sh" --developer-id "$IDENTITY"`
uses a Developer ID Application identity, hardened runtime and Apple's
timestamp service. Then `"./Linje Layout/macOS/prepare-notarization.sh"` checks the signature
and creates a local ZIP under `target/`. Submission, stapling and Gatekeeper
verification are separate release steps.

## License

Personal and commercial use is free. You can sell your work. Selling the software or its code, charging for access or bundling it with a product for sale requires written permission.

Open **About Linje Layout** for the version, [Linje Community License 1.0](../LICENSE) and **Third-Party Licenses**. Each build includes the applicable entries from the [workspace inventory](../legal/THIRD-PARTY.txt).
