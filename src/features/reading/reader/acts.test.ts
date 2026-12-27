import { describe, expect, it } from "vitest";
import { BUTTON } from "@/lib/gamepad";
import { readerKey, readerMove, readerPad, READER_SHORTCUTS, shown, timeLeft } from "./acts";

const press = (key: string, more = {}) => readerKey({ key, shiftKey: false, ctrlKey: false, altKey: false, metaKey: false, ...more });
const nothing = { mode: null, right_to_left: null, fit: null, alone: null };

describe("what a reader is asked", () => {
  it("the list says what is so, on the keyboard and on the pad", () => {
    for (const row of READER_SHORTCUTS) {
      expect(readerKey(row.sample), row.keys).toEqual(row.act);
      if (row.button !== undefined) expect(readerPad(row.button), row.pad ?? "").toEqual(row.act);
    }
  });
  it("the pad does all of ADR-0044's scheme", () => {
    expect(readerPad(BUTTON.A)).toEqual({ kind: "step", on: true });
    expect(readerPad(BUTTON.LB)).toEqual({ kind: "page", on: false });
    expect(readerPad(BUTTON.LT)).toEqual({ kind: "part", on: false });
    expect(readerPad(BUTTON.B)).toEqual({ kind: "back" });
    expect(readerPad(BUTTON.MENU)).toEqual({ kind: "options" });
    expect(["left", "right", "up", "down"].map(readerMove)).toEqual([
      { kind: "side", right: false },
      { kind: "side", right: true },
      { kind: "step", on: false },
      { kind: "step", on: true },
    ]);
  });
  it("leaves the system's and the app's own keys alone", () => {
    expect(press("t", { ctrlKey: true })).toBeNull();
    expect(press("ArrowLeft", { altKey: true })).toBeNull();
    expect(press("+", { ctrlKey: true })).toEqual({ kind: "zoom", by: 1 });
    expect(press("5")).toBeNull();
    expect(press("Tab")).toBeNull();
  });
});

describe("how a book is shown", () => {
  const manga = { strip: false, right_to_left: true };
  it("as it suggests, until somebody chooses", () => {
    expect(shown(manga, nothing, true)).toEqual({ mode: "double", rightToLeft: true, fit: "page", alone: true });
    expect(shown(manga, nothing, false).mode).toBe("single");
    expect(shown({ strip: true, right_to_left: false }, nothing, true).mode).toBe("strip");
  });
  it("as somebody chose, and what is not a way to show one is no choice", () => {
    const look = { mode: "panels", right_to_left: false, fit: "width", alone: false };
    expect(shown(manga, look, true)).toEqual({ mode: "panels", rightToLeft: false, fit: "width", alone: false });
    expect(shown(manga, { ...look, mode: "sideways", fit: "big" }, false)).toMatchObject({ mode: "single", fit: "page" });
  });
  it("says how long is left, and nothing of the last lines", () => {
    expect(timeLeft(300)).toBeNull();
    expect(timeLeft(11_500)).toBe("about 10 min left");
    expect(timeLeft(1_150 * 95)).toBe("about 1 h 35 min left");
  });
});
