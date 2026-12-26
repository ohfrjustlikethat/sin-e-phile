import { describe, expect, it } from "vitest";
import { moment, playsAt, prepareNow, type Credits, type Where } from "./endCard";

const at = (position: number, extra: Partial<Where> = {}) =>
  moment({ hasNext: true, position, duration: 1440, ended: false, credits: null, dismissed: false, ...extra });
const credits = (from: number, to: number | null = null): Credits => ({ from, to });

describe("what comes next (SPEC.md Phases 11 and 24, ADR-0043)", () => {
  it("offers the next episode as the credits start", () => {
    expect(at(1300, { credits: credits(1350) })).toBe("none");
    expect(at(1350, { credits: credits(1350) })).toBe("next-episode");
    expect(playsAt(1440, credits(1350), 1350)).toBe(1360);
  });

  it("does not know where the credits start: the last 30 seconds, and the story is never cut", () => {
    expect(at(1400)).toBe("none");
    expect(at(1410)).toBe("next-episode");
    expect(playsAt(1440, null, 1410)).toBe(1440);
  });

  it("waits for what follows the credits", () => {
    const more = { credits: credits(1300, 1390) };
    expect(at(1350, more)).toBe("none");
    expect(at(1400, more)).toBe("none");
    expect(at(1430, more)).toBe("next-episode");
    expect(playsAt(1440, more.credits, 1430)).toBe(1440);
  });

  it("counts from where the card came up, so jumping into the credits is not an answer", () => {
    expect(playsAt(1440, credits(1350), 1400)).toBe(1410);
  });

  it("offers it once: dismissed, the episode plays out and ends", () => {
    expect(at(1420, { dismissed: true })).toBe("none");
    expect(at(1440, { ended: true })).toBe("next-episode");
    expect(at(1440, { ended: true, dismissed: true })).toBe("end-card");
  });

  it("lets a film's credits play, then shows the end card", () => {
    const film = { hasNext: false, duration: 5700, credits: credits(5400), dismissed: false };
    expect(moment({ ...film, position: 5600, ended: false })).toBe("none");
    expect(moment({ ...film, position: 5700, ended: true })).toBe("end-card");
  });

  it("makes the next one ready two minutes before, once this one needs nothing more", () => {
    const w = { hasNext: true, duration: 1440, credits: credits(1350) };
    expect(prepareNow({ ...w, position: 1200 }, 1440, false)).toBe(false);
    expect(prepareNow({ ...w, position: 1235 }, 1440, false)).toBe(true);
    expect(prepareNow({ ...w, position: 1235 }, 1300, false)).toBe(false);
    expect(prepareNow({ ...w, position: 1235 }, 1300, true)).toBe(true);
    expect(prepareNow({ ...w, position: 1300, hasNext: false }, 1440, true)).toBe(false);
  });
});
