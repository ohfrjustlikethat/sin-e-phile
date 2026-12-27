import { afterEach, describe, expect, it } from "vitest";
import { blockOf, blocks, charAt, counted, firstOn, fromTheRight, indexOf, rangeOf, startOf } from "./places";

// As `clean` writes a part: "Chapter One" is 11 characters, so the paragraph after it begins at 11.
const PART = `
<div data-c="0"><h2 data-c="0">Chapter  One</h2>
  <p data-c="11">The lamp was
     <em>lit</em>, and  the ferry late.</p>
  <img src="x" data-c="43" alt="">
  <p data-c="43">Nobody came.</p></div>`;

const page = () => {
  document.body.innerHTML = `<main>${PART}</main>`;
  return blocks(document.querySelector("main")!);
};
afterEach(() => (document.body.innerHTML = ""));

const said = (at: Range | HTMLElement | undefined) => (at instanceof Range ? at.toString() : at?.tagName);

describe("characters", () => {
  it("counts white space between words as one, and none at the start", () => {
    expect(counted("  a  b\n", true)).toEqual({ chars: 4, gap: true });
    expect(counted("  a", false).chars).toBe(2);
    expect(counted("a\u00a0\u00a0b", true).chars).toBe(4);
    expect(counted("灯台👻!", true).chars).toBe(4);
  });
  it("finds a character where it was counted", () => {
    const text = "  The   lamp 👻 was";
    for (const [n, c] of [[0, "T"], [3, " "], [4, "l"], [9, "👻"], [11, "w"]] as const) {
      const at = indexOf(text, true, n);
      expect(String.fromCodePoint(text.codePointAt(at)!)).toBe(c);
      expect(counted(text, true, at).chars).toBe(n);
    }
    expect(indexOf("ab", true, 9)).toBe(2);
  });
});

describe("a part of a book", () => {
  it("is what holds words, each once", () => {
    expect(page().map((el) => [el.tagName, startOf(el)])).toEqual([["H2", 0], ["P", 11], ["IMG", 43], ["P", 43]]);
  });
  it("a character's place and a place's character are the same", () => {
    const all = page();
    for (const [n, c] of [[0, "C"], [8, "O"], [11, "T"], [15, "l"], [24, "l"], [27, ","], [43, "N"], [54, "."]] as const) {
      const at = rangeOf(all, n);
      expect(said(at), `character ${n}`).toBe(c);
      const range = at as Range;
      expect(charAt(blockOf(all, n)!, range.startContainer as Text, range.startOffset)).toBe(n);
    }
    // Past the end is its last letter; nothing to read is nowhere.
    expect(said(rangeOf(all, 9999))).toBe(".");
    expect(rangeOf([], 3)).toBeUndefined();
  });
  it("finds the first character of a page by asking few", () => {
    const all = page();
    for (const from of [0, 5, 11, 12, 20, 24, 30, 43, 50]) {
      let asked = 0;
      const first = firstOn(all, (at, whole) => {
        asked += 1;
        const el = at instanceof HTMLElement ? at : (at.startContainer.parentElement!.closest("[data-c]") as HTMLElement);
        if (whole) return startOf(all[all.indexOf(el) + 1] ?? el) <= from && el !== all.at(-1);
        return charAt(el, (at as Range).startContainer as Text, (at as Range).startOffset) < from;
      });
      expect(first).toBe(from);
      expect(asked).toBeLessThan(14);
    }
    expect(firstOn(all, () => true)).toBeNull();
  });
  it("knows which languages turn their pages the other way", () => {
    expect(["ar", "he-IL", "fa", "en", "ja", "arn", null].map(fromTheRight)).toEqual([true, true, true, false, false, false, false]);
  });
});
