# Linje Layout syntax

Select a line or a whole example, copy it with Command-C and paste it into the editor with Command-V. On macOS you can also search this window with the Find command.

## Text box

Indent properties by two spaces. Leave one blank line before the text. End Box lets plain Markdown resume with document defaults. A new Box or a group boundary also closes a box.

```folio
Box
  fill: mint
  pad: 5

## A short note
Write **bold** or *italic* text.

End Box
```

## Page and defaults

Use Defaults once at the top. Only Defaults accepts paper, orientation and mode. Distances are in millimeters, type sizes are points and angles are degrees.

New designs already have Contemporary settings. Replace the existing Defaults section when trying the full example below, or change only the properties you need. A box can still override the document font or heading size.

```folio
Defaults
  paper: A4
  orientation: portrait
  mode: flow
  margin: 18
  space: 6
  gap: 5
  font: 11

# A fresh page
```

Paper sizes include A0, A1, A2, A3, A4, A5, A6, B5, Letter, Legal and Tabloid. For custom paper, give width and height from 40 to 1000 mm. The longer side can be up to four times the shorter one.

```folio
Defaults
  paper: 150, 210
  orientation: landscape
  mode: single

One wide page
```

A4 portrait and single are the starting settings. Flow adds pages for long stories. Margin sets the outer inset. Space separates stacked groups. Gap separates columns or row members.

To let a story continue across pages, use automatic height and vertical placement. Keep a heading in the same story as the paragraph that follows it. Rows, Layers groups, images, shapes and fixed-height boxes stay together. Split a group if it exceeds a full page.

## Layers and opacity

Use Layers for intentional overlap. The first Box is at the back. Later boxes paint on top. End Layers returns to normal flow. Keep each group on one page. Rows and Layers cannot nest.

```folio
Layers
  Box
    fill: navy
    pad: 10

    **Open studio**

  Box
    anchor: middle right
    width: 30%
    offset: -4, 0
    opacity: 80%
    fill: gold
    align: center
    pad: 4

    **Friday**

End Layers
```

Anchor defaults to top left. Choose top left, top center, top right, middle left, center, middle right, bottom left, bottom center or bottom right. Offset is a signed pair in mm. Positive values move right and down. Set both on individual boxes in Layers.

Width defaults to the full group. Use mm or a percentage. Heights follow content unless fixed. A vertical offset can extend an automatic group. Keep boxes within the group width and any fixed height.

Opacity applies to the entire box including text and pictures. Use 0% through 100% in Defaults, Row, Layers, Style or Box. The default is 100%. For a translucent panel with solid text, put the text in a separate box above the panel.

## Rows and shares

Use a Row for independent stories. Indent each Box two spaces and its properties and content four. End Row closes the group. Omit widths for equal shares.

```folio
Row
  gap: 5
  pad: 4
  valign: middle

  Box
    weight: 2
    fill: mist

    Two shares

  Box
    fill: sand

    One share

End Row
```

**Row layout** writes the distribution on Row. **Wide left** with three boxes gives “widths: 2, 1, 1”. An individual width, weight or size replaces that box’s share. **Shared settings** writes appearance and text properties on Row or Layers. Named styles and local values still take priority.

Put widths on Row. Give one entry per box. Use a decimal point in lists. Fixed lengths and percentages reserve space after gaps. Weights divide the rest. Auto is one share.

```folio
Row
  widths: 35mm, 25%, 1.5, auto

  Box

    Fixed

  Box

    Quarter

  Box

    Larger

  Box

    Smaller

End Row
```

On a row member, width or weight replaces its list entry. Use weight only inside rows. A bare width is in mm. Percentages and the mm suffix work inside rows and layers.

```folio
Row
  Box
    width: 40%

    Left

  Box
    width: auto

    Right

End Row
```

## Columns

Use 1 to 6 columns for a single story. Put columns on Defaults or Box. Gap on a box controls its own columns.

```folio
Box
  columns: 2
  gap: 7

One story flows from the left column into the right. Add another paragraph to see the columns balance.
```

## Shared values

Define a value on an indented line in Defaults. Use its name as the entire value of a property. In Styles (Command-5), choose **+ New value** to create a definition and **Use** to set a property. Linje Layout adds the $ prefix. Click the value to edit or rename it across the document.

```folio
Defaults
  $brand: teal
  $inset: 6
  $title: 22
  gap: $inset

Style Note
  border: $brand
  pad: $inset
  h2: $title

Row
  Box Note
    ink: $brand

    ## Morning
    Meet at the pier.

  Box Note
    ink: navy

    ## Afternoon
    Walk the coast.

End Row
```

Changing $brand updates both borders and the first box’s text. The second box keeps its local navy ink. A named style groups several properties. A shared value can appear in different styles or in individual settings.

After $, start with an ASCII letter. Continue with letters, digits, hyphens or underscores. Names ignore case. Define each name once, in any order within Defaults. Give it a literal value on one line. Each use must be valid for its property.

Use shared values for any property allowed in Style, plus margin, space, gap, columns, width, height and line style. The usual rules for each header still apply. Keep image paths, page settings and measurement lists literal. Markdown, code and legacy one-line boxes stay unchanged.

## Named styles

Select a box and choose **+ New style** in Styles to reuse its local appearance settings. Choose **Apply** to use a style on another box.

Define styles before the first story or group. Start the name with a capital letter and use letters, digits or hyphens. Apply one style after Box. Settings apply in order from Defaults to Row or Layers to Style to Box.

```folio
Style Notice
  fill: navy
  ink: white
  pad: 5
  radius: 3

Box Notice
  align: center

Please arrive at noon.
```

Style accepts the typography, alignment, shape, color, opacity, padding and edge properties below. Set position, size, columns, images and page settings outside styles.

## Type and alignment

Use body and headings to choose a font. macOS uses installed fonts. Windows uses the printable font catalog. For example, Helvetica Neue maps to Arial and Baskerville to Georgia. Check line breaks on the destination computer. Type part of a name and press Tab to complete it. Names ignore case. Use headings: auto to follow body. A family uses available bold and italic styles. A face such as Avenir Next Demi Bold keeps that style throughout.

Helvetica and Times remain short names for Helvetica Neue and Times New Roman. Use Helvetica Regular for the separate Helvetica family. Other examples include Arial, Baskerville, Georgia, Menlo and Palatino. Restart Linje Layout after changing installed fonts.

```folio
Box
  body: Georgia
  headings: Baskerville
  font: 11
  h1: 28
  h2: 18.5
  h3: 13
  h4: auto
  h5: auto
  h6: auto
  align: center
  valign: middle

# Title
Body text
```

Use 5 to 120 points for font and h1 through h6. Auto on a heading scales it with the body. Leave out a setting to inherit it.

Align accepts left, center or right. Valign accepts top, middle or bottom.

## Color, corners and edges

```folio
Box
  fill: mist
  ink: navy
  pad: 6
  radius: 4
  border: teal
  border style: dashed
  border width: 0.5
  accent: gold
  accent side: left
  accent width: 3

A framed note
```

Colors include navy, black, white, charcoal, slate, mist, blue, teal, mint, sand, gold and coral. Use six hex digits such as 146A72 or #146A72. A project template may use {{project.accent}}, {{project.ink}}, {{project.muted}} and {{project.rule}} from Binder.

Open **Border & Accent** to edit the border and stripe together. Border style accepts solid, dashed or dotted. Accent side accepts left, right, top or bottom. Explicit widths reserve space. Auto paints behind the content. Use none to remove paint. Ink auto restores contrast.

```folio
Box
  fill: none
  ink: auto
  pad: auto
  radius: 0
  border: none
  border width: auto
  accent: none
  accent width: auto

Plain edges
```

## Shapes and labels

Choose rectangle, circle, ellipse, triangle, diamond, arrow or star. Positive rotation turns clockwise. Text rotation adds an angle to the label. Use upright to keep the label level or 0 to follow the shape.

```folio
Row
  Box
    shape: arrow
    rotation: -15
    text rotation: upright
    fill: teal

    Go

  Box
    shape: star
    fill: gold
    text rotation: 15

    Win

End Row
```

Text direction accepts horizontal or vertical. **Content → Text direction → Vertical** stacks upright letters and leaves both rotation settings unchanged. Automatic padding is 2 mm for shapes and rotated labels and 0 for ordinary rectangles.

```folio
Box
  text direction: vertical
  fill: sand
  pad: 4

Linje Layout
```

## Local images

Use one PNG, JPEG or WebP up to 32 MB per Box. Save the document first. Give a relative path to a file beside it or in a subfolder. Linje Layout rejects symbolic links, parent folders and URLs. Use contain for the whole image or cover to crop. Image height also accepts auto.

Set `image alt`, `image decorative`, `image height` and `fit` only in a Box that specifies an image file. Remove all image settings before turning a Box into a horizontal line.

```folio
Box
  image: photos/Pier.jpg
  image alt: Two fishing boats moored at the end of the pier
  image height: 42
  fit: cover
  align: center

The east pier
```

Use image alt for a one-line description in the document language. Use image decorative: yes only if the picture adds no information. Set one of these on the individual Box. Omit both to leave the choice open. Earlier releases may flag these properties as unknown.

```folio
Box
  image: photos/Texture.png
  image decorative: yes
  image height: 15
```

## Horizontal lines

Use an empty Box on its own or inside Layers. Line style accepts solid, dashed or dotted. Fill sets the color and height sets thickness in mm. Automatic height gives 0.5 mm. Automatic width spans the margins or the Layers group.

```folio
Box
  height: 0.5
  width: auto
  fill: black
  line style: solid
End Box
```

```folio
Box
  line style: dashed
  fill: teal
  size: auto, 1
End Box

Box
  line style: dotted
  fill: navy
  size: , 0.75
End Box
```

## Position and size

Automatic placement follows the preceding group. Set margin and space on Defaults, a Row, Layers or a standalone Box. Set at, x or y only on a Row, Layers or standalone Box. Measure from the top left.

```folio
Box
  at: 18, 24
  size: 90, 36

Fixed position and size
```

Size takes width, then height. Use auto in either or both positions, or leave one side empty. A blank component resets that dimension to auto even if Defaults specifies a fixed value. Inside a row, automatic width takes one share.

```folio
Box
  size: auto, 50
  fill: mist

Full width and 50 mm high

End Box

Box
  size: 80, auto

Fixed width and flexible height

End Box
```

Use size: , 50 or size: 80, for the shorter forms. Separate width and height fields change only the specified dimension. A fixed height reports overflow when text no longer fits.

```folio
Box
  x: 18
  y: 24
  width: 90
  height: auto

Flexible height
```

## Markdown

Use a blank line for a new paragraph. End a line with two spaces for a forced break. Indent a literal layout word by one space in prose. Use four extra spaces or a fence of three tildes or backticks for code.

```folio
# Heading 1
## Heading 2
### Heading 3
#### Heading 4
##### Heading 5
###### Heading 6

**Bold** and *italic* and ***both***
Use `inline code` in a sentence.

- First bullet
- Second bullet

1. First step
2. Second step

~~~
Box
  fill: navy
~~~
```

## Older documents

The one-line form still works for standalone boxes. Supply x, y, width and height followed by optional single-word property and value pairs.

```folio
Box at 18 24 size 90 36 fill mist pad 4
A fixed box
```

## Vector components

Define the artwork once in a Style. Each Box using the style is a separate instance. Move, resize, rotate or fade the group with normal Box properties. Use Layers for overlapping components. The shape and rounded corners clip the artwork. Text stays editable on top.

```folio
Style Ridge
  gradient: navy teal
  path: mint M 0 90 L 45 15 L 100 90 Z; gold M 0 90 C 30 80 60 20 100 90 L 100 100 L 0 100 Z

Box Ridge
  size: 150, 55
  repeat: 3, 1

Box Ridge
  size: 55, 55
  shape: circle
  rotation: 15
```

Gradient takes two colors from left to right. Path takes one or more filled figures separated by a semicolon. Each starts with a color. Use coordinates from 0 to 100 relative to the box, measured from the top left. M moves to a point, L draws a line and C draws a cubic Bézier curve through two control points to its end point. Z closes the figure. Repeat tiles the paths across columns and rows. Keep each count between 1 and 32.

## PDF metadata

Place these optional fields inside Defaults. Enter the actual text, without quotes. Use en or nb for the language. The title falls back to the document name and the language follows the interface when omitted.

```folio
Defaults
  pdf title: Winter in Tromsø
  pdf author: Liv Berg
  pdf organization: Nord
  pdf subject: Field notes
  pdf keywords: winter, snow
  pdf copyright: © 2026 Nord
  pdf number: FN-07
  pdf revision: 2
  pdf language: en

# Winter in Tromsø
```

Keep one value per line. A revision such as `pdf revision: R2` stays separate from the visible box text. Choose `pdf language: nb` for a Norwegian PDF even with English menus. Save the editable design separately from any exported copies.
