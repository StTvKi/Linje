//! One measured page per output. Rendering errors must never become preview placeholders.
use super::*;
use ark_desktop::locale::pick as tr;
use image::{
    ImageEncoder,
    codecs::{jpeg::JpegEncoder, png::PngEncoder, webp::WebPEncoder},
};
use std::io;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ImageFormat {
    Png,
    Jpeg,
    Webp,
    Svg,
}

impl ImageFormat {
    pub fn extension(self) -> &'static str {
        match self {
            Self::Png => "png",
            Self::Jpeg => "jpg",
            Self::Webp => "webp",
            Self::Svg => "svg",
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Self::Png => "PNG",
            Self::Jpeg => "JPEG",
            Self::Webp => "WebP",
            Self::Svg => "SVG",
        }
    }
}

impl Paper {
    pub fn check_image(&self, page: usize) -> io::Result<()> {
        self.check_export()?;
        if page >= self.pages || (self.blocks.is_empty() && self.pages <= 1) {
            return Err(io::Error::other(tr(
                "Choose a page with content.",
                "Velg en side med innhold.",
            )));
        }
        Ok(())
    }

    // Keep within the Windows PDF renderer's limits on both platforms.
    pub fn pixel_height(&self, width: u32) -> u32 {
        (width as f64 * self.sheet.height / self.sheet.width).round() as u32
    }
    pub fn max_image_width(&self) -> u32 {
        let mut max = 8192u32;
        let ratio = self.sheet.width / self.sheet.height;
        max = max
            .min((8192. * ratio).floor() as u32)
            .min((16_777_216. * ratio).sqrt().floor() as u32);
        while max * self.pixel_height(max) > 16_777_216 {
            max -= 1;
        }
        max
    }

    pub fn image_bytes(&self, format: ImageFormat, page: usize, width: u32) -> io::Result<Vec<u8>> {
        self.check_image(page)?;
        if format == ImageFormat::Svg {
            return self.svg(page);
        }
        if !(64..=self.max_image_width()).contains(&width) {
            return Err(io::Error::other(tr(
                "Choose a smaller image size.",
                "Velg en mindre bildestørrelse.",
            )));
        }
        let height = self.pixel_height(width);
        let rgb = self.raster_page(page, width, height)?;
        let mut bytes = Vec::new();
        let kind = image::ExtendedColorType::Rgb8;
        match format {
            ImageFormat::Png => PngEncoder::new(&mut bytes).write_image(&rgb, width, height, kind),
            ImageFormat::Jpeg => {
                JpegEncoder::new_with_quality(&mut bytes, 95).write_image(&rgb, width, height, kind)
            }
            ImageFormat::Webp => {
                WebPEncoder::new_lossless(&mut bytes).write_image(&rgb, width, height, kind)
            }
            ImageFormat::Svg => unreachable!(),
        }
        .map_err(io::Error::other)?;
        Ok(bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn image_formats_match_preview_and_reject_invalid_jobs() {
        let p = Paper::layout(crate::EXAMPLE);
        let width = 420;
        let preview = p.preview_page(0, width as usize);
        assert_eq!(
            preview.resolution(),
            [width as usize, p.pixel_height(width) as usize]
        );
        assert!(preview.pixels().iter().all(|pixel| pixel.a() == 255));
        for (f, kind) in [
            (ImageFormat::Png, image::ImageFormat::Png),
            (ImageFormat::Jpeg, image::ImageFormat::Jpeg),
            (ImageFormat::Webp, image::ImageFormat::WebP),
        ] {
            let bytes = p.image_bytes(f, 0, width).unwrap();
            assert_eq!(image::guess_format(&bytes).unwrap(), kind);
            let rgb = image::load_from_memory(&bytes).unwrap().into_rgb8();
            assert_eq!(rgb.dimensions(), (width, p.pixel_height(width)));
            let reference: Vec<_> = preview
                .pixels()
                .iter()
                .flat_map(|c| [c.r(), c.g(), c.b()])
                .collect();
            let diff = rgb
                .as_raw()
                .iter()
                .zip(&reference)
                .map(|(a, b)| a.abs_diff(*b) as usize)
                .sum::<usize>();
            assert!(
                diff <= if f == ImageFormat::Jpeg {
                    reference.len() * 4
                } else {
                    0
                },
                "{f:?} differs from preview by {diff} across {} color channels",
                reference.len()
            );
            assert!(p.image_bytes(f, 1, width).is_err());
            assert!(p.image_bytes(f, 0, u32::MAX).is_err());
        }
        for f in [ImageFormat::Png, ImageFormat::Svg] {
            assert!(Paper::layout("").image_bytes(f, 0, width).is_err());
            assert!(
                Paper::layout("Box\n  fill: bogus\n\nOops")
                    .image_bytes(f, 0, width)
                    .is_err()
            );
            let mut p = Paper::layout("# Pending");
            p.pending = Some(1);
            assert!(p.image_bytes(f, 0, width).is_err());
        }
    }

    #[test]
    fn svg_contains_real_geometry_and_styled_text_from_only_the_requested_page() {
        let design = Paper::layout(include_str!("../../tests/fixtures/ShapeEdits.layout"));
        let xml = String::from_utf8(design.image_bytes(ImageFormat::Svg, 0, 0).unwrap()).unwrap();
        for tag in [
            "<ellipse ",
            "<polygon ",
            "rotate(15 ",
            "opacity=\"0.85\"",
            ">Aa</tspan>",
        ] {
            assert!(xml.contains(tag), "{tag}");
        }
        assert!(!xml.contains("data:image/"));
        let src = format!(
            "Defaults\n  mode: flow\n\nBox\n\n# First & **only**\n\n{}\n\n## Siste Øy",
            "Æøå **ord** og tekst i en lang historie. ".repeat(880)
        );
        let paper = Paper::layout(&src);
        assert!(paper.pages > 2);
        let svg =
            |n| String::from_utf8(paper.image_bytes(ImageFormat::Svg, n, 0).unwrap()).unwrap();
        let first = svg(0);
        let last = svg(paper.pages - 1);
        assert!(first.contains("First &amp;") && !first.contains("Siste Øy"));
        assert!(!last.contains("First") && last.contains("Siste Øy"));
        assert!(last.contains("textLength="));
    }
}
