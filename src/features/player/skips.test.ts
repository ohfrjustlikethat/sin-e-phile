import { describe, expect, it } from "vitest";
import { follow, NOWHERE, partAt, type Following, type Part, type Step } from "./skips";

const part = (kind: string, from: number, to: number | null): Part => ({ kind, from, to, skip: "ask" });
const parts = [part("recap", 0, 40), part("opening", 60, 90), part("credits", 1300, null)];

/** The film through `positions`: what happened, and when. */
function watch(positions: number[], start: Following = NOWHERE): [number, Step][] {
  let now = start;
  const out: [number, Step][] = [];
  for (const at of positions) {
    const r = follow(now, parts, at);
    now = r.now;
    if (r.step) out.push([at, r.step]);
  }
  return out;
}
const run = (from: number, to: number) => Array.from({ length: Math.round((to - from) * 4) + 1 }, (_, i) => from + i / 4);

describe("skipping (SPEC.md Phase 24)", () => {
  it("offers a part from its start until there is nothing left to skip", () => {
    expect(partAt(parts, 59)).toBeNull();
    expect(partAt(parts, 60)?.kind).toBe("opening");
    expect(partAt(parts, 87.9)?.kind).toBe("opening");
    expect(partAt(parts, 88)).toBeNull();
  });

  it("never offers credits that run to the end: there is nowhere to go", () => {
    expect(partAt(parts, 1350)).toBeNull();
    expect(partAt([part("credits", 1300, 1360)], 1350)?.kind).toBe("credits");
  });

  it("knows an offer let pass from one taken by hand, and going back is neither", () => {
    expect(watch(run(55, 95)).map(([, s]) => s && ("left" in s ? s.how : "in"))).toEqual(["in", "passed"]);
    expect(watch([...run(55, 70), 100]).at(-1)?.[1]).toMatchObject({ how: "taken" });
    expect(watch([...run(55, 70), 50]).at(-1)?.[1]).toMatchObject({ how: "back" });
  });

  it("says whether they were there from its start", () => {
    expect(follow(NOWHERE, parts, 61).now.whole).toBe(true);
    expect(follow(NOWHERE, parts, 75).now.whole).toBe(false);
  });

  it("keeps up when the end is found while it plays", () => {
    const inside = follow(NOWHERE, parts, 61).now;
    const longer = [part("opening", 60, 120)];
    const r = follow(inside, longer, 61.25);
    expect(r.step).toBeNull();
    expect(r.now.inside?.to).toBe(120);
  });
});
