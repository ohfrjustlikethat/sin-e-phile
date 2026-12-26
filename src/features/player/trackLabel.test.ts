import { describe, expect, it } from "vitest";
import { trackLabel } from "./trackLabel";

const t = (lang: string | null, title: string | null, more = {}) => trackLabel({ id: 3, lang, title, ...more });

describe("a track's name", () => {
  it("is its language, its kind and where it came from", () => {
    expect(t("eng", null)).toBe("English");
    expect(t("en", "beside the film")).toBe("English · beside the film");
    expect(t("de", "SDH · beside the film")).toBe("German · SDH · beside the film");
    expect(t("fre", "Commentary")).toBe("French · Commentary");
  });

  it("says nothing twice", () => {
    expect(t("eng", "English (SDH)", { sdh: true })).toBe("English (SDH)");
    expect(t("en", "SDH · beside the film", { sdh: true })).toBe("English · SDH · beside the film");
    expect(t("en", null, { sdh: true, forced: true })).toBe("English · Forced · SDH");
  });

  it("is a number when the file says nothing", () => {
    expect(t(null, null)).toBe("Track 3");
    expect(t("und", " ")).toBe("Track 3");
  });
});
