# Linje Writer User Guide

Linje Writer opens a blank document. To include results from a Linje Solve notebook, choose **Edit → Copy Document as Markdown** in Linje Solve and paste into Linje Writer.

Keep your existing Markdown files and their settings. Open a chapter from Linje Binder with **Edit in Linje Writer**.

Use **Tools** at the top left to hide or show the tools. **Navigator** beside it opens a separate panel for finding your way around a document. In PDF view, opening the tools returns you to Split.

Drag the dividers to resize **Tools**, **Navigator** and **Layout & Export**. In **Split**, you can also drag the divider between **Source** and **PDF**. The window remembers the split when you show or hide panels. Double-click a divider to restore its default position.

Click or drag the switch at the top to choose **Source**, **Split** or **PDF**. In narrow windows, hover over an icon to see its name. **Fit** adjusts the page to the space available as you resize the window or drag a divider. A percentage means the zoom is fixed. If part of the page is out of view, scroll sideways or click the four-corner button next to **+** to return to **Fit**. Click the zoom label for a fixed 100% scale with one screen point per PDF point.

Tool windows and Settings open in one of two sizes, depending on the controls they contain. Drag the lower-right corner to resize the window. Scroll through longer forms while the buttons at the bottom stay in place.

In a new blank document, open one of the last five files or choose **Clear list** to remove only the shortcuts. Add content to enable PDF export. Hover over an underlined error for details.

Select lines and use **Lists** for bullets or tasks. Replace advances to the next match after the inserted text. In the table editor, click a function. Tab still moves to the next cell.

Choose **File → New Document** (⌘N), write a heading and a paragraph, then open **Layout & Export**. Keep **Contemporary** or choose another **Document Style**. Check the page in **Split** or **PDF** and click **Export PDF**.

## Create a report you can move

1. Save the Markdown in a new folder. Give it one main heading and use the next heading level for sections. Check the order in **Navigator → Headings**.
2. Insert a local image and copy it into the document folder. Describe it in the brackets. Add a separate caption if the printed page needs a figure number.
3. Use **Split** to check tables, notes and page breaks. Save, then export to a different filename. Open the PDF and try the bookmarks, links and search.
4. To move the report, copy the folder with its images and any linked PDF cover. Keep the opening `linje:document` comment. Reopen the copy and check the warnings before sharing.

## Appearance

Open **Settings → Appearance**. Choose **System** to follow your computer’s light or dark setting, or choose **Light** or **Dark** yourself.

- **High contrast** uses white text on black with yellow highlights.
- **Midnight** highlights links and formulas on a dark background. Try a **Code block** with the language `rust` to see separate colors for keywords, strings, numbers and comments.
- **Office** uses a light background and a proportional sans-serif font. Long lines can wrap differently in the editor.

In **Source** and **Split**, highlighted lines such as `<!-- linje:pagebreak -->` control the layout. Inside a code block the same line is an example. The theme and **Text size** leave the preview and exported PDF unchanged.

For Japanese, Chinese and Korean characters missing from the editor font, Writer uses available system fonts. If a character still appears as a box, check the page preview. The editor and the page use separate fonts.

## Language and dates

In **Settings** (⌘,), choose English or Norwegian Bokmål as the **Display language**. **Follow language** uses American dates (12/18/2026) for English and Norwegian dates (18.12.2026) for Bokmål. Select **American**, **Norwegian** or **ISO 8601** (2026-12-18) to keep a format when switching languages. The setting controls automatic dates. It leaves typed text and stored date values alone. Each app has its own preferences.

To write in Norwegian with English menus, select **Layout & Export → Advanced Settings → Document language → Norsk bokmål** and save. This sets the spelling language and the callout titles in Preview and PDF. For example, `[!WARNING]` appears as **Advarsel**. The Markdown tag stays in English.

Set **Settings → Language and dates → Document language** for documents without a saved choice. **System Default** uses the system spelling settings and the display language for callout titles.

## First save

Under **Settings → Files**, set **Suggested filename** to **Untitled.md**, **First heading** or **Date and first heading**. Linje Writer uses the first heading in the document, without Markdown formatting. The date follows your date format. If there is no usable heading, Linje Writer suggests **Untitled.md**.

Choose a **Default folder** or use **Reset** to return to the system default. You can change the name and folder in the save dialog, including when closing an unsaved document. If the folder is unavailable, Linje Writer uses the system default. For a saved file, **Save As…** starts with its current name and folder.

## Read a saved PDF

Choose **File → Open…** (⌘O), drag a PDF into Writer or choose **Open With** in Finder or File Explorer. On Windows, select the extracted Linje Writer.exe if needed. PDFs open read-only in a tab or window according to your file settings. Use **Print…** (⌘P) to print the PDF. Keep the Markdown source for editing.

- Open **Pages** to browse thumbnails. Use the arrows at the bottom left to turn pages, or enter a page number and press Return. With a thumbnail focused, use Page Up and Page Down to turn pages, ⌘+ and ⌘− to zoom, and ⌘0 to fit the page.
- Open **Bookmarks** to see the heading levels and page numbers. Click an arrow to show or hide subsections. Click a title to jump to the heading at your current zoom. If the PDF only specifies a page, Writer goes to that page. The highlight follows your reading position as you scroll. Both panels start closed.
- Select **Fit Width** for reading. In very wide windows, Writer centers the page and limits its width for easier reading. Use **+** to enlarge it further. Use the four-corner button to fit the page, click the zoom value for 100%, pinch or hold **⌘** and scroll.
- Use **Find** (⌘F) to search. Drag over text on one page and choose **Copy** (⌘C). Double-click a word to select it. Scans without a text layer cannot be searched. Fonts and text order can affect selection and copying.
- Click an internal link to go to its destination. Web links open in your browser.
- Open **Document Info** to see file details, the current page size and metadata. Right-click the filename to copy the full path. Hover over an abbreviated value to see the original or right-click to copy it.
- Expand **Technical Information** to check bookmarks, tagging, declared PDF profiles and font embedding. Writer shows each font name once per list. Hover over a list to see all the names as stored in the PDF. Validate compliance separately.

The **PDF** switch in a Markdown document shows your current layout. After a single PDF export, choose **Open PDF** in the status bar to inspect the saved file or reveal it in its folder. To open it every time, enable **Settings → Files → Open PDF automatically after export**. Reopening the PDF keeps the page number and zoom when possible.

The reader accepts unlocked PDFs up to 512 MiB and 100,000 pages. Search and selection use up to 100,000 characters per page. For password prompts, forms, annotations or optical character recognition, use a dedicated PDF application.

## Document tabs

Choose **Settings → Files → Open documents in tabs** to open new documents, templates and files in tabs. With this setting off (the default), each document opens in its own window. This also applies to files opened from Finder or File Explorer. Writer can reuse an untouched blank window for a file or template.

With tabs on, choose **File → New Tab** (⌘T) or **+** for a blank tab. **View → Tab Bar** (⇧⌘T) shows or hides the bar without changing where documents open. Switch with Ctrl+Tab and Ctrl+Shift+Tab even when the bar is hidden. A dot marks unsaved changes.

If you turn tabs off, existing tabs stay accessible until you close them. New documents open in separate windows. When only one document remains, the tab bar disappears and ⌘W closes the document.

Choose **File → Close Tab** (⌘W) or click the × on the tab. Closing the last tab closes the window. Auto Save and recovery work separately for each document. Sharing via MCP stops when you switch tabs.

On macOS, all Writer windows share one Dock icon. Opening a file again brings its window and tab to the front. **File → Close Window** (⇧⌘W) closes all tabs in that window. Closing the last window quits Writer. **Quit Linje Writer** (⌘Q) closes all windows. Writer asks about unsaved changes before closing.

On Windows, opening a file again in the same window selects its tab. Separate windows can hold different edits to the same file. Compare changes before saving or use **Save As…** with another name to keep both versions.

## Create, open and save

Choose **New Document** to start with a blank page.

Use **Open…** (⌘O) to open Markdown, plain text or a PDF. Save your source with **Save** (⌘S). Use **Save As…** (⇧⌘S) to save under a different name or in another folder. Your Markdown remains editable in other text editors. Linje Writer saves document layout and spelling choices in a Markdown comment when needed.

To replace another Markdown or plain-text file, choose **File → Save As…**. Open the folder containing the file, use its exact name including the extension, and confirm the replacement. You continue editing the selected file. The previous file stays as it was on disk. **Cancel** keeps your edits open.

If the selected file changes before Linje Writer can save, choose it again after checking the changes. If saving fails, the message tells you whether Linje Writer has saved a current recovery draft. Use **Save As…** to save elsewhere.

When you close a tab or window, replace a document or quit (⌘Q), Writer asks about each document with unsaved changes. This includes edits still waiting for Auto Save, even if you opened another window.

- **Save** writes the changes to the file. For a new document, choose a name and location.
- **Don’t Save** discards those edits and the local draft. The last saved file stays intact.
- **Cancel** keeps the document open. Cancelling the file dialog or a failed save also stops closing.

Auto Save resumes on its normal schedule if you keep editing with it enabled. If you choose **Reload** during a file conflict, Linje Writer discards your local edits and keeps the version from disk open.

Choose **File → New from Template…** (⇧⌘N) to open a template in Split View. Preview shows its style immediately. Replace the example text with your own and adjust the layout as needed.

- **Decision Brief** uses **Contemporary** to compare options, highlight a consideration and assign the next step.
- **Personal Letter** uses **Signature** for a dated letter with a greeting, a follow-up and a closing.
- **Project Report** uses **Corporate** for a title page, linked contents, numbered sections, a progress table and action items.
- **Magazine Feature** uses **Editorial** for an opening headline, two-column prose, a pull quote and a source note.
- **Short Story** uses **Literary** for an A5 story with a scene break and indented prose.
- **Operations Runbook** uses **Technical** for a single-page procedure with a command, a decision diagram, a response table and a checklist.
- **Research Note** uses **Journal** for a short study with an abstract, data table, formula and source note.

In **New from Template…**, search by name or style. Previously saved layouts remain available under **New from Template… → My Templates**.

## Write and navigate

Long lines wrap automatically. A small indent marks each continuation, and the line number stays beside the first row. The status bar shows your line and column in the Markdown source. Wrapping adds no spaces or line breaks to your file.

Press **Return** once to start a new source line. In ordinary prose, Markdown usually joins these lines into one paragraph. Press **Return** twice to leave a blank line and start a new paragraph.

- **View → Markdown** (⌘1) shows the editable source.
- **View → Split View** (⌘2) shows the source beside **Preview**. Scrolling the document body follows the corresponding Markdown without moving the caret or changing the selection. You can browse the generated title page and table of contents without moving the editor.
- Use **Linje Writer → Settings…** (⌘,) for **Light**, **Dark** and **Show line numbers**.

Open **Navigator** and choose a list from the menu at the top. Each open document remembers its list until you close it. Click an entry to go to its source.

- **Headings** opens by default. It follows the heading levels and shows the same numbers as Preview when **Number headings** is on.
- **Letter spacing** lists paragraphs and headings with a local value, including an explicit 0 %. Click the pencil on the current entry to edit or reset the value. **Show local adjustments** under **Advanced Settings → Local adjustment** takes you back to the list. Automatic fine-tuning stays out of the list.
- **Page breaks** shows manual breaks with the start of the content that follows.
- **Notes** lists each note once, in order of first reference. Click an entry to find that reference. Use **Go to note text** and **Go to reference** to move between the two.

The status bar stays below **Navigator** and **Layout & Export**. It always shows the word count. The **−**, **+** and **Zoom to Fit** buttons stay visible and are active when **Preview** is open.

Click **Preview sync on** or **Preview sync off** next to the word count in the status bar to toggle synchronized scrolling. With it off, scroll each pane independently. Click a line of Markdown to show it in Preview, or click printed text to place the caret in the corresponding source line. Each click makes a single jump. Links keep their usual action. Click a table of contents entry to go to its heading in both panes. Linje Writer and Linje Solve remember this setting separately.

**Preview** fits the page to the available space. Hold **⌘** and scroll over the page to zoom around the pointer. Hold **Shift** and scroll to move sideways on a magnified page. Zoom affects only Preview. PDF and print keep the original page layout.

Click **Find** next to **Spelling**, or press ⌘F to search the Markdown. The search bar highlights matches and shows your position in the results. Press Return or ⌘G for the next match and Shift–Return or ⇧⌘G for the previous match. Click **Done** or press Escape to close the bar and return to the editor. **Edit → Find → Find and Replace…** (⌥⌘F) also opens the existing replacement controls.

Select text in the editor or press ⌘A to select all. Copy with ⌘C or cut with ⌘X. Paste with ⌘V in Linje Writer or another app. Use ⌘Z to undo and ⇧⌘Z to redo.

Use **View → Full Screen** (Control–⌘F), **Window → Minimize** (⌘M), **File → Close Window** (⇧⌘W) or **Linje Writer → Quit Linje Writer** (⌘Q).

## Check spelling on demand

In Markdown or Split View, click **Spelling** or choose **Edit → Spelling → Spelling Review** (⇧⌘K). Choose a suggestion to replace the current word. **Ignore** skips all matches of that word for the current review. Use **Previous** (⌘↑) or **Next** (⌘↓) to move between matches. Click **Done** or press **Esc** to end the review.

The language menu in the review bar changes the same **Document language** as **Layout & Export → Advanced Settings**. **Use Default** returns to the choice in Settings. Spelling stays off during ordinary writing.

## Choose a style

Open **View → Layout & Export** (⇧⌘,) or use the toolbar. Expand **Document Style** to choose a style, paper size and orientation. A short description appears below the selected style. Page size, contents and other explicit layout choices belong to the document.

- **Contemporary** is the default for new documents and Markdown files without a saved style. Ink-blue chapter headings and alternating sage-green table rows help readers follow longer reports. A4 pages have 25 mm margins and room around quotes and callouts. Quotes have a terracotta rule. Flowcharts use softly rounded boxes for steps and ochre diamonds for decisions.
- **Signature** uses balanced serif typography for letters, articles and general reports.
- **Corporate** pairs navy sans-serif headings with fine rules and shaded table headers for policies, procedures and business reports.
- **Editorial** uses a wide opening headline and flowing two-column body text for magazine features and essays.
- **Literary** uses a narrower measure and paragraph indents for sustained reading, stories and manuscripts.
- **Technical** uses a wider text area, tighter spacing and compact tables for manuals, specifications and documents with code, formulas or diagrams.
- **Journal** uses a formal serif style for research papers and analyses.

Editing only the text of a plain file keeps it free of Linje settings. Older files open with a current style. Classic becomes Signature, Modern becomes Technical, Hybrid becomes Corporate and the original single-column Editorial becomes Contemporary. Check page breaks before republishing. Opening a file leaves it untouched. The next save records the current style in place of the old name.

In **Editorial**, start the body with a level 1 heading (`#`) to span both columns. A title page, table of contents or page break can come before it. Text then flows down the left column, then down the right and on to the next page. Wide tables, detailed diagrams, display equations and code with long lines can use both columns. Long level 1 and 2 headings and tables with crowded headers can also span both columns when this saves lines.

Writer compares column breaks before a wide block and on the last page. When a manual page break or a chapter heading starts a new page, Writer also balances the preceding columns if both are in use. If you end the page in the left column, the right column stays empty. When splitting a regular paragraph, Writer tries to keep at least three lines on each side. Columns can end at different heights to keep a heading with its text or avoid adding a page.

**Literary** gives wide tables and diagrams extra room within its default margins and keeps a narrower measure for prose. Title pages, tables of contents and page headers and footers use the full width. If your page is too narrow for readable columns, Linje Writer uses one. Preview, PDF and print use the same layout. The Markdown stays in reading order, with the style saved in Linje Writer’s usual metadata comment.

## Set up the pages

Choose **A4**, **US Letter** or **A5** under **Paper size**. Use **Landscape** for horizontal pages.

Expand **Document Style**, **Header & Footer** and **Advanced Settings** independently. You can leave several sections open. **Export PDF** stays at the bottom. The main button always exports a standard PDF. Open the arrow beside it to choose **PDF**, **PDF/A-2b** for archiving, **PDF/X-4** for printing or **Word Document**. Each choice applies to one export.

For chapters, use **Layout & Export → Advanced Settings → Pagination → Page break before Heading 1**. Write each chapter title as a level 1 heading (`#`).

- **Automatic** is the default. Writer keeps the heading with its opening text and chooses the break.
- **Prefer new page** starts a new page when the current page is at least three-quarters full. Otherwise Writer uses normal pagination.
- **Always new page** starts each chapter on a new page. A manual break or an existing page start adds no extra blank page.

The choice applies to the whole document, including unnumbered chapters. Subheadings, quotes and list items keep their normal flow. Word export keeps **Always new page** as a paragraph property. Word decides soft breaks itself.

Open **Header & Footer** and type in any left, center or right field. Click **+** beside a field to insert **Current Date**, **Page Number**, **Total Pages** or **Filename** at the cursor. For example, `Page {page} of {pages}` counts all pages, including the cover and contents. When you enable a generated title page or table of contents, choose whether the header and footer appear there.

To reuse a PDF property, choose **+** and pick a field under **PDF metadata**. For example, `Rev. {pdf.revision} · {page}/{pages}` combines typed text, the current revision and page numbers. Choose **Edit PDF metadata** to go directly to the fields under **Advanced Settings**. You can also type the fields directly.

- `{pdf.title}` uses the PDF title or the filename when the title is empty.
- `{pdf.author}`, `{pdf.organization}`, `{pdf.subject}`, `{pdf.keywords}`, `{pdf.copyright}`, `{pdf.number}` and `{pdf.revision}` show the corresponding values. An empty field leaves surrounding text intact.
- Type `{{pdf.author}` to print `{pdf.author}` literally.

Under **Advanced Settings**, choose **Document language** for spelling and callout titles. Open **Typography** for body text size, line spacing and paragraph spacing. Use **Margins** for page edges. Keep several sections open together while comparing changes. Each tab remembers your open sections when you hide the panel. Double-click the body text size, line spacing, paragraph spacing or any margin value to use the current style’s setting again. The circular arrow beside the value does the same.

To compare page breaks, open **Layout & Export → Advanced Settings → Pagination** in Split view. Leave **Page fill** at **Standard** and switch **Automatic fine-tuning** between **Off** and **Standard**. Check the reported page and the lines around its break. If only one paragraph needs a change, open **Local adjustment** alongside **Pagination** and check it in **Navigator → Letter spacing**.

Start with both sliders in **Pagination** at **Standard**. Each has five stops. The selected level appears beside each slider title. In a short window, hover over the title or level to read the explanation. Release a slider to update the pages. Double-click it to return to the middle.

- **Page fill** controls where content can split. **Standard** balances blank space against splitting text, lists and tables. **Fewer splits** keeps short paragraphs together more often. **Keep together** can move longer paragraphs and a heading with its opening paragraph to the next page, leaving large gaps. **Fuller pages** splits lists and tables more readily. **Fill pages** allows as few as two items or rows on each side of a split. With fine-tuning on, it also tries tighter default paragraph spacing across the document. The two right-hand stops compare complete layouts and can keep an earlier result to avoid extra pages, large gaps or short last lines.
- **Automatic fine-tuning** controls how much spacing can change. **Off** keeps your spacing and leaves Page fill active. **Subtle** allows very small adjustments. **Standard** compares the original paragraph with alternative line breaks and small changes in letter spacing. Writer can move a word on an earlier line to improve the ending or keep an expression such as 10 kg together. It weighs short lines and repeated hyphens against the shape of the right edge and the space left on the page. **Enhanced** allows larger adjustments. **Strong** allows conspicuous changes. Check the preview, especially with **Fill pages**. Once breaks are chosen, Writer can increase letter spacing on each line except the last in a paragraph. The four stops allow up to 0.2%, 0.8%, 1.6% or 3% of the font size above the document setting. The added spacing changes by at most 0.8% of the font size between adjacent lines. If you chose tighter body text, line filling stops at 0%. With both **Strong** and **Fill pages**, Writer also tries reducing space around headings throughout the document by up to 12%.
- In a single column Writer can compare breaks across several pages. It favours keeping a question with its answer, a short explanation with a code example and a conclusion together. A long list can split more readily than a short one. A question mark or a heading such as **Conclusion** is a clue. Use a manual page break for a required start.
- With fine-tuning on, Writer can redistribute space between paragraphs, around headings and next to figures. From **Standard** through **Strong**, eligible paragraphs in the same section can share a small line spacing change of up to 0.5%, 1% or 1.5%. A separate image with automatic width can shrink by up to 1%, 3% or 5% without changing proportions. Set line spacing or image width explicitly to lock that value. **Subtle** keeps both unchanged. Two-column pages use a separate column balancer.
- Writer checks the resulting page breaks, including unused space in columns and above footnotes. It can keep an extra line to balance two columns or move a short web or email address to the next line to keep it intact. Long addresses can still wrap. For very long paragraphs or complex scripts it can keep the original line breaks. It can adjust several paragraphs per page and reduce space around headings. Default paragraph gaps can shrink by up to 1.5%, 3%, 6% or 9% from Subtle to Strong. Manual page breaks, explicit paragraph spacing and local letter spacing take priority. Even a local 0% locks that paragraph. Lists, tables, headings and paragraphs with notes or formulas are excluded from automatic letter spacing.
- With fine-tuning on, the count shows how many paragraphs use automatic letter spacing. A changed line break alone does not count. After a slider change, Writer reports how many page breaks moved. If those stayed in place, look for the first changed column break or, if the columns also stayed in place, the first changed line break. Two stops can produce the same layout.
- Writer recalculates for preview, PDF and print after edits. Word calculates its own breaks. Only your choice is saved. Standard needs no setting, Off uses `layout.disable_fine_tuning` and the other stops use `layout.fine_tuning_strength` (−1, 1 or 2).

- **Advanced Settings → Letter spacing** adjusts body text (including lists) and headings separately throughout the document. Drag a slider or click the value and type a percentage of the font size. Try −0.5% for slightly tighter body text or 2% for more space in headings. The ranges are −2% to 3% and −5% to 12%, respectively. Check line endings and page breaks after changing spacing. Word approximates spacing in points and paginates the DOCX itself.

To tighten one paragraph, place the cursor in it. Under **Advanced Settings → Local adjustment**, select **Custom letter spacing** and try −0.5%. You can also select several paragraphs and headings first. Even a partial selection affects each whole paragraph or heading. Lists, tables, quotes and code blocks keep their own formatting. A dash means the values differ. Setting a value applies it to the selection. Typing the current value, even 0%, and confirming it sets a local override. Clicking the number alone leaves it unchanged. Choose **Follow document**, clear the checkbox or double-click the local slider to remove the override.

Writer places a comment such as `<!-- linje:tracking -0.5% -->` above each adjusted paragraph or heading. Move the comment with the text when rearranging the source. Clean Markdown omits active spacing comments.

Double-click a slider to reset it. Body text and headings return to 0% independently. For custom spacing, a double-click removes the override. The slider stays visible. Drag it to set a new local value.

Writer stores only nonzero adjustments in the existing `linje:document` comment. For example, `{"layout":{"pagination_balance":1,"body_tracking":-5,"heading_tracking":20}}` means one step to the right, −0.5% and 2%. Page fill is 0 at the centre and spacing uses tenths of a percent. You can leave the Markdown text as it is.

To number headings, choose **Layout & Export → Document Style → Number headings**. End a heading with `{-}` to skip just that heading in the count. Its subheadings take the next number under the nearest numbered ancestor, or start at the top level if there is none. The heading stays in the table of contents.

```text
# Test plan
## Introduction {-}
### Purpose
## Strategy
```

Here **Test plan** is 1, **Introduction** has no number, **Purpose** is 1.1 and **Strategy** is 1.2. **Purpose** remains a level-three heading.

### Place title pages and contents in the text

Place the cursor where the list belongs. Choose **Contents** on the left. Set the title, scope and **Heading depth**, then choose **Insert**. The depth sets the deepest level included in this list. New documents and plain Markdown default to **Heading 2**, which includes `#` and `##`. Choose **Heading 6** for all levels.

Use **Page break** before and after a list to give it a separate page.

```text
<!-- linje:pagebreak -->

<!-- linje:contents -->

<!-- linje:pagebreak -->
```

Writer shows automatic title pages and contents from older documents or Binder as editable lines. Saving keeps these lines, including any page break after the list. Older lists can retain a depth of six levels. Check **Heading depth** to change an individual list.

Choose **Entire document** or **This section** for each list. A local list includes the descendants of the preceding heading up to the next heading of equal or higher rank. Before the first heading it covers the file. For example, `<!-- linje:contents local 3 | Overview -->` lists headings down to level three. An empty list is omitted.

Choose **Title page** on the left. Enter a title, subtitle and details. For a designed page, use **Choose PDF** or **Design in Linje Layout**. Click **Insert**. Even the first page has a line such as `<!-- linje:title 1 -->`. Move that line to move the page or delete it to remove the page. Repeat the same number to share its fields. Each title page stands alone.

To edit either element, click its line in **Source**. Click the tool with the pencil and choose **Update** when ready. **Cancel** discards the draft. Linje Writer stores title page fields in `linje:document`, so restoring the line with the same number restores the page.

End a heading with `{-toc}` to omit just that heading from all contents lists. Its subheadings, number, Navigator entry and PDF bookmark remain. Use both in either order, as in `# Preface {-} {-toc}` or `# Preface {-toc} {-}`. Link to it with `[Preface](#preface)`.

All pages count. Pages containing only manually placed contents follow the contents switches in **Header & Footer**. Mixed pages keep the normal document fields. Generated title pages have their own switches. Linked PDF covers never receive running fields.

### Use a PDF cover

In the **Title page** editor, click **Choose PDF**. Choose a local, unencrypted PDF from any application with exactly one page matching the final paper size and orientation. Use PDF 1.7 or earlier, up to 32 MiB, with the whole sheet visible. Flatten forms and comments and remove attachments first. Cover links are inactive. Complex files may be rejected.

Choose **Design in Linje Layout** to open an editable cover matching the document style, paper size and orientation. Choose the style before opening Linje Layout. Changing the style later keeps the linked PDF as designed. Save the editable .layout file separately. In Linje Layout, choose **Save & Insert in Linje Writer…** and save the PDF beside the document. Keep the editor open and confirm the returned PDF with **Insert** or **Update**. Use Undo to restore the previous title page setting.

If Linje Layout cannot be found, use **Choose PDF…** or **Cancel**. Cancel keeps the current title page and any text you entered. On Windows, use **Locate app…** to select **Linje Layout.exe**. **GitHub Releases** opens the project’s releases page in your browser.

Keep the linked PDF with the document. If you confirm replacement of an existing PDF, select it again in any other documents that use it. **Export PDF Only** saves a PDF without inserting it.

Choose **Use text** to restore the saved title fields.

Keep the PDF with your Markdown when moving or sharing it. Linje Writer saves a path and a checksum. If the file changes or moves, use **Replace PDF** and check the preview. A missing, changed or mismatched cover blocks PDF export and printing. Use a separate filename for the exported PDF.

## Add document elements

Linje Writer keeps headings and short introductions with the content they introduce. A short line ending in a colon or a bold label can introduce a list or table without appearing in the contents. Linje Writer prefers to keep short lists and tables together. When moving a larger group would leave a large blank area, Linje Writer can split it between items or rows, leaving several on each side. The style influences how much blank space Linje Writer allows before splitting a group. A few short paragraphs or sections may move together to avoid a nearly empty final page. An automatic page or column break replaces a horizontal divider at that boundary. Explicit page breaks take priority.

Use the icons to the left of the editor to insert a page break, a table, math, a footnote or endnote, a Mermaid diagram, a code block, a task, a callout, an image or a link. Hover over a tool to see what it does. Place the caret in an existing element and choose the tool marked with a pencil to edit it. In Split view you can also double-click a preview line that starts in an editable element. Links in the preview still follow their destinations.

Use **Help → Cheat Sheet** for copyable examples. Search the guide or the cheat sheet by typing a word in the search field. Clear the field to see the full text. Start with headings, emphasis, lists and links. Linje Writer also supports pipe tables, task lists, strikethrough, footnotes, fenced code, definition lists, alerts and manual page breaks. A limited set of HTML tags provides formatting such as underline, highlight, superscript, subscript and keyboard labels. Details sections become ordinary document content.

- **Tables.** Place a short caption immediately above the table. Long tables can continue across pages or columns, with repeated column headings. Linje Writer measures words and numbers and tightens cell spacing before splitting wide tables into balanced groups of columns. A first column of distinct row labels or row numbers can repeat in each group. Use a heading such as **ID**, **Customer ID** or **SKU** to identify a column of unique codes, including numbers with gaps.
- **Link.** Select text on one line and choose **Link** below **Images**. Check the link text, paste the address and choose **Insert**. Links defined elsewhere stay editable in Markdown.
- **Code.** Choose **Code block** and paste the code without fences. Add a language such as `rust`, `python`, `json` or `sql` for basic syntax highlighting. Code is displayed as text.
- **Callouts.** Select a passage, choose **Callouts** and pick a type such as **Tip** or **Warning**. Check the text and choose **Insert**. Choose **Cancel** to keep the original selection unchanged.
- **Math.** Use `$…$` inside a paragraph or enclose a display formula in `$$` on its own line or on separate opening and closing lines. Linje Writer understands a subset of LaTeX-style notation for scripts, fractions, roots, accents such as `\bar{x}`, Greek letters, operators and simple matrices. When a display expression would shrink below 80% of its normal size, Linje Writer uses more width where available. Very long expressions still scale to fit the page. Unsupported expressions appear as source.
- **Mermaid.** Use a fenced `mermaid` block for simple flowcharts, sequence diagrams, pie charts, Gantt charts, line charts and bar charts. For a pie chart, `pie showData title Project resources` includes the title and the original values in the legend. Gantt charts accept several date formats, an independent date axis, and zero-day milestones. See the Cheat Sheet for examples. Linje Writer draws diagrams locally. If a diagram cannot be drawn, it appears as code and the bottom status bar shows an explanation you can click to jump to the source.

### Insert an image

1. Choose **Images** on the left, then **Choose Image…** to preview a PNG, JPEG or WebP file. Save the document first for relative links. Select **Copy to images/** to keep a copy of the original beside the document. Undo removes the link and keeps the copy.
2. Fill in **Caption** for the text below the image and **Alternative text** for readers who cannot see it. Leave the description empty for decoration. With no caption, Writer displays the alternative text. An italic paragraph or a caption such as “Figure 1. West entrance” immediately below a standalone image takes precedence. End a line with a colon to introduce the next image.
3. Leave **Width** on **Auto** or set a maximum in points. Choose **Position** to insert at the cursor in a separate paragraph, before or after the paragraph, or directly in the text. Use a separate paragraph for a caption in Word. Choose **Insert Image**.
4. To change the picture, caption, description or width, place the cursor in the image markup, click the pencil on **Images** and choose **Update Image**. Move the image folder with the document.

Local files can be up to 128 MiB. The decoder accepts up to 16,384 pixels per side and 256 MiB of pixel data. Writer scales images over 4,096 pixels on the longest side in memory for preview and export. The original stays intact.

For **Web address**, enter a direct HTTPS image address. After insertion, choose **Load External Images…** in Preview and confirm. Redirects are blocked. Each download is limited to 12 MiB.

## Footnotes and endnotes

Choose **Notes** on the left. Pick **Footnote**, **Endnote · Chapter** or **Endnote · Document**. The default comes first. Linje Writer inserts a reference at the caret and takes you to the definition at the end of the Markdown. Type the note there. Undoing the insertion removes both parts together.

Place the caret in a reference or its note text. Click the pencil on **Notes** to open **Edit Note**. Change **Note name** or **Position** and choose **Update**. Enter just the name, for example `source`. Writer updates every reference, the definition and the saved position together. One **Undo** reverses the change.

Under **Entire document**, choose **Default position** and **Numbering**. You can also open **Layout & Export → Advanced Settings → Notes** to check the current defaults. Choose **Note Settings…** there or from **Notes** in the tools panel. The default is continuous numbering with footnotes at the bottom of the reference page. Long notes continue on the next column or page. A top-level heading (`#`) starts a chapter. Chapter notes appear before the next chapter. Document notes follow the last chapter.

- Choose **Default** under **Position** to let one note follow the document setting. **Use default for all notes** clears all individual positions when you choose **Update**.
- Footnotes use 1, 2, 3 and endnotes use i, ii, iii. The first reference determines the number and position. Choose **Per page** or **Per chapter** to restart both series. A prefix such as **2·i** identifies page or chapter 2 when the collected notes need that context.
- If per-page numbering moves a reference back and forth between pages, Writer reserves a fixed width for the markers. If it still cannot verify the numbers and positions, PDF export and printing stop. Check the first reference and any nearby page breaks.
- Hover over a reference in Preview to read the note. Click the reference to follow it and the note label to return to the first reference. The links also work in exported PDFs. In Markdown, hold **⌘** while clicking either marker.
- New notes get short names such as `[^n1]` and `[^n2]`. The name stays with the note when you move text or change its position. The number in Preview and PDF can change. Existing notes keep their names.

You can also write a new note by hand. Choose an unused name without spaces, for example `[^source]` in the text and `[^source]: Further reading.` at the end. Names are case-insensitive. You can refer to the same note several times.

Edit the text after the colon freely. Use the pencil to rename the note. Changing a name directly in Markdown can break references or leave the saved position under the old name.

When moving a reference within a document, cut and paste the marker alone. When copying a note into another document, copy its definition as well. Give both markers a new matching label if that label is already in use, then check **Position** in **Edit Note**.

## Edit a table, equation or diagram

Place the caret inside a table, a supported equation or a Mermaid block. The matching icon on the left gains a pencil and a highlight. Hover for **Edit Table**, **Edit Formula** or **Edit Diagram**, then click to reopen the element. Move the caret outside the element to insert a new one.

Drag the title or the dotted grip to move an editor within Linje Writer. Drag an edge or corner to resize it. The window remembers its position and size during the session. **Cancel** or Esc leaves the Markdown untouched.

- **Math** opens the **Math Editor**. Choose a template or type an expression and check the live preview.
- **Diagrams** opens the **Diagram Editor**. Choose a diagram type and edit the fields beside the live preview or above it in a narrow window.
- Read messages at the bottom of the editor. Click a shortened message to read it in full. Correct any errors before choosing **Insert** or **Update**. Each confirmed change is one document undo step. You can always edit the Markdown directly.

### Insert a formula

1. Choose **Math** on the left. Select **Inline** to keep the formula in a sentence or **Own line** to display it separately.
2. In **Visual**, choose **Fraction**. Type `x+2` in the numerator, press Tab and type `3` in the denominator. Shift+Tab takes you back.
3. To put the numerator under a square root, select `x+2` and click **Root**. You can also click an empty field and choose a template there.
4. Click **Continue** to the right of the fraction and type `+1`. Click **Continue** again to add another term. **Before** moves the caret to the start of the formula. The small dashed boxes let you type between or inside parts of the formula.
5. Check the preview and choose **Insert Formula**. To edit it later, place the caret inside the formula and click the pencil on **Math**. You can switch between **Inline** and **Own line** in either **Visual** or **Source**. Choose **Update Formula** to apply the change.

Writer includes Latin Modern Math. The preview and PDF use it for all seven document styles. Variables appear in math italics. Write `\sin x` for an upright function name, `\mathrm{m}` for a unit, `\mathbf{v}` for a bold vector and `\text{elapsed time}` for words in the document font.

Try `\left(\frac{a}{b}\right)^2` in **Source**. The parentheses grow with the fraction. `\frac` follows the surrounding formula, `\tfrac` keeps a fraction compact and `\dfrac` gives it display size. In a formula on its own line, `\lim_{x\to 0}` places the condition below the function.

To put what you have written under a fraction line, click **Select formula**, **Fraction**, then **Below the line**. Type the top part in the empty field. Choose **Above the line** to start the other way round. To reverse a fraction later, click inside it and choose **Swap top and bottom**.

To work on a smaller part, click inside it and choose **Select more**. Repeat to include the next part around it. You can also drag across fields or hold Shift and click a second field. The outline shows which complete parts will move. Press ⌘A in a filled field to select its text, then ⌘A again to select the formula.

Choose a template for the outlined part. For a power, click where you want it to go in the example. For a matrix, choose the size and click a cell. **Back** or Esc lets you change templates. Esc again clears the outline. To move a part to an existing field, cut it with ⌘X, click the destination and paste with ⌘V. Use ⌘Z to undo.

The tall buttons insert templates at the caret. Selecting text within a field uses the template’s default position. The shorter buttons below open menus. Choose characters from **Greek**, **Relations** and **Symbols**, or use **Accents** to add a mark such as a bar above a letter. **Matrix** offers one to four rows and columns. Tab moves across each row. Press Esc to close a menu and return to the field.

To remove a structure, click in one of its fields and choose **Remove** followed by its name.

**Source** shows the formula without the surrounding dollar signs. Type `\dfrac{\alpha+2}{\sqrt[3]{9}}`, place the caret next to `9` and choose **Visual**. Change the number under the root to `27` and switch back to **Source**. The numerator still reads `\alpha+2`. After saving and reopening the document, you can also place the caret next to the number in Markdown and click the pencil to return to that field.

Switching views keeps the source intact. Some commands appear as code within a field, including a matrix with unequal row lengths. If **Visual** is unavailable, check the commands and brackets in **Source**. **Cancel** leaves the document unchanged. You can undo the entire insertion or update in one step.

### Insert a diagram

Choose **Diagrams** on the left. In **Visual**, choose the kind of diagram you want. **Insert Diagram** adds only the selected diagram. **Cancel** discards the drafts.

- **Flowchart**. Use **+ Step** to insert a step between Start and Done. Choose **Decision** from the shape list for a question, **Start / End** for a terminal or **Circle** for a connector. **Rounded** gives a rectangle rounded corners.
  - Below **Direction**, choose **Orthogonal**, **Rounded** or **Curved** for the whole flowchart. New flowcharts use rounded corners on connections. Straight connections stay straight. Use the menu on each connection to choose a regular, dashed or thick arrow, or a line without an arrowhead.
  - Click in a step and choose **+ Step** to insert below it. If the step has one outgoing arrow to another step, Writer splits that arrow. At a branch, click in the connection you want to split first. Its label stays on the first part.
  - Click in a connection and choose **+ Connection** to add a row below it. Choose the endpoints and line style. If you start from a step, the new connection starts there.
- **Sequence diagram**. Enter a name and choose **Actor** for a stick figure with the name below it or **Participant** for a box with the name inside. Use **+ Message** to select a sender, recipient and line style. Enter the message and optionally turn on **Number messages**.
- **Pie chart**. Replace the example categories and values. Use **+ Slice** for another category. Enter positive values. Writer calculates each share and **Show values** adds the original numbers to the legend.
- **Gantt chart**. Set a start date in the displayed format or choose an earlier task under **Start**. Enter a duration in days or weeks, or choose **End date**. Set status and mark critical tasks or milestones. Keep each task below those it depends on. To start a section, choose **+ Section** on its first task and enter a name. Repeat for each section. Use **×** beside a section name to remove just the heading.
- **Line & bar chart**. Enter a chart title. Each row in the grid represents a category, such as a month. Each further column contains numbers for one series, such as sales. Type the X-axis title and series names in the **Name** row, or paste a table with headings into the top-left cell.
  - Choose **Bar** beside Sales and **Line** beside Target to compare the monthly figures. The preview updates as you edit. The document style sets the colors and point markers.
  - Use **+ Row** for another month or **+ Series** for another set of numbers. Select a value and choose **Delete row** or **Delete series**. Keep at least one row and one visible series.
  - When creating a chart with several series, **Omit** leaves a series out of the chart and its Mermaid source. Your original table keeps that column. When editing an existing chart, use **Delete series** to remove it.
  - Enter a unit such as “Visitors” in **Y-axis title** to label the scale. Choose **Horizontal** for a sideways chart. Select **Y-axis range** to start with the limits shown in the preview. For example, to change **Max** to 50, type both digits and press Enter or Tab. You can also click outside the field. If a series reaches 61, the message at the bottom tells you to set **Max** to 61 or higher.

In a fenced `mermaid` block, put `xychart`, `x-axis [Jan, Feb, Mar]`, `bar "Sales" [35, 58, 42]` and `line "Target" [40, 45, 50]` on separate lines. Use a decimal point in the source. Writer also reads `xychart-beta`.

#### Create a chart from a table

Place the caret in a table and choose **Diagrams**. To use part of a table, open **Table**, select a range and choose **Create chart from table…**. With a single cell active, Writer uses the whole table. When you select just the numeric columns to the right of column A, Writer takes the categories from A. A table with a single numeric column uses row numbers.

Check the preview. Use up to 64 data rows and six series with the same unit. Fill empty cells or omit the series. Writer evaluates formulas in the original table, including references outside the selection. Leave **Linked to table** selected and choose **Insert Diagram**. Try changing the first value in the table. The chart updates with it. A chart that uses all rows includes new rows automatically. A smaller selection keeps its row numbers.

Keep the chart directly below its table. You can put several line or bar charts together there. Writer tries to fit the table and the first chart on the same page or column. If they need more room, they can separate. An explicit page break always wins and keeps the data link.

Edit labels and numbers in the table. Use **Edit Diagram** to change the title, axis limits or series types. If a column disappears, a formula fails or a value falls outside a fixed axis range, follow the Mermaid warning. Restore the column heading or correct the data. **Use as fixed copy** recovers the last stored chart values, which may be out of date.

Choose **Fixed copy** to edit values in the chart or move it away from its table. Older charts stay independent. If their headings and values match the table above, **Edit Diagram → Link to table** connects them.

If you started in the table editor, **Insert Diagram** also applies your table edits. **Cancel** returns to that editor. **Replace table** requires **Fixed copy** and the whole table. Confirm the loss of formulas before replacing a calculated table. Undo restores the previous document in one step.

In **Visual**, the last valid diagram stays visible while a field is incomplete. Finish the edit to see any error in the footer. You can insert or update the diagram once the values are valid.

Use the arrows to reorder rows. Remove a connection or change a dependency before deleting a step, participant or task that is still referenced. Check the preview before inserting.

To edit a diagram, put the caret inside it, click the pencil on **Diagrams** and choose **Update Diagram** when done. **Source** lets you edit Mermaid without code fences. Writer opens diagrams with comments or unsupported field structures in **Source**. Switching views alone preserves the original text. Editing fields can reformat the Mermaid and assign identifiers.

## Table Editor

Click the table icon on the left to start a table. To edit an existing table, place the caret inside it and click the same icon, now labelled **Edit Table**.

Scroll sideways to inspect a wide table. Drag a divider between column letters to resize a column. Double-click the divider to reset it. Widths apply only while this editor is open. They do not change the Markdown, page layout or undo history.

Choose **Insert Table** or **Update Table** to apply the whole change in one undo step. If you press Esc or click **Cancel** with pending changes, confirm **Discard** to abandon them. Choose **Cancel** in the confirmation to continue editing.

- Click a cell and type to replace it. Double-click or use the field above the grid to edit the source. The **H** row holds the column headings.
- Tab moves to the next cell and Shift–Tab to the previous cell. Enter moves down and Shift–Enter moves up. Arrow keys move between cells even while typing in the grid. Click the field above the grid to move the caret with the arrow keys or select text with Shift and an arrow. Moving keeps the current value or formula in the table. Hold Shift with an arrow to extend a selection, drag or Shift-click.
- Copy and paste a selection with ⌘C and ⌘V. Paste from Excel, Numbers or Google Sheets starting at the top left of the destination. Include headings when pasting into **H**. Linje Writer expands the grid for multiple lines and tab-separated text. To keep everything in one cell, click the field above the grid and paste at the caret or over selected text. Line breaks appear as `<br>` and tabs as `&#9;` in the source. Spreadsheet styling stays in the original app.
- Under **Row**, click **+ Above** or **+ Below**. Under **Column**, click **+ Left** or **+ Right**. Each click selects the new row or column. Click again to add another in the same direction. The heading stays first. Use the minus and arrow buttons to remove or move rows and columns. The alignment buttons apply to all selected columns. Click the selected alignment again for automatic alignment. Use ⌘Z and ⇧⌘Z to undo and redo within the window.

### Calculate an estimate

Enter the headings Item, Quantity, Price and Amount. In the first data row enter Labour, `2` and `kr 500,00`. In the Amount cell type `=`, click the quantity, type `*` and click the price. Press Enter. The cell displays `1000,00 kr` and the field above shows `=B1*C1` when you select it.

Enter more items, then select the amounts and click **Σ**. The sum appears below them. If the destination is occupied, Linje Writer inserts a row. You can also click **Σ** in an empty cell to sum contiguous values above it or, if there are none, to its left.

- Each table starts at A1 below the headings. Try `=(A1+B1)*25%`, `=SUM(D1:D3)`, `=AVERAGE(B1:B3)`, `=MIN(B1:B3)`, `=MAX(B1:B3)` and `=ROUND(D1/3,2)`. Use a decimal point inside formulas and commas between arguments. The multiplication sign next to parentheses is optional. Both `=5(5+6)` and `=5*(5+6)` give 55.
- Select a range including spare rows to keep them in the total. For example, `=SUM(E1:E8)` counts the amounts in E1 and E2 immediately and includes E3 through E8 as you fill them in.
- `SUM`, `AVERAGE`, `MIN` and `MAX` skip blank cells and count actual zeros. If every cell is blank, `SUM` returns zero and the other three show `#EMPTY!`. Direct calculations such as `=B1*D1` and `ROUND` still require numbers. Errors in formulas inside a range remain visible.
- In ordinary cells use `500`, `500,00`, `1 250,50 kr` or `25%`. Use spaces for thousands. A value such as `1,250` is ambiguous. Write `1 250` or `1,2500` to make the intended value clear. Linje Writer treats `kr` as NOK and rejects totals combining different currencies.
- Calculations use twelve decimal places internally. Displayed currency amounts have two. Use `ROUND` when later calculations should use the rounded value. GFM has no portable setting for decimal places, so Linje Writer infers the display from the values without adding hidden formatting.
- Moving rows or columns in Table Editor updates references. Inserting inside a range expands it. Deleting a referenced cell, including one inside a range, leaves `#REF!`. Fix the reference or undo the deletion. When editing Markdown directly, adjust references yourself.
- Formulas stay in the Markdown file. Other editors may show them as text. Use `\=example` or inline code to display a literal equals sign at the start of a cell. A pipe inside a cell is written as `\|`.

Hover over an error or select the cell for an explanation. Check missing values, invalid references, circular dependencies, division by zero and mixed currencies. Errors carry through to dependent cells. Linje Writer warns before exporting or printing a document with errors.

The editor supports up to 20,000 cells including headings. Keep at least one heading. Edit nested tables or tables with extra fields directly in Markdown to preserve their structure. A table update may normalize padding and separator dashes. Document styles control the finished table.

## Work with several Markdown files

Choose **File → Batch Export…** or **File → Batch Update…**. Select Markdown files in the file picker. Use **Add Files…** to include files from another folder or **×** to remove a file from the list. Hover over a name to check its path. Your current document stays open.

### Export separate PDFs

Choose **Original folders** to put each PDF next to its source or **Choose Folder…** for a shared destination. Leave all settings on **As in file** to use each document’s own layout. For example, set only **Paper size** to **A4** to export every file on A4 while keeping its style and margins. Click **Export PDFs**. The overrides apply only to this export.

Linje Writer uses saved files and resolves local images relative to each document. It skips the open file if it has pending changes and skips documents with calculation errors. External images stay blocked. Use individual export if you need to approve remote images. If Report.pdf already exists, Linje Writer tries Report 2.pdf, Report 3.pdf and so on.

### Update saved settings

Every setting starts on **As in file**. Choose a value to replace it. **On** and **Off** explicitly enable or disable a feature. **Contents depth** sets the deepest heading to include. To add a table of contents to every file, also set **Table of contents** to **On**. Under **Margins** and **Typography**, **Set value** applies one measurement and **Style default** removes that override. A style change preserves explicit measurements.

**Replace** sets the entire header or footer, including its left, center and right fields and visibility on title and contents pages. **Remove** clears it, including any page fields. To change numbering alone, keep the header and footer and use **Page numbers**. **Add if missing** puts a missing number on the right of the footer. **Remove** deletes automatic page fields and keeps the surrounding text. This choice runs after any replacement.

Click **Review Changes** to check the files and proposed settings. **Back** lets you revise the selection. **Update Files** changes only files marked **Ready**. Linje Writer skips the open document even when saved. To include it, save it and switch to a different document first. Files changed after review are protected.

### Check results or restore originals

**Cancel** stops further work. A write already in progress can finish. Check the summary and hover over a result for its location or the reason it failed. Choose **Done** to close the window.

Before updating a file, Linje Writer saves a copy such as Report.md.bak beside it. Existing backups keep their names. From the results, click **Restore…** and **Restore Originals** to reverse completed updates. Linje Writer checks both files and protects later edits. Backups remain after the window closes. To recover manually, copy the backup to a new name ending in .md and compare it with the current file.

## Review warnings

Click the first warning in the status bar to go to the affected text or page settings. Click the warning count or press ⌘4 to open **Document Warnings** at the bottom of the window. Select a warning to review it. The list stays open as you make corrections. Use **Copy** for one warning, **Copy All** for the list or **Save Report…** for a separate text file.

## Share a Markdown copy

Choose **File → Export Markdown…** or open the arrow beside **Export PDF** in **Layout & Export** and choose **Markdown**. For `Report.md`, Writer suggests `Report - export.md`. You can change the name before exporting.

Choose **Edit → Copy Document as Markdown** to copy the whole document to the clipboard, even when text is selected. Both actions include unsaved edits and leave the original open. Save the original as usual to keep the editable formulas and page settings.

For example, if B1 contains 5 and C1 contains 10, the copy shows `50` in place of `=B1*C1`. Check any warnings before continuing. Failed calculations appear as error codes. Mathematical expressions keep their LaTeX source and diagrams keep their Mermaid source. Linked charts become independent Mermaid blocks with current values. Fix any broken links before sharing. The reader's software controls how they appear.

Text title pages become headings and paragraphs. Writer removes its settings, page breaks, heading markers, image widths and flowchart routing comments. Generated contents, automatic heading numbers, headers, footers and linked PDF covers are omitted. Local images remain links. Keep their folder with the copy. Review authored comments and links before sharing.

## Export a Word document

In **Layout & Export**, open the arrow beside **Export PDF** and choose **Word Document**. You can also use **File → Export Word Document…** to save a separate `.docx`. Unsaved edits are included. Save your Markdown file as usual to keep working in Linje Writer. The Word file is an independent copy.

Word can edit the headings, paragraphs, text formatting, tables, footnotes and endnotes. Web and email links in the body and notes remain clickable, as do links to headings in this file. Paper size, orientation, margins and explicit page breaks carry over. Word recalculates the layout. Review the result before sharing.

Choose a **Document style** before exporting. Word styles carry over the fonts, colours and spacing for body text, headings, quotes, code and notes. Tables keep their header formatting and row shading. Your text size, line spacing and paragraph spacing also carry over. Word can increase line height to fit pictures and equations.

The file uses one column even for Editorial. Callouts have square corners. Contents entries use a common font to leave room for page numbers. Fonts are not embedded, so another computer may substitute fonts. Choose PDF to preserve the exact layout.

- A manual page break starts a new page when there is content on both sides. Extra breaks at a chapter boundary or at the end of the document do not add blank pages.
- Generated title pages become editable paragraphs. For linked PDFs, choose **Use text** in the title page editor before exporting to Word. Use PDF export to keep linked covers.
- The table of contents uses your title, heading depth and page placement. Linje Writer omits it if no headings qualify. Linje Writer includes linked entries and requests a field update on opening. To refresh headings and page numbers in Word, select the table of contents, choose **Update Table** and update the entire table. Other readers may display the saved entries without page numbers.
- Manually placed lists use Word fields. A local field uses a bookmark around the section headings. Use page breaks on both sides for separate header and footer settings. Word repaginates shared lists with the body. If a separate page would split chapter notes, move it before the next level-one heading or export PDF.
- A separate contents page uses its own header and footer choices. A list sharing a page with body text uses the body settings. Headings marked `{-toc}` use a matching custom paragraph style outside the Word outline.
- Linje Writer embeds PNG, JPEG and WebP images as PNG copies. You can send the Word file on its own. For web images, choose **Load External Images…** in Preview and wait for loading to finish before exporting. Export itself makes no network requests.
- Text in the brackets becomes alternative text. Empty brackets mark a decorative image. For a standalone image, write a separate caption such as *Figure 1. West entrance* below it. Otherwise Linje Writer uses the image title or description as the caption. Captions are editable in Word.
- Bulleted and numbered lists become editable Word lists. Linje Writer keeps starting numbers and nesting up to nine levels. Deeper list markers become text. Extra paragraphs within an item do not take a new number.
- Tasks become Word checkboxes. Readers without checkbox support may display the saved state as a symbol.
- Heading numbers, calculated results, dates, filenames and metadata in headers and footers become text. Page number and page count use Word fields. Callouts use a bold title in the document language.
- The Word file can contain the title, author, subject, keywords and document number. Check **PDF metadata** and any values supplied by Binder before sharing.
- Use **Notes** to combine footnotes with endnotes at either chapter end or document end. Choose one placement for all endnotes. Footnotes use numbers and endnotes use lower-case Roman numerals.
- Choose continuous numbering or restart by chapter. A chapter that follows chapter endnotes or a numbering restart begins on a new page. Per-page numbering requires footnotes with one reference each.
- Repeating a note label creates a Word cross-reference to the first reference. Update the fields in Word after moving notes. If the recipient uses Apple Pages, choose only one note type. Pages can combine mixed notes into one sequence and the repeated numbers may no longer match.
- Apple Pages can omit a footnote referenced inside a table cell. If the recipient uses Pages, put the reference in a sentence below the table or send a PDF. Linje Writer keeps the reference in the original cell when exporting to Word.
- Linje Writer exports supported equations such as `$x^2$` in a sentence or `$$\frac{1}{2}$$` on its own line as editable Word equations. This also works for inline equations in tables and notes. Check the preview before exporting. Unrecognized inline expressions stay as text. If Linje Writer cannot read a display equation, the error shows the beginning of the formula. Correct it or put the example in a code block to show the source.
- When sharing with Apple Pages, use heading text that makes sense on its own. Pages can omit the equation when it rebuilds the table of contents. Wait for page numbers to appear before printing or exporting.
- Linje Writer embeds each supported Mermaid flowchart, sequence diagram, pie chart, Gantt chart, line chart or bar chart as a PNG image. You can move or resize it in Word. To change labels or connections, edit the diagram in Linje Writer and export again. Alternative text includes the diagram type and visible labels. Explain important relationships in the surrounding text.
- An invalid or unsupported Mermaid block stops the export. Check the line indicated in the error message. Use a `text` code block to show the source as an example.
- Unavailable images, links to local files, missing heading targets and table calculation errors also stop the export. For fixed page design, use PDF.

## PDF metadata and checks

When Binder document control is active, Linje Writer uses the document name, author, number and revision last saved by Binder in the file, wherever populated. A linked **Written by** row can supply the saved project author. Fields marked **Binder** are read-only in Linje Writer. Your local PDF values remain in the document and apply again when control is off. Linje Writer does not read the project or infer changes from text in the document. After editing a control table by hand, review and save the changes in Binder before exporting from Linje Writer.

Choose **Layout & Export → Advanced Settings → PDF metadata** to override the automatic title or enter author, organization, subject, comma-separated keywords, copyright, document number and revision. The document language also sets the PDF language. These fields are visible in the PDF properties and XMP.

The status bar shows issues you can address in the text or page settings. During export, Linje also checks the finished PDF before saving it. This includes the page count, page sizes, metadata and embedded fonts, including fonts in placed pages. For tagged PDFs, Linje also checks the tag structure and heading levels. A failed check stops the export and leaves any previous file intact.

This check does not certify PDF/A, PDF/UA or PDF/X. The local MCP tool **inspect_pdf** reports metadata, language, XMP presence, fonts, links and bookmark availability for a saved PDF.

A revision in the PDF properties is independent of a version typed on the page. Check both when you publish. If the revision is filled in, the archive copy includes its XMP field definition. Readers can interpret the metadata locally. Keep sensitive details out of these public fields.

## Archive a PDF

Choose **File → Export PDF/A-2b…** to save an archival copy of the current document. In **Batch Export**, select **PDF/A-2b** to apply it to the selected files. The choice applies to this export only. Keep the editable source separately.

Linje embeds an sRGB colour profile and checks the archive metadata and resources before saving. Image edges can look slightly different because PDF/A disables image interpolation. If your archive requires proof of conformance, validate the finished file with veraPDF using the PDF/A-2b profile.

## Prepare a print copy

Choose **File → Export PDF/X-4…**. In **Batch Export**, select **PDF/X-4** to use one profile for the selected files. Select the CMYK profile supplied by your printer for the paper and press (.icc or .icm), then save a separate PDF. Linje embeds the profile and keeps colour-managed RGB content for conversion by the printer.

The page size is the final trim size. Linje adds no bleed or crop marks. Link text stays visible without interactive links. Ask the printer to preflight the file before production, especially if they require bleed or CMYK-only artwork.

Colours can look different when a PDF reader simulates the press, especially where transparent layers overlap. Check the saved print copy with the printer’s profile and request a proof for colour-critical work.

Review **PDF/X-4 preflight** before saving. Check the trim size, output profile, detected colour spaces and embedded fonts. Review pages flagged for transparency or incomplete checks. Linje measures each image at its printed size. Below 300 ppi, consider using a higher-resolution image or placing it at a smaller size. Follow the printer’s resolution requirements.

You can proceed after an advisory or cancel before the PDF is written. Errors such as an invalid profile or a missing embedded font stop export. When exporting several PDFs you can skip a file or stop. Completed files are kept.

If Linje rejects the profile, ask the printer for a complete CMYK output profile in ICC v2 or v4 format. With the local **inspect_pdf** tool, check **pdf_details.print** in the saved copy. Compare **profile.sha256** with the checksum of the profile supplied by the printer. **trim_matches_media_pages** should match the page count for an Linje print copy.

## PDF reading order

Manual testing of exported PDFs with VoiceOver on macOS and NVDA on Windows is still pending. Automated checks cover document structure. How a screen reader announces the content and handles navigation remains unverified.

PDF export automatically tags headings and paragraphs for screen readers. Use Markdown headings from level 1 to 6. The first body heading starts at H1 for screen readers. If you go from # to ###, the latter becomes H2 in the PDF tags. Its type size, numbering and inclusion in the table of contents still follow the Markdown. A two-column page follows the text down the first column and then down the second. Running headers and footers stay outside the reading order. Linked PDF covers do not inherit tags from the original file.

Lists keep their items and nesting. Tables identify column headings and data cells, even across page breaks. Use descriptive link text so readers can identify the destination when navigating by link.

Supported display equations have a text label in the PDF. Fractions, roots and other expressions use a single line of mathematical notation. Explain complex equations in the surrounding text because screen readers can pronounce symbols differently.

Describe informative images inside the brackets, as in `![Water level rising at the pier](pier.png)`. The PDF uses this as alternative text. Leave the brackets empty only for decorative images. A separate caption stays in the reading order. Explain important relationships in diagrams in the surrounding text.

Linje adds Unicode maps for MacRoman and supported East Asian character collections when the font has no map. On macOS, Linje also uses the text behind individual characters to fill gaps in some TrueType fonts. It skips ambiguous matches. This helps PDF readers search and copy text. In **inspect_pdf**, **fonts_without_to_unicode** lists fonts without an explicit map. Test search and copying on inserted pages too.

In **inspect_pdf**, **tagged** indicates that a structure tree is present. Under **pdf_details.headings**, **by_level** counts H1 through H6 across the whole file. **level_jumps** counts times the structure skips a level. **first_jump** locates the first such heading. If **headings** is null, the structure is unavailable or unreadable. Check the reading order with a screen reader before sharing.

## Export, print and recover

Before printing or exporting a PDF, review any issues shown together. Check unresolved footnotes, images, calculations and page margins. Cancel to edit or continue with the current preview. Batch export reports problems per file and skips calculation errors.

Click **Export PDF** at the bottom of **Layout & Export**. The heading and export button stay visible as you scroll the settings. **File → Export PDF…** (⌘E) opens that panel. Choose **File → Print…** (⌘P) to print the same layout. Save the Markdown separately to keep an editable original.

**Auto Save** updates the original file after a pause of about 1.5 seconds. The save status appears next to **Auto Save** in the status bar. Click **Auto Save** there or use Settings to change your preference. A new document needs a successful manual save first. **Auto Save paused** means the preference is on and the file is waiting for that save. A dot in the title or on a tab marks unsaved edits. **Unsaved changes** remains visible until the file is updated. Turning off Auto Save cancels any pending automatic write.

Recovery stays on with either setting. A local draft protects your work from the first edit. After an unexpected quit, review any restored draft and use **Save** or **Save As…** to resume automatic saving. Discarding changes removes the draft.

If you see **Recovery · Retry**, save a copy in a writable folder now. The app retries draft storage automatically. Click the warning to retry immediately.

Use **Save** to update the original file. Linje Writer checks for outside changes even immediately after you save. A timestamp update alone on the same file leaves your edits in place without a warning.

## Compare versions

Click **File changed on disk…** and page through the differences between the open document and the file on disk. Choose **Save a Copy…** to keep your edits separately, **Reload** to use the disk version, or **Overwrite** to replace it. If you see **File unavailable…**, reconnect the drive or use **Save a Copy…**. After moving or renaming a file, choose **Find Original…** to reconnect the same unchanged file. If the file is read-only, use **Save As…** in a writable folder. **Cancel** keeps the current editor open.

## Work with Codex

You can start with an empty working folder. For example, ask “Use Linje Writer via MCP to write a short report. Choose the layout and deliver Markdown and PDF.” Codex drafts the prose and passes the complete Markdown to Linje Writer. Linje Writer handles formatting, saving and PDF export.

Use the example_source from guide to see the opening linje:document comment. Replace the example text and metadata. Omit unknown author details. Use Markdown headings and place title pages and contents lists on their own lines. Store title fields in `title_pages` under the matching number. Omit the automatic switches `contents` and `title_page`. Set the author once in pdf_metadata and use `{pdf.author}` wherever the same author should appear in a header or footer. For a short running title, keep the shorter wording.

Use inspect_document and validate on the draft. In `details.structure`, `title_pages` lists each rendered title with its first and last page. `contents_pages` lists the pages with visible contents, starting at page 1. Review details.field_suggestions for optional metadata references. Linje Writer leaves literal text intact. Preview the pages, then use save_document for a new .md file. Use its path and revision with export_pdf and check the saved PDF. For edits, read the current file first and preserve the settings comment.

## Review an edit in the open window

Save or open a file in the MCP server’s working folder. Sharing becomes available once the document has a file path. In Settings, enable **Share open text and selection via MCP**, then close Settings. This shares the current editor text, including unsaved changes, with local clients that have access to the file. Ask your MCP client to read the open text and suggest one replacement. Review the original and proposed wording. Dismiss the suggestion or apply it as one undoable edit. Your usual save settings apply. If the text changes in the meantime, request a fresh suggestion. Turn off sharing or close the document to disconnect.

Use read_open_document for the current text and selection. Use propose_open_edit with its live_revision, find and replace. Saved-file tools operate on the disk copy. Use inspect_layout for measured page positions and preview for a visual check.

For reusable copies, put {{project.title}}, {{document.revision}} or {{tall.Total}} in a text template. Export the matching fields from Binder or Linje Solve. Use fill_template to review the result and save a separate document. Retain the template to refresh it later.

## Check a saved PDF with Codex

Use inspect_pdf with the saved path and a page number starting at 1. It returns the page count, paper size in points, available text and the file checksum (sha256). Use pdf_revision for revision checks and replacements. preview_pdf renders the actual saved page. Windows reads tagged ActualText, which can be absent on imported pages. Check the page image before concluding that a page is empty. Windows uses a separate CPU renderer for MCP previews. For complex imported pages, also check fonts and transparency in the recipient’s PDF reader.

## Version and licenses

Open **Linje Writer → About Linje Writer** to see the version, **License** and **Third-Party Licenses**. For Rust, select **Rust standard library** in the list and choose **Open Rust Notices…**.
