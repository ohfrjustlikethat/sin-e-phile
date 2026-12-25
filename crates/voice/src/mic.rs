//! The microphone, for Whisper's voice key (D100, Tier 2): Windows' default recording device in shared mode, asked for
//! 16 kHz mono floats, which WASAPI converts to itself (`AUTOCONVERTPCM`), so the audio is already what Whisper takes.
//! Recording stops when the search has been said (`speech_end`), at `max`, or when cancelled. Windows' speech
//! (`sapi`) needs none of this: it reads the microphone itself.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use windows::core::Result;
use windows::Win32::Media::Audio::{
    eCapture, eConsole, IAudioCaptureClient, IAudioClient, IMMDeviceEnumerator, MMDeviceEnumerator,
    AUDCLNT_BUFFERFLAGS_SILENT, AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM,
    AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY, WAVEFORMATEX,
};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CLSCTX_ALL, COINIT_MULTITHREADED,
};

use crate::speech_end::{rms, Heard, SpeechEnd, PIECE};

/// IEEE float samples.
const WAVE_FORMAT_IEEE_FLOAT: u16 = 3;
/// Whisper hears at most 30 s.
const MOST: usize = 30 * 16_000;

/// Record a spoken search from the default microphone: 16 kHz mono, -1..1; `None` when no speech was heard (Whisper
/// given silence makes words up). `level` hears each 30 ms piece's loudness, for the keyboard's listening line.
pub fn record(
    max: Duration,
    cancel: &AtomicBool,
    mut level: impl FnMut(f32),
) -> Result<Option<Vec<f32>>> {
    // SAFETY: COM objects made and used on this thread; the buffer WASAPI lends is read for exactly the frames it
    // says it holds, then given back.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let device = devices.GetDefaultAudioEndpoint(eCapture, eConsole)?;
        let client: IAudioClient = device.Activate(CLSCTX_ALL, None)?;
        let format = WAVEFORMATEX {
            wFormatTag: WAVE_FORMAT_IEEE_FLOAT,
            nChannels: 1,
            nSamplesPerSec: 16_000,
            nAvgBytesPerSec: 16_000 * 4,
            nBlockAlign: 4,
            wBitsPerSample: 32,
            cbSize: 0,
        };
        // A 200 ms buffer, read every 20 ms.
        client.Initialize(
            AUDCLNT_SHAREMODE_SHARED,
            AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY,
            2_000_000,
            0,
            &format,
            None,
        )?;
        let capture: IAudioCaptureClient = client.GetService()?;
        client.Start()?;
        let (mut samples, mut pending, mut end) =
            (Vec::new(), Vec::<f32>::new(), SpeechEnd::default());
        let mut spoke = false;
        let started = Instant::now();
        'listening: while started.elapsed() < max
            && !cancel.load(Ordering::Relaxed)
            && samples.len() < MOST
        {
            std::thread::sleep(Duration::from_millis(20));
            while capture.GetNextPacketSize()? > 0 {
                let (mut data, mut frames, mut flags) = (std::ptr::null_mut(), 0u32, 0u32);
                capture.GetBuffer(&mut data, &mut frames, &mut flags, None, None)?;
                if data.is_null() || flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 {
                    pending.extend(std::iter::repeat_n(0.0, frames as usize));
                } else {
                    pending.extend_from_slice(std::slice::from_raw_parts(
                        data.cast::<f32>(),
                        frames as usize,
                    ));
                }
                capture.ReleaseBuffer(frames)?;
            }
            while pending.len() >= PIECE {
                let piece: Vec<f32> = pending.drain(..PIECE).collect();
                level(rms(&piece));
                samples.extend_from_slice(&piece);
                match end.piece(&piece) {
                    Heard::Done => break 'listening,
                    Heard::Speech => spoke = true,
                    Heard::Waiting | Heard::Quiet => {}
                }
            }
        }
        let _ = client.Stop();
        samples.truncate(MOST);
        Ok(spoke.then_some(samples))
    }
}
