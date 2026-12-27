import { describe, expect, it } from "vitest";
import { begun, fitted, held, roomForTwo, spreadOf, spreads, stepped, WHOLE, zoomed } from "./spreads";

const page = { width: 700, height: 1000 };
const wide = { width: 1400, height: 1000 };
const unknown = { width: 0, height: 0 };
const screen = { width: 1600, height: 900 };

describe("pages side by side", () => {
  it("one at a time is one at a time", () => {
    expect(spreads([page, wide, page], false, true)).toEqual([[0], [1], [2]]);
  });
  it("the cover alone, and the rest facing as in print", () => {
    expect(spreads([page, page, page, page, page], true, true)).toEqual([[0], [1, 2], [3, 4]]);
    expect(spreads([page, page, page, page, page], true, false)).toEqual([[0, 1], [2, 3], [4]]);
  });
  it("a double page stands alone, and the pairs begin again after it", () => {
    expect(spreads([page, page, wide, page, page, page], true, true)).toEqual([[0], [1], [2], [3, 4], [5]]);
    expect(spreads([wide, page, page], true, true)).toEqual([[0], [1, 2]]);
  });
  it("a page not unpacked yet is an ordinary one, and a book of none is none", () => {
    expect(spreads([unknown, unknown, unknown], true, true)).toEqual([[0], [1, 2]]);
    expect(spreads([], true, true)).toEqual([]);
  });
  it("finds the spread a page is on", () => {
    const all = spreads([page, page, wide, page, page, page], true, true);
    expect([0, 1, 2, 3, 4, 5].map((p) => spreadOf(all, p))).toEqual([0, 1, 2, 3, 3, 4]);
    expect(spreadOf([], 3)).toBe(0);
  });
  it("two are shown by themselves only where neither is made smaller for it", () => {
    const book = [page, page, page, page];
    expect(roomForTwo(book, screen)).toBe(true);
    expect(roomForTwo(book, { width: 1000, height: 900 })).toBe(false);
    expect(roomForTwo([wide, wide, wide], screen)).toBe(false);
    // A cover of another shape does not decide for the book; two pages are no book.
    expect(roomForTwo([wide, page, page, page], screen)).toBe(true);
    expect(roomForTwo([page, page], screen)).toBe(false);
  });
});

describe("how large, and where", () => {
  it("fits the page, its width or its height", () => {
    expect(fitted([page], screen, "page")).toEqual({ width: 630, height: 900 });
    expect(fitted([page], screen, "width").width).toBe(1600);
    expect(fitted([page, page], screen, "page")).toEqual({ width: 1260, height: 900 });
    expect(fitted([page, page], { width: 700, height: 900 }, "page").height).toBeCloseTo(500);
    expect(fitted([page, page], { width: 700, height: 900 }, "height")).toEqual({ width: 1260, height: 900 });
  });
  it("keeps to what there is to see", () => {
    const content = { width: 800, height: 900 };
    expect(held({ zoom: 1, x: 300, y: -40 }, content, screen)).toEqual(WHOLE);
    expect(held({ zoom: 3, x: 9999, y: -9999 }, content, screen)).toEqual({ zoom: 3, x: 400, y: -900 });
    expect(held({ zoom: 0.2, x: 0, y: 0 }, content, screen).zoom).toBe(1);
    expect(held({ zoom: 99, x: 0, y: 0 }, content, screen).zoom).toBe(6);
  });
  it("comes closer about the point under the pointer", () => {
    const content = { width: 1600, height: 900 };
    const close = zoomed(WHOLE, 2, { x: 200, y: -100 }, content, screen);
    expect(close).toEqual({ zoom: 2, x: -200, y: 100 });
    // The same point of the page is under it as before: 200 from the middle, now twice as far from the page's.
    expect((200 - close.x) / close.zoom).toBe(200);
    expect(zoomed(close, 1, { x: 200, y: -100 }, content, screen)).toEqual(WHOLE);
  });
  it("begins a page larger than the view where it is read from", () => {
    const content = { width: 2000, height: 1500 };
    expect(begun(content, screen, false, false)).toEqual({ zoom: 1, x: 200, y: 300 });
    expect(begun(content, screen, true, false)).toEqual({ zoom: 1, x: -200, y: 300 });
    expect(begun(content, screen, false, true)).toEqual({ zoom: 1, x: -200, y: -300 });
    expect(begun(content, screen, true, true)).toEqual({ zoom: 1, x: 200, y: -300 });
  });
  it("steps down a page and then across, and says when it is seen", () => {
    const tall = { width: 1600, height: 2000 };
    let look: typeof WHOLE | null = begun(tall, screen, false, false);
    const seen = [look.y];
    while ((look = stepped(look, tall, screen, false, true))) seen.push(Math.round(look.y));
    expect(seen).toEqual([550, -224, -550]);
    const across = { width: 2600, height: 900 };
    const first = begun(across, screen, true, false);
    const second = stepped(first, across, screen, true, true);
    expect(first.x).toBe(-500);
    expect(second?.x).toBe(500);
    expect(second && stepped(second, across, screen, true, true)).toBeNull();
    expect(second && stepped(second, across, screen, true, false)?.x).toBe(-500);
    expect(stepped(WHOLE, { width: 630, height: 900 }, screen, false, true)).toBeNull();
  });
});
