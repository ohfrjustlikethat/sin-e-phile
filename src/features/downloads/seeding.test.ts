import { describe, expect, it } from "vitest";
import { SEEDING_CHOICES, choiceOf, storedOf } from "./seeding";

describe("seeding rules (Appendix F, I49)", () => {
  it("each choice is stored and read back as itself", () => {
    for (const c of SEEDING_CHOICES) expect(choiceOf(storedOf(c.value))).toBe(c.value);
  });

  it("settings saved before the rules read as stop or keep", () => {
    expect(choiceOf({ keep_seeding: false, seed_ratio_tenths: null, seed_hours: null })).toBe("stop");
    expect(choiceOf({ keep_seeding: true, seed_ratio_tenths: null, seed_hours: null })).toBe("keep");
  });
});
