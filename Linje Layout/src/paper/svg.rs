//! A self-contained SVG of one measured page, in the same top-left point coordinates.
use super::*;
use base64::{Engine, engine::general_purpose::STANDARD};
use std::{fmt::Write, io};

mod text;

fn xml(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\t' | '\n' | '\r' => out.push(ch),
            '\u{fffe}' | '\u{ffff}' | '\0'..='\u{1f}' => out.push('\u{fffd}'),
            _ => out.push(ch),
        }
    }
    out
}

fn hex([r, g, b]: Color) -> String {
    format!("#{r:02x}{g:02x}{b:02x}")
}

fn geometry(r: Rect, shape: Shape, radius: f64) -> String {
    let Rect { x, y, w, h } = r;
    match shape {
        Shape::Rectangle => format!(
            r#"rect x="{x:.4}" y="{y:.4}" width="{w:.4}" height="{h:.4}" rx="{:.4}""#,
            radius.max(0.)
        ),
        Shape::Ellipse | Shape::Circle => format!(
            r#"ellipse cx="{:.4}" cy="{:.4}" rx="{:.4}" ry="{:.4}""#,
            x + w / 2.,
            y + h / 2.,
            w / 2.,
            h / 2.
        ),
        _ => {
            let mut points = String::new();
            for &(u, v) in shape.vertices() {
                write!(points, "{:.4},{:.4} ", x + w * u, y + h * v).unwrap();
            }
            format!(r#"polygon points="{points}""#)
        }
    }
}

fn rotate(out: &mut String, r: Rect, degrees: f64) {
    write!(
        out,
        r#"<g transform="rotate({degrees} {:.4} {:.4})">"#,
        r.x + r.w * 0.5,
        r.y + r.h * 0.5
    )
    .unwrap();
}

fn decoration(out: &mut String, id: usize, f: &Frame, r: Rect, contour: &str) {
    if let Some([a, b]) = f.art.gradient {
        write!(out,r##"<defs><linearGradient id="grad{id}"><stop stop-color="{}"/><stop offset="1" stop-color="{}"/></linearGradient></defs><{contour} fill="url(#grad{id})"/>"##, hex(a), hex(b)).unwrap();
    } else if let Some(fill) = f.fill {
        write!(out, r#"<{contour} fill="{}"/>"#, hex(fill)).unwrap();
    }
    f.art.draw(r, |color, path| {
        write!(out, r#"<path fill="{}" d=""#, hex(color)).unwrap();
        for segment in path {
            match *segment {
                Segment::Move(x, y) => write!(out, "M{x:.4} {y:.4}"),
                Segment::Line(x, y) => write!(out, "L{x:.4} {y:.4}"),
                Segment::Curve([x1, y1, x2, y2, x, y]) => {
                    write!(out, "C{x1:.4} {y1:.4} {x2:.4} {y2:.4} {x:.4} {y:.4}")
                }
                Segment::Close => out.write_char('Z'),
            }
            .unwrap();
        }
        out.push_str("\"/>");
    });
    let d = f.decoration;
    if let Some(color) = d.accent {
        let inset = d.border_width.unwrap_or_default();
        let inner = Rect {
            x: r.x + inset,
            y: r.y + inset,
            w: r.w - 2. * inset,
            h: r.h - 2. * inset,
        };
        let w = d.accent_width.unwrap_or(4. * MM);
        let stripe = match d.accent_side {
            Side::Left => Rect { w, ..inner },
            Side::Right => Rect {
                x: inner.x + inner.w - w,
                w,
                ..inner
            },
            Side::Top => Rect { h: w, ..inner },
            Side::Bottom => Rect {
                y: inner.y + inner.h - w,
                h: w,
                ..inner
            },
        };
        let clip = geometry(inner, Shape::Rectangle, f.corner_radius() - inset);
        let stripe = geometry(stripe, Shape::Rectangle, 0.);
        write!(out,r#"<clipPath id="accent{id}"><{clip}/></clipPath><{stripe} clip-path="url(#accent{id})" fill="{}"/>"#,hex(color)).unwrap();
    }
    let fallback = (f.shape != Shape::Rectangle && f.fill.is_none())
        .then(|| if f.dark_background() { WHITE } else { NAVY });
    if let Some(color) = d.border.or(fallback) {
        // Clip the outer half of the stroke. The whole border is inside the box.
        let w = d.border_width.unwrap_or(0.5 * MM);
        write!(
            out,
            r#"<{contour} fill="none" stroke="{}" stroke-width="{:.4}""#,
            hex(color),
            2. * w
        )
        .unwrap();
        dash(out, d.border_style, w);
        out.push_str("/>");
    }
}

fn dash(out: &mut String, style: BorderStyle, width: f64) {
    match style {
        BorderStyle::Dashed => write!(
            out,
            r#" stroke-dasharray="{:.4} {:.4}""#,
            4. * width,
            2.5 * width
        )
        .unwrap(),
        BorderStyle::Dotted => write!(
            out,
            r#" stroke-linecap="round" stroke-dasharray="0 {:.4}""#,
            2.5 * width
        )
        .unwrap(),
        BorderStyle::Solid => {}
    }
}

#[cfg(target_os = "macos")]
fn png(photo: &photos::Photo) -> io::Result<Vec<u8>> {
    // ImageIO may supply padded rows, BGRA or grayscale. Normalize before encoding.
    use image::{ImageEncoder, codecs::png::PngEncoder};
    let w = photo.image.width();
    let h = photo.image.height();
    let mut canvas = CGContext::create_bitmap_context(
        None,
        w,
        h,
        8,
        w * 4,
        &CGColorSpace::create_device_rgb(),
        1,
    );
    canvas.draw_image(
        CGRect::new(&CGPoint::new(0., 0.), &CGSize::new(w as f64, h as f64)),
        &photo.image,
    );
    let pixels = canvas.data();
    for p in pixels.as_chunks_mut::<4>().0 {
        let alpha = p[3] as u32;
        if (1..255).contains(&alpha) {
            for c in &mut p[..3] {
                *c = ((*c as u32 * 255 + alpha / 2) / alpha).min(255) as u8;
            }
        }
    }
    let mut data = Vec::new();
    PngEncoder::new(&mut data)
        .write_image(pixels, w as u32, h as u32, image::ExtendedColorType::Rgba8)
        .map_err(io::Error::other)?;
    Ok(data)
}

#[cfg(windows)]
fn png(photo: &photos::Photo) -> io::Result<Vec<u8>> {
    ark_desktop::assets::bitmap_png(&photo.image)
}

fn image(
    out: &mut String,
    id: usize,
    f: &Frame,
    photo: &photos::Photo,
    images: &mut HashMap<String, usize>,
) -> io::Result<()> {
    let inset = f.safe_insets();
    let w = f.rect.w - inset.left - inset.right;
    let h = photo.height;
    let x = f.rect.x + inset.left;
    let y = f.rect.y + photo.top + photo.offset;
    let (pw, ph) = (photo.image.width() as f64, photo.image.height() as f64);
    let scale = if f.image.cover {
        (w / pw).max(h / ph)
    } else {
        (w / pw).min(h / ph)
    };
    let bounds = geometry(Rect { x, y, w, h }, Shape::Rectangle, 0.);
    let left = x + (w - pw * scale) * f.align;
    let top = y + (h - ph * scale) * 0.5;
    let key = f.image.file.as_ref().unwrap().1.clone();
    let asset = match images.entry(key) {
        std::collections::hash_map::Entry::Occupied(e) => *e.get(),
        std::collections::hash_map::Entry::Vacant(e) => {
            write!(out,r#"<defs><image id="photo{id}" width="{pw}" height="{ph}" xlink:href="data:image/png;base64,"#).unwrap();
            STANDARD.encode_string(png(photo)?, out);
            out.push_str("\"/></defs>");
            *e.insert(id)
        }
    };
    write!(out,r##"<clipPath id="crop{id}"><{bounds}/></clipPath><g clip-path="url(#crop{id})"><use xlink:href="#photo{asset}" transform="translate({left:.4} {top:.4}) scale({scale})">"##).unwrap();
    if let Some(alt) = &f.image.alt {
        write!(out, "<title>{}</title>", xml(alt)).unwrap();
    }
    out.push_str("</use></g>");
    Ok(())
}

impl Paper {
    pub(super) fn svg(&self, page: usize) -> io::Result<Vec<u8>> {
        let (w, h) = (self.sheet.width, self.sheet.height);
        let mut out = format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="{:.4}mm" height="{:.4}mm" viewBox="0 0 {w:.4} {h:.4}">
<rect width="100%" height="100%" fill="white"/>
"#,
            w / MM,
            h / MM
        );
        let mut images = HashMap::new();
        for (i, b) in self.blocks.iter().filter(|b| b.page == page).enumerate() {
            let f = &b.frame;
            let r = f.shape_rect();
            write!(out, r#"<g opacity="{}">"#, f.opacity).unwrap();
            if let Some(style) = f.line_style {
                if let Some(fill) = f.fill {
                    let y = r.y + r.h / 2.;
                    write!(out,r#"<line x1="{:.4}" x2="{:.4}" y1="{y:.4}" y2="{y:.4}" stroke="{}" stroke-width="{:.4}""#,r.x,r.x+r.w,hex(fill),r.h).unwrap();
                    dash(&mut out, style, r.h);
                    out.push_str("/>");
                }
                out.push_str("</g>\n");
                continue;
            }
            if let Some((rect, color)) = f.cell_background {
                write!(
                    out,
                    r#"<{} fill="{}"/>"#,
                    geometry(rect, Shape::Rectangle, 0.),
                    hex(color)
                )
                .unwrap();
            }
            rotate(&mut out, r, f.rotation);
            let contour = geometry(r, f.shape, f.corner_radius());
            write!(
                out,
                r#"<clipPath id="box{i}"><{contour}/></clipPath><g clip-path="url(#box{i})">"#
            )
            .unwrap();
            decoration(&mut out, i, f, r, &contour);
            if let Some(photo) = &b.photo {
                image(&mut out, i, f, photo, &mut images)?;
            }
            if !b.lines.is_empty() {
                rotate(&mut out, f.rect.inset(&f.insets()), f.text_rotation);
                text::draw(&mut out, self, b)?;
                out.push_str("</g>");
            }
            out.push_str("</g></g></g>\n");
        }
        out.push_str("</svg>\n");
        Ok(out.into_bytes())
    }
}
