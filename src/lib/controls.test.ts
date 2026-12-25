import { afterEach, describe, expect, it } from "vitest";
import {
  NO_CHANGES, assignKey, assignPad, assignable, changes, keysOf, padOf, remappedKey, useControls,
} from "./controls";
import { keyIntent } from "@/features/player/intents";
import { BUTTON, playerIntent } from "./gamepad";

const press = (key: string, shiftKey = false) => ({ key, shiftKey, ctrlKey: false, altKey: false, metaKey: false });

describe("remapping the player's keys and buttons (Appendix F, I62)", () => {
  afterEach(() => useControls.getState().set(NO_CHANGES));

  it("a key taken from another action swaps the two, so none is left without one", () => {
    const c = assignKey(NO_CHANGES, "mute", "f");
    expect(keysOf(c).mute).toBe("f");
    expect(keysOf(c).fullscreen).toBe("m");
    expect(assignKey(c, "mute", "m")).toEqual({ keys: {}, pad: {} });
  });

  it("the fixed keys cannot be given away", () => {
    for (const k of [" ", "Escape", "?", "ArrowLeft"]) expect(assignable(k)).toBe(false);
    expect(assignKey(NO_CHANGES, "mute", " ")).toBe(NO_CHANGES);
    expect(assignable("q")).toBe(true);
  });

  it("a moved key does what it was given; its old key does nothing; others are the player's own", () => {
    const c = assignKey(NO_CHANGES, "mute", "q");
    expect(remappedKey(c, press("Q"))).toEqual({ kind: "mute" });
    expect(remappedKey(c, press("m"))).toBeNull();
    expect(remappedKey(c, press(" "))).toBeUndefined();
    expect(remappedKey(c, press("x"))).toBeUndefined();
  });

  it("the player follows the keys, Shift still saving the frame without subtitles", () => {
    useControls.getState().set(assignKey(assignKey(NO_CHANGES, "mute", "q"), "screenshot", "x"));
    expect(keyIntent(press("q"))).toEqual({ kind: "mute" });
    expect(keyIntent(press("m"))).toBeNull();
    expect(keyIntent(press("X", true))).toEqual({ kind: "screenshot", subtitles: false });
    expect(keyIntent(press("x"))).toEqual({ kind: "screenshot", subtitles: true });
    expect(keyIntent(press(" "))).toEqual({ kind: "toggle_pause" });
  });

  it("buttons trade what they do; A, B, Menu and View stay", () => {
    const c = assignPad(NO_CHANGES, BUTTON.Y, "sound");
    expect(padOf(c)[BUTTON.Y]).toBe("sound");
    expect(padOf(c)[BUTTON.X]).toBe("subtitles");
    expect(assignPad(c, BUTTON.A, "sound")).toBe(c);
    useControls.getState().set(c);
    expect(playerIntent(BUTTON.Y)).toEqual({ kind: "audio_menu" });
    expect(playerIntent(BUTTON.X)).toEqual({ kind: "subtitles_menu" });
    expect(playerIntent(BUTTON.A)).toEqual({ kind: "toggle_pause" });
    expect(playerIntent(BUTTON.B)).toEqual({ kind: "back" });
  });

  it("says what was changed", () => {
    const c = assignPad(assignKey(NO_CHANGES, "mute", "q"), BUTTON.Y, "sound");
    expect(changes(c)).toEqual(["Mute: Q", "Y: Sound", "X: Subtitles"]);
  });
});
