import { describe, expect, it } from "vitest";
import type { ProgrammeView } from "@/lib/ipc";
import { atX, beside, done, halfHour, joined, onAt, reveal, stretches, ticks, xOf } from "./guide";
import { letters } from "./ChannelList";
import { country } from "./LiveFilters";
import { said } from "./Checking";
import { day, long, when } from "./when";

const p = (start: number, stop: number, title = `at ${start}`): ProgrammeView => ({
  start, stop, title, subtitle: null, about: null, category: null, year: null, season: null, episode: null, new: false,
  media_item_id: null, kept: false, recording: null,
});

describe("the guide's arithmetic (Phase 25, E2)", () => {
  it("a moment and its place on the page are each other's", () => {
    expect(xOf(3_600, 0)).toBe(240);
    expect(atX(xOf(12_345, 600), 600)).toBeCloseTo(12_345);
  });

  it("rules the page every half hour, from the one before", () => {
    expect(halfHour(5_399)).toBe(3_600);
    expect(ticks(2_000, 7_200)).toEqual([1_800, 3_600, 5_400]);
  });

  it("asks for whole stretches, so the same ones are asked for again", () => {
    expect(stretches(100, 250, 100)).toEqual([1, 2]);
    expect(stretches(100, 200, 100)).toEqual([1]);
  });

  it("a programme that comes in two stretches is one", () => {
    expect(joined([[p(0, 50), p(50, 150)], undefined, [p(50, 150), p(150, 200)]]).map((x) => x.start)).toEqual([0, 50, 150]);
  });

  it("down is what is on there at that hour; in a gap, what comes next; at the end, the last", () => {
    const list = [p(0, 50), p(50, 100), p(200, 300)];
    expect(onAt(list, 60)?.start).toBe(50);
    expect(onAt(list, 150)?.start).toBe(200);
    expect(onAt(list, 900)?.start).toBe(200);
    expect(onAt([], 60)).toBeNull();
  });

  it("left and right are the programme before and after, and nothing past the ends", () => {
    const list = [p(0, 50), p(50, 100)];
    expect(beside(list, 0, true)?.start).toBe(50);
    expect(beside(list, 0, false)).toBeNull();
    expect(beside(list, 50, true)).toBeNull();
    expect(beside(list, 7, true)).toBeNull();
  });

  it("scrolls no further than it must", () => {
    expect(reveal(100, 500, 200, 300)).toBe(100);
    expect(reveal(100, 500, 550, 700)).toBe(200);
    expect(reveal(100, 500, 20, 80)).toBe(20);
    expect(reveal(100, 500, 300, 2_000)).toBe(300);
  });

  it("how much of it is over", () => {
    expect(done(p(100, 200), 150)).toBe(0.5);
    expect(done(p(100, 200), 90)).toBe(0);
    expect(done(p(100, 200), 900)).toBe(1);
    expect(done(p(100, 100), 100)).toBe(0);
  });
});

describe("the guide's words (Phase 25)", () => {
  // By the reader's own calendar, so noon is asked of it rather than written down.
  const at = (days: number, hours: number) => new Date(2027, 0, 5 + days, hours).getTime() / 1000;
  const noon = at(0, 12);

  it("names a day as a person does", () => {
    expect(day(at(0, 23), noon)).toBe("Today");
    expect(day(at(1, 1), noon)).toBe("Tomorrow");
    expect(day(at(-1, 23), noon)).toBe("Yesterday");
    expect(day(at(3, 9), noon)).toBe(new Intl.DateTimeFormat(undefined, { weekday: "long" }).format(new Date(at(3, 9) * 1000)));
    expect(day(at(9, 9), noon)).not.toMatch(/^\w+day$/);
  });

  it("gives the day only when it is not today", () => {
    expect(when({ start: at(0, 20), stop: at(0, 21) }, noon)).not.toMatch(/Today/);
    expect(when({ start: at(1, 20), stop: at(1, 21) }, noon)).toMatch(/^Tomorrow, /);
  });

  it("a length in words", () => {
    expect(long(2_700)).toBe("45 min");
    expect(long(7_200)).toBe("2 h");
    expect(long(5_520)).toBe("1 h 32");
  });

  it("a channel without a logo shows its short form, or its first letters", () => {
    expect(letters("BBC One")).toBe("BBC");
    expect(letters("Talking Pictures")).toBe("TP");
    expect(letters("Arte")).toBe("Art");
    expect(letters("")).toBe("");
  });

  it("a country by its name, and one nobody knows as it came", () => {
    expect(country("GB")).toBe("United Kingdom");
    expect(country("english")).toBe("english");
  });

  it("what came of asking the channels", () => {
    expect(said({ done: 1_200, dead: 34 })).toBe("1,200 channels asked: 34 did not answer.");
    expect(said({ done: 1, dead: 0 })).toBe("1 channel asked: every one answers.");
    expect(said({ done: 0, dead: 0 })).toBe("No channel was asked.");
  });
});
