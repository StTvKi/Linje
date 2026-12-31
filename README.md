# Linje

Four desktop apps for writing, calculating, designing pages and publishing books. Use each app on its own or combine them in one project. The apps work with local files and have English and Norwegian Bokmål interfaces.

| App | What it does | Source files | Guides |
| --- | --- | --- | --- |
| [**Linje Writer 1.15.0**](Linje%20Writer/README.md) | Write in Markdown and publish as PDF. | `.md` | [English](Linje%20Writer/help/user-guide.md) · [Norsk](Linje%20Writer/help/user-guide-nb.md) |
| [**Linje Solve 0.20.0**](Linje%20Solve/README.md) | Take notes and calculate as you write. | `.solve` | [English](Linje%20Solve/help/calculations.md) · [Norsk](Linje%20Solve/help/calculations-nb.md) |
| [**Linje Layout 0.16.2**](Linje%20Layout/README.md) | Design covers, posters and page layouts. | `.layout` | [English](Linje%20Layout/GUIDE.md) · [Norsk](Linje%20Layout/GUIDE-nb.md) |
| [**Linje Binder 0.42.0**](Linje%20Binder/README.md) | Organize documents and publish them as a book. | Folder with `.linje-binder.md` | [English](Linje%20Binder/help/user-guide.md) · [Norsk](Linje%20Binder/help/user-guide-nb.md) |

## Pick a starting point

- **A finished PDF.** Open it in Writer to read, search, print and check metadata. PDFs open read-only in the same windows or tabs as Markdown files.
- **A report or article.** In Writer, edit Markdown beside the page preview. Add calculated tables, images, footnotes, formulas or Mermaid diagrams. Turn a table or selected cells into a [line or bar chart](Linje%20Writer/help/user-guide.md#insert-a-diagram). Linked charts follow the table values in Writer and in Binder publications. Use Navigator to find headings, notes, page breaks and local spacing changes. See [Markdown examples](Linje%20Writer/help/markdown.md).
- **An estimate.** In Solve, choose **Help → Open Example Notebook** for an unsaved copy of [Studio.solve](Linje%20Solve/examples/Studio.solve). Compare the price per person with the [fixed Markdown results](Linje%20Solve/examples/Studio.md). Change `Places` and watch the price update.
- **A poster or cover.** In Layout, choose **File → Open Example** for a copy of the [tour](Linje%20Layout/examples/Tour.layout). Change one shared colour and see it update in several boxes. Use rows, columns or layers to [arrange a page](Linje%20Layout/SYNTAX.md).
- **A book or a collection of files.** In Binder, choose **Help → Create Example Folder…** for four chapters. Check the project dashboard, browse first pages in **Gallery** and compare two chapters side by side. Review changes by file and publish separate PDFs or a book. Document control and approvals are optional. Use a temporary batch for a one-time job across folders.

## Project status

**Development builds.** Each app has its own version. See [changes since the first source snapshot](RELEASE_NOTES.md) for Binder’s project views, Layout’s editing tools, themes, the PDF reader and export choices. Check the [desktop test runs](https://github.com/StTvKi/Linje/actions/workflows/linje.yml) for the exact revision you plan to use.

- **macOS 13 or later.** All four packages passed [macOS verification](BUILD.md#macos-verification) on GitHub Actions at `6d7653a`. Local builds use ad hoc signing and are unnotarized. A [one-hour window test](BUILD.md#macos-window-lifetime) used instrumented builds at `97dfa6a`.
- **Windows 11 x64.** All four unsigned ZIPs passed [Windows verification](BUILD.md#windows-verification) on GitHub Actions at `6d7653a`. Manual Windows checks of the new Binder views at different display scales remain open.
- **Document checks.** [Manual PDF testing with VoiceOver and NVDA](BUILD.md#manual-screen-reader-tests) and manual testing of Writer exports in Microsoft Word remain open. Check the exported file in the application your readers use.

## Build

Install [stable Rust](https://rustup.rs/) and clone this repository or extract the full source archive. Run the command from the project root.

| Platform | Additional tools | Build all four |
| --- | --- | --- |
| macOS | Xcode Command Line Tools and Python 3 | `./build.sh` |
| Windows | Visual Studio Build Tools with Desktop development with C++, MSVC x64 and the Windows SDK | `.\BYGG.cmd` |

On macOS, open the app in `dist/macos`. On Windows, extract the ZIP in `dist/windows` and open the executable inside the extracted folder. For a single app, use the build script in its folder. See [build and verification instructions](BUILD.md).

## Try a project

1. In Writer, save two Markdown chapters in a new folder. In Binder, choose **Create Project from Folder…**, review the chapter list and save the project. Choose **Arrange chapters** on the project dashboard and drag the chapters into reading order.
2. Check the project dashboard in Binder. Open **Gallery**, choose **Select two to compare** and review both pages or their Markdown source. Edit a chapter with **Edit in Linje Writer**, save and refresh Binder. Choose **Book** to review the result. The first chapter supplies the book’s pagination settings. Binder recalculates spacing across the book.
3. For a cost table in a chapter, choose **Edit → Copy Document as Markdown** in Solve and paste the results into Writer. To calculate from the source when preparing the book, [insert the saved notebook](Linje%20Binder/help/user-guide.md#insert-pages) in Binder. Review changed inserts before publishing.
4. For a cover, choose **Design in Linje Layout…** from the title page controls. Save the editable design, then choose **Save & Insert** and save the linked PDF. Confirm the result in Writer or review the updated form in Binder.
5. Check the chapter selection, preview warnings, contents and page breaks under **Export → Combined PDF**. Open the finished book and try its links.

Keep the apps beside each other for direct handoffs. Binder reads Solve notebooks directly. Rendering an editable Layout insert requires Layout. A finished PDF can be included as fixed pages.

## Work with the tools

Drag the edge of the tool panel to make room for labels in Writer, Layout and Solve. Select a tool to work on an element. A pencil means you can edit the current one. Try a callout in Writer, a row of boxes in Layout or a chart in Solve. Check the draft and confirm it, or cancel to leave the document unchanged. In Binder, check the affected files before applying changes to a draft and review the proposed chapter edits before saving.

In editing windows, look beside the action buttons for messages. If a message is cut short, click it to read the full text. The fields stay in place while you correct a value.

## Choose a theme

Open **Settings → Appearance** in each app. Each app remembers its own choice.

| Theme | What changes on screen |
| --- | --- |
| **System** | The app follows your computer’s light or dark setting. |
| **Light** or **Dark** | The app stays light or dark when the system setting changes. |
| **High contrast** | White text on black, bright outlines and yellow highlights make controls easier to distinguish. |
| **Midnight** | Dark blue panels and extra syntax colors for code and formulas in Writer, calculations in Solve and layout properties in Layout. |
| **Office** | Light panels with blue accents and a proportional sans-serif font in the Writer, Solve and Layout source editors. |

Switching themes keeps controls in place and preserves your editor text size. Source lines can wrap differently in Office. Page previews keep white paper and the document’s own colors. The theme leaves your files, printouts and exports unchanged.

## Files and compatibility

| Keep for editing | What to check when sharing |
| --- | --- |
| Writer Markdown, including any `linje:document` settings and local spacing comments | **Export Markdown…** replaces table formulas with their results. [Word export](Linje%20Writer/README.md#word-export) creates a separate editable DOCX. Word lays out the pages again. |
| Solve `.solve` or older `.tall` notebook | Export editable Word tables or fixed Markdown results. Keep the notebook for formulas and units. Export again after changing inputs. |
| Layout `.layout` or older `.folio` design | Move linked images with the source. Font substitutions can change line breaks across platforms. |
| Binder folder with `.linje-binder.md` or an existing `.linje-studio.md` | Keep one project file per folder. Include chapters, inserts, linked covers, images and any `.ark.json` sidecars. |

Writer opens plain Markdown in Contemporary. Older styles map to current styles on open. Classic becomes Signature, Modern becomes Technical, Hybrid becomes Corporate and the original single-column Editorial becomes Contemporary. Check page breaks before saving an older document. Existing Solve notebooks without layout settings keep Technical.

Back up the folder before migrating. In Writer, Solve and Layout, save a new or recovered document manually once before Auto Save can update it. If you close a document with unsaved changes, choose whether to save, discard or keep editing. Local recovery drafts remain active when Auto Save is off. Binder can restore unfinished forms for review. Save project settings and review chapter updates separately.

## Optional automation

Each app includes a [local MCP server](BUILD.md#codex-and-mcp) for a chosen workspace. A connected client receives requested content. Writer, Solve and Layout can save files directly and check the current revision before replacing a file. To share unsaved changes to an open file, enable sharing in that window. Review live suggestions in the editor, where you can undo applied edits.

Binder shares only the selection from the open project. Review proposed project changes before applying them. Approve documents in Binder.

Use linked fields in headers and footers for values that should follow document metadata or project settings. Use plain text for wording that should stay fixed.

## Choose a PDF

Use a regular PDF for reading and sharing, PDF/A-2b for archiving or PDF/X-4 with your printer's CMYK profile for print production. Review the [export checks and limitations](BUILD.md#pdf-metadata-and-export-checks). Validate the finished file separately if you need proof of compliance.

## License

**Free for personal and commercial use.** You can use Linje at work, study and modify the source, and sell the documents or designs you create. You can also charge for training, installation and support.

You may share copies for free under the same terms. Selling the apps or their code, charging for access or bundling them with a product for sale requires written permission. See the [Linje Community License 1.0](LICENSE) and [third-party notices](legal/THIRD-PARTY.txt).
