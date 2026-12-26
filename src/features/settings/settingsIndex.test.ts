import { describe, expect, it } from "vitest";
import { findSettings, SETTINGS_INDEX } from "./settingsIndex";

// The sources a setting's words appear in: Settings' sections, and the pages they borrow from.
const SOURCES = {
  ...import.meta.glob("./*Section.tsx", { query: "?raw", import: "default", eager: true }),
  ...import.meta.glob("./SettingsScreen.tsx", { query: "?raw", import: "default", eager: true }),
  ...import.meta.glob("./SystemStatus.tsx", { query: "?raw", import: "default", eager: true }),
  ...import.meta.glob("./Backups.tsx", { query: "?raw", import: "default", eager: true }),
  ...import.meta.glob("./WindowsIntegration.tsx", { query: "?raw", import: "default", eager: true }),
  ...import.meta.glob("./Remap.tsx", { query: "?raw", import: "default", eager: true }),
  ...import.meta.glob("./VoiceSearch.tsx", { query: "?raw", import: "default", eager: true }),
  ...import.meta.glob("./SoundOutput.tsx", { query: "?raw", import: "default", eager: true }),
  ...import.meta.glob("./WhoIsOnScreen.tsx", { query: "?raw", import: "default", eager: true }),
  ...import.meta.glob("./MadeSubtitles.tsx", { query: "?raw", import: "default", eager: true }),
  ...import.meta.glob("../downloads/DownloadsScreen.tsx", { query: "?raw", import: "default", eager: true }),
  ...import.meta.glob("../search/MeaningDownload.tsx", { query: "?raw", import: "default", eager: true }),
  ...import.meta.glob("../home/RailArrange.tsx", { query: "?raw", import: "default", eager: true }),
  ...import.meta.glob("../watchlist/ListCheck.tsx", { query: "?raw", import: "default", eager: true }),
  ...import.meta.glob("../profiles/ExportHistory.tsx", { query: "?raw", import: "default", eager: true }),
  ...import.meta.glob("../profiles/ImportHistory.tsx", { query: "?raw", import: "default", eager: true }),
} as Record<string, string>;

describe("Settings' index (Appendix F, I55)", () => {
  it("names only settings that are on screen in those words, each with its one line", () => {
    const all = Object.values(SOURCES).join("\n");
    const missing = SETTINGS_INDEX.filter((s) => !all.includes(s.label)).map((s) => s.label);
    expect(missing).toEqual([]);
    expect(SETTINGS_INDEX.every((s) => s.says.length > 10 && s.says.length < 100)).toBe(true);
  });

  it("finds by every word typed, in any case", () => {
    expect(findSettings("RUMBLE").map((s) => s.label)).toEqual(["Rumble"]);
    expect(findSettings("subtitles size").map((s) => s.label)).toEqual(["Size"]);
    expect(findSettings("  ")).toEqual([]);
  });
});
