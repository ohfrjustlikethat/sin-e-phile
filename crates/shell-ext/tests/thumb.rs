//! The Explorer extension, called in-process as Explorer would (docs/specs/shell-extension.md): a library film's
//! poster, scaled and marked when watched; any other file handed to Windows' own provider; and the COM entry point.
#![cfg(windows)]

use std::path::Path;

use sinephile_shell::index::{self, Entry};
use sinephile_shell_ext::thumb::{Settings, ThumbnailProvider, WINDOWS_VIDEO};
use windows::core::{Interface, GUID, HSTRING};
use windows::Win32::Foundation::CLASS_E_CLASSNOTAVAILABLE;
use windows::Win32::Graphics::Gdi::{DeleteObject, GetObjectW, DIBSECTION, HBITMAP};
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_ContainerFormatPng, GUID_WICPixelFormat32bppPBGRA,
    IWICImagingFactory, WICBitmapEncoderNoCache,
};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, IClassFactory, CLSCTX_INPROC_SERVER,
    COINIT_APARTMENTTHREADED, STGM_READ,
};
use windows::Win32::UI::Shell::{
    IInitializeWithItem, IShellItem, IThumbnailProvider, SHCreateItemFromParsingName, WTS_ALPHATYPE,
};

const RED: u32 = 0xffcc2020;

/// A `w` x `h` PNG of one colour, written with Windows Imaging (no image files committed).
fn png(path: &Path, w: u32, h: u32, colour: u32) {
    unsafe {
        let wic: IWICImagingFactory =
            CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).unwrap();
        let pixels: Vec<u8> = (0..w * h).flat_map(|_| colour.to_le_bytes()).collect();
        let bitmap = wic
            .CreateBitmapFromMemory(w, h, &GUID_WICPixelFormat32bppPBGRA, w * 4, &pixels)
            .unwrap();
        let stream = wic.CreateStream().unwrap();
        stream
            .InitializeFromFilename(
                &HSTRING::from(path.as_os_str()),
                windows::Win32::Foundation::GENERIC_WRITE.0,
            )
            .unwrap();
        let encoder = wic
            .CreateEncoder(&GUID_ContainerFormatPng, std::ptr::null())
            .unwrap();
        encoder
            .Initialize(&stream, WICBitmapEncoderNoCache)
            .unwrap();
        let mut frame = None;
        encoder
            .CreateNewFrame(&mut frame, std::ptr::null_mut())
            .unwrap();
        let frame = frame.unwrap();
        frame.Initialize(None).unwrap();
        frame.SetSize(w, h).unwrap();
        let mut format = GUID_WICPixelFormat32bppPBGRA;
        frame.SetPixelFormat(&mut format).unwrap();
        frame.WriteSource(&bitmap, std::ptr::null()).unwrap();
        frame.Commit().unwrap();
        encoder.Commit().unwrap();
    }
}

fn item(path: &Path) -> IShellItem {
    unsafe { SHCreateItemFromParsingName(&HSTRING::from(path.as_os_str()), None).unwrap() }
}

/// Width, height and top-down pixels of a 32-bit DIB section.
fn read(bmp: HBITMAP) -> (usize, usize, Vec<u32>) {
    unsafe {
        let mut ds = DIBSECTION::default();
        GetObjectW(
            bmp.into(),
            std::mem::size_of::<DIBSECTION>() as i32,
            Some((&mut ds as *mut DIBSECTION).cast()),
        );
        assert_eq!(ds.dsBm.bmBitsPixel, 32);
        let (w, h) = (
            ds.dsBm.bmWidth as usize,
            ds.dsBm.bmHeight.unsigned_abs() as usize,
        );
        let bits = std::slice::from_raw_parts(ds.dsBm.bmBits.cast::<u32>(), w * h);
        let pixels = if ds.dsBmih.biHeight > 0 {
            bits.chunks_exact(w).rev().flatten().copied().collect()
        } else {
            bits.to_vec()
        };
        (w, h, pixels)
    }
}

fn thumbnail(
    provider: &IThumbnailProvider,
    file: &Path,
    cx: u32,
) -> windows::core::Result<(usize, usize, Vec<u32>)> {
    unsafe {
        provider
            .cast::<IInitializeWithItem>()?
            .Initialize(&item(file), STGM_READ.0)?;
        let mut bmp = HBITMAP::default();
        let mut alpha = WTS_ALPHATYPE::default();
        provider.GetThumbnail(cx, &mut bmp, &mut alpha)?;
        let out = read(bmp);
        let _ = DeleteObject(bmp.into());
        Ok(out)
    }
}

/// Whether Windows' own video thumbnailer, asked directly, answers for `video`, trying for up to five seconds: on a CI
/// runner it once refused a video FFmpeg had only just written ("VT_UI4 != pValue->vt", run 51765344963) where the
/// same tests passed an hour before. What these tests check (our fallback to it, and the mark on its frame) rests on
/// it answering, so when Windows itself never does, there is nothing of ours to test.
fn windows_answers(video: &Path) -> bool {
    for attempt in 0..25 {
        let asked = unsafe {
            CoCreateInstance::<_, IInitializeWithItem>(&WINDOWS_VIDEO, None, CLSCTX_INPROC_SERVER)
                .and_then(|init| {
                    init.Initialize(&item(video), STGM_READ.0)?;
                    let provider: IThumbnailProvider = init.cast()?;
                    let mut bmp = HBITMAP::default();
                    let mut alpha = WTS_ALPHATYPE::default();
                    provider.GetThumbnail(96, &mut bmp, &mut alpha)?;
                    let _ = DeleteObject(bmp.into());
                    Ok(())
                })
        };
        match asked {
            Ok(()) => return true,
            Err(e) if attempt == 24 => {
                eprintln!("Windows' own video thumbnailer does not answer here: {e}")
            }
            Err(_) => std::thread::sleep(std::time::Duration::from_millis(200)),
        }
    }
    false
}

struct Library {
    dir: tempfile::TempDir,
    settings: Settings,
}

fn library(watched: bool) -> Library {
    let dir = tempfile::tempdir().unwrap();
    let film = dir.path().join("Ordet (1955).mkv");
    std::fs::write(&film, vec![1u8; 4321]).unwrap();
    let poster = dir.path().join("poster.png");
    png(&poster, 64, 96, RED);
    let index_path = dir.path().join("thumbnails.tsv");
    index::write(
        &index_path,
        &[Entry {
            name: "Ordet (1955).mkv".into(),
            size: 4321,
            poster: Some(poster),
            watched,
        }],
    )
    .unwrap();
    Library {
        dir,
        settings: Settings {
            index: index_path,
            chain: vec![(".mkv".into(), WINDOWS_VIDEO)],
        },
    }
}

#[test]
fn a_library_film_shows_its_poster_scaled_to_fit_and_marked_when_watched() {
    unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().ok() };
    let lib = library(false);
    let provider: IThumbnailProvider = ThumbnailProvider::with(Some(lib.settings.clone())).into();
    let film = lib.dir.path().join("Ordet (1955).mkv");
    let (w, h, px) = thumbnail(&provider, &film, 48).unwrap();
    assert_eq!((w, h), (32, 48), "64x96 fitted into 48, its shape kept");
    assert_eq!(px[0], RED, "the poster itself");
    assert_eq!(px[w * h - 1 - w * 3 - 3], RED, "no mark when not watched");

    let lib = library(true);
    let provider: IThumbnailProvider = ThumbnailProvider::with(Some(lib.settings.clone())).into();
    let (w, h, px) = thumbnail(&provider, &lib.dir.path().join("Ordet (1955).mkv"), 256).unwrap();
    assert_eq!((w, h), (64, 96), "never enlarged");
    assert_eq!(px[0], RED);
    let marked = px.iter().filter(|p| **p != RED).count();
    assert!(marked > 50, "the watched mark is drawn ({marked} pixels)");
}

#[test]
fn a_file_the_app_does_not_know_gets_windows_own_thumbnail() {
    unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().ok() };
    let lib = library(true);
    // A real video (Windows' provider makes pictures of videos only): two seconds of a test card, from FFmpeg.
    let video = lib.dir.path().join("holiday.mkv");
    let made = std::process::Command::new("ffmpeg")
        .args([
            "-hide_banner",
            "-loglevel",
            "error",
            "-y",
            "-f",
            "lavfi",
            "-i",
            "testsrc2=duration=2:size=320x180:rate=24",
        ])
        .args(["-c:v", "libx264", "-pix_fmt", "yuv420p"])
        .arg(&video)
        .status();
    if !made.is_ok_and(|s| s.success()) {
        eprintln!("no FFmpeg here to make a video; nothing to test");
        return;
    }
    if !windows_answers(&video) {
        return;
    }
    let provider: IThumbnailProvider = ThumbnailProvider::with(Some(lib.settings.clone())).into();
    let (w, h, px) = thumbnail(&provider, &video, 96).expect("Windows' own provider answered");
    assert!(w > 0 && h > 0 && w > h, "a wide frame: {w}x{h}");
    assert!(px.iter().any(|p| *p != px[0]), "a picture, not a blank");
    assert!(
        px.iter().all(|p| *p != RED),
        "nothing of the poster: it is not a library file"
    );
}

#[test]
fn com_finds_the_provider_by_its_class_and_no_other() {
    unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().ok() };
    let mut factory: *mut core::ffi::c_void = std::ptr::null_mut();
    let hr = unsafe {
        sinephile_shell_ext::server::DllGetClassObject(
            &sinephile_shell_ext::CLSID,
            &IClassFactory::IID,
            &mut factory,
        )
    };
    assert!(hr.is_ok(), "{hr:?}");
    let factory = unsafe { IClassFactory::from_raw(factory) };
    let provider: IThumbnailProvider = unsafe { factory.CreateInstance(None) }.unwrap();
    assert!(provider.cast::<IInitializeWithItem>().is_ok());
    let mut none: *mut core::ffi::c_void = std::ptr::null_mut();
    let other = GUID::from_u128(0x1234);
    let hr = unsafe {
        sinephile_shell_ext::server::DllGetClassObject(&other, &IClassFactory::IID, &mut none)
    };
    assert_eq!(hr, CLASS_E_CLASSNOTAVAILABLE);
}

#[test]
fn a_watched_library_film_without_a_poster_gets_windows_frame_with_the_mark() {
    unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().ok() };
    let dir = tempfile::tempdir().unwrap();
    let video = dir.path().join("Tabu (1931).mkv");
    let made = std::process::Command::new("ffmpeg")
        .args([
            "-hide_banner",
            "-loglevel",
            "error",
            "-y",
            "-f",
            "lavfi",
            "-i",
            "color=c=0x204060:duration=2:size=320x180:rate=24",
        ])
        .args(["-c:v", "libx264", "-pix_fmt", "yuv420p"])
        .arg(&video)
        .status();
    if !made.is_ok_and(|s| s.success()) {
        eprintln!("no FFmpeg here to make a video; nothing to test");
        return;
    }
    if !windows_answers(&video) {
        return;
    }
    let size = std::fs::metadata(&video).unwrap().len();
    let index_path = dir.path().join("thumbnails.tsv");
    let settings = |watched| {
        index::write(
            &index_path,
            &[Entry {
                name: "Tabu (1931).mkv".into(),
                size,
                poster: None,
                watched,
            }],
        )
        .unwrap();
        Settings {
            index: index_path.clone(),
            chain: vec![],
        }
    };
    let plain: IThumbnailProvider = ThumbnailProvider::with(Some(settings(false))).into();
    let (w, h, before) = thumbnail(&plain, &video, 96).unwrap();
    // The index is read again when it changes on disk (its modified time); a second's gap makes sure it does.
    std::thread::sleep(std::time::Duration::from_millis(1100));
    let marked: IThumbnailProvider = ThumbnailProvider::with(Some(settings(true))).into();
    let (w2, h2, after) = thumbnail(&marked, &video, 96).unwrap();
    assert_eq!((w, h), (w2, h2));
    let corner = |px: &[u32]| px[(h - h / 6) * w + (w - w / 8)];
    assert_ne!(
        corner(&before),
        corner(&after),
        "the mark in the bottom right corner"
    );
    assert_eq!(
        before[0], after[0],
        "the rest of the frame as Windows drew it"
    );
}

#[test]
fn the_dll_may_be_unloaded_only_when_nothing_it_made_is_alive() {
    use sinephile_shell_ext::server::DllCanUnloadNow;
    use std::sync::atomic::Ordering;
    use windows::Win32::Foundation::{S_FALSE, S_OK};
    // Other tests in this binary may hold providers at the same moment; this one counts from its own.
    let base = sinephile_shell_ext::LIVE.load(Ordering::SeqCst);
    let provider: IThumbnailProvider = ThumbnailProvider::with(None).into();
    assert_eq!(sinephile_shell_ext::LIVE.load(Ordering::SeqCst), base + 1);
    assert_eq!(DllCanUnloadNow(), S_FALSE);
    drop(provider);
    assert_eq!(sinephile_shell_ext::LIVE.load(Ordering::SeqCst), base);
    if base == 0 {
        assert_eq!(DllCanUnloadNow(), S_OK);
    }
}
