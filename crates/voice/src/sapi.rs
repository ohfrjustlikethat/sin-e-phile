//! Windows' own offline speech (SAPI 5's in-process recognizer with dictation), and its desktop voices for the
//! measurement (docs/specs/voice-search.md). Everything runs on the calling thread, which must not be a UI thread:
//! COM is initialised here (multithreaded) and SAPI's events are waited for, not posted to a window.

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use windows::core::{IUnknown, Interface, GUID, HSTRING, PCWSTR, PWSTR};
use windows::Win32::Media::Audio::{WAVEFORMATEX, WAVE_FORMAT_PCM};
use windows::Win32::Media::Speech::{
    ISpObjectToken, ISpRecoContext, ISpRecoGrammar, ISpRecoResult, ISpRecognizer, ISpStream,
    ISpVoice, SpInprocRecognizer, SpMMAudioIn, SpStream, SpVoice, SPEI_END_SR_STREAM,
    SPEI_FALSE_RECOGNITION, SPEI_HYPOTHESIS, SPEI_RECOGNITION, SPEI_RESERVED1, SPEI_RESERVED2,
    SPEVENT, SPEVENTENUM, SPFM_CREATE_ALWAYS, SPFM_OPEN_READONLY, SPF_DEFAULT, SPLO_STATIC,
    SPRS_ACTIVE,
};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoTaskMemFree, CLSCTX_ALL, COINIT_MULTITHREADED,
};

pub use windows::core::Result;

/// sapi.h's SPDFID_WaveFormatEx: the stream format is the WAVEFORMATEX given.
const SPDFID_WAVE_FORMAT_EX: GUID = GUID::from_u128(0xc31adbae_527f_4ff5_a230_f62bb61ff70c);
/// sapi.h's SP_GETWHOLEPHRASE.
const WHOLE_PHRASE: u32 = u32::MAX;
/// sapi.h's SPET_LPARAM_IS_OBJECT: the event's lParam holds a reference to release.
const LPARAM_IS_OBJECT: i32 = 2;
const LPARAM_IS_POINTER: i32 = 3;
const LPARAM_IS_STRING: i32 = 4;

/// Where the recogniser listens.
pub enum Source<'a> {
    /// The default microphone.
    Microphone,
    /// A WAV file (the measurement).
    File(&'a Path),
}

fn init() {
    // SAFETY: once per thread; a repeat (or another apartment already chosen) returns an error that changes nothing.
    let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
}

fn bit(e: SPEVENTENUM) -> u64 {
    1u64 << e.0
}

/// SPFEI(): an event's bit, with the two reserved bits SAPI checks for.
fn interest(events: &[SPEVENTENUM]) -> u64 {
    events
        .iter()
        .map(|e| bit(*e))
        .fold(bit(SPEI_RESERVED1) | bit(SPEI_RESERVED2), |a, b| a | b)
}

/// The installed recogniser's name ("Microsoft Speech Recognizer 8.0 for Windows (English - US)"), or None when
/// Windows has none: the voice key is then not shown.
pub fn recognizer() -> Option<String> {
    init();
    // SAFETY: COM objects created and released on this thread; the name is copied out and freed.
    unsafe {
        let reco: ISpRecognizer = CoCreateInstance(&SpInprocRecognizer, None, CLSCTX_ALL).ok()?;
        let token: ISpObjectToken = reco.GetRecognizer().ok()?;
        let name: PWSTR = token.GetStringValue(PCWSTR::null()).ok()?;
        let text = name.to_string().ok();
        CoTaskMemFree(Some(name.0 as *const _));
        text
    }
}

fn text_of(result: &ISpRecoResult) -> Option<String> {
    let mut text = PWSTR::null();
    // SAFETY: SAPI allocates the text with CoTaskMemAlloc; it is copied and freed.
    unsafe {
        result
            .GetText(WHOLE_PHRASE, WHOLE_PHRASE, true, &mut text, None)
            .ok()?;
        let s = text.to_string().ok();
        CoTaskMemFree(Some(text.0 as *const _));
        s
    }
}

/// Releases what an event holds (SpClearEvent).
fn clear(event: &SPEVENT) {
    let kind = event._bitfield >> 16;
    // SAFETY: per SAPI's contract for each lParam type.
    unsafe {
        match kind {
            LPARAM_IS_OBJECT if event.lParam.0 != 0 => {
                drop(IUnknown::from_raw(event.lParam.0 as *mut _))
            }
            LPARAM_IS_POINTER | LPARAM_IS_STRING if event.lParam.0 != 0 => {
                CoTaskMemFree(Some(event.lParam.0 as *const _))
            }
            _ => {}
        }
    }
}

/// Listens once with dictation, and with `phrases` (the catalogue's titles, made sayable by `clean::speakable`)
/// offered beside it, so a spoken title can be heard as the title rather than as the nearest everyday words. `heard`
/// is called with each hypothesis (what is heard so far), and the final phrase is returned, or None when nothing was
/// recognised before `max`, the end of a file, or `cancel`.
pub fn listen(
    source: Source,
    max: Duration,
    cancel: &AtomicBool,
    phrases: &[String],
    mut heard: impl FnMut(&str),
) -> Result<Option<String>> {
    init();
    // SAFETY: COM objects created, used and released on this thread; events are cleared as they are read.
    unsafe {
        let reco: ISpRecognizer = CoCreateInstance(&SpInprocRecognizer, None, CLSCTX_ALL)?;
        match source {
            Source::Microphone => {
                let mic: IUnknown = CoCreateInstance(&SpMMAudioIn, None, CLSCTX_ALL)?;
                reco.SetInput(&mic, true)?;
            }
            Source::File(path) => {
                let stream: ISpStream = CoCreateInstance(&SpStream, None, CLSCTX_ALL)?;
                stream.BindToFile(
                    &HSTRING::from(path.as_os_str()),
                    SPFM_OPEN_READONLY,
                    None,
                    None,
                    0,
                )?;
                reco.SetInput(&stream, false)?;
            }
        }
        let context: ISpRecoContext = reco.CreateRecoContext()?;
        context.SetNotifyWin32Event()?;
        let wanted = interest(&[
            SPEI_RECOGNITION,
            SPEI_HYPOTHESIS,
            SPEI_FALSE_RECOGNITION,
            SPEI_END_SR_STREAM,
        ]);
        context.SetInterest(wanted, wanted)?;
        let grammar: ISpRecoGrammar = context.CreateGrammar(0)?;
        grammar.LoadDictation(PCWSTR::null(), SPLO_STATIC)?;
        grammar.SetDictationState(SPRS_ACTIVE)?;
        if !phrases.is_empty() {
            use windows::Win32::Media::Speech::{
                SPRAF_Active, SPRAF_TopLevel, SPSTATEHANDLE, SPWT_LEXICAL,
            };
            let mut start = SPSTATEHANDLE::default();
            grammar.GetRule(
                windows::core::w!("titles"),
                0,
                (SPRAF_TopLevel.0 | SPRAF_Active.0) as u32,
                true,
                &mut start,
            )?;
            for phrase in phrases {
                // A phrase SAPI cannot take (a word it cannot pronounce) is left out; the rest still count.
                let _ = grammar.AddWordTransition(
                    start,
                    SPSTATEHANDLE::default(),
                    &HSTRING::from(phrase.as_str()),
                    windows::core::w!(" "),
                    SPWT_LEXICAL,
                    1.0,
                    std::ptr::null(),
                );
            }
            grammar.Commit(0)?;
            grammar.SetRuleState(PCWSTR::null(), std::ptr::null_mut(), SPRS_ACTIVE)?;
        }

        let until = Instant::now() + max;
        let mut last: Option<String> = None;
        while Instant::now() < until && !cancel.load(Ordering::Relaxed) {
            let _ = context.WaitForNotifyEvent(100);
            loop {
                let mut event = SPEVENT::default();
                let mut fetched = 0u32;
                if context.GetEvents(1, &mut event, &mut fetched).is_err() || fetched == 0 {
                    break;
                }
                let id = SPEVENTENUM(event._bitfield & 0xffff);
                let result = || {
                    (event._bitfield >> 16 == LPARAM_IS_OBJECT && event.lParam.0 != 0)
                        .then(|| IUnknown::from_raw_borrowed(&(event.lParam.0 as *mut _)).cloned())
                        .flatten()
                        .and_then(|u| u.cast::<ISpRecoResult>().ok())
                        .and_then(|r| text_of(&r))
                };
                let outcome = match id {
                    SPEI_HYPOTHESIS => {
                        if let Some(t) = result() {
                            heard(&t);
                            last = Some(t);
                        }
                        None
                    }
                    SPEI_RECOGNITION => Some(result()),
                    SPEI_FALSE_RECOGNITION => Some(None),
                    SPEI_END_SR_STREAM => Some(last.clone()),
                    _ => None,
                };
                clear(&event);
                if let Some(done) = outcome {
                    let _ = grammar.SetDictationState(windows::Win32::Media::Speech::SPRS_INACTIVE);
                    return Ok(done);
                }
            }
        }
        let _ = grammar.SetDictationState(windows::Win32::Media::Speech::SPRS_INACTIVE);
        Ok(None)
    }
}

/// Speaks `text` with Windows' default desktop voice into a 16 kHz, 16-bit mono WAV at `path` (the measurement).
pub fn speak_to_file(text: &str, path: &Path) -> Result<()> {
    init();
    let format = WAVEFORMATEX {
        wFormatTag: WAVE_FORMAT_PCM as u16,
        nChannels: 1,
        nSamplesPerSec: 16_000,
        nAvgBytesPerSec: 32_000,
        nBlockAlign: 2,
        wBitsPerSample: 16,
        cbSize: 0,
    };
    // SAFETY: COM objects created, used and released on this thread; `format` outlives the bind.
    unsafe {
        let voice: ISpVoice = CoCreateInstance(&SpVoice, None, CLSCTX_ALL)?;
        let stream: ISpStream = CoCreateInstance(&SpStream, None, CLSCTX_ALL)?;
        stream.BindToFile(
            &HSTRING::from(path.as_os_str()),
            SPFM_CREATE_ALWAYS,
            Some(&SPDFID_WAVE_FORMAT_EX),
            Some(&format),
            0,
        )?;
        voice.SetOutput(&stream, true)?;
        voice.Speak(&HSTRING::from(text), SPF_DEFAULT.0 as u32, None)?;
        voice.WaitUntilDone(u32::MAX)?;
        stream.Close()
    }
}
