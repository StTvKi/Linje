# Linje Binder User Guide

Choose **Open Project…** to open a folder of Markdown documents, or drag the folder into the window. Opening a folder leaves the files unchanged. To try controlled updates on sample files, choose **Help → Create Example Folder…** and select where to save the four documents.

Open the project folder, including its hidden project file. New projects use `.linje-binder.md`. Binder opens and updates an existing `.linje-studio.md` in place. Keep only one project file per folder. Older `.tall` and `.folio` inserts can stay where they are.

New documents and empty projects start in **Contemporary**, with ink-blue chapter headings and alternating sage-green table rows. A project style takes precedence when you create a document in the project.

In a text field, select text and press ⌘C to copy or ⌘X to cut. Press ⌘V to paste, including in another app. To change the chapter text itself, choose **Edit in Linje Writer**.

Binder shows Mermaid line and bar charts in the chapter preview, book preview and exported PDF. For linked charts, Binder reads the current values from the preceding table in the same saved chapter. Edit the table in Writer and save the chapter. Binder tries to keep the table and the first chart together. Fixed copies keep their own values.

## Explore a project and compare chapters

Open a project or folder to see **Project**. The contents follow reading order. Choose a status to narrow this list, then click a chapter to open **Document**. Look under **Project tools** for missing files, the project overview PDF and file history. **Arrange chapters** opens the document list. Dragging a chapter saves its new position in the project file, creating that file if needed. The Markdown files stay in their folders.

1. In **Gallery**, scan the first page of every available Markdown document. Switch between **Small** and **Large**, or search by title or file path. Point to an exclamation mark to read a preview warning.
2. Click **Select two to compare**, then choose two cards. The first opens on the left. In **Compare**, choose other files from the lists or use the arrows to step through the project. **Open** takes you to one document.
3. Choose **Preview** to zoom and scroll each side independently. Choose **Source** for the saved Markdown, including metadata. The panes scroll together. **Previous** and **Next** jump between groups of differences. A plus marks a line found only on that side. The comparison ignores the UTF-8 byte order mark and differences between CRLF and LF. When you review and apply a text replacement, Binder preserves the existing line endings even if the file mixes both styles.
4. After a change in Writer, save the file and refresh Binder (⌘R). If a file disappears, choose its replacement explicitly. To check the whole publication, use **Book**.

Gallery and comparison use saved files. Your checked files for editing and export stay selected. The first time you open **Compare** directly, two checked documents take priority. Otherwise Binder starts with the active document and the next chapter. You can return to the same pair or choose **Use checked files** for a new pair.

**Where changes are saved** identifies the project file for shared settings and reading order. **Properties** shows the Markdown files you are editing. Open the file list in the review to see exactly which files are ready to update. Unfinished forms are local drafts. When saving both project and file changes, Binder saves the project first. Check the result for each chapter.

## Review changes before saving

In Properties, expand document structure, header and footer independently. Choose **Adjust individual values** to change just the left margin across chapters. Each chapter keeps its other measurements. Choose **Style default** to clear a local measurement. **Apply** updates the draft. **Cancel** returns to your previous choices. Review changes before writing to chapters.

When editing project settings, leave the field to check the value. Look beside the action buttons for errors. Click a shortened message to read it in full.

Choose **Insert pages…** and **Preview latest file** to check placement and the first eight pages. Choose **Use latest file** to accept a changed link. Review the full book before exporting. In Book, click the pagination summary to open the controlling chapter in Writer. In Export, build names and check for missing fields and duplicates.

## Create and find projects

1. Choose **New Project…** (⌘N), enter a project name and choose the parent folder. Keep **Fixed document list** to track missing chapters after reopening, or choose **Follow folder** to include new files on refresh. Choose **Create Project**. Binder creates the named folder and saves **.linje-binder.md** immediately.
2. For a folder of existing chapters, choose **Create Project from Folder…** instead. Review the name and checked files under **General** and choose **Save Project**. Confirm the summary if shown. The chapter files stay unchanged when saving only the project.
3. Check the status bar for the saved project and document list mode. Click the project name to show the folder or choose **Close Project and Show Library** to switch projects.

**My projects** keeps shortcuts on this computer. Search the selected tab by name or path (⌘F). The star pins a project above other active projects. The opening date and last scan counts help you find your place. Open a project to refresh its document status. Binder checks for unavailable folders and missing or unreadable project files separately.

Use **… → Archive** to move a shortcut to **Archived** and **Restore to Active** to return it. To move a project, move the whole folder including **.linje-binder.md**, choose **… → Locate Project…** and confirm the new path. If a drive is offline, reconnect it and click the shortcut to retry. **Remove from Library** removes only the shortcut. A plain folder or a one-time batch stays out of the library.

## Check a book before publishing

1. Check membership in **Project Settings**. Filters change what you see. A fixed document list determines which files belong to the project.
2. Choose **Book** to review the project in reading order. Compare the selection and file count in **Combined PDF** before exporting a subset. Check the opening chapter, contents and the first page after each insert.
3. Open **Properties** for local exceptions. Save project defaults separately from reviewed chapter updates. When using document control, check changed links and approvals before publishing.
4. Keep the hidden project file, editable chapters, local images, inserts and associated `.ark.json` files together. Reopen the folder on the destination computer and verify the book again.

## Appearance

In **Settings → Appearance**, choose **System** to follow your computer’s light or dark setting, or select **Light** or **Dark**. **High contrast** uses white text on black with yellow highlights. **Midnight** uses dark blue panels. **Office** uses light panels with blue accents.

Switch between **Document** and **Book** to review the pages in the chosen theme. Both previews keep the paper white and use the document colors. Binder saves the theme on this computer. It leaves the project, chapter files and exported PDFs unchanged.

## Language and dates

In **Settings** (⌘,), choose English or Norwegian Bokmål. **Follow language** uses American dates (12/18/2026) for English and Norwegian dates (18.12.2026) for Bokmål. Select **American**, **Norwegian** or **ISO 8601** (2026-12-18) to keep a format when switching languages. The setting controls automatic dates. It leaves typed text and stored date values alone. Each app has its own preferences.

Choose **Project Settings → Language & dates** to set the document language and date format. In **Properties → Language & dates**, select a different language or date format for one document or a selection. Choose the **Project** entry to follow the project again. Stored wording stays intact. The document language supplies new defaults, including the format for new dates unless a date format is selected. **Reset** under **Status names** removes the project wording. Each document then uses its saved names or the defaults for its language. An explicit document date format applies to recognized dates in tables and automatic PDF fields. Binder leaves ambiguous older dates such as 03/04/2026 alone unless the file confirms the date with an ISO value. Enter YYYY-MM-DD to resolve one.

Callout titles in preview and PDF use the language of each document, including in a combined PDF. If neither the document nor the project specifies a language in Binder, Binder uses the language saved in Linje Writer and falls back to the display language. The Markdown tags stay in English.

**Save Project** stores the project defaults in the folder. **Update Files** writes the reviewed values to each document. Outside the project Binder uses the values last saved in the file. Linje Writer displays the saved tables and text and uses its own preferences for the live date field.

Turn off **Remember projects in the library** to stop adding projects. **Clear Project Library…** removes all shortcuts, including favorites and archived projects. Files stay on disk. **Project Settings** controls the open project separately.

## Choose a workflow

Open the details line below the title to read truncated information. When reviewing an export, check the number of available files and any missing ones. The active file, checked files and all visible chapters can be different sets.

- **Cards or letters** — Choose **Batch Export Files**, add the Markdown files and click **Export Options → Individual PDFs**. Open **Page layout** and choose **Match page layout from a document**. Pick the card you want the others to match. Choose **No header or footer** for clean pages. Check **Preview Pages** and export. The originals stay unchanged.
- **Company documents** — Open a folder and set the shared appearance in **Project Settings → Page layout**. Choose **Save Project** and check any proposed file changes before updating. To make exceptions, check the documents and open **Properties**. Use **Export → Project Package** for a folder of PDFs with a linked index.
- **Book** — Write each chapter in Linje Writer. Drag the chapters into reading order in Binder. Choose **Export → Combined PDF** and turn on **Title page** and **Table of contents**. Check the complete book in **Preview Pages**.
- **Manual** — Use a category for each product. Select a product group and export a **Combined PDF**. Use **Add a title to chapters without a main heading** for imported notes.
- **Magazine** — Set the issue title and credits under **Project Settings → Combined PDF**. Use **Properties → Edit by file → Details** for individual authors and insert **Author** in the page header. Each article starts on a new page in the combined PDF.

If you wrote a document in another application, export it as UTF-8 Markdown first. Keep images alongside the files with their original relative paths.

## Work with a selection

Use **Documents** at the top left and **Properties** beside **Export** to show or hide the side panels. Drag a divider to change its width. In a narrow window, switch between the two panels.

- Choose **Entire project** or a group name to work with all the documents in that group. Use the triangle to expand or collapse a branch. With filters active, the count reflects only matching files.
- Select a document in the tree to see its pages. Check files to work on a specific selection. Checkmarks take priority over the group or highlighted file. **Clear** returns to the underlying group or document.
- Choose **Document** for the selected chapter and proposed changes. In a project with several chapters, choose **Book** for all saved chapters in reading order, independent of filters. Use **Edit in Linje Writer** to work on the selected chapter. Save it to update the book. Zoom in or out to keep a fixed percentage as you resize the window. Click the zoom label for a fixed 100% scale or the fit button to follow the window. Use **Preview Pages** in Combined PDF to see the whole publication.
- Check the scope at the top of **Properties**. Change a shared owner, revision or status here. To set an approver and date, open **Document control** and choose **Approved**. For different values in each file, choose **Edit by file** at the top of the panel.
- **Project** marks a shared value. **Document override** marks a local exception. **Off** means a feature is disabled. **Varies** indicates different values. Leave a mixed field untouched to keep each value. Press ⌘Z to undo the last edit, including a choice, paste or fill. Choose **Cancel** to discard all pending changes in the form.
- While editing, Binder holds the selection steady. When Preview shows an affected document, it shows the proposed result. Choose **Review Changes** to inspect the affected files before writing. **Cancel** lets you discard the proposal.

## Keep unfinished work

Dialogs open in one of two sizes, depending on the form. Scroll through longer forms while the buttons at the bottom stay in place. Drag a dialog by its title or the dots beside it to reveal the document underneath. Drag the lower-right corner to resize it. Dialogs stay inside the Binder window. Moving a dialog keeps the form and your entries open.

Binder keeps a local draft while you edit **Properties**, **Project Settings**, category forms, **New Project**, **New Folder** and export options. This includes individual cells, incomplete values and the order of chapters in a combined PDF. Drafts are separate from your project and Markdown files.

A dot (•) before the window title means a form has pending changes. If you open **Project Settings** while editing **Properties**, Binder keeps the two drafts separately. The dot remains while either form has changes. To update chapters, return to **Properties**, choose **Review Changes** and confirm the update.

- In a Properties task such as the change log, **Done** or closing the task returns your entries to the panel. To leave an edited form, choose **Cancel**. Choose **Keep Editing** to return to your entries. **Discard Changes** removes the draft. A form with no changes closes immediately.
- When closing Binder, check the form named in the prompt. Choose **Save Draft & Quit** to continue later on this computer, **Discard & Quit** to delete that form’s draft or **Keep Editing** to return to the form. Your documents stay unchanged.
- If Binder cannot save the draft, it stays open. Check available disk space and folder permissions, then choose **Save Draft & Quit** again. If you see **Draft not saved** while editing, choose **Retry** after correcting the problem.
- Binder checks for unfinished work at startup, even after an unexpected shutdown. Choose **Resume** to reopen the form, **Later** to keep the draft for another launch or **Discard** and then **Discard Draft** to remove it. Binder reads the current files again. It never resumes a write, approval or export automatically. If the file selection cannot be matched or the project settings you were editing have changed on disk, the draft stays available. Check the original folder and files before trying again.

During a running job, **Cancel** stops processing after the current file. If you try to quit during a job, choose **Stop after this file** to review the results before quitting. If a job was interrupted, check the results and backups before applying any changes again.

## Start a publication

Open a folder and click the **Project Settings** gear beside Refresh. These choices cover all project documents, including those hidden by filters. Checkmarks in the library have no effect here.

- **General** holds the project name, company, author, client and website. Leave unused fields blank. You can also use folders as categories.
- **Page layout** under **Document defaults** sets the style, paper and orientation. **Structure** sets heading numbers and the contents of each document. Turn on **Table of contents** to choose the deepest heading. **Heading 2** includes both `#` and `##`. **Heading 6** includes every level. In existing folders, **As in file** means Binder keeps the values already in the files until you choose a value.
- **Margins & spacing** lets you change the four margins, body size, line spacing and paragraph spacing. **Style defaults** resets these measurements.
- **Combined PDF** under **Export** controls the opening pages for a book, including the **Cover title**, credits, contents heading, depth and grouping. Choose **Header** and **Footer** separately under each enabled feature. You can also give chapters without a main heading an automatic title.
- **Header & footer** lets you choose a shared template, turn it off or restore the original file or automatic setting. Click **Left**, **Center** or **Right** and use **Insert Field** to combine text and fields. A shared template sets all three positions, including blank ones. The page choices here apply to individual documents. Older automatic templates fill empty positions with the project name and company at the top and author at the bottom until you edit the template.
- **Document control** sets the approval workflow, control table visibility, change log placement and status names. **Rows and labels** sets the wording and rows of new tables.
- In **Terminology**, enter the original and preferred terms in the same row. To finish an incomplete rule from another page, click **Fix** at the bottom. Complete the row or choose **Remove**. Other edits stay in the form. Saving the rules alone leaves the text unchanged.

### Save changes

Choose **Save Project** once after editing any number of tabs. Changes to Combined PDF alone save directly. When changes affect existing documents, Binder shows a summary. **Save Project** leaves the Markdown documents untouched. Binder updates the preview, printing and PDF exports. A changed version may need renewed approval.

Documents follow the new settings unless they have their own overrides. For example, changing the paper size keeps a document’s custom paper size. Choose **Replace matching layout overrides** to make those documents follow the new size. An unrelated footer or heading choice stays in place. Individual authors have a separate replacement option.

To change Markdown files, check the actions you want in the summary. You can update labels and rows in existing tables, add missing tables or apply preferred terms when those settings change. **Write current settings to all documents** also makes the resolved settings available outside Binder. Leave this unchecked to limit file changes to the other actions you chose.

Choose **Review Changes** to inspect the proposed files and **Preview Pages** to check the result. **Back** returns to your choices. **Cancel** lets you leave without saving. **Save Project & Update Files** saves the project first, then backs up and updates the ready files. If a file changes on disk, Binder skips it. Check the results before publishing.

To apply saved project settings to individual files later, select them and choose **Review project updates** in **Properties**. If you have also edited fields, **Review Changes** includes those edits and the current project settings. The **Layout overrides** filter finds exceptions.

Binder saves the project in **.linje-binder.md**. Keep this hidden file with the folder when moving the project. You can also work in a folder without saving a project.

## Choose which documents belong to a project

Under **Project Settings → General → Documents**, **Follow folder** includes new documents automatically. Existing projects keep their saved choice. Older projects without a list follow the folder. Binder remembers missing files while this folder is open. A one-time batch still works across folders and ignores project settings.

For a book or a controlled collection, choose **Use fixed document list**. Review the whole folder, including paths from earlier reading orders and categories. Resolve scan errors, check the files to include and save. You can start with an empty list. Save the list before reviewing changes to the documents. A file deleted before the first scan can only be identified if a path was recorded.

Click the red message at the bottom left or the count above the list to open **Project documents**. The message remains visible even when a filter hides a missing chapter.

- Under **Other files in folder**, check files and choose **Add to project**. Binder can also offer to add a **New document**. If saving the list fails, the new file stays on disk. Refresh to find it again.
- For a disconnected drive or a file Binder cannot read, restore access and choose **Try again**. For a move, choose **Find file…** or **Find folder…** inside the project. Check old and new paths, possible matches, conflicts, images and links. Confirm only the matches you recognize. Use **Replace…** for a different document. Binder keeps the position and assigned category, recalculates folder categories and checks the linked file’s own details and approval. A file that returns with different or unknown contents needs confirmation.
- If you deleted a file intentionally, choose **Remove from project** beside the missing file. Check the path and choose **Confirm**. Binder clears the warning, reading position and category assignment. No files are deleted.
- With **Follow folder**, a file that returns is included again automatically. Use a fixed document list to keep files outside the project while they are in the folder. You can then choose **In the project → Remove from project** for an existing file too.

Before an update or export, check how many files are available. For an incomplete **Combined PDF** or **Project Package**, **Go back** is the default. You can explicitly export the available selection. The report and any package index mark the result incomplete. **Project Overview** can list missing paths. You can still export one available chapter on its own.

Share documents, images and the hidden **.linje-binder.md** together. Use Binder **0.27.0 or later** for fixed lists. Binder 0.26.0 can include files outside the list. History stays on this computer. If the project file is missing, restore it before working on the project. On another computer a folder without that file looks like an ordinary folder.

## Find your documents

Choose **Open Project…** (⌘O) on the welcome screen or from the project name at the upper left. You can also drop a folder onto the window. Use **File → New Folder…** to create a plain folder. Opening a folder leaves files unchanged. The status bar offers **Create project…** for a plain folder. Saving categories or reading order can also create the hidden project file.

Binder reads UTF-8 files ending in .md, .markdown, .mdown or .mkd, including subfolders. It skips hidden names beginning with a dot, symbolic links inside the folder, app bundles and generated publication indexes. Click the skipped count for read errors. Drop one Markdown file to open just that document.

Press ⌘F and type a word or phrase. **All** searches all project documents, including files outside the active filters. **Current** searches the document highlighted when you opened search. For **Selected**, check the files before opening search.

If the document highlighted when you opened search has a text match in the chosen scope, Binder shows that match first. Otherwise it shows the first text match in list order.

Binder counts matches in saved Markdown, ignoring case. The list shows a count per file. A **Details** result matches only the file name, path or document details and is excluded from the text count. Click a result or use ↑ and ↓, ⌘G or ⇧⌘G to move between matches. The excerpt highlights the match and the preview points to the corresponding line when available. Press Escape or choose **Back to list** to restore the previous selection. When the search is empty you can also click outside the search panel.

Choose **Replace…** to review replacements in the search scope. Check **Match case** for exact capitalization. The replacement applies only to the Markdown text. Edit protected table values in **Document control** or **Change log**.

Use **Review due** for documents due today or earlier. The folder filter shows the files directly in one folder.

Choose **Reading order** to arrange documents. Drag a document by its title and drop it at the line between rows in its group. Use **List** to arrange individual files across groups. To move a whole group, clear filters and select it in **Folders** or **Categories**. Use the arrows beside its name to move its documents before or after a neighboring group. Binder saves the **Reading order** in **.linje-binder.md**, creating that project file on the first move if necessary. The documents keep their names and locations. With a filter active, only the visible positions change. New project members appear at the end. Use Binder 0.14 or later to reopen projects with a saved reading order or combined PDF defaults.

Use **Sort** beside the folder filter to browse by file path, title, document number, category, owner, **Valid from** or **Next review**. Choose **Reading order** to return to your saved sequence. Sorting changes the view only. Dragging is available in Reading order. **Copy Register as Markdown** copies all visible rows in that order, including their paths and document details. Paste into a Markdown file to keep a portable record.

## Export a project overview

Open a folder, refresh it and choose **Export → Project Overview**. Use this for a contents list, a document register or a handover. The preview updates as you choose what to include. No saved project is required.

- **Include** starts with checked files. With no checkmarks it uses the filtered list or all files. Choose **All files** to include documents hidden by filters. The overview includes every status in the chosen set. For approved documents only, apply the Approved filter first and choose the visible files.
- **Group by** creates sections for folders, categories or status. Choose **No grouping** for a single list. The library sort order applies within each section. **Show** adds filenames or relative paths below the titles. Paths help distinguish files with the same name.
- **Page layout** starts with the project style, paper and orientation when available. Try any of the seven styles in portrait or landscape. Wider pages can use two columns. Read the left column first. Group names repeat at breaks and the PDF has bookmarks for sections. Very long entries can continue on another page.
- **Overview heading** controls the text above the list. **Text above title** is the small line at the top, initially “Project overview”. **Overview title** uses the project name, or the folder name if the project has no name. You can also show the date, file count and project details. **Project author** appears once in the heading. **Document author** appears beside each document and falls back to the project author when available.
- **Document details** shows an example and a file count for each field. A count of **1/8** means one of the eight included files has that value filled in. A field with no values is disabled. In **Properties**, use **Document control** for identifiers, authors, owners and approval. **Tags** has its own section at the bottom of the panel. A document number can match a filename if it was entered that way. The overview always uses the stored number.

Check the pages with the zoom controls. **Export PDF** saves the preview as one standalone PDF. If files have changed on disk, refresh the folder and review again. After a successful export, Binder remembers the two heading fields you edit in the folder’s hidden `.linje-binder.md` file. An automatic title follows later project name changes. A custom title stays as entered. Clear a field to omit it from this PDF and use its default next time. Other choices apply only to this export. Documents and approvals stay unchanged. For an editable Markdown table, use **Sort → Copy Register as Markdown** instead.

## Group documents by category

**Folders** shows the hierarchy on disk. **Categories** shows logical groups. To reuse the folder hierarchy, choose **Project Settings → General → Use folders as categories for unassigned documents** and save. **Refresh** picks up folder changes. An explicit assignment takes priority. No source files move.

Choose **Categories** and click **+**. Choose **Top level** or a parent category and type a name. To add a subcategory, select its parent first and click **+**. Check the assignment option to include the selected documents immediately.

Select one document or check several, then click **Assign**. Each document belongs to one category. Choose **Uncategorized** or **Follow folder** to clear its assignment. A parent shows all documents in its branch. Folder filters narrow the results further. Select a group by name to edit or export its matching documents together. Choose **Entire project** or **Filtered project** to leave the group.

Select a category and use **Manage** to rename it, move the entire branch or remove a category with no subcategories. Removing a category clears its assignments. Folder-based groups follow the folders on disk. Categories are stored by relative path in the project file. The files and their links stay in place. After moving a file, refresh and reconnect the missing entry to keep its category.

## Run a one-time batch

Choose **Batch Export Files** or **Batch Edit Files** on the welcome screen. The File menu also offers both commands while a folder is open. Use **Add Files**, **Add Folder** or drop files into the list. Repeat to include other locations. Adding a folder includes subfolders. Remove an item with ×. This only removes it from the list. Temporary batches use the details saved in each document and ignore folder settings.

Choose **Properties** to edit the listed files together or by file. **Change Files** returns to the list. Binder asks before discarding edits. Choose **Export Options** to create PDFs or Markdown copies. Use **Switch** to change the operation before choosing options. The temporary list leaves the project library unchanged. Returning to the file list resets the options.

## Read and edit

Click a row to preview its saved pages. Double-click a title to show just that file in **Properties**. If other files are checked, **Current document only** appears. Choose **Done** to return to the checked selection without making changes. Click the status at the right of the row to go straight to approval and dates. Drag the divider to resize the list. The status bar shows document and selection counts. Preview adds the page count, zoom controls and **Zoom to Fit**. Choose **View → Full Screen** to use the whole screen. Use the zoom buttons or hold Command on macOS or Ctrl on Windows while scrolling. Print with ⌘P or use **Export Current PDF** (⌘E) for the current row. These actions ignore the checkboxes.

Click the warning message or count in the status bar, or press ⌘4, to open **Preview Warnings**. The list follows the document or book you are previewing. Use **Copy** for one warning, **Copy All** for the list or **Save Report…** for a separate text file.

To start a document, choose **New document** beside **Edit in Linje Writer** above the document. Narrow windows group both commands in the **Linje Writer** menu. The save dialog starts in the open project folder. Choose a new .md filename there or in a subfolder to use the project settings. You can also choose a location outside the project. Binder creates a Markdown file with a heading and opens it in Linje Writer.

**Edit in Linje Writer** opens the highlighted Markdown file. On macOS install Linje Writer in Applications or beside Binder. On Windows, use **Locate app…** to select **Linje Writer.exe** if needed. Save in Linje Writer and return to Binder. Binder checks the highlighted file when it regains focus and continues checking for later saves, including Auto Save. Automatic refresh waits while you edit a form or run a job. Use **Refresh** (⌘R) to pick up all changes, including added files and images. Click the folder icon beside **Edit in Linje Writer** to reveal the file in Finder or File Explorer. Manage names and folders in Finder or Explorer.

If Binder cannot find Linje Writer, choose **Reveal in Finder** on Mac or **Reveal in File Explorer** on Windows to open the saved file in another editor. For **New document**, this opens the project folder. Cancel before choosing a filename to leave the folder unchanged.

## Use external images

Binder blocks external images when you open a file. In Preview, the PDF export dialog or **Project Package**, choose **Load External Images** and check the hosts before confirming **Load Images**. Cancel to keep them blocked. Opening a folder, creating an overview or copying Markdown never requests images from the network.

Use direct HTTPS addresses for PNG or JPEG images. Redirects and addresses containing login details are blocked. Binder keeps approved images in memory for the open folder or temporary batch. Repeated addresses share one image. Up to 16 distinct addresses can be tried per session, with a 12 MB download limit per image and a 64 MB decoded image budget. Reopen the folder to retry, or split large batches into smaller sets.

Preview, printing, separate PDFs, combined PDFs and publications use the loaded images. If images are missing, blocked or unsupported, Binder lists the warnings before saving the affected PDF. **Export Anyway** or **Publish Anyway** keeps the pages as previewed, with unavailable images omitted. This choice never grants permission to download images. For repeatable output over time, keep local copies of the images alongside the Markdown.

## Edit documents

Open **Properties** beside **Export** or choose **View → Show Properties** (⌘U). The heading shows the editing scope. Checked documents take priority, followed by the active group or highlighted file. **Select all** checks the visible files. Save and close the files in other editors first. Binder can only see saved changes.

- Open **Document control** for the document name, number, revision, dates, author, owner and approval status. The document name leaves the original heading intact. Clear **Author** to use the project author. Enter comma-separated tags under **Tags**.
- A field showing **Multiple values** keeps each file’s value until you type a shared value or choose **Clear**. Press ⌘Z to undo a change. A dot marks a section with pending changes, even when collapsed.
- For a single file, type a document number under **Document control** or right-click the number field and choose **Use filename**. For several files, choose **Edit by file → Numbers**.
- **Done** returns to Properties. **Review Changes** lists proposed updates. **Back** returns to the panel with your entries intact. Only the final confirmation writes Markdown files.

### Edit by file

- Open **Numbers** for document numbers, revisions and revision dates. Enter your own identifiers, including leading zeros. Press Enter to move down a column or Shift+Enter to move up. Select a document number cell to show **Number series** and **Fill blanks from filenames**. **Fill blanks from filenames** fills only empty numbers with filenames without extensions.
- To continue a sequence, type or select a starting document number and choose **Number series**. For example, **K-001** continues with **K-002**. Binder increments the last group of digits, preserving leading zeros and surrounding text. For **QA-009-2026**, select **009** to get **QA-010-2026**.
- Check the suggested number beside each document and choose **Fill blanks**. Binder fills empty numbers below the starting row in the displayed order and skips numbers already used in the project or temporary batch. To renumber filled rows too, select **Replace existing numbers below** and choose **Renumber**. You can edit any result or press ⌘Z to undo the operation. Choose **Done**, then **Review Changes** to check the files before saving.
- **Details** lets you enter individual titles, authors, owners and tags.
- In **Status, approval & dates**, choose **Approved** in the row you want to approve. Check the name and date. Binder suggests today if there is no shared approval date. **Next review** and **Valid from** work independently of approval.
- The first status option follows the shared choice in **Properties** or keeps the saved status. A specific choice overrides the shared status for that row. Choosing **Draft**, **In review** or **Archived** removes approval for that file when you confirm the update.
- To paste a status column, use **Draft**, **In review**, **Approved** or **Archived**. You can paste the approver and date in the same row as **Approved**. If your first column contains names, start in **Approved by**.
- To paste a column or several columns, select the first destination cell and use **Paste cells** or the standard paste shortcut. Copy only the values in the displayed order, without headings or filenames. Tabs separate columns and line breaks separate files. Empty pasted cells leave existing values intact. Clear a value by editing its cell directly. If the range does not fit, nothing is pasted.
- **Fill down** copies the active cell to every row below it, including filled cells. Press ⌘Z to reverse the last status choice, paste, fill or reset. **Reset cells** removes individual edits across all tabs.
- Individual cells take priority over shared values in Properties. If you only edit cells, review covers the edited files. Adding a shared change includes the full selection. The panel shows how many files are affected.

### Layout and text

Use **Today** or follow the example in the date field. Enter a four-digit year. Use dots for day first, slashes for month first or ISO for year first. Binder uses the chosen format in control tables, change logs, linked dates, the register and output. Metadata and date comparisons use year-month-day order.

**Page layout** opens by default in **Properties**. It groups style, paper, document structure, header and footer. Open another group to focus on that task. The panel shows the current values. **Margins & spacing** shows **Style defaults**, **Custom** or **Varies**. Choose **Use style defaults** to clear custom measurements. For several files, **Match page layout from a document** also copies heading numbers and contents choices. This option is also available during PDF export. Under **Document structure**, turn on **Table of contents** to choose the depth. **Follow project layout and structure** removes those overrides after review. Header and footer overrides are separate.

Choose **Design in Linje Layout…** to open an editable cover matching the document style, paper size and orientation. For a combined PDF, the first chapter sets the starting style unless you override it. Save the editable .layout file separately. In Linje Layout, choose **Save & Insert in Linje Binder…** and save the PDF beside the document. Binder adds the cover to the open form. Review it before applying. If you switched away, return to the original selection and choose **Insert** with the filename.

If Linje Layout cannot be found, use **Choose PDF…** or **Cancel**. Cancel keeps the current title page and any text you entered. On Windows, use **Locate app…** to select **Linje Layout.exe**. **GitHub Releases** opens the project’s releases page in your browser.

Keep the linked PDF with the document. If you confirm replacement of an existing PDF, select it again in any other documents that use it. **Export PDF Only** saves a PDF without inserting it.

For individual documents choose **Properties → Page layout → Document structure → Use PDF cover…**. Review the changes before writing them. A shared cover must fit each selected document. A changed PDF invalidates approval of that document. Select the new version and review it before approving again. Keep the PDF with the Markdown when moving or sharing files. **Markdown Files** copies only the source files.

Open **Replace…** in the document search, then choose **Replace terms using project rules** to update headings and paragraphs using the project terminology list. Binder matches whole terms with the same capitalization within one text span. To apply only the rules, leave **Find** and **Replace with** blank. Binder skips code, links, formulas, tables and phrases split across formatting. At the same position the longest match wins. Check the count for each term in the review.

Use **Find** and **Replace with** to replace text on individual lines, including in code, formulas and links. The Linje Writer settings comment is excluded. An empty replacement deletes matches. For a temporary batch, open **Find & replace…** above the file list. Review the count and example for each file. Use the page buttons for long lists. **Update Files** applies to every ready file across all pages. Use **Back** to revise your choices. Use **Preview Pages** to inspect the proposed result. Choose **Show Changes** to return to the summary. **Update Files** or **Update & Approve** writes the changes.

## File History

If Binder cannot verify an action, open its history folder. Copy any .copy files elsewhere and compare their contents with the current documents before using them. A damaged receipt disables direct restoration. Verified backups can still be saved as copies. Unreadable actions count toward the limit. If their size is unknown, check folder access before updating.

Before replacing a saved file, Binder keeps and checks the original in local history. **Cancel** stops after the current file. Check the report for skipped and failed files. **Restore Originals…** reverses completed document updates where both versions still match. Each restore saves the version it replaces.

Choose **File → File History…** even after restarting or without opening a project. Open an action, check the date, **Compare** versions and select one, several or all restorable documents. Project settings are a separate choice. Restoring the project file can change defaults, categories, reading order, membership and approval status. Check the refreshed project before publishing.

For later edits, moved files or interrupted actions without a verified receipt, review the contents and choose **Save as copy…**. If the file is gone, choose **Create from copy…**. Choose an unused name. Copies can predate the last edit. Binder never resumes interrupted writes automatically.

**Settings → File History** shows storage and expiry. The initial limits are 30 days and 1 GB per user. Binder clears expired actions at startup and before writes. It asks before removing newer actions to make room. Raise the limit or select fewer files if necessary. If storage fails, check the report and history before retrying. Open and unresolved actions are protected during cleanup. You can clear completed history for one folder or all folders.

Private copies in the Binder **History** folder can contain confidential material after the original has been removed. Keep a separate project backup. History is local and provides no formal audit trail.

Binder leaves existing .bak files alone. **Review older copies…** lets you choose a folder, compare files and import selected copies for extraction only. Check their origin first. Moving verified, unchanged copies to Trash requires separate confirmation.

## Document dates

Use **Properties → Document control** for one or more files. **Valid from** and **Next review** are optional.

- **Approved by** and **Approval date** are both required for **Approved** and unavailable for other statuses. Choose **Approved** and confirm after review to record the name and date.
- **Valid from** is the first day this version applies. You can publish it in advance. Changing this date on an approved document requires renewed approval.
- **Next review** is the deadline for the next check. Only this field controls **Review due**. After a review, enter the next deadline or clear it. Record past reviews in the change log if you need a history.

For example, a policy approved on 15 December can take effect on 1 January and be due for review on 1 July. Choose the dates independently in **Project Overview**, **Rows and labels** or **Insert Field**.

Earlier versions called the deadline **Review date**. Binder treats that field as **Valid from** if its saved row label was “Gyldig fra”, “Valid from” or “Effective date”. In that case **Next review** starts empty. Opening a folder leaves the files untouched.

## Document control and changes

Open **Project Settings → Document control**. Document control starts enabled for compatibility. Turn it off to work without formal approval. Choose **Control table** and **Change log** separately. Hiding a table keeps the approval workflow unchanged.

Use **Properties → Document control → Formal approval** for one file or a selection. Choose **On** or **Off** to override the project. Choose the **Project** entry to follow it again. Changes to status or approval details in a mixed selection apply only to files under document control. When control is off, Binder retains the last approval information in the file and omits it from linked fields. Re-enabling control checks the saved approval against the current version. A changed version needs approval again.

Choose **Visible** to place the control table below the opening heading. The document name defaults to the heading or filename. **Hidden** stores the table in the Markdown settings comment. **As in file** uses the table already in the file. Hidden information is still readable in the source.

**Save Project** updates Binder previews, printing and PDF exports. To make the changes visible in Linje Writer and other Markdown readers, choose **Write current settings to all documents** and review the proposed file updates. For selected files, use **Review Changes** in Properties. Each updated file is backed up.

At the bottom of **Document control**, open **Rows and labels…** and check **Written by** to display the author. A blank document author uses the project author. You can set different authors in **Edit by file → Details**. Changing the row label or hiding the row keeps those names intact.

Check only the rows you want readers to see. For example, keep just the name, document number and revision. Keep at least one visible row. Older tables retain their saved row choices and empty-row behavior until you change the checkmarks. Hidden values remain in the Markdown settings comment and can be shown again. Hiding a row does not remove sensitive information from the source. **Reset** restores the labels in the document language and keeps each document’s row choices. A dot beside a changed label marks the edit. Hover over the field to see the previous wording. The **Different table labels** filter finds existing tables that differ from the project.

Binder reads matching two-column tables with a blank second heading. New tables use the project labels if available, otherwise the document language when set. Under **Entries without a revision or date**, choose the first column label for entries with a description alone. Existing tables keep their original labels until you edit them. The fields under **Rows and labels** let you rename the table, each row and the change log for the selected documents. The description beside each field identifies its purpose. Give each row a distinct name. Choose **Use project rows and labels** to apply the current project wording without adding tables to other files or **Reset** to use the default terms for the document language. Matching rows take priority over saved details. Updating details also updates the corresponding rows in an existing table. Additional rows are preserved. Check duplicate tables or duplicate fields in Linje Writer before trying again.

If existing tables use different wording, **Review Changes** offers **Review with Project Labels**. This keeps your other edits and shows the proposed labels before you confirm. **No files to update** means there is nothing ready to write. Read the reason under each filename and use **Back** to change your choices.

## Change log

Choose **Properties → Change log → Placement** for one or more documents. **At the start** places the log after the control table or the opening heading. **At the end** places it after the main text of its own document, including in a combined PDF. **Hidden** keeps the history in the file. Choose **Project** or **As in file** to clear a local override. Choose **Edit entries…** to open the log. If the log is hidden, the entries stay in the file.

The list follows the order in the document. Edit a revision, date or description directly in its row, or choose **Remove**. When the selected logs differ, expand a filename to see its rows. Select one document to correct its entries.

- Choose **New revision** below the list. Binder suggests the next number and today’s date. You can type over both values. The last new row updates the document revision and date. Choose several files to add a shared description. Values set in **Edit by file** take priority.
- Choose **Add earlier revision** above the list to insert a row at the top. Earlier entries leave the document revision and date unchanged.
- Paste earlier entries with ⌘V. Copy one description per line or two or three tab-separated columns without headings. Use revision, optional date and description.

Use each revision number only once in a document. Line breaks inside a description become spaces in Markdown. Use **Review Changes → Preview Pages** to check the result. A log in a different format remains in the document. If you copied entries from that original, check for repeated content before publishing.

Changing a revision requires a new approval. To record an approver, choose **Approved** and check the name and date before confirming.

## Headers, footers and filenames

In **Properties → Page layout**, choose **Edit…** next to the header or footer. Choose **Custom** and delete the text to leave positions empty even when the project supplies values. Choose **Follow project** to restore shared settings. Use **Insert Field** at the cursor or select text to replace it. Choose a project field, **Document Title**, **Document Number**, **Revision Number**, **Status**, **Valid From** or **Next Review**. For an existing typed number, select it and insert the field once to link it. To override a field replace it with ordinary text. When editing many documents you can fill just one position and keep other positions and page visibility as they were.

If a shared value is missing, choose **Project Settings** in the header or footer editor or in **Review Changes**. You can also use the gear while editing **Properties**. Under **General**, fill in the project name, company, author, client or website. Choose **Save Project** and leave optional file updates unchecked. Binder returns to your draft. Review the document changes again before updating the files.

Use **Properties → Document control** for an individual author, document name, revision or dates. A document author takes precedence over the project author. For multiple document numbers, choose **Edit by file → Numbers**. Temporary batches have no shared project settings. Use plain text for missing project values or open the project folder.

Binder saves the actual values for Linje Writer to display. It also remembers linked fields for later Binder updates. When using document settings, a manual edit in Linje Writer takes precedence over the corresponding saved field template. A shared project header or footer still applies until you create a document override. Reinsert fields to link them again. Check margins in the preview.

The **Export** menu groups the five outputs by purpose. Document exports use the checked files or the active group, including **Entire project**. When working on one highlighted document without checkmarks, **Combined PDF** offers all visible chapters and the other document exports use that document. They include every status and leave the originals untouched.

- **Individual PDFs** saves a PDF for each document.
- **Combined PDF** puts two or more documents in one PDF, starting in project reading order.
- **Markdown Files** makes byte-for-byte copies of the source files.
- **Project Overview** creates a separate PDF listing the files you choose.
- **Project Package** checks publication eligibility for the active selection in reading order and creates a dated folder with PDFs and a linked Markdown index.

For individual PDFs, Binder asks before saving a file with preview warnings. Choose **Export Anyway** to keep the previewed result. For a single file, **Back** returns to the settings. For a batch, **Skip File** continues with the next document and **Stop** ends the batch. Completed files stay in place. Check the final report for warnings. Click an exported filename to reveal it in its folder. **Copy Report** includes full paths. Binder still checks for changes on disk and refuses to overwrite existing files.

Layout changes in the export dialog apply only to the exported PDFs. Keep linked assets in the same relative locations. Use **Save beside each original** or choose a destination folder.

Type a filename or use **Insert Field** to combine the original filename, document number, revision and status. **Today's Date** inserts the local date as editable text in your date format, with hyphens in place of slashes. With ISO selected, type an underscore after the original filename and insert the date to get **Procedure_2026-12-17.pdf**. For example, `{author} - {title}` can produce **Julie Lee - The Interview.pdf**. You can also use `{document_number}` and `{revision}`. Binder adds the extension. Check the first filename, then review the export report for missing values, invalid names, layout issues or existing files. Choose a different name to avoid a collision. The same fields are available in **Export → Project Package**.

## PDF metadata and checks

Linje Writer headers and footers can reference PDF properties such as `{pdf.number}` and `{pdf.revision}` alongside plain text. Binder resolves them for each chapter using current document control, including recognized tables. It leaves the Linje Writer fields in the source intact during export. Use `{pdf.revision}` to follow the PDF value, including a local fallback, or the Binder template field `{revision}` to use the control value alone. Check for repeated labels if the same information already appears in a visible table.

Individual PDFs use the file’s PDF fields. Binder supplies missing names, authors, organizations and keywords from document and project properties. When document control is active, a populated document name, document author, number or revision takes priority over the matching PDF field. If a linked **Written by** row uses the project author, the PDF uses that author too. Otherwise project defaults fill gaps. Binder skips automatic placement of the author or organization when a Linje Writer PDF field already displays it in a header or footer. Explicit project templates still apply. For a book, open **PDF metadata** in the combined PDF settings. The book uses its own fields and project defaults, independently of chapter metadata. Review these public details before sharing a PDF. These fields are visible in the PDF properties and XMP.

Before writing the file, Linje reopens the finished PDF in memory and checks the page count, page sizes, metadata and embedded fonts, including fonts in placed pages. A failed check stops the export and leaves any previous file intact. This check does not certify PDF/A, PDF/UA or PDF/X. The local MCP tool **inspect_pdf** reports metadata, language, XMP presence, fonts, links and bookmark availability for a saved PDF.

A revision in the PDF properties is independent of a version typed on the page. Check both when you publish. If the revision is filled in, the archive copy includes its XMP field definition. Readers can interpret the metadata locally. Keep sensitive details out of these public fields.

## Archive a PDF

Choose **File → Export PDF/A-2b…** to save an archival copy of the current document. For individual PDFs or a combined book, select **PDF/A-2b** next to the output format. In an overview or project package, select **PDF/A-2b**. The choice applies to this export only. Keep the editable source separately.

Linje embeds an sRGB colour profile and checks the archive metadata and resources before saving. Image edges can look slightly different because PDF/A disables image interpolation. If your archive requires proof of conformance, validate the finished file with veraPDF using the PDF/A-2b profile.

## Prepare a print copy

Choose **File → Export PDF/X-4…**. For individual PDFs, a combined book, a project overview or a project package, select **PDF/X-4** in the export dialog. Select the CMYK profile supplied by your printer for the paper and press (.icc or .icm), then save a separate PDF. Linje embeds the profile and keeps colour-managed RGB content for conversion by the printer.

The page size is the final trim size. Linje adds no bleed or crop marks. Link text stays visible without interactive links. Ask the printer to preflight the file before production, especially if they require bleed or CMYK-only artwork.

Colours can look different when a PDF reader simulates the press, especially where transparent layers overlap. Check the saved print copy with the printer’s profile and request a proof for colour-critical work.

Review **PDF/X-4 preflight** before saving. Check the trim size, output profile, detected colour spaces and embedded fonts. Review pages flagged for transparency or incomplete checks. Linje measures each image at its printed size. Below 300 ppi, consider using a higher-resolution image or placing it at a smaller size. Follow the printer’s resolution requirements.

You can proceed after an advisory or cancel before the PDF is written. Errors such as an invalid profile or a missing embedded font stop export. When exporting several PDFs you can skip a file or stop. Completed files are kept.

If Linje rejects the profile, ask the printer for a complete CMYK output profile in ICC v2 or v4 format. With the local **inspect_pdf** tool, check **pdf_details.print** in the saved copy. Compare **profile.sha256** with the checksum of the profile supplied by the printer. **trim_matches_media_pages** should match the page count for an Linje print copy.

## PDF reading order

Manual testing of exported PDFs with VoiceOver on macOS and NVDA on Windows is still pending. Automated checks cover document structure. How a screen reader announces the content and handles navigation remains unverified.

PDF export automatically tags headings and paragraphs for screen readers. The combined PDF follows one heading hierarchy in book order. A heading sits one level below its nearest preceding higher-level heading, even across a page break. Start each independent chapter with # or use the option to add missing chapter titles. The cover and contents titles are separate from the chapter hierarchy. These tags leave the visible text and layout unchanged. Running headers and footers stay outside the reading order. Linked PDF covers and fixed inserts do not inherit the tags of the original files. Check these pages separately.

Chapter lists keep their nesting. Markdown and Linje Solve tables identify column headings and data cells. The PDF tags active links, including links between chapters and entries in the table of contents.

Supported display equations have a text label in the PDF. Fractions, roots and other expressions use a single line of mathematical notation. Explain complex equations in the surrounding text because screen readers can pronounce symbols differently.

Describe informative images inside the brackets, as in `![Water level rising at the pier](pier.png)`. The PDF uses this as alternative text. Leave the brackets empty only for decorative images. A separate caption stays in the reading order. Explain important relationships in diagrams in the surrounding text.

Linje adds Unicode maps for MacRoman and supported East Asian character collections when the font has no map. On macOS, Linje also uses the text behind individual characters to fill gaps in some TrueType fonts. It skips ambiguous matches. This helps PDF readers search and copy text. In **inspect_pdf**, **fonts_without_to_unicode** lists fonts without an explicit map. Test search and copying on inserted pages too.

In **inspect_pdf**, **tagged** indicates that a structure tree is present. Under **pdf_details.headings**, **by_level** counts H1 through H6 across the whole file. **level_jumps** counts times the structure skips a level. **first_jump** locates the first such heading. If **headings** is null, the structure is unavailable or unreadable. Check the reading order with a screen reader before sharing.

## Export a book, manual or magazine

Arrange your documents in the sidebar. Check two or more files, or leave all boxes clear to combine the whole visible list. Choose **Export → Combined PDF**. The arrows move chapters for this export only. Check the first chapter and the file count before saving.

- **Title page** adds a single opening page. When you enable a new title page, **Cover title** follows the project name and the author is suggested for the credits. Edit the cover title to keep your own wording, or clear it to use the PDF filename. Previously saved titles keep their wording. You can also edit the subtitle and credits. Choose **Use PDF cover…** to replace the generated page. The cover counts as page one and precedes the contents, without a header or footer. **Use generated title** restores the previous text. Automatic chapter covers stay with individual documents.
- **Table of contents** collects headings across the files and links them to their final pages. Enter a heading in your own language. New contents lists start at **Heading 2**. Choose **Include through** to set the depth for the whole book, from **Heading 1** (top-level headings only) to **Heading 6** (all levels). Check the preview for chapters with no headings at the selected levels. If no headings qualify, Binder skips the contents page. Choose whether the first chapter starts on a separate page. Later chapters always start on new pages.
- **Group by** defaults to **None** for a flat list of chapter headings. Choose **Folders** or **Categories** to insert parent titles in the contents. Each title links to the first included heading below it. Heading depth applies to document headings. A group title repeats if chapters return to that group later. Binder keeps chapter order and includes each document once.
- **Use the document name for chapters without a level 1 heading** adds a heading in the PDF. If the document name is blank, Binder uses the individual document’s cover title, then the filename without its extension. Open **Added chapter headings** in the preview to see the filenames and headings. The Markdown stays unchanged.

Set reusable choices under **Project Settings → Combined PDF**. **Preview Pages** here shows the entire project in reading order with your pending settings, before saving. To check just a selection, use **Export → Combined PDF**. Existing projects without book settings start from the first chapter. **Header** and **Footer** under **Title page** and **Table of contents** control just those pages. Changes in the export dialog apply to this PDF only.

Choose a local, unencrypted PDF from any application with exactly one page matching the final paper size and orientation. Use PDF 1.7 or earlier, up to 32 MiB, with the whole sheet visible. Flatten forms and comments and remove attachments first. Cover links are inactive. Complex files may be rejected. Check the size again after moving chapters or changing the export layout. The project stores a path and checksum for the book cover. If the PDF changes or moves, choose **Replace PDF…** and review the preview before exporting. A missing, changed or mismatched cover blocks that PDF.

Individual exports keep Linje Writer’s title and contents markers. In a combined PDF, Binder uses the book settings and omits automatic chapter covers and `<!-- linje:contents -->` from chapters. A pair of page breaks immediately surrounding such a list is omitted with it. Numbered title pages and `<!-- linje:contents local -->` remain. Each file has its own title numbers and PDF links. Local lists stop at the file boundary and show book page numbers.

For a combined PDF, Binder follows **Page break before Heading 1** from the first chapter in Linje Writer. **Always new page** applies even to chapters within a file. File boundaries and manual breaks do not add a second break. Individual PDFs follow each file’s own setting.

If the book breaks differently from an individual PDF, check the first chapter in reading order. Open it in Writer and compare **Advanced Settings → Pagination** and **Advanced Settings → Letter spacing** with the affected chapter. After a change, save the chapter in Writer, refresh Binder and check **Book** again.

In single-column chapters Binder compares breaks over several pages. Check questions with answers, introductions to lists and short conclusions in the combined preview. From **Standard** upward, automatic line spacing and the size of images with automatic width can change slightly. Set the shared line spacing explicitly to keep it fixed. Set an image width in Writer to protect its size.

The first chapter supplies the shared page layout, including Writer’s page fill and letter spacing adjustments. Individual PDFs use each document’s own adjustments. Binder recalculates automatic fine-tuning for the combined layout using the first chapter’s setting. When you choose a step toward Fill pages in Writer, Binder compares page counts and unused space across the whole book, including gaps in columns and above footnotes. Check the combined preview for changes to paragraph endings and note numbers. If note numbering or placement cannot be verified, PDF export stops. Both export modes preserve local letter spacing for paragraphs and headings, including an explicit 0%. Even at Fill pages, Binder respects the chosen paragraph spacing. To restore automatic spacing for a paragraph, clear **Custom letter spacing** in Writer and save the chapter. Changing margins or text size in Binder preserves these adjustments.

Each chapter keeps its own header and footer, including its source filename. Changes under **Header** and **Footer** apply across chapters. Binder resolves fields separately for each chapter. Page numbers run through the publication. Set note placement in Linje Writer for each file. In a combined PDF each file is one chapter. The first file sets the numbering rule for the book. Footnotes use 1, 2, 3 and endnotes use i, ii, iii. Images resolve relative to each chapter. Binder keeps the original Markdown unchanged.

**Combined filename** starts with the project name or **Combined** if the project has no usable name. You can type another name. Document fields inserted in this filename use the first chapter.

Use **Preview Pages** to check the complete PDF and **Show Settings** to return. If Binder detects problems, it lists warnings for the whole book. Choose **Back** to return to the export settings or **Export Anyway** to keep all chapters and save the PDF as previewed. This choice applies only to this PDF. For separate files choose **Individual PDFs**.

## Links between chapters

Use a relative Markdown link such as `[See the method](Methods.md#sample-size)` to jump to **Sample size** in another chapter. Use `[Appendix](Notes/Appendix.md)` to jump to the start of a file, even without a heading. Write spaces in filenames as `%20`. In a heading link, use lowercase letters and hyphens for spaces. For repeated headings in one file, add `-1` for the second occurrence, `-2` for the third and so on.

Book preview and the combined PDF follow the current reading order. A link such as `[Details](#details)` looks in its own chapter first, then falls back to the existing book-wide heading names. Binder warns before export if a linked Markdown file is missing from the book or the specified heading in that file is missing. Check the path and heading, or include the missing chapter. If you continue, the unresolved link stays inactive.

## Insert pages

Choose **Export → Insert pages** or open **Combined PDF** in **Project Settings**. Click the insert count above the document list to return. Save the source inside the project folder. Add the file, then choose the chapter it precedes or leave it at the end. An optional title adds a chapter heading for Linje Solve or a navigation entry for a fixed page. Reorder items sharing a position with the up arrow. Check the combined preview before publishing.

- Linje Solve tables and charts follow the book style, headers, footers and page numbering. Binder aligns calculation columns across all inserted notebooks, grouping tables with and without formulas separately. A table that cannot fit the shared widths adjusts independently. Fix any calculation errors in Linje Solve first.
- Linje Layout designs and static PDFs retain the entire page. Each page counts in the book. Choose Fit inside book margins to scale it down and show the book header and footer. Leave this off for full-page artwork or if the PDF already contains page numbers.
- Keep Linje Layout beside Binder to render designs. For fixed pages, use the same paper size and orientation as the book. The PDF cover restrictions apply except that inserts may span multiple pages, up to 128 fixed pages in total. Internal links and annotations from the inserted file are discarded.
- A changed insert must be reviewed again. Choose the latest file in Project Settings, check the book preview and save. Codex can use set_inserts with the complete ordered list of items. Each item has path and optional before, title and show_margins. Omit before for an end page. A book needs at least one Markdown chapter.

### Check linked files

Use **Check linked files** in **Insert pages**, or inspect_project in Codex, to see which generated files need review. Keep each .ark.json file with its output. The file records how a field set, chart or filled template was made. Use inspect_links for an overview. Binder lists affected chapters and inserts under dependencies.affected and holds final MCP publication until the links are reviewed. Draft export remains available. Refresh source values before dependent files. Run refresh_link in the app listed for the output. Check the new values, graphic or text and repeat with review and apply=true. A changed output must be reconciled manually. Updating a template copy does not grant approval or replace a linked cover automatically.

## Show document status

The interface uses the display language. Generated document status names use the document language. In **Project Settings → Document control → Status names**, you can choose your own names for Draft, In review, Approved, Archived and Needs approval. Binder keeps custom names when the display language changes. They appear in the document, file list, overview, register and publication index. The approval rules stay the same.

- For a page margin, choose **Header** or **Footer**, click a position and select **Insert Field → Status**. In a combined PDF, each chapter shows its own status.
- For a Markdown table, check **Status** above **Approved by** in **Rows and labels**, edit the row label if needed and choose **Save Project**. Check the table changes you want and choose **Review Changes**. For individual files use **Document control → Rows and labels…**. Changing the printed text by hand cannot grant approval.
- For export filenames, use **Insert Field → Status**. Check the first filename before exporting.

You can hide the status in any of these places. Preview and PDF output use the current status. After an external edit, a linked status can show **Needs approval** even if the saved Markdown still shows the last approved version. Review and update the file to save the current wording. Markdown copies always preserve the original bytes.

## Approve and publish

In **Properties → Document control**, choose **Approved**. Enter the approver’s name and a valid date. Both are required. Binder suggests today. For individual statuses, names or dates, choose **Edit by file → Status, approval & dates**. Individual cells take priority.

Choose **Review Changes**, inspect **Preview Pages**, then confirm with **Update & Approve**. This approves the final version of every ready file. Leave the status untouched for ordinary updates. Choosing **Draft**, **In review** or **Archived** removes the approval date and approver from the current version. **Archived** also stops review reminders. The change log stays intact.

**Needs approval** means the version has changed or its approval lacks a name or valid date. Binder omits the previous approver and date from the preview, PDFs and register. Opening the folder leaves the saved Markdown untouched. A change to the text, table labels, page settings, identifiers, author or project details can trigger this status.

- Click **Needs approval** on a document to open its approval fields. Enter the name, check the date and review before confirming.
- For several documents, choose **Review & Approve** above the list or in **Export → Project Package**. Only files needing renewed approval are included. Enter the approver’s name, check the date and file count, then choose **Review Pages** before approving.
- While reviewing an update, check **Renew approval**, enter the name and check the displayed date to approve the affected versions when you save. Drafts and documents in review keep their status. **Update Files** on its own saves the changes. The results show which files still need approval.

The checksum covers the finished text, settings and selected document and project details. Older approvals cover fewer fields. Approval is a local record. It does not authenticate the reviewer or track system fonts or the current date.

New approvals check linked files by content. Load external images before approving. Binder checks the pixels loaded with your permission for this session. Reopen the folder and reload to check the server again. Missing or changed pictures require review. Older approvals keep their original scope until you approve again.

Choose **Export → Project Package** (⇧⌘E). Files without document control are included unless archived. For files under document control, when the selection consists entirely of drafts, **Include drafts and documents in review** starts checked. Otherwise only approved versions of controlled documents are selected by default. Check the list before publishing. Archived files and files marked **Needs approval** stay out. Binder flags missing or blocked images, calculation errors, invalid diagrams and margin problems. Choose **Publish Anyway** to include that PDF with the reported issues, **Skip File** to omit it or **Stop** to end the package. Publication status rules still apply. Check the matching definitions for any reported footnotes.

Choose a destination for a new dated folder. Binder preserves subfolders, creates a PDF for each successful document and writes **Index.md** with linked titles, status and page count. Author, document number and revision columns appear when used. Review the results before distributing the folder. Partial and cancelled publications can contain fewer documents. Existing publications remain intact.

## Keep your files

To move a book, copy the project folder including the hidden .linje-binder.md file and the local pictures. Preserve relative paths and check any images stored outside the folder separately. Open the copy, check missing documents and inspect the combined preview before removing the original. Private history and unfinished forms stay on the original computer.

Binder stores document details under **studio** in the existing linje:document comment at the beginning of each Markdown file. The text, tables and relative links remain in the file. Keep image folders with their documents. Preserve the comment to retain layout and document details. Other text editors can read the file without either app.

Use **Settings** (⌘,) to manage the project library and choose a theme. Each Linje app remembers its own preferences.

## Work with Codex

Use Linje Binder via MCP to organize saved chapters, review project changes and publish a book. For example, ask Codex to check reading order, preview the book and export a combined PDF. For writing a single report or changing chapter text, use Linje Writer. If only Binder was requested, explain which chapter files are needed before using another app.

To share the current selection, open the project and enable **Share project selection via MCP** in Settings. Close Settings and ask your MCP client to inspect the open project. Only the selected and marked chapter paths and document count are shared through this option. Turn it off to disconnect.

Start Binder MCP in your workspace. Use inspect_project and validate_project to check chapters, settings, review status and publication issues. Use create_folder for a new empty folder. create_project proposes a fixed list of the current chapters. Use order for a specific list. To automatically include future files, omit order and set follow_folder to true. Open the saved folder in Binder to add it to the library. configure_project changes defaults. set_reading_order takes every chapter once. set_cover selects a PDF inside the project or restores a generated cover. update_metadata proposes changes to one chapter.

### Add chapters to a saved project

1. For an empty book, use Linje Writer to save the first chapter in the project folder. Call `inspect_project` in Binder. Check `documents` for the reading order and `membership.outside` for saved Markdown files outside the fixed list. The report separates missing paths (`missing`) from files Binder cannot check (`unavailable`).
2. Ask Binder to add the chapter. For example, call `set_membership` with `{"folder":"Manual","mode":"fixed","add":["Part 1/Welcome.md"]}`. Use exact paths relative to the project, with forward slashes. To exclude a chapter, use `remove` with its path. You can add and remove chapters in the same proposal.
3. Review `proposal.membership` and the proposed settings. After confirmation, repeat the call with the same arguments, `apply=true`, `snapshot` and `review`. If a chapter changes, inspect and review again. Binder saves the project file with File History. Removing a chapter clears its reading order and category placement. The Markdown stays on disk. Move any anchored inserts first. For a renamed chapter, use **Project documents** in Binder to reconnect it and keep its placement.
4. Check the returned `documents`. Use `set_reading_order` to reorder all included chapters, then validate and preview the book.

If an insert belongs before a missing chapter, use `set_inserts` with the complete list of inserts. Choose an available chapter for `before` or omit it to move the insert to the end. Review and apply this change first. Then review a fresh `set_membership` proposal to remove the missing chapter. Unreadable files must be resolved before either change.

Use `mode="follow_folder"` without add or remove to include all readable chapters now and on future scans. Review which files enter the project and which missing paths will stop being tracked. Switch back with `mode="fixed"` to keep the current chapters. You can exclude files in that proposal with `remove`.

The project editing tools return state=proposal without writing. The top-level settings describe the saved project. Proposed settings are under proposal. A successful apply returns state=saved and the refreshed snapshot. Set contents_depth to a level from 1 to 6 in create_project or configure_project. Check the proposal, then repeat the request with apply set to true and the returned snapshot and review tokens. Include pdf_revision when linking a PDF. Review again if any source changes. Previous versions are available in Binder history. Only people using Binder can grant approval.

### Publication fields

Open **Project Settings → General → Publication fields**. Enter a shared revision, owner, number or dates. Use {project.revision} in a header or footer. Individual document revisions still use {revision}.

Codex can use export_fields with a chapter and a new JSON filename to share the current values. Use fill_template in Linje Writer, Linje Layout or Linje Solve with a saved text template, that JSON file and a separate destination. Write {{project.company}}, {{project.revision}} or {{document.number}} in the template. Review the filled source before saving. Repeat the export and review when values change. The resulting document keeps its text without the project.

## Publication packages with Codex

Run validate_project and review the status of every chapter. Use publish with that snapshot and a new package folder. Binder enforces the normal approval rules. To prepare a review copy with drafts, explicitly request draft=true. The file is called Draft.pdf and the manifest records its status. Approval stays in Binder.

Keep Manifest.json with the PDF, register and numbered UTF-8 chapter snapshots. Register.txt contains Markdown. The snapshots are for comparison and do not include linked assets. Keep the original project folder for editing. To check the next revision, run compare_revisions with the previous package folder. The comparison shows added, removed, reordered and edited chapters, including the range between the first and last changed lines. Pass previous when publishing to include Changes.json. Each package needs a fresh folder.

### Editable archive

Use archive_project with a new zip_path. Review the listed files, then repeat with snapshot, review and apply=true. The ZIP preserves relative paths, saved project settings, chapters, inserts, images, covers and tracked sources. Add separate designs, unlinked originals or templates explicitly with include. Use local, relative resources. Keep the total under 256 MiB. Extract to a new folder and open it in Binder. Use publish separately for a review or distribution copy.

## Check a saved PDF with Codex

Use inspect_pdf with the saved path and a page number starting at 1. It returns the page count, paper size in points, available text and the file checksum (sha256). Use pdf_revision for revision checks and replacements. preview_pdf renders the actual saved page. Windows reads tagged ActualText, which can be absent on imported pages. Check the page image before concluding that a page is empty. Windows uses a separate CPU renderer for MCP previews. For complex imported pages, also check fonts and transparency in the recipient’s PDF reader.

## Version and licenses

Open **About Linje Binder** to see the version, **License** and **Third-Party Licenses**. For Rust, select **Rust standard library** in the list and choose **Open Rust Notices…**.
