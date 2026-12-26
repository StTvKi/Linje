//! Flat groups of independent boxes. All distances are in points after parsing.
use super::*;

#[derive(Clone, Copy, Debug)]
enum Width {
    Fixed(f64),
    Percent(f64),
    Share(f64),
}

impl Width {
    fn parse(value: &str, list: bool) -> Result<Self, String> {
        let value = value.trim();
        let positive = |s: &str| {
            number(s).ok().filter(|n| *n > 0.).ok_or_else(|| {
                ark_desktop::tr_format!(
                    "Invalid width '{value}'. Use a positive value or auto.",
                    "Ugyldig bredde «{value}». Bruk en positiv verdi eller auto."
                )
            })
        };
        if value == "auto" {
            Ok(Self::Share(1.))
        } else if let Some(mm) = value.strip_suffix("mm") {
            Ok(Self::Fixed(positive(mm)? * MM))
        } else if let Some(percent) = value.strip_suffix('%') {
            let n = positive(percent)?;
            if n > 100. {
                return Err(ark_desktop::locale::pick(
                    "A percentage width cannot exceed 100%.",
                    "Bredden kan ikke overstige 100 %.",
                )
                .into());
            }
            Ok(Self::Percent(n))
        } else if list {
            Ok(Self::Share(positive(value)?))
        } else {
            // Retain the existing meaning of a box's singular width.
            Ok(Self::Fixed(positive(value)? * MM))
        }
    }
}

/// Percentages refer to the full space between gaps, independent of order.
/// Fixed values and percentages reserve space before weights divide the rest.
fn distribute(total: f64, gap: f64, widths: &[Width]) -> Result<Vec<f64>, String> {
    let available = total - gap * widths.len().saturating_sub(1) as f64;
    if available <= 0. {
        return Err(ark_desktop::locale::pick(
            "The gaps use all the row width. Reduce gap or remove a box.",
            "Mellomrommene fyller raden. Reduser gap eller fjern en boks.",
        )
        .into());
    }
    let mut remaining = available;
    let mut shares = 0.;
    let mut sizes = Vec::with_capacity(widths.len());
    for &width in widths {
        let reserved = match width {
            Width::Fixed(w) => w,
            Width::Percent(p) => available * p / 100.,
            Width::Share(n) => {
                shares += n;
                0.
            }
        };
        remaining -= reserved;
        sizes.push(reserved);
    }
    if remaining < -1e-7 {
        return Err(ark_desktop::tr_format!(
            "Box widths exceed the {:.2} mm available after gaps.",
            "Boksene er bredere enn de {:.2} mm som er igjen etter mellomrom.",
            available / MM
        ));
    }
    if shares > 0. && remaining <= 1e-7 {
        return Err(ark_desktop::locale::pick(
            "No width left for flexible boxes. Reduce fixed widths, percentages or gaps.",
            "Ingen plass til fleksible bokser. Reduser faste bredder, prosenter eller mellomrom.",
        )
        .into());
    }
    for (size, width) in sizes.iter_mut().zip(widths) {
        if let Width::Share(n) = width {
            *size = remaining * (n / shares);
        }
    }
    Ok(sizes)
}

pub(super) struct Cell {
    pub spec: Spec,
    width: Option<(usize, Width)>,
    layer: Layer,
}

impl Cell {
    fn property(&mut self, line: usize, key: &str, value: &str) -> Result<(), String> {
        match key {
            "at" | "x" | "y" | "margin" | "space" => Err(ark_desktop::tr_format!(
                "Set '{key}' on the Row. It positions its boxes.",
                "Angi «{key}» på Row for å plassere boksene."
            )),
            "width" | "weight" | "size" => {
                let width = match key {
                    "weight" => {
                        let weight = number(value)?;
                        if weight <= 0. {
                            return Err(ark_desktop::locale::pick(
                                "Use a positive weight, such as 2.",
                                "Bruk en positiv vekt, for eksempel 2.",
                            )
                            .into());
                        }
                        Width::Share(weight)
                    }
                    "size" => {
                        self.spec.options.set(key, value, false)?;
                        self.spec
                            .options
                            .width
                            .map_or(Width::Share(1.), Width::Fixed)
                    }
                    _ => Width::parse(value, false)?,
                };
                self.width = Some((line, width));
                Ok(())
            }
            _ => self.spec.options.set(key, value, false),
        }
    }
}

pub struct GroupSpec {
    pub(super) layers: bool,
    pub(super) line: usize,
    pub(super) options: Options,
    gap: f64,
    widths: Option<(usize, Vec<Width>)>,
    pub(super) cells: Vec<Cell>,
}

impl GroupSpec {
    pub(super) fn name(&self) -> &'static str {
        if self.layers { "Layers" } else { "Row" }
    }
    pub(super) fn new(line: usize, defaults: &Options, layers: bool) -> Self {
        Self {
            line,
            options: Options {
                fill_set: false,
                ..defaults.clone()
            },
            layers,
            gap: defaults.gap,
            widths: None,
            cells: Vec::new(),
        }
    }

    pub(super) fn property(&mut self, line: usize, key: &str, value: &str) -> Result<(), String> {
        if let Some(cell) = self.cells.last_mut() {
            if self.layers {
                match key {
                    "anchor" | "offset" => return cell.layer.set(key, value),
                    "weight" | "at" | "x" | "y" | "margin" | "space" => {
                        return Err(ark_desktop::tr_format!(
                            "Use width, anchor and offset instead of '{key}' inside Layers.",
                            "Bruk width, anchor og offset i stedet for «{key}» i Layers."
                        ));
                    }
                    _ => {}
                }
            }
            return cell.property(line, key, value);
        }
        match key {
            "widths" | "gap" if self.layers => Err(ark_desktop::tr_format!(
                "Use '{key}' on a Row instead of Layers.",
                "Bruk «{key}» på Row i stedet for Layers."
            )),
            "widths" => {
                if let Some((first, _)) = &self.widths {
                    return Err(ark_desktop::tr_format!(
                        "Row widths are already set on line {first}.",
                        "Radbreddene er allerede angitt på linje {first}."
                    ));
                }
                let list = value
                    .split(',')
                    .map(|v| Width::parse(v, true))
                    .collect::<Result<_, _>>()?;
                self.widths = Some((line, list));
                Ok(())
            }
            "gap" => {
                self.gap = number(value)? * MM;
                Ok(())
            }
            "columns" => Err(ark_desktop::locale::pick(
                "Use columns inside a Box. Add another Box for an independent story.",
                "Bruk columns inne i en Box. Legg til en ny Box for en separat tekst.",
            )
            .into()),
            _ => self.options.set(key, value, false),
        }
    }

    pub(super) fn add_box(&mut self, line: usize) {
        // Geometry belongs to the group. Text and appearance are inherited by each box.
        let options = Options {
            x: None,
            y: None,
            width: None,
            height: None,
            fill_set: false,
            ..self.options.clone()
        };
        self.cells.push(Cell {
            spec: Spec::new(line, options),
            width: None,
            layer: Layer::default(),
        });
    }

    pub(super) fn resolve(self, bottom: Option<f64>, page: Page) -> Result<Group, Issue> {
        let error = |message| Issue {
            line: self.line,
            message,
        };
        if self.cells.is_empty() {
            return Err(error(ark_desktop::tr_format!(
                "Add at least one Box before End {}.",
                "Legg til minst én Box før End {}.",
                self.name()
            )));
        }
        let rect = self.options.bounds(bottom, page).map_err(error)?;
        if self.layers {
            let mut frames = Vec::with_capacity(self.cells.len());
            for cell in self.cells {
                let w = match cell.width.map(|(_, width)| width) {
                    Some(Width::Percent(percent)) => rect.w * percent / 100.,
                    Some(Width::Fixed(mm)) => mm,
                    _ => rect.w,
                };
                let height = cell.spec.options.height;
                let h = height.unwrap_or(if cell.spec.options.line_style.is_some() {
                    0.5 * MM
                } else {
                    rect.h
                });
                let x = rect.x + (rect.w - w) * cell.layer.horizontal + cell.layer.dx;
                if x < rect.x - 0.001 || x + w > rect.x + rect.w + 0.001 || h > rect.h + 0.001 {
                    return Err(Issue {
                        line: cell.spec.line,
                        message:
                            ark_desktop::locale::pick("Box exceeds Layers bounds. Check width, height, anchor and offset.", "Boksen går utenfor Layers. Sjekk bredde, høyde, forankring og forskyvning.")
                                .into(),
                    });
                }
                let mut frame =
                    cell.spec
                        .frame(Rect { x, w, h, ..rect }, height.is_none(), page)?;
                frame.layer = Some(cell.layer);
                frames.push(frame);
            }
            return Ok(Group {
                line: self.line,
                rect,
                auto_height: self.options.height.is_none(),
                frames,
            });
        }
        let count = self.cells.len();
        let (mut line, mut widths) = self
            .widths
            .unwrap_or_else(|| (self.line, vec![Width::Share(1.); count]));
        if widths.len() != count {
            return Err(Issue {
                line,
                message: ark_desktop::tr_format!(
                    "Row has {count} boxes and {} width entries. Give each box one entry or omit widths.",
                    "Raden har {count} bokser og {} bredder. Angi én bredde per boks eller utelat widths.",
                    widths.len()
                ),
            });
        }
        for (slot, cell) in widths.iter_mut().zip(&self.cells) {
            if let Some((at, override_width)) = cell.width {
                *slot = override_width;
                line = at;
            }
        }
        let sizes =
            distribute(rect.w, self.gap, &widths).map_err(|message| Issue { line, message })?;
        let mut frames = Vec::with_capacity(count);
        let mut x = rect.x;
        for (cell, w) in self.cells.into_iter().zip(sizes) {
            let height = cell.spec.options.height;
            let h = height.unwrap_or(rect.h);
            if h > rect.h + 0.001 {
                return Err(Issue {
                    line: cell.spec.line,
                    message: ark_desktop::tr_format!(
                        "Box height exceeds the {:.2} mm available in this row.",
                        "Boksen er høyere enn de {:.2} mm som er tilgjengelige i raden.",
                        rect.h / MM
                    ),
                });
            }
            let auto = self.options.height.is_none() && height.is_none();
            // A shape with its own paint leaves the row visible around it.
            // Without an override, the row color still fills the shape itself.
            let local_fill = cell.spec.options.fill_set;
            let mut frame = cell.spec.frame(Rect { x, w, h, ..rect }, auto, page)?;
            if (frame.shape != Shape::Rectangle || frame.rotation != 0.)
                && local_fill
                && self.options.fill_set
            {
                frame.cell_background = self
                    .options
                    .fill
                    .map(|color| (Rect { x, w, ..rect }, color));
            }
            frames.push(frame);
            x += w + self.gap;
        }
        Ok(Group {
            line: self.line,
            rect,
            auto_height: self.options.height.is_none(),
            frames,
        })
    }
}
