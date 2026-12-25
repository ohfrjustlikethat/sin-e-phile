import { renderHook } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const commands = { nowPlaying: vi.fn(() => Promise.resolve({ status: "ok" as const, data: null })) };
let handler: ((p: unknown) => void) | null = null;
const sent: unknown[] = [];
vi.mock("@/lib/ipc", () => ({ commands }));
vi.mock("@/lib/events", () => ({
  onEvent: (_: string, h: (p: unknown) => void) => {
    handler = h;
    return () => (handler = null);
  },
}));
vi.mock("@/features/player/intentBus", () => ({ sendPlayerIntent: (i: unknown) => sent.push(i) }));
const fullscreen = vi.fn((_on: boolean) => Promise.resolve(true));
vi.mock("@/lib/fullscreen", () => ({ setWindowFullscreen: (on: boolean) => fullscreen(on) }));
const { useDesktop } = await import("./desktop");

beforeEach(() => {
  (window as unknown as Record<string, unknown>).__TAURI_INTERNALS__ = {};
  vi.clearAllMocks();
  sent.length = 0;
});
afterEach(() => {
  delete (window as unknown as Record<string, unknown>).__TAURI_INTERNALS__;
});

describe("the desktop around the player (Phase 21, 21.2)", () => {
  it("tells Windows what is playing, once per title", () => {
    const { rerender } = renderHook(({ p }) => useDesktop(p), {
      initialProps: { p: { target: "D:/Films/Ordet.mkv", title: "Ordet", mediaItemId: 7, start: null } as never },
    });
    expect(commands.nowPlaying).toHaveBeenCalledWith("Ordet", 7);
    rerender({ p: { target: "D:/Films/Ordet.mkv", title: "Ordet", mediaItemId: 7, start: 30 } as never });
    expect(commands.nowPlaying).toHaveBeenCalledTimes(1);
    rerender({ p: null as never });
    expect(commands.nowPlaying).toHaveBeenCalledTimes(1);
  });

  it("a media key becomes the player's own intent", () => {
    renderHook(() => useDesktop(null));
    handler?.({ kind: "toggle_pause" });
    expect(sent).toEqual([{ kind: "toggle_pause" }]);
  });
});

describe("starting in TV mode (Appendix F, I63)", () => {
  it("a controller at launch, or --tv, starts in the ten-foot mode", async () => {
    const { useTvStart } = await import("./desktop");
    (commands as unknown as { startInTv: () => Promise<boolean> }).startInTv = vi.fn(() => Promise.resolve(true));
    delete document.documentElement.dataset["input"];
    renderHook(() => useTvStart());
    await vi.waitFor(() => expect(document.documentElement.dataset["input"]).toBe("pad"));
    expect(fullscreen).toHaveBeenCalledWith(true);
    delete document.documentElement.dataset["input"];
  });

  it("neither: the window opens as it always did", async () => {
    const { useTvStart } = await import("./desktop");
    (commands as unknown as { startInTv: () => Promise<boolean> }).startInTv = vi.fn(() => Promise.resolve(false));
    delete document.documentElement.dataset["input"];
    renderHook(() => useTvStart());
    await new Promise((r) => setTimeout(r, 20));
    expect(document.documentElement.dataset["input"]).toBeUndefined();
  });
});
