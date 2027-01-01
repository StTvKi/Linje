# Building Linje Writer, Linje Binder, Linje Solve and Linje Layout

Linje is a Rust workspace for four independent desktop applications. [Linje Writer 1.15.0](Linje%20Writer/help/user-guide.md) edits Markdown. [Linje Binder 0.42.0](Linje%20Binder/help/user-guide.md) organizes, reviews and publishes Markdown folders. [Linje Solve 0.20.0](Linje%20Solve/help/calculations.md) edits calculation notebooks. [Linje Layout 0.16.2](Linje%20Layout/GUIDE.md) lays out print designs. See [Markdown examples](Linje%20Writer/help/markdown.md) and [sample notebooks](Linje%20Solve/examples).

Each application owns its executable, interface, help, platform metadata and build entry points. The `ark-desktop` library in `Shared/` supplies native integration, document services, controls and rendering. `ark-core` in `Shared/core/` supplies shared decimal arithmetic and table formulas. Solve and Binder use `Shared/src/calculations/engine.rs` for notebook expressions and `Shared/src/calculations/notebook.rs` for the notebook model. Cargo links shared code into each executable. Each app runs on its own. Binder uses Linje Writer for **New document** and **Edit in Linje Writer**. For **Design in Linje Layout** in Linje Writer or Binder, install Linje Layout beside the requesting app. On Windows extract each product folder under the same parent or locate Linje Layout.exe when prompted. A separate Linje Layout process receives the paper, orientation, initial folder and document style. Linje Layout embeds seven editable designs from `Linje Layout/templates/covers/`. Older requests without a style use Signature. After **Save & Insert**, Linje Layout returns the path and revision of the saved one-page PDF. This explicit action authorizes one insertion. Verify the returned file revision, page settings and originating document or Binder form before accepting it. Linje Writer validates the returned PDF in the open title page editor. Confirm with **Insert** or **Update** to preview it in the document. Binder fills the open form for review. Both use the existing PDF cover format. Manual PDF selection works independently.

Use stable Rust from [rustup](https://rustup.rs/). Run commands from the workspace root. A source checkout includes the four app directories, Shared, packaging, legal and the workspace files. The build creates target and dist locally. Keep the workspace manifests and lockfile together. Cargo reads all member manifests even when building a single package.

## Find the implementation

Use these entry points and regression examples to find and understand the existing implementation. They are not exhaustive specifications of application behaviour or test coverage. Inspect the affected code and dependencies before changing it.

| Task | Start here | Regression to check |
| --- | --- | --- |
| Edit, save and restore | Product editor, `Shared/src/history.rs`, `autosave.rs` and `file_io.rs` | Undo grouping, external replacement, canceled Save As and recovery after reopening |
| Read source and resolve settings | `Shared/src/document.rs`, `Shared/src/calculations`, Binder project code and `Linje Layout/src/source.rs` | Round trip a legacy file and a file with non-ASCII names without losing unrelated fields |
| Compose pages | `Shared/src/paper.rs`, `Shared/src/paper/`, `Linje Layout/src/paper.rs` and `Linje Layout/src/paper/` | Wrapping, page breaks, columns, mixed inserts and agreement between preview and export |
| Change controls or shortcuts | Product editor, `Shared/src/native/`, `page_layout.rs`, `preview.rs` and `window.rs` | Narrow view, all themes, keyboard focus, platform modifiers, fixed zoom and Fit |
| Change a theme | `Shared/palette.json`, `Shared/src/chrome.rs`, `Shared/src/preferences.rs` and each editor | Contrast on selections, syntax colors, control positions, saved preferences and unchanged page pixels |
| Change a tool | Product MCP module and `Shared/src/mcp.rs` | Saved-file revision, dry run, stale edits, live consent and the exported file |
| Change a companion app handoff | `Shared/src/companion.rs`, `Shared/src/cover` and the requesting product | Missing companion app, cancelled handoff, stale PDF revision, one authorized insertion and form review |
| Change help or packaging | Product guides, `packaging/test_documentation.py` and `packaging/windows-source.py` | Local links, both languages, platform names and contents of the extracted transfer |

### Check window and page behaviour

- In **Settings → Appearance**, switch through Light, Dark, High contrast, Midnight and Office, then return to System and change the OS appearance. Check keyboard focus, text selection and the saved choice after reopening. Repeat in a narrow window in both languages. Compare the same page at a fixed zoom. Only the source editor should rewrap when the font changes.
- In Midnight, check a Rust code block in Writer, a named formula in Solve and `width: 48%` in Layout’s example. Compare Binder’s Document and Book previews and open a chapter in Writer with a different theme. The apps should keep separate preferences.
- On macOS, `Linje Writer/src/editor/windows.rs` routes files, focus and Quit across document windows. Check reopening a file already in a different window, closing the first window while a second stays open, and cancelling Quit with unsaved tabs. On Windows also check a second process editing the same file. See the [window lifetime test](#macos-window-lifetime).
- In Writer, compare the preview and exported PDF at all five stops for each slider under **Advanced Settings → Pagination**. Hold one slider at Standard while testing the other. Compare Strong with Fill pages, then disable fine-tuning. With the document at 0%, focus and leave the local number, then type 0% and confirm. Only the second action should create a local override. Check all 25 combinations with a local value, a manual paragraph gap and a forced page break. Verify that Off hides the automatic count. Reset the local slider, undo and reopen the saved file.
- Compare the same chapters in Binder as individual PDFs and as a book. Reverse the order of two chapters with different pagination settings and check the new first chapter’s preferences. Preserve local overrides. Check Editorial columns before wide tables and on the final page.
- Use `Shared/src/diagnostics.rs` to check error or warning navigation, copying and separate text reports in each product. Recheck the list after changing the selected chapter, switching tabs or fixing an error.

### Inspect paragraph and page choices

Run `cargo test --locked -p ark-desktop --lib -- paper::prose:: paper::breaks:: paper::book::` after changing paragraph reuse. Writer and Binder tests compare publication and a reused preview with a composition that disables line and chapter reuse, including reuse between trials. They check break costs, source positions, destinations, layout reports and preview pixels. In `prose.rs`, the key includes the full text, run boundaries, emphasis and relative source ranges. In `breaks.rs`, measure the original lines and adjust source offsets only when placing a chosen variant. Its final letter spacing can share the alternative line budget. Keep that budget separate from ordinary paragraphs so that a long document can still reuse its base measurements.

For headers, footers and contents numbers, run `cargo test --locked -p ark-desktop --lib -- paper::page_fields margin_`. In `Shared/src/paper/page_fields.rs`, the cache keeps shaped lines and ink bounds for resolved text. A preview shares them across edits in the same style and language. Publication uses only its own layout trials. Compare a preview and fresh output after editing chapter metadata, changing paper size and crossing the ten-page boundary in both directions. Check that each page still resolves its own fields and reports the first overlap.

For Binder, run `cargo test --locked -p ark-desktop paper::book` and `cargo test --locked -p linje-binder book_performance`. In `Shared/src/paper/book.rs`, an open preview can reuse the body of a single-column chapter that starts on an empty page and contains only ordinary paragraphs and headings. The cache compares text, formatting, source positions, heading numbers, settings and the selected line breaks. Notes, column balancing and positive page fill disable reuse for the book. The compositor still evaluates whole-book trials, resolves page numbers, running fields and destinations and rebuilds the contents. Always check an edit that moves later chapters in each direction against a fresh publication. Publishing uses full pagination.

In `Shared/src/paper/`, start with `blocks.rs` for placement and `lookahead.rs` for the space reserved before placing headings and introductions. `endings.rs` limits how far ahead to measure short closing sections. `paragraphs.rs` defines line counts for paragraph breaks. `lists.rs` measures each list once at its current width and reuses its lines during placement. Check two adjacent lists near a page boundary with `cargo test --locked -p ark-desktop adjacent_lists`. The first list should fit independently of the second, with the first nested item kept next to its parent. The lists share a footnote separator only within the same flow. `footnotes.rs` measures the space for new references and carries unfinished notes into the next column or page. Both local trials and whole-section plans check the final line endings and hyphenation in `Placement::permits_reflow`.

Run `cargo test --locked -p ark-core composition::` and `LINJE_TRACE_BREAKS=1 cargo test --locked -p ark-desktop editorial_ -- --nocapture`. In one column `Shared/src/paper/fine/relations.rs` scores structural links. `rhythm.rs` measures the section and replays the proposal. `Shared/core/src/composition.rs` compares up to 128 pieces per page across at most 16,384 pieces per section. Check the first break in the five-page regression, both list edges, explicit line spacing and image widths. Compare the estimated page plan with the remeasured cost and check that a cached preview matches a fresh composition after edits. The search stops at forced breaks and falls back to ordinary pagination for unsupported sections. Editorial columns use local opening rules and the column balancer. Test Writer and Binder with the same source. Check a forced break between a question and its answer, an automatic image beside a caption, and a locked image in preview and PDF.

Run `LINJE_TRACE_BREAKS=1 cargo test --locked -p ark-desktop fine_tuning_brygga -- --nocapture` on macOS to reproduce the short ending and the 20-paragraph test at every slider combination. Use `cargo test --locked -p ark-desktop paper::breaks` on either platform to check candidate boundaries, shaping and cache reuse. The trace goes to stderr and omits text and paths. A new local best can still lose at the page or section check. Compare the block index, tracking delta in thousandths of an em, line count, final width fraction, cost and rejection reason. A `column-gap` rejection retries a paragraph that crosses two columns with its best remaining alternative. Check the first change in page, column or line breaks against Writer’s feedback. Compare an indented opening, a short email address, a long URL and a linked label in preview and PDF. Fill scores include column gaps and reserved note space and use squared points. Paragraph scores use line units.

`Shared/src/paper/breaks.rs` searches ordinary space boundaries in eligible left-to-right prose. Both platforms use the workspace's Unicode line, grapheme and bidi checks. Candidate widths come from Core Text offsets or shaped glyph advances on Windows. The native shaper measures each proposed line again. `fine.rs` compares these variants with the original and spacing trials, then checks the reflowed document. Writer’s `inspect_layout` reports each text line’s `tracking` and `automatic_hyphen`. Compare source offsets, preview and PDF text after an edit before a reused paragraph. Verify the first reference and printed number on both sides of a note restart. `notes.rs` retries repeated pagination states with fixed marker widths and blocks inconsistent PDF or print output.

### Check standalone use

Test on a machine without the other apps. On macOS, moving a sibling alone may leave a registered copy available. In Writer and Binder, enter a cover title and choose **Design in Linje Layout**. Cancel the alert and the PDF picker separately. Check that the title remains editable. Select a matching PDF and confirm it in the original form. In Binder, test **New document**, **Edit in Linje Writer** and editing temporary files. Reveal the folder or file and verify that no file was created or overwritten. On Windows, cancel **Locate app…**, reject a different executable and try the correct one. Verify that a missing Layout insert blocks book export with a localised message while PDF and Solve inserts still work. Background rendering and MCP must never prompt.

## Local checks and optional GitHub Actions

Run the applicable checks locally for each change. Use `./test.sh` and `./build.sh` on macOS and `.\BYGG.cmd -Eksempler` on Windows. Local tests, builds and packaging work independently of GitHub Actions.

Choose regression checks in proportion to the affected code, dependencies and risk, including other products and platforms when shared behaviour changes. Use isolated fixtures, copies of example documents or synthetic documents throughout testing. Build and test scripts must not touch actual user documents or register MCP servers.

Report routine checks and any remaining gaps with the change. Record significant verification milestones, performance measurements, platform checks and release verification in this file. Include the date, revision, platform, binary source where applicable, scope, results and outstanding manual checks. Keep historical results tied to the tested revision.

Open **Actions → Linje → Run workflow** and select the branch. The default runs both platforms. Where the platform selector is available, choose **Windows** or **macOS** for a focused check. The workflow in `.github/workflows/linje.yml` starts only on manual dispatch. Pushes and pull requests do not start it. The jobs run the local scripts with read-only repository access and publish no packages. Native window and printer checks still require a desktop session.

### Workspace output and safe cleanup

Use `target` for reproducible build output, `dist` for verified distribution packages and `local` for private material. After build, test or release work, retain any evidence needed to investigate failures or explicitly requested by the user, then remove only the task's finished temporary output (such as screenshots, sample exports, logs, extracted archives and temporary tools). Prefer a dedicated scratch directory for that output. Keep temporary package inspection outside `dist`.

Measure the workspace and its project-owned `target` before finishing a build, test or release task. Keep the cache between routine edits while it stays below 6 GiB. After a verified release or when `target` reaches 6 GiB, inspect the cache for safe cleanup:

1. From the workspace root, run `cargo metadata --locked --no-deps --format-version 1`. Inspect both Cargo output directories (`target_directory` and `build_directory`); confirm that both resolve to this workspace's own `target`. Never follow a redirected or symlinked directory or assume that an external cache belongs to this project. If either directory cannot be established safely, stop cache cleanup.
2. Review `cargo clean --dry-run`. Verify that the proposed output is reproducible, contains no requested deliverables or diagnostic evidence that must be kept, and is not being used by a build, editor check, test or running app.
3. Only if those checks are satisfied, run `cargo clean` from the workspace root. Recheck workspace and build-output size and Git status. If cleanup is unsafe or uncertain, remove only your own finished scratch work and report what remains.

Never use a blanket `git clean` or delete unknown files based on age or ignore rules. Leave source, Git metadata, private files and drafts, credentials, signing material, requested deliverables, verified packages and caches outside the project untouched. Do not remove existing verified packages in order to create a clean test directory; use an isolated checkout or staging area instead.

### Dependency security

Install the audit tool with `cargo install cargo-audit --version 0.23.0 --locked`. Run `python3 packaging/test_audit.py` and `python3 packaging/audit.py` at the workspace root. The audit fetches the RustSec database and checks the local lockfile. It requires network access. Regular builds do not require this tool.

The separate **Dependency security** workflow runs weekly on the default branch, on manual dispatch and on dependency or audit changes in pull requests and pushes to `main`. It uses a Linux runner with read-only access. It checks the full lockfile against Cargo's dependency graphs for Apple Silicon, Intel Macs and Windows x64, including build dependencies, tests and optional features. Vulnerabilities and unsound dependencies in those graphs fail the check. Review maintenance warnings, yanked packages and findings for other targets in the log. The workflow does not run desktop applications or publish packages.

On 31 December 2026, running the workflow commands with cargo-audit 0.23.0 and RustSec database `3231c6234` reproduced both blocking findings from [audit run 4](https://github.com/StTvKi/Linje/actions/runs/52824958374) at `f07083e`. The same checks at `9227cba` found no vulnerabilities in the lockfile and no blocking findings across 316 desktop packages. The remaining maintenance warnings for zbus_names, zvariant and zvariant_derive were outside all three desktop graphs. The checks and their blocking rules were unchanged.

### Build paths in distribution packages

Use `./build.sh` or `.\BYGG.cmd` to create packages for sharing. Both scripts use [the release helper](packaging/release.rs) to replace local home, workspace and Rust toolchain paths in compiler output. They check the executable extracted from each ZIP for remaining build paths before installing the package in `dist`. If the check fails, review custom Rust flags and dependencies that embed absolute paths. Direct `cargo build` commands skip these packaging steps.

## macOS 13 or later

Install Xcode Command Line Tools and Python 3. Build one application or run `./build.sh` for all four.

```sh
rustup component add rustfmt clippy rust-docs
./test.sh
"./Linje Writer/build.sh"
"./Linje Binder/build.sh"
"./Linje Solve/build.sh"
"./Linje Layout/build.sh"
# After building all four
python3 packaging/test_mcp.py
"./Linje Layout/tests/verify.sh"
# In a macOS desktop session
"./Linje Layout/tests/panels.sh"
```

The test script checks documentation links, product descriptions, versions and bilingual help before running formatting, Clippy and locked tests. Run `python3 -B packaging/test_documentation.py` from the workspace root for the documentation checks alone. When adding file references, also check the [Windows source transfer](#windows-source-transfer). For focused checks use `cargo test --locked -p linje-writer`, `cargo test --locked -p linje-binder`, `cargo test --locked -p linje-solve`, `cargo test --locked -p linje-layout` or `cargo test --locked -p ark-desktop -p ark-core`.

For development, start the app from the workspace root. Auto Save can change sample files opened directly from the repository. Use the built-in examples or a temporary copy when editing.

| App | Launch | Try an example |
| --- | --- | --- |
| Writer | `cargo run --locked -p linje-writer` | **File → New from Template… → Decision Brief** |
| Binder | `cargo run --locked -p linje-binder` | **Help → Create Example Folder…** creates copies of the [example chapters](Linje%20Binder/examples). Choose a temporary location. |
| Solve | `cargo run --locked -p linje-solve` | **Help → Open Example Notebook** opens an unsaved copy of [Studio.solve](Linje%20Solve/examples/Studio.solve). |
| Layout | `cargo run --locked -p linje-layout` | **File → Open Example** opens an untitled copy of the [tour](Linje%20Layout/examples/Tour.layout). |

Each build verifies its version, signature and extracted archive. The macOS installer keeps the existing app directory in place in synced folders and swaps its signed Contents directory atomically. Rebuilding unchanged output preserves both the app and its ZIP. Numbered copies found during a build are preserved under `target/previous.*` with a `.previous` suffix.

Before replacing a changed app in `dist/macos`, save your work and quit that copy. Stop any MCP servers launched from the same bundle. Removing a running executable can prevent macOS from opening the file dialog the next time you save. The installer uses the system `lsof` to check the executable before and after the swap. If it detects a running copy, it preserves the previous app and ZIP. Quit that copy and repeat the build. A separately installed copy in Applications can stay open.

Test `dist/macos/Linje Writer.app`, `dist/macos/Linje Binder.app`, `dist/macos/Linje Solve.app` and `dist/macos/Linje Layout.app` directly. To install or update one application, quit it, extract its matching ZIP outside the build folder and copy the app to Applications. The bundles are built for the host architecture, ad hoc signed and unnotarized. Keep the verified ZIP for distribution since synced directories may add Finder metadata to a loose bundle.

### Application icons

Writer uses gold, Solve uses green, Binder uses violet and Layout uses navy and teal. The window, About dialog and Binder welcome screen use the 1024 × 1024 PNGs. Writer keeps its artwork in `Shared/assets`. The other apps keep theirs in their own `assets` directories. Both macOS and Windows use a separate `-16.png` drawing at 16 pixels to keep the strokes distinct.

Edit [the icon drawings](packaging/Icons.swift) and run both commands from the workspace root on macOS. Check the large and small PNGs on light and dark backgrounds. Commit the PNGs and Windows ICO files together. The macOS build packages the ICNS files and verifies both drawings in each bundle.

```sh
swift packaging/Icons.swift
python3 packaging/make-icons.py
```

### Sidebar icons

Linje Layout defines the proportions, corners, lettering and action marks in `Shared/src/sidebar.rs`. Draw calculation symbols in `sidebar/symbols.rs`. Reuse an existing icon for the same action. Keep input, shortcuts and translated labels in each application. Leave space at the lower right for the add or edit mark.

Run the following in a desktop session to compare the production artwork in equal 64-point cells. Include new variants in `Shared/examples/sidebar.rs`. Check the sheets at normal size and magnified, then check the actual panels at the same display scale, including compact windows and active editing.

```sh
cargo run --locked -p ark-desktop --example sidebar -- target/sidebar-light.png
cargo run --locked -p ark-desktop --example sidebar -- target/sidebar-dark.png --dark
```

### Linje Writer DOCX development

Linje Writer and Linje Solve create an editable [WordprocessingML document](https://learn.microsoft.com/en-us/office/open-xml/word/structure-of-a-wordprocessingml-document) from Markdown blocks or calculated notebook rows. The writer in `Shared/src/docx.rs` uses the existing language, metadata, page geometry and field resolution rules. The in-memory ZIP writer in `Shared/src/zip_store.rs` is also used for Binder source archives. The existing `crc32fast` dependency supplies the entry checksums. DOCX export requires no office installation and makes no network requests. Solve embeds charts as PNGs and respects the notebook’s precision and formula visibility.

`Shared/src/docx/styles.rs` maps the shared document style, print palette and body metrics to Word paragraph and character styles. Table cells share the row colours with preview and PDF. Check the seven `Style *.docx` samples in Word and Pages. Compare heading levels, paragraph indents, quote borders, table bands, callouts, code and footnotes. Change a paragraph style and a table cell, save and reopen. Check the four former style names on import and verify that the next save uses a current style. Keep the original single-column Editorial distinct from `editorial_v2`. Expect one column, square callout corners and font substitution when the named family is unavailable.

The [inline pictures](https://learn.microsoft.com/en-us/office/open-xml/word/how-to-insert-a-picture-into-a-word-processing-document) in `Shared/src/docx/media.rs` use local pixels and an immutable snapshot of approved downloads. The writer encodes one PNG per source without the original metadata. The document, footnotes and endnotes own their image and hyperlink relationships separately. Each placement has a unique drawing ID. Use the same size limits and caption detection as preview. Protect the source Markdown and every local image from replacement through a destination alias.

Mermaid blocks use the diagram editor’s local renderer on light paper and share the image size limits and relationship numbering. Open `Diagrammer ø.docx` and check the return arrow, the two sequence messages, the pie legend with amounts and percentages, the Gantt milestone and the horizontal bars with a target line. In Pages 14.5 the original four PNGs and descriptions survived re-export. Check the fifth image and its description in Pages and repeat the full check in Word. Check that the diagram type follows the document language, the descriptions omit comments and hidden IDs, and repeated diagrams reuse one PNG. Invalid blocks must report the editor’s Mermaid diagnostic before the save dialog.

`Shared/src/docx/equations.rs` maps the preview expression tree to [Office Math](https://learn.microsoft.com/en-us/dotnet/api/documentformat.openxml.math.officemath). Check `Formler ø.docx` for two inline expressions, five centered equations, two table cells, a link and a footnote. In `Energi.docx`, check the equation in the heading and cached contents, plus both note parts. Pages 14.5 kept all eleven Office Math objects in `Formler ø.docx` on re-export. It omitted the equation in the regenerated contents of `Energi.docx` while keeping it in the heading. In Word, change a fraction denominator and a matrix cell, save, reopen and verify both changes. For XML checks use the Transitional schemas from [ECMA-376 Part 4](https://ecma-international.org/publications-and-standards/standards/ecma-376/) with the W3C XML namespace schema. Process markup compatibility before validation and check the Word 2010 checkbox states against the fallback symbols separately.

In Linje Writer, the main export button writes standard PDF. The arrow offers the same PDF profiles and DOCX as the File menu. Test both halves, Escape, a narrow window and the empty-document state. Keep Linje Solve’s Markdown actions separate.

`Shared/src/docx/numbering.rs` maps list identities from the two Markdown parsers to [Word numbering properties](https://learn.microsoft.com/en-us/dotnet/api/documentformat.openxml.wordprocessing.numberingproperties). In `Lister ø.docx`, check that numbering starts at 4, continues through 6 across bullet lists and restarts at 1 after the break. Both numbered sublists must read 1, 2. In Word, insert and delete an item, check that following numbers change and toggle both [task checkboxes](https://learn.microsoft.com/en-us/dotnet/api/documentformat.openxml.office2010.word.sdtcontentcheckbox?view=openxml-3.0.1). Save and reopen to check the new states. In other readers check the visible checkbox symbols.

`Shared/src/docx/structure.rs` builds the title page and optional contents section. The TOC field caches linked headings and requests [field recalculation on open](https://learn.microsoft.com/en-us/dotnet/api/documentformat.openxml.wordprocessing.updatefieldsonopen). Only the destination application can supply final page numbers. Check `Rapport ø.docx` for a title page, separate contents, repeated headings, filtered levels, distinct running fields and continuous page numbers. In `Shared.docx` check first-level headings and first-page running fields when contents share a page with body text. Open `Kapitler.docx` and `Smal.docx` in Pages and Word. Check the right-aligned numbers across six levels, long headings and narrow margins. Wait for Pages to calculate the entries before exporting a PDF for inspection. Keep the contents entries at 10 pt Times New Roman with a right tab 2 pt inside the text area. In Pages 14.5 both samples showed right-aligned numbers after recalculation. Changing the entry font can wrap numbers onto a separate line. The final field paragraph must have no indent. Pages can otherwise shift the entire table by the last heading’s indent and wrap every number onto a separate line.

`Shared/src/docx/notes.rs` writes separate note parts, [endnote settings](https://learn.microsoft.com/en-us/dotnet/api/documentformat.openxml.wordprocessing.endnotedocumentwideproperties?view=openxml-3.0.1) and NOTEREF fields with saved labels. Check `Fotnoter.docx`, `Sluttnoter.docx` and `Kapittelnoter.docx` in Word and Pages. Chapter endnotes should precede the next level-one heading, with no duplicate page break. Pages merged continuous sections in import tests, so note boundaries use next-page sections. For `Blandede noter.docx`, check distinct sequences and links in Word and refresh cross-references after editing. [Pages supports a single note type](https://support.apple.com/guide/pages/tanbb3f4cb/mac) and merged the series in this sample. In `Notebilder.docx` check that the body and both note parts resolve the same embedded image.

The macOS test script and Windows workflow run `python3 -B packaging/test_docx.py "$ARK_DOCX_SAMPLES"` on fresh Writer and Solve samples. In `Solve kurs ø.docx`, check the result column, footnote, author field and three distinct chart images. The offline check reads the ZIP entries, XML, content types, relationship targets, picture IDs, bookmarks, links, styles and note references. This checks the package structure. Schema validation and application tests are separate.

Open `Feltarbeid ø.docx` and `Feltarbeid med tekstnoter.docx` after field updates. Both should have a title, contents and two chapters. Check the two Resultater entries, a calculated total of 91, two separate tables, equations, a diagram, a caption, checkboxes and three footnotes. Both samples produced four pages in Pages 14.5. Pages omitted the reference in the Avvik cell and its note in the first sample, including on re-export. In the second sample, with the reference below the table and continuous numbering, Pages kept all three notes. Verify both in Word, including the repeated reference back to the first chapter.

Run `cargo test --locked -p linje-writer -p linje-solve docx`. To keep a sample for inspection, set `ARK_DOCX_SAMPLES` to an existing empty temporary folder. Test the ZIP and parse the XML parts. Check the core properties namespace separately from the package relationship type. Only the latter contains `/relationships/`. In `Havet ø.docx` check three pictures sharing one PNG, two captions, a decorative image and a linked footnote. In `Kilder.docx` resolve the same image from the body and a footnote. Check that image paths and download addresses are absent. Check relationship targets, footnote IDs, heading bookmarks, table cells, paragraph styles, language, page fields and escaped text. On macOS use `textutil -convert txt -stdout` with the sample path to check body text independently. Verify cancellation, an externally changed destination and unsaved edits. Open, edit and resave in Word on each platform before claiming interoperability. These manual checks are pending.

## PDF metadata and export checks

Linje Writer and Linje Solve store optional `pdf_metadata` in their existing page settings. Binder resolves per-document and combined publication fields separately. Linje Layout reads literal `pdf` properties in Defaults. Quartz and Krilla still draw the pages. Shared/src/pdf.rs uses the workspace's locked lopdf library to write one set of properties, XMP and catalog language on both platforms. The exporter reopens the resulting bytes and checks page count, geometry, content references, metadata and font resources before the normal checked write. The MCP integration test parses the XMP independently. This is a structural check without PDF/A, PDF/UA or PDF/X certification. Check standard, archive and print output independently and exercise the relevant individual, batch, book, cover and MCP paths. Keep export profile and format choices local to the current export. Keep independent validators outside the distributed runtime.

#### Revision and XMP compatibility

`ark:Revision` uses the stable namespace `https://github.com/StTvKi/Ark/ns/1.0/`. Neither a network request nor a hosted schema is needed. A repository rename or an app release leaves the identifier unchanged. An empty value omits the property. A nonempty value is written to Info as `Revision` and to XMP as `ark:Revision`. Binder can supply a controlled chapter revision. Combined publication metadata has its own scope. A literal version in prose remains independent. Test `{pdf.revision}` in headers and footers against the individual PDF properties. Check the saved Binder control values in Linje Writer and current control tables in Binder, then verify two distinct chapter revisions in one book without either value leaking into the book metadata.

For PDF/A-2b, `archive.rs` adds a `pdfaExtension:schemas` declaration for the property when present. Its prefix is `ark`, property name `Revision`, value type `Text`, category `external` and description `Document revision`. Keep the declaration synchronized with the XML writer and verify the final packet independently. A namespace binding alone does not describe the property. Declare every custom property actually used in a PDF/A-2b file in its embedded XMP extension schema. Before introducing another profile, review its applicable standard. See the [PDF Association’s PDF/A-2 guidance](https://pdfa.org/resource/iso-19005-2-pdf-a-2/).

Use `cargo test --locked -p ark-desktop pdf::` to exercise metadata escaping, omitted fields, revision declarations, structural checks and profile changes. Include empty values, escaped characters, Unicode and the sequence regular PDF, PDF/A, then regular PDF again to check profile isolation. Inspect a saved PDF after packaging as well. Check catalog language and title display, matching creation and modification dates and producer, outline parent pointers, annotation targets and search results. On macOS also check text after spaces and ligatures inside translucent Linje Layout boxes.

### PDF/A-2b export

The File menu offers a separate archive export. Keep regular PDF as the default for printing, preview and cover handoff. All four MCP servers accept `pdf_a: true` in `export_pdf`. Binder also accepts it in `publish`. This flag is independent of document settings and revision checks.

`Shared/src/pdf/archive.rs` uses the bundled CC0 sRGB profile, adds the PDF/A identification and revision schema to XMP, and checks the saved representation before writing. The apps have no Java dependency. For independent local validation after packaging, set `ARK_VERAPDF` to the absolute path of the [veraPDF CLI](https://docs.verapdf.org/cli/validation/) and run `python3 -B packaging/test_mcp.py`. It checks fresh output from all four apps, including a mixed book on macOS. Run `verapdf -f 2b --format text` with additional sample paths to check other cases. Review images at high zoom because the archive profile disables interpolation.

### PDF/X-4 print export

Choose a CMYK output profile from the print provider for each job. The export uses the current page size as TrimBox, retains searchable text, removes interactive link annotations and embeds the selected output intent. Uncalibrated RGB uses the bundled sRGB source profile. This workflow leaves separation to the print provider. It adds no bleed, crop marks or trapping.

The profile reader checks the CMYK printer header, tag boundaries and both conversion directions. Complete tags can share storage. For ICC v4 mAB and mBA tables, check curve counts and types, matrix bounds, channel dimensions, sample precision and grid size before export. See the [ICC profile format](https://archive.color.org/specification/ICC.1-2022-05.pdf#page=71). These checks cannot establish how accurately a profile describes a press.

For local MCP export, set `pdf_x_icc` to a visible .icc or .icm file in the workspace. Use it with `export_pdf` or Binder `publish`. It cannot be combined with `pdf_a: true`. The profile is only read for the current job. The apps never send it to an external service.

Before writing, Linje reopens the print copy and checks the output profile against the selected bytes, the default RGB space in each resource dictionary, and ICC channel counts for direct colour spaces in resources, images and transparency groups. Check that the page has the requested physical size and that cropping, rotation or scaling do not change it. With the system test profile, the packaged MCP tests render the Linje Layout layer fixture through PDFKit and check colours inside the transparent overlap. The tests also exercise fixed inserts in a Binder book.

For desktop export, keep the advisory report and the exact verified bytes together until the user accepts or cancels. Run the preflight on the same reopened PDF after the blocking checks. Before writing after review, recheck the relevant source and destination revisions. Exercise cancel, skip, source changes during review, destination races and per-file consent in batches. Binder reviews a book as one PDF. The regular PDF and PDF/A paths have no print prompt.

For a saved print copy, local MCP clients can read `pdf_details.preflight` through `inspect_pdf`. The export itself is noninteractive. `image_placements` counts drawn images including repeated uses. `minimum_ppi` uses the lower resolution along the two transformed image axes, rounded down. The default `advisory_ppi` of 300 is a review aid. `low_ppi_pages`, `transparency_pages` and `incomplete_pages` use one-based page numbers. A null minimum indicates that no image was measured. Check incomplete pages manually.

The scan follows page and Form XObject transforms, including inline images where decoded. It samples colour selections and image colour spaces and flags common transparency operations. It does not simulate overprinting, trace every mask, pattern or glyph, or assess image sharpness. The scan limits decoded content to 8 MiB per stream or page, 64 MiB overall, 16 nested forms and 16,384 form visits. A page that exceeds the scan limits receives an incomplete result.

Compare a print copy against a previous print copy with the same output intent, reader and proof settings. A regular PDF can render differently in a colour-managed reader.

For saved files, `inspect_pdf` reports `pdf_details.print` when it finds a PDF/X version in Info or a PDF/X output intent. The report distinguishes the version claim from the number of PDF/X intents. With exactly one intent, `output_condition` is its identifier. Linje uses the profile filename without the extension. Compare `profile.sha256` with the original ICC file. A null profile means the embedded bytes could not be identified or read within the 32 MiB limit. The `supported_cmyk` flag checks the channel count and the same ICC structure accepted for export. Counts of explicit TrimBox and BleedBox entries describe page geometry. They cannot show whether artwork extends beyond the trim edge.

Run `python3 -B packaging/test_mcp.py` on macOS using the system Generic CMYK test profile, or set `ARK_CMYK_PROFILE` to an absolute test profile path. Verify output with a PDF/X-4 preflight tool and the printer's own requirements before printing. The local checks cover structural properties and profile embedding. They do not certify ISO conformance or check ink limits and print quality.

### PDF text extraction

All export profiles preserve existing Unicode assignments. On macOS, Quartz may give alternate digits their own font subset. For a gap in a recognized single-byte TrueType map, Linje uses a single printable ASCII character from a marked ActualText span only when the observed uses agree. Ambiguous codes stay unmapped. For simple MacRoman fonts, the shared PDF finalizer generates one single-byte map per file, including fi and fl as letter sequences. For Identity-H fonts with a supported Adobe character collection, it embeds one [Adobe PDF mapping resource](https://github.com/adobe-type-tools/mapping-resources-pdf/tree/master/pdf2unicode) per collection in use. To regenerate `Shared/assets/Adobe-*-UCS2.cmap.z`, run `python3 packaging/prepare-cmaps.py /path/to/pdf2unicode` with the versions listed in `legal/THIRD-PARTY.txt`. The script splits destination ranges at byte boundaries for readers that increment only the final byte, preserving the mappings and notices before compression. The version limits in `Shared/src/pdf/unicode.rs` correspond to the supplements in the resources. Keep the original notices in the streams and the distribution notices in sync.

Run `cargo test --locked -p ark-desktop pdf::` and compare the exported font samples in PDFKit and a second PDF reader. Check Norwegian letters, ligatures and multilingual text. The MCP `inspect_pdf` field `fonts_without_to_unicode` reports missing or empty streams only. A stream may cover just part of a font, and a reader may extract some text without a map.

Review veraPDF stderr alongside its XML report. In the macOS style and font samples, Quartz can embed a PingFangSC-Regular Type 1 subset that triggers an incorrect CharStrings count warning. Match the stream object number to the FontFile entry and compare the affected text, glyphs and embedded subset with the baseline. Track this separately from heading rule failures. A passing rule check alone cannot settle a font parser warning.

After generating the font and style samples below, run the following commands with a fresh control directory.

```sh
swift Shared/tests/inspect-pdf-fonts.swift --check-samples target/fonts target/styles target/quartz-controls
verapdf -f ua1 --format xml -r target/quartz-controls > target/quartz-controls.xml
```

The check uses PDFKit to search, select and extract Japanese and Chinese text. It also generates two untagged PDFs directly with Core Text and Quartz, outside Linje. Use those files only to compare font parser diagnostics. On the test Mac, veraPDF 1.30.4 emitted the same warnings for both controls and the corresponding Linje subsets. PDFKit and MuPDF returned the expected phrases. This isolates the warning from Linje’s postprocessing. Leave the font program and existing Unicode assignments intact. Check other readers independently.

### PDF reading order

The shared page model and Linje Layout carry source heading levels and line continuations into PDF export. In `Shared/src/pdf/structure.rs`, the finalizer assigns H1–H6 by the number of open ancestors plus one. A new heading closes equal or deeper source ranks. Keep this path across pages, columns and boxes. Generated title pages and contents headings stay outside the source path. Tag their headings at the resolved level of the next body heading, or H1 if none follows. Check consecutive inserts before a nested section and before a new chapter. Keep source ranks for typography, contents filters, numbering and destination names. Check repeated siblings, a first H3, wrapped headings and skipped levels in both directions.

The shared bookmark model uses top-left page coordinates. Both renderers request XYZ destinations with the current zoom. On macOS, the finalizer converts only the 1 × 18 pt FitR markers written by the Quartz outline helper. Linje Layout uses explicit Markdown headings, including headings inside translucent boxes. Run `"./Linje Layout/tests/verify.sh"` after packaging to check all 100 chapter destinations with PDFKit.

Quartz uses flat tags with page-local content IDs and a rebuilt parent tree. Krilla associates the line identifiers with groups in reading order. Run `cargo test --locked -p ark-desktop -p linje-layout --all-features tagged_pdf` and check the packaged apps with `python3 packaging/test_mcp.py`. The `tagged` field indicates structure presence only. Check heading navigation, column order and repeated margins with VoiceOver and NVDA on the target platforms. The shared PDF finalizer groups text by list depth, table row and column. Link tags point to the original annotations through OBJR and the parent tree. Check list nesting, table header announcements across pages and link names in the reader. Fixed PDF inserts retain their visual content only. Linje Layout groups translucent text boxes as one unit.

The final byte check follows /K in reading order and rejects skipped H1–H6 levels in Linje exports. The same traversal powers inspect_pdf. In pdf_details.headings, by_level contains six counts in H1–H6 order. level_jumps counts transitions to a rank more than one deeper. first_jump records the one-based heading index and the from/to ranks, with 0 before the first heading. A null report indicates an absent or unreadable tree. These diagnostics cover numbered headings and direct role aliases, without assessing whether the text is an appropriate heading.

For a diagnostic PDF/UA-1 check, run `verapdf -f ua1 --format xml -r target/current` on the samples. Linje does not declare PDF/UA conformance. Review unmarked content, glyph mappings and heading levels separately. Check the schedule dates and pie chart values for repeated text in MuPDF. Run `cargo test --locked -p linje-layout image_alternatives` for standalone images, decoration, legacy files and captions. In a translucent Linje Layout box with text, the page tag owns the text and the Form marks the image draw separately. Check the Figure’s MCR, Form StructParents and parent tree in the exported file. Verify that Markdown image descriptions are attached to figures, empty descriptions mark decoration and separate captions remain readable.

For display equations, use the linear expression as the Formula element’s Alt label. Keep ActualText on the inner Span and point its page’s parent tree entry at the content owner. Inline expressions stay in their paragraph. See the PDF Association’s [Tagged PDF Best Practice Guide, section on formulas](https://pdfa.org/wp-content/uploads/2019/06/TaggedPDFBestPracticeGuideSyntax.pdf#page=49).

### Manual screen reader tests

| Platform | Screen reader | Status for exported PDFs |
| --- | --- | --- |
| macOS | VoiceOver | Pending manual testing |
| Windows | NVDA | Pending manual testing |

Keep the two results separate. PDFKit accessibility objects, extracted text and validator reports provide useful evidence about the file. They cannot establish what users hear or how keyboard navigation works.

When a tester is available, open the saved PDFs in the target reader. Record the Linje build, source fixture, operating system, PDF reader and screen reader versions, commands tried, expected and observed speech, focus order and any blockers.

- In Linje Writer, navigate by heading, follow a note and return, and check that running margins stay silent. Check that a display equation is announced once and the symbols make sense. Try a Norwegian document with English menus.
- In Linje Solve, navigate a table across a page break and check that the right headers, values and units are announced together.
- In Linje Layout, follow columns and boxes in source order. Listen for the image description and separate caption. Check that decorative images stay silent.
- In Linje Binder, follow a link between chapters and return. Check the order around fixed inserts separately and record any content that cannot be reached.

### Read-only PDF documents in Writer

The optional shared `pdf-reader` feature uses PDFKit on macOS and Windows.Data.Pdf on a worker-owned MTA on Windows. Windows uses Hayro for selectable glyph positions with kurbo transforms. The reader uses quick-xml for bounded XMP metadata and lopdf for saved document properties and destinations. These readers are separate from MCP proof rendering, cover processing and export validation. A PDF tab never supplies a Markdown path to the editor, Auto Save, recovery or live sharing.

Run `cargo test --locked -p linje-writer pdf_reader` and `cargo test --locked --release -p linje-writer pdf_reader_first_page -- --ignored --nocapture`. The latter measures a local open in an existing test editor until the first page texture is ready. It excludes process launch and display presentation. Check a mixed-size PDF with rotated and cropped pages, a scan, a corrupt file and a PDF with links, bookmarks and Unicode metadata. Verify original bytes, tab and window routing, dark appearance, copy, navigation after zoom, printing, and a second export over an open file. Check that nested bookmarks on the same page select one entry at a time, folding a branch keeps the reading position, long entries wrap, and the full path and original font subset names remain available in narrow panels. Measure a normal Markdown launch and a PDF launch separately.

### Formula typography

The page renderer and the Writer tool preview use the original Latin Modern Math 1.959 font in `Shared/assets/latinmodern-math.otf` (SHA-256 `6075562b771f8b82f0c179e363389684f2dd09de30038269e2628e504bd7be0f`). The [upstream package](https://ctan.org/pkg/lm-math) includes a LuaLaTeX sample PDF for visual comparison. Keep the GUST Font License, manifest and package location in the third-party notices. The renderer uses the bundled font directly, without system registration or an external typesetter.

Run `cargo test --locked -p ark-desktop paper::formula` for glyph, spacing, placement and PDF checks. Compare [the 60 expressions](Shared/tests/fixtures/math.md) in Writer across the seven styles, including both columns of Editorial. Check the size of inline letters against the body, spacing around signs, script levels, fraction rules, radical joins, accents, large delimiters and the positions of integral and sum limits. Inspect the embedded font, Unicode maps and formula labels separately. Word uses editable Office Math and does its own layout.

### Rendering checks

```sh
cargo test --release --locked -p ark-desktop performance_baseline -- --ignored --nocapture
cargo test --release --locked -p ark-desktop file_watch_performance -- --ignored --nocapture
cargo test --release --locked -p linje-writer editor_performance -- --ignored --nocapture
cargo test --release --locked -p linje-writer preview_performance -- --ignored --nocapture
cargo test --release --locked -p linje-writer input_to_preview -- --ignored --nocapture --test-threads=1
cargo test --release --locked -p linje-writer typing_to_preview -- --ignored --nocapture --test-threads=1
cargo test --release --locked -p linje-writer source_resize -- --ignored --nocapture --test-threads=1
cargo test --release --locked -p linje-binder saved_chapter_book_refresh -- --ignored --nocapture --test-threads=1
cargo test --release --locked -p linje-writer long_paragraph_performance -- --ignored --nocapture
# macOS only. Run alone so other tests do not affect the process footprint.
cargo test --release --locked -p linje-writer long_paragraph_memory -- --ignored --nocapture
cargo test --release --locked -p linje-writer styled_source_memory -- --ignored --nocapture
cargo test --release --locked -p linje-binder library_performance -- --ignored --nocapture
cargo test --locked -p linje-binder language_and_date_formats -- --ignored
cargo test --release --locked -p linje-solve notebook_performance -- --ignored --nocapture
ARK_STUDIO_SAMPLES="$PWD/target/studio-samples" cargo test --locked -p linje-binder sample_documents_render_and_publish
ARK_STUDIO_SAMPLES="$PWD/target/studio-samples" cargo test --locked -p linje-binder overview_pages_in_every_style_and_orientation
ARK_TALL_SAMPLES="$PWD/target/tall-samples" cargo test --locked -p linje-solve styles_render_with_and_without_formulas
ARK_FLOW_SAMPLES="$PWD/target/flowcharts" cargo test --locked -p ark-desktop decision_with_return_arrow
ARK_STYLE_SAMPLES="$PWD/target/styles" ARK_FONT_SAMPLES="$PWD/target/fonts" cargo test --locked -p ark-desktop export_ -- --ignored
swift Shared/tests/inspect-pdf-accessibility.swift target/styles/Corporate.pdf
find target/styles target/fonts target/flowcharts target/studio-samples target/tall-samples -name '*.pdf' -exec swift Shared/tests/inspect-pdf-fonts.swift {} +
```

Run the measurements without concurrent builds. The Writer preview test edits the first of 1,000 paragraphs and measures pagination after parsing, the next UI frame and successive zoom steps separately. Use the long paragraph test to check the cost of opening a document without reusable paragraphs.

The input and book refresh tests simulate seven edits at each of three sizes with AccessKit enabled. Writer inserts a character in the middle of 120, 1,200 or 6,000 distinct paragraphs. Binder simulates returning to a book of 2, 20 or 100 chapters after a change to an unselected chapter on disk. The drivers poll the actual workers and time the first updated egui frame, including the Writer typing delay or Binder folder scan. They compare every page after the last edit with a fresh composition and time page jumps, scrolling, zoom and resizing separately. Frame timings cover CPU work through the first frame and exclude deferred redraws, operating system event delivery and GPU presentation.

Writer's `input_to_preview` spaces edits at least 250 ms apart. Use `typing_to_preview` to measure ten consecutive keystrokes at 60 and 120 ms intervals. Check the number of intermediate updates, input time and delay from the final keystroke to the updated frame. The test checks every page against a fresh parse and composition after each burst.

Writer also reports `open_ms` for replacing the current document with in-memory Markdown, including parsing and initial pagination before the first frame. The separate `compose_ms` times a fresh composition from the parsed blocks after the last edit. It excludes PDF encoding and file I/O.

On macOS, `input_to_preview` samples the process's physical footprint after opening, after the first editor frame and after seven edits with zooming and resizing. The last sample precedes the separate fresh composition. All three document sizes run in the same process. Use `styled_source_memory` for an isolated 500-page run with 32 edits. The second half adds zoom and width changes. Compare memory after warm-up and after the final edit.

Use `source_resize` to measure a continuous drag separately. It narrows the Writer window from 1,100 to 960 points in seven steps, checks the reading position in the AccessKit tree and continues until the rest of the source has finished wrapping. Run the test executable alone to measure process memory. On macOS, use the maximum resident set size in bytes from `/usr/bin/time -l` on the executable itself.

The macOS accessibility check reads PDFKit roles in a hidden window. It compares heading levels, order and names with the bookmarks and link names with the annotations. The five display formulas must expose their labels in order. It follows a bookmark at 75%, 125% and 200% zoom and checks the visible page and scale. It does not simulate speech. Compare samples with preview and print. Fonts, line breaking and Markdown parsing can affect pagination.

Before a rendering or dependency change, keep a local copy of the generated PDFs under `target/baseline`. Preserve the relative paths, including the PDFs from `"./Linje Layout/tests/verify.sh"` in a `folio` subfolder. Repeat the exports under `target/current` on the same Mac with the same fonts, input data and date. Run `swift Shared/tests/compare-pdf-samples.swift target/baseline target/current` to compare file sets, page counts, page labels, geometry, extracted text and rendered pixels at 144 dpi. The check also compares link rectangles, labels and targets, and the bookmark hierarchy and destinations. Changes to PDF metadata alone do not cause a mismatch.

## macOS verification

On 1 January 2027, Apple silicon builds on macOS 27.3 with Xcode 27.3 compared `aecc612` with `3d92146`. The packaged Writer and Binder apps returned identical layout reports in 330 cases covering 949 pages, including all seven styles, both pagination controls, local tracking and forced breaks. Across 83 PDFs from the four apps and shared tests, all 317 pages retained their geometry, labels, extracted text, bookmarks and 671 link annotations. Pixel changes on 101 pages were confined to underline areas, including raised footnote numbers. The fixture link to `#1-introduction` had no clickable target in either Corporate sample.

The preview and PDFKit ink comparison passed on 72 mixed pages at approximately 144 dpi and at widths of 600, 960, 1,200 and 1,600 pixels on underlined pages, retaining the one-pixel tolerance. The old renderer failed at 1,600 pixels. PDFKit checked 38 headings, 50 link names, five formulas and bookmark navigation at three zoom levels.

Three alternating optimized Writer test runs measured median time from isolated input to the first updated frame at 99.12 → 98.36 ms for 10 pages, 124.89 → 119.82 ms for 100 and 178.59 → 178.70 ms for 500. Packaged Writer screenshots showed Japanese, Chinese and Korean text in the source editor. In three launches per build the median peak footprint for this mixed document was 352.6 → 353.2 MiB. An intermediate build that copied entire font collections reached 434.9 MiB in one run. The final build maps only built-in macOS fallback files on demand. Coverage depends on installed fonts.

The four local builds passed signature, ZIP, MCP and screenshot checks. Windows passed release cross-target type checking on macOS. Native Windows execution, manual VoiceOver and physical print checks remain open.

On 1 January 2027, optimized Writer test builds on Apple silicon with macOS 27.3 and Xcode 27.3 compared `ba4a5b9` with `5d12f1d`. Both ran the same test drivers. Writer schedules a full preview after 80 ms for an isolated edit and 150 ms for edits less than 200 ms apart. Export and print still compose the current revision immediately.

The table shows median milliseconds to the first updated frame across three alternating runs without concurrent builds. Each run measured seven isolated edits and two bursts of ten keys. Burst times start at the final key.

| Pages | Isolated edit | Keys 60 ms apart | Keys 120 ms apart |
| ---: | ---: | ---: | ---: |
| 10 | 198.84 → 98.91 | 192.13 → 170.01 | 195.66 → 168.62 |
| 100 | 225.78 → 127.52 | 231.87 → 202.88 | 237.77 → 211.81 |
| 500 | 301.33 → 178.78 | 306.20 → 257.74 | 318.03 → 281.29 |

At 60 ms no intermediate preview completed. At 120 ms the updated build showed at most one intermediate preview. An earlier trial with a 150 ms grouping interval sometimes completed nine on 500 pages. The isolated input frame alone rose from 5.90 to 10.05 ms at 100 pages and from 32.45 to 32.63 ms at 500 pages. Peak resident memory was 976 → 971 MiB for isolated edits and 999 → 998 MiB for bursts. Every final preview matched a fresh composition. A separate test delayed a stale parser reply across an edit and checked both export during the delay and export after layout.

Writer layout reports matched across 175 combinations of style, page fill and fine-tuning (500 pages) at `edf8a77`, `1904212`, `ba4a5b9` and `5d12f1d`. In 120 additional documents (331 pages), three list cases differed between `edf8a77` and `1904212`. None changed between `1904212` and `ba4a5b9`. Balancing occupied columns before a section turn at `352b99e` changed 14 Editorial pages while preserving page counts, text lines, tracking values and source offsets. Tests also switched both sliders while reusing a preview and compared local spacing overrides, including zero, with uncached layout.

Of 179 pages in 7 Writer and 21 Binder PDFs, two Editorial pages changed visually from `ba4a5b9`. Both had more even columns. One automatic spacing change of 0.1% shifted a link rectangle by less than half a point. Extracted text and all 588 link and 196 bookmark targets matched.

On macOS with the `pdf-reader` feature, tests compare preview ink directly with the exported PDF rendered by PDFKit at approximately 144 dpi, allowing a one-pixel fringe. All 72 mixed-content pages across the seven styles on portrait A4 and landscape A5 passed. Extra checks at 1,200 and 1,600 pixels wide found a difference of about a point in the vertical position of one Literary link underline. The same difference occurred at `1904212`. Text and page breaks matched. PDFKit accessibility checks covered 38 headings, 50 link names, five formulas and bookmark navigation at three zoom levels.

The four local macOS builds passed signature, extracted archive and MCP checks. The packaged apps reproduced all 295 Writer layout reports, 21 Binder reports and 179 reference PDF pages from the corrected build. Screenshot review included the corrected list in Writer and all four app windows. Some Japanese characters still appeared as boxes in the source editor and rendered correctly in the sampled PDF. Windows passed release cross-target type checking on macOS. Native Windows testing, manual VoiceOver and physical print checks remain open.

On 1 January 2027, local optimized test builds on Apple silicon with macOS 27.3 compared `188f80a` and `c30629f`. Writer and Binder defer source offset adjustments until placement, compare complete paragraph keys in one buffer and reuse final spacing for selected break patterns. In an intermediate build (`6ed94b0`), storing those lines alongside ordinary paragraphs slowed 500-page Writer layout to 47.46 ms. Charging them to the existing alternative line limit protected the base measurements without increasing either limit.

The table reports the median of three runs of seven edits per size and revision, alternating builds without concurrent compilation or profiling. Writer total includes the 180 ms typing delay. Binder total includes the folder check. Both include the first updated frame.

| Pages | Writer layout, ms | Writer total, ms | Binder update, ms | Binder total, ms |
| ---: | ---: | ---: | ---: | ---: |
| 10 | 4.60 → 3.77 | 199.50 → 197.12 | 1.67 → 1.58 | 5.31 → 5.13 |
| 100 | 18.79 → 12.13 | 227.57 → 222.35 | 6.10 → 5.72 | 11.09 → 10.64 |
| 500 | 42.86 → 38.21 | 300.07 → 297.33 | 28.71 → 26.55 | 41.24 → 38.80 |

Writer layout improved more than end-to-end latency. Its first updated frame at 500 pages took 23.73 → 24.36 ms. Peak resident memory across the full run was 971 → 977 MiB for Writer and 536 → 534 MiB for Binder. In a separate 32-edit Writer test with zoom and resize, the final physical footprint was 602 → 580 MiB. Both runs stayed within the test's growth limit. Separate Xcode 27.3 Time Profiler runs recorded 112 → 65 samples in `paragraph_lines` and 66 → 45 in `expand_lines` during Writer preview updates. These samples can overlap.

Preview and fresh publication matched across all 610 pages per application in each run. Separate tests compared scores, source positions, destinations, layout and preview pixels against compositions with line and chapter reuse disabled. Local macOS packages produced identical Writer layout reports across 175 style and pagination combinations (500 pages) and identical Binder reports (91 pages). The Swift comparison at `0a81cb1` found no differences across 7 Writer and 21 Binder PDFs (179 pages), including text, geometry, pixels at 144 dpi, page labels, 588 link annotations and 196 bookmarks. Three altered copies confirmed detection of changed internal, external and bookmark destinations with unchanged pixels.

All four macOS apps passed signature, archive and MCP checks. Screenshot review covered each app and selected pages in Editorial, Literary and Technical. Writer still showed missing glyphs for some Japanese characters in the source editor. They appeared in the sampled PDFs. Windows passed cross-target type checking on macOS. Native Windows execution, manual VoiceOver checks and physical printing remain open.

On 1 January 2027, local optimized Writer and Binder test builds on Apple silicon with macOS 27.3 compared `0fa7980` and `ad1fc6c`. Headers, footers and contents numbers now share measurements across trials and preview edits. The field cache holds at most 2,048 lines and 128 KiB of input text per active layout. Unused entries expire after composition.

The table shows medians of three alternating runs per revision without profiling or concurrent builds. Each run measured seven edits per document size. Writer's total includes the 180 ms typing delay and Binder's includes the folder check. Both include the first updated frame.

| Pages | Writer layout, ms | Writer total, ms | Binder update, ms | Binder total, ms |
| ---: | ---: | ---: | ---: | ---: |
| 10 | 4.62 → 4.63 | 199.83 → 204.41 | 1.88 → 1.70 | 5.96 → 5.74 |
| 100 | 19.50 → 18.85 | 231.35 → 232.18 | 8.06 → 6.12 | 13.69 → 11.83 |
| 500 | 46.07 → 42.06 | 304.57 → 299.31 | 39.56 → 28.48 | 52.66 → 41.54 |

Writer showed no consistent total-time improvement on smaller documents. Peak resident memory for the full test was 979 → 990 MiB in Writer and 539 → 535 MiB in Binder. Separate Xcode 27.3 Time Profiler runs recorded 47 → 5 samples in `Composer::finish_document` during Writer preview updates and 95 → 9 during Binder updates. Every run compared all 610 preview pages per product with fresh publication after the last edit.

The previous and updated macOS packages produced identical Writer layout reports for 175 settings combinations (500 pages) and Binder reports for 21 books (91 pages). PDFKit comparisons of 7 Writer and 21 Binder PDFs found no differences in text, geometry or pixels at 144 dpi across 161 pages. The samples included per-chapter metadata, literal braces, dates and page counts. All four apps passed signature, ZIP and MCP checks. Windows passed cross-target type checking on macOS. Native Windows execution, manual VoiceOver checks and physical printing remain open.

On 1 January 2027, local optimized Binder test builds on Apple silicon with macOS 27.3 compared `f25bb6d` and `2eef810`. The new preview reused independently paged chapters. The table shows medians of three alternating runs per revision without profiling or concurrent builds. Each run changed one unselected chapter heading seven times in each book. Total time includes the folder check, scan, UI update and first updated frame.

| Chapters | Pages | UI update, ms | Total, ms |
| ---: | ---: | ---: | ---: |
| 2 | 10 | 2.01 → 1.91 | 5.63 → 5.48 |
| 20 | 100 | 10.92 → 8.20 | 15.84 → 13.10 |
| 100 | 500 | 54.94 → 38.80 | 67.23 → 51.33 |

Initial layout of the 500-page book took 1,668 → 1,677 ms. Peak resident memory across the full test rose from 517 to 539 MiB. The cache limits input text to 2 MiB, spans to 65,536 and placed marks to 40,960 across at most two layouts per chapter. In separate Xcode 27.3 Time Profiler runs, UI update samples in `Composer::layout_block` fell from 119 to 7.

After the last edit in each book, the layout reports for all 610 preview pages matched fresh publication in every run. Separate regression tests compared rendered pixels, source positions and destinations as earlier chapters grew and shrank.

The previous and updated local macOS packages produced identical Writer layout reports for 175 settings combinations (500 pages) and identical Binder layout reports, PDF text, geometry and rendered pixels at 144 dpi across seven styles (21 PDFs, 91 pages). All four updated packages passed signature, ZIP and MCP checks. Windows passed cross-target type checking on macOS. Native Windows execution, manual VoiceOver checks and physical printing remain open.

On 1 January 2027, local optimized Binder test builds on Apple silicon with macOS 27.3 compared `4a2805c` and `a58b21e`. The open book reuses parsed Markdown when the prepared text, path and display language still match. It continues to check the source files and project, resolve book links and notes, and paginate the complete book. Binder now waits until Document view is visible to update the separate chapter preview.

The table shows medians from three alternating runs per revision without profiling or concurrent builds. Each run changed the heading of an unselected chapter seven times per book. Total time starts with the folder check and includes the scan, the UI update and the first updated frame.

| Chapters | Pages | UI update, ms | First frame, ms | Total, ms |
| ---: | ---: | ---: | ---: | ---: |
| 2 | 10 | 3.08 → 2.05 | 17.02 → 1.03 | 22.70 → 5.63 |
| 20 | 100 | 28.47 → 10.92 | 17.07 → 1.08 | 49.39 → 15.83 |
| 100 | 500 | 148.16 → 54.89 | 17.67 → 1.18 | 176.98 → 67.27 |

The initial 500-page layout took 1,675 → 1,679 ms. Peak resident memory across the full test rose from 493 to 518 MiB. The chapter cache estimates the size of its main allocations against a 24 MiB budget. Leaving Book view releases the cache. Separate Xcode 27.3 Time Profiler runs recorded 743 → 19 Markdown parsing samples during UI updates.

All 610 preview pages in each run matched a fresh publication after the last edit. The previous and updated macOS Binder packages produced identical layout reports, PDF text, geometry and pixels at 144 dpi for three versions of a test book across all seven styles (21 PDFs and 91 pages). Native Windows execution, manual VoiceOver checks and physical printing remain open.

On 1 January 2027, local optimized Writer test builds on Apple silicon with macOS 27.3 compared `f3d4e76` and `4f6b1a9`. The shared typesetter reuses the final character spacing of unchanged paragraphs and shares a lookup across tracking and line break trials. Page placement still runs on each layout update.

The table shows medians of three alternating runs per revision without profiling or concurrent builds. Editing times in each run are medians of seven edits in the middle of the document. The UI layout column counts time in `update_layout`. Input to preview includes the 180 ms typing delay and the first frame of the updated preview.

| Pages | UI layout, ms | Input to preview, ms | Fresh composition, ms |
| ---: | ---: | ---: | ---: |
| 10 | 5.7 → 4.7 | 200 → 200 | 51 → 50 |
| 100 | 28.2 → 22.6 | 237 → 232 | 363 → 358 |
| 500 | 67.9 → 46.2 | 326 → 304 | 2,048 → 2,050 |

At 500 pages, opening from memory took 1,914 → 1,932 ms. Peak resident memory over the full run was 990.5 → 989.4 MiB. The physical footprint after editing 500 pages varied from 629 to 654 MiB before and 513 to 632 MiB after. Separate Xcode 27.3 Time Profiler runs recorded 160 → 77 samples in `expand_lines` during UI layout updates across the three sizes.

All 610 Writer preview pages in each run matched fresh composition. A separate test in Binder compared 610 pages with a fresh publication after seven saved chapter changes per book. In the 500-page book the median was 148 ms for the UI update and 177 ms from the start of a folder check through the first frame.

Swift and PDFKit found identical geometry, text and pixels at 144 dpi across 99 sample PDFs (327 pages) and 175 Writer exports (500 pages). These exports covered all 25 combinations of Page fill and Automatic fine-tuning in each of the seven styles. The packaged Writer executable also matched the previous build's `inspect_layout` reports for all 500 pages. Native Windows execution, manual VoiceOver testing and physical printing remain open.

On 1 January 2027, local optimized Writer test binaries on Apple silicon with macOS 27.3 compared `0d85e58` and `541265e`. For a single edit to an isolated paragraph in eligible prose, Foundation now parses that paragraph and Linje shifts the following Unicode positions. Documents with cross-paragraph syntax or uncertain boundaries still use a full parse. The editor reserves space for syntax colours up front and defers offscreen rewrapping during a resize.

The table shows medians from three alternating runs per revision without profiling or concurrent builds. Each timing uses the median of seven edits per run. The footprint is measured after the last edit and resize, before composing the same pages again.

| Pages | Input to preview, ms | Resize frame, ms | Physical footprint, MiB |
| ---: | ---: | ---: | ---: |
| 10 | 209 → 202 | 5.9 → 3.1 | 73.0 → 68.9 |
| 100 | 261 → 238 | 28.6 → 9.3 | 143.9 → 179.1 |
| 500 | 465 → 329 | 49.2 → 47.8 | 963.5 → 644.8 |

Peak resident memory across the full test fell from 1,364 to 989 MiB. The higher physical footprint at 100 pages remains unexplained. Separate macOS `heap` snapshots during editing at that size showed 123 and 122 MiB in live allocations respectively. Time in the UI layout update rose from 14 to 30 ms at 100 pages and from 63 to 68 ms at 500 pages. In separate Xcode 27.3 Time Profiler runs the Markdown worker accounted for 1,559 and 251 samples respectively. A separate 500-page run of `styled_source_memory` on the new build measured 589 MiB after eight edits and 621 MiB after 32.

All 610 preview pages in each editing run agreed with fresh composition. A separate regression compared the updated preview with an independent full parse and pagination after editing styled Unicode prose. Swift and PDFKit found identical text, geometry and pixels at 144 dpi across 69 PDFs and 248 pages. Native Windows execution, manual VoiceOver testing and physical printing remain open.

On 1 January 2027, Xcode 27.3 Time Profiler on Apple silicon with macOS 27.3 identified repeated Core Text queries for word boundaries and repeated shaping of the automatic hyphen. The macOS line breaker now enumerates caret positions once per unwrapped left-to-right line and uses a direct query for any missing edge. Tests checked word positions against individual Core Text queries across all seven styles and three tracking values.

Local release test binaries compared the engine at `a0624a8` with `e158f1b` using the same Writer timing probes. These are medians of three alternating runs per revision without profiling or concurrent builds. Input times use the median of seven edits per run.

| Pages | Open from memory, ms | Fresh composition, ms | Input to preview, ms |
| ---: | ---: | ---: | ---: |
| 10 | 48 → 41 | 50 → 46 | 207 → 208 |
| 100 | 460 → 379 | 441 → 359 | 252 → 251 |
| 500 | 2,318 → 1,932 | 2,509 → 2,031 | 463 → 464 |

An earlier series with the three controls first measured 455 → 466 ms from input to preview at 500 pages. The alternating runs did not reproduce that gap. Median peak resident memory in the alternating tests was 1,361 → 1,357 MiB across the three sizes. Each run compared 610 preview pages with fresh composition.

Swift and PDFKit found identical text, geometry and pixels at 144 dpi across 69 sample PDFs and 248 pages. The packaged Writer executable also matched the previous build's `inspect_layout` output across 500 pages from 175 cases. One multilingual document with a footnote, a forced break and a local 0% override exercised all 25 combinations of Page fill and Automatic fine-tuning in each style. Native Windows execution, VoiceOver and physical printing remain open.

On 1 January 2027, local optimized test builds on Apple silicon with macOS 27.3 compared `431939a` with `af0f429`. In the 500-page Writer drag test, the median frame time per width change fell from 165 to 18.6 ms. Across three runs of seven steps per revision, the slowest new frame took 44.8 ms. After the last change, wrapping offscreen paragraphs took 277 ms over five more frames. Median peak resident memory fell from 1,457 to 956 MiB. The three peaks ranged from 1,452 to 1,499 MiB before and 950 to 958 MiB after. Step times are medians of three seven-step medians. Completion time is the median of three runs. The new test checks that the middle paragraph stays on screen. A separate regression covers clicking, typing, undo and dragging a selection during reflow. The source editor still uses bounded batches for files with individual lines longer than 16 KiB.

In separate runs of the three-size editing tests, 500-page Writer input to preview took 462 ms, compared with 469 ms previously. Peak resident memory across the full test fell from 1,387 to 1,349 MiB. Binder released temporary native objects after each chapter. Its peak fell from 680 to 504 MiB, while median 500-page refresh rose from 184 to 203 ms. The simulated loop includes seven book updates and a fresh publication. These are process peaks across all test sizes. Native event loops may release temporary objects at different times.

All 610 pages per app matched a fresh composition. Swift and PDFKit found no differences in page geometry, text or pixels at 144 dpi across 32 pages from the math fixture and a ten-chapter book. Native Windows interaction, VoiceOver and physical printing remain unverified for this change.

On 1 January 2027, local release test binaries on Apple silicon with macOS 27.3 compared the application code at `6442e57` and `de00dcb` using the same editing scenarios. Separate Xcode 27.3 Time Profiler traces identified repeated line shaping and trials of paragraph spacing and line breaks. The following medians cover seven updates without profiling or concurrent builds.

| Pages | Writer input to preview, ms | Binder return to book, ms |
| ---: | ---: | ---: |
| 10 | 197 → 204 | 64 → 26 |
| 100 | 265 → 257 | 439 → 54 |
| 500 | 2,484 → 474 | 2,394 → 185 |

At 500 pages, Writer spent 65 ms in layout updates, down from 2,011 ms. The 180 ms typing delay stayed in place. Binder spent 152 ms applying the scan and refreshing the book, down from 2,361 ms. Peak resident memory across all three sizes and the fresh comparisons went from 1,293 to 1,399 MiB for Writer and from 559 to 680 MiB for Binder. These peaks cover the whole test process. A separate navigation run at 500 pages took 17 ms to jump, 24 ms to scroll, 22 ms to zoom and 153 ms to resize in Writer. The corresponding first frames in Binder each took under 1 ms.

All 610 pages per app matched fresh composition with `inspect_layout`. Swift and PDFKit compared nine PDFs from local release builds across the seven Writer styles, the math fixture and a four-chapter Binder book. Geometry, extracted text and pixels at 144 dpi matched on all 45 pages. AccessKit and keyboard tests covered PDF thumbnails and Binder document lists. Manual VoiceOver checks, physical printing and native Windows execution remain open.

On 1 January 2027, Xcode 27.3 Time Profiler traced all four local apps on Apple silicon with macOS 27.3. Comparing `1904212` with `b680c0c`, the share of sampled stacks containing table code fell from 67% to 23% in Writer, 68% to 22% in Binder and 77% to 69% in Solve. Each four-second trace mixed four layout or validation calls with one page preview.

In release mode, `performance_baseline` took 17.64 ms to paginate the 21-page Editorial sample, down from 70.85 ms. The 14-page table sample went from 7.88 to 4.06 ms. The 41-page prose sample stayed at 2.82 ms and the 29-page list sample went from 5.96 to 6.01 ms. Each value is the median of three runs of seven measurements without profiling or concurrent builds. In one separate `ARK_PERF_CASE=switch` run per revision, resident memory was stable from 30 through 120 document switches at 69.5 MiB before and 70.8 MiB after.

In separate optimized builds with debug symbols, local MCP `inspect_layout` on 24 Editorial pages with 16 tables went from 103.69 to 39.36 ms in Writer and from 104.62 to 40.61 ms in Binder. Solve `validate` on a 16-page budget went from 12.17 to 8.87 ms. Layout `validate` on eight pages went from 1.22 to 1.21 ms. These are medians of four nine-call series per revision, alternating build order with one warm-up per process. They include document processing and local transport and exclude window rendering.

The same builds matched on all 160 pages checked with `inspect_layout`. Swift and PDFKit compared 23 PDFs from the four apps, including all seven Writer styles, page-local footnote numbers, endnotes, mixed formatting and a 740-row table. Page counts, geometry, extracted text and pixels at 144 dpi matched across all 195 pages. The Windows x64 cross-check covered Rust types. Native Windows output and physical printing remain unverified for this comparison.

On 1 January 2027, Writer debug builds from `edf8a77` and `45677f6` on Apple silicon with macOS 27.3 produced matching page geometry, extracted text and rendered pixels at 144 dpi for 34 PDFs (127 pages). The comparison covered all 25 pagination settings in Contemporary, the other six styles at their defaults and the math, font and pagination fixtures. Both runs used a local image in the pagination fixture. Separate checks of the new list behaviour at `45677f6` covered 35 A5 layouts across all seven styles. All 2,625 items appeared once in order over 195 pages. First children stayed with their parents and explicit page breaks were preserved.

In release builds, `performance_baseline` measured 2.85 ms and 2.88 ms for the 41-page text, 5.94 ms and 5.97 ms for the 29-page list sample and 70.57 ms and 71.40 ms for the 21-page Editorial sample respectively. The baseline used one run and the later build used the median of three runs without concurrent builds. Each run reports the median of seven measurements. Native Windows pagination and physical print output remain unverified for this comparison.

On 31 December 2026, [macOS run 52937220263](https://github.com/StTvKi/Linje/actions/runs/52937220263) passed at `6d7653a`. The runner tested the workspace, built all four packages and ran the MCP and Layout export checks.

The Binder UI branch at `dac040b` passed the workspace suite on Apple silicon with macOS 27.3. A separate release-mode test used 1,000 Markdown documents. It measured the time to draw the dashboard and gallery before all thumbnails finished loading. Local checks covered light and dark windows, selecting two files, changing the comparison mode, preserving the export selection and refreshing changed or missing files. The packaged Binder build passed the cross-app MCP tests.

On 31 December 2026, the dependency update at `9227cba` passed `RUST_TEST_THREADS=4 ./test.sh` on Apple silicon with macOS 27.3. The six packages passed 1,181 tests and the DOCX checks covered 29 packages. PDF reader tests checked escaped attributes, Unicode text, revision values and preservation of existing Info fields. The distribution notice check covered each app on both Mac architectures and Windows x64.

On 31 December 2026, the dialog changes through `4125048` passed `RUST_TEST_THREADS=4 ./test.sh` on Apple silicon with macOS 27.3. The six workspace packages passed 1,180 tests. All 14 tests omitted from the main run passed in release mode. Clippy, the 29 DOCX checks, PDFKit role checks, font inspection and text extraction checks also passed.

With linked values of 12 and 4, entering 5 on the way to 50 originally moved Writer’s maximum field by 32 points. Automated input in light and dark themes checked focus, positions, Enter and Tab, the last valid preview and rejection of an invalid update. An isolated Writer screenshot build showed linked charts, fixed copies and a missing table. Layout’s native panel checks also passed. The four Mac packages built at `628ade3` passed signature checks and the local MCP suite including the test at `fb0fbac` for two linked values outside the scale. Manual VoiceOver navigation remains untested.

On 30 December 2026, the linked chart changes at `99bd012` passed `RUST_TEST_THREADS=4 ./test.sh` on Apple silicon with macOS 27.3. The six workspace packages passed 1,168 tests. All 14 tests left out of that run passed separately in release mode. The DOCX checks covered 29 packages. PDFKit checked 38 headings, 50 links and five formulas in the Corporate sample. Manual screen reader testing remains open.

An isolated build of all four Mac apps passed the packaging and local MCP checks. In Writer, a table that fit on page one moved to page two with its chart. A manual page break kept the table on page one and the linked chart on page two. Two PDFs of a combined line and bar chart with a calculated series matched independent references in text, geometry and rendered pixels. The source files intentionally contained stale arrays. Tests also covered undo and redo for direct and grid edits, fixed Markdown copies, Binder chapters and books, and DOCX alternative text. Screenshot checks used synthetic documents and isolated builds.

On 30 December 2026, `RUST_TEST_THREADS=4 ./test.sh` passed at `7fe08db` on Apple silicon with macOS 27.3. The main run passed 1,147 workspace tests, plus the packaging, documentation, Clippy and DOCX checks. All 14 tests set aside in the main run passed separately in release mode. Font checks covered 47 sample PDFs. PDFKit verified 38 headings, 50 link names and five formulas in the Corporate sample. All four app packages passed signature and MCP checks. Layout passed its PDF and AppKit panel checks.

An isolated Writer build used AppKit to close the first of two windows with a temporary Markdown file. At `1335cc4`, closing the edited file with Auto Save off changed its bytes without a button press. With the fix in `20b1aa5`, Save wrote the edit, Don’t Save preserved the original and Cancel kept both the editor and draft. Other cases covered closing before and after the Auto Save delay, cancelling the first file dialog and cancelling after an external change. The other apps used simulated editor events for close decisions. Manual desktop checks remain open.

Writer screenshots covered English and Bokmål, light and dark themes and a 740 × 535 window. The compact chart test scrolled to the last example value. Rendering checks covered all seven document styles, including axis labels and series markers.

On 30 December 2026, the theme changes at `ee64e4e` passed `RUST_TEST_THREADS=4 ./test.sh` on Apple silicon with macOS 27.3. The six workspace packages passed 1,113 tests. The 14 set aside in the main run passed separately in release mode. Formatting, Clippy, the separate Binder language check and 29 DOCX checks passed. Writer’s PDF reload and navigation test failed once in an earlier parallel run, then passed eight isolated runs and the full rerun. The cause remains open.

All four macOS packages passed signature checks and the MCP suite. Layout passed the PDF and AppKit panel checks. Screenshots covered all four apps. In the packaged Layout app the rendered page was pixel-identical across the five fixed themes. Automated checks covered compact theme selection, control spacing, selection and undo. The High contrast palette tests require at least 7:1 for the tested text pairs and 3:1 for the tested borders and slider track.

Font inspection covered 47 PDFs. The Corporate sample passed PDFKit checks for 38 headings, 50 link names and five formulas. [Manual screen reader tests](#manual-screen-reader-tests) remain open.

On 29 December 2026, `./test.sh` at `97dfa6a` passed on Apple silicon with macOS 27.3. The six workspace packages passed 1,049 tests. The 13 set aside in the main run passed separately in release mode from the extracted source transfer. Formatting, Clippy, the separate Binder language check and 28 DOCX package checks passed.

All four macOS ZIPs passed extraction, signature and startup checks on copies of example documents. Their executables matched the installed apps. The packaged apps passed the MCP suite and Layout passed the PDF and AppKit panel checks. Font inspection covered 69 sample PDFs. The Corporate sample passed PDFKit checks for 38 headings, 50 link names and five formulas. See the [manual screen reader tests](#manual-screen-reader-tests) for the remaining checks.

A temporary UI harness opened and cancelled 150 tool drafts per app. In 600 cycles the tested source or insert list stayed unchanged. The checks used simulated egui frames. Screenshots were also inspected for compact Layout settings and Solve charts with negative values.

## macOS window lifetime

On 29 December 2026, a 60-minute test at `97dfa6a` used optimized, instrumented builds of all four apps on an Apple silicon Mac with 16 GiB of memory and macOS 27.3. The driver isolated app data, suppressed foreground activation, sent files through the open queue and closed AppKit windows with `performClose:`. It used example and synthetic documents. The run covered window lifetime and idle resource use. Editing, save dialogs and the distribution binaries were outside its scope.

Keep one document open in each app plus a second Writer process as an idle control. After two minutes, repeat 54 one-minute rounds. In each round open 12 more documents in the first Writer process and two additional instances of each other app. Reopen a Writer file already on screen, verify that the count stays at 23, close the 18 added windows and verify that five remain. Alternate the closing order. Finish with four minutes of idle time.

Two earlier attempts ended early. One stopped after a Layout window was absent from the visible window count. In the other, a Layout instance marked as edited timed out on close. Recovery drafts from that attempt contained two or three additional characters at the start of the sample. The source on disk was unchanged. The origin of the input and the reason for the first visibility change were not established. For unattended tests, filter desktop input and file drops in the test harness and log AppKit visibility separately. Keep the application’s save prompts intact.

The isolated run from 20:23 to 21:23 local time matched all 225 window checks. All 329 processes exited normally. The driver sampled physical footprint and CPU time about once a second. Summed process footprint peaked at 3.33 GiB. These figures exclude WindowServer and the driver.

| Process | Second minute, median MiB | Peak MiB | Final minute, median MiB |
| --- | ---: | ---: | ---: |
| Writer | 187.0 | 997.7 | 219.1 |
| Writer idle control | 186.9 | 246.2 | 178.9 |
| Solve | 186.8 | 246.0 | 178.8 |
| Layout | 194.0 | 261.4 | 182.1 |
| Binder | 184.6 | 243.9 | 176.8 |

The active Writer process used 0.24% of one CPU core in the final minute. Its single-window footprint remained 32.1 MiB above the starting measurement. This test does not identify retained allocations or rule out a slow leak. In a separate trial that alternated a one-MiB paragraph and a blank document 300 times, Writer ended at 63.8 MiB at `f4d6f55` and 66.9 MiB at `97dfa6a`.

## Windows 11 x64

Install Rust with [rustup](https://rustup.rs/) and Visual Studio Build Tools with **Desktop development with C++**, MSVC x64 and the Windows SDK. The first build needs internet access to download missing tools and dependencies.

1. Clone the repository or extract the full source archive to a writable folder. Open the folder that contains `Cargo.toml` in File Explorer.
2. Double-click `BYGG.cmd` to build all four apps. To build just one, double-click `BYGG.cmd` in its product folder.
3. If Windows marked the unsigned `Bygg.ps1` as downloaded, the launcher shows its path. Check the source and script before continuing. Press **J** and Enter to [unblock that copy of the script](https://learn.microsoft.com/en-us/powershell/module/microsoft.powershell.utility/unblock-file?view=powershell-5.1) and build. Enter alone cancels. The launcher keeps `RemoteSigned` and leaves system policy unchanged.
4. Look for the verified ZIP files in `dist\windows`. The window stays open after a double-click. If the build stops, read the first error above the exit code. For Cargo connection errors, check access to `index.crates.io` and `static.crates.io` and try again.

For startup checks and sample PDFs, run an individual build in PowerShell or use `.\BYGG.cmd -Starttest -Eksempler` for all four.

```powershell
& ".\Linje Writer\BYGG.cmd" -Starttest -Eksempler
& ".\Linje Binder\BYGG.cmd" -Starttest -Eksempler
& ".\Linje Solve\BYGG.cmd" -Starttest -Eksempler
& ".\Linje Layout\BYGG.cmd" -Starttest -Eksempler
```

Windows executables are unsigned. The scripts install missing Rust components, check the selected app and shared code, build the Windows resources and executable, and verify the archive. Omit the switches to skip startup screenshots and sample PDFs. Extract the desired versioned ZIP from `dist\windows` into its own directory. Run `Linje Writer.exe`, `Linje Binder.exe`, `Linje Solve.exe` or `Linje Layout.exe`. Quit the corresponding program before replacing its installation.

When launched from PowerShell 7, `BYGG.cmd` clears the inherited `PSModulePath` inside `setlocal` so Windows PowerShell can locate its own modules for both the download check and the build. The parent shell keeps its settings. Both invocations use `RemoteSigned`.

The shared test executable needs its own Common Controls v6 manifest. Keep `Shared/build.rs` in Git and in the source transfer. Before compilation, the script checks that it can read the Rust copyright notice and the license files. It copies and verifies the licenses and checks the extracted package against the staging directory.

### Cargo home during Windows packaging

`Bygg.ps1` sets `CARGO_HOME` to `%USERPROFILE%\.cargo` when the variable is unset. This lets the release helper remap paths to dependencies in the default Cargo directory. An existing custom setting takes precedence. The change stays within the build process when you launch `BYGG.cmd`.

Setting this variable explicitly resolved a Linje Solve package verification failure during Windows desktop testing. To reproduce the check with a custom Cargo home, substitute its actual path below and run the commands from the project root.

```powershell
$env:CARGO_HOME = Join-Path $env:USERPROFILE '.cargo'
& ".\Linje Solve\BYGG.cmd" -Starttest -Eksempler
```

### Rust license checks on Windows

If the script reports **Tilgang nektet**, repeat the read check in a regular PowerShell window under the same account. Use the stable x64 toolchain selected by the build script.

```powershell
$root = rustc +stable-x86_64-pc-windows-msvc --print sysroot
if ($LASTEXITCODE -ne 0) { throw 'Cannot locate the Rust toolchain' }
$docs = Join-Path $root 'share\doc\rust'
Get-FileHash -LiteralPath (Join-Path $docs 'COPYRIGHT-library.html') -ErrorAction Stop
Get-ChildItem -LiteralPath (Join-Path $docs 'licenses') -File -Recurse -Force -ErrorAction Stop |
    Get-FileHash -ErrorAction Stop
```

If this prints hashes for the notice and the licenses, run `.\BYGG.cmd -Starttest` in that window. If access is still denied, check the account's read permissions on the reported path. For missing or empty files, check the Rust installation, including the files supplied by `rustc`. Installing `rust-docs` alone may leave these files missing. For local testing with direct Cargo builds, use the commands below. Only distribute verified ZIPs.

### Windows verification

On 31 December 2026, [Windows run 52937211612](https://github.com/StTvKi/Linje/actions/runs/52937211612) passed at `6d7653a`. The Windows runner built and checked all four packages, tested DOCX samples and ran the MCP suite against the four ZIPs.

For the later Binder and Layout changes, verify that a reviewed replacement and restore preserve a chapter containing both LF and CRLF line endings. Compare a Layout page with its PNG and lossless WebP exports at the same width, including the outermost pixels. Check JPEG at the same size allowing for compression. In Binder, open the example folder, select two gallery cards, switch between Preview and Source and confirm that the checked export selection stays intact. Repeat at 100% and 150% scaling. The earlier desktop test predates the new Binder views.

On 31 December 2026, `9227cba` passed `cargo check --locked --workspace --all-targets --all-features --target x86_64-pc-windows-msvc` on macOS. This check covers the PDF reader code and the updated dependency graph. It does not exercise native Windows file dialogs, rendering, printing or screen readers.

On 31 December 2026, `628ade3` passed `cargo check --locked --workspace --all-targets --all-features --target x86_64-pc-windows-msvc` on macOS. The refreshed source ZIP includes the dialog changes and the linked chart test at `fb0fbac`. Resource compilation, linking, native execution, keyboard focus, message expansion at different display scales and NVDA navigation still need Windows checks.

On 30 December 2026, the source at `99bd012` passed `cargo check --locked --workspace --all-targets --all-features --target x86_64-pc-windows-msvc` on macOS. Windows compilation of resources, linking, ZIP execution and native checks for editing, pagination and PDF output of linked charts remain open.

On 30 December 2026, the source at `7fe08db` passed `cargo check --locked --workspace --all-targets --all-features --target x86_64-pc-windows-msvc` on macOS. The Windows source ZIP matched every file changed for the save and chart fixes. Check the save, discard and cancel paths with two Writer windows on Windows, including Escape in the file dialog. Native Windows builds, chart rendering, keyboard input and screen reader tests remain open.

On 30 December 2026, the source at `ee64e4e` passed `cargo check --locked --workspace --all-targets --all-features --target x86_64-pc-windows-msvc` on macOS. All 58 files changed in the theme commit matched the Windows source ZIP. This check produced no Windows executable. Build and test the extracted packages on Windows, including theme changes, PDF navigation, keyboard focus and panel resizing at 100%, 125% and 150% scaling.

On 29 December 2026, the UI changes at `97dfa6a` passed `cargo check --locked --workspace --all-targets --all-features --target x86_64-pc-windows-msvc` on macOS. All changed files were compared with the source ZIP. Windows builds, installation and desktop interaction for this revision remain unverified. Test dialog focus, keyboard navigation, scaling and preview dividers on Windows.

On 29 December 2026, [GitHub Actions run 52514473398](https://github.com/StTvKi/Linje/actions/runs/52514473398) passed at `f7abd57` on `windows-2025` x64. Counting each shared package once, 978 tests passed and 12 were ignored in the main runs (349 shared, 178 Writer, 36 Solve, 188 Binder and 227 Layout passed). The workflow built and verified all four ZIPs, checked 28 DOCX files and ran the MCP suite from the extracted packages. All eight PDF preview processes returned the requested image widths and exited normally.

The [previous run](https://github.com/StTvKi/Linje/actions/runs/52512726992) at `5396411` failed Writer’s divider assertion at 125% scaling. The updated test compares the page and clip at physical pixel edges, keeps the panel bounds check and detects a one-pixel crop. Both tests and Layout’s reflow test passed. The change only affects tests. Check Fit, fixed zoom and panel resizing on a Windows desktop as described below. Manual printing and NVDA checks remain open.

On 28 December 2026, the Windows x64 tester reported 967 passing tests and 9 ignored on `windows-testing` at `1fedbf9` after a Layout rerun. The first run found a preview pixel mismatch in `reused_story_rebreaks_after_earlier_text_grows`. Its cause remains open. The builds produced 48 PDF samples and 28 DOCX samples. The MCP suite passed using all four extracted ZIPs.

Limited desktop testing confirmed Ctrl+S and AltGr+2. The tester saw the page extend beyond the preview when resizing a panel with a zoom percentage displayed. This is expected at fixed zoom. The desktop binary source was not recorded. A separate automated check on macOS found that a very narrow preview could overlap Layout & Export. Retest Writer in Split view at 100%, 125% and 150% display scaling. With **Fit** selected, open Tools, Navigator and Layout & Export and drag each divider in a narrow window. The page should stay inside the preview and shrink as needed. Repeat at a fixed zoom percentage, which should stay constant and allow scrolling. Select **Zoom to Fit** to restore automatic sizing.

On 27 December 2026, the Windows tester reported 896 passing automated tests and zero failures (Writer 148, Binder 185, Solve 36, Layout 227 and shared libraries 300). All four apps started graphically and passed ZIP packaging and verification. The `windows-testing` branch pointed to `a5e23b7` at review time. The report did not identify the exact build or whether the desktop session used direct builds or extracted ZIPs.

Manual use focused on Linje Writer. Checks passed for visual formula and diagram editing, Markdown export, 28 DOCX samples, PDF export and preview, and integration between apps. The later change in `768ae8e` needs a separate Windows desktop check. In Writer, open **Diagrams → Sequence diagram** and confirm that **Actor** shows a stick figure with the name below and **Participant** shows a box around the name. Switch roles, undo and check the PDF preview.

[GitHub Actions run 52111748839](https://github.com/StTvKi/Linje/actions/runs/52111748839) passed on Windows x64 (`windows-2025`) and macOS at `3bfd348` on 27 December 2026. The Windows job built and verified all four ZIPs, checked 28 DOCX samples and ran the full MCP suite with the extracted executables. All eight PDF preview processes returned the requested image widths and exited normally. Local image paths, Binder history and affected chapters, mixed books, archive restoration and linked covers passed.

On 27 December 2026, the Windows 11 x64 retest of `78e364a` (based on `b1b8ee4`) used direct Cargo debug builds. All four apps saved startup screenshots and exited normally. The workspace passed 864 tests with 12 ignored. Binder's language and date test passed separately, leaving 11 unrun. All 28 DOCX samples passed structural checks. Writer preserved escaped note references during renaming. Both MCP suites passed, including Binder's affected chapters, private history and preview shutdown. A forced failure also confirmed that the test server released its temporary files.

The earlier packaging attempt failed to read Rust licenses inside a sandbox. The same user could read all 12 licenses and the library copyright file outside it. The retest did not build ZIPs or exercise installed companion apps. Check installation, opening chapters from Binder, Norwegian AltGr input, display scaling, printing and Word on a Windows desktop before distribution.

To test a pushed branch from a Mac with GitHub CLI, run the following in the repository. This uses a GitHub-hosted Windows runner and requires no sign-in on a second computer.

```sh
branch="$(git branch --show-current)"
gh workflow run linje.yml --ref "$branch" -f platform=Windows
gh run list --workflow linje.yml --branch "$branch" --limit 3
```

Open the run URL or use `gh run watch RUN_ID --exit-status` with the matching ID. The Windows job builds all four ZIPs and checks the packaged executables. It publishes no binaries. Record the commit and the job result. Local desktop checks still need an interactive Windows session. Use `platform=macOS` to repeat only the Mac checks, or omit the input to run both.

Windows MCP uses Hayro to render saved PDF pages, Linje Layout regions and cover bitmaps on the CPU. The previous Windows.Data.Pdf path returned PNGs but the stdio processes crashed on exit on a Windows 11 test machine. Desktop windows still use Windows.Data.Pdf. Check complex imported pages in a PDF reader as well, especially transparency, annotations and substituted fonts. The Windows license inventory includes Hayro’s PDFium font substitutes, Adobe CMaps and colour profiles.

After building all four ZIPs, run the full MCP suite from the workspace root with Python 3 and Cargo. The Windows workflow runs the same command.

```powershell
python -X utf8 -B packaging/test_mcp.py
```

The suite reads workspace versions from Cargo offline. The default Windows run requires exactly one ZIP per product with the expected version in its filename. The suite also checks each server's name and version, even when you pass a binary directory. Two commits can share a version. For a clean retest, record `git rev-parse HEAD`, use an isolated checkout with an initially empty `dist\windows`, and rebuild all four apps from that checkout before running the suite. Preserve previously verified packages in the original workspace.

The test extracts the four executables from the ZIPs in `dist\windows` and gives them a temporary `LOCALAPPDATA`. It checks one `preview_pdf` call at 256 pixels and then three at 256, 400 and 256 pixels in a new process per app. All eight processes must return the requested widths and exit with code zero after EOF. It also reviews and saves two Linje Solve inserts, checks Binder history and publishes a draft. Add `--smoke` for a shorter check that skips affected chapters, mixed books, archive restoration and linked covers. These tests do not register any servers.

For a faster repeat after source changes, build the four executables and test them directly. The final argument selects the new binaries even when older ZIPs are present.

```powershell
cargo build --locked --workspace --release --target x86_64-pc-windows-msvc
if ($LASTEXITCODE -eq 0) {
    python -X utf8 -B packaging/test_mcp.py --smoke target\x86_64-pc-windows-msvc\release 2>&1 | Tee-Object mcp-logg.txt
}
```

Look for eight lines ending in `and exit OK`, followed by `Binder set_inserts and private history OK` and `Linje Solve and Binder calculation columns OK`. Record the build revision and whether the command used ZIPs or a binary directory. Review logs for private paths before sharing.

For desktop checks, type @ with AltGr+2 on a Norwegian keyboard in each editor, then save immediately with Ctrl+S. Check that the view stays unchanged. Resize the preview at 125% and 150% scaling. Try both cancellation and confirmation in Linje Layout's export dialog. In the actual MCP client, repeat the Binder edit with access to its private history folder under `%LOCALAPPDATA%\Ark\Linje Studio\History`. A restricted client can deny this access even when it can write to the project folder.

### Windows source transfer

Regenerate the Windows source archive after relevant changes to source, public documentation, resources, configuration or test fixtures included in the transfer. Local agent instructions and private material are not transfer inputs. Run the following commands from the macOS workspace root and extract `dist/Linje-Windows.zip` on the Windows build machine. Keep UTF-8 and LF line endings in source and examples, CRLF in Windows scripts and the required executable permissions for shell scripts.

```sh
rustup target add x86_64-pc-windows-msvc
cargo check --locked --workspace --all-targets --all-features --release --target x86_64-pc-windows-msvc
python3 packaging/windows-source.py
```

The cross-check covers Rust types. Windows resource compilation, linking, native dialogs, display scaling and printing require Windows verification.

Maintain the allowlist used by `packaging/windows-source.py` alongside the restrictive root `.gitignore`. Check both when adding source files or resources or introducing file references in documentation. Verify a fresh extraction against the relevant source files, and make sure a clean checkout and the transfer contain the necessary workspace manifests, lockfile, Cargo configuration, scripts, resources and test fixtures. Exclude local AGENTS.md files and STATUS.md, private documents and drafts, local settings, credentials, signing material, build caches, machine-specific logs and build trees, temporary screenshots, historical copies and one-off reports. The transfer is source input, not a release package: regenerating it does not authorize a version change, release tag, push or publication.

## Codex and MCP

Use the server's `initialize` and `tools/list` responses to check the tools available for each app. When a header or footer should reflect metadata or a project-wide setting, use the app's native dynamic field or link instead of manually duplicating the value in two disconnected places. A client can also supply intentionally fixed text when the value is meant to remain independent. To verify that a header follows the author, change the author and check both the rendered page and PDF metadata. The automated `check_linje_authoring` test exercises this link.

The MCP server stays available until the client closes its input. On macOS, a short-lived background process reads each saved PDF page for `inspect_pdf` and `preview_pdf`. This keeps the server out of the Dock and lets Finder open the editor independently. After replacing an app, reconnect the MCP client to load the new executable.

If you registered the previous apps, replace their commands in your client. The server names are now `linje-writer`, `linje-binder`, `linje-solve` and `linje-layout`. Keep existing `.ark.json` link files beside their outputs and keep the `tall` field prefix in calculation templates. The servers read the previous identifiers when refreshing saved links.

Each app supports local MCP clients over standard input and output (stdio). Choose a project or user configuration. Builds and tests never register servers.

### Project configuration for macOS development

For a trusted project, put the selected server entries in its local `.codex/config.toml`. Keep machine-specific paths out of Git. When moving entries from `~/.codex/config.toml`, preserve their tool approval settings and remove only the corresponding user entries. Check `codex mcp list` inside and outside the project, then reconnect the client.

To keep background servers independent of app updates, make standalone copies from verified local development builds. A symlink or hard link to the app executable still holds the same file open. Run this from the Linje root after building all four apps.

```sh
(
    set -eu
    servers=$(mktemp -d "$HOME/Library/Application Support/Linje-MCP.XXXXXXXX")
    echo "$servers"
    for product in Writer Binder Solve Layout; do
        app="dist/macos/Linje $product.app"
        binary="linje-$(printf '%s' "$product" | tr '[:upper:]' '[:lower:]')"
        codesign --verify --strict "$app"
        install -m 755 "$app/Contents/MacOS/$binary" "$servers/$binary"
        codesign --force --sign - "$servers/$binary"
        codesign --verify --strict "$servers/$binary"
    done
    python3 -B packaging/test_mcp.py "$servers"
)
```

Use the printed directory in each command path. Leave the launch directory under client control so the server uses the chosen workspace.

```toml
[mcp_servers.linje-writer]
command = "/absolute/path/to/server-directory/linje-writer"
args = ["--mcp"]
```

The app installer leaves these copies alone. To update the servers, prepare and verify a fresh directory, change the command paths and reconnect. Retire the previous copies after their clients disconnect.

### User configuration

To enable servers across projects, use the commands below. These macOS examples launch directly from the app bundles and can block replacement while connected. Run them from the Linje root.

```sh
codex mcp add linje-writer -- "$PWD/dist/macos/Linje Writer.app/Contents/MacOS/linje-writer" --mcp
codex mcp add linje-binder -- "$PWD/dist/macos/Linje Binder.app/Contents/MacOS/linje-binder" --mcp
codex mcp add linje-solve -- "$PWD/dist/macos/Linje Solve.app/Contents/MacOS/linje-solve" --mcp
codex mcp add linje-layout -- "$PWD/dist/macos/Linje Layout.app/Contents/MacOS/linje-layout" --mcp
```

On Windows run these commands in PowerShell from the parent of the four extracted product folders.

```powershell
codex mcp add linje-writer -- "$PWD\Linje Writer\Linje Writer.exe" --mcp
codex mcp add linje-binder -- "$PWD\Linje Binder\Linje Binder.exe" --mcp
codex mcp add linje-solve -- "$PWD\Linje Solve\Linje Solve.exe" --mcp
codex mcp add linje-layout -- "$PWD\Linje Layout\Linje Layout.exe" --mcp
```

### Check the connection and workspace

Use `codex mcp get linje-layout` to check a registration or `codex mcp remove linje-layout` to remove it. Substitute the relevant name. Reconnect after rebuilding or moving an app. Start a fresh session in a dedicated document folder. Ask for `guide` to check the server's working directory before opening files. Only use files you want to share with your client. Servers use standard input and output. Saved files are the default. To share unsaved editor text, open a saved workspace file, enable sharing via MCP in Settings and close Settings. Use `read_open_document` and `propose_open_edit` for that window. Binder offers `inspect_open_project` for the selection. Disabling the setting or changing files disconnects the window. Only enable sharing for trusted local sessions. The app and the stdio server exchange requests over authenticated loopback while sharing is enabled. The private connection file in app support contains no document text.

| App | Tasks |
| --- | --- |
| Linje Writer | Draft standalone Markdown, check settings and metadata suggestions, preview, save a new file and export a PDF. Preserve the document settings comment on edits. |
| Linje Binder | Inspect chapter membership, review changes with set_membership, edit project settings and chapter metadata, validate, register and export books. Grant approvals in Binder. |
| Linje Solve | Create .solve notebooks, evaluate named calculations, check errors by line and return fixed Markdown results. |
| Linje Layout | Inspect layout, measure text and edit elements by ID. See [Linje Layout's tool guide](Linje%20Layout/README.md#optional-codex-integration). |

Use `inspect_layout` in each application for a measured page, with millimetres from the upper left. Page numbers start at one. Text lines in Linje Writer, Binder and Linje Solve include their base typeface and point size. Individual runs can use other fonts or emphasis. Remaining body space is a geometric estimate. Check the rendered preview before publication.

Keep document and asset paths inside the workspace. Check which operation you are testing.

- **Saved files in Writer, Solve and Layout.** Create a file at an unused path with `save_document`. Read the current revision before replacing a file. A `patch_document` call with `dry_run=true` leaves the file unchanged. Repeat without the flag and with the matching revision to save directly. Use the returned revision for the next edit.
- **Open documents.** A `propose_open_edit` request requires a matching `live_revision` and leaves the file untouched. The user reviews the suggestion in the shared window. Applying it creates one undoable edit and normal save settings apply.
- **Binder project and chapter edits.** Review the proposal with the user. To apply it, repeat the request with the same arguments, `apply=true` and the matching `snapshot` and `review` tokens. Check File History after the write. Document approvals remain in Binder.

All four provide `preview` and `export_pdf`. Use a fresh PDF name or provide the current PDF revision to replace it. The packaged smoke test uses a temporary folder with spaces and non-ASCII characters and tests stale edits and PDF conflicts. When changing MCP access or exports, also verify relevant existing regressions for hidden paths, linked resources, outside-workspace access, live consent, revision checks and separate PDF output. Check that proposed live edits are applied only through the app's review and normal undo.

Binder accepts project-relative .layout, .solve and .pdf inserts through set_inserts. Use the adjacent installed Linje Layout executable for .layout pages. The same worker that prepares covers isolates PDF inserts. Linje Solve feeds the shared paginator directly. Review changes with inspect_project, inspect_links and refresh_link. Keep .ark.json provenance records beside their files. archive_project uses a bounded, uncompressed ZIP with CRC checks from the existing crc32fast dependency. The inventory already includes its license.

After export, use inspect_pdf and preview_pdf to check the file on disk. The pdf_revision is an opaque file token. The sha256 field measures file content. macOS uses PDFKit and Quartz. Windows MCP reads page-level ActualText with Hayro Syntax and renders pages with Hayro on the CPU. Text inside an imported PDF form can be absent from the extraction. The mixed-book test changes a Layout heading and compares rendered PDF pages to check both placements and the intervening chapter. It checks Binder's running text separately.

## Application data and licenses

### Auto Save and recovery checks

In Writer, Solve and Layout, verify the 1.5-second inactivity interval for documents eligible for Auto Save. Use disposable files to check new and recovered documents (which require a successful manual save first), the user's on/off preference and immediate independent recovery protection. Preserve existing recovery, file replacement, external-change, alias, Save As, save/discard/cancel and undo behaviour. Include filenames with spaces and non-ASCII characters; verify the original file bytes, document status and the recovery state after a failed or cancelled save. Do not use a test document outside an isolated fixture or a temporary copy.

### Linje Layout

Linje Layout keeps its existing macOS preferences under `com.sttvki.folio` and separate drafts in `~/Library/Application Support/Folio/Recovery`. On Windows it uses `%LOCALAPPDATA%\Ark\Folio`. A recovered draft opens as an unsaved copy. Save new and recovered designs manually before Auto Save can update them. The macOS renderer uses Core Text and Quartz. The Windows renderer uses Linje’s printable fonts, Krilla and Windows.Data.Pdf. Check line breaks after changing platforms, especially when a font is substituted.

### Linje Writer, Linje Binder and Linje Solve

Linje Writer, Linje Binder and Linje Solve keep the storage folders `Linje`, `Linje Studio` and `Tall` respectively under `~/Library/Application Support/Ark` on macOS or `%LOCALAPPDATA%\Ark` on Windows. Linje Writer imports missing settings and personal templates from the parent directory on first use and can adopt unlocked older drafts. Linje Solve keeps its existing data directory. Recovery is independent of the Auto Save preference. Linje Writer and Linje Solve can use a locked Recovery-Reserve directory beside Recovery when its normal location is unavailable. Keep both directories private. Settings.lock coordinates writes across instances. Editor status checks use file metadata between full content checks. Every save still verifies the original contents. Test a late Auto Save after returning to Binder, a drive disconnect, a rename, read-only permissions and Finder tags on real volumes before distribution. Review restored work and save manually before automatic file updates resume.

### Binder projects and approvals

Binder keeps its library in Settings.json, including existing recent shortcuts, favorite and archive flags, the last opening date and last scan counts. Check creation with an empty fixed list and with folder tracking. Import a copy of the examples, exclude a chapter and reopen. Move a chapter and check the missing path. Move the folder and relink the shortcut. Removing a shortcut must leave the project and chapters intact. Check recovery without replaying creation. Test the library with project recording turned off.

Binder MCP create_project now proposes fixed membership from the current chapters by default. Use follow_folder=true without order to include future files. The server never registers projects in the desktop library. In `packaging/test_mcp.py`, check that an insert anchored to a missing chapter can be moved with a reviewed `set_inserts` request. Book export stays blocked until a separate `set_membership` review removes the missing chapter or the chapter returns.

Linje Binder keeps unfinished form inputs in locked local Recovery slots in its own application data directory. Resuming scans the files again and opens an editable form. It never replays an update, approval or export.

Since 0.27.0, Linje Binder supports an optional `document_list` object to the existing JSON in `.linje-binder.md`. Version 1 uses `version` and a sorted `files` array of relative paths with forward slashes. An empty array selects no documents. Omitting the object follows the folder. Use 0.27.0 or later for fixed lists. Binder 0.26.0 may include unlisted files. Binder keeps checked versions and receipts in `~/Library/Application Support/Ark/Linje Studio/History` or `%LOCALAPPDATA%\Ark\Linje Studio\History` separately from recovery drafts. Initial limits are 30 days and 1 GB. Only transfer the project file, source documents and associated resources.

New approvals also cover linked image content. Test a changed image at the same path, a missing local image and an external image loaded with consent. Verify that older approvals keep their original scope until renewed.

Linje Binder reads saved Markdown. Use **Help → Create Example Folder…** for safe copies when testing updates and restoration. It stores control details, linked header and footer fields, tags and an optional approval checksum under `studio` in Linje Writer’s existing metadata comment. The checksum uses the same SHA-256 crate as the shared file service. The library can be reconstructed from the folder without a database. Saving project settings, categories, a reading order or custom overview headings creates a hidden .linje-binder.md file in the selected folder.

Since 0.25.0, Binder supports optional `document_language` (`nb`, `en`) and `date_format` (`DD.MM.YYYY`, `MM/DD/YYYY`, `YYYY-MM-DD`) to the existing publishing block and Binder document comment. The optional document flags `override_language` and `override_dates` pin individual choices. Reviewed updates store resolved values for use outside the folder. Binder 0.24.0 preserves earlier table row masks. Its optional written_by label links an additional row to the existing author metadata. Use Binder 0.24.0 or later to edit files using this row.

An optional JSON code block records page settings including contents depth, header and footer templates, terminology, table labels, visible rows, combined PDF defaults, reading order, overview headings, folder-based categories and nested category assignments by relative path. Since 0.17, Binder stores optional combined PDF header and footer visibility in the publication settings. Missing flags retain the first chapter’s choices. Older saved table row selections are preserved. Project saves keep document overrides unless a reviewed update explicitly replaces them. Binder can add folder or category titles to combined contents without changing chapter text. The reading order and combined PDF defaults stay in the project. Binder resolves document settings in memory and writes them to individual Markdown files only on a reviewed update.

Temporary selections can span folders. Number series use the displayed order and produce editable per-file values for the usual review step. Combined PDF export parses each chapter from its own location and composes the ordered chapters with shared geometry and typography from the first document. Preview and PDF use the same Linje Writer page model with per-chapter headers, footers and source filenames. Binder uses the existing ark-core sheet parser and Linje Writer’s Markdown table bounds for optional control tables and change logs. To test a local two-column control document with a number and revision, set ARK_CONTROL_SAMPLE to its path and run `cargo test --locked -p linje-binder control_document_pdf_sample -- --ignored`. The test works on a temporary copy.

Binder generates overview PDFs from the indexed titles and user-selected metadata, using the Linje Writer page model in Shared/src/paper/directory.rs. Overview generation reads no document images. Successful folder exports save edited headings in the existing overview fields. Since 0.21, Binder supports optional control table and change log visibility settings to the project and individual files. Reviewed file updates retain hidden tables in the Binder metadata. Since 0.20, Binder uses the optional publication flag `project_title` to resolve automatic cover titles at preview and export time. Existing literal titles and the PDF filename fallback remain supported. Linje Writer and Binder opt into the shared remote-images feature. Native downloads require confirmation. Binder scopes approved addresses and decoded images to the current folder or temporary batch. Linje Solve has no dependency on the network feature.

### Linked PDF covers

Since Linje Writer 1.3.0 and Linje Binder 0.30.0, both apps support optional one-page PDF covers. The existing title_page (Binder publication.cover for a book) can hold a pdf object with path and sha256. Keep the linked file with the sources. Older apps may render the generated fields instead. Only Linje Writer and Binder enable pdf-covers. Hayro Syntax reads page geometry and resources in a short-lived helper process within the installed executable. Quartz on macOS and Krilla with Hayro Write on Windows redraw the page into a new PDF. Windows.Data.Pdf supplies the Windows preview and print bitmap. To verify an additional A4 sample, set ARK_COVER_SAMPLE to the input PDF and ARK_COVER_OUTPUT to a new output filename and run `cargo test --locked -p ark-desktop --all-features export_external_pdf_cover_sample -- --ignored`.

### Licenses and product information

Each package includes the [Linje Community License 1.0](LICENSE), target-specific notices from [the inventory](legal/THIRD-PARTY.txt) and the Rust license files.

In **About**, Cargo supplies the app version and description; shared presentation and translations are in `Shared/src/about.rs`. The first heading in [the release notes](RELEASE_NOTES.md) supplies the Linje release label. Preserve the development heading and the four current versions during ordinary development and packaging. When a release and version changes are explicitly authorized, update the heading and individual version list consistently; use the same tag in the published notes, download link and GitHub release. Keep later development work and internal verification results separate from published release notes. The license title and copyright credit come from `LICENSE`. **Third-Party Licenses** lists the runtime dependencies and fonts for the installed build. Select **Rust standard library** and choose **Open Rust Notices…** to read the packaged Rust notices. A development executable without packaged notices uses the full workspace inventory.

When changing dependencies, review the license text for each affected version and keep the third-party inventory up to date. Review font use, distribution and embedding terms where applicable. Run `packaging/notices.rs` through the build scripts for each product and target. Preserve upstream notices in full. The Windows source transfer includes the workspace inventory. It does not substitute for the notices generated when building a Windows package.
