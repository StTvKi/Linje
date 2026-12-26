//! CPU-only PDF rasterization for Windows stdio servers. Keep Windows.Data.Pdf
//! out of the process, including when a preview is the last call before EOF.
use hayro::{RenderCache, RenderSettings, hayro_syntax::page::Page, vello_cpu};
use std::io;

pub(crate) fn valid_size((w, h): (u32, u32)) -> bool {
    (1..=8192).contains(&w) && (1..=8192).contains(&h) && w * h <= 16 * 1024 * 1024
}

pub(crate) fn render(page: &Page<'_>, (w, h): (u32, u32)) -> io::Result<vello_cpu::Pixmap> {
    let (x, y) = page.render_dimensions();
    let x_scale = w as f32 / x;
    let y_scale = h as f32 / y;
    if !valid_size((w, h))
        || !x_scale.is_finite()
        || !y_scale.is_finite()
        || x_scale <= 0.
        || y_scale <= 0.
    {
        return Err(io::Error::other("Invalid or oversized PDF page."));
    }
    let settings = RenderSettings {
        x_scale,
        y_scale,
        width: Some(w as u16),
        height: Some(h as u16),
        bg_color: vello_cpu::color::palette::css::WHITE,
    };
    Ok(hayro::render(
        page,
        &RenderCache::new(),
        &Default::default(),
        &settings,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use hayro::hayro_syntax::Pdf;
    use lopdf::{Document, Stream, dictionary};

    #[test]
    fn page_pixels_have_pdf_orientation_white_background_and_exact_size() {
        let mut doc = Document::new();
        let pages = doc.new_object_id();
        let contents = doc.add_object(Stream::new(
            dictionary! {},
            b"1 0 0 rg 0 0 50 50 re f".to_vec(),
        ));
        let page = doc.add_object(dictionary! {
            "Type" => "Page", "Parent" => pages, "Resources" => dictionary! {},
            "MediaBox" => vec![0.into(),0.into(),100.into(),50.into()], "Contents" => contents
        });
        doc.objects.insert(
            pages,
            dictionary! {
                "Type" => "Pages", "Kids" => vec![page.into()], "Count" => 1
            }
            .into(),
        );
        let root = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages });
        doc.trailer.set("Root", root);
        let mut bytes = Vec::new();
        doc.save_to(&mut bytes).unwrap();
        let pdf = Pdf::new(bytes).unwrap();
        let page = &pdf.pages()[0];
        for width in [256, 400, 256] {
            let pixels = render(page, (width, width / 2)).unwrap();
            assert_eq!(
                (pixels.width(), pixels.height()),
                (width as u16, width as u16 / 2)
            );
            let rgba = pixels.data_as_u8_slice();
            let center = (width * width) as usize;
            assert_eq!(&rgba[center + 4..center + 8], &[255, 0, 0, 255]);
            assert_eq!(&rgba[center - 8..center - 4], &[255; 4]);
        }
        for size in [(0, 128), (1, 8193), (4097, 4096), (u32::MAX, u32::MAX)] {
            assert!(render(page, size).is_err());
        }
    }
}
