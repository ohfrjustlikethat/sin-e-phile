//! Hold Windows' default sound output in exclusive mode for a while, as some audio apps do, to measure the player with a
//! busy device (Appendix F, I20): `cargo run -p sinephile-desktop --example hold_audio -- 20` holds it for 20 seconds.
//! Nothing is played; other apps lose the device until it lets go.

#[cfg(windows)]
fn main() {
    use windows::Win32::Media::Audio::{
        eConsole, eRender, IAudioClient, IMMDeviceEnumerator, MMDeviceEnumerator,
        AUDCLNT_SHAREMODE_EXCLUSIVE, WAVEFORMATEX,
    };
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CLSCTX_ALL, COINIT_MULTITHREADED,
    };
    const WAVE_FORMAT_PCM: u16 = 1;
    let seconds: u64 = std::env::args()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or(20);
    // SAFETY: COM objects made and used on this thread; the format outlives the calls that read it.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let devices: IMMDeviceEnumerator =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).expect("device list");
        let device = devices
            .GetDefaultAudioEndpoint(eRender, eConsole)
            .expect("a sound output");
        // The formats devices take in exclusive mode: 16 or 24 bits, stereo, 48 or 44.1 kHz.
        for (rate, bits) in [(48_000u32, 16u16), (44_100, 16), (48_000, 24), (44_100, 24)] {
            let client: IAudioClient = device.Activate(CLSCTX_ALL, None).expect("client");
            let align = 2 * bits / 8;
            let format = WAVEFORMATEX {
                wFormatTag: WAVE_FORMAT_PCM,
                nChannels: 2,
                nSamplesPerSec: rate,
                nAvgBytesPerSec: rate * u32::from(align),
                nBlockAlign: align,
                wBitsPerSample: bits,
                cbSize: 0,
            };
            let mut period = 0i64;
            client
                .GetDevicePeriod(None, Some(&mut period))
                .expect("period");
            match client.Initialize(
                AUDCLNT_SHAREMODE_EXCLUSIVE,
                0,
                period,
                period,
                &format,
                None,
            ) {
                Ok(()) => {
                    println!("holding the default output exclusively ({rate} Hz, {bits} bit) for {seconds} s");
                    std::thread::sleep(std::time::Duration::from_secs(seconds));
                    println!("let go");
                    return;
                }
                Err(e) => eprintln!("{rate} Hz {bits} bit: {e}"),
            }
        }
        eprintln!("the device took none of the formats in exclusive mode");
        std::process::exit(1);
    }
}

#[cfg(not(windows))]
fn main() {}
