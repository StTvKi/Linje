use super::{PageLayout, Style, tr};
use std::ops::RangeInclusive;

/// Measurements shared by the single-document, batch and project editors.
/// Keep the indices stable for existing Binder drafts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LayoutMeasure {
    Top,
    Bottom,
    Left,
    Right,
    BodySize,
    LineSpacing,
    ParagraphGap,
}

impl LayoutMeasure {
    pub const ALL: [Self; 7] = [
        Self::Top,
        Self::Bottom,
        Self::Left,
        Self::Right,
        Self::BodySize,
        Self::LineSpacing,
        Self::ParagraphGap,
    ];
    pub const MARGINS: &[Self] = Self::ALL.split_at(4).0;
    pub const TYPOGRAPHY: &[Self] = Self::ALL.split_at(4).1;

    pub fn label(self) -> &'static str {
        match self {
            Self::Top => tr("Top", "Topp"),
            Self::Bottom => tr("Bottom", "Bunn"),
            Self::Left => tr("Left", "Venstre"),
            Self::Right => tr("Right", "Høyre"),
            Self::BodySize => tr("Body text", "Brødtekst"),
            Self::LineSpacing => tr("Line spacing", "Linjeavstand"),
            Self::ParagraphGap => tr("Paragraph spacing", "Avsnittsavstand"),
        }
    }

    pub fn range(self) -> RangeInclusive<f64> {
        match self {
            Self::Top | Self::Bottom | Self::Left | Self::Right => 24.0..=134.0,
            Self::BodySize => 8.0..=28.0,
            Self::LineSpacing => 105.0..=220.0,
            Self::ParagraphGap => 0.0..=32.0,
        }
    }

    pub fn suffix(self) -> &'static str {
        if self == Self::LineSpacing {
            " %"
        } else {
            " pt"
        }
    }

    /// Style defaults before adapting inherited margins to the paper size.
    pub fn style_value(self, style: &Style) -> f64 {
        let m = style.measures;
        match self {
            Self::Top => m.top,
            Self::Bottom => m.bottom,
            Self::Left | Self::Right => m.sides,
            Self::BodySize => m.size,
            Self::LineSpacing => m.leading,
            Self::ParagraphGap => m.gap,
        }
    }

    pub fn value(self, layout: &PageLayout) -> Option<f64> {
        match self {
            Self::Top => layout.top,
            Self::Bottom => layout.bottom,
            Self::Left => layout.left,
            Self::Right => layout.right,
            Self::BodySize => layout.body_size,
            Self::LineSpacing => layout.leading_percent,
            Self::ParagraphGap => layout.paragraph_gap,
        }
    }

    pub fn slot(self, layout: &mut PageLayout) -> &mut Option<f64> {
        match self {
            Self::Top => &mut layout.top,
            Self::Bottom => &mut layout.bottom,
            Self::Left => &mut layout.left,
            Self::Right => &mut layout.right,
            Self::BodySize => &mut layout.body_size,
            Self::LineSpacing => &mut layout.leading_percent,
            Self::ParagraphGap => &mut layout.paragraph_gap,
        }
    }
}

impl PageLayout {
    /// Copy only the seven measurements. Other controls, including tracking
    /// and pagination, stay with the receiving document.
    pub fn copy_measures_from(&mut self, source: &Self) {
        for field in LayoutMeasure::ALL {
            *field.slot(self) = field.value(source);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn persisted_indices_and_measurements_agree() {
        let values = [31., 32., 33., 34., 12., 142., 0.];
        let mut layout = PageLayout::default();
        for (index, field) in LayoutMeasure::ALL.into_iter().enumerate() {
            assert_eq!(field as usize, index);
            assert!(field.range().contains(&values[index]));
            *field.slot(&mut layout) = Some(values[index]);
        }
        assert_eq!(
            layout,
            PageLayout {
                top: Some(31.),
                bottom: Some(32.),
                left: Some(33.),
                right: Some(34.),
                body_size: Some(12.),
                leading_percent: Some(142.),
                paragraph_gap: Some(0.),
                ..Default::default()
            }
        );
        assert_eq!(
            LayoutMeasure::ALL.map(|field| field.value(&layout)),
            values.map(Some)
        );
    }

    #[test]
    fn copying_measures_keeps_unrelated_controls_and_clears_inherited_values() {
        let mut target = PageLayout {
            left: Some(44.),
            landscape: true,
            pagination_balance: 1,
            heading_tracking: 20,
            disable_fine_tuning: true,
            ..Default::default()
        };
        let original = target.clone();
        target.copy_measures_from(&PageLayout {
            paragraph_gap: Some(0.),
            body_tracking: 7,
            ..Default::default()
        });
        assert_eq!(
            target,
            PageLayout {
                left: None,
                paragraph_gap: Some(0.),
                ..original
            }
        );
    }
}
