import { describe, expect, it } from "vitest";
import { faceOf, paperOf, setting } from "./setting";

const type = { face: "serif", size: 20, leading: 16, measure: 66, paper: "dark", pages: "auto", justified: false };
const screen = { width: 1920, height: 1080 };

describe("how a book of words is set", () => {
  it("two columns where both are nearly the line that was chosen, one where they are not", () => {
    const wide = setting(type, screen);
    expect(wide.columns).toBe(2);
    expect(wide.column).toBe(620);
    expect(setting(type, { width: 1280, height: 720 }).columns).toBe(2);
    const narrow = setting(type, { width: 1100, height: 720 });
    expect(narrow).toMatchObject({ columns: 1, column: 620 });
    // Larger type on the same screen is one column again.
    expect(setting({ ...type, size: 34 }, screen).columns).toBe(1);
    expect(setting({ ...type, pages: "one" }, screen).columns).toBe(1);
    expect(setting({ ...type, pages: "two" }, { width: 1100, height: 720 }).columns).toBe(2);
    expect(setting({ ...type, pages: "two" }, { width: 420, height: 720 }).columns).toBe(1);
    expect(setting({ ...type, pages: "scroll" }, screen)).toMatchObject({ columns: 1, scrolled: true });
  });
  it("is whole lines high, and never wider than the window", () => {
    for (const height of [600, 713, 1080]) {
      const set = setting(type, { width: 1920, height });
      expect(set.height % set.line).toBe(0);
      expect(set.above + set.height).toBeLessThan(height - 40);
    }
    expect(setting({ ...type, measure: 90, size: 40 }, { width: 900, height: 700 }).column).toBeLessThanOrEqual(810);
  });
  it("is larger from the sofa", () => {
    expect(setting(type, screen, 1.25)).toMatchObject({ size: 25, line: 40 });
  });
  it("takes a face or a paper it does not know for the first", () => {
    expect(faceOf({ face: "own" })).toBe("serif");
    expect(paperOf({ paper: "pink" })).toBe("dark");
    expect(paperOf({ paper: "sepia" })).toBe("sepia");
  });
});
