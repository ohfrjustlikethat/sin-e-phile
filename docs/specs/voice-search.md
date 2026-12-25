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
