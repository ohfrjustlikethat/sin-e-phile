import { describe, expect, it } from "vitest";
import { chapterTarget, clock, glide, keyIntent, nextSpeed, SHORTCUTS } from "./intents";

const key = (k: string, mods: Partial<{ shiftKey: boolean; ctrlKey: boolean }> = {}) =>
  keyIntent({ key: k, shiftKey: false, ctrlKey: false, altKey: false, metaKey: false, ...mods });

describe("player keys (SPEC.md Phase 8)", () => {
  it("maps every key the spec names", () => {
    expect(key(" ")).toEqual({ kind: "toggle_pause" });
    expect(key("k")).toEqual({ kind: "toggle_pause" });
    expect(key("j")).toEqual({ kind: "seek", seconds: -10 });
    expect(key("l")).toEqual({ kind: "seek", seconds: 10 });
    expect(key("ArrowRight")).toEqual({ kind: "seek", seconds: 5 });
    expect(key("ArrowRight", { shiftKey: true })).toEqual({ kind: "seek", seconds: 60 });
    expect(key("f")).toEqual({ kind: "fullscreen" });
    expect(key("m")).toEqual({ kind: "mute" });
    expect(key(",")).toEqual({ kind: "frame", forward: false });
    expect(key(".")).toEqual({ kind: "frame", forward: true });
    expect(key("[")).toEqual({ kind: "speed", faster: false });
    expect(key("]")).toEqual({ kind: "speed", faster: true });
  });

  it("S saves the frame with its subtitles, Shift+S without (Appendix F, I16)", () => {
    expect(key("s")).toEqual({ kind: "screenshot", subtitles: true });
    expect(key("S", { shiftKey: true })).toEqual({ kind: "screenshot", subtitles: false });
  });

  it("G and H nudge the subtitles a tenth of a second (Phase 10)", () => {
    expect(key("g")).toEqual({ kind: "subtitle_delay", ms: -100 });
    expect(key("H")).toEqual({ kind: "subtitle_delay", ms: 100 });
  });

  it("leaves keys it does not own, and every chord, to the rest of the app", () => {
    expect(key("/")).toBeNull();
    expect(key("f", { ctrlKey: true })).toBeNull();
  });

  it("steps speed within its range", () => {
    expect(nextSpeed(1, true)).toBe(1.25);
    expect(nextSpeed(2, true)).toBe(2);
    expect(nextSpeed(0.5, false)).toBe(0.5);
    expect(nextSpeed(1.1, false)).toBe(0.75);
  });

  it("formats time the way a viewer reads it", () => {
    expect(clock(7)).toBe("0:07");
    expect(clock(723)).toBe("12:03");
    expect(clock(3729)).toBe("1:02:09");
    expect(clock(null)).toBe("0:00");
  });
});

describe("the shortcuts list (Phase 11 E4)", () => {
  it("says what each key really does", () => {
    for (const row of SHORTCUTS.filter((r) => r.keys !== "")) {
      expect(keyIntent(row.sample), row.keys).toEqual(row.intent);
    }
  });

  it("names a pad button for everything the keyboard can do, or the player menu", () => {
    // ADR-0041: what the keyboard reaches, the pad reaches; the rest goes through Menu.
    expect(SHORTCUTS.some((r) => r.pad === "Menu")).toBe(true);
  });
});


describe("the bar moves smoothly between reports (Phase 16)", () => {
  const r = { position: 100, at: 1_000, speed: 1, playing: true, duration: 7_200 };
  it("runs on at the playback speed from the last report", () => {
    expect(glide(r, 1_250)).toBeCloseTo(100.25);
    expect(glide({ ...r, speed: 2 }, 1_100)).toBeCloseTo(100.2);
  });
  it("never more than half a second ahead, never past the end, and not at all when paused", () => {
    expect(glide(r, 9_000)).toBeCloseTo(100.5);
    expect(glide({ ...r, position: 7_199.9 }, 1_400)).toBe(7_200);
    expect(glide({ ...r, playing: false }, 2_000)).toBe(100);
    expect(glide(r, 900)).toBe(100);
  });
});

describe("the bumpers move by chapter in a film (Phase 16)", () => {
  const chapters = [{ time: 0 }, { time: 600 }, { time: 1500 }, { time: null }];

  it("forward goes to the next chapter's start, and nowhere after the last", () => {
    expect(chapterTarget(chapters, 20, true)).toBe(600);
    expect(chapterTarget(chapters, 600, true)).toBe(1500);
    expect(chapterTarget(chapters, 1600, true)).toBeNull();
  });

  it("back restarts this chapter, or goes to the one before when it has only just begun", () => {
    expect(chapterTarget(chapters, 700, false)).toBe(600);
    expect(chapterTarget(chapters, 602, false)).toBe(0);
    // At the very start there is nothing earlier.
    expect(chapterTarget(chapters, 1, false)).toBeNull();
  });

  it("a film without chapters has nowhere to go", () => {
    expect(chapterTarget([], 300, true)).toBeNull();
    expect(chapterTarget([], 300, false)).toBeNull();
  });
});
