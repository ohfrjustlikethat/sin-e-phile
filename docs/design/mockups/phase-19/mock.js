/* Shared by both interpretations: cards, the review bar, and the state it switches.
 * State lives in the address (?screen=home&art=1&tint=1&black=0&live=1), so a state can
 * be linked and reloaded. */

const STATE = Object.assign(
  { screen: "home", art: "0", tint: "0", black: "0", live: "1" },
  Object.fromEntries(new URLSearchParams(location.search)),
);

const esc = (s) =>
  String(s ?? "").replace(/[&<>"]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" })[c]);

const kindOf = (f) => (f.kind === "series" ? "series" : f.kind?.startsWith("anime") ? "anime" : "film");
const by = (f) => [f.directors?.[0], f.year].filter(Boolean).join(" · ");
const minutes = (m) => (m ? `${Math.floor(m / 60)} h ${String(m % 60).padStart(2, "0")}` : "");
const withArt = () => STATE.art === "1";
const still = (f, n = 1) => (f.still ? `../assets/${f.still}-${n}.jpg` : null);

/** A card's face alone, with no link: for places that are already a link. */
function cover(f) {
  const art = withArt() && still(f, 0);
  return art
    ? `<span class="tcard art" data-kind="${kindOf(f)}"><img src="${art}" alt=""></span>`
    : `<span class="tcard" data-kind="${kindOf(f)}"><span></span><span class="t">${esc(f.title)}</span><span></span></span>`;
}

/** One card: the still when there is artwork for it, the typographic card otherwise. */
function card(f, { n, marks = "", focused = false, caption = false } = {}) {
  const art = withArt() && still(f, 0);
  const cls = `tcard${art ? " art" : ""}${focused ? " focused" : ""}`;
  const kind = kindOf(f);
  const inner = art
    ? `<img src="${art}" alt="">`
    : `${n ? `<span class="spine">${String(n).padStart(3, "0")}</span>` : "<span></span>"}
       <span class="kind">${kind === "film" ? "" : kind === "series" ? "SERIES" : "ANIME"}</span>
       <span class="t">${esc(f.title)}</span>
       <span class="by">${esc(by(f))}</span>`;
  const m = marks
    ? `<span class="marks">${marks.includes("l") ? '<i class="mark local" title="On this PC"></i>' : ""}${marks.includes("s") ? '<i class="mark stream" title="Can stream"></i>' : ""}</span>`
    : "";
  const cap = caption
    ? `<span class="cap"><span class="cap-t">${esc(f.title)}</span><span class="cap-y">${esc(f.year ?? "")}</span></span>`
    : "";
  return `<a class="cardwrap" href="?${q({ screen: "title" })}"><span class="${cls}" data-kind="${kind}">${inner}${m}</span>${cap}</a>`;
}

/** The address with some state changed. */
function q(change) {
  return new URLSearchParams({ ...STATE, ...change }).toString();
}

/** The review bar: which screen, artwork, and the three taste calls. */
function reviewBar(name, other) {
  const t = (key, on, off, label) =>
    `<button aria-pressed="${STATE[key] === on}" onclick="location.search='${q({ [key]: STATE[key] === on ? off : on })}'">${label}</button>`;
  const s = (screen, label) =>
    `<button aria-pressed="${STATE.screen === screen}" onclick="location.search='${q({ screen })}'">${label}</button>`;
  return `<div class="review">
    <span><strong>${name}</strong><a href="index.html">all mockups</a> · <a href="${other.href}?${q({})}">${other.label}</a></span>
    <span class="group">${s("home", "Home")}${s("films", "Films")}${s("title", "Title page")}</span>
    <span class="group">${t("art", "1", "0", "With artwork")}</span>
    <span class="group"><span class="note">Taste calls:</span>${t("tint", "1", "0", "I76 tinted cards")}${t("black", "1", "0", "I77 true black")}${t("live", "0", "1", "I78 hide Live")}</span>
    <span class="note">Resize the window: the masthead must hold at 1024 × 640.</span>
  </div>`;
}

function applyState() {
  document.body.classList.toggle("tinted", STATE.tint === "1");
  document.body.classList.toggle("true-black", STATE.black === "1");
  document.body.classList.toggle("hide-live", STATE.live === "0");
  document.querySelectorAll(".screen").forEach((el) => el.classList.toggle("on", el.dataset.screen === STATE.screen));
}

/* A profile's state, which the catalogue cannot supply: what is half-watched. */
const PROFILE = {
  name: "J",
  continuing: [
    { f: () => DATA.series[0], note: "S2 E4 · next", progress: 0.42 },
    { f: () => DATA.director[0], note: "1 h 12 left", progress: 0.62 },
    { f: () => DATA.playable[4], note: "58 min left", progress: 0.3 },
  ],
};
