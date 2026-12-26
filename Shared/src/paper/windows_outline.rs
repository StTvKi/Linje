use super::Bookmark;
use krilla::{
    destination::XyzDestination,
    geom::Point,
    outline::{Outline, OutlineNode},
};

pub fn install(doc: &mut krilla::Document, headings: &[Bookmark]) {
    if headings.is_empty() {
        return;
    }
    let mut root = Outline::new();
    for child in children(&mut headings.iter().peekable(), 0) {
        root.push_child(child);
    }
    doc.set_outline(root);
}

fn children<'a>(
    pending: &mut std::iter::Peekable<impl Iterator<Item = &'a Bookmark>>,
    parent_level: usize,
) -> Vec<OutlineNode> {
    let mut result = Vec::new();
    while let Some(heading) = pending.next_if(|heading| heading.level > parent_level) {
        let nested = children(pending, heading.level);
        let mut node = OutlineNode::new(
            heading.title.clone(),
            XyzDestination::new(
                heading.page,
                Point::from_xy(heading.x as f32, heading.y as f32),
            ),
        );
        for child in nested {
            node.push_child(child);
        }
        result.push(node);
    }
    result
}
