//! Map parsed Markdown lists to Word numbering instances. Child paragraphs
//! share the parent's instance while their level has a compatible format.
use super::{W, content::run};
use ark_desktop::markdown::Block;

const LEVELS: usize = 9;
const STEP: u32 = 360;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Marker {
    Bullet,
    Decimal(u64),
}

impl Marker {
    fn from_block(block: &Block) -> Option<Self> {
        match block.marker.as_deref()? {
            "•" | "◦" | "▪" => Some(Self::Bullet),
            label => label.strip_suffix('.')?.parse().ok().map(Self::Decimal),
        }
    }
}

#[derive(Clone, Copy)]
struct Active {
    list: isize,
    instance: usize,
}

#[derive(Default)]
pub(super) struct Numbering {
    active: [Option<Active>; LEVELS],
    definitions: Vec<Vec<Marker>>,
}

impl Numbering {
    /// A continuation has indentation but no marker. It must not consume a
    /// number or separate subsequent items from their original list.
    pub fn item(&mut self, block: &Block) -> Option<usize> {
        self.active[block.indent.min(LEVELS)..].fill(None);
        let level = block.indent.checked_sub(1)?;
        let previous = *self.active.get(level)?;
        let list = block.list_id?;
        if block.task.is_some() {
            // A checkbox replaces the marker. Resume at the next explicit ordinal.
            self.active[level] = None;
            return None;
        }
        // Only the first ordinal matters. macOS may count later items from
        // one after deep nesting even when the list started at another number.
        let marker = Marker::from_block(block)?;
        let instance = if let Some(current) = previous
            && current.list == list
        {
            current.instance
        } else if previous.is_none()
            && let Some(parent) = level.checked_sub(1).and_then(|i| self.active[i])
            && self.definitions[parent.instance]
                .get(level)
                .is_none_or(|m| *m == Marker::Bullet && marker == Marker::Bullet)
        {
            // Pages continues a reused decimal level across sibling items.
            // Give each new ordered sublist its own counter, even at start 1.
            if self.definitions[parent.instance].len() == level {
                self.definitions[parent.instance].push(marker);
            }
            parent.instance
        } else {
            let mut levels = level
                .checked_sub(1)
                .and_then(|i| self.active[i])
                .map(|parent| self.definitions[parent.instance][..level].to_vec())
                .unwrap_or_else(|| vec![Marker::Bullet; level]);
            levels.push(marker);
            self.definitions.push(levels);
            self.definitions.len() - 1
        };
        self.active[level] = Some(Active { list, instance });
        Some(instance + 1)
    }

    pub fn xml(&self) -> Option<String> {
        if self.definitions.is_empty() {
            return None;
        }
        let mut out = format!(r#"<w:numbering xmlns:w="{W}">"#);
        let mut instances = String::new();
        for (index, levels) in self.definitions.iter().enumerate() {
            let id = index + 1;
            out.push_str(&format!(r#"<w:abstractNum w:abstractNumId="{index}"><w:multiLevelType w:val="hybridMultilevel"/>"#));
            instances.push_str(&format!(
                r#"<w:num w:numId="{id}"><w:abstractNumId w:val="{index}"/>"#
            ));
            for (level, marker) in levels.iter().enumerate() {
                let left = (level as u32 + 1) * STEP;
                let (start, format, text) = match marker {
                    Marker::Bullet => (
                        1,
                        "bullet",
                        match level {
                            0 => "•",
                            1 => "◦",
                            _ => "▪",
                        }
                        .into(),
                    ),
                    Marker::Decimal(n) => (*n, "decimal", format!("%{}.", level + 1)),
                };
                out.push_str(&format!(r#"<w:lvl w:ilvl="{level}"><w:start w:val="{start}"/><w:numFmt w:val="{format}"/>
<w:suff w:val="tab"/><w:lvlText w:val="{text}"/><w:lvlJc w:val="left"/>
<w:pPr><w:tabs><w:tab w:val="num" w:pos="{left}"/></w:tabs><w:ind w:left="{left}" w:hanging="{STEP}"/></w:pPr></w:lvl>"#));
            }
            out.push_str("</w:abstractNum>");
            instances.push_str("</w:num>");
        }
        out.push_str(&instances);
        out.push_str("</w:numbering>");
        Some(out)
    }
}

pub(super) fn properties(out: &mut String, block: &Block, instance: Option<usize>) -> u32 {
    if let Some(id) = instance {
        let level = block.indent - 1;
        out.push_str(&format!(
            r#"<w:numPr><w:ilvl w:val="{level}"/><w:numId w:val="{id}"/></w:numPr>"#
        ));
    }
    let indent = (block.indent + block.quote_depth).min(12) as u32 * STEP;
    if (instance.is_some() && block.quote_depth > 0) || block.task.is_some() {
        let tab = if block.task.is_some() { "left" } else { "num" };
        out.push_str(&format!(r#"<w:tabs><w:tab w:val="{tab}" w:pos="{indent}"/></w:tabs><w:ind w:left="{indent}" w:hanging="{STEP}"/>"#));
    } else if indent > 0 && instance.is_none() {
        out.push_str(&format!(r#"<w:ind w:left="{indent}"/>"#));
    }
    indent
}

pub(super) fn marker(out: &mut String, block: &Block, instance: Option<usize>, id: usize) {
    if instance.is_some() {
        return;
    }
    let Some((_, checked)) = block.task else {
        // Keep literal markers beyond Word's nine numbering levels.
        if let Some(label) = &block.marker {
            run(out, &format!("{label} "), "");
        }
        return;
    };
    // The fallback run keeps the state visible in readers without Word 2010 controls.
    let symbol = if checked { '☑' } else { '☐' };
    let state = u8::from(checked);
    out.push_str(&format!(r#"<w:sdt xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006" xmlns:w14="http://schemas.microsoft.com/office/word/2010/wordml" mc:Ignorable="w14"><w:sdtPr><w:id w:val="{id}"/>
<w14:checkbox><w14:checked w14:val="{state}"/><w14:checkedState w14:val="2611" w14:font="Segoe UI Symbol"/><w14:uncheckedState w14:val="2610" w14:font="Segoe UI Symbol"/></w14:checkbox>
</w:sdtPr><w:sdtContent><w:r><w:t>{symbol}</w:t></w:r></w:sdtContent></w:sdt>"#));
    run(out, "\t", "");
}
