import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

type Handler = (e: { payload: unknown }) => void;
const handlers: Record<string, Handler> = {};
vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn((name: string, h: Handler) => {
    handlers[name] = h;
    return Promise.resolve(() => undefined);
  }),
}));
const commands = { quitChoice: vi.fn(() => Promise.resolve({ status: "ok" as const, data: null })) };
vi.mock("@/lib/ipc", () => ({ commands }));
const { QuitAsk, closeQuitAsk, words } = await import("./QuitAsk");

async function asked(downloads: number, recordings = 0) {
  render(<QuitAsk />);
  await waitFor(() => expect(handlers["quit-asked"]).toBeDefined());
  act(() => handlers["quit-asked"]!({ payload: { downloads, recordings } }));
}

describe("closing with downloads running (Appendix F, I50)", () => {
  beforeEach(() => vi.clearAllMocks());

  it("asks, focus on keeping them going in the tray", async () => {
    const w = window as unknown as Record<string, unknown>;
    w.__TAURI_INTERNALS__ = {};
    try {
      await asked(2);
      expect(screen.getByText(/2 downloads are still running/)).toBeInTheDocument();
      expect(screen.getByRole("button", { name: "Keep downloading in the tray" })).toHaveFocus();
      fireEvent.click(screen.getByRole("button", { name: "Keep downloading in the tray" }));
      await waitFor(() => expect(commands.quitChoice).toHaveBeenCalledWith("tray", false));
      expect(screen.queryByRole("dialog")).toBeNull();
    } finally {
      delete w.__TAURI_INTERNALS__;
    }
  });

  it("a recording asks in its own words, alone or beside downloads", () => {
    const alone = words({ downloads: 0, recordings: 1 });
    expect(alone.line).toBe("A recording is running or due within a day. In the tray, it goes on with the window closed.");
    expect(alone.keep).toBe("Keep recording in the tray");
    const both = words({ downloads: 2, recordings: 1 });
    expect(both.line).toBe(
      "2 downloads are still running, and a recording is running or due within a day. In the tray, they go on with the window closed.",
    );
    expect(both.one).toBe(false);
  });

  it("quits for good when told to every time", async () => {
    const w = window as unknown as Record<string, unknown>;
    w.__TAURI_INTERNALS__ = {};
    try {
      await asked(1);
      expect(screen.getByRole("button", { name: "Quit and stop it" })).toBeInTheDocument();
      fireEvent.click(screen.getByRole("switch", { name: "Do this every time" }));
      fireEvent.click(screen.getByRole("button", { name: "Quit and stop it" }));
      await waitFor(() => expect(commands.quitChoice).toHaveBeenCalledWith("quit", true));
    } finally {
      delete w.__TAURI_INTERNALS__;
    }
  });

  it("Cancel remembers nothing, even with the switch on", async () => {
    const w = window as unknown as Record<string, unknown>;
    w.__TAURI_INTERNALS__ = {};
    try {
      await asked(2);
      fireEvent.click(screen.getByRole("switch", { name: "Do this every time" }));
      fireEvent.click(screen.getByRole("button", { name: "Cancel" }));
      await waitFor(() => expect(commands.quitChoice).toHaveBeenCalledWith("cancel", false));
    } finally {
      delete w.__TAURI_INTERNALS__;
    }
  });

  it("B cancels, and remembers nothing", async () => {
    const w = window as unknown as Record<string, unknown>;
    w.__TAURI_INTERNALS__ = {};
    try {
      await asked(3);
      fireEvent.click(screen.getByRole("switch", { name: "Do this every time" }));
      let closed = false;
      act(() => {
        closed = closeQuitAsk();
      });
      expect(closed).toBe(true);
      await waitFor(() => expect(commands.quitChoice).toHaveBeenCalledWith("cancel", false));
      expect(screen.queryByRole("dialog")).toBeNull();
    } finally {
      delete w.__TAURI_INTERNALS__;
    }
  });
});
