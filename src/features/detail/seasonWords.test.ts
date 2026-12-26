import { describe, expect, it } from "vitest";
import type { SeasonFetchView } from "@/lib/ipc";
import { downloadWords, fetchWords } from "./seasonWords";

const fetch = (over: Partial<SeasonFetchView>): SeasonFetchView => ({
  series: 7, season: 1, asked: 8, done: 0, added: 0, missing: [], full: false, running: false, error: null, ...over,
});

describe("Download season (Appendix F, I13)", () => {
  it("says what a press would fetch", () => {
    expect(downloadWords(8, 0, 8)).toBe("Download this season · 8 episodes");
    expect(downloadWords(1, 0, 8)).toBe("Download this season · 1 episode");
    expect(downloadWords(3, 5, 8)).toBe("Download the 3 you have not seen");
    expect(downloadWords(1, 7, 8)).toBe("Download the one you have not seen");
    // Seen it all: all of it again.
    expect(downloadWords(8, 8, 8)).toBe("Download this season · 8 episodes");
  });
  it("says how it stands, and what no source has", () => {
    expect(fetchWords(fetch({ running: true, done: 2 }))).toBe("Finding episode 3 of 8…");
    expect(fetchWords(fetch({ running: true, done: 8 }))).toBe("Finding episode 8 of 8…");
    expect(fetchWords(fetch({ done: 8, added: 8 }))).toBe("8 episodes in Downloads.");
    expect(fetchWords(fetch({ done: 8, added: 7, missing: [8] }))).toBe("7 episodes in Downloads. None of your sources has E8.");
    expect(fetchWords(fetch({ done: 8, added: 3, missing: [2, 4, 5, 7, 8] }))).toBe(
      "3 episodes in Downloads. None of your sources has E2, E4, E5 and 2 more.",
    );
    expect(fetchWords(fetch({ done: 8, missing: [1, 2, 3, 4, 5, 6, 7, 8] }))).toBe("None of your sources has this season.");
    expect(fetchWords(fetch({ done: 5, added: 5, full: true }))).toBe("5 episodes in Downloads. There is no room for the rest.");
    expect(fetchWords(fetch({ error: "the library is still opening" }))).toBe("It stopped: the library is still opening");
  });
});
