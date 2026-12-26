import { beforeEach, describe, expect, it } from "vitest";
import { asks, nextSleep, sleepWords, useEvening, type Sleep } from "./evening";

describe("an evening of episodes (Appendix F, I02 and I03)", () => {
  beforeEach(() => useEvening.getState().begin());

  it("asks at the end of the third episode nobody touched", () => {
    const { nextEpisode } = useEvening.getState();
    expect(asks(useEvening.getState())).toBe(false);
    nextEpisode();
    expect(asks(useEvening.getState())).toBe(false);
    nextEpisode();
    expect(asks(useEvening.getState())).toBe(true);
  });

  it("starts counting again when somebody touches anything", () => {
    const { nextEpisode, touch } = useEvening.getState();
    nextEpisode();
    nextEpisode();
    touch();
    expect(asks(useEvening.getState())).toBe(false);
    nextEpisode();
    expect(useEvening.getState().quiet).toBe(0);
    expect(asks(useEvening.getState())).toBe(false);
  });

  it("goes round 30, 60, 90 minutes, the end of this episode, and off", () => {
    const now = 1_000_000;
    const seen: string[] = [];
    let sleep: Sleep = null;
    for (let i = 0; i < 5; i++) {
      sleep = nextSleep(sleep, now, true);
      seen.push(sleepWords(sleep, now));
    }
    expect(seen).toEqual(["In 30 min", "In 60 min", "In 90 min", "After this episode", "Off"]);
    expect(nextSleep({ at: now + 90 * 60_000 }, now, false)).toBeNull();
  });

  it("moves on from what is left, not from what was chosen", () => {
    const now = 1_000_000;
    expect(sleepWords(nextSleep({ at: now + 20 * 60_000 }, now, true), now)).toBe("In 30 min");
    expect(sleepWords({ at: now + 20_000 }, now)).toBe("In 1 min");
  });
});
