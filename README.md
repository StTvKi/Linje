# Linje

Four desktop apps for writing, calculating, designing pages and publishing books. Use each app on its own or combine them in one project. The apps work with local files and have English and Norwegian Bokmål interfaces.

| App | What it does | Source files | Guides |
| --- | --- | --- | --- |
| [**Linje Writer 1.14.0**](Linje%20Writer/README.md) | Write in Markdown and publish as PDF. | `.md` | [English](Linje%20Writer/help/user-guide.md) · [Norsk](Linje%20Writer/help/user-guide-nb.md) |
| [**Linje Solve 0.19.1**](Linje%20Solve/README.md) | Take notes and calculate as you write. | `.solve` | [English](Linje%20Solve/help/calculations.md) · [Norsk](Linje%20Solve/help/calculations-nb.md) |
| [**Linje Layout 0.16.1**](Linje%20Layout/README.md) | Design covers, posters and page layouts. | `.layout` | [English](Linje%20Layout/GUIDE.md) · [Norsk](Linje%20Layout/GUIDE-nb.md) |
| [**Linje Binder 0.41.0**](Linje%20Binder/README.md) | Organize documents and publish them as a book. | Folder with `.linje-binder.md` | [English](Linje%20Binder/help/user-guide.md) · [Norsk](Linje%20Binder/help/user-guide-nb.md) |

## Project status

**In active development.** This repository starts with a source snapshot of four working applications. Each app has its own version number. Build the apps from source using the instructions below.

- **macOS 13+** — All four apps have been built and tested on Apple silicon. Local builds use ad hoc signing and are not notarized.
- **Windows 11 x64** — All four apps passed startup and ZIP checks. [Windows testing](BUILD.md#windows-verification) included 967 passing tests after a Layout rerun. Layout preview rendering and narrow panels in Writer still need desktop verification. Windows builds are unsigned.
- **Document output** — Writer also exports [editable Word documents](Linje%20Writer/README.md#word-export). Word can reflow pages. Check the exported document in the application your readers use. Manual PDF testing with VoiceOver and NVDA is [still pending](BUILD.md#manual-screen-reader-tests).

Keep backups of important files. When reporting a problem, include the app version, operating system and steps to reproduce it. Use a small example without personal information.

## Build

Install [stable Rust](https://rustup.rs/) and clone this repository or extract the full source archive. Run the command from the project root.

| Platform | Additional tools | Build all four |
| --- | --- | --- |
| macOS | Xcode Command Line Tools and Python 3 | `./build.sh` |
| Windows | Visual Studio Build Tools with Desktop development with C++, MSVC x64 and the Windows SDK | `.\BYGG.cmd` |

Find the results in `dist/macos` or `dist/windows`. For a single app, use the build script in its folder. See [build and verification instructions](BUILD.md).

## Try a project

Write a chapter in Writer and save it as Markdown. In Binder, choose **Create Project from Folder…** and select the folder containing your chapter. Open **Project Settings → Combined PDF** to add a Solve notebook or a Layout design. Check the book preview before exporting.

Install the apps beside each other to edit chapters in Writer and design covers in Layout. When moving a project, keep the hidden project file, chapter files and linked resources together. The apps also read older `.tall`, `.folio` and `.linje-studio.md` files.

Each app includes an optional [local MCP server](BUILD.md#codex-and-mcp). A connected client receives the content it requests through the tools.

## Choose a PDF

Use a regular PDF for reading and sharing, PDF/A-2b for archiving or PDF/X-4 with your printer's CMYK profile for print production. Review the [export checks and limitations](BUILD.md#pdf-metadata-and-export-checks). Validate the finished file separately if you need proof of compliance.

## License

**Free for personal and commercial use.** You can use Linje at work, study and modify the source, and sell the documents or designs you create. You can also charge for training, installation and support.

You may share copies for free under the same terms. Selling the apps or their code, charging for access or bundling them with a product for sale requires written permission. See the [Linje Community License 1.0](LICENSE) and [third-party notices](legal/THIRD-PARTY.txt).
