# Linje development build

Linje Writer 1.15.0 · Linje Solve 0.20.0 · Linje Layout 0.16.2 · Linje Binder 0.42.0

These source versions are in development. The changes below cover work since the first Linje source snapshot.

## Across all four apps

Choose a [theme](README.md#choose-a-theme) under **Settings → Appearance**. **High contrast** uses white text on black with yellow highlights. **Midnight** adds syntax colors on a dark background. **Office** uses light panels and a proportional sans-serif font in the source editors. **System**, **Light** and **Dark** remain available.

Each app remembers its own theme. Switching themes keeps the tools in place and preserves your text size. Page previews keep white paper and document colors. The theme leaves printed pages and exports unchanged.

Writer, Solve and Layout ask about unsaved changes when you close a document, including during the Auto Save delay. Turning Auto Save off cancels a pending write. Writer now asks before closing an edited document on macOS even when another window is active. Binder marks unsaved form edits in the window title and lets you keep a draft before quitting.

Editing windows keep messages in a fixed footer. Finish typing a value and leave the field to see any correction it needs. Click a shortened message to read it in full.

## Writer 1.15.0

- Manual Y-axis limits start at the scale shown in the chart. Writer keeps the last valid preview while you type and suggests limits that cover all visible series.

- [Open PDFs read-only](Linje%20Writer/README.md#read-a-pdf) to search, select text, follow links and print. Choose **Open PDF** after export or enable automatic opening in **Files and tabs**.
- Turn pages with the buttons beside the page number or follow the current section in the collapsible bookmarks. **Fit Width** centers the page in wide windows. Manual zoom remains available.
- The PDF reader now uses quick-xml 0.41.0 for metadata. This version fixes [RUSTSEC-2026-0194](https://rustsec.org/advisories/RUSTSEC-2026-0194.html) and [RUSTSEC-2026-0195](https://rustsec.org/advisories/RUSTSEC-2026-0195.html).
- Use **Document Info** to inspect metadata and copy the file path. Expand **Technical Information** to see fonts and declared PDF profiles. Check conformance separately.
- Edit links, code blocks and callouts in separate tools. Double-click an editable block in Split view to open its editor.
- Open documents in separate windows or opt into tabs. On macOS one app manages all Writer windows. Reopening a file selects its document, and closing the last window quits Writer.
- Resize the side panels and the split between source and preview. Use Navigator to find headings, explicit page breaks, notes and paragraphs with local letter spacing.
- Formulas use the bundled Latin Modern Math font in all seven styles. Check line and page breaks in existing documents with equations.
- Create Mermaid line and bar charts in the diagram editor or link them to a table. The chart follows category labels, numbers and formula results. Choose **Fixed copy** for independent values. Writer and Binder try to keep a table and its first chart together. Choose **Line** or **Bar** beside each series. The preview follows the document’s colors and marker shapes, with the axis title beside the scale. Binder includes the same charts in PDFs. Word export embeds them as images.
- Switch between Source and Visual when editing formulas, including nested fractions, matrices and combined subscripts and superscripts. Reopen a saved formula at the field you want to change. Switching views preserves the original Markdown.
- Preview images with captions and alternative text. Rename notes or change their placement from the Notes tool.
- Choose when chapters start a new page. Adjust page fill, automatic fine-tuning and letter spacing separately. Review changes to line and page breaks before exporting. Editorial balances columns and gives crowded headings and tables more room.
- Share a Markdown copy with fixed table results. Keep the editable original for calculations, page settings and Binder fields. Word export produces an editable, single-column DOCX and Word repaginates it.

## Binder 0.42.0

Open **Project** to see chapters in reading order, filter by status and check which settings belong to the project, each Markdown file or a local draft. **Gallery** shows the first page of each available chapter. Select two cards to compare saved pages or step through differences in the Markdown source. The comparison leaves your editing and export selection intact.

Reviewed text replacements preserve mixed LF and CRLF line endings. Restoring a chapter also restores its original line endings.

Check the scope of a change, adjust individual margins and preview inserted pages and export names. Cancel a task independently of earlier property edits.

Review warnings for a chapter or the complete book. Combined PDFs recalculate spacing across the book using the first chapter’s settings and retain local adjustments. Individual PDFs use each document’s settings. The document bar reserves space for actions beside long titles.

## Solve 0.20.0

Choose results and chart types visually. Check conversions and function arguments before applying them. Search the Navigator and edit notes in context.

Open sections of **Layout & Export** independently to compare settings. Use the arrow beside **Export PDF** to choose a PDF format, an editable Word document or a Markdown copy with fixed results.

Open **Document Errors** from the status bar, select a calculation to correct it, or copy and save a report. If you continue an export with errors, affected results appear as dashes. Keep the notebook to recalculate after sharing fixed Markdown results.

## Layout 0.16.2

Choose **Border & Accent** to set the stripe color and edge. Use **Content → Text direction → Vertical** to stack upright letters. **Size & Position** groups placement and dimensions. Shared settings apply across a row and individual boxes can keep their own values.

On Windows, Layout blends translucent page edges against the same white paper in previews and PNG, JPEG and WebP exports.

Preview every box while creating a row or layer group. Choose a distribution, set shared values and click a box to edit its content or appearance in the same window. The tools panel marks the selected object with a single pencil. Moving a box keeps its local settings with its content.

Choose a shape, set its size and position and preview boxes and groups before inserting them. Adjust image fitting, sort **Navigator** by name or source order and set document fonts under **Type**.

Use the arrow beside **Export PDF** to [export one page](Linje%20Layout/README.md#export-a-page-as-an-image) as PNG, JPEG, lossless WebP or SVG. The viewer supplies the fonts for SVG text.

Cover requests from older documents use the corresponding current style. The document error panel shares the same review controls as the other apps. Check text flow and linked images before returning a cover or exporting a design.

## Before you upgrade

- Back up the complete project, including hidden project files, linked images and covers. Existing `.tall`, `.folio` and `.linje-studio.md` files still open in place. See [file compatibility](README.md#files-and-compatibility) for older style names and defaults.
- Follow the [build instructions](BUILD.md). On macOS 13 or later, open the app in `dist/macos`. Local builds are ad hoc signed and unnotarized. On Windows 11 x64, extract each unsigned ZIP before launching its executable.
- Review the [platform checks](README.md#project-status) before relying on a production workflow. Please [report issues](https://github.com/StTvKi/Linje/issues) with the app version, operating system and steps to reproduce using a small example without private data.

The [Linje Community License 1.0](LICENSE) allows free personal and commercial use. Selling the software or its code, charging for access or bundling it with a product for sale requires written permission.
