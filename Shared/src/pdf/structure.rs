//! Assemble the source hierarchy over the native renderers' marked content.
//! A native leaf keeps its MCIDs and page, including across split rows.
use super::*;
use lopdf::ObjectId;
use std::collections::HashMap;

#[derive(Default)]
pub struct ReadingOrder {
    #[cfg(target_os = "macos")]
    pub(crate) imported_only: bool,
    text: Vec<TextTag>,
    links: Vec<Link>,
    layer_images: Vec<(usize, String)>,
}

struct Link {
    page: usize,
    text: usize,
    label: String,
}

fn mismatch() -> io::Error {
    invalid(tr(
        "The PDF structure does not match the exported content.",
        "PDF-strukturen samsvarer ikke med det eksporterte innholdet.",
    ))
}

// Match the nearest shallower source heading, as in bookmarks and numbering.
// Keep the original ranks on the path. Clamping against the previous output
// alone would turn repeated H4 siblings after H1 into H2, H3 and H4.
#[derive(Default)]
struct HeadingPath(Vec<u8>);

impl HeadingPath {
    fn level(&mut self, source: u8) -> u8 {
        while self.0.last().is_some_and(|&rank| rank >= source) {
            self.0.pop();
        }
        self.0.push(source);
        self.0.len() as u8
    }
}

fn set_heading_level(doc: &mut Document, id: ObjectId, level: u8) -> io::Result<()> {
    doc.get_dictionary_mut(id)
        .map_err(invalid)?
        .set("S", Object::Name(vec![b'H', b'0' + level]));
    Ok(())
}

impl ReadingOrder {
    pub(crate) fn push(&mut self, tag: TextTag) {
        if tag.role != TextRole::Artifact {
            self.text.push(tag);
        }
    }

    // The next text tag identifies a single translucent box.
    pub(crate) fn layer_image(&mut self, alt: &str) {
        // A decorative photo adds nothing to the caption. An Artifact
        // nested inside tagged text would break the marked-content rules.
        if !alt.is_empty() {
            self.layer_images.push((self.text.len(), alt.to_owned()));
        }
    }

    // Contents jumps precede their label. Inline annotations follow their text.
    pub(crate) fn link(&mut self, page: usize, label: &str, next: bool) {
        self.links.push(Link {
            page,
            text: self.text.len().saturating_sub(usize::from(!next)),
            label: label.trim().chars().take(1024).collect(),
        });
    }

    #[cfg(windows)]
    pub(crate) fn append(&mut self, mut page: Self) {
        for link in &mut page.links {
            link.text += self.text.len();
        }
        for (index, alt) in page.layer_images {
            self.layer_images.push((self.text.len() + index, alt));
        }
        self.text.append(&mut page.text);
        self.links.append(&mut page.links);
    }

    pub(super) fn apply(self, doc: &mut Document, interactive: bool) -> io::Result<()> {
        #[cfg(windows)]
        for page in doc.get_pages().into_values() {
            let data = doc
                .get_page_content_with_limit(page, 256 * 1024 * 1024)
                .map_err(invalid)?;
            if let Some(data) = windows_artifacts(&data)? {
                doc.change_page_content(page, data).map_err(invalid)?;
            }
        }
        if self.layer_images.is_empty()
            && self.links.is_empty()
            && self.text.iter().all(|t| {
                matches!(t.member, Member::Plain | Member::FrontMatter)
                    && !matches!(t.role, TextRole::Heading(2..))
            })
        {
            return Ok(());
        }
        let root = doc
            .catalog()
            .and_then(|c| c.get(b"StructTreeRoot"))
            .and_then(Object::as_reference)
            .map_err(invalid)?;
        let top = doc
            .get_dictionary(root)
            .and_then(|r| r.get(b"K"))
            .map_err(invalid)?;
        let top = items(top)
            .first()
            .ok_or_else(mismatch)?
            .as_reference()
            .map_err(invalid)?;
        let children = doc
            .get_dictionary(top)
            .and_then(|d| d.get(b"K"))
            .map_err(invalid)?;
        let children = items(children)
            .iter()
            .map(Object::as_reference)
            .collect::<Result<Vec<_>, _>>()
            .map_err(invalid)?;
        let mut leaves = Vec::new();
        let mut groups = Groups::default();
        let mut headings = HeadingPath::default();
        let mut generated = Vec::new();
        let mut images = self.layer_images.into_iter().peekable();
        let mut layers = Layers::default();
        for child in children {
            let role = doc
                .get_dictionary(child)
                .and_then(|d| d.get(b"S"))
                .and_then(Object::as_name)
                .map_err(invalid)?;
            // Quartz emits separate Span and Figure tags outside the text renderer.
            let member = if matches!(
                role,
                b"P" | b"H1" | b"H2" | b"H3" | b"H4" | b"H5" | b"H6" | b"Formula"
            ) {
                let tag = self.text.get(leaves.len()).ok_or_else(mismatch)?;
                if let TextRole::Heading(source) = tag.role {
                    if role != [b'H', b'0' + source] {
                        return Err(mismatch());
                    }
                    if tag.member == Member::FrontMatter {
                        generated.push(child);
                    } else {
                        let level = headings.level(source);
                        // Inserted titles and contents are peers of the next body
                        // heading. They never enter the source path. Leading and
                        // trailing titles keep their native H1.
                        for id in generated.drain(..) {
                            if level > 1 {
                                set_heading_level(doc, id, level)?;
                            }
                        }
                        if level != source {
                            set_heading_level(doc, child, level)?;
                        }
                    }
                }
                if images
                    .peek()
                    .is_some_and(|(index, _)| *index == leaves.len())
                {
                    let (_, alt) = images.next().unwrap();
                    let figure = layers.mark(doc, top, child, &alt)?;
                    groups.add(doc, top, figure, Member::Plain)?;
                }
                leaves.push(child);
                tag.member
            } else {
                Member::Plain
            };
            groups.add(doc, top, child, member)?;
        }
        if images.next().is_some() || leaves.len() != self.text.len() {
            return Err(mismatch());
        }
        doc.get_dictionary_mut(top)
            .map_err(invalid)?
            .set("K", groups.children);
        layers.finish(doc, root)?;
        if interactive && !self.links.is_empty() {
            connect_links(doc, root, &leaves, self.links)?;
        }
        Ok(())
    }
}

// Krilla cannot nest a replacement string inside an Artifact. Its unnumbered
// Alt spans carry running text until we can give them a single PDF marker.
// Never repurpose numbered content or overwrite existing replacement text.
#[cfg(any(windows, test))]
fn windows_artifacts(data: &[u8]) -> io::Result<Option<Vec<u8>>> {
    if !data.windows(4).any(|w| w == b"/Alt") {
        return Ok(None);
    }
    let mut content = lopdf::content::Content::decode_strict(data).map_err(invalid)?;
    let mut changed = false;
    for op in &mut content.operations {
        if op.operator == "BDC"
            && let [Object::Name(name), Object::Dictionary(props)] = op.operands.as_mut_slice()
            && name == b"Span"
            && props.len() == 1
            && let Ok(Object::String(..)) = props.get(b"Alt")
        {
            *name = b"Artifact".to_vec();
            let text = props.remove(b"Alt").unwrap();
            props.set("ActualText", text);
            changed = true;
        }
    }
    changed
        .then(|| content.encode().map_err(invalid))
        .transpose()
}

fn items(object: &Object) -> &[Object] {
    object
        .as_array()
        .map_or_else(|_| std::slice::from_ref(object), Vec::as_slice)
}

fn node(doc: &mut Document, parent: ObjectId, role: &str) -> ObjectId {
    doc.add_object(dictionary! {
        "Type"=>"StructElem", "S"=>role, "P"=>parent, "K"=>Object::Array(vec![])
    })
}

fn append(doc: &mut Document, parent: ObjectId, child: ObjectId) -> io::Result<()> {
    let k = doc
        .get_dictionary_mut(parent)
        .and_then(|d| d.get_mut(b"K"))
        .map_err(invalid)?;
    if !matches!(k, Object::Array(_)) {
        *k = Object::Array(vec![k.clone()]);
    }
    k.as_array_mut().map_err(invalid)?.push(child.into());
    Ok(())
}

fn nested(doc: &mut Document, parent: ObjectId, role: &str) -> io::Result<ObjectId> {
    let child = node(doc, parent, role);
    append(doc, parent, child)?;
    Ok(child)
}

#[derive(Default)]
struct Groups {
    children: Vec<Object>,
    lists: Vec<List>,
    tables: HashMap<usize, Table>,
}

struct List {
    depth: usize,
    list: ObjectId,
    body: ObjectId,
}

struct Table {
    id: ObjectId,
    rows: Vec<Vec<ObjectId>>,
}

impl Groups {
    fn add(
        &mut self,
        doc: &mut Document,
        top: ObjectId,
        child: ObjectId,
        member: Member,
    ) -> io::Result<()> {
        if matches!(
            member,
            Member::Plain | Member::FrontMatter | Member::Cell { .. }
        ) {
            self.lists.clear();
        }
        let parent = match member {
            Member::Plain | Member::FrontMatter => {
                self.children.push(child.into());
                return Ok(());
            }
            Member::Cell {
                table,
                row,
                column,
                columns,
            } => {
                let table = self.tables.entry(table).or_insert_with(|| {
                    let id = node(doc, top, "Table");
                    self.children.push(id.into());
                    Table {
                        id,
                        rows: Vec::new(),
                    }
                });
                // Retain empty cells so later values stay under the right column.
                while table.rows.len() <= row {
                    let header = table.rows.is_empty();
                    let tr = nested(doc, table.id, "TR")?;
                    let mut cells = Vec::with_capacity(columns);
                    for _ in 0..columns {
                        let cell = nested(doc, tr, if header { "TH" } else { "TD" })?;
                        if header {
                            doc.get_dictionary_mut(cell)
                                .map_err(invalid)?
                                .set("A", dictionary! {"O"=>"Table","Scope"=>"Column"});
                        }
                        cells.push(cell);
                    }
                    table.rows.push(cells);
                }
                table.rows[row][column]
            }
            Member::Label(depth) | Member::Body(depth) | Member::Item(depth) => {
                while self.lists.last().is_some_and(|l| l.depth > depth) {
                    self.lists.pop();
                }
                let current = self.lists.last().filter(|l| l.depth == depth);
                if let Some(current) = current
                    && matches!(member, Member::Body(_))
                {
                    current.body
                } else {
                    let list = if let Some(current) = current {
                        let id = current.list;
                        self.lists.pop();
                        id
                    } else if let Some(parent) = self.lists.last() {
                        nested(doc, parent.body, "L")?
                    } else {
                        let id = node(doc, top, "L");
                        self.children.push(id.into());
                        id
                    };
                    let li = nested(doc, list, "LI")?;
                    let label = matches!(member, Member::Label(_));
                    if label {
                        let marker = doc.get_dictionary_mut(child).map_err(invalid)?;
                        marker.set("S", "Lbl");
                        marker.set("P", li);
                        append(doc, li, child)?;
                    }
                    let body = nested(doc, li, "LBody")?;
                    self.lists.push(List { depth, list, body });
                    if label {
                        return Ok(());
                    }
                    body
                }
            }
        };
        doc.get_dictionary_mut(child)
            .map_err(invalid)?
            .set("P", parent);
        append(doc, parent, child)
    }
}

// Keep the caption searchable on the page. A Figure around the entire
// transparency Form makes PDFKit replace its text with an object character.
// Only the single raster draw in a Linje Layout image box belongs to the Figure.
#[derive(Default)]
struct Layers {
    page: Option<ObjectId>,
    forms: HashMap<i64, (Vec<u8>, ObjectId)>,
    parents: Vec<(ObjectId, ObjectId, usize)>,
}

impl Layers {
    fn index_page(&mut self, doc: &Document, page: ObjectId) -> io::Result<()> {
        self.forms.clear();
        self.page = Some(page);
        let objects = check::inherited(doc, page, b"Resources")
            .ok_or_else(mismatch)?
            .as_dict()
            .and_then(|d| d.get_deref(b"XObject", doc))
            .and_then(Object::as_dict)
            .map_err(invalid)?;
        let data = doc
            .get_page_content_with_limit(page, 256 * 1024 * 1024)
            .map_err(invalid)?;
        let mut current = None;
        for op in lopdf::content::Content::decode_strict(&data)
            .map_err(invalid)?
            .operations
        {
            match op.operator.as_str() {
                "BDC" => {
                    current = op
                        .operands
                        .get(1)
                        .and_then(|p| p.as_dict().ok()?.get(b"MCID").ok()?.as_i64().ok())
                }
                "EMC" | "BMC" => current = None,
                "Do" => {
                    if let Some(id) = current {
                        let name = op
                            .operands
                            .first()
                            .ok_or_else(mismatch)?
                            .as_name()
                            .map_err(invalid)?;
                        let form = objects
                            .get(name)
                            .and_then(Object::as_reference)
                            .map_err(invalid)?;
                        self.forms.insert(id, (name.to_vec(), form));
                    }
                }
                _ => {}
            }
        }
        Ok(())
    }

    fn mark(
        &mut self,
        doc: &mut Document,
        top: ObjectId,
        caption: ObjectId,
        alt: &str,
    ) -> io::Result<ObjectId> {
        let tag = doc.get_dictionary(caption).map_err(invalid)?;
        let page = tag
            .get(b"Pg")
            .and_then(Object::as_reference)
            .map_err(invalid)?;
        let [mcid] = items(tag.get(b"K").map_err(invalid)?) else {
            return Err(mismatch());
        };
        let id = mcid.as_i64().map_err(invalid)?;
        if self.page != Some(page) {
            self.index_page(doc, page)?;
        }
        let (resource, form) = self.forms.remove(&id).ok_or_else(mismatch)?;
        let stream = doc
            .get_object(form)
            .and_then(Object::as_stream)
            .map_err(invalid)?;
        let data = stream
            .get_plain_content_with_limit(64 * 1024 * 1024)
            .map_err(invalid)?;
        let content = lopdf::content::Content::decode_strict(&data).map_err(invalid)?;
        let mut draws = content.operations.iter().filter(|op| op.operator == "Do");
        let [Object::Name(name)] = draws.next().ok_or_else(mismatch)?.operands.as_slice() else {
            return Err(mismatch());
        };
        let image = stream
            .dict
            .get_deref(b"Resources", doc)
            .and_then(Object::as_dict)
            .and_then(|d| d.get_deref(b"XObject", doc))
            .and_then(Object::as_dict)
            .and_then(|d| d.get_deref(name, doc))
            .and_then(Object::as_stream)
            .map_err(invalid)?;
        if draws.next().is_some()
            || image.dict.get(b"Subtype").and_then(Object::as_name).ok() != Some(b"Image")
        {
            return Err(mismatch());
        }
        // Do not reserialize positioning, strings or glyph data.
        // Linje Layout draws the photo before any text, so even a caption
        // containing the literal operator name cannot match first.
        let (start, end) = data
            .iter()
            .enumerate()
            .find_map(|(start, byte)| {
                if *byte != b'/' {
                    return None;
                }
                let tail = data[start + 1..].strip_prefix(name.as_slice())?;
                if !tail.first()?.is_ascii_whitespace() {
                    return None;
                }
                let after = tail.trim_ascii_start().strip_prefix(b"Do")?;
                after
                    .first()
                    .is_none_or(u8::is_ascii_whitespace)
                    .then_some((start, data.len() - after.len()))
            })
            .ok_or_else(mismatch)?;
        // PDFKit resolves a Form's content using the page ID as well.
        // Mirror it in the Form's own parent array to avoid collisions
        // between images and unrelated page elements.
        let marker = format!("/Figure << /MCID {id} >> BDC ");
        let marked = [
            &data[..start],
            marker.as_bytes(),
            &data[start..end],
            b" EMC",
            &data[end..],
        ]
        .concat();
        // Renderers can reuse a Form on multiple pages. Give this page
        // its own instance and parent key while sharing the image pixels.
        let mut stream = stream.clone();
        stream.set_plain_content(marked);
        stream.compress().map_err(invalid)?;
        let form = doc.add_object(stream);
        let mut resources = check::inherited(doc, page, b"Resources")
            .ok_or_else(mismatch)?
            .as_dict()
            .map_err(invalid)?
            .clone();
        let mut objects = resources
            .get_deref(b"XObject", doc)
            .and_then(Object::as_dict)
            .map_err(invalid)?
            .clone();
        objects.set(resource, form);
        resources.set("XObject", objects);
        doc.get_dictionary_mut(page)
            .map_err(invalid)?
            .set("Resources", resources);
        let figure = doc.add_object(dictionary! {
            "Type"=>"StructElem", "S"=>"Figure", "Pg"=>page, "P"=>top, "Alt"=>text_string(alt),
            "K"=>dictionary!{"Type"=>"MCR","Stm"=>form,"Pg"=>page,"MCID"=>id}
        });
        self.parents
            .push((form, figure, usize::try_from(id).map_err(invalid)?));
        Ok(figure)
    }

    fn finish(self, doc: &mut Document, root: ObjectId) -> io::Result<()> {
        if self.parents.is_empty() {
            return Ok(());
        }
        let (mut nums, mut key) = parent_entries(doc, root)?;
        for (form, figure, index) in self.parents {
            doc.get_object_mut(form)
                .and_then(Object::as_stream_mut)
                .map_err(invalid)?
                .dict
                .set("StructParents", key);
            let mut entries = vec![Object::Null; index];
            entries.push(figure.into());
            nums.extend([key.into(), Object::Array(entries)]);
            key += 1;
        }
        save_parents(doc, root, nums, key)
    }
}

// Each annotation needs its own parent-tree key, distinct from the page keys.
// Keep the native action, destination and rectangle unchanged.
fn connect_links(
    doc: &mut Document,
    root: ObjectId,
    leaves: &[ObjectId],
    links: Vec<Link>,
) -> io::Result<()> {
    let (mut nums, mut key) = parent_entries(doc, root)?;
    let mut links = links.into_iter().peekable();
    for (number, page) in doc.get_pages() {
        let index = number as usize - 1;
        if !links.peek().is_some_and(|l| l.page == index) {
            continue;
        }
        let annotations = doc
            .get_dictionary(page)
            .and_then(|p| p.get_deref(b"Annots", doc))
            .and_then(Object::as_array)
            .map_err(invalid)?
            .clone();
        doc.get_dictionary_mut(page)
            .map_err(invalid)?
            .set("Tabs", "S");
        for annotation in annotations {
            let id = annotation.as_reference().map_err(invalid)?;
            let dict = doc.get_dictionary_mut(id).map_err(invalid)?;
            if dict.get(b"Subtype").and_then(Object::as_name).ok() != Some(b"Link") {
                continue;
            }
            let link = links
                .next()
                .filter(|l| l.page == index)
                .ok_or_else(mismatch)?;
            let parent = *leaves.get(link.text).ok_or_else(mismatch)?;
            dict.set("StructParent", key);
            dict.set("Contents", text_string(&link.label));
            let id = doc.add_object(dictionary! {
                "Type"=>"StructElem", "S"=>"Link", "P"=>parent, "Pg"=>page,
                "Alt"=>text_string(&link.label),
                "K"=>dictionary!{"Type"=>"OBJR", "Obj"=>id, "Pg"=>page}
            });
            append(doc, parent, id)?;
            nums.extend([Object::Integer(key), Object::Reference(id)]);
            key += 1;
        }
    }
    if links.next().is_some() {
        return Err(mismatch());
    }
    save_parents(doc, root, nums, key)
}

fn parent_entries(doc: &Document, root: ObjectId) -> io::Result<(Vec<Object>, i64)> {
    let tree = doc
        .get_dictionary(root)
        .and_then(|d| d.get_deref(b"ParentTree", doc))
        .and_then(Object::as_dict)
        .map_err(invalid)?;
    let nums = tree
        .get(b"Nums")
        .and_then(Object::as_array)
        .map_err(invalid)?
        .clone();
    let key = nums
        .as_chunks::<2>()
        .0
        .iter()
        .filter_map(|p| p[0].as_i64().ok())
        .max()
        .unwrap_or(-1)
        + 1;
    Ok((nums, key))
}

fn save_parents(doc: &mut Document, root: ObjectId, nums: Vec<Object>, key: i64) -> io::Result<()> {
    let tree = doc.add_object(dictionary! {"Nums"=>nums});
    let root = doc.get_dictionary_mut(root).map_err(invalid)?;
    root.set("ParentTree", tree);
    root.set("ParentTreeNextKey", key);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_running_text_has_one_marker_and_preserves_structured_content() {
        let bytes = b"/Span <</Alt (Page 2)>> BDC EMC
            /Span <</Alt (Formula) /MCID 4>> BDC EMC
            /Span <</Alt (Label) /ActualText (Value)>> BDC EMC
            /Figure <</Alt (Photo)>> BDC EMC";
        let converted = windows_artifacts(bytes).unwrap().unwrap();
        assert!(windows_artifacts(&converted).unwrap().is_none());
        let ops = lopdf::content::Content::decode_strict(&converted)
            .unwrap()
            .operations;
        assert_eq!(ops.len(), 8);
        assert_eq!(ops[0].operands[0].as_name().unwrap(), b"Artifact");
        let props = ops[0].operands[1].as_dict().unwrap();
        assert_eq!(props.len(), 1);
        assert_eq!(
            props.get(b"ActualText").unwrap().as_str().unwrap(),
            b"Page 2"
        );
        let original = lopdf::content::Content::decode_strict(bytes).unwrap();
        for i in [2, 4, 6] {
            assert_eq!(ops[i].operands, original.operations[i].operands);
        }
    }

    fn export(source: &str) -> Document {
        let doc = crate::document::Document::from_markdown(source);
        let blocks = crate::markdown::parse(&doc.text, None);
        let paper = crate::paper::Paper::compose(&doc, &blocks, "", None, Some("nb"));
        let bytes = paper.pdf().unwrap();
        Document::load_mem(&bytes).unwrap()
    }

    fn nodes<'a>(doc: &'a Document, role: &[u8]) -> Vec<&'a Dictionary> {
        doc.objects
            .values()
            .filter_map(|o| o.as_dict().ok())
            .filter(|d| d.get(b"S").and_then(Object::as_name).ok() == Some(role))
            .collect()
    }

    fn parent<'a>(doc: &'a Document, child: &'a Dictionary) -> &'a [u8] {
        child
            .get_deref(b"P", doc)
            .unwrap()
            .as_dict()
            .unwrap()
            .get(b"S")
            .unwrap()
            .as_name()
            .unwrap()
    }

    #[test]
    fn heading_path_tracks_ancestors_across_gaps_and_returns() {
        let mut path = HeadingPath::default();
        let source = [3, 3, 5, 6, 4, 6, 2, 4, 1, 4, 4, 4, 6, 2, 3, 4, 5, 6, 1];
        assert_eq!(
            source.map(|level| path.level(level)),
            [1, 1, 2, 3, 2, 3, 1, 2, 1, 2, 2, 2, 3, 2, 3, 4, 5, 6, 1]
        );
    }

    fn heading_roles(doc: &Document) -> Vec<u8> {
        let root = doc
            .catalog()
            .unwrap()
            .get_deref(b"StructTreeRoot", doc)
            .unwrap()
            .as_dict()
            .unwrap();
        let top = items(root.get(b"K").unwrap())[0].as_reference().unwrap();
        items(doc.get_dictionary(top).unwrap().get(b"K").unwrap())
            .iter()
            .filter_map(|child| {
                let tag = doc.get_dictionary(child.as_reference().unwrap()).unwrap();
                match tag.get(b"S").unwrap().as_name().unwrap() {
                    [b'H', level] => Some(level - b'0'),
                    _ => None,
                }
            })
            .collect()
    }

    #[test]
    fn tagged_pdf_skipped_levels_match_bookmarks_across_pages() {
        let doc = export(
            "### First\n\n##### Deep\n\nText\n\n<!-- linje:pagebreak -->\n\n###### Bottom\n\n##### Peer\n\n## Next\n\n# Last",
        );
        assert_eq!(doc.get_pages().len(), 2);
        let roles = heading_roles(&doc);
        assert_eq!(roles, [1, 2, 3, 2, 1, 1]);
        fn walk(doc: &Document, parent: &Dictionary, depth: u8, levels: &mut Vec<u8>) {
            let mut current = parent.get_deref(b"First", doc);
            while let Ok(entry) = current {
                let entry = entry.as_dict().unwrap();
                levels.push(depth);
                walk(doc, entry, depth + 1, levels);
                current = entry.get_deref(b"Next", doc);
            }
        }
        let mut bookmarks = Vec::new();
        let root = doc
            .catalog()
            .unwrap()
            .get_deref(b"Outlines", &doc)
            .unwrap()
            .as_dict()
            .unwrap();
        walk(&doc, root, 1, &mut bookmarks);
        assert_eq!(roles, bookmarks);
    }

    #[test]
    fn tagged_pdf_front_matter_is_not_a_parent_of_the_first_section() {
        let text = "## First\n\n#### A [link](https://example.org/)\n\n- One\n- Two\n\n#### Peer\n\n## Second";
        let mut doc = crate::document::Document::from_markdown(text);
        doc.settings.title_page.enabled = true;
        doc.settings.title_page.title = "Book".into();
        doc.settings.contents = true;
        doc.settings.contents_title = "Contents of the book ".repeat(8);
        doc.settings.numbered_headings = true;
        let blocks = crate::markdown::parse(&doc.text, None);
        let paper = crate::paper::Paper::compose(&doc, &blocks, "", None, Some("nb"));
        let bytes = paper.pdf().unwrap();
        let pdf = Document::load_mem(&bytes).unwrap();
        assert_eq!(heading_roles(&pdf), [1, 1, 1, 2, 2, 1]);
        assert!(!nodes(&pdf, b"Link").is_empty());
        assert_eq!(nodes(&pdf, b"LI").len(), 2);
        assert_eq!(doc.text, text);
    }

    #[test]
    fn tagged_pdf_inserted_titles_and_contents_are_peers_of_the_next_section() {
        let source = "# Start\n\n## Topic\n\nText\n\n<!-- linje:title 1 -->\n\n<!-- linje:contents -->\n\n#### Detail\n\n#### Peer\n\n<!-- linje:contents local 6 -->\n\n##### Child\n\n<!-- linje:title 1 -->\n\n## Return\n\n<!-- linje:title 1 -->\n\n# End";
        let mut doc = crate::document::Document::from_markdown(source);
        doc.settings.title_mut(1).title = "Inserted".into();
        doc.settings.numbered_headings = true;
        let blocks = crate::markdown::parse(&doc.text, None);
        let paper = crate::paper::Paper::compose(&doc, &blocks, "", None, Some("nb"));
        let pdf = Document::load_mem(&paper.pdf().unwrap()).unwrap();
        assert_eq!(heading_roles(&pdf), [1, 2, 3, 3, 3, 3, 4, 4, 2, 2, 1, 1]);
        assert!(!nodes(&pdf, b"Link").is_empty());
    }

    #[test]
    fn tagged_pdf_labels_display_math_and_preserves_its_text_owner() {
        let doc = export(
            "### Start\n\nInline $x + 1$.\n\n<!-- linje:pagebreak -->\n\n$$ x = 12 $$\n\n[Back](#start)",
        );
        let formulas = nodes(&doc, b"Formula");
        assert_eq!(formulas.len(), 1);
        let formula = formulas[0];
        let label = lopdf::decode_text_string(formula.get(b"Alt").unwrap()).unwrap();
        assert_eq!(label.split_whitespace().collect::<String>(), "x=12");
        assert!(!formula.has(b"ActualText"));
        #[cfg(target_os = "macos")]
        {
            let span_id = formula.get(b"K").unwrap().as_reference().unwrap();
            let span = doc.get_dictionary(span_id).unwrap();
            assert_eq!(span.get(b"S").unwrap().as_name().unwrap(), b"Span");
            assert!(std::ptr::eq(
                span.get_deref(b"P", &doc).unwrap().as_dict().unwrap(),
                formula
            ));
            assert_eq!(
                span.get(b"ActualText").unwrap(),
                formula.get(b"Alt").unwrap()
            );
            let page = doc.get_pages()[&2];
            assert_eq!(span.get(b"Pg").unwrap().as_reference().unwrap(), page);
            let key = doc
                .get_dictionary(page)
                .unwrap()
                .get(b"StructParents")
                .unwrap();
            let root = doc
                .catalog()
                .unwrap()
                .get(b"StructTreeRoot")
                .unwrap()
                .as_reference()
                .unwrap();
            let (parents, _) = parent_entries(&doc, root).unwrap();
            let owner = parents
                .as_chunks::<2>()
                .0
                .iter()
                .find(|pair| pair[0] == *key)
                .unwrap();
            let index = span.get(b"K").unwrap().as_i64().unwrap() as usize;
            assert_eq!(
                owner[1].as_array().unwrap()[index].as_reference().unwrap(),
                span_id
            );
        }
    }

    #[test]
    fn tagged_pdf_groups_nested_list_labels_and_bodies() {
        let doc = export("1. One\n   - Inner\n   - Second\n2. Two\n\nEnd.");
        let lists = nodes(&doc, b"L");
        assert_eq!(lists.len(), 2);
        assert!(lists.iter().any(|list| parent(&doc, list) == b"LBody"));
        for (name, owner) in [("LI", "L"), ("Lbl", "LI"), ("LBody", "LI")] {
            let elements = nodes(&doc, name.as_bytes());
            assert_eq!(elements.len(), 4, "{name}");
            assert!(elements.iter().all(|d| parent(&doc, d) == owner.as_bytes()));
        }
    }

    #[test]
    fn tagged_pdf_table_retains_empty_cells_and_one_header_across_pages() {
        let mut source = String::from("| Navn | Verdi | Enhet |\n| --- | --- | --- |\n");
        for i in 0..85 {
            writeln!(source, "| Rad {i} | | kg |").unwrap();
        }
        let doc = export(&source);
        assert!(doc.get_pages().len() > 1);
        assert_eq!(nodes(&doc, b"Table").len(), 1);
        assert_eq!(nodes(&doc, b"TR").len(), 86);
        let headers = nodes(&doc, b"TH");
        assert_eq!(headers.len(), 3);
        for header in headers {
            assert_eq!(parent(&doc, header), b"TR");
            assert_eq!(
                header
                    .get(b"A")
                    .unwrap()
                    .as_dict()
                    .unwrap()
                    .get(b"Scope")
                    .unwrap()
                    .as_name()
                    .unwrap(),
                b"Column"
            );
        }
        let data = nodes(&doc, b"TD");
        assert_eq!(data.len(), 85 * 3);
        assert!(data.iter().all(|c| parent(&doc, c) == b"TR"));
        assert_eq!(
            data.iter()
                .filter(|c| items(c.get(b"K").unwrap()).is_empty())
                .count(),
            85
        );
    }

    #[test]
    fn tagged_pdf_links_match_annotations_and_parent_tree() {
        let doc = export(
            "# Start\n\n[Blå](https://example.org/blue) and [Red](https://example.org/red).\n\n<!-- linje:pagebreak -->\n\n- [Return](#start)\n- [Missing](#missing)",
        );
        let root = doc
            .catalog()
            .unwrap()
            .get_deref(b"StructTreeRoot", &doc)
            .unwrap()
            .as_dict()
            .unwrap();
        let nums = root
            .get_deref(b"ParentTree", &doc)
            .unwrap()
            .as_dict()
            .unwrap()
            .get(b"Nums")
            .unwrap()
            .as_array()
            .unwrap();
        let links = nodes(&doc, b"Link");
        assert_eq!(links.len(), 3);
        for link in links {
            let objr = link.get(b"K").unwrap().as_dict().unwrap();
            assert_eq!(objr.get(b"Type").unwrap().as_name().unwrap(), b"OBJR");
            let annot = objr.get_deref(b"Obj", &doc).unwrap().as_dict().unwrap();
            let key = annot.get(b"StructParent").unwrap().as_i64().unwrap();
            let owner = nums
                .as_chunks::<2>()
                .0
                .iter()
                .find(|pair| pair[0].as_i64().unwrap() == key)
                .unwrap();
            assert!(std::ptr::eq(
                doc.get_dictionary(owner[1].as_reference().unwrap())
                    .unwrap(),
                link
            ));
            let label = lopdf::decode_text_string(annot.get(b"Contents").unwrap()).unwrap();
            assert_eq!(
                label,
                lopdf::decode_text_string(link.get(b"Alt").unwrap()).unwrap()
            );
            let page = objr.get(b"Pg").unwrap().as_reference().unwrap();
            if label == "Return" {
                assert_eq!(page, doc.get_pages()[&2]);
            } else {
                let action = annot.get_deref(b"A", &doc).unwrap().as_dict().unwrap();
                let uri = action.get_deref(b"URI", &doc).unwrap().as_str().unwrap();
                assert_eq!(
                    label,
                    if uri.ends_with(b"blue") {
                        "Blå"
                    } else {
                        "Red"
                    }
                );
                assert_eq!(page, doc.get_pages()[&1]);
            }
        }
    }
}
