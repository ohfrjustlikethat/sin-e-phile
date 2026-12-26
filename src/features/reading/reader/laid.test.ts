import { describe, expect, it } from "vitest";
import { between, heightOf, laid, pageAt } from "./laid";

const sizes = [
  { width: 800, height: 1200 },
  { width: 800, height: 4000 },
  { width: 0, height: 0 },
  { width: 400, height: 400 },
];

describe("a strip of pages", () => {
  it("lays each at its own height, whole pixels, with no gap after the last", () => {
    const strip = laid(sizes, 600, 10);
    expect(strip.heights).toEqual([900, 3000, 857, 600]);
    expect(strip.tops).toEqual([0, 910, 3920, 4787]);
    expect(strip.height).toBe(5387);
    expect(laid([], 600, 10).height).toBe(0);
  });
  it("knows what page a height is on and what is near", () => {
    const strip = laid(sizes, 600, 0);
    expect(pageAt(strip, 0)).toEqual({ page: 0, share: 0 });
    expect(pageAt(strip, 2400)).toEqual({ page: 1, share: 0.5 });
    expect(pageAt(strip, -50)).toEqual({ page: 0, share: 0 });
    expect(pageAt(strip, 99_999)).toEqual({ page: 3, share: 1 });
    expect(between(strip, 800, 1000)).toEqual([0, 1]);
    expect(between(strip, -500, 100)).toEqual([0, 0]);
    expect(pageAt(laid([], 600, 0), 40)).toEqual({ page: 0, share: 0 });
  });
  it("keeps the place when the strip is drawn wider", () => {
    const at = pageAt(laid(sizes, 600, 0), 2400);
    expect(heightOf(laid(sizes, 900, 0), at)).toBe(1350 + 2250);
  });
});
