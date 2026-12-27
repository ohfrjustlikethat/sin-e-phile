# Manual test plan

The things automation cannot judge: playback quality, subtitle rendering fidelity,
UI responsiveness under load, and the feel of the discovery rails.

> **Status: Phase 11.** The playback checklist below is the first written out in full.
> Checklists are added by the phase that makes them testable.
>
> **Run this before merging any phase that touches playback or UI** (`SPEC.md`
> §12.3). Record the result as `manual: <what you did and observed>` evidence in
> `PROJECT_STATE.json` — that is an accepted evidence form under §10.8, and the only
> one for criteria a human must judge.

## Checklists, by the phase that adds them

| Checklist | Added in |
|---|---|
| Window behaviour, tier detection, crash handling | 1 |
| Design system: keyboard navigation, focus order, reduced motion | 2 |
| Playback quality, seeking, hardware decode, track switching | 8 |
| Subtitle rendering fidelity, especially ASS/SSA positioning | 10 |
| Pause overlay, scrub thumbnails, next-episode flow | 11 |
| Review queue ergonomics — 20 ambiguous items in under a minute | 12 |
| Onboarding with fresh eyes, on an actual non-technical person | 14 |
| Discovery rails: are the recommendations any good? (Phase 18 E5, below) | 17, 18 |
| Tier 0 experience on genuinely constrained hardware (the Phase 22 batch, below) | 21, 22 |

## Standing checks, every UI phase

- [ ] Every interactive element reachable by keyboard, with a visible focus ring
- [ ] `prefers-reduced-motion` respected
- [ ] Correct at 100%, 150% and 200% DPI
- [ ] No layout shift as images load
- [ ] Every empty state is designed, not blank
- [ ] Artwork-free state looks deliberate, not broken (ADR-0013)

## The batch after Phase 26 (2026-12-27): everything still waiting for the author, in one list

Each line is a check from a list further down, which says how. Any order, any day; say what happened, a word each is enough.
On an installed release with your own data (`npm run release` builds the installer).

**At the desk, about half an hour**

- [ ] Leave a playing film with B or Escape: does the picture shrink into its poster smoothly? (19 E11)
- [ ] Look at the seven first-run screens in `docs/design/review/phase-19/`: is each one beautiful? (14 E6)
- [ ] The keyboard's play/pause key, and the film's title and poster in Windows' volume flyout. (21 E2)
- [ ] A magnet link clicked in the browser. (21 E3)
- [ ] The app at 100%, 150% and 200% display scale, and dragged between two monitors if you have them. (21 E5)
- [ ] Three well-seeded films from Streams: seconds to the picture; and Home scrolled fast for ten seconds. (22 E1)
- [ ] Downloads bound to the VPN, then the VPN dropped: does the download stop? (7 E7)

**With your accounts**

- [ ] Trakt: play one film to its credits and another to half; what does Trakt show? (20 E1)
- [ ] AniList: Sync now, then read a chapter here and look there. (26 E5)
- [ ] Your Watchlist's four views: does each hold what its name says? (20 E4)

**With another screen, and a friend** (Phase 27)

- [ ] Your Samsung Smart Monitor: in the player, "Play on", and choose it. (27 E1)
- [ ] A Chromecast, if you or somebody you know has one: the same. (27 E1)
- [ ] A friend in another home, with their own copy of a film: "Watch together". (27 E3)

**An evening on the sofa, with the pad**

- [ ] Three or four episodes of a show of yours: Skip intro and the next episode, right or wrong. (24 E1, E4)
- [ ] A folder of your manga or books: right shelves, right order, and Guided View on a chapter.
- [ ] Your own playlist in Live, if you have one, and a recording with the PC asleep.

**On a weak PC, or this one with `python tools\tier0\launch.py -- sin-e-phile.exe`**

- [ ] Is it good to use, or only working? What felt slow? (22 E5)

## Playback, on every tier (Phase 11, E5)

Run in the real window, once per tier. A debug build takes `SINEPHILE_TIER=modest|standard|capable`
(the tier override from the first frame) and `SINEPHILE_AUTOPLAY=<path or address>` (plays it on
launch); both are compiled out of release builds. Rebuild the exe after `npm run build`: a debug
exe embeds the frontend it was compiled with.

Use a local file with a sidecar `.srt` that is offset by over a minute, and the same file served
over HTTP for the stream (`python -m http.server --bind 127.0.0.1`). Delete
`data/cache/subtitles/aligned` first so the aligner really runs.

- [ ] **Local file:** the first frame arrives; `player_state` shows hardware decode.
- [ ] **Subtitles:** on Standard and Capable the log says `aligned: … offset …`; on Modest
      (no speech alignment, §8) it says the file fits the length and is loaded as it is.
- [ ] **Pause:** Space shows the overlay in < 200 ms (`window.__pauseMs`). A file the
      catalogue knows gets the right-hand panel; a bare file gets no panel, not an empty one.
- [ ] **Scrub thumbnails:** `scrub_thumbs` returns sheets within 30 s.
- [ ] **Statistics (I):** codec, size, decoder, bitrates (kbit/s below one megabit), dropped
      frames, buffer, delays.
- [ ] **Shortcuts (?)** opens; Esc closes it.
- [ ] **Mini player (Ctrl+M):** the app returns with the film in a corner, its keys are the
      app's again, and Ctrl+M brings the film back.
- [ ] **Picture in picture (Ctrl+P):** a small always-on-top window; Ctrl+P restores the exact
      size and position.
- [ ] **Stream:** the same over HTTP: first frame, pause overlay, statistics.
- [ ] No `ERROR` or panic in the log.

**Last run: 2026-11-07, Phase 11 close.** All boxes, all three tiers. Screenshots in
`docs/evidence/phase-11/`; the numbers are in `PROJECT_STATE.json` under Phase 11 E5.

## Discovery on your own taste (Phase 18, E5: "the real acceptance test")

The author, on their own profile in the installed release, after at least ten films rated or finished (a blind spot is
said only after ten, and a country only once Wikidata has been asked about everything met: the hourly check does it).
**To rate ten quickly** (ADR-0056): Home's "Rate films" card while under ten, or Settings → your taste → Rate more
films; or the stars under any film's title, or X / right click on any card.

- [ ] Home shows "Where your taste points", and at least two discovery rails (a stretch, a bridge, the canon, deep cuts,
      or a blind spot), each card saying why. Write down any label that reads as false.
- [ ] **At least three films you had not heard of and want to watch**, from any discovery rail, a mood shelf or
      Surprise me. Name them, and the rail each came from. (E5 is met by these three, in your words.)
- [ ] X on a card (or a right click) rates it (stars; a show's "Rate seasons…"), and on a recommendation offers Not for
      me, Not right now, Already seen; the card becomes an Undo, and the title is gone from Home next time. Undo brings
      it back.
- [ ] Ratings (ADR-0056): a film's stars under its title, half stars by mouse, arrows or the pad; a show's season header
      has its stars and the show says "your average"; the end card's stars; Rate films asks one film after another.
- [ ] Continue watching: the × on a card (mouse), X → Remove, or the title page's link takes it out; playing it again
      brings it back. No line under the row's name.
- [ ] Comfort to Adventure (Settings, your taste): at Adventure Home has more discovery rails; at Comfort, fewer.
- [ ] Surprise me (the word left of Search, or RT on the pad) opens a film's page.
- [ ] Today's two mood shelves read as their moods.

**Not yet run.** Asked of the author in the Phase 19 batch.


## Browsing surfaces (Phase 19: E11 in the real window, E13 the screenshot set)

The author, on the installed release (or `npm run tauri dev`), with a real library folder and a controller to hand.

- [ ] **E11, leaving the player:** play any film, then B (or Escape). The picture shrinks into the film's poster on its
      page, smoothly (no stutter, no flash of the page behind it). With Windows' animation effects off (Settings,
      Accessibility, Visual effects), the same leave is a quick dissolve instead.
- [ ] **E13, the screenshot set:** look through `docs/design/review/phase-19/` (`index.html` lays it out: every surface,
      1280 and 1920 wide, without artwork and with stand-in pictures) against §9.0's question, *would this pass as a
      MUBI or Criterion screen?* Say which screens pass and which do not, and why; that is E13's evidence.
- [ ] A rail's Arrange: pin one, move it, hide one; Settings, Profile shows it back.
- [ ] Settings, About: System status says FFmpeg, the player, the keys and the disk truly for this PC.
- [ ] A film with an `Extras` folder beside it shows them under Extras on its page, and one plays.

**E13 signed off by the author on 2026-12-25** ("screenshots look good"). E11 and the rest are carried to Phase 20's
batch below.

## The watchlist and sync (Phase 20), with the checks carried in

The author, on the installed release with their own data.

- [ ] **E1, Trakt on your own app:** in Settings, Profile, Trakt, follow the three steps (make a Development app on
      trakt.tv, paste its client id, approve the code). Then play a film past its credits and stop: it should be on
      your Trakt history within a minute, once. Play another and stop at about half: Trakt should keep the place, not
      the watch. Say what Trakt showed; that is E1's evidence.
- [ ] **Sync both ways:** rate a film here and another on trakt.tv, then Sync now: each side has both, and Settings says
      what moved.
- [ ] **E4, the smart views on your own Watchlist:** Watchlist, then each view (Available now, Short enough for tonight,
      Matches your mood with two moods, Hard to find). Say whether each holds what its name says.
- [ ] **Phase 19 E11, leaving the player:** as above, in the real window, with animation effects on and off.
- [ ] **Phase 7 E7, the VPN:** with downloads bound to the VPN's adapter (Settings, Network), start a download and drop
      the VPN: the download stops rather than going on over the ordinary connection.
- [ ] **Phase 14 E6, every first-run screen:** the seven first-run shots in `docs/design/review/phase-19/` (The first
      run, 1 to 7): is each one beautiful? Say which are not.
- [ ] A backup: Settings, About, Back up now, then Restore that file: the summary counts what each profile received.

## Windows itself (Phase 21), with the checks carried in

The author, on the installed release with their own data. Phase 21's E2, E3 and E5 need your hands and your screens;
everything up to that is built and tested (docs/phases/phase-21-windows-platform-integration.md).

- [ ] **E5, high DPI and two monitors:** with Windows' display scale at 100%, then 150%, then 200%, play a film: the
      picture fills its frame with no seam or gap at any edge. If you have two monitors at different scales, drag the
      playing window from one to the other: the same. Say what you saw at each.
- [ ] **E2, the media keys and the flyout:** play a library film, then press your keyboard's play/pause key, and open
      Windows' volume flyout: it shows the film's title and poster, and its play/pause works. A Bluetooth remote or
      headphones' button, if you have one: the same.
- [ ] **E3, a magnet link from a browser:** in Settings, Windows, turn on "Offer sin-e-phile for magnet links" (then choose
      it in Windows' Default apps if another app holds them), then click a magnet link on a web page: sin·e·phile opens it, and starts playing it if asked.
- [ ] **Thumbnails in Explorer:** Settings, Windows, turn on "Posters as Explorer thumbnails", then open a library folder in
      Explorer with large icons: your films show their posters, watched ones marked in the corner; any other video
      shows Windows' own frame.
- [ ] **The jump list and toolbar:** right-click sin·e·phile on the taskbar: Continue watching lists your films; hover
      the taskbar button while a film plays: play, pause and skip buttons work.
- [ ] **Notifications:** with the window minimised, let a download finish: Windows says so.
- [ ] **Awake while playing:** play a film, then in an administrator terminal run `powercfg /requests`: sin·e·phile is
      listed under DISPLAY; pause for more than ten minutes and it is gone.
- [ ] **Voice search with your own voice:** on the TV keyboard, press the voice key and say a film's title: it is
      typed. On this PC (Tier 2), Settings, Controller, Voice search, "Use Whisper (79 MB)", then try the same titles
      again: say which heard you better.
- [ ] **The pad's system menu:** hold Menu: the system menu opens. Sleep the PC from it, wake it, then hold Menu again
      and Shut down (after its question). Say whether both did what they said.
- [ ] **Closing with downloads running:** start a download, close the window: it asks; choose "Keep downloading in
      the tray": the window goes, the tray icon shows progress, clicking it brings the window back.
- [ ] **Phase 20 E1, Trakt on your own app**, **Phase 19 E11, leaving the player**, **Phase 7 E7, the VPN** and
      **Phase 14 E6, every first-run screen**: as in the Phase 20 batch above, still waiting.

## The low-end machine (Phase 22: E5, and E1's rows that need a real screen or a real swarm), with the checks carried in

The author. Phase 22 measured every budget it could inside the constrained test configuration (ADR-0061:
`python tools/tier0/launch.py -- <the app>` runs it in a Windows job with 4 GB for the whole process tree, 2 CPUs and
hardware decode off; docs/PERFORMANCE.md). These need eyes, a real screen, or a real swarm. On a genuinely weak PC if you
have one; otherwise this PC inside that job, started from a terminal in the app's folder:
`python tools\tier0\launch.py -- sin-e-phile.exe` (the release folder; your own data).

- [ ] **E5, the Tier 0 experience is genuinely good:** open the app cold (after a restart of Windows), and note how long
      until Home's rails are there. Scroll Home down and across with the mouse and with a pad: does it keep up, or
      stutter? Open a title page, a person, Films and TV, Search, Settings, Downloads: does anything feel slow, look
      broken, or leave an empty space where something should be? Search for three films by title and three by what
      they are about: results under your fingers, or a wait? Say what you saw, and anything that felt worse than on
      the full PC.
- [ ] **E1, a film from your library:** play one (with sound on, nothing else playing), note when the picture comes;
      then play another straight after (the sound device is awake now). Both should be under half a second; the first,
      if your sound device was asleep, may be about a second (P16 asks whether the picture should come first).
- [ ] **E1, a healthy swarm:** play a popular film from Streams with many seeders: the picture under 8 seconds? Three
      films, the times you saw.
- [ ] **E1, Home's scroll:** scroll Home's rails fast for ten seconds, mouse and pad: any visible stutter?
- [ ] **I20, a busy sound device:** open a program that takes your sound device for itself (some games, a music
      player's "exclusive mode", or Windows' Sound settings, your device's Properties, Advanced, "Allow applications to
      take exclusive control", with such a program playing), then play a film: the picture comes at once, "No sound"
      shows beside the time, and the menu (Menu on the pad) offers "Try sound again", which works once that program
      has let go.
- [ ] **I19, HDR:** on an HDR display with Windows' "Use HDR" on, play an HDR film: it should look like HDR (bright
      highlights, not washed out); with "Use HDR" off, the same film should look natural, not dim or grey.
- [ ] **Phase 21's E2, E3 and E5**, **Phase 20 E1**, **Phase 19 E11**, **Phase 7 E7** and **Phase 14 E6**: as in the
      Phase 21 batch above, still waiting.

## An evening of episodes (Phase 24)

The author, with a season of a show you have not finished: from your TV folder, or streamed. Every part was built and
measured without you; what is missing is your own shows, which are newer than anything the detector could be tested on.

- [ ] **Skip intro on your own shows (E1, E4):** play three or four episodes of two or three shows in a row, from the start.
      From the second episode on, "Skip intro" should come up over the titles, and pressing it (A on the pad, Enter) should
      land on the first scene. Say which show, which episode and what happened whenever a button came up where there were
      no titles, or landed past the start of the story. No button at all is allowed; a wrong one is not.
- [ ] **The next episode:** let one run into its credits. The card should come up as the names do and not over the last
      scene, and the next one should start at once.
- [ ] **An evening:** set the sleep timer to the end of the episode; watch in Night mode for a while: is quiet speech
      clear, are loud scenes calm, does the sound "breathe"?
- [ ] **D108:** in the first second or two of a film, with the sound up, is there a click or a tiny gap?

## Live channels (Phase 25)

Only if you have a playlist of your own. Everything was built and measured against channels invented on this PC, which
behave better than a real service does.

- [ ] **Add it** (Live, by address, file or sign-in): do the names, categories and guide look right? Say which are odd:
      real lists are untidier than any I could invent.
- [ ] **Watch for half an hour**, changing channel often: how long until the picture (under 3 seconds)? Does one that does
      not come say why? Pause for five minutes and go on.
- [ ] **Record** something an hour ahead, put the PC to sleep, and see whether it wakes and the recording is in your
      library afterwards.
- [ ] **By pad, on the television:** the list, the guide, channel up and down, Y and X.

## Manga, comics and books (Phase 26, E5)

- [ ] **AniList, with your account (E5):** Settings, Profiles, AniList: follow the steps, then "Sync now". Do the
      works, chapters and stars on your list appear here (Reading, and each work's page)? Then finish a chapter or give
      stars here, wait half a minute, and look at your list on AniList: is it there? Anything it says it could not find:
- [ ] **Your own files:** add a folder of yours. Is each volume on the right shelf, under the right work? Say which file
      names went wrong: names are where real folders differ most from invented ones.
- [ ] **An evening with the pad, on the television:** read a chapter of a manga in Guided View (X). Does it ever cut a
      panel or go to them in the wrong order? The page and the book, for each time it did.
- [ ] **A webtoon and a novel**, if you have one: does the strip scroll without a jerk; are the letters right from the sofa?
- [ ] **What it suggests:** Reading, "For your taste", and "Like it, to read" on three films you love: would you?

## Another screen, and a friend (Phase 27, E1)

Everything here was built and measured against a television, a Chromecast, a router and a friend made on this PC. The Samsung
Smart Monitor on your network was only asked what it plays; nothing was put on it.

- [ ] **The Samsung Smart Monitor (E1):** play a film, "Play on", choose it. Windows may ask about the firewall: allow it. How many
      seconds to the picture? Then from here: pause, skip ten seconds, go to the middle, change the subtitles, the volume, and
      stop. Does it come back here at the right place? If the page said "Converted as you watch", what was the reason?
- [ ] **An MKV and an MP4** there, one after the other, and one in 4K if you have it.
- [ ] **A Chromecast (E1)**, the same steps. Say which model.
- [ ] **A friend in another home:** open a room, send them the code. Did the app say your router opened the door? Watch for ten
      minutes, with pauses and a skip by each. Is a line heard at the same moment on both (a phone call beside it tells)?
- [ ] **On the sofa, with the pad:** "Watch together" from Menu in the player, and a line typed there.
