# Linje Layout User Guide

Design a page in Markdown, check the preview and export a searchable PDF or an image.

New designs use `.layout`. You can open an existing `.folio` file and save it in place. Use **Save As** for a separate `.layout` copy.

Use **Tools** at the top left to hide or show the tools. **Navigator** and **Styles** beside it open the corresponding lists. In PDF view, opening the tools returns you to Split.

Click or drag the switch at the top to choose **Source**, **Split** or **PDF**. In narrow windows, hover over an icon to see its name. **Fit** follows the window. Zooming in or out locks the displayed percentage, even when you resize the window or toggle a panel. Click the zoom label for a fixed 100% scale with one screen point per PDF point. Use the fit button to return.

Tool windows and Settings open in one of two sizes, depending on the controls they contain. Drag the lower-right corner to resize the window. Scroll through longer forms while the buttons at the bottom stay in place.

In a new blank document, open one of the last five files or choose **Clear list** to remove only the shortcuts. Add content to enable PDF export. Hover over an underlined error for details.

## Plan the page and keep it editable

1. Choose the paper and orientation. Use a single page for a cover or poster. For a longer story set `mode: flow` in Defaults.
2. Use independent boxes in a Row for side-by-side items. Use columns for a continuous story. In Layers, later boxes paint over earlier ones. Check the source order as well as the finished page.
3. Save the `.layout` file before choosing images. Keep the picture files with it. Resolve missing files and overflow before exporting. If the design moves to another computer, check font substitutions and line breaks.
4. For a cover request, save the editable design, then use **Save & Insert** to return a PDF. A later design change needs a fresh export and review in the receiving app.

## Start a document

Linje Layout opens a blank document with the paper, orientation and page mode from **Settings → New Documents**. The **Defaults** section sets up **Contemporary** with Georgia, 25 mm margins and three heading sizes. Start typing below it or choose **Box** on the left. Choose **File → New** for another blank document.

To move a box, select its Box line, indented settings and text. Cut with Command-X and paste with Command-V between two boxes. Use Command-C to copy it instead. Keep one Defaults section at the top.

## Try the tour

Choose File → Open Example for an editable copy. Click “Dawn walk” in Preview. In the editor, replace the title with “Sunrise on the ridge”. The title wraps and the date moves down. Press Command-Z to undo.

Open Styles and click the swatch beside $accent. Choose blue to change the mountain and footer together. Right-click the gold sun and choose Fill → coral to change just the sun.

Click the introduction beside “Linje Layout”. In the editor, replace “Avenir Next” on the body line with “Gill” and press Tab to try Gill Sans. The title keeps its separate heading font.

Add “old” before “stone bridge” in the invitation. Both word counts in the status bar increase by one.

Source groups the word count for the entire file with your line position. It includes layout commands and values. Preview groups the word count for the page text with the box count. Both preview totals cover all pages. A box that continues onto another page counts once.

Line shows the current source line and the total, including blank lines. A long line that wraps on screen still counts as one. Hover over either group for a reminder. In a narrow window the counts can stack to leave room for warnings on the left.

For ready-to-copy examples, choose Syntax Cheat Sheet in Help. Drag the window beside your page and resize it by a corner. On macOS you can also use Find to search the active Help window.

Choose Edit → Find (Command-F) to search the source, including layout settings. Press Enter or Command-G for the next match and Shift-Enter or Shift-Command-G for the previous one. Escape closes Find. Toggle Box Guides in View with Option-Command-G.

## Share a value or a box style

Open **Styles** in the toolbar or choose View → Styles & Values (Command-5).

Choose **+ New value**, name it “brand” and pick a color. Click **Create**. Select a box in Preview and choose **Use → Fill** beside $brand. Select another box and choose **Use → Text color**. Now click the swatch and pick a different color. Both boxes change.

Click the value itself to edit the name or value. Press Return or click **Update** to change every use. File → Save writes the confirmed changes to disk. Click the use count to visit a definition or a setting in the source. The count includes each reference once, even when a style affects many boxes.

**Use** lists compatible properties for the current Box, Row, Layers group, Style or Defaults. In plain Markdown it changes document defaults. To make an exception, change the setting on one box with Edit Box or replace its reference in the source. When typing a property, enter $ to see compatible names and press Tab to accept one.

Under **Repeated Settings**, choose **Share…** to review matching settings and give them a name. Keep the original value to preserve the design. Matching colors can link across text, fills, borders and accents. Other matches use the same property. Command-Z undoes the whole change.

## Reuse several settings together

Select a box and choose **+ New style**. Name it “Card”. Linje Layout copies the box’s local text and appearance settings. Use **+ Add property** to include more. The arrow beside each field offers shared values and suggestions.

Leave **Apply to Box** checked to move matching settings into the style. Clear it to keep the original box independent. To start with an empty style, click Defaults in the source before choosing **+ New style**.

Select another box and choose **Apply** beside Card. If the box has matching local settings, choose whether to keep them or replace them with the style. Each box can use one style. Choose **Edit** to update that style across the document.

## Design a cover for Linje Writer or Linje Binder

Choose Design in Linje Layout… in the title page controls of Linje Writer or Linje Binder. A separate Linje Layout window opens with a one-page template matching the document style, paper size and orientation. The cover bar names the requested style. Contemporary, Signature, Corporate, Editorial, Literary, Technical and Journal each have a different editable design. Replace the title, subtitle and author or open your own design. Save As keeps an editable .layout file.

For a cover based on an older document, check the style in the cover bar. Classic opens as Signature, Modern as Technical, Hybrid as Corporate and the original single-column Editorial as Contemporary. The current two-column Editorial has its own template.

Choose Save & Insert in Linje Writer… or Save & Insert in Linje Binder… and save the PDF beside the document or in its project folder. You can confirm replacement of an existing PDF. Keep the title page editor open in Linje Writer and choose Insert or Update to confirm the PDF. Binder adds it to the open form for review. If you left the form, return to the original selection and choose Insert with the filename.

Keep the PDF with the document. Replacing it affects other documents that link to the same file. Select the updated PDF again in those documents. Export PDF Only and File → Export PDF save a copy and leave the request open. Closing Linje Layout without inserting leaves the title page alone.

## Customize keyboard shortcuts on macOS

Choose Settings in the Linje Layout menu, then Keyboard Shortcuts. Search by command or menu. Compare the Default and Shortcut columns. Click a shortcut or Set… and press the keys you want to use. Try a shortcut for Syntax Cheat Sheet.

Use Command, Control or Option with a character, or use a function key. Linje Layout warns if another menu command uses those keys. During recording, Delete clears a shortcut and Escape cancels.

Reset restores one command. Restore All Defaults resets the whole list. Changes take effect immediately and stay on this Mac. This guide shows the default keys.

## Write inside a box

Choose **Box**, enter the text, adjust size or colour and check the page before choosing **Insert**. Double-click an explicit box on the page or in Navigator to reopen it. Clear a local setting to inherit it. Right-click the tool for quick actions. For a row or layers, select each numbered box to edit it. Use **Defaults** to set paper, spacing, text color, box fill and PDF metadata. In **Image**, try Fit and Fill at a fixed height to compare the crop.

When writing in Source, start a box with Box. Press Return after a layout header for an indented property. Leave a blank line before the text.

Linje Layout keeps a possible property name out of the preview while you type. Press Tab to see choices, use Up or Down and press Tab or Return to accept. Escape dismisses suggestions. Text below the blank line appears immediately.

Long paragraphs wrap inside the indent guide. Drag the divider to change how much fits on screen. Press Return to start a new source line.

Try typing “fill: bl” just below Box to compare black and blue swatches. Press Tab on a color, font or number to see alternatives. You can also type your own measurements.

## Arrange the page

The pencil marks the selected object. A plus adds a new one. Select a box in a row to open **Edit Box**. **Edit Row** opens the same window at the row settings. **Size & Position** and **Appearance** open the selected box or line. On a row or layer group header they open the group layout or shared settings. Right-click **Edit Box** or the box on the page for **Add beside** and **Add below**.

When entering a measurement, finish the number and move to the next field. Check the bottom of the editor for any errors. Click a shortened message to read it in full.

Use **Row** for independent boxes. Choose **Columns** to continue one story across several columns.

## Make a row of three boxes

1. Choose **Row** and select **3** under **Row layout**. Try **Wide left** and set a gap of 6 mm. The widths below the preview show how much room each box gets. Leave height automatic to follow the tallest box.
2. Open **Shared settings**. Set inner padding to 2 mm under **Box**, then choose **Text** and center the text. Under **Border & Accent**, try a gold stripe across the top. The group stores each setting once.
3. Click a box in the preview or choose its number. Write under **Content** and set its fill under **Appearance**. Switching boxes keeps your edits. **Move left** and **Move right** move the content and its local settings together.
4. Choose **Insert** for a new row or **Update** for an existing one. Undo reverses the whole edit. **Cancel** leaves the document untouched.

A box follows document defaults, then the group, then its named style. Local settings take priority. An empty field such as **Row · 2** shows where the value comes from. Clear a local field with **×** to follow the group or style again.

**Shared settings** lists exceptions by number. To reuse a repeated value, choose **Use 2 for all**, for example. If the values differ, choose **Use value from…** and pick a box. If you have already set the group value, **Use for all** removes just that property's local exceptions. Named styles stay in place. Use **Row layout** to reset individual widths or heights to the row settings. For one box, open **Size & Position** and choose **Proportional** to give it a share of the remaining width. A share of 2 gets twice the space of a share of 1.

Set the paper and margins in Defaults. Use Flow for multiple pages. Rows, Layers groups, images and shapes stay together. Long stories can continue on the next page.

## Put one box over another

Choose Layers on the left or press Shift-Command-L to insert a group. To add a label to an existing picture, right-click its automatically placed box and choose Add layer. The last Box before End Layers appears in front.

Click a layer in the preview or choose its number in **Edit Layers**. Switch to **Size & Position**. Use the layer anchor to pin it to a corner, edge or the center. Offset moves it from there in millimeters. For example, “offset: -4, 2” moves it left 4 mm and down 2 mm. Set the width to 30% so the label follows the group width.

Choose **Move back** or **Move forward** to change the order. Select a covered layer by number or open Navigator with Command-3. **Shared settings** works like it does for a row. Right-click **Edit Layers** to add another layer or duplicate the group.

Opacity affects the entire box, including pictures and text. The default is 100%. For solid type on a translucent panel, put the lettering in its own box on top. Check legibility in Preview. Text hidden behind a layer may still be searchable in the PDF.

Each box keeps its own height. Linje Layout leaves room below the whole group, including vertical offsets. Keep layers within the group width and any fixed height. Use separate groups for rows and layers.

## Add a horizontal line

Choose Line on the left or Line in the Insert menu. Set the thickness in millimetres in the tool window. The Insert menu also offers a shortcut that selects the thickness in Source.

Select the line and choose **Edit Line**. Set the color, opacity, style, width and thickness. Choose **Set position** for a fixed location or **Automatic flow** to let the line follow the content. To place a line over artwork, select a layer group and choose **Line** in the sidebar. Adjust the anchor and offsets. Keep text in a separate box.

To give a regular box a fixed height and let its width follow the margins, use “size: auto, 50” or “size: , 50”. For a fixed width with flexible height, use “size: 80, auto” or “size: 80,”.

## Change the look

To make a vertical label, choose **Box**, type OSLO and select **Content → Text direction → Vertical**. The letters stay upright and read from top to bottom. **Text rotation** changes the angle of the entire label separately. Open **Fonts and headings** for the body font, heading font and six heading sizes.

Open **Border & Accent**. Click the swatch beside **Accent color** and try teal. Choose **Right** and set **Accent width** to 3 mm. The border has its own color, style and width. A fixed width reserves space. Choose **none** to hide a color or **×** to return to the inherited setting.

Use **Defaults** for the whole design, **Shared settings** for a row or layer group, or a numbered item for one box. The tabs stay visible as you scroll. **Appearance** also includes gradients and vector art in a separate expandable section.

Choose **Type** on a blank page to set the document fonts and sizes. From anywhere in the design, right-click **Type** and choose **Document fonts…**. To adjust a box, group or style, place the cursor inside it and click **Type**. The window shows what you are editing and previews the body and heading fonts. Clear a field to inherit its value. Click Apply to save these edits together. If the source changes, copy any pending values and reopen Type on the correct box.

In the editor, type part of a font name after “body:” or “headings:”. Use the arrows and Tab or Return to accept a suggestion. Tab on a completed name opens the full list. A family can change weight and style with the text. A specific face such as Avenir Next Demi Bold stays the same throughout. Use “headings: auto” to follow the body.

Linje Layout uses fonts available on your Mac. Restart Linje Layout after activating a font. If a document uses a missing font, activate it or choose another before exporting.

Choose **Shape** for a new figure. Select a rectangle, circle, ellipse, triangle, diamond, arrow or star. Add a caption under **Label**. To change a selected box, open **Appearance**. Corner radius rounds a rectangle in millimeters. Set it to 0 for square corners.

**Size & Position** shows the selected frame on the page. Width and height are in millimeters. Inside a row or layer group you can also choose a percentage width. A fixed X or Y is measured from the left or top edge of the sheet. Choose **Set position** to start from the measured coordinates. **Automatic flow** clears both coordinates. Inside a layer group, choose the anchor and adjust the horizontal and vertical offsets.

Use **Defaults** to preview document settings in a separate window. **Apply** updates the source in one undo step. **Cancel** leaves it alone. Keep labels short. Define a named style above the first story to reuse a look.

For a local picture, save the document first. Keep the PNG, JPEG or WebP in the same folder or a subfolder and move them together.

## Insert or repair an image

Save your design first. Place the caret in a box and click **Image** above **Line** in the left panel, or choose **Insert → Image…**. Check **Destination**. Choose another box by line number or **New image box** to append a separate box. Select **Choose Image…** and preview the PNG, JPEG or WebP. **Copy & Insert** copies files from outside the document folder to an unused name beside the design. **Insert** links an existing local file.

In **Images**, enter **Alternative text** in the document language. Describe the information a reader needs. For example, “The eastern footbridge is closed until May” is more useful than “Map”. Choose **Decorative image** when the picture adds no information. If you leave both blank, the dialog reminds you and export remains available.

Select **Open Size & Position after applying** to position the image box right after inserting it. The image and the subsequent position change are separate undo steps.

To edit a description later, select the linked image and choose **Apply** after editing. Check the description when replacing the picture. In **Linked images**, select a flagged link to replace the image or remove the link. Removing a link or undoing an insertion leaves the image file on disk. Keep linked files with the design when moving it.

## Navigate and review

Click **Preview sync on** or **Preview sync off** in the status bar to switch between synchronized and independent scrolling. Linje Layout remembers the setting. Scrolling leaves the selection in place. With sync off, click in the source to reveal the corresponding box once, or click a box in Preview to edit its source. For a story spanning several pages, Linje Layout estimates the corresponding position within the story.

In **Navigator**, choose **Document** for the tree or filter by headings, boxes, shapes, images, rows and layers, columns, lines or styles. **A–Z** sorts only the list. Click a Navigator entry to jump to its source. Drag a divider to resize a pane. Choose Fit Page in View to reset zoom. Box Guides shows the edges and columns.

Use Format Document or Format Selection in Edit to tidy indentation. Press Command-Z to undo or Shift-Command-Z to redo.

## Appearance

In **Linje Layout Settings → Appearance**, choose **System** to follow your computer’s light or dark setting, or select **Light** or **Dark**. **High contrast** uses white text on black with yellow highlights. **Office** uses a light background and a proportional sans-serif font in the source editor.

Choose **Midnight** and open **File → Open Example**. Look for `width: 48%` in the source. The property name, number and unit have distinct colors on a dark background. The preview and exports keep the design’s own fonts and colors.

Change text size, word counts, line numbers and indent guides under **Editor**. Choose English or Norwegian Bokmål under **Language**. The interface, menus and help follow this setting. The document and its layout commands stay the same. Paper, orientation and flow under **New Documents** apply only to new files.

In the source, highlighted commands such as `Box` and `End Box` mark the boundaries of a layout element. The editor colours are independent of the colours you choose for your page.

## PDF metadata and checks

In **Defaults**, add one indented line per field, for example **pdf author: Liv Berg**. The syntax guide includes a complete example under **PDF metadata**. Older versions may report these new properties as unknown. These fields are visible in the PDF properties and XMP.

Before writing the file, Linje reopens the finished PDF in memory and checks the page count, page sizes, metadata and embedded fonts, including fonts in placed pages. A failed check stops the export and leaves any previous file intact. This check does not certify PDF/A, PDF/UA or PDF/X. The local MCP tool **inspect_pdf** reports metadata, language, XMP presence, fonts, links and bookmark availability for a saved PDF.

A revision in the PDF properties is independent of a version typed on the page. Check both when you publish. If the revision is filled in, the archive copy includes its XMP field definition. Readers can interpret the metadata locally. Keep sensitive details out of these public fields.

## Archive a PDF

Choose **File → Export PDF/A-2b…** to save an archival copy of the current document. **Save & Insert** continues to send a regular PDF to Linje Writer or Binder. Choose the archive format when exporting the finished document. The choice applies to this export only. Keep the editable source separately.

Linje embeds an sRGB colour profile and checks the archive metadata and resources before saving. Image edges can look slightly different because PDF/A disables image interpolation. If your archive requires proof of conformance, validate the finished file with veraPDF using the PDF/A-2b profile.

## Prepare a print copy

Choose **File → Export PDF/X-4…**. For a cover sent to Linje Writer or Binder, select the print format when exporting the finished publication. Select the CMYK profile supplied by your printer for the paper and press (.icc or .icm), then save a separate PDF. Linje embeds the profile and keeps colour-managed RGB content for conversion by the printer.

The page size is the final trim size. Linje adds no bleed or crop marks. Link text stays visible without interactive links. Ask the printer to preflight the file before production, especially if they require bleed or CMYK-only artwork.

Colours can look different when a PDF reader simulates the press, especially where transparent layers overlap. Check the saved print copy with the printer’s profile and request a proof for colour-critical work.

Review **PDF/X-4 preflight** before saving. Check the trim size, output profile, detected colour spaces and embedded fonts. Review pages flagged for transparency or incomplete checks. Linje measures each image at its printed size. Below 300 ppi, consider using a higher-resolution image or placing it at a smaller size. Follow the printer’s resolution requirements.

You can proceed after an advisory or cancel before the PDF is written. Errors such as an invalid profile or a missing embedded font stop export.

If Linje rejects the profile, ask the printer for a complete CMYK output profile in ICC v2 or v4 format. With the local **inspect_pdf** tool, check **pdf_details.print** in the saved copy. Compare **profile.sha256** with the checksum of the profile supplied by the printer. **trim_matches_media_pages** should match the page count for an Linje print copy.

## PDF reading order

Manual testing of exported PDFs with VoiceOver on macOS and NVDA on Windows is still pending. Automated checks cover document structure. How a screen reader announces the content and handles navigation remains unverified.

Use Markdown headings to add bookmarks to the exported PDF. Each heading creates one bookmark with the full title, even when the text wraps. A bookmark points to the first line or, for rotated text or boxes, to the box. Bold text alone does not create a bookmark.

PDF export automatically tags headings and paragraphs for screen readers. Use Markdown headings from level 1 to 6. The PDF tags start at H1 and close gaps across boxes and pages. For example, two ### headings after a # heading both become H2. The type sizes stay as designed. Put boxes in reading order in the source, especially where they overlap. Text flows down one column before continuing in the next. For a translucent box, the PDF groups the text as one unit. Keep headings in separate boxes when using opacity.

Use Markdown lists to preserve item boundaries and nesting in the PDF. Keep the box fully opaque so that each item gets its own tag.

Backgrounds, dividers and decorative images stay outside the reading order. A described image gets a Figure tag before the text of its box. The alternative text is for screen readers. Add a visible caption separately. A fixed cover inserted in another application loses the original tags.

Linje adds Unicode maps for MacRoman and supported East Asian character collections when the font has no map. On macOS, Linje also uses the text behind individual characters to fill gaps in some TrueType fonts. It skips ambiguous matches. This helps PDF readers search and copy text. In **inspect_pdf**, **fonts_without_to_unicode** lists fonts without an explicit map.

In **inspect_pdf**, **tagged** indicates that a structure tree is present. Under **pdf_details.headings**, **by_level** counts H1 through H6 across the whole file. **level_jumps** counts times the structure skips a level. **first_jump** locates the first such heading. If **headings** is null, the structure is unavailable or unreadable. Check the reading order with a screen reader before sharing.

## Export one page as an image

Click **Export PDF** to save the full document as a PDF. The arrow on the same button offers PDF/A-2b, PDF/X-4 and image formats. These choices are also in **File**.

Choose **PNG** for lettering and graphics, **JPEG** for photos or **WebP** for a lossless web image. Check the page number and preview. Enter the pixel width or use a ppi preset to calculate it from the paper width. Height follows the page proportions. On Windows, the preview and these three formats use the same white paper behind translucent page edges. **Max** uses up to 16 megapixels and 8192 pixels per side.

**SVG** keeps shapes, strokes, gradients and text scalable. Pictures are embedded as PNG. The viewer supplies fonts, so a different font can change the appearance. Choose PDF for print or PNG for a fixed page image. Only **Save & Insert** returns a cover to the requesting app.

## Save and export

Save a .layout file to keep editing. Use Save As to make a copy. If a file moved, click **File unavailable…** to locate the unchanged original.

**Auto Save** is on by default. It updates a saved file after about 1.5 seconds without edits. Click **Auto Save** in the status bar or change it in Settings. **Auto Save paused** means your preference is on and the document still needs a manual save. A dot next to the filename marks unsaved edits. Hover over **Could not save** for details. New and recovered documents need a successful manual save first. Finish incomplete properties and fix layout errors before replacing a saved file.

When closing or replacing a design with unsaved edits, choose **Save**, **Cancel** or **Discard**. Closing during the Auto Save delay also asks for a decision. Turning Auto Save off cancels any pending automatic write. **Unsaved changes** stays visible until the file is updated.

Recovery works with Auto Save on or off. Linje Layout protects the first edit in a locked local draft and updates it while you work. Drafts are plain text in JSON files in Linje Layout’s Recovery folder. If you see **Recovery · Retry**, save a copy in a writable folder and click the warning to retry immediately. After an interruption, choose Recover to open an unsaved copy, Later to keep the draft or Discard to remove it. Your last few edits may be missing.

Click the error count or press Command-4 to open **Document Errors**. Select an error to visit its source line. Use **Copy** for one error, **Copy All** for the list or **Save Report…** for a separate text file.

Fixed heights stay fixed. Allow automatic height or make room for any overflowing text. Resolve all errors before choosing Export PDF.

## Compare versions

Click **File changed on disk…** and page through the differences between the open document and the file on disk. **Save a Copy…** keeps both versions. **Reload** discards unsaved edits. **Overwrite** replaces the saved file. **Cancel** leaves the document open.

## Review a saved copy with Codex

For a new design, ask “Use Linje Layout via MCP to write and lay out an invitation. Deliver the editable .layout file and a PDF.” Codex writes the text and arranges it in Linje Layout boxes. Reuse named styles and shared values. Check text fit with measure_text and get_layout, preview the design and export from the saved revision.

With Linje Layout’s local MCP server connected, Codex can start from a template or work on a saved file. Save the tour as Studio.layout in your Codex working folder. For edits to the saved copy, close it first. To review a change in the open editor, use the sharing option below.

Try asking “Use Linje Layout to zoom in on the sun in Studio.layout and tell me how wide its box is. Change the invitation title from Dawn walk to Sunrise on the ridge. Show me how the page changes without saving.”

Compare the position of the date before and after the title wraps. To keep the result, ask Codex to apply the change and export a PDF. Reopen Studio.layout to continue editing.

## Review an edit in the open window

Open a saved file in the MCP server’s working folder. In Settings, enable **Share open text and selection via MCP**, then close Settings. This shares the current editor text, including unsaved changes, with local clients that have access to the file. Ask your MCP client to read the open text and suggest one replacement. Review the original and proposed wording. Dismiss the suggestion or apply it as one undoable edit. Your usual save settings apply. If the text changes in the meantime, request a fresh suggestion. Turn off sharing or close the document to disconnect.

Use read_open_document for the current text and selection. Use propose_open_edit with its live_revision, find and replace. Saved-file tools operate on the disk copy. Use inspect_layout for measured page positions and preview for a visual check.

For reusable copies, put {{project.title}}, {{document.revision}} or {{tall.Total}} in a text template. Export the matching fields from Binder or Linje Solve. Use fill_template to review the result and save a separate document. Retain the template to refresh it later.

## Check a saved PDF with Codex

Use inspect_pdf with the saved path and a page number starting at 1. It returns the page count, paper size in points, available text and the file checksum (sha256). Use pdf_revision for revision checks and replacements. preview_pdf renders the actual saved page. Windows reads tagged ActualText, which can be absent on imported pages. Check the page image before concluding that a page is empty. Windows uses a separate CPU renderer for MCP previews. For complex imported pages, also check fonts and transparency in the recipient’s PDF reader.

## Version and licenses

Open **About Linje Layout** to see the version, **License** and **Third-Party Licenses**. For Rust, select **Rust standard library** in the list and choose **Open Rust Notices…**.
