//! The thumbnail provider (docs/specs/shell-extension.md, section 2): a library film's poster, scaled with Windows
//! Imaging, with the watched mark; anything else handed to the provider that was registered before, so Explorer is
//! never worse for a file the app does not know. It is initialised with a shell item (IInitializeWithItem), because
//! Windows' own video provider, which it hands other files to, takes nothing else; registration therefore opts it out
//! of process isolation, and every call is guarded so a panic returns an error instead of reaching Explorer.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::SystemTime;

use sinephile_shell::index::{self, Entry};
use windows::core::{implement, Interface, Ref, Result, GUID, HSTRING};
use windows::Win32::Foundation::{ERROR_SUCCESS, E_FAIL, GENERIC_READ};
use windows::Win32::Graphics::Gdi::{
    CreateDIBSection, GetObjectW, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIBSECTION, DIB_RGB_COLORS,
    HBITMAP,
};
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_WICPixelFormat32bppPBGRA, IWICImagingFactory,
    WICBitmapDitherTypeNone, WICBitmapInterpolationModeFant, WICBitmapPaletteTypeCustom,
    WICDecodeMetadataCacheOnDemand,
};
use windows::Win32::System::Com::{CoCreateInstance, CoTaskMemFree, CLSCTX_INPROC_SERVER};
use windows::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_SZ};
use windows::Win32::UI::Shell::{
    IInitializeWithItem, IInitializeWithItem_Impl, IShellItem, IThumbnailProvider,
    IThumbnailProvider_Impl, SIGDN_FILESYSPATH, WTSAT_ARGB, WTS_ALPHATYPE,
};

use crate::mark;

/// Windows 11's own video thumbnail provider, where nothing was recorded at registration.
pub const WINDOWS_VIDEO: GUID = GUID::from_u128(0x9dbd2c50_62ad_11d0_b806_00c04fd706ec);
/// Where registration records the index's path and the providers that were there before (crates/shell).
const SETTINGS_KEY: &str = r"Software\sin-e-phile\Shell\Thumbnails";

/// Where the index is, and which provider each video type had before (".mkv" to its CLSID).
#[derive(Debug, Clone, Default)]
pub struct Settings {
    pub index: PathBuf,
    pub chain: Vec<(String, GUID)>,
}

fn reg_string(name: &str) -> Option<String> {
    let mut buf = vec![0u16; 2048];
    let mut len = (buf.len() * 2) as u32;
    // SAFETY: `buf` holds `len` bytes; the strings are NUL-terminated.
    let code = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            &HSTRING::from(SETTINGS_KEY),
            &HSTRING::from(name),
            RRF_RT_REG_SZ,
            None,
            Some(buf.as_mut_ptr().cast()),
            Some(&mut len),
        )
    };
    if code != ERROR_SUCCESS {
        return None;
    }
    buf.truncate((len as usize / 2).saturating_sub(1));
    Some(String::from_utf16_lossy(&buf))
}

impl Settings {
    /// What registration recorded (`Index`, and `Chain` as ".mkv={...};.mp4={...}").
    pub fn from_registry() -> Option<Settings> {
        let index = PathBuf::from(reg_string("Index")?);
        let chain = reg_string("Chain")
            .unwrap_or_default()
            .split(';')
            .filter_map(|pair| {
                let (ext, clsid) = pair.split_once('=')?;
                let clsid = clsid.trim().trim_start_matches('{').trim_end_matches('}');
                Some((ext.trim().to_lowercase(), GUID::try_from(clsid).ok()?))
            })
            .collect();
        Some(Settings { index, chain })
    }

    fn chain_for(&self, name: &str) -> GUID {
        let ext = Path::new(name)
            .extension()
            .map(|e| format!(".{}", e.to_string_lossy().to_lowercase()))
            .unwrap_or_default();
        self.chain
            .iter()
            .find(|(e, _)| *e == ext)
            .map(|(_, g)| *g)
            .unwrap_or(WINDOWS_VIDEO)
    }
}

type Index = HashMap<(String, u64), Entry>;
/// The index as last read, and the file's time then: read again only when it changes.
static CACHE: Mutex<Option<(PathBuf, Option<SystemTime>, Index)>> = Mutex::new(None);

fn lookup(path: &Path, name: &str, size: u64) -> Option<Entry> {
    let modified = std::fs::metadata(path).and_then(|m| m.modified()).ok();
    let mut cache = CACHE.lock().ok()?;
    let fresh = matches!(&*cache, Some((p, m, _)) if p == path && *m == modified);
    if !fresh {
        *cache = Some((path.to_path_buf(), modified, index::read(path)));
    }
    cache.as_ref()?.2.get(&index::key(name, size)).cloned()
}

/// The provider. Explorer gives it the file as a shell item, then asks for a picture of a size.
#[implement(IThumbnailProvider, IInitializeWithItem)]
pub struct ThumbnailProvider {
    settings: Option<Settings>,
    item: RefCell<Option<(IShellItem, u32)>>,
}

impl ThumbnailProvider {
    /// As Explorer creates it: settings from the registry.
    pub fn new() -> ThumbnailProvider {
        ThumbnailProvider::with(Settings::from_registry())
    }

    /// With settings given (the tests).
    pub fn with(settings: Option<Settings>) -> ThumbnailProvider {
        crate::LIVE.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        ThumbnailProvider {
            settings,
            item: RefCell::new(None),
        }
    }
}

impl Drop for ThumbnailProvider {
    fn drop(&mut self) {
        crate::LIVE.fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
    }
}

impl Default for ThumbnailProvider {
    fn default() -> Self {
        ThumbnailProvider::new()
    }
}

impl IInitializeWithItem_Impl for ThumbnailProvider_Impl {
    fn Initialize(&self, psi: Ref<'_, IShellItem>, grfmode: u32) -> Result<()> {
        *self.item.borrow_mut() = Some((psi.ok()?.clone(), grfmode));
        Ok(())
    }
}

/// The item's file name and size (a file that is not on disk has none, and is handed on).
fn name_and_size(item: &IShellItem) -> Option<(String, u64)> {
    // SAFETY: the path is allocated with CoTaskMemAlloc and freed here.
    let path = unsafe {
        let p = item.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as *const _));
        s?
    };
    let size = std::fs::metadata(&path).ok()?.len();
    let name = Path::new(&path).file_name()?.to_string_lossy().into_owned();
    Some((name, size))
}

/// A picture file decoded and scaled to fit `cx` on its longer side (never enlarged), as premultiplied BGRA.
pub fn decode(path: &Path, cx: u32) -> Result<(Vec<u32>, usize, usize)> {
    // SAFETY: WIC objects created and used on this thread; the buffer holds the scaled picture.
    unsafe {
        let wic: IWICImagingFactory =
            CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let decoder = wic.CreateDecoderFromFilename(
            &HSTRING::from(path.as_os_str()),
            None,
            GENERIC_READ,
            WICDecodeMetadataCacheOnDemand,
        )?;
        let frame = decoder.GetFrame(0)?;
        let (mut w, mut h) = (0u32, 0u32);
        frame.GetSize(&mut w, &mut h)?;
        if w == 0 || h == 0 {
            return Err(E_FAIL.into());
        }
        let scale = (f64::from(cx) / f64::from(w.max(h))).min(1.0);
        let (tw, th) = (
            ((f64::from(w) * scale).round() as u32).max(1),
            ((f64::from(h) * scale).round() as u32).max(1),
        );
        let scaler = wic.CreateBitmapScaler()?;
        scaler.Initialize(&frame, tw, th, WICBitmapInterpolationModeFant)?;
        let converter = wic.CreateFormatConverter()?;
        converter.Initialize(
            &scaler,
            &GUID_WICPixelFormat32bppPBGRA,
            WICBitmapDitherTypeNone,
            None,
            0.0,
            WICBitmapPaletteTypeCustom,
        )?;
        let mut bytes = vec![0u8; (tw * th * 4) as usize];
        converter.CopyPixels(std::ptr::null(), tw * 4, &mut bytes)?;
        let pixels = bytes
            .as_chunks::<4>()
            .0
            .iter()
            .map(|c| u32::from_le_bytes(*c))
            .collect();
        Ok((pixels, tw as usize, th as usize))
    }
}

/// A 32-bit top-down DIB section holding `pixels`.
fn dib(pixels: &[u32], width: usize, height: usize) -> Result<HBITMAP> {
    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width as i32,
            biHeight: -(height as i32),
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut bits: *mut core::ffi::c_void = std::ptr::null_mut();
    // SAFETY: the section holds width x height 32-bit pixels, into which `pixels` is copied.
    unsafe {
        let bmp = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, None, 0)?;
        if bits.is_null() {
            return Err(E_FAIL.into());
        }
        std::ptr::copy_nonoverlapping(pixels.as_ptr(), bits.cast::<u32>(), width * height);
        Ok(bmp)
    }
}

/// Draws the watched mark into a 32-bit DIB section another provider returned, whichever way up it is.
fn mark_bitmap(bmp: HBITMAP) {
    let mut ds = DIBSECTION::default();
    // SAFETY: GetObjectW fills a DIBSECTION for a DIB section; its bits are width x height 32-bit pixels.
    unsafe {
        let got = GetObjectW(
            bmp.into(),
            std::mem::size_of::<DIBSECTION>() as i32,
            Some((&mut ds as *mut DIBSECTION).cast()),
        );
        if got as usize != std::mem::size_of::<DIBSECTION>()
            || ds.dsBm.bmBitsPixel != 32
            || ds.dsBm.bmBits.is_null()
        {
            return;
        }
        let (w, h) = (
            ds.dsBm.bmWidth as usize,
            ds.dsBm.bmHeight.unsigned_abs() as usize,
        );
        let bits = std::slice::from_raw_parts_mut(ds.dsBm.bmBits.cast::<u32>(), w * h);
        let bottom_up = ds.dsBmih.biHeight > 0;
        let mut top_down: Vec<u32> = if bottom_up {
            bits.chunks_exact(w).rev().flatten().copied().collect()
        } else {
            bits.to_vec()
        };
        mark::draw(&mut top_down, w, h);
        if bottom_up {
            for (row, src) in bits.chunks_exact_mut(w).rev().zip(top_down.chunks_exact(w)) {
                row.copy_from_slice(src);
            }
        } else {
            bits.copy_from_slice(&top_down);
        }
    }
}

/// The picture the provider registered before gives for this item.
fn chained(clsid: GUID, item: &IShellItem, mode: u32, cx: u32) -> Result<(HBITMAP, WTS_ALPHATYPE)> {
    // SAFETY: the other provider is created, initialised and asked on this thread, as Explorer would.
    unsafe {
        let init: IInitializeWithItem = CoCreateInstance(&clsid, None, CLSCTX_INPROC_SERVER)?;
        init.Initialize(item, mode)?;
        let provider: IThumbnailProvider = init.cast()?;
        let mut bmp = HBITMAP::default();
        let mut alpha = WTS_ALPHATYPE::default();
        provider.GetThumbnail(cx, &mut bmp, &mut alpha)?;
        Ok((bmp, alpha))
    }
}

impl ThumbnailProvider {
    /// The picture for the item Explorer gave, at most `cx` on its longer side.
    fn picture(&self, cx: u32) -> Result<(HBITMAP, WTS_ALPHATYPE)> {
        let (item, mode) = self
            .item
            .borrow()
            .clone()
            .ok_or(windows::core::Error::from(E_FAIL))?;
        let found = name_and_size(&item);
        let name = found.as_ref().map(|(n, _)| n.clone()).unwrap_or_default();
        let entry = found.and_then(|(n, size)| {
            self.settings
                .as_ref()
                .and_then(|s| lookup(&s.index, &n, size))
        });
        let watched = entry.as_ref().is_some_and(|e| e.watched);
        let poster = entry
            .as_ref()
            .and_then(|e| e.poster.as_deref())
            .and_then(|p| decode(p, cx).ok());
        match poster {
            Some((mut pixels, w, h)) => {
                if watched {
                    mark::draw(&mut pixels, w, h);
                }
                Ok((dib(&pixels, w, h)?, WTSAT_ARGB))
            }
            None => {
                let clsid = self
                    .settings
                    .as_ref()
                    .map_or(WINDOWS_VIDEO, |s| s.chain_for(&name));
                let (bmp, alpha) = chained(clsid, &item, mode, cx)?;
                if watched {
                    mark_bitmap(bmp);
                }
                Ok((bmp, alpha))
            }
        }
    }
}

impl IThumbnailProvider_Impl for ThumbnailProvider_Impl {
    // COM's contract: the caller passes out-pointers to be written, checked for null before any write.
    #[allow(clippy::not_unsafe_ptr_arg_deref)]
    fn GetThumbnail(
        &self,
        cx: u32,
        phbmp: *mut HBITMAP,
        pdwalpha: *mut WTS_ALPHATYPE,
    ) -> Result<()> {
        if phbmp.is_null() || pdwalpha.is_null() {
            return Err(windows::Win32::Foundation::E_POINTER.into());
        }
        // Inside Explorer's own process: a panic becomes an error, never an unwind into Explorer.
        let (bmp, alpha) =
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| self.picture(cx)))
                .unwrap_or_else(|_| Err(E_FAIL.into()))?;
        // SAFETY: both pointers were checked above; the caller owns the bitmap from here.
        unsafe {
            *phbmp = bmp;
            *pdwalpha = alpha;
        }
        Ok(())
    }
}
