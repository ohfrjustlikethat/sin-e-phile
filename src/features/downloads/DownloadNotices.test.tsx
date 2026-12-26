import { act, render } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";

type Handler = (e: { payload: unknown }) => void;
const handlers: Record<string, Handler> = {};
vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn((name: string, h: Handler) => {
    handlers[name] = h;
    return Promise.resolve(() => undefined);
  }),
}));
const { DownloadNotices } = await import("./DownloadNotices");
const { useToasts } = await import("@/lib/toast");
const said = () => useToasts.getState().toasts.at(-1)?.text;

describe("completion notices (SPEC.md Phase 13)", () => {
  it("says a download finished, or stopped, by title", async () => {
    render(<DownloadNotices />);
    await act(async () => {});
    act(() => handlers["download-finished"]?.({ payload: "Sunrise" }));
    expect(said()).toBe("Sunrise has downloaded, and is in your library.");
    act(() => handlers["download-failed"]?.({ payload: "Tabu" }));
    expect(said()).toBe("Tabu stopped downloading. Downloads says why.");
  });

  it("says what the storage rule deleted (Appendix F, I48)", async () => {
    render(<DownloadNotices />);
    await act(async () => {});
    act(() => handlers["download-cleared"]?.({ payload: "Nosferatu" }));
    expect(said()).toBe("Nosferatu was watched, and deleted to stay within the space set aside.");
  });
});
