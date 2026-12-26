use super::Paper;
use crate::locale::{pick as tr, tr_format};
use windows::{
    Win32::{Foundation::GlobalFree, Graphics::Gdi::*, Storage::Xps::*, UI::Controls::Dialogs::*},
    core::HSTRING,
};

struct Dialog(PRINTDLGW);
impl Drop for Dialog {
    fn drop(&mut self) {
        unsafe {
            if !self.0.hDC.0.is_null() {
                let _ = DeleteDC(self.0.hDC);
            }
            for h in [self.0.hDevMode, self.0.hDevNames] {
                if !h.0.is_null() {
                    let _ = GlobalFree(Some(h));
                }
            }
        }
    }
}

pub fn print(paper: &Paper) -> Result<(), String> {
    let count = u16::try_from(paper.page_count())
        .map_err(|_| tr("Too many pages to print.", "For mange sider å skrive ut."))?;
    let mut dialog = Dialog(PRINTDLGW {
        lStructSize: size_of::<PRINTDLGW>() as u32,
        Flags: PD_RETURNDC | PD_NOSELECTION | PD_USEDEVMODECOPIESANDCOLLATE | PD_HIDEPRINTTOFILE,
        nCopies: 1,
        nMinPage: 1,
        nMaxPage: count,
        nFromPage: 1,
        nToPage: count,
        ..Default::default()
    });
    // The dialog owns the DC until the job finishes. Each page is a top-down BGRA DIB.
    unsafe {
        let d = &mut dialog.0;
        if !PrintDlgW(d).as_bool() {
            let status = CommDlgExtendedError();
            return if status.0 == 0 {
                Ok(())
            } else {
                Err(tr_format!(
                    "Printer dialog error {}",
                    "Feil i utskriftsdialogen {}",
                    status.0
                ))
            };
        }
        let dc = d.hDC;
        let name = HSTRING::from(paper.creator.name());
        let info = DOCINFOW {
            cbSize: size_of::<DOCINFOW>() as i32,
            lpszDocName: windows::core::PCWSTR(name.as_ptr()),
            ..Default::default()
        };
        let pages = if d.Flags.contains(PD_PAGENUMS) {
            d.nFromPage.max(1)..=d.nToPage.min(count)
        } else {
            1..=count
        };
        if StartDocW(dc, &info) <= 0 {
            return Err(tr(
                "Could not start the print job.",
                "Kunne ikke starte utskriftsjobben.",
            )
            .into());
        }
        for number in pages {
            let width = GetDeviceCaps(Some(dc), HORZRES);
            let height = GetDeviceCaps(Some(dc), VERTRES);
            let (pw, ph) = paper.dimensions();
            let scale = (width as f64 / pw).min(height as f64 / ph);
            let (w, h) = ((pw * scale) as i32, (ph * scale) as i32);
            let image = paper.print_bitmap(number as usize - 1);
            let (sw, sh) = (image.width() as i32, image.height() as i32);
            let mut data = image.take();
            for pixel in data.as_chunks_mut::<4>().0 {
                pixel.swap(0, 2);
            }
            let bitmap = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: sw,
                    biHeight: -sh,
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            if StartPage(dc) <= 0
                || StretchDIBits(
                    dc,
                    (width - w) / 2,
                    (height - h) / 2,
                    w,
                    h,
                    0,
                    0,
                    sw,
                    sh,
                    Some(data.as_ptr().cast()),
                    &bitmap,
                    DIB_RGB_COLORS,
                    SRCCOPY,
                ) <= 0
                || EndPage(dc) <= 0
            {
                AbortDoc(dc);
                return Err(tr_format!(
                    "Could not print page {number}.",
                    "Kunne ikke skrive ut side {number}."
                ));
            }
        }
        if EndDoc(dc) <= 0 {
            return Err(tr(
                "Could not finish printing.",
                "Kunne ikke fullføre utskriften.",
            )
            .into());
        }
    }
    Ok(())
}
