import { describe, expect, it } from "vitest";
import { pageAddress } from "./PageImage";

describe("a page's address", () => {
  const scans = { address: "http://page.localhost/book/3-7/", drawn: false };
  it("is one, whatever size a picture is seen at", () => {
    expect(pageAddress(scans, 4, 630, 1400)).toBe("http://page.localhost/book/3-7/4");
    expect(pageAddress(scans, 4, 5000, 1400)).toBe("http://page.localhost/book/3-7/4");
    // Its size not known yet: as it is.
    expect(pageAddress(scans, 4, 630, 0)).toBe("http://page.localhost/book/3-7/4");
  });
  it("asks for a scan far larger than it is seen at a size nearer it", () => {
    expect(pageAddress(scans, 0, 630, 4000)).toBe("http://page.localhost/book/3-7/0?w=768");
    expect(pageAddress(scans, 0, 1300, 4000)).toBe("http://page.localhost/book/3-7/0");
  });
  it("asks for a page that is drawn at the size it is seen, in steps", () => {
    expect(pageAddress({ ...scans, drawn: true }, 0, 600, 612)).toMatch(/\?w=768$/);
    expect(pageAddress({ ...scans, drawn: true }, 0, 700, 612)).toMatch(/\?w=768$/);
  });
});
