//! A document has one sheet size, in points, shared by every page.
use super::{MM, pair};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Page {
    pub name: &'static str,
    pub width: f64,
    pub height: f64,
}

const fn mm(name: &'static str, w: f64, h: f64) -> Page {
    Page {
        name,
        width: w * MM,
        height: h * MM,
    }
}

pub const PAPERS: &[Page] = &[
    mm("A4", 210., 297.),
    mm("A3", 297., 420.),
    mm("A5", 148., 210.),
    mm("A6", 105., 148.),
    mm("A2", 420., 594.),
    mm("A1", 594., 841.),
    mm("A0", 841., 1189.),
    mm("B5", 176., 250.),
    mm("Letter", 215.9, 279.4),
    mm("Legal", 215.9, 355.6),
    mm("Tabloid", 279.4, 431.8),
];
pub const ORIENTATIONS: &[&str] = &["portrait", "landscape"];

impl Default for Page {
    fn default() -> Self {
        PAPERS[0]
    }
}

impl Page {
    pub(super) fn parse(value: &str) -> Result<Self, String> {
        if let Some(page) = PAPERS.iter().find(|p| p.name.eq_ignore_ascii_case(value)) {
            return Ok(*page);
        }
        let (width, height) = pair(value).map_err(|_| {
            ark_desktop::locale::pick(
                "Choose a paper size such as A4, Letter or 150, 150 in mm.",
                "Velg et papirformat som A4, Letter eller 150, 150 i mm.",
            )
        })?;
        if width.min(height) < 40. * MM || width.max(height) > 4. * width.min(height) {
            return Err(ark_desktop::locale::pick("Use paper sides from 40 to 1000 mm, with the long side at most four times the short side.", "Bruk sidelengder fra 40 til 1000 mm. Langsiden kan være høyst fire ganger så lang som kortsiden.").into());
        }
        Ok(Page {
            name: "Custom",
            width,
            height,
        })
    }

    pub fn oriented(mut self, landscape: Option<bool>) -> Self {
        if landscape.is_some_and(|wide| wide != (self.width > self.height)) {
            std::mem::swap(&mut self.width, &mut self.height);
        }
        self
    }

    pub fn dimensions(self) -> String {
        let mm = |p: f64| (p / MM * 100.).round() / 100.;
        format!("{} × {} mm", mm(self.width), mm(self.height))
    }

    pub fn check_margin(self, margin: f64) -> Result<(), String> {
        if 2. * margin >= self.width.min(self.height) {
            Err(ark_desktop::tr_format!(
                "Reduce the margin to less than half the shorter side of {} paper.",
                "Reduser margen til mindre enn halvparten av kortsiden på {}.",
                self.dimensions()
            ))
        } else {
            Ok(())
        }
    }
}
