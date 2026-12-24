import { afterEach, describe, expect, it, vi } from "vitest";
import { POSTER, grow } from "./transition";

/** `document` as a plain record, to put a fake `startViewTransition` on it and take it off. */
const doc = document as unknown as Record<string, unknown>;

describe("a poster grows into its page (ADR-0044)", () => {
  afterEach(() => {
    delete doc["startViewTransition"];
    vi.restoreAllMocks();
  });

  it("names the card for the picture taken before the change, and gives the name up as the page changes", () => {
    const card = document.createElement("button");
    const seen: string[] = [];
    doc["startViewTransition"] = (update: () => void) => {
      seen.push(card.style.viewTransitionName);
      update();
      seen.push(card.style.viewTransitionName);
      return { finished: Promise.resolve() };
    };
    const update = vi.fn();
    grow(card, update);
    expect(seen).toEqual([POSTER, ""]);
    expect(update).toHaveBeenCalledOnce();
  });

  it("without the API, with no card, or under reduced motion, the page simply changes", () => {
    const update = vi.fn();
    grow(document.createElement("button"), update);
    expect(update).toHaveBeenCalledTimes(1);
    const start = vi.fn();
    doc["startViewTransition"] = start;
    grow(null, update);
    const had = window.matchMedia;
    window.matchMedia = (() => ({ matches: true })) as unknown as typeof window.matchMedia;
    grow(document.createElement("button"), update);
    window.matchMedia = had;
    expect(start).not.toHaveBeenCalled();
    expect(update).toHaveBeenCalledTimes(3);
  });
});
