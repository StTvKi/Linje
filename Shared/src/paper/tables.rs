use super::{
    Block, BlockKind, Composer, Digits, Face, Ink, Line, Mark, Range, Span, Typesetter, line_height,
};
use ark_core::pagination::{Groups, Space};
use std::{borrow::Cow, collections::HashMap, rc::Rc};

impl super::Style {
    /// The header is row zero, including when repeated after a page break.
    pub fn table_inks(&self, index: usize) -> (Ink, Option<Ink>) {
        let header = index == 0;
        use crate::document_style::TableShading;
        let ink = match self.table.shading {
            TableShading::Alternating => Ink::Body,
            _ if header && self.accent_levels > 0 => Ink::Accent,
            _ => Ink::Body,
        };
        // Keep the original row parity across page breaks, split rows and column groups.
        let background = match self.table.shading {
            TableShading::Alternating if header => Some(Ink::TableHeader),
            TableShading::Alternating if index.is_multiple_of(2) => Some(Ink::TableBand),
            TableShading::Header if header => Some(Ink::Code),
            _ => None,
        };
        (ink, background)
    }
}

struct TableRow {
    columns: Vec<Vec<Line>>,
    heights: Vec<f64>,
    source: Option<usize>,
    vertical_padding: f64,
}

pub(super) struct TableMeasure {
    groups: Vec<Vec<usize>>,
    widths: Vec<f64>,
    padding: f64,
}

// A composition has one table size, digit style and language. Store only
// unwrapped widths. Wrapping, width caps and source positions remain local.
#[derive(Default)]
pub(super) struct TextWidths {
    entries: HashMap<TextKind, HashMap<String, f64>>,
    count: usize,
}

#[derive(Clone, Copy, Eq, Hash, PartialEq)]
enum TextKind {
    Word(Face),
    Cell { face: Face, code: bool },
}

impl TextWidths {
    fn cell(&mut self, cell: &[Span], face: Face, shape: impl FnOnce() -> f64) -> f64 {
        let [span] = cell else {
            return shape();
        };
        if !span.simple_text() {
            return shape();
        }
        let kind = TextKind::Cell {
            face: face.with_emphasis(span.bold, span.italic),
            code: span.code,
        };
        self.measure(kind, &span.text, shape)
    }

    fn measure(&mut self, kind: TextKind, text: &str, shape: impl FnOnce() -> f64) -> f64 {
        if text.len() > 128 {
            return shape();
        }
        let widths = self.entries.entry(kind).or_default();
        if let Some(&width) = widths.get(text) {
            return width;
        }
        let width = shape();
        if self.count < 4096 {
            widths.insert(text.to_owned(), width);
            self.count += 1;
        }
        width
    }
}

fn cell_text(cell: &[Span]) -> Cow<'_, str> {
    match cell {
        [span] => Cow::Borrowed(&span.text),
        _ => Cow::Owned(cell.iter().map(|span| span.text.as_str()).collect()),
    }
}

#[derive(Clone)]
struct Demands {
    minimums: Vec<f64>,
    preferred: Vec<f64>,
    protected: Vec<f64>,
}

impl Demands {
    fn new(count: usize) -> Self {
        Self {
            minimums: vec![0.; count],
            preferred: vec![0.; count],
            protected: vec![0.; count],
        }
    }

    fn include(&mut self, other: &Self) {
        for (current, incoming) in [
            (&mut self.minimums, &other.minimums),
            (&mut self.preferred, &other.preferred),
            (&mut self.protected, &other.protected),
        ] {
            for (a, &b) in current.iter_mut().zip(incoming) {
                *a = a.max(b);
            }
        }
    }
}

struct TableColumn {
    index: usize,
    left: f64,
    width: f64,
    alignment: usize,
}

impl TableRow {
    fn new(
        typesetter: &mut Typesetter,
        cells: &[Vec<Span>],
        layout: &[TableColumn],
        face: Face,
        style: crate::document_style::Table,
    ) -> Self {
        let columns: Vec<_> = layout
            .iter()
            .map(|column| {
                let spans = cells.get(column.index).map_or(&[][..], Vec::as_slice);
                typesetter.lines(spans, face, style.size, column.width)
            })
            .collect();
        let mut heights = vec![
            style.size * style.leading;
            columns.iter().map(Vec::len).max().unwrap_or(0).max(1)
        ];
        for column in &columns {
            for (height, line) in heights.iter_mut().zip(column) {
                *height = line_height(*height, line);
            }
        }
        let source = columns
            .iter()
            .flatten()
            .filter_map(|line| line.source)
            .min();
        Self {
            columns,
            heights,
            source,
            vertical_padding: style.y_pad,
        }
    }

    fn height(&self) -> f64 {
        self.heights.iter().sum::<f64>() + self.vertical_padding * 2.0
    }

    fn height_of(&self, lines: Range<usize>) -> f64 {
        self.heights[lines].iter().sum::<f64>() + 2.0 * self.vertical_padding
    }

    fn notes(&self, lines: Range<usize>) -> impl Iterator<Item = usize> {
        self.columns
            .iter()
            .flat_map(move |column| column.iter().skip(lines.start).take(lines.len()))
            .flat_map(|line| line.decorations.iter().filter_map(|mark| mark.footnote))
    }

    fn fitting_lines(&self, start: usize, available: f64) -> usize {
        let mut height = 2.0 * self.vertical_padding;
        start
            + self.heights[start..]
                .iter()
                .take_while(|&&line| {
                    height += line;
                    height <= available
                })
                .count()
    }
}

struct TableGroup {
    layout: Vec<TableColumn>,
    width: f64,
    rows: Vec<TableRow>,
    data_heights: Vec<f64>,
}

impl TableGroup {
    fn opening(&self, capacity: f64, groups: Groups) -> f64 {
        let header = &self.rows[0];
        let height = header.height();
        let Some(first) = self.rows.get(1) else {
            return height;
        };
        let keep = groups.keep_height(&self.data_heights, 0, capacity - height);
        if keep > 0.0 {
            return height + keep;
        }
        let lines = first.height_of(0..first.heights.len().min(2));
        if height + lines <= capacity {
            height + lines
        } else {
            header.height_of(0..header.heights.len().min(2))
        }
    }
}

pub(super) struct PreparedTable<'a> {
    blocks: &'a [Block],
    width: f64,
    groups: Vec<TableGroup>,
    height: f64,
    notes: Vec<usize>,
}

// The slice pointer includes the row count. Its source stays alive through
// the reference in PreparedTable for this one note-numbering pass.
type TableKey = (*const [Block], u64);

// A trial may move a table, but wrapping depends only on its immutable rows
// and available width. Never retain the page, note area or break decisions.
#[derive(Default)]
pub(super) struct Trials<'a> {
    tables: HashMap<TableKey, Rc<PreparedTable<'a>>>,
    lines: usize,
}

impl<'a> Trials<'a> {
    const MAX_LINES: usize = 2048;

    fn retain(&mut self, table: &Rc<PreparedTable<'a>>) {
        // Count empty cells too. Larger tables still use the single lookahead
        // slot between measuring their opening and placing the rows.
        let cells = table
            .groups
            .iter()
            .flat_map(|group| &group.rows)
            .flat_map(|row| &row.columns);
        let lines = cells.map(|cell| cell.len().max(1)).sum::<usize>();
        if lines > 0 && self.lines + lines <= Self::MAX_LINES {
            self.lines += lines;
            self.tables.insert(table.key(), Rc::clone(table));
        }
    }
}

impl PreparedTable<'_> {
    fn key(&self) -> TableKey {
        (std::ptr::from_ref(self.blocks), self.width.to_bits())
    }

    // A table and its chart may move together only when the whole group,
    // including any lead-in and notes, can fit on a fresh page or column.
    // Otherwise retain the normal table break and repeated-header policy.
    fn reservation(&self, space: Space, notes: f64, chart: f64) -> (f64, f64) {
        if chart > 0. && self.height + notes + chart <= space.capacity {
            return (self.height + chart, space.capacity);
        }
        // A split repeats the column headings. Tables with notes or multiple
        // horizontal bands still need the full reservation when possible.
        if let [group] = &self.groups[..]
            && self.notes.is_empty()
            && space
                .after(group.rows[0].height())
                .prefers_split(&group.data_heights)
        {
            (self.height, space.available)
        } else {
            (self.height, space.capacity)
        }
    }
}

// Generated charts in older Markdown are ordinary adjacent Mermaid fences.
// A manual break or a change of container ends that relationship.
pub(super) fn chart_after<'a>(
    row: &Block,
    next: Option<&'a Block>,
) -> Option<&'a crate::mermaid::Scene> {
    let next = next?;
    if !matches!(row.kind, BlockKind::TableRow { .. })
        || row.calculation_table
        || !matches!(next.kind, BlockKind::Code)
        || row.indent != next.indent
        || row.quote_depth != next.quote_depth
        || row.quote_id != next.quote_id
        || row.list_id != next.list_id
    {
        return None;
    }
    let scene = next.diagram()?;
    (scene.kind == crate::mermaid::Kind::XY).then_some(scene)
}

pub(super) fn end(blocks: &[Block], start: usize) -> usize {
    let first = &blocks[start];
    start
        + 1
        + blocks[start + 1..]
            .iter()
            .take_while(|row| {
                matches!(row.kind, BlockKind::TableRow { header: false, .. })
                    && row.indent == first.indent
                    && row.quote_depth == first.quote_depth
            })
            .count()
}

impl<'a> Composer<'a> {
    // Measure all native calculation tables in the final document, before
    // pagination. Separate two- and three-column grids, never Markdown tables.
    pub(super) fn align_tables(&mut self, blocks: &'a [Block]) {
        let width = self.geometry.content();
        let mut tables = HashMap::<usize, Vec<_>>::new();
        for (index, block) in blocks.iter().enumerate() {
            if (self.notebook || block.calculation_table)
                && let BlockKind::TableRow {
                    header: true,
                    cells,
                    ..
                } = &block.kind
                && matches!(cells.len(), 2 | 3)
            {
                let rows = &blocks[index..end(blocks, index)];
                let demands = self.column_demands(rows, width, cells.len());
                tables.entry(cells.len()).or_default().push((rows, demands));
            }
        }
        for (count, group) in tables {
            let minima: Vec<_> = group
                .iter()
                .map(|(_, d)| {
                    let m = &d.minimums;
                    [m[0], if count == 3 { m[1] } else { 0. }, m[count - 1]]
                })
                .collect();
            let available = width - 2. * count as f64 * self.minimum_padding();
            let common = crate::table::common_grid(&minima, available);
            let mut shared = Demands::new(count);
            for ((_, demands), &include) in group.iter().zip(&common) {
                if include {
                    shared.include(demands);
                }
            }
            let grid = Rc::new(self.measure_table(&[], width, shared));
            for ((rows, demands), include) in group.into_iter().zip(common) {
                let measure = if include {
                    grid.clone()
                } else {
                    Rc::new(self.measure_table(rows, width, demands))
                };
                self.calculation_grids
                    .insert(std::ptr::from_ref(&rows[0]), measure);
            }
        }
    }

    pub(super) fn table_needs_width(&mut self, rows: &'a [Block], width: f64) -> bool {
        let BlockKind::TableRow { cells, .. } = &rows[0].kind else {
            return false;
        };
        let count = cells.len();
        let comfort = if let Some((cached, comfort)) = self.table_comfort
            && std::ptr::eq(cached, rows)
        {
            comfort
        } else {
            let demands = self.column_demands(rows, self.geometry.width, count);
            // A column can use modestly tighter cell padding before it needs a whole page.
            let padding = if self.style.two_columns {
                self.style.table.x_pad.min(4.5)
            } else {
                self.style.table.x_pad
            };
            let mut comfort = demands.minimums.iter().sum::<f64>() + count as f64 * padding * 2.0;
            // Long labels can each fit word by word yet make a very deep
            // header. Check the actual shaped header before spanning the table.
            if self.columns.refine
                && count >= 3
                && let Some(column) = self.columns.width
                && comfort <= column + 0.5
            {
                let face = self.secondary_body_face.with_emphasis(true, false);
                let size = self.style.table.size;
                let full = self.geometry.content();
                let mut wraps = |width, demands| {
                    let measure = self.measure_table(rows, width, demands);
                    cells
                        .iter()
                        .zip(&measure.widths)
                        .map(|(cell, w)| {
                            self.typesetter
                                .lines(cell, face, size, (w - 2. * measure.padding).max(1.))
                                .len()
                        })
                        .max()
                        .unwrap_or_default()
                };
                let depth = wraps(column, demands.clone());
                if depth >= 3 && wraps(full, demands) < depth {
                    comfort = full;
                }
            }
            self.table_comfort = Some((rows, comfort));
            comfort
        };
        comfort > width + 0.5
    }

    pub(super) fn table_area(
        &mut self,
        rows: &'a [Block],
        x: f64,
        width: f64,
        indent: f64,
    ) -> (f64, f64) {
        // Native tables share the text area, including when a local grid
        // needs to wrap. Borrowing margin space would move the outer edges.
        if self.notebook || rows[0].calculation_table {
            return (self.geometry.left, self.geometry.content());
        }
        let (left, available) = self.wider_area(x, width, indent);
        if available > width
            && !self.table_needs_width(rows, available)
            && self.table_needs_width(rows, width)
        {
            (left, available)
        } else {
            (x, width)
        }
    }

    pub(super) fn table_chart_height(
        &self,
        row: &Block,
        next: Option<&Block>,
        width: f64,
        indent: f64,
    ) -> f64 {
        let Some(scene) = chart_after(row, next) else {
            return 0.;
        };
        let (_, scale) = self.diagram_layout(scene, width, indent);
        let gaps = self.style.blocks;
        gaps.table.max(gaps.diagram) + scene.height * scale
    }

    pub(super) fn table_opening_height(
        &mut self,
        rows: &'a [Block],
        width: f64,
        space: Space,
        chart: f64,
    ) -> f64 {
        let table = self.take_table(rows, width);
        let notes = self.new_notes_height(&table.notes, 0.0);
        let (height, capacity) = table.reservation(space, notes, chart);
        let opening = if height + notes <= capacity {
            height + notes
        } else {
            table
                .groups
                .first()
                .map_or(0.0, |group| group.opening(capacity, space.groups))
        };
        self.prepared_table = Some(table);
        opening
    }

    fn take_table(&mut self, rows: &'a [Block], width: f64) -> Rc<PreparedTable<'a>> {
        let key = (std::ptr::from_ref(rows), width.to_bits());
        if let Some(table) = self.prepared_table.take()
            && table.key() == key
        {
            return table;
        }
        if let Some(trials) = &self.table_trials
            && let Some(table) = trials.borrow().tables.get(&key)
        {
            return Rc::clone(table);
        }
        let table = Rc::new(self.prepare_table(rows, width));
        if let Some(trials) = &self.table_trials {
            trials.borrow_mut().retain(&table);
        }
        table
    }

    fn prepare_table(&mut self, rows: &'a [Block], width: f64) -> PreparedTable<'a> {
        let BlockKind::TableRow {
            cells, alignments, ..
        } = &rows[0].kind
        else {
            unreachable!()
        };
        let gap = self.block_gap(&rows[0]);
        let mut groups = Vec::new();
        let mut height = 0.0;
        let mut notes = Vec::new();
        if !cells.is_empty() {
            let grid = self
                .calculation_grids
                .get(&std::ptr::from_ref(&rows[0]))
                .cloned();
            let local;
            let measure = if let Some(shared) = grid.as_deref() {
                shared
            } else {
                let demands = self.column_demands(rows, width, cells.len());
                local = self.measure_table(rows, width, demands);
                &local
            };
            for columns in &measure.groups {
                // Resolve the content edges before wrapping any row. Only the
                // origin changes when a fragment moves to another text column.
                let mut left = 0.0;
                let layout: Vec<_> = columns
                    .iter()
                    .map(|&index| {
                        let mut alignment = alignments.get(index).copied().unwrap_or_default();
                        if grid.is_none()
                            && self.style.table.numeric
                            && alignment == 0
                            && numeric_column(rows, index)
                        {
                            alignment = 2;
                        }
                        let width = measure.widths[index];
                        let column = TableColumn {
                            index,
                            left: left + measure.padding,
                            width: (width - 2.0 * measure.padding).max(1.0),
                            alignment,
                        };
                        left += width;
                        column
                    })
                    .collect();
                let rows: Vec<_> = rows
                    .iter()
                    .map(|row| self.layout_row(row, &layout))
                    .collect();
                if !groups.is_empty() {
                    height += gap;
                }
                for row in &rows {
                    height += row.height();
                    notes.extend(row.notes(0..row.heights.len()));
                }
                groups.push(TableGroup {
                    data_heights: rows.iter().skip(1).map(TableRow::height).collect(),
                    layout,
                    width: left,
                    rows,
                });
            }
        }
        PreparedTable {
            blocks: rows,
            width,
            groups,
            height,
            notes,
        }
    }

    fn column_demands(&mut self, rows: &[Block], width: f64, count: usize) -> Demands {
        let Demands {
            mut minimums,
            mut preferred,
            mut protected,
        } = Demands::new(count);
        let face = self.secondary_body_face;
        let style = self.style.table;
        let size = style.size;
        let digits = self.table_digits();
        let mut widths = self.table_widths.borrow_mut();
        // Sampling is fine for prose, but a missed value in a long notebook
        // can change whether the whole grid is feasible.
        let step = if self.notebook || rows[0].calculation_table {
            1
        } else {
            (rows.len() / 64).max(1)
        };
        for (row_index, row) in rows.iter().enumerate() {
            let BlockKind::TableRow { header, cells, .. } = &row.kind else {
                continue;
            };
            let face = face.with_emphasis(*header, false);
            for (index, cell) in cells.iter().take(count).enumerate() {
                // Measure joined words, since an emphasis boundary can lie inside a word.
                let text = cell_text(cell);
                let compact = crate::table::compact_value(&text);
                if !header && row_index > 0 && !compact && !(row_index - 1).is_multiple_of(step) {
                    continue;
                }
                let natural = widths.cell(cell, face, || {
                    self.typesetter
                        .layout_lines(cell, face, size, None, None)
                        .iter()
                        .map(|line| line.width)
                        .fold(0.0, f64::max)
                });
                let cap = if compact { width * 0.35 } else { width };
                preferred[index] = preferred[index].max((natural + 0.5).min(cap));
                if compact {
                    protected[index] = protected[index].max((natural + 0.5).min(cap));
                }
                if !text.contains(char::is_whitespace) {
                    // Retain the exact shaped width of a single styled word.
                    minimums[index] = minimums[index].max((natural + 0.5).min(width * 0.42));
                    continue;
                }
                let word_face = if cell.iter().any(|span| span.code) {
                    Face::Mono
                } else {
                    face
                };
                for word in text.split_whitespace().take(128) {
                    let width = widths.measure(TextKind::Word(word_face), word, || {
                        self.typesetter
                            .unwrapped(word, word_face, size)
                            .map_or(0.0, |line| line.width)
                    });
                    minimums[index] = minimums[index]
                        .max((width + 0.5).min(cap * if compact { 1.0 } else { 0.42 }));
                }
            }
        }
        self.typesetter.digits = digits;
        for (minimum, protected) in minimums.iter_mut().zip(&mut protected) {
            *protected = protected.max(size * 1.20);
            *minimum = minimum.max(*protected);
        }
        Demands {
            minimums,
            preferred,
            protected,
        }
    }

    fn minimum_padding(&self) -> f64 {
        3.5
    }

    fn measure_table(&self, rows: &[Block], width: f64, demands: Demands) -> TableMeasure {
        let Demands {
            minimums,
            preferred,
            protected,
        } = demands;
        let count = minimums.len();
        let minimum_padding = self.minimum_padding();
        let demands: Vec<_> = minimums.iter().map(|w| w + 2.0 * minimum_padding).collect();
        // Small tables (including Linje Solve's fixed grid) should wrap prose in place.
        let split = count > 3 && demands.iter().sum::<f64>() > width;
        let repeat_key = split && row_key(rows);
        let groups = if split {
            crate::table::column_groups(&demands, width, repeat_key)
        } else {
            vec![(0..count).collect()]
        };
        let mut padding = (width / groups[0].len() as f64 / 7.0).clamp(1.0, self.style.table.x_pad);
        let mut least_space = f64::INFINITY;
        for columns in &groups {
            let spare = width - columns.iter().map(|&c| minimums[c]).sum::<f64>();
            least_space = least_space.min(spare / (2.0 * columns.len() as f64));
        }
        padding = padding.min(least_space.max(minimum_padding));

        // Give a repeated key its minimum plus one share of the tightest
        // band's spare width. A long label must not squeeze any other band.
        let mut widths = vec![0.0; count];
        let mut budget = width;
        if repeat_key {
            widths[0] = minimums[0] + 2.0 * least_space.max(padding);
            budget -= widths[0];
        }
        for group in &groups {
            let columns = &group[usize::from(repeat_key)..];
            let select = |values: &[f64]| columns.iter().map(|&c| values[c]).collect::<Vec<_>>();
            let mut minimums = select(&minimums);
            let mut preferred = select(&preferred);
            let protected = select(&protected);
            let available = budget - 2.0 * padding * columns.len() as f64;
            let minimum_total: f64 = minimums.iter().sum();
            let protected_total: f64 = protected.iter().sum();
            if minimum_total > available && protected_total < available {
                let ratio = (available - protected_total) / (minimum_total - protected_total);
                for (minimum, protected) in minimums.iter_mut().zip(protected) {
                    *minimum = protected + (*minimum - protected) * ratio;
                }
            }
            for column in minimums.iter_mut().chain(&mut preferred) {
                *column += 2.0 * padding;
            }
            for (&column, allocated) in columns
                .iter()
                .zip(crate::table::widths(&minimums, &preferred, budget))
            {
                widths[column] = allocated;
            }
        }
        TableMeasure {
            groups,
            widths,
            padding,
        }
    }

    fn layout_row(&mut self, row: &Block, layout: &[TableColumn]) -> TableRow {
        let BlockKind::TableRow { header, cells, .. } = &row.kind else {
            unreachable!()
        };
        let face = self.secondary_body_face.with_emphasis(*header, false);
        let digits = self.table_digits();
        let result = TableRow::new(&mut self.typesetter, cells, layout, face, self.style.table);
        self.typesetter.digits = digits;
        result
    }

    fn table_digits(&mut self) -> Digits {
        if self.style.table.numeric {
            std::mem::replace(&mut self.typesetter.digits, Digits::Tabular)
        } else {
            self.typesetter.digits
        }
    }

    pub(super) fn table(
        &mut self,
        rows: &'a [Block],
        x: f64,
        width: f64,
        before: f64,
        preceding: f64,
        chart: f64,
    ) {
        let table = self.take_table(rows, width);
        let page = self.geometry.bottom - self.geometry.top;
        let gap = |composer: &Self| {
            if composer.y > composer.flow_top() {
                before
            } else {
                0.0
            }
        };
        let fits_here = |composer: &mut Self, height: f64| {
            let notes = composer.new_notes_height(&table.notes, composer.footnotes.height);
            composer.y + gap(composer) + height + notes <= composer.body_bottom()
        };
        // Match the opening measurement. A nearly page-sized table must
        // be able to share a page with the heading that introduced it.
        let space = self.group_space(preceding, before);
        let notes = self.new_notes_height(&table.notes, 0.);
        let (height, capacity) = table.reservation(space, notes, chart);
        if !fits_here(self, height) && height + notes <= capacity {
            // A continuation column can have a different note area and balancing limit.
            // Advance from occupied flows and let the tall-table path handle a fresh
            // flow whose available height is still smaller than the table.
            let mut advanced_past_notes = false;
            loop {
                let balancing = self.columns.top.is_some()
                    && self.columns.left_end.is_none()
                    && self
                        .columns
                        .balance_limit
                        .is_some_and(|(page, _)| page == self.pages.len() - 1);
                if self.y > self.flow_top() || balancing {
                    self.advance_flow();
                } else if self.flow_top() > self.geometry.top {
                    self.start_page();
                } else if self.footnotes.height > 0.0 && !advanced_past_notes {
                    advanced_past_notes = true;
                    self.advance_flow();
                } else {
                    break;
                }
                if fits_here(self, height) {
                    break;
                }
            }
        }
        let intact = fits_here(self, table.height);
        if intact {
            self.y += gap(self);
            self.reserve_notes(table.notes.iter().copied(), height);
        } else if let Some(first) = table.groups.first() {
            self.space_before(before, first.opening(capacity, space.groups));
        }
        for (part, group) in table.groups.iter().enumerate() {
            self.table_index += 1;
            if intact {
                for (index, (block, row)) in rows.iter().zip(&group.rows).enumerate() {
                    self.block_start = block.source_start;
                    self.draw_table_band(
                        row,
                        0..row.heights.len(),
                        group,
                        x,
                        index,
                        block.marker.as_deref(),
                        true,
                    );
                }
            } else {
                if part > 0 {
                    self.room(group.opening(page, space.groups));
                }
                self.split_table(rows, group, x, space.groups);
            }
            self.y += self.block_gap(&rows[0]);
            if self.notebook {
                self.y += self.body_line * 0.45;
            }
        }
    }

    fn split_table(&mut self, blocks: &[Block], group: &TableGroup, x: f64, groups: Groups) {
        let page = self.geometry.bottom - self.geometry.top;
        let header = &group.rows[0];
        let mut header_flow = self.flow_index();
        let mut rows_on_flow = 0;
        for (index, (block, row)) in blocks.iter().zip(&group.rows).enumerate() {
            let mut start = 0;
            let mut remaining = row.height();
            while start < row.heights.len() {
                let continued = index > 0 && self.flow_index() != header_flow;
                if continued && start == 0 {
                    // Balancing the last two columns must not split a short
                    // continuation or leave room only for its repeated header.
                    let opening = groups.keep_height(
                        &group.data_heights[index - 1..],
                        0,
                        page - header.height(),
                    );
                    if opening > 0.0 {
                        self.room(header.height() + opening);
                    }
                }
                let available = self.body_bottom() - self.y;
                let first_lines = row.height_of(start..(start + 2).min(row.heights.len()));
                // Repeat the whole header when possible. A header taller than the usable
                // space is printed in full once, with as many leading lines as can repeat.
                let repeat_limit = (page - first_lines).max(0.0);
                let repeat = if continued {
                    header.fitting_lines(0, repeat_limit.min(available - first_lines))
                } else {
                    0
                };
                let repeat_height = if repeat > 0 {
                    header.height_of(0..repeat)
                } else {
                    0.0
                };
                let fresh_header = if index > 0 && header.height() <= repeat_limit {
                    header.height()
                } else {
                    0.0
                };
                // A tall first row can fit by itself but not below its heading
                // and header. Start it here instead of leaving a header alone.
                let opening_row = index == 1 && start == 0 && !continued;
                let mut keep = if remaining + fresh_header <= page && !opening_row {
                    remaining
                } else {
                    first_lines
                };
                if index > 0 && rows_on_flow > 0 && start == 0 {
                    keep = keep.max(groups.keep_height(
                        &group.data_heights[index - 1..],
                        rows_on_flow,
                        page - fresh_header,
                    ));
                }
                // A note on a late row needs room on the reference page
                // even when the complete table was too long to keep intact.
                let opening_end = if remaining <= keep {
                    row.heights.len()
                } else {
                    (start + 2).min(row.heights.len())
                };
                let notes = row.notes(start..opening_end).collect::<Vec<_>>();
                keep += self.new_notes_height(&notes, self.footnotes.height);
                let occupied = self.y
                    > self.flow_top()
                        + if !continued && index > 0 && rows_on_flow == 0 {
                            header.height()
                        } else {
                            0.0
                        }
                        + 0.01;
                if keep + repeat_height > available
                    && (occupied || self.flow_top() > self.geometry.top)
                {
                    self.advance_flow();
                    rows_on_flow = 0;
                    continue;
                }
                if continued {
                    if repeat > 0 {
                        self.block_start = None;
                        self.draw_table_band(header, 0..repeat, group, x, 0, None, false);
                    }
                    header_flow = self.flow_index();
                }
                let mut end = row
                    .fitting_lines(start, self.body_bottom() - self.y)
                    .max(start + 1);
                if end > start + 2 && end + 1 == row.heights.len() {
                    end -= 1;
                }
                self.block_start = block.source_start.filter(|_| start == 0);
                let marker = block.marker.as_deref().filter(|_| start == 0);
                let height = row.height_of(start..end);
                self.reserve_notes(row.notes(start..end), height);
                self.draw_table_band(row, start..end, group, x, index, marker, true);
                remaining -= height - 2.0 * row.vertical_padding;
                if index == 0 {
                    header_flow = self.flow_index();
                }
                start = end;
                if start < row.heights.len() {
                    self.advance_flow();
                    rows_on_flow = 0;
                }
            }
            rows_on_flow += usize::from(index > 0);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_table_band(
        &mut self,
        row: &TableRow,
        lines: Range<usize>,
        group: &TableGroup,
        x: f64,
        index: usize,
        marker: Option<&str>,
        record: bool,
    ) {
        let total_width = group.width;
        let style = self.style.table;
        let header = index == 0;
        let (ink, background) = self.style.table_inks(index);
        if let Some(background) = background {
            self.rect(
                x,
                self.y,
                total_width,
                row.height_of(lines.clone()),
                background,
            );
        }
        if header {
            self.rect(x, self.y, total_width, style.top_rule, Ink::Accent);
        }
        self.y += row.vertical_padding;
        if record {
            self.record_source(row.source, self.y, row.heights[lines.start]);
        }
        if let Some(marker) = marker
            && let Some(label) = self.typesetter.single(marker, self.body_face, 10.0, 100.0)
        {
            self.line(
                x - label.width - 7.0,
                self.y,
                row.heights[0],
                label,
                Ink::Muted,
            );
        }
        // Keep source positions in vertical order, but draw every wrapped
        // line of a cell before the next cell in the row's reading order.
        let mut cells = Vec::new();
        let first_line = lines.start;
        for i in lines {
            let height = row.heights[i];
            for (column, spec) in group.layout.iter().enumerate() {
                if let Some(line) = row.columns.get(column).and_then(|lines| lines.get(i)) {
                    let remaining = (spec.width - line.width).max(0.0);
                    let alignment = match spec.alignment {
                        1 => remaining / 2.0,
                        2 => remaining,
                        _ => 0.0,
                    };
                    let baseline = self.y + (height + line.ascent - line.descent) / 2.0;
                    if record {
                        self.record_source(line.source, self.y, height);
                    }
                    let mut line = line.clone();
                    line.tag.continued = i > first_line;
                    if record || line.decorations.iter().any(|d| d.link.is_some()) {
                        line.tag.member = crate::pdf::Member::Cell {
                            table: self.table_index,
                            row: index,
                            column,
                            columns: group.layout.len(),
                        };
                    } else {
                        // A repeated column heading is already in the logical table.
                        line.tag.role = crate::pdf::TextRole::Artifact;
                    }
                    cells.push((
                        column,
                        Mark::Text {
                            x: x + spec.left + alignment,
                            baseline,
                            line,
                            ink,
                        },
                    ));
                }
            }
            self.y += height;
        }
        cells.sort_by_key(|(column, _)| *column);
        for (_, mark) in cells {
            self.mark(mark);
        }
        let rule = if header {
            style.head_rule
        } else {
            style.row_rule
        };
        self.y += row.vertical_padding - rule;
        self.rect(x, self.y, total_width, rule, Ink::Rule);
        self.y += rule;
    }
}

// Treat a header as a hint, never as a reason to repeat missing or duplicate
// labels. Numeric IDs may be sparse. A sequence of measurements need not be IDs.
fn row_key(rows: &[Block]) -> bool {
    fn first_cell(row: &Block) -> Option<Cow<'_, str>> {
        match &row.kind {
            BlockKind::TableRow { cells, .. } => Some(cell_text(cells.first()?)),
            _ => None,
        }
    }
    let Some(header) = rows.first().and_then(first_cell) else {
        return false;
    };
    let heading = header.trim().trim_end_matches('.');
    let normalized = heading.to_lowercase();
    let last = normalized
        .rsplit(|c: char| !c.is_alphanumeric())
        .next()
        .unwrap_or_default();
    let named = heading == "#"
        || heading
            .strip_suffix("ID")
            .or_else(|| heading.strip_suffix("Id"))
            .is_some_and(|prefix| prefix.ends_with(char::is_lowercase))
        || normalized.ends_with("nr")
        || normalized.ends_with("nummer")
        || matches!(
            last,
            "id" | "key"
                | "nøkkel"
                | "kode"
                | "code"
                | "sku"
                | "ref"
                | "number"
                | "no"
                | "identifier"
                | "identifikator"
        );

    let mut seen = std::collections::HashSet::new();
    let mut labels = true;
    let mut indices = true;
    let mut padded = true;
    let mut previous = None;
    for row in rows.iter().skip(1) {
        let Some(value) = first_cell(row) else {
            return false;
        };
        let value = value.trim();
        if value.is_empty() || value.chars().count() > 64 || !seen.insert(value.to_owned()) {
            return false;
        }
        if named {
            continue;
        }
        labels &= value.chars().any(char::is_alphabetic)
            && (!value.starts_with(char::is_numeric)
                || value.contains(['-', '_']) && !value.contains(char::is_whitespace));
        padded &=
            value.len() > 1 && value.starts_with('0') && value.bytes().all(|c| c.is_ascii_digit());
        if let Ok(n) = value.parse::<u64>() {
            indices &= previous.map_or(n <= 1, |last: u64| last.checked_add(1) == Some(n));
            previous = Some(n);
        } else {
            indices = false;
        }
        if !labels && !indices && !padded {
            return false;
        }
    }
    !seen.is_empty() && (named || labels || padded || indices && seen.len() >= 3)
}

fn numeric_column(rows: &[Block], column: usize) -> bool {
    let mut values = rows
        .iter()
        .skip(1)
        .filter_map(|row| match &row.kind {
            BlockKind::TableRow { cells, .. } => cells.get(column),
            _ => None,
        })
        .map(|cell| cell_text(cell))
        .filter(|text| !text.trim().is_empty());
    let is_number = |text: Cow<'_, str>| {
        text.chars().any(|ch| ch.is_ascii_digit())
            && text.chars().all(|ch| {
                ch.is_ascii_digit()
                    || ch.is_whitespace()
                    || matches!(
                        ch,
                        '+' | '-' | '−' | '.' | ',' | '/' | ':' | '%' | '€' | '$' | '£'
                    )
            })
    };
    values.next().is_some_and(is_number) && values.all(is_number)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::paper::{Settings, plain};

    #[test]
    fn table_trials_require_the_same_rows_width_and_note_pass() {
        let settings = Settings::default();
        let rows = crate::markdown::parse("| Name | Val |\n| --- | --- |\n| Fee | 20 |\n", None);
        let other = rows.clone();
        let trials = Rc::default();
        let make = || {
            let mut composer = Composer::new(&settings, None, None);
            composer.table_trials = Some(Rc::clone(&trials));
            composer
        };
        let first = make().take_table(&rows, 300.);
        assert!(Rc::ptr_eq(&first, &make().take_table(&rows, 300.)));
        assert!(!Rc::ptr_eq(&first, &make().take_table(&other, 300.)));
        assert!(!Rc::ptr_eq(&first, &make().take_table(&rows[..1], 300.)));
        assert!(!Rc::ptr_eq(&first, &make().take_table(&rows, 200.)));
        let mut next = Composer::new(&settings, None, None);
        next.table_trials = Some(Rc::default());
        assert!(!Rc::ptr_eq(&first, &next.take_table(&rows, 300.)));

        trials.borrow_mut().lines = Trials::MAX_LINES;
        let oversized = make().take_table(&rows, 400.);
        assert!(!Rc::ptr_eq(&oversized, &make().take_table(&rows, 400.)));
        assert!(Rc::ptr_eq(&first, &make().take_table(&rows, 300.)));
    }

    #[test]
    fn text_widths_reuse_only_equivalent_table_text() {
        let mut widths = TextWidths::default();
        let face = Settings::default().style().secondary.regular();
        let mut cell = [plain("Total")];
        assert_eq!(widths.cell(&cell, face, || 1.), 1.);
        cell[0].source = Some(10..15);
        assert_eq!(widths.cell(&cell, face, || unreachable!()), 1.);
        cell[0].bold = true;
        assert_eq!(widths.cell(&cell, face, || 2.), 2.);
        cell[0].bold = false;
        assert_eq!(
            widths.cell(&cell, face.with_emphasis(true, false), || unreachable!()),
            2.
        );
        cell[0].code = true;
        assert_eq!(widths.cell(&cell, face, || 3.), 3.);
        cell[0].code = false;
        cell[0].script = 1;
        assert_eq!(widths.cell(&cell, face, || 4.), 4.);
        assert_eq!(widths.cell(&cell, face, || 5.), 5.);
        assert_eq!(widths.count, 3);
    }
}
