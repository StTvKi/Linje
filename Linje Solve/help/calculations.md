# Linje Solve User Guide

In **Help**, switch between **User Guide** and **Writing Calculations** for examples you can copy.

Solve starts with a blank notebook by default. To clear a temporary calculation, choose **New Notebook** and discard the draft.

Choose **Help → Open Example Notebook** to try the workshop budget in an unsaved copy. To see it each time you start Solve, enable **Settings → Files → Show example at startup**.

New notebooks use `.solve`. You can open an existing `.tall` file and save it in place. Use **Save As** for a separate `.solve` copy.

Use **Tools** at the top left to hide or show the tools. In PDF view, opening the tools returns you to Split.

Click or drag the switch at the top to choose **Source**, **Split** or **PDF**. In narrow windows, hover over an icon to see its name. **Fit** follows the window. Zooming in or out locks the displayed percentage, even when you resize the window or toggle a panel. Click the zoom label for a fixed 100% scale with one screen point per PDF point. Use the fit button to return.

Tool windows and Settings open in one of two sizes, depending on the controls they contain. Drag the lower-right corner to resize the window. Scroll through longer forms while the buttons at the bottom stay in place.

In a new blank document, open one of the last five files or choose **Clear list** to remove only the shortcuts. Add content to enable PDF export. Hover over an underlined error for details.

Choose **View → Suggestions** or press **F2** to show or hide suggestions. Esc closes the row. Type the first two letters of a function or an earlier name. Click a suggestion or press Tab to accept the first one. Try round( or convert( to see an example with arguments.

Write one calculation per line. Linje Solve shows each result in the margin and updates it when you edit an earlier line.

```text
# Workshop estimate
Labour = 7.5 * 820 kr
Materials = 1 250 kr
! Subtotal = sum()

VAT = Subtotal * 25%
! Total = Subtotal + VAT
```

Change `7.5` to `8` and the total rises from **9 250,00 kr** to **9 762,50 kr**. Click a result to copy it. Move the cursor to a group total to see its line range and item count. Hover over a result to check direct references and the preceding group break.

To reuse a formula, select its text and copy, cut or paste with ⌘C, ⌘X or ⌘V on macOS and Ctrl+C, Ctrl+X or Ctrl+V on Windows. To share the results without formulas, choose **Edit → Copy Document as Markdown**.

- Use `=` to name a value and `ans` to reuse the previous result.
- Use `sum()` to add the current group. A blank line, heading, text or emphasized result (`!`) ends the group.
- Choose **Help → Writing Calculations** for more examples, including units and percentages.

## Choose what to hand over

- **Recalculate later.** Save the `.solve` file with its `// tall-layout` header. Change one input and check the dependent values, units and chart before sending.
- **Reuse the numbers.** Choose **Edit → Copy Document as Markdown** for a fixed snapshot. A later edit in Linje Solve leaves that copy unchanged. Copy again to refresh the results.
- **Publish.** Check the visible formulas, column labels and rounding in the page preview. Insert the notebook in Binder for a book or export a separate PDF. Check important numbers by copying them from the finished file.

## Appearance

In **Settings → Appearance**, choose **System** to follow your computer’s light or dark setting, or select **Light** or **Dark**. **High contrast** uses white text on black with yellow highlights. **Office** uses a light background and a proportional sans-serif font in the editor.

Try **Midnight** with the workshop estimate above. In `VAT = Subtotal * 25%`, the name, reference, operator and number have distinct colors on a dark background. Look for blue references, pink functions and gold units. The editor also highlights chart and column settings.

The theme and **Text size** leave the calculations, page layout and PDF unchanged.

## Language and dates

In **Settings** (⌘, on macOS or Ctrl+, on Windows), choose English or Norwegian Bokmål. **Follow language** uses American dates (12/18/2026) for English and Norwegian dates (18.12.2026) for Bokmål. Select **American**, **Norwegian** or **ISO 8601** (2026-12-18) to keep a format when switching languages. The setting controls automatic dates. It leaves typed text and stored date values alone. Each app has its own preferences.

Under **Files**, choose a default folder and a suggested filename for new notebooks. Use the first heading alone or with today’s date, or keep **Untitled.solve**. Confirm the name and location when saving.

## Mix notes and calculations

Write ordinary notes directly. Linje Solve looks for a complete expression on each line. A sentence such as `2 people arrive at 10:30` stays a note. You can mix English and Norwegian in the same notebook.

```text
2 voksne og 3 barn. Avreise kl. 10:30.
Mat: 800 kr
Billetter er 450 kr
Kaffe 85 kr
! Sum
```

The total is **1 335,00 kr**. A short label followed by a currency amount names an expense. Use `:`, `er`, `is` or `=` for longer names. Use `=` when you want Linje Solve to flag an incomplete calculation. Notes end the group and leave `ans` and named values available.

| Try | Or type | Result |
| --- | --- | --- |
| `Hva er 25 prosent av 800 kr?` | `25% of 800 kr` | 200,00 kr |
| `Hvor mange prosent er 15 av 60?` | `What percentage is 15 of 60?` | 25,00% |
| `500 kr med 20% rabatt` | `20% off 500 kr` | 400,00 kr |
| `800 kr med 25% mva` | `800 kr increased by 25%` | 1 000,00 kr |
| `10 km i miles` | `10 km in miles` | 6,21 mi |
| `1 time og 30 minutter i min` | `1h 30min in minutes` | 90,00 min |
| `5 pluss 6 ganger 3` | `5 plus 6 times 3` | 23,00 |

## Enter everyday calculations

| Input | Meaning |
| --- | --- |
| `test = 5(5+6)` | Multiply by the expression in parentheses to get 55. |
| `2π` | Twice pi. You can also type `2 * pi`. |
| `3^2 + √81` | Square 3 and add the square root of 81. |
| `1.25e-3` | Scientific notation for 0.00125. |
| `200 + 15%` | Increase 200 by 15 percent. Use `200 - 15%` to decrease it. |
| `200 * 15%` | Find 15 percent of 200. |
| `log(100) + ln(e)` | Add a base-ten logarithm and a natural logarithm. |
| `sin(pi / 2)` | Trigonometric functions use radians. |
| `round(10 / 3; 2)` | Round the value used in later calculations. |
| `10 km = convert(10; km; mi)` | Name a conversion. An exact earlier name takes priority over a quantity. Use `(10) km` for the original distance. |

Use a comma or point for decimals and spaces for thousands. Both `1.250,50 kr` and `1,250.50 kr` work. For an ambiguous amount such as `1,250 kr`, write `1 250 kr` for a thousand or `1,25 kr` for one and a quarter. An invalid price also flags its group total. A plain decimal such as `1,250` retains its decimal meaning. Multiplication and division have equal priority and run left to right. Use parentheses to group a denominator. Hover over a function in **ƒx** for an example. The status bar explains errors and takes you to the affected line.

## Work with text and tables

To display a calculation as plain text, use **Aa** or type `// 2 + 2`. The prefix stays out of the printed document.

### Rename and copy calculations

Names are unique throughout the notebook. Select a name on its definition line and type the new name to update its references and charts. Paste a complete block on a fresh line to give duplicate names suffixes such as `_2` and update references inside the copy. References to names outside the block still point to the original values. Undo reverses the edit. Check ambiguous expressions and existing errors manually. Broken values affect dependent calculations. Click the error in the status bar to visit the affected lines.

### Table headings

Use **Column names** on the left to set document defaults or choose **This table** inside a calculation block. **Use document names** removes its override. Copy the first line along with the calculations to carry the override to another table.

```text
// @columns ["Material","Quantity","Cost"]
Timber = 4 * 250 NOK
```

Attach a footnote to a name with `Root[^1] = sqrt(9)` and add `[^1]: Square root.` on its own line. This keeps the reference away from the number.

## Convert units

Choose **Convert** to choose or type units, swap them, see the result and insert a formula. Use semicolons between arguments. The first argument can use earlier values.

```text
Travel = 10
Distance = convert(Travel; km; mi)
Speed = convert(100; km/h; m/s)
Temperature = convert(68; °F; °C)
Density = convert(2; kg/m³; g/L)
Fuel = convert(4; USD/galUS; USD/L)
Rent = convert(100; NOK/m²; NOK/ft²)
Energy = convert(1; kWh; MJ)
```

Unit symbols are case sensitive. Use `galUS` for US liquid gallons and `galUK` for imperial gallons. Use `K`, `°C` or `°F` for absolute temperatures. Enter a change as `10 Δ°C` or subtract two temperatures. For example, `Rise = 20 °C - 10 °C` followed by `Rise in °F` gives **18 Δ°F**. Adding this rise to 10 °C gives 20 °C. Use average() to average temperatures in the same unit. Use `*` for products and `/` for division within unit arguments. Addition and subtraction use the first compatible unit, so `2 kg + 250 g` gives **2,25 kg**. Use a common unit for group totals. A Norwegian `mil` is 10 km. Use `mi` or `miles` for statute miles.

The currency menu inserts NOK, SEK, DKK, EUR, USD, GBP, CHF, CAD, AUD, JPY or CNY. Existing `kr`, `$`, `€` and `£` mean NOK, USD, EUR and GBP respectively. For a price per unit, keep the same currency on both sides. Linje Solve does not apply exchange rates.

## Charts and shared results

Choose **Charts**, select the named results and use the arrows to change their order. New charts go at the end to preserve calculation groups. Place the cursor on the chart line to reopen and update it. Right-click a named result and choose **Add bar chart at end** for a shortcut.

Choose **Functions** to pick earlier results, edit arguments and preview the answer. Use **Convert** to change a conversion and **Footnote** to edit a note at its calculation. In **Navigator**, choose headings, named values, charts or notes and search the list. Insert a reference to an earlier calculation or copy its current value. Drag the dividers to resize Navigator, the editor and the preview.

If you select part of a number or a named reference, **Functions** and **Convert** use the entire number or reference.

In **Functions**, finish the argument and move to the next field to check it. If the expression is incomplete, the footer explains what needs attention. Click a shortened message to read it in full.

For a chart added directly from a result, Linje Solve uses named rows from the same group with matching units. Edit the list of names to adjust the order. You can also add a chart by naming the calculations in the order you want. For example,

```
North = 120 kr
South = -35 kr
Total = North + South
// @chart North, South, Total
```

Use up to 64 values with the same unit. The bars follow the unrounded numbers and share a zero line. Preview and PDF update with the calculations. Markdown export keeps a fixed list of the displayed results.

With Codex, use chart with path and labels for a preview or add pdf_path for a separate PDF. For Linje Writer and Linje Layout use png_path to save a cropped image. In Linje Writer, insert `![Results](Bars.png)` and in Linje Layout use `image: Bars.png` in a Box. The saved image is a snapshot. Regenerate it after changing the notebook. Use export_results with labels and fields_path to share the displayed values. Insert {{tall.Total}} in a template. After a notebook change, export the results again and review fill_template before replacing a copy. Previously filled files stay unchanged.

## Rates, charts and table labels

Multiply a rate by its matching unit in either order. For example, `72 m² × 36000 kr/m²` gives 2 592 000 kr. A 10 kWp system at 950 kWh/kWp gives 9 500 kWh. Write the slash in the rate without spaces. Use spaced division between quantities to calculate a rate.

Right-click a result to choose a chart. Use `// @line Jan, Feb, Mar` for a line chart and `// @grouped JanPlan, JanActual, FebPlan, FebActual` for paired bars. Both use 2–8 named results in the same unit. The MCP chart tool accepts bars, line and grouped as kind. Saved charts track the notebook through a neighboring `.ark.json` file.

Use `// @document-columns ["Post","Beregning","Resultat"]` once to label every table. A `// @columns` line immediately above a calculation overrides the headings for that table. inspect_document lists each table's line range, headings and local directive. In a template, put `// @project-style {{project.style}}` on the first line to use the style from Binder.

## Find and preview

Press **⌘F** on macOS or **Ctrl+F** on Windows. Type a word or value to select its first match. With the search field focused, press Return or Shift–Return to move between matches. Press Escape to return to the notebook.

Open **Find and Replace** with ⌥⌘F on macOS or Ctrl+H on Windows. **Replace** changes the current match. **Replace All** edits all matching text in one undo step. This includes names and formulas. Review the results after replacing text. To rename a calculation and update its references, edit its definition directly.

Use **Split** or **PDF** to see the printed pages. Hold **⌘** on macOS or **Ctrl** on Windows and scroll over the page to zoom around the pointer. **Zoom to Fit** returns to the current page.

Click **Preview sync on** or **Preview sync off** next to the calculation count in the status bar to toggle synchronized scrolling. Turn it off to scroll each pane independently. Click a notebook line or a printed row to jump once in the other pane. Linje Solve remembers the setting separately from Linje Writer.

Under **Layout & Export → Document Style → Document Structure**, turn on **Show table of contents** and type a **Contents title**. Leave it empty for “TABLE OF CONTENTS”.

## Save and share

Save the editable notebook as a UTF-8 `.solve` file. **Show line numbers** affects only the editor.

**Auto Save** updates the original file after a pause of about 1.5 seconds. The save status appears next to **Auto Save** in the status bar. Click **Auto Save** there or use Settings to change your preference. A new document needs a successful manual save first. **Auto Save paused** means the preference is on and the file is waiting for that save. The dot beside the filename indicates unsaved edits.

If you close or replace the notebook while it has unsaved changes, choose **Save**, **Don’t Save** or **Cancel**. This also applies during the pause before Auto Save. Turning Auto Save off cancels a pending write. **Unsaved changes** stays visible until the file is updated.

Recovery stays on with either setting. A local draft protects your work from the first edit. After an unexpected quit, review any restored draft and use **Save** or **Save As…** to resume automatic saving. Discarding changes removes the draft.

If you see **Recovery · Retry**, save a copy in a writable folder now. The app retries draft storage automatically. Click the warning to retry immediately.

## Compare versions

Click **File changed on disk…** and page through the differences between the open notebook and the file on disk. **Save a Copy…** keeps both versions. **Reload** discards unsaved edits and loads the saved file. **Overwrite** replaces the saved file. **Cancel** leaves the notebook open. After a move or rename, choose **File unavailable…** and **Find Original…** to reconnect the same unchanged file. For a disconnected drive or a read-only file, use **Save As…** to save a local copy.

When closing with unsaved changes, choose **Save**, **Don’t Save** or **Cancel** to keep editing. If saving fails, the notebook stays open.

## PDF metadata and checks

Choose **Layout & Export → Advanced Settings → PDF metadata** to override the automatic title or enter author, organization, subject, comma-separated keywords, copyright, document number and revision. Save the notebook to keep the fields in its layout header. Older versions of Linje Solve may treat an unfamiliar layout header as text. These fields are visible in the PDF properties and XMP.

Before writing the file, Linje reopens the finished PDF in memory and checks the page count, page sizes, metadata and embedded fonts, including fonts in placed pages. A failed check stops the export and leaves any previous file intact. This check does not certify PDF/A, PDF/UA or PDF/X. The local MCP tool **inspect_pdf** reports metadata, language, XMP presence, fonts, links and bookmark availability for a saved PDF.

A revision in the PDF properties is independent of a version typed on the page. Check both when you publish. If the revision is filled in, the archive copy includes its XMP field definition. Readers can interpret the metadata locally. Keep sensitive details out of these public fields.

## Archive a PDF

Choose **File → Export PDF/A-2b…** to save an archival copy of the current document. The choice applies to this export only. Keep the editable source separately.

Linje embeds an sRGB colour profile and checks the archive metadata and resources before saving. Image edges can look slightly different because PDF/A disables image interpolation. If your archive requires proof of conformance, validate the finished file with veraPDF using the PDF/A-2b profile.

## Prepare a print copy

Choose **File → Export PDF/X-4…**. Select the CMYK profile supplied by your printer for the paper and press (.icc or .icm), then save a separate PDF. Linje embeds the profile and keeps colour-managed RGB content for conversion by the printer.

The page size is the final trim size. Linje adds no bleed or crop marks. Link text stays visible without interactive links. Ask the printer to preflight the file before production, especially if they require bleed or CMYK-only artwork.

Colours can look different when a PDF reader simulates the press, especially where transparent layers overlap. Check the saved print copy with the printer’s profile and request a proof for colour-critical work.

Review **PDF/X-4 preflight** before saving. Check the trim size, output profile, detected colour spaces and embedded fonts. Review pages flagged for transparency or incomplete checks. Linje measures each image at its printed size. Below 300 ppi, consider using a higher-resolution image or placing it at a smaller size. Follow the printer’s resolution requirements.

You can proceed after an advisory or cancel before the PDF is written. Errors such as an invalid profile or a missing embedded font stop export.

If Linje rejects the profile, ask the printer for a complete CMYK output profile in ICC v2 or v4 format. With the local **inspect_pdf** tool, check **pdf_details.print** in the saved copy. Compare **profile.sha256** with the checksum of the profile supplied by the printer. **trim_matches_media_pages** should match the page count for an Linje print copy.

## PDF reading order

Manual testing of exported PDFs with VoiceOver on macOS and NVDA on Windows is still pending. Automated checks cover document structure. How a screen reader announces the content and handles navigation remains unverified.

PDF export automatically tags headings and paragraphs for screen readers. Notebook titles are tagged H1 and their sections H2. Sections before the first title are tagged H1 so readers can navigate a notebook without a title. This leaves the printed headings unchanged. Each calculation row reads one cell at a time, including wrapped lines. Running headers and footers stay outside the reading order.

Calculation tables identify column headings and data cells, even across page breaks. Use descriptive column names to make each value easier to understand. Active links are tagged for navigation.

Backgrounds and table rules are excluded from the reading order. Explain key trends in text and include the values when a chart needs to be understood without seeing it.

Linje adds Unicode maps for MacRoman and supported East Asian character collections when the font has no map. On macOS, Linje also uses the text behind individual characters to fill gaps in some TrueType fonts. It skips ambiguous matches. This helps PDF readers search and copy text. In **inspect_pdf**, **fonts_without_to_unicode** lists fonts without an explicit map.

In **inspect_pdf**, **tagged** indicates that a structure tree is present. Under **pdf_details.headings**, **by_level** counts H1 through H6 across the whole file. **level_jumps** counts times the structure skips a level. **first_jump** locates the first such heading. If **headings** is null, the structure is unavailable or unreadable. Check the reading order with a screen reader before sharing.

## Layout and export

In **Layout & Export**, click each of the three headings to open or close it independently.

Choose **Layout & Export → Document Style → Defaults for new notebooks…** to set the initial style, paper size, orientation, decimals and whether to show calculations. The open notebook stays unchanged.

Use the controls directly under **Document Style** to change the style, paper size and orientation of the open notebook. New notebooks start in **Contemporary** unless you choose another default. Its alternating sage-green rows make figures easier to follow. Notebooks without layout settings open in **Technical** with two decimal places. The other styles are Signature, Corporate, Editorial, Literary and Journal.

In the same section, use **Show calculations** to include the formula column. For **Decimals**, choose **Automatic** or 0 to 12 places. The default shows trailing zeros, so `12.5` appears as **12,50**. Display precision leaves later calculations unchanged. Under **Document Structure**, set heading numbers, the title page and the table of contents.

**Header & Footer** has separate left, center and right fields for each. Click **+** next to a field to insert `{date}`, `{filename}`, `{page}` or `{pages}`. Try `Page {page} of {pages}` or clear the fields to hide numbering. Use `{pdf.author}` for the author entered through **Edit PDF metadata**. The optional `// tall-layout` header stores these choices and document column names.

**Advanced Settings** includes **Document language** for PDF and Word exports. Keep the display language or choose English or Norwegian Bokmål. Open **Typography**, **Letter spacing**, **Margins** or **PDF metadata** to adjust individual settings. Use the reset control beside a measurement to restore its inherited value.

Linje Solve keeps headings and short introductions with the first items or calculations. The style influences how much blank space Linje Solve allows before splitting a group. It prefers to keep short groups together. When moving a larger group would leave a large blank area, Linje Solve can split it between items or rows. Tables repeat their column names on each page. Linje Solve aligns matching columns across the notebook. A table that needs more room than the shared widths allow can use its own widths. A few short paragraphs may move together to avoid a nearly empty final page.

Open **Layout & Export** with ⌘E on macOS or Ctrl+E on Windows. Click **Export PDF** to save the page preview. Use the arrow beside it for PDF, PDF/A-2b, PDF/X-4, **Word Document** or **Markdown**. The File menu offers the same formats.

**Word Document** saves a separate editable DOCX with tables, notes and chart images. **Show calculations** controls the formula column. Word lays out the pages again. **Markdown** saves fixed results to an MD file. To paste them into Linje Writer, choose **Edit → Copy Document as Markdown**. Keep the original notebook for recalculation and export again when inputs change.

Click the first error in the status bar to select its line. Click the error count or press ⌘4 on Mac or Ctrl+4 on Windows to open **Document Errors** at the bottom of the window. Select any error to go to its line. Use **Copy** for one error, **Copy All** for the list or **Save Report…** for a separate text file.

Before sharing a calculation, correct the first error and check the dependent lines again. In the workshop estimate above, check both Subtotal and Total after changing the hours. An earlier Markdown copy keeps the old values.

If the notebook contains errors, Linje Solve shows the number of affected lines and the first problem before exporting, printing or copying as Markdown. Choose **Continue** to keep valid results and show **—** for results with errors. Choose **Cancel** to return to the notebook.

| Example | Notebook | Markdown export |
| --- | --- | --- |
| Workshop budget | [Studio.solve](../examples/Studio.solve) | [Studio.md](../examples/Studio.md) |
| Units and footnotes | [Measurements.solve](../examples/Measurements.solve) | [Measurements.md](../examples/Measurements.md) |

## Work with Codex

Ask Codex to create a notebook from scratch, for example “Use Linje Solve via MCP to calculate the area and cost of flooring. Deliver the .solve file and a PDF.” Codex writes the notes and named formulas. Linje Solve calculates the results. Use the example_source from guide, then inspect_document to check results, units, fixed Markdown and errors by line. Validate and preview the notebook before saving with save_document. Export the PDF from that saved revision. When editing, keep the layout header intact.

## Review an edit in the open window

Open a saved file in the MCP server’s working folder. In Settings, enable **Share open text and selection via MCP**, then close Settings. This shares the current editor text, including unsaved changes, with local clients that have access to the file. Ask your MCP client to read the open text and suggest one replacement. Review the original and proposed wording. Dismiss the suggestion or apply it as one undoable edit. Your usual save settings apply. If the text changes in the meantime, request a fresh suggestion. Turn off sharing or close the document to disconnect.

Use read_open_document for the current text and selection. Use propose_open_edit with its live_revision, find and replace. Saved-file tools operate on the disk copy. Use inspect_layout for measured page positions and preview for a visual check.

For reusable copies, put {{project.title}}, {{document.revision}} or {{tall.Total}} in a text template. Export the matching fields from Binder or Linje Solve. Use fill_template to review the result and save a separate document. Retain the template to refresh it later.

## Check a saved PDF with Codex

Use inspect_pdf with the saved path and a page number starting at 1. It returns the page count, paper size in points, available text and the file checksum (sha256). Use pdf_revision for revision checks and replacements. preview_pdf renders the actual saved page. Windows reads tagged ActualText, which can be absent on imported pages. Check the page image before concluding that a page is empty. Windows uses a separate CPU renderer for MCP previews. For complex imported pages, also check fonts and transparency in the recipient’s PDF reader.

## Version and licenses

Open **About Linje Solve** to see the version, **License** and **Third-Party Licenses**. For Rust, select **Rust standard library** in the list and choose **Open Rust Notices…**.
