# Phase 27 — Connected Playback

**Status:** in_progress · **Depends on:** 11 · **Sessions:** 2

> The single file a session reads to know what it is doing. Generated from
> `SPEC.md` §15 by `tools/phasedoc/generate.py`. Working file, not a document.

## Goal

Playback leaves the desktop.

## Deliverables

**DLNA/UPnP renderer discovery** and casting, with the app as a full remote (transport controls, seek, track selection). **Chromecast** support via the Cast protocol, with conversion by the shipped libmpv where the receiver doesn't support the source (ADR-0070), and only then. A local HTTP serving layer so a cast device can pull from the torrent stream. **Watch Together**: synchronised playback with a friend, directly between the two PCs, or by a tiny optional self-hosted relay when no way between them is open (ADR-0071; no mandatory server), with play/pause/seek sync, drift correction, and text chat. A join-by-link or join-by-code flow.

## Exit criteria

- [ ] **E1** Casting works to at least one real DLNA renderer and one Chromecast.
- [ ] **E2** Transcoding engages only when required, and is documented.
- [ ] **E3** Watch Together keeps two clients within 500 ms of each other over a 90-minute film.
- [ ] **E4** Watch Together degrades gracefully when a peer disconnects.
- [ ] **E5** No mandatory server component was introduced.

## Subtasks

- [ ] **27.0** Casting to a DLNA renderer: found on the network, played, paused, sought and its tracks chosen from here; what is played served from this PC to that one device, with a token.
- [ ] **27.1** Chromecast: found, launched, controlled; what the receiver cannot play made into what it can, and only then.
- [ ] **27.2** Watch Together: a room by link or code, in step within 500 ms, a peer that leaves, chat; with no server anyone has to run.
- [ ] **27.3** All of it by mouse, keyboard and pad; checked against a renderer, a receiver and a peer made on this PC, every rule seen to fail; judged in the real window.
- [ ] **27.4** docs/specs/connected.md, the learning note, SETUP and the documents, regression check, close.

## Learning note

DLNA/UPnP discovery; the Cast protocol; transcoding versus remuxing; a sealed connection from a shared secret; clock synchronisation and drift correction.

---

<!-- subtask log: appended during the phase -->

## Work log
