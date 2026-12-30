use ::windows::{
    Data::Pdf::{PdfDocument, PdfPageRenderOptions},
    Foundation::IClosable,
    Storage::Streams::{DataReader, DataWriter, InMemoryRandomAccessStream},
    Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize, RoUninitialize},
    core::Interface,
};
use std::io;
// Wait for desktop WinRT operations on a fresh MTA, never on the UI STA.
pub(crate) struct Apartment(std::marker::PhantomData<*mut ()>);

impl Apartment {
    pub(crate) fn enter() -> io::Result<Self> {
        // SAFETY: Drop balances successful initialization on this same thread.
        unsafe { RoInitialize(RO_INIT_MULTITHREADED) }?;
        Ok(Self(std::marker::PhantomData))
    }
}

impl Drop for Apartment {
    fn drop(&mut self) {
        // SAFETY: The guard cannot be sent to a different thread.
        unsafe { RoUninitialize() }
    }
}

pub fn raster(bytes: &[u8], size: (u32, u32)) -> io::Result<image::DynamicImage> {
    let invalid = || io::Error::other("Could not render the PDF page.");
    if !crate::mcp::raster::valid_size(size) {
        return Err(invalid());
    }
    // Linje Layout regions and cover previews can also be requested over MCP.
    if crate::mcp::is_serving() {
        let pdf = hayro::hayro_syntax::Pdf::new(bytes.to_vec()).map_err(|_| invalid())?;
        let page = pdf.pages().first().ok_or_else(invalid)?;
        let pixels = crate::mcp::raster::render(page, size)?;
        return image::RgbaImage::from_raw(size.0, size.1, pixels.data_as_u8_slice().to_vec())
            .map(image::DynamicImage::ImageRgba8)
            .ok_or_else(invalid);
    }
    std::thread::scope(|scope| {
        scope
            .spawn(|| {
                let _apartment = Apartment::enter()?;
                desktop_raster(bytes, size)
            })
            .join()
    })
    .map_err(|_| invalid())?
}

fn desktop_raster(bytes: &[u8], size: (u32, u32)) -> io::Result<image::DynamicImage> {
    let invalid = || io::Error::other("Could not render the PDF page.");
    let png = render(bytes, size).map_err(|_| invalid())?;
    decode(png, size)
}

pub(crate) fn decode(png: Vec<u8>, size: (u32, u32)) -> io::Result<image::DynamicImage> {
    let invalid = || io::Error::other("Could not render the PDF page.");
    let bitmap = crate::assets::read_image(image::ImageReader::with_format(
        io::Cursor::new(png),
        image::ImageFormat::Png,
    ))
    .ok_or_else(invalid)?;
    // Windows may scale the requested dimensions by the display DPI.
    // Preview coordinates and crops are defined in physical pixels.
    if (bitmap.width(), bitmap.height()) == size {
        Ok(bitmap)
    } else {
        Ok(bitmap.resize_exact(size.0, size.1, image::imageops::FilterType::Triangle))
    }
}

// Releasing a COM reference and closing the WinRT resource are separate
// operations. Close pages and backing streams, including on early returns.
pub(crate) struct Close(pub(crate) IClosable);

impl Drop for Close {
    fn drop(&mut self) {
        let _ = self.0.Close();
    }
}

fn render(bytes: &[u8], (w, h): (u32, u32)) -> ::windows::core::Result<Vec<u8>> {
    let (pdf, _input) = load(bytes)?;
    render_at(&pdf, 0, (w, h))
}

pub(crate) fn load(bytes: &[u8]) -> ::windows::core::Result<(PdfDocument, Close)> {
    let input = InMemoryRandomAccessStream::new()?;
    let _input = Close(input.cast()?);
    let writer = DataWriter::CreateDataWriter(&input)?;
    writer.WriteBytes(bytes)?;
    writer.StoreAsync()?.get()?;
    writer.DetachStream()?;
    writer.Close()?;
    input.Seek(0)?;
    let pdf = PdfDocument::LoadFromStreamAsync(&input)?.get()?;
    Ok((pdf, _input))
}

pub(crate) fn render_at(
    pdf: &PdfDocument,
    index: u32,
    (w, h): (u32, u32),
) -> ::windows::core::Result<Vec<u8>> {
    let output = InMemoryRandomAccessStream::new()?;
    let _output = Close(output.cast()?);
    let page = pdf.GetPage(index)?;
    let _page = Close(page.cast()?);
    let options = PdfPageRenderOptions::new()?;
    options.SetDestinationWidth(w)?;
    options.SetDestinationHeight(h)?;
    page.RenderWithOptionsToStreamAsync(&output, &options)?
        .get()?;
    output.Seek(0)?;
    let reader = DataReader::CreateDataReader(&output)?;
    let size =
        u32::try_from(output.Size()?).map_err(|_| ::windows::Win32::Foundation::E_INVALIDARG)?;
    let count = reader.LoadAsync(size)?.get()?;
    let mut data = vec![0; count as usize];
    reader.ReadBytes(&mut data)?;
    reader.DetachStream()?;
    reader.Close()?;
    Ok(data)
}
