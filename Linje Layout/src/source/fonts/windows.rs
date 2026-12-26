use super::Face;

// Only offer faces that passed Linje's embedding and subsetting checks.
pub(super) fn available() -> Vec<Face> {
    ark_desktop::paper::print_fonts()
        .into_iter()
        .map(|postscript| {
            let family = if postscript.starts_with("TimesNewRoman") {
                "Times New Roman"
            } else if postscript.starts_with("Arial") {
                "Arial"
            } else if postscript.starts_with("PalatinoLinotype") {
                "Palatino Linotype"
            } else if postscript.starts_with("SegoeUI") {
                "Segoe UI"
            } else {
                postscript.split('-').next().unwrap()
            };
            let bold = postscript.contains("Bold");
            Face {
                family: family.into(),
                label: postscript.replace('-', " "),
                italic: postscript.contains("Italic"),
                bold,
                weight: if bold { 0.4 } else { 0. },
                width: 0.,
                postscript,
            }
        })
        .collect()
}
