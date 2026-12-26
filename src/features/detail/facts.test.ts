import { describe, expect, it } from "vitest";
import { howLong, oneEach } from "./facts";

describe("a title's facts", () => {
  it("says how long the way a person would", () => {
    expect([30, 60, 65, 120, 201].map(howLong)).toEqual(["30 min", "1 h", "1 h 05", "2 h", "3 h 21"]);
  });

  it("names a person once, with every part", () => {
    const c = (person_id: number, character: string | null) => ({ person_id, character });
    expect(oneEach([c(1, "Rob Petrie"), c(2, "Laura"), c(1, "Himself"), c(2, null), c(1, "Rob Petrie")])).toEqual([
      c(1, "Rob Petrie, Himself"),
      c(2, "Laura"),
    ]);
    expect(oneEach([c(3, null), c(3, "The Voice")])).toEqual([c(3, "The Voice")]);
  });
});
