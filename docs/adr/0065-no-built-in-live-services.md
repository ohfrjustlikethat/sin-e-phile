# 0065 — No live service is built in: the three free ones do not allow it

- **Status:** Accepted 2026-12-26 (ADR-0040: decided and recorded, not waited on). The careful side of `SPEC.md` §2.1,
  so nothing is lost by taking it; the author can reverse it by asking for a service whose terms allow this.
- **Date:** 2026-12-26
- **Phase:** 25
- **Amends:** `SPEC.md` §15 Phase 25's deliverables, and ADR-0010's note that three services "are permitted allowlist
  additions when" this phase is built.
- **Adds to `tools/guard/allowlist.txt`:** nothing.

## Context

Phase 25 was to offer three free, advertising-paid services (Pluto TV, Samsung TV Plus, Plex) as choices a person could
switch on, each with an ADR that says "why it is unambiguously legal" (ADR-0010). Free to watch is not the same as free
to build on, so their terms were read first, on 2026-12-26:

| Service | What its terms say | A way in for other apps |
|---|---|---|
| Pluto TV (terms of November 7th, 2024) | A person agrees not to "access the Services using any interface other than ours", nor to use "unauthorized automated means to gather data"; its player may be embedded only when "expressly authorized by us in writing" | none published |
| Plex | No use "in any manner not expressly permitted herein" | none published for its free channels |
| Samsung TV Plus | The page would not give its text to a plain request, so its terms are **unread** | none published |

What open-source projects do is ask each service's own app interface as if they were that app, and play the address that
comes back, usually without the service's advertising reports. That is an interface other than theirs.

## Decision

1. **None of the three is built in**, not as a default and not as a choice. "Unambiguously legal" cannot honestly be
   written about them, and the allowlist's worth is that every line of it can be defended.
2. **Live Channels starts empty and says why**: the person adds a playlist by address, a file, or a service's sign-in
   (Xtream). What they paste is theirs, as an add-on's address is (ADR-0047). The app names and suggests none.
3. **The door stays open.** A service that publishes an interface for other apps, or says yes in writing, can be added
   by an ADR that quotes it.

## Options not taken

- **Build them anyway, off by default.** Off by default moves the choice to the person; it does not change what the
  terms say, and the code that does it would be this repository's.
- **Ship the addresses other projects publish.** That is a bundled catalogue of somebody else's streams, which §2.1
  forbids whoever compiled it.
- **Open the services' websites inside the app.** Allowed or not, it is a browser with adverts in it, with none of what
  this phase builds: the guide, recording, pausing.

## Consequences

- The page has nothing on it until something is added, so its empty state has to be good, and adding must be one field.
- Phase 28's reading of the allowlist line by line has three fewer lines to defend.
- Worth telling in an interview: the plan said three services, reading their terms said none.
