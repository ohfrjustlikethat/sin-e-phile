import { afterEach, describe, expect, it, vi } from "vitest";
import { onScaleChange } from "./scale";

/** A stand-in for matchMedia: each query remembers its listeners, so a test can say "this stopped matching". */
function fakeMedia() {
  const queries: Array<{ media: string; listeners: Set<() => void> }> = [];
  window.matchMedia = vi.fn((media: string) => {
    const q = { media, listeners: new Set<() => void>() };
    queries.push(q);
    return {
      media,
      matches: true,
      addEventListener: (_: string, l: () => void) => q.listeners.add(l),
      removeEventListener: (_: string, l: () => void) => q.listeners.delete(l),
    } as unknown as MediaQueryList;
  });
  return queries;
}

const setScale = (s: number) => Object.defineProperty(window, "devicePixelRatio", { value: s, configurable: true });

describe("onScaleChange (Phase 21, E5)", () => {
  afterEach(() => setScale(1));

  it("hears a move to a monitor of another scale, and the next one after it", () => {
    const queries = fakeMedia();
    setScale(1);
    const changed = vi.fn();
    const stop = onScaleChange(changed);
    expect(queries[0]!.media).toBe("(resolution: 1dppx)");

    setScale(1.5);
    queries[0]!.listeners.forEach((l) => l());
    expect(changed).toHaveBeenCalledTimes(1);
    expect(queries[1]!.media).toBe("(resolution: 1.5dppx)");
    expect(queries[0]!.listeners.size).toBe(0);

    setScale(2);
    queries[1]!.listeners.forEach((l) => l());
    expect(changed).toHaveBeenCalledTimes(2);

    stop();
    expect(queries[2]!.listeners.size).toBe(0);
  });
});
