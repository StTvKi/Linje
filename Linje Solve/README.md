# Linje Solve

Version 0.20.0 · Development build · [Project status](../README.md#project-status)

Take notes and calculate as you write.

[User guide](help/calculations.md) · [Brukerveiledning](help/calculations-nb.md) · [Example notebooks](examples)

New notebooks use `.solve`. You can open an existing `.tall` file and save it in place. Use **Save As** for a separate `.solve` copy.

## Build and open

Build from the [Linje workspace](../README.md) with stable Rust and the [platform tools](../BUILD.md).

| System | Build from the workspace root | Open |
| --- | --- | --- |
| macOS 13 or later | `"./Linje Solve/build.sh"` | `dist/macos/Linje Solve.app` |
| Windows 11 x64 | `& ".\Linje Solve\BYGG.cmd" -Starttest -Eksempler` | Extract the Linje Solve ZIP in `dist/windows` and run `Linje Solve.exe`. |

## Try Linje Solve

Solve starts with a blank notebook by default.

1. Start a notebook and type `Hours = 7.5` and `Work = Hours * 900 kr` on separate lines. Change the hours and check the result.
2. Rename `Hours` on its definition line. Linje Solve updates the formula below. Paste both lines on a new line to try a copy with its own names.
3. Save the editable `.solve` notebook. Use **Split** to review the pages and **Layout & Export → Export PDF** to share a copy.

For a worked example, choose **Help → Open Example Notebook**. This opens an unsaved copy of [Studio.solve](examples/Studio.solve). To open the example each time you start Solve, enable **Settings → Files → Show example at startup**.

## From a calculation to a report

Use **View → Suggestions** or **F2** for functions and earlier names. Keep explanatory text on its own line. Prefix a line with `//` to keep it as a note. Use consistent units and refer to named results instead of retyping rounded values.

Try these lines together. Change the first value and watch the margin, table and chart update.

```text
North = 120 kr
South = -35 kr
Total = North + South
// @chart North, South, Total
```

To build the same chart in the tool window, enter only the three calculations. Choose **Charts**, select North, South and Total in order, then choose **Insert Chart**. Place the caret on the chart line to change its type or reorder the results. Try **Functions** or **Convert** on a calculation and check the result before committing. Filter **Navigator** by headings, named values, charts or notes. Use **Find and Replace** (⌥⌘F on macOS or Ctrl+H on Windows) to change matching text.

Use **Split** to compare formulas with the printed page. In [Settings → Appearance](help/calculations.md#appearance), try **Midnight** to distinguish names, references, operators and numbers in a formula. Choose **High contrast** for white text on black or **Office** for a light editor with a proportional sans-serif font.

The theme, editor text size and preview zoom leave the results and paper layout unchanged. Check the displayed precision and choose whether to include formulas before sharing. Solve uses twelve fractional places internally and full internal precision for named references. The default display uses two fixed decimal places; changing the display precision does not round the values used in dependent calculations.

## Check the results

Click the error count in the status bar or press ⌘4 on macOS or Ctrl+4 on Windows. **Document Errors** takes you to a calculation and lets you copy one error or save a report. Fix the first problem and check dependent lines. If you choose to continue an export with errors, affected results appear as dashes.

For a worked example, change the hours in the [workshop estimate](help/calculations.md) from 7.5 to 8. The total including VAT should change from **9 250,00 kr** to **9 762,50 kr**.

## Working with files

New notebooks start in **Contemporary** unless you have set a different preference. Existing notebooks without a layout header keep **Technical**. Copy a calculation as text to reuse the formula, or click a result to copy its value.

In **Settings → Files**, choose a suggested filename and default folder for new notebooks.

In **Layout & Export**, open **Document Style** for paper size, decimals, formula visibility and document structure. Choose **Defaults for new notebooks…** there to set the initial style, paper size, orientation, decimals and calculation visibility without changing the open notebook. Open **Header & Footer** for text and page fields. **Advanced Settings** contains document language, typography, letter spacing, margins and PDF metadata. You can open and close each section independently.

Keep the optional `// tall-layout` header with the notebook. Click **Export PDF** to save the preview or use the arrow to choose PDF, PDF/A-2b, PDF/X-4, **Word Document** or **Markdown**. Word files contain editable tables with calculated results and chart images. **Show calculations** controls the formula column. **Edit → Copy Document as Markdown** and **Export Markdown…** produce fixed results for Linje Writer. Export again after changing a value. The resulting Markdown is readable on its own, without executable notebook formulas or live links to the source notebook. Linje Binder can include the original notebook in a combined PDF.

Compare the example notebook with [Studio.md](examples/Studio.md), or try a copy of [Measurements.solve](examples/Measurements.solve) for units and footnotes. Auto Save can update files opened directly from the examples folder.

Save a new or recovered file manually first. Auto Save updates an eligible file after a short pause. Turning Auto Save off cancels pending automatic writes. Local recovery drafts stay active. Closing with unsaved changes gives you a choice to save, discard or keep editing. If the file changes on disk, compare versions and save a separate copy to keep both.

## PDF output in the current source

Check the public title and author in **Layout & Export → Advanced Settings → PDF metadata**. Review table headings, units and any values shown only in a chart. Keep a text summary with important figures. Include the editable notebook when the recipient needs to recalculate.

Manual testing of exported PDFs with VoiceOver and NVDA is still pending. See the [screen reader test plan](../BUILD.md#manual-screen-reader-tests).

Use regular PDF for interactive reading, PDF/A-2b for an archive copy or PDF/X-4 with the printer’s CMYK profile. Review the PDF/X-4 preflight before saving. It lists the trim size, embedded fonts, detected colour spaces and image resolution at print size. Print copies have no active links or added bleed. Review the [output choices and limits](../README.md#choose-a-pdf).

## Optional Codex integration

Ask Codex to draft an editable .solve notebook with named formulas. Linje Solve evaluates the calculations, identifies errors by line and previews the result. Review suggested edits to open text in Linje Solve. Use Solve's own named values, references and calculation tools when related results should update together, rather than entering separately calculated or rounded copies of those values. Export fixed results when a standalone document is intended.

Enable sharing in Settings for this window only to include unsaved text. See [Codex and MCP](../BUILD.md#codex-and-mcp) for setup and access to saved files.

## Development

Run `cargo test --locked -p linje-solve` from the workspace root. See [BUILD.md](../BUILD.md) for the full test suite and packaging checks.

For implementation work, start with `src/window.rs` for window commands, `src/editor/` for notebook editing and tools, and `Shared/src/calculations` for the shared notebook engine and native document blocks. The product's reference and block-copy logic starts in `src/editor/references.rs`; MCP tools start in `src/editor/assistant.rs`. Inspect the existing implementation and preserve its full behaviour.

Use the paired notebooks and Markdown examples as stable regression fixtures. The recorded expectations include **1 184,33 kr** per person in Studio.solve and **30,00 m³** with a footnote in Measurements. Compare actual fixed Markdown with the expected output before changing it, and verify that the Markdown can be opened and exported as PDF in Writer without the notebook.

For relevant calculation or publication changes, check internal results before formatting, displayed values, fixed Markdown and a Binder insert. Select cases from the actual affected features and existing tests, including dependent references, chart provenance, column names and local overrides when these are involved. For changes to reference editing, exercise duplicate-name pastes, dependent expressions, chart labels and undo. For affected multi-page exports, check formula visibility, repeated headers, table tag order and saved metadata. Use the relevant workspace checks for styles, output profiles and both platforms.

## License

Personal and commercial use is free. You can sell your work. Selling the software or its code, charging for access or bundling it with a product for sale requires written permission.

Open **About Linje Solve** for the version, [Linje Community License 1.0](../LICENSE) and **Third-Party Licenses**. Each build includes the applicable entries from the [workspace inventory](../legal/THIRD-PARTY.txt).
