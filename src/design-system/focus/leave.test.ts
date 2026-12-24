import { describe, expect, it } from "vitest";
import { towards } from "./leave";

describe("leaving the player shrinks the picture into its tile (ADR-0044, E11)", () => {
  it("moves the picture's centre to the tile's and scales it to cover the tile", () => {
    // A 1920x1080 window; a 176x235 poster whose top-left is at (200, 300).
    const tile = { left: 200, top: 300, width: 176, height: 235 } as DOMRect;
    const t = towards(tile, 1920, 1080);
    expect(t.x).toBeCloseTo(200 + 88 - 960);
    expect(t.y).toBeCloseTo(300 + 117.5 - 540);
    // Covering the tile: the taller ratio wins (235 / 1080 > 176 / 1920).
    expect(t.scale).toBeCloseTo(235 / 1080);
  });
});
