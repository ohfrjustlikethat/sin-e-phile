import { describe, expect, it } from "vitest";
import { bar, behind, LIVE_SHORTCUTS, liveKey, livePad, toSeek } from "./acts";

describe("a channel's keys and buttons (Phase 25)", () => {
  it("each key in the list that ? shows does what the list says", () => {
    for (const row of LIVE_SHORTCUTS.filter((r) => r.keys !== "")) expect(liveKey(row.sample), row.keys).toEqual(row.act);
  });

  it("the D-pad's up and down change channel, where a film's change the volume", () => {
    expect(livePad({ kind: "volume", delta: 5 }, "dpad")).toEqual({ kind: "channel", up: true });
    expect(livePad({ kind: "volume", delta: -5 }, "dpad")).toEqual({ kind: "channel", up: false });
    // The wheel and the keyboard's arrows are still the volume.
    expect(livePad({ kind: "volume", delta: 5 })).toEqual({ kind: "player", intent: { kind: "volume", delta: 5 } });
  });

  it("the bumpers change channel, Y is the list, X records, Menu is the rest", () => {
    expect(livePad({ kind: "episode", next: true })).toEqual({ kind: "channel", up: true });
    expect(livePad({ kind: "subtitles_menu" })).toEqual({ kind: "list" });
    expect(livePad({ kind: "audio_menu" })).toEqual({ kind: "record" });
    expect(livePad({ kind: "player_menu" })).toEqual({ kind: "panel" });
  });

  it("what only a file has does nothing: speed, single frames, skipping, subtitle timing", () => {
    for (const k of ["[", "]", ",", ".", "g", "h", "t"]) {
      expect(liveKey({ key: k, shiftKey: false, ctrlKey: false, altKey: false, metaKey: false }), k).toBeNull();
    }
  });
});

describe("where the picture is in its programme (Phase 25)", () => {
  // The player holds 100 to 700 of its own seconds, and is at 580: two minutes behind the present, which is 10,000.
  const s = { from: 100, to: 700, at: 580 };

  it("is the programme's bar, with what is kept in it", () => {
    expect(bar(s, 10_000, { start: 8_200, stop: 11_800 })).toEqual({
      from: 8_200,
      until: 11_800,
      at: 9_880,
      kept: [9_400, 10_000],
      live: false,
    });
  });

  it("with no guide it is what is kept, half an hour at least", () => {
    expect(bar(s, 10_000, null)).toMatchObject({ from: 8_200, until: 10_000 });
    expect(bar({ from: 0, to: 7_200, at: 7_190 }, 10_000, null)).toMatchObject({ from: 2_800, live: true });
  });

  it("a moment on the bar is the player's second, within what is kept", () => {
    expect(toSeek(s, 10_000, 9_700)).toBe(400);
    // Before what is kept: its beginning. At the present, or past it: live.
    expect(toSeek(s, 10_000, 5_000)).toBe(100);
    expect(toSeek(s, 10_000, 9_999)).toBeNull();
    expect(toSeek(s, 10_000, 11_000)).toBeNull();
  });

  it("says how far behind", () => {
    expect(behind(35)).toBe("35 s behind");
    expect(behind(125)).toBe("2 min behind");
    expect(behind(3_930)).toBe("1 h 05 behind");
  });
});
