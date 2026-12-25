/**
 * tools/shots/shots.mjs — Phase 19's screenshot review set (E13), and the README's screenshots.
 *
 * Every surface, at 1280x800 and 1920x1080, without artwork (the design itself, and a default install) and with it.
 * Captured from the BUILT app (`npm run build` first) in headless Chrome with the audits' fake backend
 * (tools/uiaudit/fake.mjs) and a small catalogue of real films' facts below: no window of the author's desktop is
 * touched (D94 retired tools/shots/capture.ps1, which typed into the real window), and no data of theirs is read.
 *
 * WITH ARTWORK, THE PICTURES ARE STAND-INS: abstract tones drawn here, one per title, not posters. Real posters are
 * other people's work and do not belong in a public repository; the review is of the layout with pictures in it.
 *
 * Usage:  node tools/shots/shots.mjs [--out docs/design/review/phase-19]
 *         node tools/shots/shots.mjs --dpi [--out docs/design/review/phase-21/dpi]
 *
 * --dpi (Phase 21, E5): a 1920x1080 screen as Windows lays it out at 100, 150 and 200 %: the page gets 1920x1080,
 * 1280x720 and 960x540 CSS pixels at a device scale of 1, 1.5 and 2. Each surface is captured and measured: nothing
 * runs off the side (no horizontal overflow), and every masthead button is on the screen. Any miss fails the run.
 */
import { spawn, spawnSync } from "node:child_process";
import { createServer } from "node:net";
import { tmpdir } from "node:os";
import { existsSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { createServer as createHttpServer } from "node:http";
import { extname, resolve } from "node:path";
import { setTimeout as sleep } from "node:timers/promises";
import { FAKE } from "../uiaudit/fake.mjs";

const ARGS = process.argv.slice(2);
const DPI = ARGS.includes("--dpi");
const OUT = resolve(
  ARGS.includes("--out") ? ARGS[ARGS.indexOf("--out") + 1] : DPI ? "docs/design/review/phase-21/dpi" : "docs/design/review/phase-19",
);
const DIST = resolve("dist");
const SIZES = [
  [1280, 800],
  [1920, 1080],
];
if (!existsSync(resolve(DIST, "index.html"))) {
  console.error("shots: no dist/index.html. Run `npm run build` first.");
  process.exit(2);
}

// ── The catalogue: real films' public facts (title, year, director, length) ──
const FILMS = [
  ["Sunrise", 1927, "F. W. Murnau", 94], ["Tokyo Story", 1953, "Yasujirō Ozu", 136], ["Late Spring", 1949, "Yasujirō Ozu", 108],
  ["Ugetsu", 1953, "Kenji Mizoguchi", 97], ["Bicycle Thieves", 1948, "Vittorio De Sica", 89], ["Pather Panchali", 1955, "Satyajit Ray", 125],
  ["The Passion of Joan of Arc", 1928, "Carl Theodor Dreyer", 82], ["L'Atalante", 1934, "Jean Vigo", 89], ["Ordet", 1955, "Carl Theodor Dreyer", 126],
  ["Le Samouraï", 1967, "Jean-Pierre Melville", 105], ["Au Hasard Balthazar", 1966, "Robert Bresson", 95], ["Pickpocket", 1959, "Robert Bresson", 76],
  ["Stalker", 1979, "Andrei Tarkovsky", 162], ["Mirror", 1975, "Andrei Tarkovsky", 107], ["Close-Up", 1990, "Abbas Kiarostami", 98],
  ["Taste of Cherry", 1997, "Abbas Kiarostami", 95], ["In the Mood for Love", 2000, "Wong Kar-wai", 98], ["Chungking Express", 1994, "Wong Kar-wai", 102],
  ["A Brighter Summer Day", 1991, "Edward Yang", 237], ["Yi Yi", 2000, "Edward Yang", 173], ["Jeanne Dielman", 1975, "Chantal Akerman", 201],
  ["Cléo from 5 to 7", 1962, "Agnès Varda", 90], ["Vagabond", 1985, "Agnès Varda", 105], ["Beau Travail", 1999, "Claire Denis", 92],
  ["Playtime", 1967, "Jacques Tati", 124], ["The Earrings of Madame de…", 1953, "Max Ophüls", 105], ["Rome, Open City", 1945, "Roberto Rossellini", 103],
  ["Black Girl", 1966, "Ousmane Sembène", 65], ["Touki Bouki", 1973, "Djibril Diop Mambéty", 85], ["Memories of Underdevelopment", 1968, "Tomás Gutiérrez Alea", 97],
  ["Persona", 1966, "Ingmar Bergman", 85], ["The Seventh Seal", 1957, "Ingmar Bergman", 96], ["Ikiru", 1952, "Akira Kurosawa", 143],
  ["Seven Samurai", 1954, "Akira Kurosawa", 207], ["Vertigo", 1958, "Alfred Hitchcock", 128], ["Rear Window", 1954, "Alfred Hitchcock", 112],
  ["Nosferatu", 1922, "F. W. Murnau", 94], ["The Last Laugh", 1924, "F. W. Murnau", 77], ["Faust", 1926, "F. W. Murnau", 116],
  ["City Girl", 1930, "F. W. Murnau", 89], ["Tabu", 1931, "F. W. Murnau", 82],
];
const SERIES = [["Twin Peaks", 1990, "David Lynch"], ["The Singing Detective", 1986, "Jon Amiel"], ["Heimat", 1984, "Edgar Reitz"], ["The Decalogue", 1989, "Krzysztof Kieślowski"]];
const ANIME = [["Mushishi", 2005, "Hiroshi Nagahama"], ["Monster", 2004, "Masayuki Kojima"], ["Serial Experiments Lain", 1998, "Ryūtarō Nakamura"]];

const OVERRIDES = `
  window.__art = new URLSearchParams(location.search).has("art");
  window.__first = new URLSearchParams(location.search).has("first");
  const FILMS = ${JSON.stringify(FILMS)};
  const SERIES = ${JSON.stringify(SERIES)};
  const ANIME = ${JSON.stringify(ANIME)};
  const card = (row, i, kind) => ({ id: (kind === "film" ? 100 : kind === "series" ? 200 : 300) + i, title: row[0], year: row[1],
    made_by: row[2], runtime_minutes: row[3] ?? null, note: null, progress: null, is_show: kind !== "film", kind });
  const films = FILMS.map((f, i) => card(f, i, "film"));
  const shows = SERIES.map((s, i) => card(s, i, "series")).concat(ANIME.map((a, i) => card(a, i, "anime")));
  const all = films.concat(shows);
  const byId = (id) => all.find((c) => c.id === id) ?? films[0];
  const pick = (from, n, step) => Array.from({ length: n }, (_, i) => from[(i * step) % from.length]);
  // Abstract stand-ins for pictures (see the header): two tones and a disc, from the title's id. Not posters.
  const tones = [["#2b3a44", "#1d262c"], ["#3d2f2a", "#231b18"], ["#2f3a2c", "#1c241a"], ["#3a2c36", "#241b21"], ["#34352b", "#1f201a"]];
  const standIn = (id, w, h) => { const [a, b] = tones[id % tones.length]; const r = Math.round(Math.min(w, h) * 0.18);
    return "data:image/svg+xml;utf8," + encodeURIComponent('<svg xmlns="http://www.w3.org/2000/svg" width="' + w + '" height="' + h + '"><rect width="' + w + '" height="' + h + '" fill="' + a + '"/><rect y="' + Math.round(h * 0.62) + '" width="' + w + '" height="' + Math.round(h * 0.38) + '" fill="' + b + '"/><circle cx="' + Math.round(w * 0.68) + '" cy="' + Math.round(h * 0.38) + '" r="' + r + '" fill="#8a6f55" fill-opacity="0.55"/></svg>'); };
  const progress = [0.62, 0.18, 0.4];
  window.__fakeOverrides = {
    onboarding_done: () => !window.__first,
    // The first run's "What do you like?": a round of real films, never the audits' "Film 1".
    taste_round: (a) => Array.from({ length: 12 }, (_, i) => films[(i * 7 + (a?.shown?.length ?? 0)) % films.length])
      .map((c) => ({ id: c.id, title: c.title, year: c.year, made_by: c.made_by })),
    profiles: () => [{ id: 1, name: "Ada", is_default: true, avatar_colour: "slate", is_kids: false, has_pin: false, active: true }],
    home: () => [
      { key: "continue", title: "Continue watching", items: pick(films, 3, 7).map((c, i) => ({ ...c, progress: progress[i] })) },
      { key: "taste", title: "Where your taste points", items: pick(films, 14, 5).map((c, i) => ({ ...c, note: i % 3 === 0 ? "Because you loved Late Spring" : null })) },
      { key: "playable", title: "Playable now", items: [films[0], films[6], films[7], films[26]] },
      { key: "stretch", title: "One step outside your taste", items: pick(films, 12, 11).map((c) => ({ ...c, note: "Close to your slow cinema, further east" })) },
      { key: "new", title: "New releases", items: pick(films, 12, 3) },
      { key: "blind_spot", title: "Your blind spot: Senegalese cinema", items: [films[27], films[28], films[29]] },
      { key: "canon", title: "The canon, close to your taste", items: pick(films, 12, 13) },
      { key: "watchlist", title: "On your watchlist", items: pick(films, 8, 17) },
      { key: "loved", title: "Widely loved", items: pick(films, 14, 19) },
    ],
    browse: (a) => { const list = a.query?.shows ? shows : films;
      return { cards: list, total: list.length, page: 0, pages: 1, letters: [...new Set(list.map((c) => c.title[0].toUpperCase()))].sort(), focus: null }; },
    browse_facets: () => ({ genres: [["Drama", 31], ["Romance", 9], ["Crime", 7], ["Comedy", 5], ["War", 3]].map(([name, count]) => ({ name, count })),
      decades: [["1920", 2], ["1940", 3], ["1950", 11], ["1960", 8], ["1970", 4], ["1990", 6], ["2000", 2]].map(([name, count]) => ({ name, count })),
      countries: [["Japan", 7], ["France", 9], ["Italy", 3], ["Sweden", 2], ["Taiwan", 2], ["Iran", 2]].map(([name, count]) => ({ name, count })),
      movements: [["French New Wave", 2], ["Italian neorealism", 3], ["Taiwanese New Cinema", 2]].map(([name, count]) => ({ name, count })) }),
    browse_makers: () => [...new Set(films.map((f) => f.made_by))],
    catalogue_rails: (a) => [{ key: "most", title: a.shows ? "Most watched shows" : "Most watched films", items: a.shows ? shows : films }],
    continue_watching: () => pick(films, 3, 7).map((c, i) => ({ ...c, progress: progress[i] })),
    item_detail: (a) => { const c = byId(a.id ?? 100); return { id: c.id, title: c.title, year: c.year, kind: c.kind, runtime_minutes: c.runtime_minutes,
      synopsis: c.id === 100 ? "A farmer, tempted by a woman from the city to drown his wife, takes her across the lake instead, and finds her again." : "A film of patience and attention, as the catalogue describes it.",
      credits: [{ person_id: 9, name: c.made_by, role: "director", character: null }, { person_id: 10, name: "Janet Gaynor", role: "actress", character: "The Wife" },
        { person_id: 11, name: "George O'Brien", role: "actor", character: "The Man" }, { person_id: 12, name: "Margaret Livingston", role: "actress", character: "The Woman from the City" }],
      rating: 8.1, votes: 61_204, genres: ["Drama", "Romance"], countries: ["United States"] }; },
    more_like_this: () => pick(films, 10, 7),
    person_works: () => ({ works: films.filter((f) => f.made_by === "F. W. Murnau").map((card) => ({ card, part: "directed" })), seen: [100, 136] }),
    search: (a) => ({ hits: films.filter((f) => /sun|day|summer|spring/i.test(f.title) || /sun/i.test(a.query)).slice(0, 12).map((f) => ({ id: f.id, title: f.title,
      year: f.year, kind: "film", why: "meaning", made_by: f.made_by, runtime_minutes: f.runtime_minutes, excerpt: null })), searchable_titles: 900000,
      catalogue_partial: false, semantic: true, ready: true }),
    watchlist: () => pick(films, 9, 17),
    // Phase 20: the Watchlist as a ledger, in the person's order, with priorities, notes and tags.
    list_entries: () => pick(films, 9, 17).map((c, i) => ({ card: c, priority: [3, 0, 2, 0, 1, 0, 0, 2, 0][i] ?? 0,
      note: i === 0 ? "On the big screen if it comes back" : i === 2 ? "With Mia" : null, added_at: "2026-12-20 20:00:00",
      tags: i === 0 ? ["silent"] : i === 2 ? ["date night", "noir"] : i === 4 ? ["noir"] : [] })),
    lists: () => [{ id: 1, name: "Silent", description: null, count: 6 }, { id: 2, name: "Date night", description: null, count: 4 }],
    title_lists: () => [],
    list_views: () => { const ids = pick(films, 9, 17).map((c) => c.id); const w = (id, why, extra = {}) => ({ id, why, streams: null, at: null,
      minutes: null, done_by: null, closeness: null, ...extra });
      return { available: [w(ids[3], "here"), w(ids[0], "free"), w(ids[5], "sources", { streams: 3, at: "2026-12-23T10:00:00Z" })],
        hard: [w(ids[4], "none_found", { at: "2026-12-12T10:00:00Z" })], tonight: [w(ids[0], "fits", { minutes: 94, done_by: 1360 })],
        tonight_unknown: 0, tonight_limit: 120, tonight_ends: 1410, mood: null, newly: [w(ids[5], "found", { at: "2026-12-23T10:00:00Z" })],
        moods: [{ key: "mood_slow", title: "Slow and beautiful" }, { key: "mood_tense", title: "Tense, under 100 minutes" }] }; },
    library_titles: (a) => (a.shows ? [] : pick(films, 6, 5)),
    artwork_settings: () => ({ posters: window.__art, tmdb: false }),
    poster: (a) => (window.__art ? standIn(a.id, 342, 513) : null),
    backdrop: (a) => (window.__art ? standIn(a.id + 3, 1280, 720) : null),
    playable_ids: () => [100, 106, 107, 126],
    downloads: () => [{ download: { id: 1, media_item_id: 112, title: "Stalker (1979) 1080p", state: "downloading", backend: "built-in", priority: 0,
      done_bytes: 3.1 * 1024 ** 3, total_bytes: 7.8 * 1024 ** 3, limit_kib: null, not_before: null, reason: null, error: null, file_path: null }, speed: 4.2 * 1024 ** 2, peers: 23 },
      { download: { id: 2, media_item_id: 104, title: "Bicycle Thieves (1948)", state: "done", backend: "built-in", priority: 0, done_bytes: 1.4 * 1024 ** 3,
      total_bytes: 1.4 * 1024 ** 3, limit_kib: null, not_before: null, reason: null, error: null, file_path: "D:/Films/Bicycle Thieves (1948).mkv" }, speed: 0, peers: 0 }],
    system_tools: () => ({ ffprobe: "9.0", libmpv: true, free_bytes: 412 * 1024 ** 3 }),
    // Set up already (a folder, an add-on, a subtitles key, a VPN's adapter): Home shows its rails, not the setup card.
    library_folders: () => [{ id: 1, path: "D:/Films", files: 412, scanned_at: "2026-12-24T20:00:00Z", scanning: false }],
    sources_overview: () => ({ sources: [
      { id: "local", name: "Your files", blurb: "Films already on this computer.", addon_host: null, enabled: true, health: "Answered 40 of 40 searches.",
        last_error: null, version: null, serves: null, protocol: null, configurable: false },
      { id: "internet-archive", name: "Internet Archive", blurb: "Public-domain feature films.", addon_host: null, enabled: true,
        health: "Answered 38 of 40 searches, usually in 610 ms.", last_error: null, version: null, serves: null, protocol: null, configurable: false },
      { id: "addon:org.example.films", name: "Example Films", blurb: "Films from an example source.", addon_host: "addon.example", enabled: true,
        health: "Answered 12 of 12 searches, usually in 340 ms.", last_error: null, version: "2.0.0", serves: "Films and series", protocol: "Stremio add-on", configurable: true },
    ], refused_addons: [] }),
    subtitle_settings: () => ({ settings: { languages: ["en"], always: false, font: "Segoe UI", size: 46, position: 95, background: false },
      has_key: true, used_today: 2, budget: 5, server_remaining: null }),
    torrent_settings: () => ({ download_limit_kib: null, upload_limit_kib: null, peer_limit: 50, keep_seeding: false, bind_interface: "VPN tunnel",
      adapters: [{ name: "Ethernet", connected: true }, { name: "VPN tunnel", connected: true }], engine_running: true }),
    tmdb_status: () => ({ has_key: false, fetched_on: null }),
  };
`;

// ── The server, the browser and the protocol (as tools/uiaudit/home.mjs) ──
const TYPES = { ".js": "text/javascript", ".css": "text/css", ".html": "text/html", ".woff2": "font/woff2",
  ".svg": "image/svg+xml", ".png": "image/png", ".json": "application/json", ".ico": "image/x-icon" };
const server = createHttpServer((req, res) => {
  const path = decodeURIComponent(new URL(req.url, "http://x").pathname);
  const file = resolve(DIST, `.${path === "/" ? "/index.html" : path}`);
  if (!file.startsWith(DIST) || !existsSync(file)) return void res.writeHead(404).end();
  let body = readFileSync(file);
  if (file.endsWith("index.html")) body = body.toString().replace("<head>", `<head><script>${OVERRIDES}</script><script>${FAKE}</script>`);
  res.writeHead(200, { "content-type": TYPES[extname(file)] ?? "application/octet-stream" }).end(body);
});
const freePort = () => new Promise((ok, no) => { const s = createServer(); s.on("error", no);
  s.listen(0, "127.0.0.1", () => { const { port } = s.address(); s.close(() => ok(port)); }); });
const PORT = await freePort();
await new Promise((ok) => server.listen(PORT, "127.0.0.1", ok));

const chrome = ["C:/Program Files/Google/Chrome/Application/chrome.exe", "C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe",
  "C:/Program Files/Microsoft/Edge/Application/msedge.exe"].find(existsSync)
  ?? (spawnSync("where", ["chrome"]).stdout?.toString().split(/\r?\n/)[0] || null);
if (!chrome) throw new Error("shots: no Chrome or Edge found");
const DEBUG = await freePort();
const browser = spawn(chrome, ["--headless=new", `--remote-debugging-port=${DEBUG}`, `--user-data-dir=${tmpdir()}/sinephile-shots-${process.pid}`,
  "--hide-scrollbars", "--force-device-scale-factor=1", "--no-first-run", "about:blank"], { stdio: "ignore" });
let target;
for (let i = 0; i < 50 && !target; i++) {
  await sleep(200);
  try { target = (await (await fetch(`http://127.0.0.1:${DEBUG}/json`)).json()).find((t) => t.type === "page"); } catch { /* not up yet */ }
}
const ws = new WebSocket(target.webSocketDebuggerUrl);
await new Promise((ok) => ws.addEventListener("open", ok, { once: true }));
let nextId = 1;
const pending = new Map();
ws.addEventListener("message", (e) => { const m = JSON.parse(e.data); if (m.id && pending.has(m.id)) { pending.get(m.id)(m); pending.delete(m.id); } });
const send = (method, params = {}) => new Promise((ok, no) => { const id = nextId++;
  pending.set(id, (m) => (m.error ? no(new Error(`${method}: ${m.error.message}`)) : ok(m.result))); ws.send(JSON.stringify({ id, method, params })); });
const evalJs = async (expression) => { const r = await send("Runtime.evaluate", { expression, awaitPromise: true, returnByValue: true });
  if (r.exceptionDetails) throw new Error(r.exceptionDetails.exception?.description ?? r.exceptionDetails.text); return r.result.value; };
const waitFor = async (test, what, ms = 10_000) => { const until = Date.now() + ms;
  for (;;) { const v = await test(); if (v) return v; if (Date.now() > until) throw new Error(`shots: timed out waiting for ${what}`); await sleep(100); } };
await send("Page.enable");
await send("Runtime.enable");

// ── The surfaces ──
const click = (selector) => evalJs(`(() => { const el = document.querySelector(${JSON.stringify(selector)}); el?.click(); return !!el; })()`);
const clickText = (selector, text) =>
  evalJs(`(() => { const el = [...document.querySelectorAll(${JSON.stringify(selector)})].find((e) => (e.getAttribute("aria-label") || e.textContent).trim().startsWith(${JSON.stringify(text)})); el?.click(); return !!el; })()`);
const tab = (name) => clickText("header nav button", name);
const home = async (query) => {
  await evalJs("localStorage.clear()").catch(() => {});
  await send("Page.navigate", { url: `http://127.0.0.1:${PORT}/${query}` });
  await waitFor(() => evalJs("!!document.querySelector('header')"), "the app", 15_000);
  await sleep(900);
};
const SURFACES = [
  ["01-home", async () => {}],
  ["02-films", async () => { await tab("Films"); }],
  ["03-tv", async () => { await tab("TV Shows"); }],
  ["04-title", async () => { await tab("Home"); await sleep(400); await click("[data-rail-key='taste'] [data-focus-key] button"); }],
  ["05-person", async () => {
    if (!(await clickText("main button", "F. W. Murnau"))) await clickText("main button", "Yasujirō Ozu");
  }],
  ["06-search", async () => {
    await clickText("header button", "Search"); await sleep(300);
    await evalJs(`(() => { const i = document.querySelector('input[aria-label="Search the catalogue"]'); const set = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value").set; set.call(i, "a summer of first love"); i.dispatchEvent(new Event("input", { bubbles: true })); })()`);
  }],
  ["07-watchlist", async () => { await evalJs(`document.querySelector('input[aria-label="Search the catalogue"]')?.blur()`); await tab("Watchlist"); }],
  ["08-live", async () => { await tab("Live"); }],
  ["09-downloads", async () => { await clickText("header button", "Downloads"); }],
  ["10-settings", async () => { await click('header button[aria-label="Settings"]'); }],
  ["11-system-status", async () => { await clickText('nav[aria-label="Settings sections"] button', "About"); }],
];

mkdirSync(OUT, { recursive: true });
if (DPI) {
  const SCALES = [
    [1, 1920, 1080],
    [1.5, 1280, 720],
    [2, 960, 540],
  ];
  const measure = () =>
    evalJs(`(() => {
      const offscreen = [...document.querySelectorAll("header button")].filter((b) => {
        const r = b.getBoundingClientRect();
        return r.width > 0 && (r.right > innerWidth + 1 || r.left < -1);
      }).map((b) => b.getAttribute("aria-label") || b.textContent.trim());
      return { overflow: document.documentElement.scrollWidth - innerWidth, offscreen };
    })()`);
  const results = [];
  for (const [scale, w, h] of SCALES) {
    await send("Emulation.setDeviceMetricsOverride", { width: w, height: h, deviceScaleFactor: scale, mobile: false });
    await home("");
    for (const [name, go] of SURFACES) {
      await go();
      await sleep(900);
      const m = await measure();
      const file = `${name}-${Math.round(scale * 100)}.jpg`;
      writeFileSync(resolve(OUT, file), Buffer.from((await send("Page.captureScreenshot", { format: "jpeg", quality: 80 })).data, "base64"));
      results.push({ file, name, scale, css: `${w}x${h}`, ...m });
    }
  }
  writeFileSync(resolve(OUT, "dpi.json"), JSON.stringify(results, null, 2));
  const misses = results.filter((r) => r.overflow > 1 || r.offscreen.length > 0);
  for (const [scale] of SCALES) {
    const at = results.filter((r) => r.scale === scale);
    console.log(`  ${Math.round(scale * 100)} % (${at[0].css} CSS px): ${at.length} surfaces, ${at.filter((r) => r.overflow > 1 || r.offscreen.length).length} with something off the side`);
  }
  for (const m of misses) console.log(`    ${m.file}: overflow ${m.overflow} px, off the screen: ${m.offscreen.join(", ") || "nothing"}`);
  console.log(misses.length ? "dpi: FAILED" : `dpi: ${results.length} screenshots in ${OUT}; nothing off the side at any scale`);
  ws.close();
  browser.kill();
  server.close();
  process.exit(misses.length ? 1 : 0);
}
const taken = [];
for (const art of [false, true]) {
  for (const [w, h] of SIZES) {
    await send("Emulation.setDeviceMetricsOverride", { width: w, height: h, deviceScaleFactor: 1, mobile: false });
    await home(art ? "?art=1" : "");
    for (const [name, go] of SURFACES) {
      await go();
      await sleep(1100);
      const file = `${name}-${w}${art ? "-art" : ""}.jpg`;
      const shot = await send("Page.captureScreenshot", { format: "jpeg", quality: 82 });
      writeFileSync(resolve(OUT, file), Buffer.from(shot.data, "base64"));
      taken.push({ file, name, size: `${w}x${h}`, art });
    }
  }
}
// The first run, every step, once per size, without artwork (Phase 14 E6: every onboarding screen).
// Each step is left by Skip, so nothing has to be filled in to reach the next.
const stepOf = () => evalJs("((document.querySelector('[aria-label^=\"Step \"]')?.getAttribute('aria-label') ?? '').match(/(\\d+) of (\\d+)/) || []).slice(1).join('/')");
let steps = 0;
for (const [w, h] of SIZES) {
  await send("Emulation.setDeviceMetricsOverride", { width: w, height: h, deviceScaleFactor: 1, mobile: false });
  await home("?first=1");
  await waitFor(() => evalJs("!!document.querySelector('[aria-label=\"Setting up sin·e·phile\"]')"), "the first run");
  for (let step = 1; ; step++) {
    await waitFor(async () => (await stepOf()).startsWith(`${step}/`), `first-run step ${step}`);
    await sleep(700);
    const file = `12-first-run-${step}-${w}.jpg`;
    writeFileSync(resolve(OUT, file), Buffer.from((await send("Page.captureScreenshot", { format: "jpeg", quality: 82 })).data, "base64"));
    taken.push({ file, name: `12-first-run-${step}`, size: `${w}x${h}`, art: false });
    const total = Number((await stepOf()).split("/")[1]);
    steps = Math.max(steps, step);
    if (step >= total) break;
    if (!(await clickText('[aria-label="Setting up sin·e·phile"] button', "Skip"))) throw new Error(`shots: no Skip on first-run step ${step}`);
  }
}
if (steps < 7) throw new Error(`shots: the first run showed ${steps} steps, 7 expected`);
writeFileSync(resolve(OUT, "shots.json"), JSON.stringify(taken, null, 2));
// A page to review them on: each surface, both sizes, without artwork and with the stand-ins.
const NAMES = { "01-home": "Home", "02-films": "Films", "03-tv": "TV Shows", "04-title": "A title's page",
  "05-person": "A person's page", "06-search": "Search", "07-watchlist": "Watchlist", "08-live": "Live",
  "09-downloads": "Downloads", "10-settings": "Settings", "11-system-status": "Settings, About: System status",
  "12-first-run-1": "The first run, 1 of 7: Who's this for?", "12-first-run-2": "The first run, 2 of 7: What do you like?",
  "12-first-run-3": "The first run, 3 of 7: Your films on this PC", "12-first-run-4": "The first run, 4 of 7: Where films come from",
  "12-first-run-5": "The first run, 5 of 7: Subtitles", "12-first-run-6": "The first run, 6 of 7: Artwork",
  "12-first-run-7": "The first run, 7 of 7: Downloads" };
const groups = [...new Set(taken.map((t) => t.name))].map((name) => {
  const figs = taken.filter((t) => t.name === name).map((t) =>
    `<figure><a href="${t.file}"><img src="${t.file}" alt="${NAMES[name]}, ${t.size}${t.art ? ", with stand-in pictures" : ""}" loading="lazy"></a>` +
    `<figcaption>${t.size}${t.art ? " · with stand-in pictures" : " · without artwork"}</figcaption></figure>`).join("");
  return `<section><h2>${NAMES[name] ?? name}</h2><div class="row">${figs}</div></section>`;
}).join("\n");
writeFileSync(resolve(OUT, "index.html"), `<!doctype html><meta charset="utf-8"><title>Phase 19 screenshots</title>
<style>body{background:#0b0b0c;color:#e8e4dc;font:15px/1.5 system-ui,sans-serif;margin:32px}h1{font-weight:600}
h2{font-size:13px;text-transform:uppercase;letter-spacing:.08em;border-top:1px solid #2a2826;padding-top:10px;margin-top:40px}
.row{display:flex;gap:16px;flex-wrap:wrap}figure{margin:0;width:460px}img{width:100%;border:1px solid #2a2826}
figcaption{font-size:12px;color:#9a948a}</style>
<h1>Phase 19 · the screenshot review set (E13)</h1>
<p>From the built app with the audits' fake backend and real films' facts. <b>With artwork, the pictures are abstract
stand-ins drawn by tools/shots, not posters</b>: the review is of the layout with pictures in it. The question for
each: would this pass as a MUBI or Criterion screen?</p>
${groups}`);
console.log(`shots: ${taken.length} screenshots in ${OUT}`);
ws.close();
browser.kill();
server.close();
process.exit(0);
