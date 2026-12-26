//! Explicit widths reserve space even when the corresponding color is absent.
//! Automatic stroke widths are paint only and belong to the renderer.
use super::{Color, color, length};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum BorderStyle {
    Solid,
    Dashed,
    Dotted,
}

impl BorderStyle {
    pub(super) fn parse(value: &str) -> Result<Self, String> {
        match value {
            "solid" => Ok(Self::Solid),
            "dashed" => Ok(Self::Dashed),
            "dotted" => Ok(Self::Dotted),
            _ => Err(ark_desktop::locale::pick(
                "Choose solid, dashed or dotted.",
                "Velg solid, dashed eller dotted.",
            )
            .into()),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Side {
    Left,
    Right,
    Top,
    Bottom,
}

#[derive(Clone, Copy, Debug)]
pub struct Decoration {
    pub border: Option<Color>,
    pub border_width: Option<f64>,
    pub border_style: BorderStyle,
    pub accent: Option<Color>,
    pub accent_width: Option<f64>,
    pub accent_side: Side,
}

impl Default for Decoration {
    fn default() -> Self {
        Self {
            border: None,
            border_width: None,
            border_style: BorderStyle::Solid,
            accent: None,
            accent_width: None,
            accent_side: Side::Left,
        }
    }
}

pub struct Insets {
    pub left: f64,
    pub right: f64,
    pub top: f64,
    pub bottom: f64,
}

impl Decoration {
    pub fn insets(self, pad: f64) -> Insets {
        let edge = pad + self.border_width.unwrap_or_default();
        let mut inset = Insets {
            left: edge,
            right: edge,
            top: edge,
            bottom: edge,
        };
        if let Some(width) = self.accent_width {
            let side = match self.accent_side {
                Side::Left => &mut inset.left,
                Side::Right => &mut inset.right,
                Side::Top => &mut inset.top,
                Side::Bottom => &mut inset.bottom,
            };
            *side += width;
        }
        inset
    }

    pub(super) fn set(&mut self, key: &str, value: &str) -> Result<(), String> {
        match key {
            "border" | "accent" => {
                let paint = if value == "none" {
                    None
                } else {
                    Some(color(value)?)
                };
                if key == "border" {
                    self.border = paint;
                } else {
                    self.accent = paint;
                }
            }
            "border width" => self.border_width = length(value)?,
            "accent width" => self.accent_width = length(value)?,
            "border style" => self.border_style = BorderStyle::parse(value)?,
            "accent side" => {
                self.accent_side = match value {
                    "left" => Side::Left,
                    "right" => Side::Right,
                    "top" => Side::Top,
                    "bottom" => Side::Bottom,
                    _ => {
                        return Err(ark_desktop::locale::pick(
                            "Choose left, right, top or bottom for accent side.",
                            "Velg left, right, top eller bottom for accent side.",
                        )
                        .into());
                    }
                }
            }
            _ => unreachable!(),
        }
        Ok(())
    }
}
