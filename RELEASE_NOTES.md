# Linje development build

Linje Writer 1.15.0 · Linje Solve 0.20.0 · Linje Layout 0.16.2 · Linje Binder 0.42.0

These source versions are in development. The changes below cover work since the first Linje source snapshot.

All four apps offer **High contrast**, **Midnight** and **Office** under **Settings → Appearance**. Midnight adds syntax colors in the source editors. Office uses a sans-serif font for source text. Page previews keep white paper and document colors in every theme.

## Writer 1.15.0

- Turn PDF pages with larger buttons next to the page number. Fit Width centers the page at a comfortable reading width in very wide windows. Manual zoom remains available.

- Browse collapsible PDF bookmarks by heading level and follow the current section as you scroll. Document Info groups file details, metadata and fonts. Right-click the filename to copy its full path.
- Open PDFs read-only in Writer. Browse pages and bookmarks, zoom, search, select text, follow links, inspect saved metadata and print. Choose Open PDF after export or enable automatic opening in Files and tabs.

- Edit links, code blocks and callouts in separate tools. Double-click an editable block in Split view to open its editor.
- Open documents in separate windows or opt into tabs. On macOS one app manages all Writer windows. Reopening a file selects its document, and closing the last window quits Writer.
- Resize the side panels and the split between source and preview. Use Navigator to find headings, explicit page breaks, notes and paragraphs with local letter spacing.
- Formulas use the bundled Latin Modern Math font in all seven styles. Check line and page breaks in existing documents with equations.
- Edit formulas visually, build four kinds of Mermaid diagrams and preview images with captions and alternative text. Rename notes or change their placement from the Notes tool.
- Choose when chapters start a new page. Adjust page fill, automatic fine-tuning and letter spacing separately. Review changes to line and page breaks before exporting. Editorial balances columns and gives crowded headings and tables more room.
- Share a Markdown copy with fixed table results. Keep the editable original for calculations, page settings and Binder fields. Word export produces an editable, single-column DOCX and Word repaginates it.

## Binder 0.42.0

Check the scope of a change, adjust individual margins and preview inserted pages and export names. Cancel a task independently of earlier property edits.

Review warnings for a chapter or the complete book. Combined PDFs recalculate spacing across the book using the first chapter’s settings and retain local adjustments. Individual PDFs use each document’s settings. The document bar reserves space for actions beside long titles.

## Solve 0.20.0

Choose results and chart types visually. Check conversions and function arguments before applying them. Search the Navigator and edit notes in context.

Open **Document Errors** from the status bar, select a calculation to correct it, or copy and save a report. If you continue an export with errors, affected results appear as dashes. Keep the notebook to recalculate after sharing fixed Markdown results.

## Layout 0.16.2

Compose boxes and groups in tool windows with page previews. Adjust image fitting and edit the design defaults from a side panel.

Cover requests from older documents use the corresponding current style. The document error panel shares the same review controls as the other apps. Check text flow and linked images before returning a cover or exporting a design.

## Before you upgrade

- Back up the complete project, including hidden project files, linked images and covers. Existing `.tall`, `.folio` and `.linje-studio.md` files still open in place. See [file compatibility](README.md#files-and-compatibility) for older style names and defaults.
- Follow the [build instructions](BUILD.md). On macOS 13 or later, open the app in `dist/macos`. Local builds are ad hoc signed and unnotarized. On Windows 11 x64, extract each unsigned ZIP before launching its executable.
- Review the [platform checks](README.md#project-status) before relying on a production workflow. Please [report issues](https://github.com/StTvKi/Linje/issues) with the app version, operating system and steps to reproduce using a small example without private data.

The [Linje Community License 1.0](LICENSE) allows free personal and commercial use. Selling the software or its code, charging for access or bundling it with a product for sale requires written permission.
