import { describe, expect, it } from "vitest";
import { cameraOn, cut, isWhole } from "./guided";

const view = { width: 1600, height: 900 };
const page = { width: 600, height: 900 };

describe("panel by panel", () => {
  it("a page left whole is seen whole", () => {
    const whole = { x: 0, y: 0, width: 1, height: 1 };
    expect(isWhole([whole])).toBe(true);
    expect(cameraOn(whole, page, view)).toEqual({ scale: 1, x: 0, y: 0 });
    expect(isWhole([{ ...whole, height: 0.5 }])).toBe(false);
    expect(isWhole([whole, whole])).toBe(false);
  });
  it("brings the panel to the middle, as large as there is room for", () => {
    const panel = { x: 0.5, y: 0, width: 0.5, height: 0.5 };
    const camera = cameraOn(panel, page, view);
    expect(camera.scale).toBeCloseTo((900 * 0.94) / 450);
    // Its middle is a quarter of a page right and up of the page's: the page moves as far the other way.
    expect(camera.x).toBeCloseTo(-150 * camera.scale);
    expect(camera.y).toBeCloseTo(225 * camera.scale);
    expect(cameraOn({ x: 0, y: 0, width: 0.02, height: 0.02 }, page, view).scale).toBe(4.5);
  });
  it("cuts the rest away, a little outside its edge", () => {
    expect(cut({ x: 0.25, y: 0.5, width: 0.5, height: 0.25 })).toBe("inset(49.20% 24.20% 24.20% 24.20%)");
    expect(cut({ x: 0, y: 0, width: 1, height: 1 })).toBe("inset(0.00% 0.00% 0.00% 0.00%)");
  });
});
