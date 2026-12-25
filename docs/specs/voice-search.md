# Voice search (Phase 21, ADR-0043)

The TV keyboard's voice key: say what to search for, see it written as it is heard, and it is typed into the field.
Nothing leaves the PC.

## 1. Engines

| Engine | Where | What |
|---|---|---|
| Windows' own speech (SAPI 5, in-process recognizer, dictation) | every tier, when Windows has a desktop recognizer for a language (`HKLM\SOFTWARE\Microsoft\Speech\Recognizers`; English and others come with Windows, more from Settings, Time & language, Speech) | the default microphone, recognised on the PC |
| Whisper | Tier 2 (`tiers.rs`), once its model is downloaded behind a button with its size (ADR-0014) | better with names and accents |

Not used: `Windows.Media.SpeechRecognition` (needs package identity, which the unsigned release cannot have, and its
dictation is an online service); the retired Windows Speech Recognition app (SAPI's engine stays and is what is used).

## 2. The flow

1. The voice key is shown only when an engine is available (`voice_status`).
2. Pressed (A on it, or the keyboard's V): listening; what is heard so far is shown above the field (SAPI's
   hypotheses), the field itself unchanged.
3. The phrase ends when the recogniser says so (a second or so of quiet) or after 8 seconds; B cancels.
4. The final text, cleaned (section 3), replaces the field's text, and search runs as for typing.

## 3. Cleaning what was heard (`crates/voice/src/clean.rs`)

- Spaces collapsed, ends trimmed, trailing `.`, `?`, `!` dropped.
- A leading command word is dropped: "search for", "search", "find", "look for", "play", "show me".
- Nothing else is changed: titles keep their words and casing.

## 4. Measured (`eval voice`)

Without anyone speaking: Windows' own text-to-speech (a desktop voice) speaks each query of the search set into a
16 kHz mono WAV, and the recogniser reads it back with dictation. Recorded: word accuracy (1 minus the word error rate)
and how many queries come back exactly after cleaning. It is synthetic speech, said so wherever the number appears; a
person's voice is the author's check.

## 5. Unavailable

No recogniser for any language: the voice key is not shown, and Settings, Controller says how to add a speech language
in Windows. The microphone blocked for desktop apps (Settings, Privacy, Microphone): the listen fails, and the keyboard
says where to allow it.

## Whisper on Tier 2 (D100)

On a Tier 2 PC (`Capability::LocalTranscription`) the voice key is heard by Whisper instead of Windows' speech, once
its files are fetched: Settings, Controller, Voice search, a button that says their size first (79 MB, ADR-0014),
each file checked against its pinned SHA-256 and deleted if it fails (`sinephile_catalogue::assets::speech_assets`).

- **The engine**, `crates/whisper`: Whisper base.en, quantised, on ONNX Runtime. The log-mel spectrogram exactly as
  Whisper's feature extractor makes it; the encoder once; the plain decoder per token over the sequence so far (a
  spoken title is a dozen tokens), greedy, with the model's suppress lists and everything above the end of text
  masked; a phrase said three times over cut to once (a greedy loop). No Windows API: tested anywhere the model is.
- **The microphone**, `crates/voice/src/mic.rs`: WASAPI in shared mode, asking for 16 kHz mono floats, which Windows
  converts to itself. The search ends after speech and 0.8 s of quiet (`speech_end`: the room's level from the first
  0.3 s, three times it, never below a floor); nothing heard gives nothing, rather than Whisper's invented words for
  silence. Whisper is loaded at the first listen that needs it, and kept.
- **Measured** (`eval voice --whisper`, docs/eval-results.md): titles found first 33/43 = 76.7% against 26/43 for
  Windows' own speech; word accuracy 72.9% against 58.5%; slowest clip 324 ms on the Tier 2 dev machine.

Live capture is not tested automatically: a test must not open the author's microphone. It is in docs/MANUAL_TESTS.md.
