# Linje Writer

Version 1.15.0 · Development build · [Project status](../README.md#project-status)

Write in Markdown and publish as PDF.

[User guide](help/user-guide.md) · [Brukerveiledning](help/user-guide-nb.md) · [Markdown examples](help/markdown.md) · [Hurtigguide for Markdown](help/markdown-nb.md)

Write in a source editor beside the typeset page. Keep the Markdown for later edits and choose [PDF](#pdf-output-in-the-current-source), [Word](#word-export) or a [Markdown copy](#share-a-markdown-copy) for the recipient. For a chapter in a book, choose **Edit in Linje Writer** from Binder.

## Build and open

Build from the [Linje workspace](../README.md) with stable Rust and the [platform tools](../BUILD.md).

| System | Build from the workspace root | Open |
| --- | --- | --- |
| macOS 13 or later | `"./Linje Writer/build.sh"` | `dist/macos/Linje Writer.app` |
| Windows 11 x64 | `& ".\Linje Writer\BYGG.cmd" -Starttest -Eksempler` | Extract the Linje Writer ZIP in `dist/windows` and run `Linje Writer.exe`. |

## Try Linje Writer

1. Choose **File → New Document** and type `# Workshop`, a blank line and a short paragraph.
2. Choose **Split** to see the page beside your text or **PDF** to see the page alone. Try **Contemporary** in **Layout & Export**. For a ready-made comparison table, start with **New from Template… → Decision Brief**. Click the warning count in the status bar to review issues. Select a warning to visit its source or the page settings.
3. Save the Markdown file, then choose **Export PDF** to create a separate PDF.

## Set up a writing session

Choose a theme in [Settings → Appearance](help/user-guide.md#appearance). **High contrast** gives you white text on black. **Midnight** highlights links, formulas and code on a dark background. Try a code block marked `python` to distinguish keywords, strings, numbers and comments. **Office** uses a light background and a proportional sans-serif font. The theme and editor text size leave the typeset page and saved PDF unchanged.

Use **Settings → Files and tabs** to choose a default folder and suggest a name from the first heading, optionally with a date. The save dialog lets you change both. These are suggestions for the first save of a new document; they do not change the location or name of a previously saved file. The status bar always shows the word count.

For English menus and Norwegian spelling and callout titles, keep the display language in English and choose **Norsk bokmål** under **Layout & Export → Advanced Settings → Document language**. In the source, keep tags such as `[!TIP]` in English. Open **Navigator** beside **Tools** to find headings, local letter spacing adjustments, manual page breaks and notes. The two panels can be opened independently. **Fit** follows the window, while a percentage stays fixed.

## Read a PDF

Use **File → Open…**, drop an unlocked PDF into Writer or choose **Open PDF** after a successful export. PDF files open read-only. Use **Pages**, **Bookmarks**, **Find**, the page number and zoom controls to navigate. Select text on a page to copy it. Collapse a bookmark branch with its arrow or click a heading to jump to the saved position. **Document Info** groups file details and metadata. Right-click the filename to copy the full path. Expand **Technical Information** for fonts and declared profiles. Check conformance separately.

**Settings → Files and tabs → Open PDF automatically after export** is off by default. The PDF view of a Markdown file remains a live preview. Opening the exported file shows the saved pages. See the [English guide](help/user-guide.md) or [Bokmål guide](help/user-guide-nb.md) for limitations.

## Working with files

Enable **Open documents in tabs** in Settings to use tabs. **View → Tab Bar** controls visibility while tabs are enabled. With tabs off, each new document gets a separate window. A file or template can reuse an untouched blank window. On macOS, windows share one Dock icon. Reopening a file brings its document forward, and closing the last window quits Writer. See [Document tabs](help/user-guide.md#document-tabs) for shortcuts and how files from Finder or File Explorer open.

Choose **File → Save As…** to save a copy or replace an existing file after confirmation. Open previously saved templates under **New from Template… → My Templates**.

Keep the `linje:document` comment with the text to preserve page settings. Move local images and linked PDF covers with the Markdown file. Check the preview after moving the document. External images require permission to load.

In Linje Solve, choose **Edit → Copy Document as Markdown** and paste the fixed results into Linje Writer. Use **Design in Linje Layout** to create a cover, or choose a one-page PDF. Linje Binder can organize the saved document as a chapter.

Save a new or recovered file manually first. Auto Save updates an eligible file after a short pause. Turning Auto Save off cancels pending automatic writes. Local recovery drafts stay active. Closing with unsaved changes gives you a choice to save, discard or keep editing. If the file changes on disk, compare versions and save a separate copy to keep both.

## Document structure

Plain Markdown opens in Contemporary. Text-only edits keep plain files free of settings comments. Contents lists default to two levels. Older styles [map to current ones](../README.md#files-and-compatibility). Check page breaks before saving an older document.

Use **Title page** and **Contents** beside **Page break** in the left toolbar. Each title page and contents list has its own line. Click the line and then the pencil on the tool to edit it.

Turn on **Number headings** under **Layout & Export → Document Style**. End a heading with `{-}` to skip just its number or `{-toc}` to omit it from contents lists. Combine them as in `# Preface {-} {-toc}`. See [placement and running fields](help/user-guide.md#place-title-pages-and-contents-in-the-text) and [Markdown markers](help/markdown.md#title-pages-and-contents).

Choose **Notes** to insert a note. Place the caret in a note or reference and click the pencil on **Notes** to rename or move it. In **Notes → Note Settings…**, choose continuous numbering or restart by page or chapter. A single `#` starts a chapter. See [Footnotes and endnotes](help/user-guide.md#footnotes-and-endnotes) for conversion, navigation and Markdown labels.

## Adjust the pages

Use **Split** and drag the dividers to give the source or preview more space. Double-click a divider to reset it. To change the printed layout, open **Layout & Export**. Under **Advanced Settings**, keep **Typography**, **Letter spacing** and **Pagination** open together to compare changes. Each tab remembers the open sections when you hide the panel.

| Goal | Control |
| --- | --- |
| Start chapters on a fresh page | Under **Advanced Settings → Pagination → Page break before Heading 1**, choose **Always new page**. **Prefer new page** starts a fresh page when the current one is at least three-quarters full. |
| Balance gaps and splits | Under **Advanced Settings → Pagination**, start both sliders at **Standard**. **Page fill** controls where paragraphs, tables and lists can split. In a single column Writer compares breaks across pages to keep introductions, examples and short answers with their context. |
| Keep specific measurements | At **Standard**, Writer can adjust default line spacing by up to 0.5% in a single column and shrink a standalone image with automatic width by up to 1%. Set a value for line spacing or image width to keep that measurement. **Off** still allows page breaks to move. |
| Check automatic spacing | Compare **Standard** with **Off** under **Automatic fine-tuning**. Standard can redistribute words across a paragraph to improve short endings, avoid repeated hyphens and keep expressions such as 10 kg together. Check the affected paragraph count and changes to page, column or line breaks. To keep one paragraph at normal spacing, enter 0% under **Custom letter spacing**. Clear the checkbox to follow the document again. Inspect headings and line endings carefully with **Strong** and **Fill pages** together. |
| Adjust one paragraph or heading | Under **Advanced Settings → Local adjustment**, select **Custom letter spacing**. A local 0% overrides the document value. Choose **Follow document** to remove the override. |

Writer recalculates automatic adjustments for preview, PDF and print. Manual choices travel with the file. Keep each local `linje:tracking` comment above its paragraph or heading. See [page setup](help/user-guide.md#set-up-the-pages) for the five slider positions, separate body and heading controls and resets.

## Edit content visually

Choose **Link**, **Code block** or **Callouts** on the left to work with a selection. Enter the details and choose **Insert**. Place the caret inside an existing element to reopen it with the pencil. **Cancel** leaves the source unchanged. You can also double-click an editable block in Split view.

- **Tables.** Use the [Table Editor](help/user-guide.md#table-editor) for rows, columns and formulas. Check results before sharing a fixed copy.
- **Formulas.** Writer includes Latin Modern Math and typesets formulas locally. No TeX installation is needed. Choose **Math → Fraction**, type `x+2`, press Tab and type `3`. Choose **Own line** for a display formula. Switch between **Source** and **Visual** in the [math editor](help/user-guide.md#insert-a-formula). To resume editing after reopening the file, place the caret in the formula in Markdown and click the pencil on **Math**.
- **Diagrams.** Choose **Diagrams → Line & bar chart**. Pick **Line** or **Bar** beside each series name. Paste headings and values into the grid, or select cells in the table editor and choose **Create chart from table…**. The chart follows the table by default, including formula results. Writer tries to keep the pair on one page or in one column. Choose **Fixed copy** for independent values. The [diagram editor](help/user-guide.md#insert-a-diagram) also handles flowcharts, sequence diagrams, pie charts and Gantt charts. Use **Source** to edit Mermaid directly.
  - Turn on **Y-axis range** to edit the current scale. Finish a value with Tab or Enter. If it excludes any data, the footer shows the limit you need.
- **Images.** Preview PNG, JPEG or WebP files in **Images**. Set width and position, add a caption and alternative text, and use the pencil to edit an inserted image. Check [image limits and links](help/user-guide.md#insert-an-image).

## Share a Markdown copy

Choose **File → Export Markdown…** or **Edit → Copy Document as Markdown** to share the whole current document with fixed table results. The copy keeps LaTeX, Mermaid and image links. Linked charts use current values and become independent. Move local images with it. Keep the original for formulas, page settings and Binder metadata. See [Share a Markdown copy](help/user-guide.md#share-a-markdown-copy).

## Word export

Choose **File → Export Word Document…** or **Word Document** from the arrow beside **Export PDF** in **Layout & Export**. Export a separate `.docx` from the current text and keep the Markdown source. Word lays out the pages again. Check heading styles, page breaks, tables, links, running fields and footnotes before sharing.

The selected document style supplies fonts, heading levels, colours, spacing, table rules and shading. Linje Writer also exports your body text size, line spacing and paragraph spacing. Quotes, callouts, code, captions and notes use editable styles. DOCX uses a single column even for Editorial, square callout corners and a common typeface for contents entries. The recipient’s application can substitute missing fonts. Use PDF when exact page layout matters.

Bulleted and numbered lists use Word numbering for up to nine levels. Task checkboxes keep their checked or unchecked state. Linje Writer embeds local images and external images already loaded with your permission. Alternative text stays with the image and standalone captions remain editable. The generated title page stays editable. Update the entire table of contents in Word after changing headings or pagination.

Word export keeps footnotes and endnotes in separate series. Choose one destination for endnotes, either chapter end or document end. Repeated references use Word cross-reference fields. Chapters that need a section break for notes start a new page. In [Apple Pages](https://support.apple.com/guide/pages/tanbb3f4cb/mac), mixed notes can merge into one series and change the numbers. Use one note type when sharing with Pages.

For readers using Pages, put footnote references in text below the table. Pages 14.5 dropped a footnote referenced in a table cell during import. Linje Writer keeps the native reference in the cell and the definition in the Word file.

Linje Writer exports supported inline and display equations as Office Math. This includes fractions, roots, scripts, accents and matrices. Calculated table results remain fixed values. An unsupported display equation stops export and the message shows the start of the expression.

Linje Writer embeds supported Mermaid flowcharts, sequence diagrams, pie charts, Gantt charts, line charts and bar charts as PNG images in the document style. You can move or resize the image in Word. Edit the diagram in the Markdown source and export again to change its contents. Check the original labels and explain important relationships in the surrounding text.

Missing images, invalid or unsupported Mermaid blocks, linked PDF covers and some note and link types stop the export. See the [English guide](help/user-guide.md#export-a-word-document) or [Norwegian guide](help/user-guide-nb.md#eksporter-et-word-dokument) for the limits. Manual testing in Microsoft Word is pending.

## PDF output in the current source

Use **Layout & Export → Advanced Settings → PDF metadata** to review public details. In **Header & Footer**, use **+** to mix PDF fields such as `{pdf.revision}` with text and page numbers. Values marked **Binder** follow the saved document control fields. Use a linked field when running text is meant to follow document metadata or a Binder value, and literal text when the wording should remain independent. Test heading bookmarks, descriptive links, image descriptions and note return links in the saved PDF. Linked cover pages keep their appearance but lose their original navigation and tags. For several documents, review the selection and warnings in **Batch Export**.

Manual testing of exported PDFs with VoiceOver and NVDA is still pending. See the [screen reader test plan](../BUILD.md#manual-screen-reader-tests).

Use regular PDF for interactive reading, PDF/A-2b for an archive copy or PDF/X-4 with the printer’s CMYK profile. Review the PDF/X-4 preflight before saving. It lists the trim size, embedded fonts, detected colour spaces and image resolution at print size. Print copies have no active links or added bleed. Review the [output choices and limits](../README.md#choose-a-pdf).

## Optional Codex integration

Ask Codex to write a standalone report through Linje Writer MCP and deliver both Markdown and PDF. No existing file is required. Reuse native dynamic fields such as `{pdf.author}` for running text that should follow metadata or Binder's document settings, instead of entering disconnected copies of the same value. Use Writer's existing calculation and document structures rather than manually duplicating results that are meant to stay linked. Keep the layout comment intact and review changes to open text in the editor.

Enable sharing in Settings for this window only to include unsaved text. See [Codex and MCP](../BUILD.md#codex-and-mcp) for setup and access to saved files.

## Development

Run `cargo test --locked -p linje-writer` from the workspace root. See [BUILD.md](../BUILD.md) for the full test suite and packaging checks.

For implementation work, start with `src/editor.rs` for document actions, `src/table_editor.rs` for table editing and `src/assistant.rs` for Markdown MCP tools. Inspect the relevant shared document, layout and export implementation as well. For style compatibility, keep `editorial_v2` (current two-column Editorial) distinct from the legacy single-column style and preserve the existing [legacy mappings](../README.md#files-and-compatibility).

Select regression checks according to the actual affected functionality, including related paths in [BUILD.md](../BUILD.md). For table-editing changes, check cell commit and navigation, reference updates, local undo, applying the table and cancellation. For note changes, check existing identifiers, mixed notes, numbering, chapter boundaries and reference/link behaviour. For batch updates or restore operations, use copies and confirm that preflight, backups and detection of edits after review remain intact. When changing batch export, check the affected PDF profiles and a partial failure without discarding successful output.

For pagination changes, use the existing [paragraph and page checks](../BUILD.md#inspect-paragraph-and-page-choices) and [rendering checks](../BUILD.md#rendering-checks). Verify that automatically recalculated results agree across preview and export and that authored local settings, including explicit 0% and cleared overrides, round-trip correctly. Those checks are not a complete specification of the pagination engine.

For window, tab or file changes, exercise the affected routing, save/discard/cancel, live sharing and recovery flows on each relevant platform. Use the [macOS window lifetime](../BUILD.md#macos-window-lifetime) and [Windows verification](../BUILD.md#windows-verification) procedures for relevant native behaviour.

## License

Personal and commercial use is free. You can sell your work. Selling the software or its code, charging for access or bundling it with a product for sale requires written permission.

Open **About Linje Writer** for the version, [Linje Community License 1.0](../LICENSE) and **Third-Party Licenses**. Each build includes the applicable entries from the [workspace inventory](../legal/THIRD-PARTY.txt).
