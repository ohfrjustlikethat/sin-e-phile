/**
 * The Xbox controller as a remote — ADR-0041, SPEC.md §9.4.
 *
 * Windows presents an Xbox controller (Bluetooth, the wireless adapter or USB) to the
 * WebView through the standard Gamepad API, with the W3C "standard" button layout. This
 * module turns presses into one of two things:
 *
 * - **Player intents**, when the player is on screen — the same intents the keyboard
 *   sends (`features/player/intents.ts`), so the two can never offer different things.
 * - **Focus navigation** everywhere else: the D-pad and left stick move focus to the
 *   nearest focusable thing in that direction, A activates it, B goes back.
 *
 * Everything that decides something is a pure function, tested in `gamepad.test.ts`;
 * `startGamepad` is the thin loop that reads the hardware.
 */
import type { Intent } from "@/features/player/intents";
import { remappedButton, useControls } from "@/lib/controls";

/** W3C standard gamepad layout. */
export const BUTTON = {
  A: 0, B: 1, X: 2, Y: 3, LB: 4, RB: 5, LT: 6, RT: 7, VIEW: 8, MENU: 9, LS: 10, RS: 11,
  UP: 12, DOWN: 13, LEFT: 14, RIGHT: 15,
} as const;

export type Direction = "up" | "down" | "left" | "right";

export type NavAction =
  | { kind: "move"; direction: Direction }
  | { kind: "activate" }
  | { kind: "back" }
  | { kind: "tab"; next: boolean }
  | { kind: "search" }
  | { kind: "settings" }
  /** X: options for whatever has focus, as the keyboard's context-menu key (Phase 18: "not for me"). */
  | { kind: "options" }
  /** RT: Surprise me, from anywhere while browsing (Phase 18, ADR-0043); inside a long grid, the next page. */
  | { kind: "surprise" }
  /** LT: inside a long grid, the page before (Appendix F, I45); nothing elsewhere. */
  | { kind: "page"; next: boolean }
  /** Menu held: the system menu (Appendix F, I64): switch profile, Settings, exit, sleep or shut down. */
  | { kind: "system" };

/** One frame of a pad: which buttons are down, and the sticks. */
export interface PadFrame {
  pressed: boolean[];
  stickX: number;
  stickY: number;
  /** The right stick, which scrolls (Phase 16). */
  rightX?: number;
  rightY?: number;
}

/** Below this the right stick is resting, not scrolling. */
export const SCROLL_FROM = 0.2;
/** The fastest scroll, the stick pushed all the way, in pixels a second. */
export const SCROLL_MAX = 2400;

/**
 * The right stick's scroll speed, in pixels a second (Phase 16): nothing inside the dead
 * zone, then rising with the square of how far it is pushed past it, so a gentle push reads
 * a line at a time and a full push crosses a page in about a third of a second.
 */
export function scrollSpeed(v: number): number {
  const a = Math.abs(v);
  if (a <= SCROLL_FROM) return 0;
  const t = Math.min(1, (a - SCROLL_FROM) / (1 - SCROLL_FROM));
  return Math.sign(v) * t * t * SCROLL_MAX;
}

/** Of `boxes`, the one nearest `from` (centre to centre), or -1: where focus goes when
 * the box it was in has scrolled out of view. */
export function nearestBox(from: Box, boxes: Box[]): number {
  const cx = from.x + from.width / 2;
  const cy = from.y + from.height / 2;
  let best = -1;
  let bestD = Infinity;
  boxes.forEach((b, i) => {
    const d = Math.hypot(b.x + b.width / 2 - cx, b.y + b.height / 2 - cy);
    if (d < bestD) {
      bestD = d;
      best = i;
    }
  });
  return best;
}

const DEADZONE = 0.5;

/** Where a resting thumb starts to tilt the focused tile (ADR-0042); below it is noise. */
export const TILT_FROM = 0.12;
/** The most a tile tilts, in degrees. */
export const TILT_MAX = 6;

/**
 * The tilt for a thumb resting on the left stick: inside the band between noise and the
 * navigation deadzone, up to 6° toward the thumb; outside it, flat. Past the deadzone the
 * stick moves focus instead, so the two never fight.
 */
export function tiltFor(x: number, y: number): { rx: number; ry: number } {
  const m = Math.hypot(x, y);
  if (m <= TILT_FROM || m >= DEADZONE) return { rx: 0, ry: 0 };
  const deg = (TILT_MAX * (m - TILT_FROM)) / (DEADZONE - TILT_FROM);
  // Stick up (y < 0) tips the top away; stick right turns the right edge away.
  // `|| 0` turns a -0 (from -y when y is 0) into a plain 0.
  return { rx: (-y / m) * deg || 0, ry: (x / m) * deg || 0 };
}

/** The four directions a frame is holding, from the D-pad or the left stick. */
export function heldDirections(f: PadFrame): Set<Direction> {
  const d = new Set<Direction>();
  if (f.pressed[BUTTON.UP] || f.stickY < -DEADZONE) d.add("up");
  if (f.pressed[BUTTON.DOWN] || f.stickY > DEADZONE) d.add("down");
  if (f.pressed[BUTTON.LEFT] || f.stickX < -DEADZONE) d.add("left");
  if (f.pressed[BUTTON.RIGHT] || f.stickX > DEADZONE) d.add("right");
  return d;
}

/** Buttons that went down this frame. A held button fires once, not every frame. */
export function newlyPressed(prev: PadFrame | null, now: PadFrame): number[] {
  return now.pressed.flatMap((down, i) => (down && !prev?.pressed[i] ? [i] : []));
}

/** The player's mapping (ADR-0041's table). */
export function playerIntent(button: number): Intent | null {
  // Appendix F, I62: the six function buttons may trade what they do (Settings, Controller).
  const remapped = remappedButton(useControls.getState().controls, button);
  if (remapped) return remapped;
  switch (button) {
    case BUTTON.A:
      return { kind: "toggle_pause" };
    // The player menu: every control the keyboard has, reachable by D-pad (ADR-0041).
    case BUTTON.MENU:
      return { kind: "player_menu" };
    // View: full screen, as ADR-0045's table says, through the player so it knows.
    case BUTTON.VIEW:
      return { kind: "fullscreen" };
    case BUTTON.B:
      return { kind: "back" };
    // ADR-0045's TV-standard mapping: Y the subtitles, X the sound, the bumpers the
    // episode. Moving the subtitles in time is the panel's (Menu), as G and H are the keys'.
    case BUTTON.Y:
      return { kind: "subtitles_menu" };
    case BUTTON.X:
      return { kind: "audio_menu" };
    case BUTTON.LT:
      return { kind: "seek", seconds: -30 };
    case BUTTON.RT:
      return { kind: "seek", seconds: 30 };
    case BUTTON.LB:
      return { kind: "episode", next: false };
    case BUTTON.RB:
      return { kind: "episode", next: true };
    case BUTTON.LEFT:
      return { kind: "seek", seconds: -10 };
    case BUTTON.RIGHT:
      return { kind: "seek", seconds: 10 };
    case BUTTON.UP:
      return { kind: "volume", delta: 5 };
    case BUTTON.DOWN:
      return { kind: "volume", delta: -5 };
    default:
      return null;
  }
}

/** Browsing's mapping. Directions are handled separately, with repeat. */
export function navAction(button: number): NavAction | null {
  switch (button) {
    case BUTTON.A:
      return { kind: "activate" };
    case BUTTON.B:
      return { kind: "back" };
    case BUTTON.LB:
      return { kind: "tab", next: false };
    case BUTTON.RB:
      return { kind: "tab", next: true };
    case BUTTON.Y:
      return { kind: "search" };
    case BUTTON.X:
      return { kind: "options" };
    case BUTTON.RT:
      return { kind: "surprise" };
    case BUTTON.LT:
      return { kind: "page", next: false };
    case BUTTON.MENU:
      return { kind: "settings" };
    default:
      return null;
  }
}

export interface Box {
  x: number;
  y: number;
  width: number;
  height: number;
}

/**
 * Spatial navigation: the candidate nearest to `from` in `direction`, or -1.
 *
 * A candidate counts only if it lies in that direction (its centre beyond the current
 * one's). Among those, distance along the direction counts fully and sideways drift
 * counts double, so "down" prefers the thing directly below over a slightly nearer thing
 * off to the side — what a remote user expects.
 *
 * Sideways drift is the gap between the two boxes' edges, zero when they overlap — not
 * the distance between centres, which made a wide button "far" from a small option
 * sitting under its right half, so Up from the option skipped the button for the
 * masthead (found by the controller flow, Phase 9).
 */
export function nearest(from: Box, candidates: Box[], direction: Direction): number {
  const cx = from.x + from.width / 2;
  const cy = from.y + from.height / 2;
  const gapX = (c: Box) => Math.max(0, c.x - (from.x + from.width), from.x - (c.x + c.width));
  const gapY = (c: Box) => Math.max(0, c.y - (from.y + from.height), from.y - (c.y + c.height));
  let best = -1;
  let bestScore = Infinity;
  // The beam: a target that overlaps the focused one across the direction of travel (on
  // its row, moving left or right; in its column, moving up or down) always beats one that
  // does not, however close. Without it, Right from Back went to the button above-right
  // instead of along the row to Continue (found by the Phase 14 pad flow).
  let beam = -1;
  let beamScore = Infinity;
  candidates.forEach((c, i) => {
    // Centre distance only breaks ties between boxes that overlap equally.
    const tie = 0.01 * Math.hypot(c.x + c.width / 2 - cx, c.y + c.height / 2 - cy);
    let along: number;
    let across: number;
    switch (direction) {
      case "down":
        if (c.y + c.height / 2 <= cy + 1) return;
        along = c.y - (from.y + from.height);
        across = gapX(c);
        break;
      case "up":
        if (c.y + c.height / 2 >= cy - 1) return;
        along = from.y - (c.y + c.height);
        across = gapX(c);
        break;
      case "right":
        if (c.x + c.width / 2 <= cx + 1) return;
        along = c.x - (from.x + from.width);
        across = gapY(c);
        break;
      case "left":
        if (c.x + c.width / 2 >= cx - 1) return;
        along = from.x - (c.x + c.width);
        across = gapY(c);
        break;
    }
    const score = Math.max(along, 0) + 2 * across + tie;
    if (score < bestScore) {
      bestScore = score;
      best = i;
    }
    if (across === 0 && score < beamScore) {
      beamScore = score;
      beam = i;
    }
  });
  return beam >= 0 ? beam : best;
}

/**
 * [`nearest`], staying in the focused element's own region (the page, the masthead, a
 * dialog) while anything lies that way in it. Without this, the visible masthead beat a
 * button just off screen above, so on a long page up oscillated between the masthead
 * and the page and never climbed it (found by the Phase 14 pad flow).
 */
export function nearestInRegion(
  from: Box,
  candidates: Box[],
  sameRegion: boolean[],
  direction: Direction,
): number {
  const inside = candidates.map((c, i) => (sameRegion[i] ? c : null));
  const indices = inside.flatMap((c, i) => (c ? [i] : []));
  const local = nearest(
    from,
    indices.map((i) => candidates[i] as Box),
    direction,
  );
  if (local >= 0) return indices[local] as number;
  return nearest(from, candidates, direction);
}

/** How long a direction is held before it repeats, and how fast it then repeats. */
/** How long Menu is held to open the system menu (Appendix F, I64). A shorter press is Settings, on its release. */
export const HOLD_MS = 700;

export interface Hold {
  since: number | null;
  fired: boolean;
}

/** One frame of a held button: "hold" once it has been down `HOLD_MS`, "tap" when let go before that. */
export function holdStep(h: Hold, down: boolean, now: number): { hold: Hold; fire: "tap" | "hold" | null } {
  if (down) {
    if (h.since === null) return { hold: { since: now, fired: false }, fire: null };
    if (!h.fired && now - h.since >= HOLD_MS) return { hold: { since: h.since, fired: true }, fire: "hold" };
    return { hold: h, fire: null };
  }
  if (h.since === null) return { hold: h, fire: null };
  return { hold: { since: null, fired: false }, fire: h.fired ? null : "tap" };
}

export const REPEAT_DELAY_MS = 400;
export const REPEAT_EVERY_MS = 120;

/** Whether a held direction should fire at `now`, given when it started and last fired. */
export function shouldRepeat(heldSince: number, lastFired: number, now: number): boolean {
  return now - heldSince >= REPEAT_DELAY_MS && now - lastFired >= REPEAT_EVERY_MS;
}

const FOCUSABLE =
  'a[href], button:not([disabled]), input:not([disabled]), select, textarea, [tabindex]:not([tabindex="-1"]), [role="switch"], [role="slider"]';

function visibleFocusables(): HTMLElement[] {
  return Array.from(document.querySelectorAll<HTMLElement>(FOCUSABLE)).filter((el) => {
    const r = el.getBoundingClientRect();
    // What is inert never takes focus, so a press towards it would do nothing.
    return r.width > 0 && r.height > 0 && !el.closest("[inert]") && getComputedStyle(el).visibility !== "hidden";
  });
}

/** The part of the screen an element belongs to: a dialog (its own heading is part of it), the masthead, the page. */
function region(el: Element): Element | null {
  return el.closest('[role="dialog"], [aria-label="On-screen keyboard"]') ?? el.closest("header, main");
}

function box(el: Element): Box {
  const r = el.getBoundingClientRect();
  return { x: r.x, y: r.y, width: r.width, height: r.height };
}

/** Move focus one step in `direction` from whatever has it. Returns false at an edge. */
export function moveFocus(direction: Direction): boolean {
  const all = visibleFocusables();
  const current = document.activeElement as HTMLElement | null;
  if (!current || current === document.body || !all.includes(current)) {
    // Nothing has it, as after a bumper changed the tab: into what is open, or the page, at what is on the screen. Up
    // is the masthead's, which is also what is left when the page has nothing to give.
    const within = document.querySelector('[role="dialog"]') ?? document.querySelector("main");
    const first = direction === "up" ? undefined : all.find((el) => within?.contains(el) && onScreen(el));
    const to = first ?? all[0];
    to?.focus({ preventScroll: true });
    return !!to;
  }
  // A page may name where a direction goes (`data-pad-down="<id>"`) when the nearest box is not what a person
  // means: Down from the title page's wide Play is the first round button, not the one under Play's middle
  // (Phase 16). Honoured only when that element is on screen to be focused.
  const named = current.dataset[`pad${direction[0]!.toUpperCase()}${direction.slice(1)}`];
  const hinted = named ? document.getElementById(named) : null;
  if (hinted && all.includes(hinted)) {
    hinted.focus({ preventScroll: true });
    hinted.scrollIntoView({ block: "nearest", inline: "nearest" });
    return true;
  }
  const mine = region(current);
  // A dialog holds the D-pad (Phase 16): Down at the foot of the player's panel went to the
  // bar beneath it, where A then opened a menu over the panel. Elsewhere a region is only
  // preferred, so a page's edge still leads to the masthead.
  const trapped = mine?.getAttribute("role") === "dialog";
  const others = all.filter((el) => el !== current && (!trapped || region(el) === mine));
  const i = nearestInRegion(
    box(current),
    others.map(box),
    others.map((el) => region(el) === mine),
    direction,
  );
  const nearestOne = others[i];
  if (!nearestOne) return false;
  // Something that walks itself (the guide, `data-pad-own`) is entered at the one place it gives the focus, which is
  // what is on now or where the person left it, and not at whichever of its thousand places is the nearest.
  const own = nearestOne.closest("[data-pad-own]");
  const target = (own && !own.contains(current) && own.querySelector<HTMLElement>('[tabindex="0"]')) || nearestOne;
  target.focus({ preventScroll: true });
  // Rows glide to keep the focused tile in view (ADR-0042), unless motion is reduced.
  const reduce = window.matchMedia?.("(prefers-reduced-motion: reduce)").matches;
  target.scrollIntoView({ block: "nearest", inline: "nearest", behavior: reduce ? "auto" : "smooth" });
  return true;
}

/**
 * Set a form control's value as a person would, so React's `onChange` runs: through the
 * prototype's setter, because React tracks an input's value through the element's own setter
 * and ignores an event when that says nothing changed; then the event React listens for
 * (`input` for a slider, `change` for a select).
 */
export function setControlValue(el: HTMLInputElement | HTMLSelectElement, value: string): void {
  const proto = el instanceof HTMLSelectElement ? HTMLSelectElement.prototype : HTMLInputElement.prototype;
  Object.getOwnPropertyDescriptor(proto, "value")?.set?.call(el, value);
  el.dispatchEvent(new Event(el instanceof HTMLSelectElement ? "change" : "input", { bubbles: true }));
}

/**
 * Left and Right on a focused slider change its value by one step, as the arrow keys do
 * (Phase 16, ADR-0041): the D-pad moved focus off it instead, so a slider could not be set
 * by pad at all. Up and Down still move between controls. Returns `"changed"`, `"end"` (at
 * its minimum or maximum: focus stays, nothing changes), or `null` when there is no slider
 * to adjust and focus should move.
 */
export function adjustValue(direction: Direction): "changed" | "end" | null {
  const el = document.activeElement;
  if (!(el instanceof HTMLInputElement) || el.type !== "range") return null;
  if (direction !== "left" && direction !== "right") return null;
  const step = Number(el.step) || 1;
  const min = el.min === "" ? 0 : Number(el.min);
  const max = el.max === "" ? 100 : Number(el.max);
  const now = Number(el.value);
  const next = Math.min(max, Math.max(min, now + (direction === "right" ? step : -step)));
  if (next === now) return "end";
  setControlValue(el, String(next));
  return "changed";
}

/**
 * A line picked up to be moved (Phase 20: a list, where X picks a title up): while focus is inside an element marked
 * `data-held`, Up and Down move the line rather than focus, sent to it as Alt+Up and Alt+Down, the keyboard's way to
 * move a line; Left and Right do nothing, so focus cannot wander off with the line held. Returns whether the press was
 * the held line's.
 */
export function moveHeld(direction: Direction): boolean {
  const el = document.activeElement as HTMLElement | null;
  if (!el?.closest("[data-held]")) return false;
  if (direction === "up" || direction === "down") {
    el.dispatchEvent(
      new KeyboardEvent("keydown", {
        key: direction === "up" ? "ArrowUp" : "ArrowDown",
        altKey: true,
        bubbles: true,
        cancelable: true,
      }),
    );
  }
  return true;
}

/** Whether `el` scrolls along an axis: it overflows, and its style lets it. */
function scrolls(el: Element, vertical: boolean): boolean {
  const style = getComputedStyle(el);
  const overflow = vertical ? style.overflowY : style.overflowX;
  if (overflow !== "auto" && overflow !== "scroll") return false;
  return vertical ? el.scrollHeight > el.clientHeight + 1 : el.scrollWidth > el.clientWidth + 1;
}

/** What the right stick scrolls: the nearest scrolling ancestor of the focused element
 * along that axis; else what scrolls in the open dialog (the paused film's details beside
 * its Resume button); else the page. */
function scrollTarget(vertical: boolean): Element | null {
  for (let el = document.activeElement; el && el !== document.body; el = el.parentElement) {
    if (scrolls(el, vertical)) return el;
  }
  const dialogs = document.querySelectorAll('[role="dialog"]');
  const dialog = dialogs[dialogs.length - 1];
  if (dialog) {
    // The dialog itself first: the player's panel is the dialog, and it is what scrolls.
    const inside = [dialog, ...dialog.querySelectorAll("*")].find((el) => scrolls(el, vertical));
    if (inside) return inside;
  }
  if (!vertical) return null;
  const main = document.querySelector("main");
  if (main && scrolls(main, true)) return main;
  return document.scrollingElement;
}

/**
 * Scroll snapping, suspended while the stick drives an element. A rail snaps its cards
 * (`scroll-snap-type: x proximity`), and the stick moves it a few pixels a frame, each of
 * which snapped straight back to the card it started on: the stick could not move a rail
 * at all. The inline value each element had is kept here and put back at rest, when the
 * rail settles on the nearest card as a TV's does.
 */
const unsnapped = new Map<HTMLElement, string>();

function suspendSnap(el: Element): void {
  if (!(el instanceof HTMLElement) || unsnapped.has(el)) return;
  if (getComputedStyle(el).scrollSnapType === "none") return;
  unsnapped.set(el, el.style.scrollSnapType);
  el.style.scrollSnapType = "none";
}

/** The stick is at rest: everything it scrolled snaps again. */
export function releaseSnap(): void {
  for (const [el, inline] of unsnapped) el.style.scrollSnapType = inline;
  unsnapped.clear();
}

/**
 * Scroll by the right stick for `dtMs` (Phase 16, ADR-0045), then, if the focused element
 * has left the view, move focus to the visible control nearest where it was, so the next
 * D-pad press starts from what is on screen.
 */
export function scrollByStick(x: number, y: number, dtMs: number): boolean {
  noteFocus();
  const dy = (scrollSpeed(y) * dtMs) / 1000;
  const dx = (scrollSpeed(x) * dtMs) / 1000;
  let moved = false;
  if (dy !== 0) {
    const t = scrollTarget(true);
    if (t) {
      suspendSnap(t);
      const before = t.scrollTop;
      t.scrollTop += dy;
      moved ||= t.scrollTop !== before;
    }
  }
  if (dx !== 0) {
    const t = scrollTarget(false);
    if (t) {
      suspendSnap(t);
      const before = t.scrollLeft;
      t.scrollLeft += dx;
      moved ||= t.scrollLeft !== before;
    }
  }
  if (moved) lastScrollAt = performance.now();
  if (moved || focusLost()) followFocus();
  return moved;
}

/** Where focus last was, for when the element holding it is gone. */
let lastFocusBox: Box | null = null;
let lastFocusRegion: Element | null = null;
/** The element that last held focus, and everything it sat in, nearest first. */
let lastFocusChain: Element[] = [];

/** Remember where focus is, while it is somewhere. */
export function noteFocus(): void {
  const el = document.activeElement;
  if (!el || el === document.body || !el.isConnected) return;
  lastFocusBox = box(el);
  lastFocusRegion = region(el);
  if (lastFocusChain[0] !== el) {
    lastFocusChain = [];
    for (let p: Element | null = el; p; p = p.parentElement) lastFocusChain.push(p);
  }
}

/**
 * Whether what held focus went with its whole screen: nothing it sat in is left on the page
 * below the main area, the masthead or the app's root (the player sits beside the page, not
 * inside it: with the root missing here, leaving it put focus on the title page's stars
 * whenever its sources took longer to answer than a frame). A button that disabled itself, a form replaced by
 * what it saved, a card a rail dropped: each leaves its section behind. Opening another
 * screen does not, and that screen decides where focus starts.
 */
function wentWithItsScreen(): boolean {
  const left = lastFocusChain.find((el) => el.isConnected);
  return !left || left.matches("main, header, #root, body, html");
}
/** When the stick last moved something (ms, `performance.now`). */
let lastScrollAt = -Infinity;
/** With the mouse, how long after the stick stops a lost focus is still the stick's doing. */
export const FOLLOW_GRACE_MS = 600;

// A virtualised rail unmounts the card that held focus once it scrolls away, and focus
// falls to the page itself: that is lost, not "in view" (Phase 16).
function focusLost(): boolean {
  const current = document.activeElement;
  return !current || current === document.body || !current.isConnected;
}

/**
 * Whether an element can be seen: inside the window and inside every scrolling box around
 * it. A rail keeps a few cards mounted either side of what shows; they have a size and a
 * place, but are clipped by the rail, and focus must not go to them.
 */
export function onScreen(el: Element): boolean {
  const r = el.getBoundingClientRect();
  if (!(r.width > 0 && r.bottom > 0 && r.top < innerHeight && r.right > 0 && r.left < innerWidth)) return false;
  for (let p = el.parentElement; p && p !== document.body; p = p.parentElement) {
    const s = getComputedStyle(p);
    if (s.overflowX === "visible" && s.overflowY === "visible") continue;
    const c = p.getBoundingClientRect();
    // Half of it showing counts, so a card cut at the rail's edge is still a place to land.
    const midX = r.left + r.width / 2;
    const midY = r.top + r.height / 2;
    if (midX < c.left || midX > c.right || midY < c.top || midY > c.bottom) return false;
  }
  return true;
}

/** If focus has left the view, or the page, put it on the visible control nearest where it was. */
function followFocus(): void {
  const current = document.activeElement as HTMLElement | null;
  if (current && !focusLost() && onScreen(current)) return;
  const r = focusLost() || !current ? null : current.getBoundingClientRect();
  // Inside a dialog, focus follows within it, as the D-pad does (see `moveFocus`).
  const fromRegion = r && current ? region(current) : lastFocusRegion;
  const trapped = fromRegion?.getAttribute("role") === "dialog" && fromRegion.isConnected;
  const all = visibleFocusables().filter((el) => onScreen(el) && (!trapped || region(el) === fromRegion));
  const from: Box = r
    ? { x: r.x, y: r.y, width: r.width, height: r.height }
    : (lastFocusBox ?? { x: innerWidth / 2, y: innerHeight / 2, width: 0, height: 0 });
  const i = nearestBox(from, all.map(box));
  all[i]?.focus({ preventScroll: true });
}

/**
 * Focus that fell to the page is put back near where it was (Phase 16). It falls when the
 * element holding it goes: a virtualised rail drops a card a frame or two after the stick
 * scrolled it away; a button disables itself once pressed ("Add", its field cleared); a
 * form gives way to what it saved ("Save key" becomes "Your key is saved"). With the pad
 * driving, focus on the page itself is never wanted: the D-pad has nowhere to start from.
 * Otherwise it is left alone (a click put it there), except within `FOLLOW_GRACE_MS` of
 * the stick moving something. While a film plays the player owns the buttons, so only a
 * focus lost inside a dialog still open over it (the panel, a quick menu: choosing a found
 * subtitle closes the list it was in) is put back, and only within it. Never when a whole
 * screen went (`wentWithItsScreen`).
 */
export function rescueFocus(now: number): void {
  if (!focusLost() || wentWithItsScreen()) return;
  const inOpenDialog = lastFocusRegion?.getAttribute("role") === "dialog" && lastFocusRegion.isConnected;
  if (document.documentElement.dataset["playing"] !== undefined && !inOpenDialog) return;
  const padDriving = document.documentElement.dataset["input"] === "pad";
  if (!padDriving && now - lastScrollAt > FOLLOW_GRACE_MS) return;
  followFocus();
}

/**
 * What the keyboard's menu key does, for the pad's X: the key itself and then, unless something took it, the menu event
 * a browser raises after it. Without the second, a screen that listens for a right click never hears the pad.
 */
export function pressMenuKey(el: Element | null): void {
  const on = { bubbles: true, cancelable: true };
  if (el?.dispatchEvent(new KeyboardEvent("keydown", { key: "ContextMenu", ...on }))) {
    el.dispatchEvent(new MouseEvent("contextmenu", on));
  }
}

/** Mark the document as driven by a pad (or not), for the ten-foot focus treatment. */
export function setPadMode(on: boolean): void {
  if (on) {
    document.documentElement.dataset.input = "pad";
    document.documentElement.dataset["focusVisible"] = "true";
  } else delete document.documentElement.dataset.input;
}

export interface GamepadHandlers {
  /** Returns true if the player took the intent (it is on screen). The D-pad and A say so: paused, they are the
   * pause screen's (ADR-0043), where the triggers, the keys and the media keys still work the film. */
  player: (intent: Intent, hand?: "dpad" | "a") => boolean;
  nav: (action: NavAction) => void;
  /** A resting thumb's tilt for the focused tile, in degrees (ADR-0042). */
  tilt?: (rx: number, ry: number) => void;
  /** A went down or up: the focused tile presses in and springs back. */
  press?: (down: boolean) => void;
  /** The View button: toggle full screen. */
  view?: () => void;
  /** The first pad input since launch. */
  pickup?: () => void;
}

function frameOf(pad: Gamepad): PadFrame {
  return {
    pressed: pad.buttons.map((b) => b.pressed || b.value > 0.6),
    stickX: pad.axes[0] ?? 0,
    stickY: pad.axes[1] ?? 0,
    rightX: pad.axes[2] ?? 0,
    rightY: pad.axes[3] ?? 0,
  };
}

/** Both sticks as they are held, -1 to 1 each way, nothing inside a resting thumb's range. */
export interface Sticks {
  left: { x: number; y: number };
  right: { x: number; y: number };
}

/** Which of them somebody took: the rest keep what they always do. */
export type Taken = { left: boolean; right: boolean };

/** How far a stick is pushed past where a thumb rests, rising with the square so that a little is a little. */
export function pushed(x: number, y: number): { x: number; y: number } {
  const m = Math.hypot(x, y);
  if (m <= SCROLL_FROM) return { x: 0, y: 0 };
  const t = Math.min(1, (m - SCROLL_FROM) / (1 - SCROLL_FROM));
  return { x: (x / m) * t * t || 0, y: (y / m) * t * t || 0 };
}

let sticks: ((held: Sticks, dtMs: number) => Taken) | null = null;

/**
 * Take the sticks as they are, every frame (Phase 26: the reader moves a page and a strip by how far they are pushed,
 * not a step at a time). `fn` says which it took; a stick taken neither moves focus nor scrolls. Returns the release.
 */
export function claimSticks(fn: (held: Sticks, dtMs: number) => Taken): () => void {
  sticks = fn;
  return () => {
    if (sticks === fn) sticks = null;
  };
}

let claim: ((button: number) => boolean) | null = null;

/** Take buttons before the player and navigation do; `fn` returns true for each it
 * handled. Returns the release. One claimant at a time: the newest wins. */
export function claimButtons(fn: (button: number) => boolean): () => void {
  claim = fn;
  return () => {
    if (claim === fn) claim = null;
  };
}

/**
 * Read the first connected pad every animation frame and dispatch. Returns a stop
 * function. Mouse or keyboard input switches the ten-foot focus treatment off again.
 */
export function startGamepad(handlers: GamepadHandlers): () => void {
  let prev: PadFrame | null = null;
  const held = new Map<Direction, { since: number; last: number }>();
  let raf = 0;
  let pickedUp = false;
  let lastTilt = { rx: 0, ry: 0 };
  let lastTick = 0;
  // Appendix F, I64: Menu held opens the system menu; browsing's press (Settings) waits for the release.
  let menu: Hold = { since: null, fired: false };
  let menuTap = false;

  const fireDirection = (d: Direction) => {
    const asButton = { up: BUTTON.UP, down: BUTTON.DOWN, left: BUTTON.LEFT, right: BUTTON.RIGHT }[d];
    const intent = playerIntent(asButton);
    if (!(intent && handlers.player(intent, "dpad"))) handlers.nav({ kind: "move", direction: d });
  };

  const tick = (now: number) => {
    const pad = navigator.getGamepads?.().find((p): p is Gamepad => !!p && p.connected);
    if (pad) {
      const frame = frameOf(pad);
      const pressed = newlyPressed(prev, frame).filter((b) => b < BUTTON.UP || b > BUTTON.RIGHT);
      const rx = frame.rightX ?? 0;
      const ry = frame.rightY ?? 0;
      const thumbs = { left: pushed(frame.stickX, frame.stickY), right: pushed(rx, ry) };
      const taken = sticks?.(thumbs, Math.min(50, lastTick ? now - lastTick : 16));
      const moving = Object.values(thumbs).some((s) => s.x !== 0 || s.y !== 0);
      const dirs = heldDirections(taken?.left ? { ...frame, stickX: 0, stickY: 0 } : frame);
      const tilt = taken?.left ? { rx: 0, ry: 0 } : tiltFor(frame.stickX, frame.stickY);
      const scrolling = !taken?.right && (scrollSpeed(rx) !== 0 || scrollSpeed(ry) !== 0);
      const active = pressed.length > 0 || dirs.size > 0 || tilt.rx !== 0 || tilt.ry !== 0 || moving;
      if (active) {
        travel = 0;
        setPadMode(true);
        if (!pickedUp) {
          pickedUp = true;
          handlers.pickup?.();
        }
      }
      if (tilt.rx !== lastTilt.rx || tilt.ry !== lastTilt.ry) {
        lastTilt = tilt;
        handlers.tilt?.(tilt.rx, tilt.ry);
      }
      const aNow = !!frame.pressed[BUTTON.A];
      if (aNow !== !!prev?.pressed[BUTTON.A] && (aNow || prev)) handlers.press?.(aNow);
      // The right stick scrolls whatever holds focus (Phase 16). A frame's time, capped so
      // a stall does not throw the page.
      if (scrolling) scrollByStick(rx, ry, Math.min(50, lastTick ? now - lastTick : 16));
      else {
        releaseSnap();
        rescueFocus(now);
        noteFocus();
      }
      for (const b of pressed) {
        // Something on screen may own a button outright: the on-screen keyboard's X, Y,
        // triggers, bumpers and Menu (ADR-0043).
        if (claim?.(b)) continue;
        const intent = playerIntent(b);
        if (intent && handlers.player(intent, b === BUTTON.A ? "a" : undefined)) continue;
        // View: the player's own full screen while it plays (so it knows, and says "Exit
        // full screen"), the window's everywhere else. Never both.
        if (b === BUTTON.VIEW) {
          handlers.view?.();
          continue;
        }
        if (b === BUTTON.MENU) {
          menuTap = true;
          continue;
        }
        const action = navAction(b);
        if (action) handlers.nav(action);
      }
      const step = holdStep(menu, !!frame.pressed[BUTTON.MENU], now);
      menu = step.hold;
      if (step.fire === "hold") {
        menuTap = false;
        handlers.nav({ kind: "system" });
      } else if (step.fire === "tap") {
        if (menuTap) handlers.nav({ kind: "settings" });
        menuTap = false;
      }
      for (const d of ["up", "down", "left", "right"] as Direction[]) {
        if (!dirs.has(d)) {
          held.delete(d);
          continue;
        }
        const h = held.get(d);
        if (!h) {
          held.set(d, { since: now, last: now });
          fireDirection(d);
        } else if (shouldRepeat(h.since, h.last, now)) {
          h.last = now;
          fireDirection(d);
        }
      }
      prev = frame;
    }
    lastTick = now;
    raf = requestAnimationFrame(tick);
  };
  raf = requestAnimationFrame(tick);

  // Leaving TV mode re-lays the page out at 100%, so a nudged desk mouse must not do it:
  // it takes a deliberate 32px of movement, or a key.
  let travel = 0;
  const moved = (e: MouseEvent) => {
    travel += Math.abs(e.movementX) + Math.abs(e.movementY);
    if (travel > 32) {
      travel = 0;
      setPadMode(false);
    }
  };
  // A real key only: B and X are sent on as Escape and the menu key, and they are still the pad.
  const off = (e: KeyboardEvent) => {
    if (e.isTrusted) setPadMode(false);
  };
  const resetTravel = () => (travel = 0);
  window.addEventListener("mousemove", moved);
  window.addEventListener("keydown", off);
  window.addEventListener("gamepadconnected", resetTravel);
  return () => {
    cancelAnimationFrame(raf);
    window.removeEventListener("mousemove", moved);
    window.removeEventListener("keydown", off);
    window.removeEventListener("gamepadconnected", resetTravel);
    setPadMode(false);
  };
}
