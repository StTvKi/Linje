# Linje Binder

Version 0.42.0 · Development build · [Project status](../README.md#project-status)

Organize documents and publish them as a book.

[User guide](help/user-guide.md) · [Brukerveiledning](help/user-guide-nb.md) · [Example chapters](examples)

Open the project folder, including its hidden project file. New projects use `.linje-binder.md`. Binder opens and updates an existing `.linje-studio.md` in place. Keep only one project file per folder. Older `.tall` and `.folio` inserts can stay where they are.

Work with one document, a checked selection or a whole book. Use the project library for recurring work and a temporary batch for files from different folders.

## Build and open

Build from the [Linje workspace](../README.md) with stable Rust and the [platform tools](../BUILD.md).

| System | Build from the workspace root | Open |
| --- | --- | --- |
| macOS 13 or later | `"./Linje Binder/build.sh"` | `dist/macos/Linje Binder.app` |
| Windows 11 x64 | `& ".\Linje Binder\BYGG.cmd" -Starttest -Eksempler` | Extract the Linje Binder ZIP in `dist/windows` and run `Linje Binder.exe`. |

## Try Linje Binder

1. Choose **Open Project…** and select a folder of Markdown documents. To work with sample files, choose **Help → Create Example Folder…**.
2. Start in **Project**. Check the contents, status and missing files. **Where changes are saved** explains the shared project file, each Markdown file and local drafts.
3. In **Gallery**, scan the first pages. Choose **Select two to compare** and click two documents. Review them side by side as pages or switch to **Source** to step through differences. Comparison leaves your editing and export selection intact.
4. Open **Document** for one chapter. In **Properties**, check the affected files before you confirm an update. **Arrange chapters** on the project dashboard opens the list for reordering.
5. Choose **Book** to check all chapters in reading order. Review the chosen chapters in **Export → Combined PDF** before exporting. Document control is optional.

In **Properties**, open the scope list to check which files are affected. Use **Adjust individual values** for a single margin across different chapters. Confirm the draft, then review the changes. In **Insert pages…**, inspect the file and its position before accepting an update. Check the output names in Export for missing values and collisions.

Choose a theme in [Settings → Appearance](help/user-guide.md#appearance). **High contrast** uses white text on black, **Midnight** has dark blue panels and **Office** has light panels with blue accents. Binder saves your choice locally. The **Document** and **Book** previews keep the page colors, and you can choose a different theme in Writer when editing chapters.

## Project library

Choose **New Project…**, enter a name and choose the parent folder. Binder saves the project immediately, even with no chapters. For existing Markdown files, choose **Create Project from Folder…**, review the list and choose **Save Project**. **Open Project…** still lets you browse a folder without creating anything.

The default fixed list tracks missing chapters across sessions. Choose **Follow folder** to include new files when scanning. Existing projects keep their settings.

In **My projects**, search by name or path. Star favorites to pin them. Use **…** to archive, restore, locate a moved project or remove its shortcut. These actions affect only this computer. Choose **Close Project and Show Library** from the project name to switch projects. The status bar distinguishes a saved project from a plain folder. Document counts and warnings in the library reflect the last scan.

## Choose the scope

| Goal | Where to work |
| --- | --- |
| Use the whole folder repeatedly | **Project Settings** for membership, book structure, language and defaults |
| Set the reading order | Choose **Arrange chapters** on the project dashboard. Drag chapters in **Reading order** to save the sequence for the project. Reordering in **Combined PDF** affects only that export. |
| Adjust selected documents | **Properties**, then **Edit by file** for exceptions. Review the affected files before writing. |
| Work across folders once | Start a temporary batch. Check the list and proposed changes before saving. |
| Export a register | **Project Overview** for the document list and chosen fields |
| Assemble chapters | Check the book preview and use **Combined PDF**. Use **Individual PDFs** for separate files. |

Document control is optional. With it enabled, check linked images and changes before approval.

A dot (•) before the window title means a form has pending changes. Binder saves drafts locally on this computer. When closing, choose **Save Draft & Quit** to resume later, **Keep Editing** to return to the form, or **Discard & Quit** to remove that form’s draft. If saving fails, Binder stays open. To apply **Properties** edits to your chapters, choose **Review Changes** and confirm the update.

## Working with files

In saved Writer chapters, a linked Mermaid chart follows the values in the table above it. Edit the table in Writer and save to update the chapter and book previews. Binder tries to keep the table and its first line or bar chart together in the PDF.

New documents follow the project style. Empty projects start in **Contemporary**. To check a change across several files, select them and open **Properties → Page layout**. Review page settings, document structure, headers and footers together. Check overrides before updating files.

For shared fields such as **Company** or **Client**, open **Project Settings → General** from the header or footer editor, the gear, or a review that reports a missing project value. Binder keeps your Properties edits as a draft while you save the project. Review the document changes separately. Use the corresponding linked field when a header or footer should follow a project value or a document's metadata; keep plain text for intentionally independent wording.

Keep the hidden `.linje-binder.md` file, Markdown chapters, linked images and inserted pages together. A project setting can change the preview without rewriting the chapters. Use **File History…** to compare saved versions before restoring a file.

Use **Edit in Linje Writer** for chapter text. Choose **Export → Insert pages** to include Linje Solve notebooks, Linje Layout designs or PDFs. For documents under review, load external images before approval. Review changed or missing images before approving again.

## Check the book before export

Compare **Document** with **Book**. A combined PDF uses the first chapter’s settings for page fill, automatic fine-tuning, letter spacing and breaks before level 1 headings. Binder calculates spacing across the whole book. In a single column, compare questions and answers across pages and check how automatic line spacing and images fit beside their captions. Separate PDFs use each file’s own settings. Both keep local paragraph and heading overrides.

Click the warning count to open **Preview Warnings** for the current document or book. Save a report for review, then check **Export → Combined PDF** for the final selection. See [book export](help/user-guide.md#export-a-book-manual-or-magazine) and [inserted pages](help/user-guide.md#insert-pages).

## PDF output in the current source

For a link to a heading in another included chapter, use `[Method](Methods.md#sampling)`. Test the link with the final selection. The combined PDF has its own metadata. Controlled document names, authors, numbers and revisions take priority when populated. Linje Writer PDF fields in headers and footers follow each chapter’s values, even in a combined PDF. A combined book uses its own title and contents. It keeps numbered Linje Writer title pages and local lists in each chapter. Title numbers are local to the chapter. Keep inserted designs and fixed PDFs with the project and review their contents after changes. Fixed pages do not inherit the source tag tree.

Manual testing of exported PDFs with VoiceOver and NVDA is still pending. See the [screen reader test plan](../BUILD.md#manual-screen-reader-tests).

Use regular PDF for interactive reading, PDF/A-2b for an archive copy or PDF/X-4 with the printer’s CMYK profile. Review the PDF/X-4 preflight before saving. It lists the trim size, embedded fonts, detected colour spaces and image resolution at print size. Print copies have no active links or added bleed. Review the [output choices and limits](../README.md#choose-a-pdf).

## Optional Codex integration

Use Binder MCP to organize saved chapters, inspect the project, preview a book and publish a combined PDF. Use Linje Writer for standalone writing and chapter text. Review proposed edits before saving. Live sharing exposes the project selection. Approve documents in Binder. When a value should follow project settings or document metadata, use Binder's native fields and links rather than copying the same value independently into multiple documents or their headers and footers.

Use `inspect_project` to find saved chapters in `membership.outside`. For a new book, save the first chapter in Linje Writer and use `set_membership` with `mode="fixed"` and `add=["Welcome.md"]`. Review the proposal before applying. Use `remove` to exclude chapters while keeping the files, or `mode="follow_folder"` to include all readable chapters automatically.

Enable selection sharing in Settings for this window only. See [Codex and MCP](../BUILD.md#codex-and-mcp) for setup and access to saved files.

## Development

Run `cargo test --locked -p linje-binder` from the workspace root. See [BUILD.md](../BUILD.md) for the full test suite and packaging checks. For Binder MCP implementation work, start with `src/assistant.rs` and the shared MCP services; see the [workspace MCP documentation](../BUILD.md#codex-and-mcp).

## License

Personal and commercial use is free. You can sell your work. Selling the software or its code, charging for access or bundling it with a product for sale requires written permission.

Open **About Linje Binder** for the version, [Linje Community License 1.0](../LICENSE) and **Third-Party Licenses**. Each build includes the applicable entries from the [workspace inventory](../legal/THIRD-PARTY.txt).
