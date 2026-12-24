import { act, render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";

type Handler = (e: { payload: unknown }) => void;
const handlers: Record<string, Handler> = {};
vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn((name: string, h: Handler) => {
    handlers[name] = h;
    return Promise.resolve(() => undefined);
  }),
}));
const { ScanProgress } = await import("./ScanProgress");
const { useUi } = await import("@/lib/store");

const scan = (phase: string, done: number, total: number) => ({
  payload: { folder_id: 1, phase, done, total, files: 0, accepted: 0, asked: 0 },
});

describe("scan progress in the masthead (I25)", () => {
  it("says how far a scan has got, opens Settings, Library, and goes when it is done", async () => {
    render(<ScanProgress compact={false} />);
    await act(async () => {});
    expect(screen.queryByRole("button")).toBeNull();
    act(() => handlers["library-scan"]?.(scan("walking", 340, 0)));
    expect(screen.getByRole("button")).toHaveTextContent("Scanning\u2026");
    expect(screen.getByRole("button")).toHaveAccessibleName(/340 files found so far/);
    act(() => handlers["library-scan"]?.(scan("identifying", 120, 400)));
    expect(screen.getByRole("button")).toHaveTextContent("Scanning 30%");
    act(() => screen.getByRole("button").click());
    expect(useUi.getState().settingsOpen).toBe(true);
    expect(useUi.getState().settingsSection).toBe("library");
    act(() => handlers["library-scan"]?.(scan("done", 400, 400)));
    expect(screen.queryByRole("button")).toBeNull();
  });
});
