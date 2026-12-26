import { act, renderHook } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { StallView } from "@/lib/ipc";
import { pressed, repeatWords } from "./repeat";
import { LINGER_MS, STALL_MS, useStall, why } from "./stall";

const stall = (coming: number | null, needed: number | null, peers: number | null, again = false): StallView => ({
  coming, needed, peers, again,
});

describe("why a film stopped (Appendix F, I07)", () => {
  it("names the reason in the numbers that matter", () => {
    expect(why(stall(0, 1.1e6, 0))).toBe("Nobody is sharing it at the moment.");
    expect(why(stall(4.2e5, 1.1e6, 3))).toBe("3 people are sharing it. It is coming at 420 KB/s, and needs 1.1 MB/s.");
    expect(why(stall(4.2e5, 1.1e6, 1))).toBe("One person is sharing it. It is coming at 420 KB/s, and needs 1.1 MB/s.");
    expect(why(stall(2.5e6, 4e6, null))).toBe("It is coming at 2.5 MB/s, and needs 4.0 MB/s.");
    expect(why(stall(2e6, 1e6, null))).toBe("It is coming fast enough again: a moment more.");
    expect(why(stall(2e6, null, null))).toBe("It is coming at 2.0 MB/s.");
    expect(why(stall(null, null, null))).toBe("More of it is on the way.");
  });

  beforeEach(() => vi.useFakeTimers());
  afterEach(() => vi.useRealTimers());

  it("says nothing of a stop that is over in a moment", () => {
    const { result, rerender } = renderHook(({ s }) => useStall(s), {
      initialProps: { s: stall(1, 2, null) as StallView | null },
    });
    act(() => vi.advanceTimersByTime(STALL_MS - 100));
    // New numbers four times a second are the same stop.
    rerender({ s: stall(3, 4, null) });
    expect(result.current).toBeNull();
    act(() => vi.advanceTimersByTime(200));
    expect(result.current).toEqual(stall(3, 4, null));
    rerender({ s: null });
    expect(result.current).toBeNull();
    rerender({ s: stall(1, 2, null) });
    expect(result.current).toBeNull();
  });

  it("speaks at once of a film that keeps stopping, and stays while it plays in between", () => {
    const { result, rerender } = renderHook(({ s }) => useStall(s), {
      initialProps: { s: stall(1, 2, null) as StallView | null },
    });
    act(() => vi.advanceTimersByTime(1000));
    rerender({ s: null });
    act(() => vi.advanceTimersByTime(4000));
    expect(result.current).toBeNull();
    const second = stall(3, 4, null, true);
    rerender({ s: second });
    expect(result.current).toEqual(second);
    rerender({ s: null });
    act(() => vi.advanceTimersByTime(LINGER_MS - 100));
    expect(result.current).toEqual(second);
    // It plays on: nothing is wrong any more.
    act(() => vi.advanceTimersByTime(200));
    expect(result.current).toBeNull();
  });

  it("says nothing of the last film over the next", () => {
    const { result, rerender } = renderHook(({ s, film }) => useStall(s, film), {
      initialProps: { s: stall(1, 2, null, true) as StallView | null, film: "one" },
    });
    rerender({ s: stall(1, 2, null, true), film: "one" });
    rerender({ s: null, film: "one" });
    expect(result.current).not.toBeNull();
    rerender({ s: null, film: "two" });
    expect(result.current).toBeNull();
  });
});

describe("a part played over and over (Appendix F, I09)", () => {
  it("is one press at its start, one at its end, and one to stop", () => {
    const start = pressed(null, 90);
    expect([start, repeatWords(start)]).toEqual([{ from: 90, to: null }, "From 1:30"]);
    const part = pressed(start, 100);
    expect([part, repeatWords(part)]).toEqual([{ from: 90, to: 100 }, "1:30 to 1:40"]);
    expect([pressed(part, 95), repeatWords(null)]).toEqual([null, "Off"]);
  });
  it("starts again where the end would come before the start", () => {
    expect(pressed({ from: 90, to: null }, 60)).toEqual({ from: 60, to: null });
    expect(pressed({ from: 90, to: null }, 90.4)).toEqual({ from: 90.4, to: null });
  });
});
