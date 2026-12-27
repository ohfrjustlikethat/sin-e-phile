//! PDF, drawn by Windows itself: every Windows 10 and 11 has a renderer (`Windows.Data.Pdf`), so none is carried here.
//! Each page is drawn when it is asked for, as wide as it will be shown.

use std::path::Path;
use std::sync::Mutex;

use windows::core::HSTRING;
use windows::Data::Pdf::{PdfDocument, PdfPageRenderOptions};
use windows::Graphics::Imaging::BitmapEncoder;
use windows::Storage::StorageFile;
use windows::Storage::Streams::{DataReader, InMemoryRandomAccessStream};

use crate::error::{PageError, Refusal};
use crate::picture;

/// `ERROR_WRONG_PASSWORD`, as an HRESULT.
const LOCKED: i32 = 0x8007_052b_u32 as i32;
/// A page is drawn no wider or taller than this, in pixels, however far it is zoomed.
const MOST: f64 = 6000.0;

pub struct Pdf {
    document: PdfDocument,
    /// Each page's size, in its own units (a 96th of an inch).
    pub sizes: Vec<(u32, u32)>,
    /// The renderer draws one page at a time. It counts in the screen's own units, 140 pixels for each 100 asked for on
    /// a screen set to 140%: how many is found by the first page drawn.
    drawing: Mutex<Option<f64>>,
}

pub fn open(path: &Path) -> Result<Pdf, Refusal> {
    let refused = |e: windows::core::Error| {
        if e.code().0 == LOCKED {
            Refusal::Locked
        } else {
            Refusal::Damaged
        }
    };
    // Windows wants a whole path, written its own way, without the `\\?\` some programs put before one.
    let whole = std::path::absolute(path)?;
    let name = whole
        .to_string_lossy()
        .trim_start_matches(r"\\?\")
        .to_owned();
    let file = StorageFile::GetFileFromPathAsync(&HSTRING::from(name))
        .and_then(|f| f.get())
        .map_err(|_| Refusal::Unreadable)?;
    let document = PdfDocument::LoadFromFileAsync(&file)
        .and_then(|d| d.get())
        .map_err(refused)?;
    let count = document.PageCount().map_err(refused)?;
    if count == 0 {
        return Err(Refusal::Empty);
    }
    let size = |i| {
        let size = document.GetPage(i)?.Size()?;
        Ok::<_, windows::core::Error>((
            size.Width.round().max(1.0) as u32,
            size.Height.round().max(1.0) as u32,
        ))
    };
    // A page that cannot say its size has the first one's.
    let first = size(0).map_err(refused)?;
    let sizes = (0..count).map(|i| size(i).unwrap_or(first)).collect();
    Ok(Pdf {
        document,
        sizes,
        drawing: Mutex::new(None),
    })
}

impl Pdf {
    /// A page as a picture, this many pixels wide.
    pub fn draw(&self, index: usize, width: u32) -> Result<Vec<u8>, PageError> {
        let (w, h) = *self.sizes.get(index).ok_or(PageError::None)?;
        let (w, h) = (f64::from(w), f64::from(h));
        let scale = (f64::from(width.max(1)) / w).min(MOST / w).min(MOST / h);
        let mut each = self.drawing.lock().unwrap_or_else(|e| e.into_inner());
        let draw = |scale: f64| -> windows::core::Result<Vec<u8>> {
            let page = self.document.GetPage(index as u32)?;
            let options = PdfPageRenderOptions::new()?;
            options.SetDestinationWidth((w * scale).round().max(1.0) as u32)?;
            options.SetDestinationHeight((h * scale).round().max(1.0) as u32)?;
            // PNG: type has hard edges, which JPEG smears.
            options.SetBitmapEncoderId(BitmapEncoder::PngEncoderId()?)?;
            let stream = InMemoryRandomAccessStream::new()?;
            page.RenderWithOptionsToStreamAsync(&stream, &options)?
                .get()?;
            let size = stream.Size()? as u32;
            let reader = DataReader::CreateDataReader(&stream.GetInputStreamAt(0)?)?;
            reader.LoadAsync(size)?.get()?;
            let mut out = vec![0; size as usize];
            reader.ReadBytes(&mut out)?;
            Ok(out)
        };
        let each = match *each {
            Some(each) => each,
            None => {
                let small = draw(100.0 / w).map_err(|_| PageError::Damaged)?;
                let drawn = picture::shape(&small).ok_or(PageError::Damaged)?;
                *each.insert(f64::from(drawn.width) / 100.0)
            }
        };
        draw(scale / each).map_err(|_| PageError::Damaged)
    }
}
