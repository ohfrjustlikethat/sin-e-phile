//! Which initialisation interfaces Windows' own video thumbnail provider supports (a one-off probe).
#[cfg(windows)]
fn main() {
    use windows::core::{IUnknown, Interface};
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED,
    };
    use windows::Win32::UI::Shell::PropertiesSystem::{IInitializeWithFile, IInitializeWithStream};
    use windows::Win32::UI::Shell::{IInitializeWithItem, IThumbnailProvider};
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let u: IUnknown = CoCreateInstance(
            &sinephile_shell_ext::thumb::WINDOWS_VIDEO,
            None,
            CLSCTX_INPROC_SERVER,
        )
        .unwrap();
        println!(
            "IThumbnailProvider {}",
            u.cast::<IThumbnailProvider>().is_ok()
        );
        println!(
            "IInitializeWithStream {}",
            u.cast::<IInitializeWithStream>().is_ok()
        );
        println!(
            "IInitializeWithItem {}",
            u.cast::<IInitializeWithItem>().is_ok()
        );
        println!(
            "IInitializeWithFile {}",
            u.cast::<IInitializeWithFile>().is_ok()
        );
    }
}
#[cfg(not(windows))]
fn main() {}
