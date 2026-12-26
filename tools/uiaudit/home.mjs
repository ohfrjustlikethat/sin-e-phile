/**
 * tools/uiaudit/home.mjs — Phase 19's Home, measured in the BUILT app (`npm run build` first).
 *
 * E1  Home with 20 rails of 20 cards renders in under 800 ms on Tier 0. Measured here: from navigation to every
 *     rail painted, with DevTools' CPU throttling at 4x (the nearest a headless browser comes to a Tier 0 machine;
 *     the backend's own time is `eval switch` / `eval surprise`, which is measured where the catalogue is).
 * E4  Tab walks the masthead in order (wordmark, destinations, Surprise me, Search, Downloads, profile, Settings),
 *     then the page.
 * E5  The masthead fits at 1024x640: every destination, Search, Downloads and Settings on screen, nothing cut.
 * E6  Search opens from every surface by `/`, and its button is on every surface.
 * I74 Nothing jumps when content arrives (Appendix F): with every backend answer 700 ms late, so each page's skeleton
 *     shows first, the layout shift (the browser's own measure, CLS) as Home, Films, a title page and Settings
 *     arrive stays under 0.05 on each (0.1 is the web's "good").
 * E12 A relaunch, and a crash, return to the same page, scroll and focus; a crash is said, the film offered.
 * E9  The feature band cross-fades as focus moves, in under 300 ms, at 60 fps: the new card fully shown, and no frame
 *     longer than 25 ms meanwhile (a 60 fps frame is 16.7 ms; 25 allows the browser's own jitter, not a dropped one),
 *     with the designed plate and again with artwork. Under the same 4x throttle.
 *
 * Zero dependencies (ADR-0012's reasoning, as run.mjs): Node's own WebSocket speaks the DevTools Protocol.
 *
 * Usage:  node tools/uiaudit/home.mjs [--out <dir>]
 */
import { spawn, spawnSync } from "node:child_process";
import { createServer } from "node:net";
import { tmpdir } from "node:os";
import { existsSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { createServer as createHttpServer } from "node:http";
import { extname, resolve } from "node:path";
import { setTimeout as sleep } from "node:timers/promises";
import { FAKE } from "./fake.mjs";
import { servedPage } from "./fakeReading.mjs";

const ARGS = process.argv.slice(2);
const OUT = ARGS.includes("--out") ? ARGS[ARGS.indexOf("--out") + 1] : "tools/uiaudit/out/home";
const THROTTLE = 4;
const RAILS = 20;
const CARDS = 20;

const freePort = () =>
  new Promise((res, rej) => {
    const srv = createServer();
    srv.on("error", rej);
    srv.listen(0, "127.0.0.1", () => {
      const { port } = srv.address();
      srv.close(() => res(port));
    });
  });
const PORT = await freePort();
const CDP_PORT = await freePort();
const CHROME = [
  process.env["CHROME_PATH"],
  "C:/Program Files/Google/Chrome/Application/chrome.exe",
  "C:/Program Files (x86)/Google/Chrome/Application/chrome.exe",
  "/usr/bin/google-chrome",
].find((p) => p && existsSync(p));
if (!CHROME) {
  console.error("home: no Chrome found. Set CHROME_PATH to a Chrome executable.");
  process.exit(1);
}
const DIST = resolve("dist");
if (!existsSync(resolve(DIST, "index.html"))) {
  console.error("home: no dist/index.html. Run `npm run build` first.");
  process.exit(1);
}

// One profile (so no picker), set up already, and a Home of RAILS rails of CARDS cards; artwork when the address
// asks (?art=1: a new document, where a #hash would not reload the page). The time every rail is painted is written into the page by the page itself (`__painted`).
const OVERRIDES = `
  window.__art = new URLSearchParams(location.search).has("art");
  // I74: every answer late, so the skeletons show; the layout shift summed from the first paint.
  window.__fakeDelayMs = new URLSearchParams(location.search).has("slow") ? 700 : 0;
  window.__shift = 0;
  window.__shifts = [];
  new PerformanceObserver((list) => {
    for (const e of list.getEntries()) {
      if (e.hadRecentInput) continue;
      window.__shift += e.value;
      window.__shifts.push({ t: Math.round(e.startTime), main: [...(document.querySelector("main")?.querySelectorAll("section[aria-label], [data-feature-band], h1") ?? [])].slice(0, 4).map((x) => x.getAttribute("aria-label") || x.tagName + ":" + x.textContent.slice(0, 30)), value: +e.value.toFixed(4), from: (e.sources ?? []).map((s) => (s.node?.nodeName ?? "?") + "." +
        (s.node?.getAttribute?.("aria-label") ?? (s.node?.className?.baseVal ?? s.node?.className ?? "").toString().slice(0, 40)) +
        " " + Math.round(s.previousRect.y) + "->" + Math.round(s.currentRect.y) + " h" + Math.round(s.previousRect.height) + "->" + Math.round(s.currentRect.height)) });
    }
  }).observe({ type: "layout-shift", buffered: true });
  const kinds = ["film", "series", "anime"];
  const rail = (r) => ({ key: r === 0 ? "taste" : "rail_" + r, title: r === 0 ? "Where your taste points" : "Rail " + (r + 1),
    items: Array.from({ length: ${CARDS} }, (_, i) => ({ id: 1000 + r * 100 + i, title: "Film " + (r + 1) + "." + (i + 1),
      year: 1950 + i, made_by: "A Director", runtime_minutes: 90 + i, note: i % 2 ? "Because you loved another film" : null,
      progress: null, is_show: kinds[i % 3] === "series", kind: kinds[i % 3] })) });
  const still = "data:image/svg+xml;utf8," + encodeURIComponent('<svg xmlns="http://www.w3.org/2000/svg" width="1280" height="720"><rect width="1280" height="720" fill="#2b3a44"/><rect x="0" y="420" width="1280" height="300" fill="#1d262c"/></svg>');
  window.__fakeOverrides = {
    // Set up already: the fake's own flag is set after this script, so its answer is replaced instead.
    onboarding_done: () => true,
    profiles: () => [{ id: 1, name: "Jon", is_default: true, avatar_colour: "slate", is_kids: false, has_pin: false, active: true }],
    home: () => Array.from({ length: ${RAILS} }, (_, r) => rail(r)),
    artwork_settings: () => ({ posters: window.__art, tmdb: false }),
    backdrop: () => (window.__art ? still : null),
    poster: () => null,
  };
  // Painted: every rail laid out, and every rail on the screen with its cards (a rail off the screen mounts its cards
  // as it nears it: "everything virtualised").
  const ready = () => {
    const rails = [...document.querySelectorAll("[data-rail-key]")];
    if (rails.length < ${RAILS}) return false;
    return rails.filter((r) => r.getBoundingClientRect().top < innerHeight)
      .every((r) => r.querySelector("[data-rail-index] button"));
  };
  new MutationObserver((_, seen) => {
    if (ready() && !window.__painted) {
      seen.disconnect();
      requestAnimationFrame(() => requestAnimationFrame(() => { window.__painted = performance.now(); }));
    }
  }).observe(document, { childList: true, subtree: true });
`;

const TYPES = { ".js": "text/javascript", ".css": "text/css", ".html": "text/html", ".woff2": "font/woff2",
  ".svg": "image/svg+xml", ".png": "image/png", ".json": "application/json", ".ico": "image/x-icon" };
const server = createHttpServer((req, res) => {
  const path = decodeURIComponent(new URL(req.url, "http://x").pathname);
  if (servedPage(path, res)) return;
  const file = resolve(DIST, `.${path === "/" ? "/index.html" : path}`);
  if (!file.startsWith(DIST) || !existsSync(file)) {
    res.writeHead(404).end();
    return;
  }
  let body = readFileSync(file);
  if (file.endsWith("index.html")) {
    body = body.toString().replace("<head>", `<head><script>${OVERRIDES}</script><script>${FAKE}</script>`);
  }
  res.writeHead(200, { "content-type": TYPES[extname(file)] ?? "application/octet-stream" }).end(body);
});
await new Promise((r) => server.listen(PORT, "127.0.0.1", r));

const children = [];
const stop = () => {
  server.close();
  for (const c of children) {
    if (process.platform === "win32") spawnSync("taskkill", ["/pid", String(c.pid), "/T", "/F"], { stdio: "ignore" });
    else c.kill("SIGKILL");
  }
};
process.on("exit", stop);
setTimeout(() => {
  console.error("home: FAILED — still running after 3 minutes");
  process.exit(1);
}, 3 * 60_000).unref();

children.push(
  spawn(
    CHROME,
    [
      "--headless=new",
      "--disable-gpu",
      "--hide-scrollbars",
      "--no-first-run",
      `--remote-debugging-port=${CDP_PORT}`,
      `--user-data-dir=${resolve(tmpdir(), `sinephile-home-${process.pid}`)}`,
      "--window-size=1920,1080",
      "about:blank",
    ],
    { stdio: "ignore" },
  ),
);

const waitFor = async (fn, what, ms = 30_000) => {
  const until = Date.now() + ms;
  for (;;) {
    try {
      const v = await fn();
      if (v) return v;
    } catch {
      /* not yet */
    }
    if (Date.now() > until) throw new Error(`home: timed out waiting for ${what}`);
    await sleep(100);
  }
};
const target = await waitFor(
  async () => (await (await fetch(`http://127.0.0.1:${CDP_PORT}/json/list`)).json()).find((t) => t.type === "page"),
  "Chrome",
);
const ws = new WebSocket(target.webSocketDebuggerUrl);
await new Promise((r) => ws.addEventListener("open", r, { once: true }));
let msgId = 0;
const pending = new Map();
ws.addEventListener("message", (e) => {
  const m = JSON.parse(e.data);
  const p = m.id && pending.get(m.id);
  if (!p) return;
  pending.delete(m.id);
  if (m.error) p.rej(new Error(m.error.message));
  else p.res(m.result);
});
const send = (method, params = {}) =>
  new Promise((res, rej) => {
    const id = ++msgId;
    pending.set(id, { res, rej });
    ws.send(JSON.stringify({ id, method, params }));
  });
const evalJs = async (expression) => {
  const r = await send("Runtime.evaluate", { expression, awaitPromise: true, returnByValue: true });
  if (r.exceptionDetails) throw new Error(r.exceptionDetails.exception?.description ?? "evaluation failed");
  return r.result.value;
};

await send("Page.enable");
await send("Runtime.enable");
await send("Emulation.setEmulatedMedia", { features: [{ name: "prefers-reduced-motion", value: "no-preference" }] });
await send("Emulation.setCPUThrottlingRate", { rate: THROTTLE });
// A headless page is not the focused window, and Chrome holds focus events back from it: the band follows focus
// through `focusin`, as it does in the app's own (focused) window.
await send("Emulation.setFocusEmulationEnabled", { enabled: true });

const results = { throttle: THROTTLE, rails: RAILS, cards: CARDS, e1: [], e9: {} };

/** Load Home afresh (with artwork when `art`) and return the ms from navigation to every rail painted. */
const loadHome = async (art) => {
  await send("Page.navigate", { url: `http://127.0.0.1:${PORT}/${art ? "?art=1" : ""}` });
  try {
    return await waitFor(() => evalJs("window.__painted ?? null"), `${RAILS} rails painted`);
  } catch (e) {
    mkdirSync(OUT, { recursive: true });
    const shot = await send("Page.captureScreenshot", { format: "png" });
    writeFileSync(resolve(OUT, "failure.png"), Buffer.from(shot.data, "base64"));
    console.error(await evalJs("document.body.innerText.slice(0, 300)"));
    console.error(await evalJs("document.querySelectorAll('[data-rail-key]').length"));
    throw e;
  }
};

// E1: three loads; the slowest is what is judged.
for (let i = 0; i < 3; i++) results.e1.push(Math.round(await loadHome(false)));

/**
 * E9: focus the first card of the first rail, then the next, and time the band: from the focus until the new card's
 * copy and plate have finished fading in, recording every frame meanwhile.
 */
const crossFade = () =>
  evalJs(`new Promise((done) => {
    const cards = [...document.querySelectorAll("[data-rail-key='taste'] [data-focus-key] button")];
    cards[0].focus();
    setTimeout(() => {
      const frames = [];
      let last = performance.now();
      let watching = true;
      const tick = (t) => { frames.push(t - last); last = t; if (watching) requestAnimationFrame(tick); };
      requestAnimationFrame(tick);
      const t0 = performance.now();
      cards[1].focus();
      const wanted = cards[1].closest("[data-focus-key]").dataset.focusKey;
      const check = () => {
        const band = document.querySelector("[data-feature-band]");
        const copy = band && band.querySelector("[data-feature-copy]");
        const fading = band ? band.getAnimations({ subtree: true }).filter((a) => a.playState === "running") : [];
        const shown = band && band.getAttribute("aria-label").endsWith(document.querySelector("[data-focus-key='" + wanted + "'] button")?.getAttribute("aria-label")?.split(",")[0] ?? "?");
        if (copy && shown && fading.length === 0) {
          const took = performance.now() - t0;
          setTimeout(() => { watching = false; done({ took: Math.round(took), worstFrame: Math.round(Math.max(...frames.slice(1))), frames: frames.length }); }, 50);
        } else requestAnimationFrame(check);
      };
      requestAnimationFrame(check);
    }, 600);
  })`);

results.e9.plate = await crossFade();
await loadHome(true);
await waitFor(() => evalJs("!!document.querySelector('[data-feature-plate] img')"), "the backdrop");
results.e9.artwork = await crossFade();

// R1 (Phase 22, 22.3): render cost while focus walks a rail with artwork, as a held arrow does: every frame timed and
// every long task (over 50 ms on the main thread) counted. Measured before deciding anything is worth memoising.
await evalJs(`(() => {
  window.__walk = { frames: [], long: [] };
  let last = performance.now();
  const tick = (t) => { window.__walk.frames.push(t - last); last = t; if (!window.__walk.done) requestAnimationFrame(tick); };
  requestAnimationFrame(tick);
  new PerformanceObserver((list) => { for (const e of list.getEntries()) window.__walk.long.push(e.duration); })
    .observe({ type: "longtask" });
  document.querySelector("[data-rail-key='taste'] [data-focus-key] button").focus();
})()`);
await sleep(300);
for (let i = 0; i < 12; i++) {
  await send("Input.dispatchKeyEvent", { type: "keyDown", key: "ArrowRight", code: "ArrowRight", windowsVirtualKeyCode: 39 });
  await send("Input.dispatchKeyEvent", { type: "keyUp", key: "ArrowRight", code: "ArrowRight", windowsVirtualKeyCode: 39 });
  await sleep(150);
}
await sleep(400);
results.r1 = await evalJs(`(() => {
  window.__walk.done = true;
  const f = window.__walk.frames.slice(1);
  return { frames: f.length, worst: Math.round(Math.max(...f)), slow: f.filter((x) => x > 25).length,
           long: window.__walk.long.length, longest: Math.round(Math.max(0, ...window.__walk.long)),
           moved: document.activeElement?.closest("[data-focus-key]")?.dataset.focusKey ?? null };
})()`);

// E12: a relaunch returns to the same page, scroll and focus; after a crash too, which is said, with the film offered.
const relaunch = async () => {
  await send("Page.reload");
  await sleep(300);
  await waitFor(() => evalJs("document.readyState === 'complete' && !!document.querySelector('main')"), "the app again");
};
await loadHome(false);
const wantedKey = await evalJs(`(() => {
  const main = document.querySelector("main");
  main.scrollTop = 900;
  main.dispatchEvent(new Event("scroll"));
  const card = [...document.querySelectorAll("[data-rail-key] [data-focus-key] button")][30];
  card.focus();
  return card.closest("[data-focus-key]").dataset.focusKey;
})()`);
await sleep(700); // scroll memory writes a moment after the last change
await relaunch();
const back = await waitFor(
  () =>
    evalJs(`(() => { const m = document.querySelector("main");
      return m && m.scrollTop > 800 ? { top: m.scrollTop, focus: document.activeElement?.closest("[data-focus-key]")?.dataset.focusKey ?? null } : null; })()`),
  "Home's scroll back",
  15_000,
);
results.e12 = { scroll: Math.round(back.top), focusBack: back.focus === wantedKey };
await evalJs(`document.querySelector("[data-rail-key] [data-focus-key] button").click()`);
// The title page's own heading: Home's feature band has an h1 too.
await waitFor(() => evalJs("!!document.querySelector('main article h1')"), "a title page");
const titled = await evalJs("document.querySelector('main article h1').textContent");
await relaunch();
results.e12.page =
  (await waitFor(() => evalJs("document.querySelector('main article h1')?.textContent ?? null"), "the title page again", 15_000)) ===
  titled;
// A crash: the running mark stays, as when the process is killed and no clean close is written.
// `pagehide`, after the app's own clean-close listener (Chrome no longer fires `unload` reliably).
await evalJs(`window.addEventListener("pagehide", () => localStorage.setItem("sin-e-phile.session",
  JSON.stringify({ running: true, playing: { mediaItemId: 7, title: "Sunrise" } })))`);
await relaunch();
results.e12.crashSaid =
  (await waitFor(() => evalJs("document.body.innerText.includes('closed unexpectedly') || null"), "the crash said", 10_000).catch(
    () => false,
  )) === true;
results.e12.filmOffered = await evalJs(`!!document.querySelector('[aria-label="Pick up where you left off"]')`);

// ── E4, E5, E6: the masthead ──
// A fresh start: E12 left the app on a title page with a film to offer, which a relaunch keeps.
await evalJs("localStorage.clear()");
const key = async (key, code, vk) => {
  await send("Input.dispatchKeyEvent", { type: "keyDown", key, code, windowsVirtualKeyCode: vk, text: key.length === 1 ? key : undefined });
  await send("Input.dispatchKeyEvent", { type: "keyUp", key, code, windowsVirtualKeyCode: vk });
  await sleep(60);
};
await loadHome(false);
await evalJs(`document.activeElement?.blur(); window.scrollTo(0, 0); document.querySelector("main").scrollTop = 0`);
const order = [];
for (let i = 0; i < 14; i++) {
  await key("Tab", "Tab", 9);
  order.push(await evalJs(`(() => { const a = document.activeElement;
    return { name: a?.getAttribute("aria-label") || a?.textContent?.trim() || "", inMain: !!a?.closest("main"), inHeader: !!a?.closest("header") }; })()`));
}
const WANT = [/Home$/, /^Home$/, /^Films$/, /^TV Shows$/, /^Watchlist$/, /^Live$/, /^Reading$/, /^Surprise me$/, /^Search/, /^Downloads/, /switch profile$/, /^Settings$/];
const walked = order.slice(0, WANT.length);
const inOrder = walked.every((o, i) => o.inHeader && WANT[i].test(o.name));
const thenPage = order[WANT.length]?.inMain === true;
results.e4 = { inOrder, thenPage, order: order.map((o) => o.name) };

await send("Emulation.setDeviceMetricsOverride", { width: 1024, height: 640, deviceScaleFactor: 1, mobile: false });
await sleep(400);
results.e5 = await evalJs(`(() => {
  const header = document.querySelector("header");
  const named = (n) => [...header.querySelectorAll("button")].find((b) => (b.getAttribute("aria-label") || b.textContent.trim()).startsWith(n));
  const wanted = ["Home", "Films", "TV Shows", "Watchlist", "Live", "Reading", "Search", "Downloads", "Settings"];
  const missing = wanted.filter((n) => { const b = named(n); if (!b) return true; const r = b.getBoundingClientRect();
    return r.width === 0 || r.right > innerWidth + 0.5 || r.left < 0 || b.scrollWidth > b.clientWidth + 1; });
  return { missing, overflow: header.scrollWidth > header.clientWidth + 1, width: innerWidth };
})()`);
await send("Emulation.clearDeviceMetricsOverride");
await sleep(300);

// E6: "/" from every surface opens search; the Search button is there on each.
const surfaces = [];
const visit = async (name, go) => {
  await go();
  await sleep(500);
  const button = await evalJs(`!![...document.querySelectorAll("header button")].find((b) => (b.getAttribute("aria-label") || b.textContent).trim().startsWith("Search"))`);
  await evalJs(`document.activeElement?.blur()`);
  await key("/", "Slash", 191);
  const opened = await waitFor(() => evalJs(`document.activeElement?.getAttribute("aria-label") === "Search the catalogue" || null`), `search from ${name}`, 4000).catch(() => false);
  surfaces.push({ name, button, opened: opened === true });
  await key("Escape", "Escape", 27);
  await sleep(300);
};
const tab = (label) => async () => evalJs(`[...document.querySelectorAll("header nav button")].find((b) => b.textContent.trim() === "${label}")?.click()`);
for (const t of ["Home", "Films", "TV Shows", "Watchlist", "Live", "Reading"]) await visit(t, tab(t));
await visit("a title page", async () => {
  await tab("Home")();
  await sleep(400);
  await evalJs(`document.querySelector("[data-rail-key] [data-focus-key] button")?.click()`);
});
results.e6 = surfaces;

// ── I74: nothing jumps when content arrives ──
// Clicks here are the page's own (`.click()`), not input, so the browser counts every shift they cause.
await evalJs("localStorage.clear()");
await send("Page.navigate", { url: `http://127.0.0.1:${PORT}/?slow=1` });
await waitFor(() => evalJs("window.__painted ?? null"), "Home with late answers", 20_000);
await sleep(800);
const shifts = [];
const measure = async (name) => {
  shifts.push({ name, cls: +(await evalJs("window.__shift")).toFixed(4), from: await evalJs("window.__shifts") });
  await evalJs("window.__shift = 0; window.__shifts = []");
};
await measure("Home");
await evalJs(`[...document.querySelectorAll("header nav button")].find((b) => b.textContent.trim() === "Films").click()`);
await sleep(2200);
await measure("Films");
await evalJs(`document.querySelector("[data-pad-grid] button")?.click()`);
await sleep(2200);
await measure("a title page");
await evalJs(`document.querySelector('header button[aria-label="Settings"]').click()`);
await sleep(2200);
await measure("Settings");
results.i74 = shifts;

mkdirSync(OUT, { recursive: true });
writeFileSync(resolve(OUT, "results.json"), JSON.stringify(results, null, 2));
const shot = await send("Page.captureScreenshot", { format: "png" });
writeFileSync(resolve(OUT, "home-artwork.png"), Buffer.from(shot.data, "base64"));

const fail = [];
const e1 = Math.max(...results.e1);
if (e1 >= 800) fail.push(`E1: Home with ${RAILS} rails painted in ${e1} ms at ${THROTTLE}x CPU throttle (target under 800)`);
if (!results.e4.inOrder || !results.e4.thenPage) fail.push(`E4: Tab walked ${results.e4.order.join(" > ")}`);
if (results.e5.missing.length || results.e5.overflow) {
  fail.push(`E5: at 1024x640 not fully on screen: ${results.e5.missing.join(", ") || "none"}; overflow ${results.e5.overflow}`);
}
for (const s of results.e6) if (!s.button || !s.opened) fail.push(`E6: ${s.name}: button ${s.button}, "/" opened search ${s.opened}`);
for (const s of results.i74) if (s.cls >= 0.05) fail.push(`I74: ${s.name} shifted ${s.cls} as it arrived: ${JSON.stringify(s.from)}`);
const e12 = results.e12;
if (e12.scroll < 800 || !e12.focusBack) {
  fail.push(`E12: after a relaunch Home's scroll was ${e12.scroll} (900 left) and focus ${e12.focusBack ? "back" : "lost"}`);
}
if (!e12.page) fail.push("E12: a relaunch did not return to the title page it left");
if (!e12.crashSaid || !e12.filmOffered) fail.push(`E12: after a crash, said ${e12.crashSaid}, film offered ${e12.filmOffered}`);
// Measured 3 to 6 of about 180 at 4x CPU throttle (Phase 22, 22.3: the focus ring's per-frame read of the focused
// tile, about 2 ms a frame; nothing worth memoising). A guard at that level: most moves dropping a frame, or any frame
// over 50 ms, is a regression.
if (results.r1.slow > 9 || results.r1.worst > 50) {
  fail.push(`R1: walking a rail, ${results.r1.slow} frames over 25 ms, worst ${results.r1.worst} ms (9 allowed over 25, none over 50)`);
}
for (const [kind, r] of Object.entries(results.e9)) {
  if (r.took >= 300) fail.push(`E9 (${kind}): the band took ${r.took} ms to cross-fade (target under 300)`);
  if (r.worstFrame > 25) fail.push(`E9 (${kind}): a ${r.worstFrame} ms frame during the cross-fade (60 fps allows 25)`);
}
console.log(`home — Phase 19's Home in the built app, CPU throttled ${THROTTLE}x\n`);
console.log(`  E1  ${RAILS} rails of ${CARDS} painted after ${results.e1.join(" / ")} ms (slowest ${e1}; target under 800)`);
for (const [kind, r] of Object.entries(results.e9)) {
  console.log(`  E9  band cross-fade, ${kind.padEnd(8)} ${r.took} ms, worst frame ${r.worstFrame} ms over ${r.frames} frames (targets 300 and 25)`);
}
console.log(`  R1  walking a rail (artwork, 12 moves): ${results.r1.slow} of ${results.r1.frames} frames over 25 ms, worst ${results.r1.worst} ms; long tasks ${results.r1.long} (longest ${results.r1.longest} ms)`);
console.log(`  E4  Tab: ${results.e4.inOrder ? "the masthead in order" : "OUT OF ORDER"}, then ${results.e4.thenPage ? "the page" : "NOT the page"}`);
console.log(`  E5  at 1024x640: ${results.e5.missing.length ? "missing " + results.e5.missing.join(", ") : "every destination, Search, Downloads, Settings on screen"}${results.e5.overflow ? ", overflowing" : ""}`);
console.log(`  E6  "/" opens search from ${results.e6.filter((s) => s.opened).length} of ${results.e6.length} surfaces; the button on ${results.e6.filter((s) => s.button).length}`);
console.log(`  I74 layout shift as each page arrives, answers 700 ms late: ${results.i74.map((s) => s.name + " " + s.cls).join(", ")} (under 0.05)`);
console.log(
  `  E12 relaunch: scroll ${e12.scroll} (900 left), focus ${e12.focusBack ? "back" : "lost"}, title page ${e12.page ? "back" : "lost"}; ` +
    `after a crash: said ${e12.crashSaid}, film offered ${e12.filmOffered}`,
);
if (fail.length) {
  console.error("\nhome: FAILED\n  " + fail.join("\n  "));
  process.exit(1);
}
console.log("\nhome: all budgets met.");
process.exit(0);
