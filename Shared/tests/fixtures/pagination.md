<!-- linje:document
{"contents":true,"contents_own_page":true,"document_style":"signature","footer":{"center":"","left":"{date}","right":"{page}","show_on_contents":false,"show_on_title_page":false},"header":{"center":"","left":"","right":"","show_on_contents":false,"show_on_title_page":false},"numbered_headings":true,"title_page":{"details":"Edition: December 2026  \nSubject: Design, technology and human experience","enabled":true,"subtitle":"On clarity, craftsmanship and the quiet value of thoughtful design","title":"The Art of Simplicity"}}
-->

## Introduction

We live in a world that rarely rewards restraint. Products become more complicated, interfaces accumulate features, and everyday decisions demand an increasing amount of attention.

Yet the most memorable experiences are often the simplest. A beautifully printed book, a well-designed chair or a carefully crafted piece of software can communicate quality without drawing attention to the individual decisions behind it.

**Simplicity is not the absence of complexity.** It is the result of understanding complexity well enough to make it disappear.

> Perfection is achieved not when there is nothing more to add, but when there is nothing left to take away.

The purpose of this document is to explore how thoughtful design can improve the relationship between people, information and technology.

## Principles of thoughtful design

Good design is rarely accidental. It emerges from a series of deliberate decisions, each contributing to a coherent whole.

### Fundamental principles

1. **Clarity** — Make the important things immediately understandable.
2. **Consistency** — Establish patterns and respect them.
3. **Restraint** — Remove what does not contribute to the experience.
4. **Precision** — Pay attention to the smallest details.
5. **Purpose** — Let every element justify its existence.

### The layers of design

- Visual design
  - Typography
  - Colour
  - Composition
    - Alignment
    - Proportion
    - Negative space
- Functional design
  - Accessibility
  - Performance
  - Reliability
- Emotional design
  - Trust
  - Confidence
  - Satisfaction

#### Typography

Typography gives written language a visual voice. The relationship between letterforms, spacing and proportion influences how information is perceived.

##### Rhythm and proportion

A consistent vertical rhythm creates a sense of order without requiring visible boundaries between every element.

###### The smallest details

Kerning, ligatures, punctuation and optical alignment are subtle qualities that contribute to the overall impression.

> [!NOTE]
> Good typography is often noticed through its absence of problems rather than the presence of decoration.

## A considered approach

The following table compares three approaches to product design.

| Principle | Minimal | Balanced | Feature-rich |
| :--- | :---: | :---: | :---: |
| Learning curve | Low | Moderate | High |
| Flexibility | Limited | Considered | Extensive |
| Visual complexity | Low | Moderate | High |
| Decision effort | Low | Moderate | High |
| Consistency | High | High | Variable |
| Maintenance | Simple | Manageable | Complex |

Neither approach is universally correct. The appropriate balance depends on the purpose of the product and the needs of its audience.

### Essential terminology

Affordance
: A property that suggests how an object or interface can be used.

Hierarchy
: The organisation of information according to its relative importance.

Consistency
: The application of coherent principles throughout a system.

Cognitive load
: The mental effort required to understand or perform a task.

### A practical checklist

- [x] Establish a clear purpose
- [x] Identify essential requirements
- [x] Define visual principles
- [ ] Remove unnecessary complexity
  - [x] Review existing features
  - [ ] Simplify interactions
  - [ ] Refine default behaviour
- [ ] Evaluate the finished experience

> [!TIP]
> Before introducing another setting, consider whether the system could make a sensible decision automatically.

## Measuring quality

Although quality is partly subjective, certain aspects of a product can be measured objectively.

### Performance indicators

The following figures represent fictional measurements from a design improvement project.

| Month | Tasks | Avg. time | Errors | Satisfaction |
| :--- | ---: | ---: | ---: | ---: |
| January | 1,240 | 8.4 min | 42 | 72% |
| February | 1,380 | 7.2 min | 35 | 78% |
| March | 1,560 | 6.1 min | 24 | 84% |
| April | 1,720 | 5.4 min | 18 | 89% |
| May | 1,890 | 4.8 min | 12 | 93% |
| June | 2,100 | 4.2 min | 8 | 96% |

### Mathematical relationships

Efficiency can be expressed as the relationship between useful output and invested resources:

$$
\eta = \frac{O}{I} \times 100
$$

The arithmetic mean of a set of observations is:

$$
\bar{x} = \frac{1}{n}\sum_{i=1}^{n}x_i
$$

The relationship between the sides of a right-angled triangle is given by $a^2 + b^2 = c^2$.

The quadratic formula provides another example of mathematical notation:

$$
x = \frac{-b \pm \sqrt{b^2 - 4ac}}{2a}
$$

A simple transformation matrix:

$$
A = \begin{bmatrix}
1 & 0 & 2 \\
0 & 1 & 3 \\
0 & 0 & 1
\end{bmatrix}
$$

The area beneath a continuous function may be calculated using integration:

$$
\int_0^1 x^2 dx = \frac{1}{3}
$$

These expressions demonstrate how complex relationships can be communicated through compact, structured notation.

## Designing a system

A reliable system separates responsibilities into clearly defined components.

### Decision process

```mermaid
flowchart TD
    A[Identify a need] --> B[Evaluate the problem]
    B --> C{Is a change necessary?}
    C -->|Yes| D[Design a solution]
    C -->|No| E[Preserve existing behaviour]
    D --> F[Evaluate the result]
    F --> G[Complete]
    E --> G
```

### Information exchange

```mermaid
sequenceDiagram
    participant U as User
    participant E as Editor
    participant R as Renderer
    participant D as Document

    U->>E: Write content
    E->>R: Update structure
    R->>R: Calculate layout
    R-->>E: Display preview
    U->>E: Export
    E->>D: Generate PDF
    D-->>U: Finished document
```

### Project schedule

```mermaid
gantt
    title Development schedule
    dateFormat YYYY-MM-DD

    section Research
    Discovery :a1, 2026-01-01, 7d
    Requirements :a2, after a1, 7d

    section Design
    Concepts :b1, after a2, 14d
    Refinement :b2, after b1, 7d

    section Delivery
    Implementation :c1, after b2, 14d
    Review :c2, after c1, 7d
```

### Allocation of resources

```mermaid
pie showData title Project resources
    "Development" : 40
    "Design" : 25
    "Research" : 15
    "Documentation" : 12
    "Administration" : 8
```

> [!IMPORTANT]
> A diagram should clarify a relationship. Visual sophistication is secondary to accuracy and comprehension.

## Implementation and craftsmanship

Software craftsmanship requires the same attention to detail as any other design discipline.

A small, well-defined function is often preferable to a large and unnecessarily flexible abstraction.

### Rust

```rust
#[derive(Debug)]
struct Document {
    title: String,
    content: String,
}

impl Document {
    fn new(title: &str, content: &str) -> Self {
        Self {
            title: title.to_owned(),
            content: content.to_owned(),
        }
    }

    fn word_count(&self) -> usize {
        self.content.split_whitespace().count()
    }
}

fn main() {
    let document = Document::new(
        "The Art of Simplicity",
        "Less, but better.",
    );

    println!("Title: {}", document.title);
    println!("Words: {}", document.word_count());
}
```

The `Document` structure separates the title from the content. The `word_count()` method provides a simple and predictable operation.

### Configuration

```json
{
    "document": {
        "style": "signature",
        "paper": "A4",
        "orientation": "portrait",
        "pageNumbers": true,
        "tableOfContents": false
    }
}
```

Configuration should describe meaningful choices rather than expose every internal implementation detail.

### Long lines and indentation

```javascript
const document = createDocument({ title: "The Art of Simplicity", author: "Alexander Morgan", style: "signature", includePageNumbers: true, preserveOriginalContent: true });
```

```
Document
    Content
        Paragraph
        Heading
        Table
    Presentation
        Typography
        Pagination
    Output
        PDF
```

> [!WARNING]
> Unnecessary abstraction can make a simple system more difficult to understand, maintain and improve.

## Visual communication

Images, illustrations and diagrams should contribute to the meaning of a document rather than merely occupy space.

### Image composition

![A study in proportion and negative space](https://placehold.co/1200x600/E8E4DC/393631.png?text=Form+and+Proportion)

A restrained visual composition allows the reader to concentrate on the relationship between form, space and content.

### A restrained colour palette

| Colour | Value | Application |
| :--- | :--- | :--- |
| Ink | `#242424` | Primary text |
| Graphite | `#565656` | Secondary text |
| Stone | `#A39B8E` | Subtle accents |
| Linen | `#E8E4DC` | Supporting surfaces |
| Paper | `#FFFFFF` | Document background |

Colour should establish hierarchy and communicate meaning. It should not compensate for weak typography or poor composition.

### Project overview

| ID | Project | Description | Owner | Start | End | Priority | Progress | Budget | Status |
| --- | --- | --- | --- | --- | --- | --- | ---: | ---: | --- |
| 001 | Atlas | Document architecture | Anna | Jan 01 | Mar 15 | High | 85% | 25,000 | Active |
| 002 | Forma | Visual identity and typography | James | Feb 01 | Apr 30 | High | 60% | 18,000 | Active |
| 003 | Nova | Resource management | Sarah | Mar 01 | May 15 | Medium | 35% | 12,500 | Planned |
| 004 | Echo | Accessibility improvements | Daniel | Apr 01 | Jun 30 | Medium | 100% | 8,000 | Complete |

## Language and expression

Written communication depends on more than words alone. Emphasis, punctuation and structure influence how a message is understood.

### Text formatting

This is **bold text**, this is *italic text*, and this is ***bold and italic text***.

A ~~complicated solution~~ simple solution is often preferable.

Nested formatting can combine **strong emphasis with *subtle emphasis***, or *italic text containing **bold text***.

Technical terms such as `DocumentStyle` may appear within ordinary paragraphs.

This is a [**formatted hyperlink**](https://www.markdownguide.org/).

### HTML typography

The following examples use supported inline HTML elements:

- <u>Underlined text</u>
- <mark>Highlighted text</mark>
- Water: H<sub>2</sub>O
- Energy: E = mc<sup>2</sup>
- Save the document using <kbd>⌘</kbd> + <kbd>S</kbd>

<details>
<summary>Additional considerations</summary>

A carefully designed system should preserve the meaning of information even when its presentation changes.

- Preserve the original content.
- Respect the document structure.
- Maintain visual consistency.

</details>

### International typography

| Language | Expression |
| --- | --- |
| English | Less, but better. |
| Norwegian | Mindre, men bedre. |
| German | Weniger, aber besser. |
| French | Moins, mais mieux. |
| Spanish | Menos, pero mejor. |
| Japanese | 少ないほど良い |
| Chinese | 少即是多 |
| Korean | 단순함의 아름다움 |
| Arabic | الأقل هو الأفضل |
| Greek | Η ομορφιά της απλότητας |

Special characters:

Æ Ø Å æ ø å — é è ê ü ß ñ ç

© ® ™ § ¶ † ‡ • … — – ± × ÷ ≠ ≤ ≥ ∞

← ↑ → ↓ ↔ ⇒ ⇐ ⇔

€ $ £ ¥ ₿

Emojis and symbols:

✦ ✧ ✓ ✕ ☑ ☐ ★ ☆

🌿 📖 💻 ✏️ 🌍 ☀️ 🇳🇴

### Line breaks and escaped characters

The first line ends here.  
The second line begins here.  
The third line completes the sequence.

This is a separate paragraph.

These characters should remain literal:

\*asterisks\*, \#heading, \[brackets\] and \`backticks\`.

## References and further reading

The separation of content and presentation has a long history in publishing and information design.[^1]

Markdown provides a practical way to express document structure without requiring direct control over its visual presentation.[^2]

Thoughtful typography also depends on the relationship between readability, context and the intended audience.[^3]

Useful resources include:

- [Markdown Guide](https://www.markdownguide.org/)
- [CommonMark](https://commonmark.org/)
- [Mermaid documentation](https://mermaid.js.org/)
- [The Rust Programming Language][rust]

An automatic link: <https://example.com>

Contact: <editor@example.com>

Return to the [introduction](#1-introduction).

[rust]: https://www.rust-lang.org/ "The Rust Programming Language"

[^1]: The distinction between document content and presentation is a foundational principle of structured publishing.
[^2]: Markdown was introduced by John Gruber in 2004, with contributions from Aaron Swartz.
[^3]: Typographic decisions should support the purpose of a document rather than follow purely decorative preferences.

## The value of restraint

There is a particular satisfaction in using an object that has been designed with care. Its proportions feel natural, its operation is predictable, and its purpose is immediately understood. Nothing appears excessive, yet nothing essential is missing.

The same qualities can exist in a document. A well-considered page does not demand attention through elaborate decoration. Instead, it creates an environment in which the reader can concentrate on the ideas being communicated. The typography establishes a quiet rhythm, the margins provide room for thought, and the hierarchy guides the eye without interruption.

Achieving this apparent simplicity requires considerable effort. Every decision influences the whole. A small adjustment to line spacing can change the character of a paragraph. A subtle difference in weight can transform the relationship between a heading and its surrounding text. Even the thickness of a horizontal rule can influence the perceived quality of a page.

These details are rarely noticed individually. Their value emerges through their combination.

> Simplicity is not achieved by doing less work. It is achieved by doing the right work, so that others do not have to.

> > The finest details are often the ones that go unnoticed.

## Final considerations

Before considering a design complete, ask whether every element contributes to its intended purpose.

> [!CAUTION]
> Do not confuse the absence of features with simplicity. A simple product must still fulfil its purpose exceptionally well.

### A final review

- [x] Clear purpose
- [x] Consistent typography
- [x] Meaningful structure
- [x] Considered proportions
- [x] Accessible information
- [x] Restrained visual expression
- [ ] Continued refinement

---

<!-- linje:pagebreak -->

## Conclusion

The most enduring designs share a common quality: they make difficult things feel effortless.

They do not require their users to understand the complexity behind them. Instead, they embody the knowledge, experience and judgement of the people who created them.

A thoughtfully designed document should offer the same experience. The reader encounters the content, not the machinery responsible for its presentation.

**Clarity is the objective. Simplicity is the method. Quality is the result.**

*Less, but better.*

---

End of document.
