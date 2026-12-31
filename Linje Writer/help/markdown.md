# Markdown Cheat Sheet

Copy an example into Linje Writer and choose **Split** to see the result on the page.

## Headings and paragraphs

Leave a blank line between paragraphs. Use heading levels to organize the document and build a table of contents.

```text
# Title
## Section
### Subsection
```

Turn on **Number headings** under **Layout & Export → Document Style**. End a heading with `{-}` to skip only that heading in the numbering. Its subheadings still count. Use `{-toc}` to exclude one heading from contents lists. Combine them in either order, as in `# Preface {-toc} {-}`. The heading remains in **Navigator** and PDF bookmarks.

```text
# Preface {-}
# Introduction
## Background
# Notes {-toc}
# References {-}

[Go to references](#references)
```

## Emphasis

```text
**bold**   *italic*   ~~strikethrough~~   `inline code`
<u>underlined</u>   <mark>highlighted</mark>
```

## Lists and tasks

```text
- Bullet
  - Nested bullet

1. First item
2. Second item

- [ ] To do
- [x] Done
```

## Quotes, callouts and dividers

```text
> A quote

> [!TIP]
> A helpful tip

---
```

Use `[!NOTE]`, `[!TIP]`, `[!IMPORTANT]`, `[!WARNING]` or `[!CAUTION]` on a separate quote line. **Layout & Export → Advanced Settings → Document language** controls the title in Preview and PDF. The document style sets the corner radius.

## Links and images

```text
[Link text](https://example.com)
[Results in this document](#results)
[Sampling in another Binder chapter](Methods.md#sampling)
![A ferry approaching the pier {width=240}](images/photo.png)

*Figure 1. First arrival at dawn.*

![](images/divider.png)
```

Use a heading such as `## Results` as a link target. In a Binder book include the destination chapter. Use a relative path for a picture and keep it with the Markdown file. The description in brackets supplies alternative text. Without a separate caption, Linje Writer also displays it below the image. Empty brackets mark decoration. **Images** stores the maximum width in points and a caption in quotes, as in `![Ferry {width=240}](images/photo.png "Figure 1. Arrival")`.

## Tables

```text
| Name | Score |
| --- | ---: |
| Ada | 10 |
```

Use `:---` for left, `:---:` for centre and `---:` for right. Escape a pipe as `\|`. Place the caret in a table and click the highlighted table icon with the pencil to edit it.

### Table calculations

```text
| Description | Quantity | Unit | Price | Total |
| --- | ---: | :---: | ---: | ---: |
| Labour | 2 | hrs | 500 | =B1*D1 |
| Materials | 3 | pcs | 320 | =B2*D2 |
| **Total** | | | | =SUM(E1:E2) |
```

Preview shows 1000, 960 and 1960. Each table starts at A1 below the headings. Select amounts and click Σ for a sum. Use `\=text` or inline code for a literal leading equals sign.

- Arithmetic uses `+`, `-`, `*`, `/`, parentheses and percentages, as in `=E1*(1+25%)`.
- Try `=AVERAGE(E1:E2)`, `=MIN(E1:E2)`, `=MAX(E1:E2)` and `=ROUND(E1/3,2)`.
- `SUM`, `AVERAGE`, `MIN` and `MAX` skip blank cells and include zeros. For a completely blank range, `SUM` returns zero and the others show `#EMPTY!`.
- Use `1 250,50 kr` or `25%` in cells. Use decimal points inside formulas. Select an error in Table Editor to see its meaning.

## Code blocks

````text
```text
Code goes here
```
````

## Footnotes, endnotes and definitions

```text
A fact.[^source] A longer explanation.[^detail]

[^source]: The source.
[^detail]: Additional **background**.

Term
: Definition
```

**Notes** creates short names such as `[^n1]`. Edit the note text after the colon. To rename a note, place the caret in its reference or definition and click the pencil on **Notes**. Enter **Note name** without brackets and choose **Update**. Writer keeps all references and the position together.

To show `[^n1]` as literal text, type `\[^n1]` or put it in code. Renaming the note leaves these examples unchanged. With two backslashes, `\\[^n1]` prints one backslash followed by an active reference.

To mix note types, place the caret in `[^detail]`, click **Notes** and choose **Position → Document end**, then **Update**.

With continuous numbering and page-bottom footnotes as the default, the example now shows **1** and **i**. Move either reference to see the preview update. A heading such as `# Results` starts a new chapter for chapter notes.

## Formulas and diagrams

Choose **Math → Fraction**, type `x+2`, press Tab and type `3`. Check the preview and choose **Insert Formula**. Writer adds the dollar signs. Use **Source** to edit the expression directly. To change the placement of an existing formula, reopen it, choose **Inline** or **Own line** and click **Update Formula**.

Choose **Diagrams → Pie chart** and enter categories and values. **Visual** updates the preview as you type. **Source** shows the Mermaid text without code fences. To reopen a formula or diagram, place the caret inside it and click the tool with the pencil.

```text
$x^2$

$$ \frac{1}{2} $$

$$ \dfrac{\alpha+2}{\sqrt[3]{9}} $$

$$ \left(\frac{a+b}{c+d}\right)^2 $$

$$ \lim_{x\to 0}\frac{\sin x}{x}=1 $$

$$
\bar{x} = \frac{1}{n}\sum_{i=1}^{n}x_i
$$
```

````text
```mermaid
flowchart TD
A([Start]) --> B([Finish])
```
````

## Title pages and contents

Give each title or list its own line. Click the line, then the pencil on **Title page** or **Contents**. Use page breaks around a list to give it its own page. Repeat a title number to reuse a page. Plain Markdown includes two heading levels by default. Use `<!-- linje:contents 6 -->` for all six.

```text
<!-- linje:title 1 -->

<!-- linje:contents -->

<!-- linje:title 2 -->

<!-- linje:contents local -->
```

## Letter spacing

Place the comment immediately above one paragraph or heading, with at most one blank line between them. It replaces the document value for that block. Use −2% to 3% for paragraphs or −5% to 12% for headings, in steps of 0.1%. Remove the comment to inherit the document value.

```text
<!-- linje:tracking -0.5% -->

This paragraph uses slightly tighter spacing.
```

## Page breaks

For chapters, write `# Chapter title` and use **Advanced Settings → Pagination → Page break before Heading 1**. Writer saves `layout.heading1_break` as `prefer` or `always` in the document settings. **Automatic** needs no setting.

Insert a page break in Preview, PDF and print.

```text
<!-- linje:pagebreak -->
```

## More inline formatting

```text
<sub>subscript</sub>   <sup>superscript</sup>   <kbd>⌘P</kbd>
[Link with a title](https://example.com "Example")
[Jump to a heading](#section)
```

## More Mermaid examples

Flowchart directions include `TD`, `TB`, `BT`, `LR` and `RL`. Use `A([Start])` for a terminal, `B[Step]` for a rectangle, `C(Rounded)` for rounded corners, `D{Ready?}` for a decision and `E((1))` for a circle. Use `-->` for an arrow, `==>` for a thick arrow, `-.->` for a dashed arrow and `---` for a line. A flowchart can also start with `graph`.

Linje stores the routing choice in a Mermaid comment on the line after `flowchart` or `graph`. Use `%% linje:routing rounded` for rounded corners or `%% linje:routing curved` for curves. Omit the comment for right angles.

A return arrow can send a step back for another check. Start with the main path, put each branch label between vertical bars and add the return arrow last. For a loop with no separate starting point, the first declared step sets the starting point.

````text
```mermaid
flowchart TD
%% linje:routing rounded
A([Start]) --> B{Checked?}
B ==>|Yes| C([Done])
B -->|No| D[Check again]
D --> B
```
````

In a sequence diagram, `actor` draws a stick figure with the name below it. `participant` puts the name inside a box. Use `as` to give a short identifier a display name. Add `autonumber` to number messages.

````text
```mermaid
sequenceDiagram
actor R as Reader
participant W as Linje Writer
R->>W: Open a document
```
````

Pie charts accept positive values and optional `showData` to include original values in the legend. Put `title` on the opening line or on a separate line.

````text
```mermaid
pie showData title Time spent
"Writing": 8
"Editing": 2
```
````

### Line and bar charts

Choose **Diagrams → Line & bar chart** for a grid, or use `xychart` or `xychart-beta` in the source. The document style sets series colors and markers. The Y-axis title sits beside the value scale. Add `horizontal` after the diagram type for horizontal bars. Use up to six series of 1–64 numbers each. Every series must match the category count. Use decimal points in Mermaid. Series names are optional and appear in the legend.

````text
```mermaid
xychart
    title "Monthly sales"
    x-axis "Month" ["Jan", "Feb", "Mar"]
    y-axis "Units" 0 --> 60
    bar "Sales" [35, 58, 42]
    line "Target" [40, 45, 50]
```
````

Omit the Y-axis limits for automatic scaling. A numeric X range such as `x-axis 0 --> 12` places the points at equal intervals. Edit numeric X ranges in **Source**. Use **Create chart from table…** to link a chart to the table directly above it.

For the example above, use a table with headings `Month`, `Sales` and `Target`. Put `%% linje:table A B,C *` on its own line after `xychart`. A supplies categories, B and C supply the series in order, and `*` includes all data rows. Use `2:3` for rows 2 and 3 only, or `-` instead of A for row numbers. Keep the axis and series names consistent with the column headings. Leave the ordinary Mermaid arrays in place for other readers. **Fixed copy** removes the link.

### Gantt charts

- Set `dateFormat` to `YYYY-MM-DD` (the default), `DD-MM-YYYY` or `DD.MM.YYYY`. Use that format for all task dates.
- Set `axisFormat` separately to control the date labels. For example, `%d.%m.%Y` gives `01.12.2026` and `%b %d` gives `Dec 01`. Supported tokens are `%d`, `%e`, `%m`, `%b`, `%B`, `%y`, `%Y` and `%%`. Linje Writer shows the year by default when the chart crosses a year boundary.
- Give a task an end date or a duration in whole calendar days (`3d`) or weeks (`2w`). A task with only a duration starts when the preceding task ends. Use `after` and one or more earlier task IDs to start after the latest of those tasks ends.
- Put status tags before the task ID or dates. Use `done`, `active` and `crit` for status colors, and `milestone` with `0d` for a single date.

````text
```mermaid
gantt
dateFormat DD.MM.YYYY
axisFormat %d %b
section Draft
Write   :done, draft, 01.12.2026, 3d
Review  :active, review, after draft, 1w
Publish :crit, milestone, after review, 0d
```
````

Linje Writer reports invalid or unsupported Gantt syntax in the bottom status bar. Click the message to jump to the source line.

Use one small diagram per block. Mermaid plug-ins, directives, interactive links and other diagram families are outside the supported syntax.
