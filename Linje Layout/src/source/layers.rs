//! Local placement inside a Layers group. Anchors run in reading order.
use super::{MM, measurements, number};

pub const ANCHORS: &[&str] = &[
    "top left",
    "top center",
    "top right",
    "middle left",
    "center",
    "middle right",
    "bottom left",
    "bottom center",
    "bottom right",
];

#[derive(Clone, Copy, Debug, Default)]
pub struct Layer {
    pub horizontal: f64,
    pub vertical: f64,
    pub dx: f64,
    pub dy: f64,
}

impl Layer {
    pub(super) fn set(&mut self, key: &str, value: &str) -> Result<(), String> {
        match key {
            "anchor" => {
                let i =
                    ANCHORS
                        .iter()
                        .position(|&a| a == value)
                        .ok_or(ark_desktop::locale::pick(
                            "Choose an anchor such as top right, center or bottom left.",
                            "Velg et anker som top right, center eller bottom left.",
                        ))?;
                self.horizontal = (i % 3) as f64 / 2.;
                self.vertical = (i / 3) as f64 / 2.;
            }
            "offset" => {
                let signed = |n: &str| match n.trim().strip_prefix('-') {
                    Some(magnitude) => number(magnitude).map(|v| -v * MM),
                    None => number(n).map(|v| v * MM),
                };
                let (x, y) = measurements(value)?;
                self.dx = signed(x)?;
                self.dy = signed(y)?;
            }
            _ => unreachable!(),
        }
        Ok(())
    }
}
