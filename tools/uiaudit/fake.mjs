/**
 * tools/uiaudit/fake.mjs — the fake backend and the fake pad, shared by the audits that run the BUILT app
 * (controller.mjs, home.mjs). Inlined as the page's first script, so it exists before any module runs.
 * `window.__fakeOverrides`, set by an earlier script, replaces any of its answers; `window.__fakeDelayMs` makes every
 * answer that late (I74: the skeletons are seen).
 */
export const FAKE = `(() => {
  const SUNRISE = { id: 7, title: "Sunrise", year: 1927, kind: "film", why: "exact_title",
    made_by: "F. W. Murnau", runtime_minutes: 94, excerpt: null };
  // Ranked above the film: the grid still starts with the film (round 9).
  const DAYBREAK = { id: 8, title: "Daybreak Stories", year: 1990, kind: "series", why: "keyword",
    made_by: null, runtime_minutes: null, excerpt: null };
  const searchResponse = (q) => ({ hits: /sun/i.test(q) ? [DAYBREAK, SUNRISE] : [], searchable_titles: 900000,
    catalogue_partial: false, semantic: true, ready: true });
  const answers = {
    search: (a) => searchResponse(a.query),
    search_backfill: () => ({ found: 0, added: [] }),
    optional_assets: () => ({ assets: [{ name: "Meaning index", purpose: "Lets you search by describing a film.", bytes: 329537568, state: "absent", unusable_reason: null }], outstanding_bytes: 329537568, complete: false }),
    // Appendix F, I21: marked by hand, and remembered for the rest of the flow.
    // Phase 16 E3: a film with chapters, for the bumpers.
    player_chapters: () => [{ time: 0, title: "Opening" }, { time: 600, title: "The city" }, { time: 1500, title: null }],
    // Phase 24: an opening found in the film, offered to be skipped; night mode; the next subtitles.
    player_parts: () => [{ kind: "opening", from: 2000, to: 2062, skip: "ask" }],
    note_skip: () => null,
    skip_choices: () => ["opening", "recap", "credits"].map((kind) => ({ kind, chosen: null, now: "ask" })),
    choose_skip: () => null,
    night_mode: () => window.__night === true,
    set_night_mode: (a) => { window.__night = a.on; return null; },
    subtitle_next: () => ({ language: "en", title: "SDH · beside the film" }),
    episode_neighbours: () => ({ previous: null, next: null }),
    season_fetch: () => null,
    // Appendix F, I39: the watchlist, saved from the film page and read by its own page.
    title_watchlisted: () => window.__saved === true,
    set_watchlisted: (a) => { window.__saved = a.on; return null; },
    watchlist: () => (window.__saved === true
      ? [{ id: 7, title: "Sunrise", year: 1927, made_by: "F. W. Murnau", runtime_minutes: 94, note: null, progress: null, is_show: false, kind: "film" }] : []),
    // Phase 20, 20.1: the Watchlist page reads its list as entries, in an order the pad can change; named lists
    // start empty.
    list_entries: (a) => {
      if (a.list != null || window.__saved !== true) return [];
      const cards = {
        7: { id: 7, title: "Sunrise", year: 1927, made_by: "F. W. Murnau", runtime_minutes: 94 },
        8: { id: 8, title: "Nosferatu", year: 1922, made_by: "F. W. Murnau", runtime_minutes: 94 },
      };
      return (window.__listOrder ?? [7, 8]).map((id) => ({ card: { ...cards[id], note: null, progress: null, is_show: false, kind: "film" },
        priority: 0, note: null, added_at: "2026-12-25 10:00:00", tags: [] }));
    },
    move_in_list: (a) => {
      const order = (window.__listOrder ?? [7, 8]).filter((id) => id !== a.id);
      order.splice(a.to, 0, a.id);
      window.__listOrder = order;
      return null;
    },
    lists: () => [],
    // Phase 20, 20.4: Trakt not set up; the player's scrobbles go nowhere.
    trakt_status: () => ({ client_id: null, signed_in: false, synced_at: null, moved: null, queued: 0, conflicts: [], unplaced: [], last_error: null }),
    trakt_scrobble: () => null,
    // Appendix F, I59: no private session.
    private_session: () => false,
    // Phase 21, ADR-0060: nothing registered, no launch request.
    launch_request: () => null,
    now_playing: () => null,
    start_in_tv: () => false,
    audio_settings: () => ({ outputs: [{ id: "{0.0.0.00000000}.{speakers}", name: "Speakers" }], device: null, passthrough: false }),
    // Phase 23: a PC that names who is on screen, unless the page says it is a slower one.
    faces_status: () => ({ allowed: !window.__slowPc, ready: !window.__slowPc, bytes: 38928942 }),
    faces_on_screen: () => [3, 1].map((person_id) => ({ person_id, face: "data:image/svg+xml," + encodeURIComponent(
      '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10"><rect width="10" height="10" fill="#4a4640"/></svg>') })),
    subtitles_made_status: () => ({ allowed: !window.__slowPc, ready: !!window.__speechModel, bytes: 251590062, spoken: "en",
      making: window.__making ?? null }),
    subtitles_get_model: () => { window.__speechModel = true; return null; },
    subtitles_remove_model: () => { window.__speechModel = false; return null; },
    subtitles_make: (a) => { window.__making = { title: a.title, playing: true, done: 0.34 }; return null; },
    subtitles_make_stop: () => { window.__making = null; return null; },
    voice_status: () => ({ available: false, engine: null, whisper: { allowed: false, ready: false, bytes: 78638715 } }),
    shell_status: () => ({ choices: { menu: false, open_with: false, links: false, start_with_windows: false, thumbnails: false }, other_copy: null, links_held_elsewhere: false }),
    // Appendix F, I58: one daily copy, the database sound.
    backups: () => ({ copies: [{ day: "2026-12-25", bytes: 48000, path: "D:/data/backups/sinephile-backup-2026-12-25.json" }], integrity: [] }),
    list_views: () => ({ available: [], hard: [], tonight: [], tonight_unknown: 0, tonight_limit: 120, tonight_ends: 1410,
      mood: null, newly: [], moods: [{ key: "mood_slow", title: "Slow and beautiful" }] }),
    title_lists: () => [],
    title_watched: () => window.__watched === true,
    set_watched: (a) => { window.__watched = a.watched; return 1; },
    item_detail: () => ({ id: 7, title: "Sunrise", year: 1927, kind: "film", runtime_minutes: 94,
      synopsis: "A married farmer falls under the spell of a woman from the city.",
      credits: [{ person_id: 9, name: "F. W. Murnau", role: "director", character: null }] }),
    // Phase 19: a person's page, opened from "Directed by".
    person_works: () => ({ works: [
      { card: { id: 7, title: "Sunrise", year: 1927, made_by: "F. W. Murnau", runtime_minutes: 94, note: null, progress: null,
        is_show: false, kind: "film" }, part: "directed" },
      { card: { id: 8, title: "City Girl", year: 1930, made_by: "F. W. Murnau", runtime_minutes: 89, note: null, progress: null,
        is_show: false, kind: "film" }, part: "directed" }], seen: [7] }),
    // The paused film's details, long enough to scroll (Phase 16's right stick).
    filmography: () => [1922, 1924, 1926, 1927].map((year, i) => ({ id: 900 + i, title: "Film of " + year, year, kind: "film", part: "Part " + (i + 1) })),
    pause_details: () => ({ cast: Array.from({ length: 40 }, (_, i) => ({ person_id: i + 1, name: "Player " + (i + 1),
      part: "Part " + (i + 1) })), crew: [], ratings: [], more_like_this: [] }),
    // Asking the sources takes a real app a moment, and Play is disabled until they answer: with an instant answer the
    // flow missed focus going to the stars after the player, except when CI's runner was slow (2026-12-26).
    prepare_play: () => new Promise((r) => setTimeout(r, 400)).then(() => ({ title: "Sunrise", open: "https://films.example/sunrise.mp4", start: null,
      from: "Internet Archive", offered: 2, languages: ["en", "de"], original_language: null,
      qualities: ["full_hd", "hd"], unmet: null, why: "1080p · served directly",
      // Phase 16: the streams panel lists these; Play, the round Download and each row use them.
      candidates: [0, 1].map((index) => ({ title: index ? "Sunrise (1927) 720p" : "Sunrise (1927) 1080p",
        from: "Internet Archive", transport: "http", quality: index ? "720p" : "1080p", codec: "h264", total: 5 - index,
        sunk: null, unmet: null, local: false, chosen: index === 0, terms: [], index, hdr: false,
        size_bytes: 4.2 * 1024 ** 3, seeders: null, direct: true, audio: ["en"], subtitles: [], weak: null,
        downloadable: true })) })),
    play_candidate: (a) => "https://films.example/sunrise-" + a.index + ".mp4",
    player_pause_still: () => "data:image/gif;base64,R0lGODlhAQABAAAAACw=",
    dev_autoplay: () => null,
    // Phase 16 E7: a fresh install, then what the first run sets up by pad, remembered for the
    // rest of the flow (and read by Appendix F I38's "Finish setting up" card).
    library_folders: () => window.__folders,
    // The Films and TV Shows pages (Phase 16), passed through on the way to Watchlist.
    library_titles: () => [],
    // ADR-0048: posters, off until chosen; the fake has none to show.
    artwork_settings: () => ({ posters: !!window.__posters, tmdb: !!window.__tmdbSet }),
    set_show_posters: (a) => { window.__posters = a.on; return null; },
    poster: () => null,
    // Phase 16: profile pictures; none chosen in the flow.
    profile_picture: () => null,
    pick_picture: () => null,
    // Phase 19: the Films and TV Shows index (ADR-0058).
    browse: (a) => ({ cards: [{ id: 7, title: "Sunrise", year: 1927, made_by: "F. W. Murnau", runtime_minutes: 94, note: null,
      progress: null, is_show: false, kind: "film" }], total: 1, page: 0, pages: 1, letters: ["S"], focus: null }),
    browse_facets: () => ({ genres: [{ name: "Drama", count: 1 }], decades: [{ name: "1920", count: 1 }],
      countries: [{ name: "Germany", count: 1 }], movements: [] }),
    browse_makers: () => ["F. W. Murnau"],
    // Phase 16: the catalogue under Films and TV Shows, so neither tab is empty.
    catalogue_rails: (a) => [{ key: "most", title: a.shows ? "Most watched shows" : "Most watched films",
      items: [{ id: 7, title: "Sunrise", year: 1927, made_by: "F. W. Murnau", runtime_minutes: 94, note: null, progress: null, is_show: false, kind: "film" }] }],
    add_library_folder: (a) => {
      window.__folders.push({ id: window.__folders.length + 1, path: a.path, files: 0, scanned_at: null, scanning: true, reachable: true,
        watching: false, watch_error: null, last_change: null });
      return window.__folders.length;
    },
    addon_preview: (a) => ({ pasted: a.url, backend_id: "example-films", name: "Example Films", version: "1.0.0",
      description: "Films from an example source.", finds: "Finds films and episodes.", delivers: ["Streams"],
      host: "a.example", homepage: null, replaces: false }),
    addon_install: (a) => { window.__addon = a.pasted; return "example-films"; },
    sources_overview: () => ({ sources: [{ id: "archive", name: "Internet Archive", blurb: "Public-domain films.",
      addon_host: null, enabled: true, health: "Answering", last_error: null },
      ...(window.__addon ? [{ id: "example-films", name: "Example Films", blurb: "Films from an example source.",
        addon_host: "a.example", enabled: true, health: "Answering", last_error: null }] : [])], refused_addons: [] }),
    torrent_settings: () => ({ download_limit_kib: null, upload_limit_kib: null, peer_limit: 200, keep_seeding: false,
      bind_interface: window.__adapter ?? null, adapters: [{ name: "Ethernet", connected: true },
        { name: "VPN tunnel", connected: true }], engine_running: false }),
    set_torrent_settings: (a) => { window.__adapter = a.bindInterface; return null; },
    set_opensubtitles_key: (a) => { window.__osKey = a.key; return null; },
    set_tmdb_key: (a) => { window.__tmdbKey = a.key; return null; },
    // Phase 12 E5: twenty files waiting, answered by pad alone further down.
    library_review_count: () => window.__review.length,
    library_review: () => window.__review,
    resolve_review: (a) => {
      window.__review = window.__review.filter((i) => i.file_id !== a.fileId);
      return 0;
    },
    // Phase 13: the advisor under Play, Download, and the Downloads page.
    download_advice: () => ({ choice: "download", stall: 0.6, size_bytes: 4.2 * 1024 ** 3,
      sentence: "It would pause to buffer if streamed (1.8 MB/s against the 2.0 MB/s it needs), so download it first, about a minute.",
      download: window.__downloads[0]?.download ?? null }),
    download_title: (a) => {
      const d = { id: 1, media_item_id: a.id, title: "Sunrise", state: "active", backend: "librqbit", priority: 0,
        done_bytes: 1.7 * 1024 ** 3, total_bytes: 4.2 * 1024 ** 3, limit_kib: null, not_before: null,
        reason: a.reason, error: null, file_path: null };
      window.__downloads = [{ download: d, speed: 3.1 * 1024 ** 2, peers: 9 }];
      return d;
    },
    downloads: () => window.__downloads,
    download_pause: () => {
      window.__downloads.forEach((r) => { r.download.state = "paused"; r.speed = 0; });
      return null;
    },
    downloads_storage: () => ({ used_bytes: 0, free_bytes: 200 * 1024 ** 3, budget_bytes: null, items: [] }),
    home_ready: () => null,
    search_warm: () => null,
    on_close: () => "ask",
    library_health: () => ({ duplicates: [], gaps: [], unplayable: [], unprobed: 0 }),
    downloads_settings: () => ({ max_active: 3, budget_gib: null, auto_clear: false, qbittorrent_address: null,
      qbittorrent_user: null, qbittorrent_has_password: false }),
    // Phase 14: first run (the wizard), then Home's rails.
    onboarding_done: () => window.__onboarded,
    finish_onboarding: () => { window.__onboarded = true; return null; },
    update_profile: () => null,
    rate_title: () => null,
    // ADR-0056: ratings for any title; this profile has rated enough that Home does not ask.
    title_rating: () => null,
    rated_count: () => 12,
    show_ratings: () => ({ seasons: [], average: null }),
    in_continue_watching: () => false,
    taste_round: () => Array.from({ length: 12 }, (_, i) => ({ id: 100 + i, title: "Film " + (i + 1),
      year: 1930 + i * 8, made_by: "A Director" })),
    taste_input: () => ({ statements: { pace: null, ambiguity: null, era: null, subtitles: null, runtime: null, form: null }, love: null }),
    taste_preview: () => [],
    // Phase 15: the taste profile, and a correction to it.
    taste_profile: () => ({
      modes: [
        { anchor: 31, share: 0.6, examples: [], correction: window.__corrections[31] ?? null,
          sentence: "You gravitate toward horror, mostly from the 1970s and 80s (Night Fog, Cold Hands, The Pale House)." },
        { anchor: 32, share: 0.4, examples: [], correction: window.__corrections[32] ?? null,
          sentence: "You also love documentary, mostly from the 2010s." },
      ],
      axes: ["You tend to walk out of war."],
    }),
    correct_taste: (a) => { window.__corrections[a.anchor] = a.correction; return null; },
    // Phase 18: Surprise me chooses Sunrise.
    surprise_me: () => ({ id: 7, note: "Like Stalker, but from the 1920s", on_this_pc: false }),
    home: () => [{ key: "loved", title: "Widely loved", items: [{ id: 7, title: "Sunrise", year: 1927,
      made_by: "F. W. Murnau", runtime_minutes: 94 }] },
      // Phase 16 E3: a rail long enough to run off the screen, for the right stick.
      { key: "taste", title: "For you", items: Array.from({ length: 24 }, (_, i) => ({ id: 300 + i,
        title: "Rail film " + (i + 1), year: 1950 + i, made_by: "A Director", runtime_minutes: 100 })) }],
    // Phase 14: two profiles, so Who's watching? opens on launch; Jon's has a PIN.
    profiles: () => window.__profiles,
    switch_profile: (a) => {
      if (a.id === 1 && a.pin !== "2468") throw "that PIN is not right";
      window.__profiles.forEach((p) => { p.active = p.id === a.id; });
      return window.__profiles.find((p) => p.id === a.id);
    },
    // Phase 16: subtitles found and chosen in the player.
    subtitle_offers: () => [
      { file_id: "3", language: "en", hash_match: true, downloads: 5, release: "Sunrise.1927.BluRay" },
      { file_id: "2", language: "en", hash_match: false, downloads: 10, release: "Sunrise.1927.WEB" },
    ],
    subtitle_choose: () => "aligned: offset +1200 ms",
    // Phase 16 E2: the subtitles' delay, which the backend keeps and returns.
    subtitle_nudge: (a) => (window.__subDelay = (window.__subDelay ?? 0) + a.deltaMs),
    set_subtitle_settings: () => null,
    tmdb_status: () => ({ has_key: !!window.__tmdbKey, fetched_on: null }),
    staying_current: () => [],
    // Phase 16: the catalogue keeps itself current.
    catalogue_status: () => ({ refreshed_at: "2026-11-08T06:21:10Z", titles_added: 885, episodes_added: 7951,
      running: false, ready: true, building: null, percent: 100 }),
    refresh_catalogue: () => true,
    subtitle_settings: () => ({ settings: { languages: ["en"], always: false, font: "Segoe UI", size: 46,
      position: 95, background: false }, has_key: !!window.__osKey, used_today: 0, budget: 5, server_remaining: null }),
  };
  let nextId = 1;
  window.__calls = [];
  window.__downloads = [];
  window.__onboarded = false;
  window.__folders = [];
  window.__corrections = {};
  window.__profiles = [
    { id: 1, name: "Jon", is_default: true, avatar_colour: "slate", is_kids: false, has_pin: true, active: true },
    { id: 2, name: "Mina", is_default: false, avatar_colour: "ochre", is_kids: false, has_pin: false, active: false },
  ];
  const monster = (id, kind, runtime) => ({ media_item_id: id, kind, title: "Monster", year: 2004,
    runtime_minutes: runtime, made_by: null, synopsis: null });
  window.__review = Array.from({ length: 20 }, (_, i) => ({ file_id: i + 1,
    name: "Monster - " + String(i + 1).padStart(2, "0") + " [DVD].mkv", folders: "Anime", minutes: 24, height: 480,
    read_title: "Monster", read_year: null, read_episode: "Episode " + (i + 1), same_name: 0,
    options: [monster(10, "anime_series", 24), monster(11, "series", 45)] }));
  // A page may set answers of its own before this runs (tools/uiaudit/home.mjs): they replace the fake's.
  Object.assign(answers, window.__fakeOverrides ?? {});
  window.__on = {};
  window.__cbs = {};
  window.__emit = (event, payload) => (window.__on[event] ?? []).forEach((h) => window.__cbs[h]?.({ event, id: h, payload }));
  window.__TAURI_INTERNALS__ = {
    invoke: async (cmd, args) => {
      window.__calls.push([cmd, args ?? {}]);
      // An event's handler is kept, so the flow can send what the backend would (__emit).
      if (cmd === "plugin:event|listen") { (window.__on[args.event] ??= []).push(args.handler); return nextId++; }
      const f = answers[cmd];
      if (window.__fakeDelayMs) await new Promise((r) => setTimeout(r, window.__fakeDelayMs));
      return f ? f(args ?? {}) : null;
    },
    transformCallback: (fn) => { const id = nextId++; window.__cbs[id] = fn; return id; },
    unregisterCallback: () => {},
    convertFileSrc: (s) => s,
    metadata: { currentWindow: { label: "main" }, currentWebview: { windowLabel: "main", label: "main" } },
  };
  const buttons = Array.from({ length: 17 }, () => ({ pressed: false, touched: false, value: 0 }));
  const pad = { id: "Xbox Wireless Controller (simulated)", index: 0, connected: true, mapping: "standard",
    timestamp: 0, axes: [0, 0, 0, 0], buttons };
  window.__padSet = (b, down) => { buttons[b] = { pressed: down, touched: down, value: down ? 1 : 0 }; pad.timestamp++; };
  window.__padAxis = (i, v) => { pad.axes[i] = v; pad.timestamp++; };
  navigator.getGamepads = () => [pad, null, null, null];
})();`;
