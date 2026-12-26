import { describe, expect, it } from "vitest";
import { howFar } from "./Reader";

describe("a chapter on its way", () => {
  it("counts pages, or megabytes, or only what has come where nobody said how much there is", () => {
    expect(howFar({ done: 8, of: 20, pages: true })).toBe("8 of 20 pages");
    expect(howFar({ done: 3_100_000, of: 12_000_000, pages: false })).toBe("3 MB of 12 MB");
    expect(howFar({ done: 3_100_000, of: null, pages: false })).toBe("3 MB");
  });
});
