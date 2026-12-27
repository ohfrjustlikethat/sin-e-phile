import { afterEach, describe, expect, it, vi } from "vitest";
import {
  adjustValue, claimSticks, pushed, moveHeld, BUTTON, FOLLOW_GRACE_MS, HOLD_MS, holdStep, type Hold, noteFocus, rescueFocus, heldDirections, moveFocus, navAction, nearest, nearestBox,
  nearestInRegion, newlyPressed, onScreen, playerIntent, pressMenuKey, scrollByStick, scrollSpeed, SCROLL_MAX,
  shouldRepeat, startGamepad, tiltFor, TILT_MAX, type Box, type PadFrame,
} from "./gamepad";

/** ADR-0041: an Xbox controller drives the app like a remote. */

const frame = (down: number[] = [], stickX = 0, stickY = 0): PadFrame => {
  const pressed = Array(17).fill(false) as boolean[];
  down.forEach((b) => (pressed[b] = true));
  return { pressed, stickX, stickY };
};

describe("gamepad decisions", () => {
  it("a held button fires once, on the frame it went down", () => {
    expect(newlyPressed(null, frame([BUTTON.A]))).toEqual([BUTTON.A]);
    expect(newlyPressed(frame([BUTTON.A]), frame([BUTTON.A]))).toEqual([]);
    expect(newlyPressed(frame([BUTTON.A]), frame([BUTTON.A, BUTTON.B]))).toEqual([BUTTON.B]);
  });

  it("the D-pad and the stick both steer, past a deadzone", () => {
    expect([...heldDirections(frame([BUTTON.DOWN]))]).toEqual(["down"]);
    expect([...heldDirections(frame([], 0.9, 0))]).toEqual(["right"]);
    expect(heldDirections(frame([], 0.3, -0.2)).size).toBe(0);
  });

  it("maps the player buttons as ADR-0045's TV-standard table says", () => {
    expect(playerIntent(BUTTON.A)).toEqual({ kind: "toggle_pause" });
    expect(playerIntent(BUTTON.B)).toEqual({ kind: "back" });
    expect(playerIntent(BUTTON.Y)).toEqual({ kind: "subtitles_menu" });
    expect(playerIntent(BUTTON.X)).toEqual({ kind: "audio_menu" });
    expect(playerIntent(BUTTON.MENU)).toEqual({ kind: "player_menu" });
    expect(playerIntent(BUTTON.VIEW)).toEqual({ kind: "fullscreen" });
    expect(playerIntent(BUTTON.LEFT)).toEqual({ kind: "seek", seconds: -10 });
    expect(playerIntent(BUTTON.RIGHT)).toEqual({ kind: "seek", seconds: 10 });
    expect(playerIntent(BUTTON.UP)).toEqual({ kind: "volume", delta: 5 });
    expect(playerIntent(BUTTON.DOWN)).toEqual({ kind: "volume", delta: -5 });
    expect(playerIntent(BUTTON.LB)).toEqual({ kind: "episode", next: false });
    expect(playerIntent(BUTTON.RB)).toEqual({ kind: "episode", next: true });
    expect(playerIntent(BUTTON.RT)).toEqual({ kind: "seek", seconds: 30 });
    // The right stick scrolls; clicking it does nothing in the player.
    expect(playerIntent(BUTTON.RS)).toBeNull();
  });

  it("the right stick scrolls faster the further it is pushed, nothing when resting", () => {
    expect(scrollSpeed(0.15)).toBe(0);
    expect(scrollSpeed(-0.2)).toBe(0);
    expect(scrollSpeed(1)).toBe(SCROLL_MAX);
    expect(scrollSpeed(-1)).toBe(-SCROLL_MAX);
    const half = scrollSpeed(0.6);
    expect(half).toBeGreaterThan(0);
    expect(half).toBeLessThan(SCROLL_MAX / 2);
  });

  it("focus that scrolled out of view goes to the nearest box in view", () => {
    const gone: Box = { x: 100, y: -200, width: 100, height: 40 };
    const top: Box = { x: 100, y: 10, width: 100, height: 40 };
    const far: Box = { x: 900, y: 10, width: 100, height: 40 };
    const lower: Box = { x: 100, y: 400, width: 100, height: 40 };
    expect(nearestBox(gone, [lower, far, top])).toBe(2);
    expect(nearestBox(gone, [])).toBe(-1);
  });

  it("maps browsing buttons to navigation", () => {
    expect(navAction(BUTTON.A)).toEqual({ kind: "activate" });
    expect(navAction(BUTTON.RB)).toEqual({ kind: "tab", next: true });
    expect(navAction(BUTTON.Y)).toEqual({ kind: "search" });
    // Phase 18: X is "options for what has focus" (a recommended card's "not for me").
    expect(navAction(BUTTON.X)).toEqual({ kind: "options" });
    expect(navAction(BUTTON.RT)).toEqual({ kind: "surprise" });
  });

  it("repeats a held direction only after a delay", () => {
    expect(shouldRepeat(0, 0, 300)).toBe(false);
    expect(shouldRepeat(0, 0, 450)).toBe(true);
    expect(shouldRepeat(0, 450, 500)).toBe(false);
  });

  it("spatial navigation prefers what is directly in the direction asked", () => {
    const from: Box = { x: 100, y: 100, width: 100, height: 40 };
    const below: Box = { x: 100, y: 200, width: 100, height: 40 };
    const belowButFarSide: Box = { x: 600, y: 160, width: 100, height: 40 };
    const above: Box = { x: 100, y: 20, width: 100, height: 40 };
    expect(nearest(from, [belowButFarSide, below, above], "down")).toBe(1);
    expect(nearest(from, [belowButFarSide, below, above], "up")).toBe(2);
    expect(nearest(from, [below, above], "left")).toBe(-1);
  });
});

describe("stick tilt (ADR-0042)", () => {
  it("a resting thumb tilts toward itself; noise and navigation do not", () => {
    expect(tiltFor(0.05, 0)).toEqual({ rx: 0, ry: 0 }); // noise
    expect(tiltFor(0.9, 0)).toEqual({ rx: 0, ry: 0 }); // that is a move, not a tilt
    const right = tiltFor(0.4, 0);
    expect(right.ry).toBeGreaterThan(0);
    expect(right.rx).toBeCloseTo(0);
    const up = tiltFor(0, -0.4);
    expect(up.rx).toBeGreaterThan(0);
  });

  it("never tilts past the maximum", () => {
    for (const [x, y] of [[0.49, 0], [0.35, 0.35], [-0.2, 0.45]] as const) {
      const t = tiltFor(x, y);
      expect(Math.hypot(t.rx, t.ry)).toBeLessThanOrEqual(TILT_MAX + 1e-9);
    }
  });
});

describe("Menu held: the system menu (Appendix F, I64)", () => {
  it("a press is a tap on release; a hold fires once, and its release is nothing", () => {
    let h: Hold = { since: null, fired: false };
    const at = (down: boolean, now: number) => {
      const r = holdStep(h, down, now);
      h = r.hold;
      return r.fire;
    };
    expect(at(true, 0)).toBeNull();
    expect(at(true, HOLD_MS - 1)).toBeNull();
    expect(at(false, HOLD_MS)).toBe("tap");
    expect(at(true, 1000)).toBeNull();
    expect(at(true, 1000 + HOLD_MS)).toBe("hold");
    expect(at(true, 3000)).toBeNull();
    expect(at(false, 3100)).toBeNull();
    expect(at(false, 3200)).toBeNull();
  });
});

describe("startGamepad, with a simulated pad", () => {
  afterEach(() => vi.unstubAllGlobals());

  it("sends player intents when the player takes them, navigation otherwise", () => {
    let pad = { connected: true, buttons: Array(17).fill({ pressed: false, value: 0 }), axes: [0, 0] };
    vi.stubGlobal("navigator", { getGamepads: () => [pad] });
    const frames: FrameRequestCallback[] = [];
    vi.stubGlobal("requestAnimationFrame", (cb: FrameRequestCallback) => frames.push(cb));
    vi.stubGlobal("cancelAnimationFrame", () => {});
    const player = vi.fn(() => true);
    const nav = vi.fn();
    const stop = startGamepad({ player, nav });

    const press = (b: number) => {
      const buttons = Array(17).fill({ pressed: false, value: 0 });
      buttons[b] = { pressed: true, value: 1 };
      pad = { ...pad, buttons };
    };
    press(BUTTON.A);
    frames.shift()?.(16);
    // A says it is A, and the D-pad that it is the D-pad: paused, they are the pause screen's (ADR-0043).
    expect(player).toHaveBeenCalledWith({ kind: "toggle_pause" }, "a");
    expect(document.documentElement.dataset.input).toBe("pad");
    press(BUTTON.RIGHT);
    frames.shift()?.(24);
    expect(player).toHaveBeenCalledWith({ kind: "seek", seconds: 10 }, "dpad");
    press(BUTTON.RT);
    frames.shift()?.(28);
    expect(player).toHaveBeenCalledWith({ kind: "seek", seconds: 30 }, undefined);

    player.mockReturnValue(false); // the player is not on screen
    press(BUTTON.RB);
    frames.shift()?.(32);
    expect(nav).toHaveBeenCalledWith({ kind: "tab", next: true });
    stop();
    expect(document.documentElement.dataset.input).toBeUndefined();
  });

  it("Menu opens Settings on release, and held, the system menu instead (Appendix F, I64)", () => {
    let pad = { connected: true, buttons: Array(17).fill({ pressed: false, value: 0 }), axes: [0, 0] };
    vi.stubGlobal("navigator", { getGamepads: () => [pad] });
    const frames: FrameRequestCallback[] = [];
    vi.stubGlobal("requestAnimationFrame", (cb: FrameRequestCallback) => frames.push(cb));
    vi.stubGlobal("cancelAnimationFrame", () => {});
    const nav = vi.fn();
    const stop = startGamepad({ player: () => false, nav });
    const menu = (down: boolean) => {
      const buttons = Array(17).fill({ pressed: false, value: 0 });
      if (down) buttons[BUTTON.MENU] = { pressed: true, value: 1 };
      pad = { ...pad, buttons };
    };
    menu(true);
    frames.shift()?.(16);
    expect(nav).not.toHaveBeenCalled();
    menu(false);
    frames.shift()?.(116);
    expect(nav).toHaveBeenCalledWith({ kind: "settings" });

    nav.mockClear();
    menu(true);
    frames.shift()?.(1000);
    frames.shift()?.(1000 + HOLD_MS);
    expect(nav).toHaveBeenCalledWith({ kind: "system" });
    menu(false);
    frames.shift()?.(2000);
    expect(nav).toHaveBeenCalledTimes(1);
    stop();
  });

  it("a claimed stick is given as it is held and moves nothing else; the other keeps what it does (Phase 26)", () => {
    const pad = { connected: true, buttons: Array(17).fill({ pressed: false, value: 0 }), axes: [0, 1, 0, 0] };
    vi.stubGlobal("navigator", { getGamepads: () => [pad] });
    const frames: FrameRequestCallback[] = [];
    vi.stubGlobal("requestAnimationFrame", (cb: FrameRequestCallback) => frames.push(cb));
    vi.stubGlobal("cancelAnimationFrame", () => {});
    const nav = vi.fn();
    const tilt = vi.fn();
    const stop = startGamepad({ player: () => false, nav, tilt });
    const held = vi.fn(() => ({ left: true, right: false }));
    const release = claimSticks(held);
    frames.shift()?.(100);
    frames.shift()?.(116);
    expect(held).toHaveBeenLastCalledWith({ left: { x: 0, y: 1 }, right: { x: 0, y: 0 } }, 16);
    expect(nav).not.toHaveBeenCalled();
    expect(document.documentElement.dataset.input).toBe("pad");
    // Asked at rest too, so that what it moves can come to rest.
    pad.axes = [0, 0.1, 0, 0];
    frames.shift()?.(132);
    expect(held).toHaveBeenLastCalledWith({ left: { x: 0, y: 0 }, right: { x: 0, y: 0 } }, 16);
    // Not taken, it is a direction again.
    held.mockReturnValue({ left: false, right: false });
    pad.axes = [0, 1, 0, 0];
    frames.shift()?.(148);
    expect(nav).toHaveBeenCalledWith({ kind: "move", direction: "down" });
    pad.axes = [0, 0, 0, 0];
    frames.shift()?.(164);
    release();
    const asked = held.mock.calls.length;
    pad.axes = [0, 1, 0, 0];
    frames.shift()?.(180);
    expect(held).toHaveBeenCalledTimes(asked);
    expect(nav).toHaveBeenCalledTimes(2);
    stop();
  });

  it("a stick pushed a little moves a little, and one resting not at all", () => {
    expect(pushed(0.15, 0.1)).toEqual({ x: 0, y: 0 });
    expect(pushed(0, -1)).toEqual({ x: 0, y: -1 });
    expect(pushed(0.6, 0).x).toBeCloseTo(0.25);
    // Both ways at once is no faster than one.
    const corner = pushed(1, 1);
    expect(Math.hypot(corner.x, corner.y)).toBeCloseTo(1);
  });

  it("View goes to the player's full screen while it plays, the window's otherwise, never both", () => {
    let pad = { connected: true, buttons: Array(17).fill({ pressed: false, value: 0 }), axes: [0, 0] };
    vi.stubGlobal("navigator", { getGamepads: () => [pad] });
    const frames: FrameRequestCallback[] = [];
    vi.stubGlobal("requestAnimationFrame", (cb: FrameRequestCallback) => frames.push(cb));
    vi.stubGlobal("cancelAnimationFrame", () => {});
    const player = vi.fn(() => true);
    const view = vi.fn();
    const stop = startGamepad({ player, nav: vi.fn(), view });
    const tap = (at: number) => {
      const buttons = Array(17).fill({ pressed: false, value: 0 });
      buttons[BUTTON.VIEW] = { pressed: true, value: 1 };
      pad = { ...pad, buttons };
      frames.shift()?.(at);
      pad = { ...pad, buttons: Array(17).fill({ pressed: false, value: 0 }) };
      frames.shift()?.(at + 16);
    };
    tap(16);
    expect(player).toHaveBeenCalledWith({ kind: "fullscreen" }, undefined);
    expect(view).not.toHaveBeenCalled();

    player.mockReturnValue(false); // the player is not on screen
    tap(64);
    expect(view).toHaveBeenCalledTimes(1);
    stop();
  });

  it("reports pick-up once, A down and up for the press, View, and a resting tilt", () => {
    let pad = { connected: true, buttons: Array(17).fill({ pressed: false, value: 0 }), axes: [0, 0] };
    vi.stubGlobal("navigator", { getGamepads: () => [pad] });
    const frames: FrameRequestCallback[] = [];
    vi.stubGlobal("requestAnimationFrame", (cb: FrameRequestCallback) => frames.push(cb));
    vi.stubGlobal("cancelAnimationFrame", () => {});
    const h = { player: vi.fn(() => false), nav: vi.fn(), tilt: vi.fn(), press: vi.fn(), view: vi.fn(), pickup: vi.fn() };
    const stop = startGamepad(h);
    const set = (down: number[], axes = [0, 0]) => {
      const buttons = Array(17).fill({ pressed: false, value: 0 });
      down.forEach((b) => (buttons[b] = { pressed: true, value: 1 }));
      pad = { ...pad, buttons, axes };
      frames.shift()?.(performance.now());
    };
    set([BUTTON.A]);
    set([BUTTON.A]);
    set([]);
    expect(h.press.mock.calls).toEqual([[true], [false]]);
    set([BUTTON.VIEW]);
    expect(h.view).toHaveBeenCalledTimes(1);
    set([], [0.3, 0]);
    expect(h.tilt).toHaveBeenLastCalledWith(0, expect.any(Number));
    expect(h.tilt.mock.lastCall?.[1]).toBeGreaterThan(0);
    set([], [0, 0]);
    expect(h.tilt).toHaveBeenLastCalledWith(0, 0);
    expect(h.pickup).toHaveBeenCalledTimes(1);
    stop();
  });

  it("the keys B and X are sent on as do not end TV mode, as a real one does (Phase 25)", () => {
    const pad = { connected: true, buttons: Array(17).fill({ pressed: true, value: 1 }), axes: [0, 0] };
    vi.stubGlobal("navigator", { getGamepads: () => [pad] });
    const frames: FrameRequestCallback[] = [];
    vi.stubGlobal("requestAnimationFrame", (cb: FrameRequestCallback) => frames.push(cb));
    vi.stubGlobal("cancelAnimationFrame", () => {});
    const stop = startGamepad({ player: () => true, nav: vi.fn() });
    frames.shift()?.(16);
    expect(document.documentElement.dataset.input).toBe("pad");
    window.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", cancelable: true }));
    expect(document.documentElement.dataset.input).toBe("pad");
    // A person's key: the browser says so, which a script's event cannot.
    const real = new KeyboardEvent("keydown", { key: "Escape" });
    const add = vi.spyOn(window, "addEventListener");
    stop();
    const again = startGamepad({ player: () => true, nav: vi.fn() });
    frames.pop()?.(32);
    const heard = add.mock.calls.find(([name]) => name === "keydown")?.[1] as (e: unknown) => void;
    heard({ ...real, isTrusted: true });
    expect(document.documentElement.dataset.input).toBeUndefined();
    add.mockRestore();
    again();
  });

  it("X is the menu key and then the menu event, unless the key was taken (Phase 25)", () => {
    const el = document.body.appendChild(document.createElement("button"));
    const heard: string[] = [];
    let takes = false;
    el.addEventListener("keydown", (e) => {
      heard.push(e.key);
      if (takes) e.preventDefault();
    });
    document.body.addEventListener("contextmenu", () => heard.push("menu"), { once: true });
    pressMenuKey(el);
    takes = true;
    pressMenuKey(el);
    expect(heard).toEqual(["ContextMenu", "menu", "ContextMenu"]);
    pressMenuKey(null);
    el.remove();
  });
});

describe("nearest, wide targets (Phase 9)", () => {
  it("goes up from a small option to the wide button it sits under, not past it", () => {
    // Play spans 100-400; "German" sits under its right end; a masthead link is far above
    // but centred over the option.
    const option = { x: 380, y: 300, width: 60, height: 20 };
    const play = { x: 100, y: 230, width: 300, height: 50 };
    const masthead = { x: 390, y: 20, width: 60, height: 20 };
    expect(nearest(option, [masthead, play], "up")).toBe(1);
  });

  it("among options under a wide button, goes down to the nearest one", () => {
    const play = { x: 100, y: 230, width: 300, height: 50 };
    const options = [80, 160, 240].map((x) => ({ x, y: 300, width: 60, height: 20 }));
    expect(nearest(play, options, "down")).toBe(2);
  });
});


describe("nearestInRegion (Phase 14)", () => {
  it("climbs the page to a button off screen above before it leaves for the masthead", () => {
    // A field near the top of the view; the masthead just above it; the page's previous
    // button scrolled 1,300 px up. Plain nearest takes the masthead.
    const field = { x: 64, y: 249, width: 640, height: 40 };
    const masthead = { x: 680, y: 49, width: 40, height: 20 };
    const offScreen = { x: 64, y: -1293, width: 120, height: 32 };
    expect(nearest(field, [masthead, offScreen], "up")).toBe(0);
    expect(nearestInRegion(field, [masthead, offScreen], [false, true], "up")).toBe(1);
  });

  it("leaves the region when nothing more lies that way in it", () => {
    const top = { x: 64, y: 120, width: 640, height: 40 };
    const masthead = { x: 680, y: 49, width: 40, height: 20 };
    const below = { x: 64, y: 300, width: 640, height: 40 };
    expect(nearestInRegion(top, [masthead, below], [false, true], "up")).toBe(0);
    expect(nearestInRegion(top, [masthead, below], [false, true], "down")).toBe(1);
  });
});

describe("nearest, the beam (Phase 14)", () => {
  it("moves along the row to a far target rather than to a nearer one off it", () => {
    // Back, Skip and Continue on one row; a wide button above-right of Back, closer.
    const back = { x: 449, y: 932, width: 104, height: 48 };
    const more = { x: 449, y: 790, width: 328, height: 50 };
    const skip = { x: 1210, y: 932, width: 72, height: 48 };
    const next = { x: 1307, y: 932, width: 142, height: 48 };
    expect(nearest(back, [more, skip, next], "right")).toBe(1);
    // With nothing on the row, the general rule still finds the button off it.
    expect(nearest(back, [more], "right")).toBe(0);
  });
});

/**
 * jsdom lays nothing out, so each element is placed by hand: its box, and for a scroller its
 * sizes and a scroll offset that moves what is inside it.
 */
function place(el: Element, x: number, y: number, width: number, height: number): void {
  (el as HTMLElement).getBoundingClientRect = () =>
    ({ x, y, width, height, left: x, top: y, right: x + width, bottom: y + height, toJSON: () => ({}) }) as DOMRect;
}
function scroller(el: HTMLElement, axis: "x" | "y", onScroll: (offset: number) => void): void {
  let offset = 0;
  const [pos, size, view] = axis === "x"
    ? ["scrollLeft", "scrollWidth", "clientWidth"]
    : ["scrollTop", "scrollHeight", "clientHeight"];
  if (axis === "x") el.style.overflowX = "auto";
  else el.style.overflowY = "auto";
  Object.defineProperty(el, size, { value: 4000 });
  Object.defineProperty(el, view, { value: 600 });
  Object.defineProperty(el, pos, {
    get: () => offset,
    set: (v: number) => {
      offset = Math.max(0, Math.min(3400, v));
      onScroll(offset);
    },
  });
}
const byId = (id: string) => document.getElementById(id) as HTMLElement;

describe("focus and the right stick, on a page (Phase 16)", () => {
  afterEach(() => {
    document.body.innerHTML = "";
  });
  // jsdom has no scrollIntoView; moveFocus asks for it after every move.
  Element.prototype.scrollIntoView = () => {};

  it("a card clipped by its rail is not on screen, though it is inside the window", () => {
    document.body.innerHTML =
      '<main><div id="rail"><button id="seen">a</button><button id="clipped">b</button>' +
      '<button id="away">c</button></div></main>';
    byId("rail").style.overflowX = "auto";
    place(byId("rail"), 300, 100, 600, 200);
    place(byId("seen"), 320, 120, 200, 150);
    place(byId("clipped"), 100, 120, 150, 150); // in the window, left of the rail
    place(byId("away"), 1100, 120, 200, 150); // past the window's edge
    expect(onScreen(byId("seen"))).toBe(true);
    expect(onScreen(byId("clipped"))).toBe(false);
    expect(onScreen(byId("away"))).toBe(false);
  });

  it("a page can name where a direction goes, when that element can take focus", () => {
    // Down from the title page's wide Play is the first round button, not the one under its middle.
    document.body.innerHTML =
      '<main><button id="play" data-pad-down="first">Play</button>' +
      '<button id="first">Download</button><button id="middle">Watched</button></main>';
    place(byId("play"), 0, 0, 560, 64);
    place(byId("first"), 0, 100, 96, 90);
    place(byId("middle"), 240, 100, 96, 90);
    byId("play").focus();
    expect(moveFocus("down")).toBe(true);
    expect(document.activeElement?.id).toBe("first");
    // Not on screen: the nearest box, as ever.
    byId("play").focus();
    place(byId("first"), 0, 0, 0, 0);
    moveFocus("down");
    expect(document.activeElement?.id).toBe("middle");
  });

  it("with nothing focused, the first press goes into the page, and Up into the masthead (Phase 25)", () => {
    document.body.innerHTML =
      '<header><button id="brand">sin·e·phile</button></header><main><button id="above">scrolled past</button>' +
      '<button id="shown">a film</button></main>';
    place(document.querySelector("main")!, 0, 60, 800, 600);
    document.querySelector("main")!.style.overflowY = "auto";
    place(byId("brand"), 0, 0, 100, 40);
    place(byId("above"), 0, -300, 100, 40);
    place(byId("shown"), 0, 100, 100, 40);
    for (const [direction, id] of [["down", "shown"], ["right", "shown"], ["up", "brand"]] as const) {
      (document.activeElement as HTMLElement).blur();
      expect(moveFocus(direction)).toBe(true);
      expect(document.activeElement?.id).toBe(id);
    }
  });

  it("something that walks itself is entered at the place it gives, not at its nearest (Phase 25)", () => {
    document.body.innerHTML =
      '<main><button id="days">Now</button><div data-pad-own><button id="name" tabindex="-1">a channel</button>' +
      '<button id="on" tabindex="0">what is on</button></div></main>';
    place(byId("days"), 0, 0, 100, 30);
    place(byId("name"), 0, 60, 200, 60);
    place(byId("on"), 400, 60, 200, 60);
    byId("days").focus();
    moveFocus("down");
    expect(document.activeElement?.id).toBe("on");
    // From inside it, the nearest is the nearest.
    moveFocus("left");
    expect(document.activeElement?.id).toBe("name");
  });

  it("what is inert is passed over: a press towards it would do nothing (Phase 26)", () => {
    document.body.innerHTML =
      '<main><button id="tab">For you</button><div inert><button id="cover">a cover, for show</button></div>' +
      '<button id="go">Go on reading</button></main>';
    place(byId("tab"), 0, 0, 100, 40);
    place(byId("cover"), 0, 100, 200, 300);
    place(byId("go"), 240, 380, 200, 40);
    byId("go").focus();
    expect(moveFocus("up")).toBe(true);
    expect(document.activeElement?.id).toBe("tab");
  });

  it("a dialog holds the D-pad: Down at its foot stays in it, where a plain group lets go", () => {
    for (const role of ["dialog", "group"]) {
      document.body.innerHTML =
        `<main><div role="${role}"><button id="first">a</button><button id="last">b</button></div>` +
        '<button id="bar">bar</button></main>';
      place(byId("first"), 100, 100, 200, 40);
      place(byId("last"), 100, 200, 200, 40);
      place(byId("bar"), 100, 400, 600, 40);
      byId("last").focus();
      const moved = moveFocus("down");
      if (role === "dialog") {
        expect(moved).toBe(false);
        expect(document.activeElement?.id).toBe("last");
        expect(moveFocus("up")).toBe(true);
        expect(document.activeElement?.id).toBe("first");
      } else {
        expect(document.activeElement?.id).toBe("bar");
      }
    }
  });

  it("a dialog's own heading is part of it, and Up reaches what is in it", () => {
    document.body.innerHTML =
      '<main><div role="dialog"><header><button id="close">Close</button></header><button id="copy">Copy</button></div></main>';
    place(byId("close"), 300, 100, 60, 30);
    place(byId("copy"), 280, 200, 80, 40);
    byId("copy").focus();
    expect(moveFocus("up")).toBe(true);
    expect(document.activeElement?.id).toBe("close");
  });

  it("a card unmounted under focus gives focus back to a card in view, only within the grace", () => {
    document.body.innerHTML =
      '<main><div id="rail"><button id="gone">a</button><button id="near">b</button>' +
      '<button id="further">d</button><button id="clipped">c</button></div></main>';
    const rail = byId("rail");
    place(rail, 300, 100, 600, 200);
    place(byId("gone"), 320, 120, 200, 150);
    place(byId("near"), 600, 120, 150, 150);
    place(byId("further"), 760, 120, 130, 150); // in view: somewhere focus could go
    place(byId("clipped"), 130, 120, 150, 150); // nearer to where focus was, but cut off
    scroller(rail, "x", () => {});
    byId("gone").focus();
    expect(scrollByStick(1, 0, 16)).toBe(true);
    expect(rail.scrollLeft).toBeGreaterThan(0);
    byId("gone").remove(); // the rail drops the card a frame later
    expect(document.activeElement).toBe(document.body);
    rescueFocus(performance.now());
    expect(document.activeElement?.id).toBe("near");

    // Long after the stick last moved anything, a lost focus is left where it fell.
    byId("near").remove();
    rescueFocus(performance.now() + FOLLOW_GRACE_MS + 1);
    expect(document.activeElement).toBe(document.body);
  });

  it("with the pad driving, a button that disables itself under focus hands it to its neighbour", () => {
    document.body.innerHTML =
      '<main><input id="path"><button id="add">Add</button><button id="far">Continue</button></main>';
    place(byId("path"), 100, 100, 300, 40);
    place(byId("add"), 420, 100, 80, 40);
    place(byId("far"), 100, 600, 200, 40);
    document.documentElement.dataset.input = "pad";
    try {
      byId("add").focus();
      noteFocus();
      // Pressed, its field cleared: it disables itself and the browser drops its focus.
      byId("add").blur();
      (byId("add") as HTMLButtonElement).disabled = true;
      expect(document.activeElement).toBe(document.body);
      rescueFocus(performance.now() + FOLLOW_GRACE_MS * 10); // long after any scrolling
      expect(document.activeElement?.id).toBe("path");

      // While a film plays the player owns the buttons, and nothing is moved.
      document.documentElement.dataset.playing = "";
      noteFocus();
      byId("path").blur();
      rescueFocus(performance.now() + FOLLOW_GRACE_MS * 10);
      expect(document.activeElement).toBe(document.body);
    } finally {
      delete document.documentElement.dataset.input;
      delete document.documentElement.dataset.playing;
    }
  });

  it("while a film plays, a focus lost inside the open panel is put back within it", () => {
    document.body.innerHTML =
      '<main><button id="bar">Play</button></main>' +
      '<div role="dialog" aria-label="Player menu"><div id="found"><button id="offer">English</button></div>' +
      '<button id="later">Subtitles later</button></div>';
    place(byId("bar"), 100, 900, 100, 40);
    place(byId("offer"), 600, 500, 300, 40);
    place(byId("later"), 600, 300, 300, 40); // jsdom's window is 1024 wide
    document.documentElement.dataset.input = "pad";
    document.documentElement.dataset.playing = "";
    try {
      byId("offer").focus();
      noteFocus();
      byId("found").remove(); // choosing a found subtitle closes the list it was in
      expect(document.activeElement).toBe(document.body);
      rescueFocus(performance.now());
      expect(document.activeElement?.id).toBe("later");
    } finally {
      delete document.documentElement.dataset.input;
      delete document.documentElement.dataset.playing;
    }
  });

  it("a screen that goes takes focus with it: the next screen decides where focus starts", () => {
    document.body.innerHTML = '<main><div id="film"><button id="see">See downloads</button></div></main>';
    place(byId("see"), 100, 800, 200, 40);
    document.documentElement.dataset.input = "pad";
    try {
      byId("see").focus();
      noteFocus();
      // A opened the Downloads page: the film page is gone, and a select sits where the button was.
      byId("film").remove();
      document.querySelector("main")!.innerHTML =
        '<div id="downloads"><button id="pause">Pause</button><select id="at-once"></select></div>';
      place(byId("pause"), 100, 200, 100, 40);
      place(byId("at-once"), 100, 800, 200, 40);
      rescueFocus(performance.now());
      expect(document.activeElement).toBe(document.body);
    } finally {
      delete document.documentElement.dataset.input;
    }
  });

  it("leaving the player leaves focus for the page it returns to, however long that page takes", () => {
    // As App lays it out: the player sits beside the page under #root, not inside main.
    document.body.innerHTML = '<div id="root"><div id="player"><button id="pause">Pause</button></div></div>';
    place(byId("pause"), 100, 700, 40, 40);
    document.documentElement.dataset.input = "pad";
    try {
      byId("pause").focus();
      noteFocus();
      byId("player").remove();
      // The film's page is back; its Play is disabled until its sources answer.
      byId("root").innerHTML =
        '<div><main><input id="stars" type="range"><button id="play" disabled>Play</button></main></div>';
      place(byId("stars"), 100, 300, 200, 30);
      place(byId("play"), 100, 400, 600, 60);
      rescueFocus(performance.now());
      expect(document.activeElement).toBe(document.body);
    } finally {
      delete document.documentElement.dataset.input;
    }
  });

  it("scrolling a dialog keeps focus inside it, though the bar beneath is nearer", () => {
    document.body.innerHTML =
      '<header><button id="bar">bar</button></header>' +
      '<div role="dialog" id="panel"><button id="top">a</button><button id="low">b</button></div>';
    const panel = byId("panel");
    place(panel, 100, 50, 600, 600);
    place(byId("bar"), 100, 0, 600, 40);
    place(byId("top"), 120, 60, 200, 40);
    place(byId("low"), 120, 500, 200, 40);
    // Scrolling the panel carries its first control up out of the window.
    scroller(panel, "y", (offset) => place(byId("top"), 120, 60 - offset * 10, 200, 40));
    byId("top").focus();
    expect(scrollByStick(0, 1, 16)).toBe(true);
    expect(document.activeElement?.id).toBe("low");
  });
});

describe("a slider by pad (Phase 16, ADR-0041)", () => {
  afterEach(() => {
    document.body.innerHTML = "";
  });

  it("Left and Right step a focused slider and say so; Up and Down are left to move focus", () => {
    document.body.innerHTML = '<input id="size" type="range" min="30" max="80" step="2" value="46">';
    const size = byId("size") as HTMLInputElement;
    const seen: string[] = [];
    size.addEventListener("input", () => seen.push(size.value));
    size.focus();
    expect(adjustValue("right")).toBe("changed");
    expect(adjustValue("right")).toBe("changed");
    expect(adjustValue("left")).toBe("changed");
    expect(seen).toEqual(["48", "50", "48"]);
    expect(adjustValue("up")).toBeNull();
    expect(adjustValue("down")).toBeNull();
  });

  it("at either end the slider holds focus and changes nothing", () => {
    document.body.innerHTML = '<input id="h" type="range" min="0" max="10" value="10">';
    const h = byId("h") as HTMLInputElement;
    const changed = vi.fn();
    h.addEventListener("input", changed);
    h.focus();
    expect(adjustValue("right")).toBe("end");
    expect(changed).not.toHaveBeenCalled();
    expect(h.value).toBe("10");
  });

  it("anything that is not a slider is left to moveFocus", () => {
    document.body.innerHTML = '<button id="b">a</button><input id="t" type="text">';
    byId("b").focus();
    expect(adjustValue("right")).toBeNull();
    byId("t").focus();
    expect(adjustValue("left")).toBeNull();
  });
});

describe("a held line by pad (Phase 20, the lists)", () => {
  afterEach(() => {
    document.body.innerHTML = "";
  });

  it("inside a held line Up and Down are sent to it as Alt+Up and Alt+Down; Left and Right go nowhere", () => {
    document.body.innerHTML = '<ol><li data-held><button id="t">Sunrise</button></li><li><button id="u">Tabu</button></li></ol>';
    const title = byId("t") as HTMLButtonElement;
    const keys: string[] = [];
    title.addEventListener("keydown", (e) => keys.push(`${e.altKey ? "Alt+" : ""}${e.key}`));
    title.focus();
    expect(moveHeld("down")).toBe(true);
    expect(moveHeld("up")).toBe(true);
    expect(moveHeld("left")).toBe(true);
    expect(keys).toEqual(["Alt+ArrowDown", "Alt+ArrowUp"]);
    expect(document.activeElement).toBe(title);
  });

  it("with no line held, the D-pad is left to move focus", () => {
    document.body.innerHTML = '<ol><li><button id="t">Sunrise</button></li></ol>';
    (byId("t") as HTMLButtonElement).focus();
    expect(moveHeld("down")).toBe(false);
  });
});
