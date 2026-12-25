import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { useState } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const ok = <T,>(data: T) => Promise.resolve({ status: "ok" as const, data });
let available = true;
let finish: (text: string | null) => void = () => {};
const commands = {
  search: vi.fn(() => ok({ hits: [] })),
  voiceStatus: vi.fn(() =>
    ok({
      available,
      engine: available ? "Microsoft Speech Recognizer 8.0" : null,
      whisper: { allowed: false, ready: false, bytes: 78_638_715 },
    }),
  ),
  voiceListen: vi.fn(
    () => new Promise<{ status: "ok"; data: string | null }>((done) => (finish = (t) => done({ status: "ok", data: t }))),
  ),
  voiceCancel: vi.fn(() => Promise.resolve()),
};
let heard: ((p: string) => void) | null = null;
vi.mock("@/lib/ipc", () => ({ commands }));
vi.mock("@/lib/events", () => ({
  onEvent: (_: string, h: (p: string) => void) => {
    heard = h;
    return () => (heard = null);
  },
}));
const { PadKeyboard, closePadKeyboard } = await import("./PadKeyboard");

function Field() {
  const [q, setQ] = useState("");
  return (
    <>
      <input aria-label="Search the catalogue" value={q} onChange={(e) => setQ(e.target.value)} />
      <p data-testid="query">{q}</p>
      <PadKeyboard />
    </>
  );
}

const keyboard = () => screen.getByRole("group", { name: "On-screen keyboard" });

describe("the TV keyboard's voice key (Phase 21, docs/specs/voice-search.md)", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    document.documentElement.dataset["input"] = "pad";
    (window as unknown as Record<string, unknown>).__TAURI_INTERNALS__ = {};
  });
  afterEach(() => {
    delete document.documentElement.dataset["input"];
    delete (window as unknown as Record<string, unknown>).__TAURI_INTERNALS__;
  });

  it("shows what is heard as it is heard, then types the phrase into the search", async () => {
    available = true;
    render(<Field />);
    act(() => screen.getByLabelText("Search the catalogue").focus());
    fireEvent.click(await within(keyboard()).findByRole("button", { name: "Voice" }));
    act(() => heard?.("the seventh"));
    expect(within(keyboard()).getByRole("status").textContent).toBe("Listening: the seventh");
    await act(async () => finish("the seventh seal"));
    await waitFor(() => expect(screen.getByTestId("query").textContent).toBe("the seventh seal"));
    expect(within(keyboard()).queryByRole("status")).toBeNull();
  });

  it("B stops a listen before it closes the keyboard", async () => {
    available = true;
    render(<Field />);
    act(() => screen.getByLabelText("Search the catalogue").focus());
    fireEvent.click(await within(keyboard()).findByRole("button", { name: "Voice" }));
    expect(closePadKeyboard()).toBe(true);
    expect(commands.voiceCancel).toHaveBeenCalled();
    expect(keyboard()).toBeInTheDocument();
    await act(async () => finish(null));
    expect(screen.getByTestId("query").textContent).toBe("");
  });

  it("no recogniser in Windows: no voice key", async () => {
    available = false;
    render(<Field />);
    act(() => screen.getByLabelText("Search the catalogue").focus());
    await waitFor(() => expect(commands.voiceStatus).toHaveBeenCalled());
    expect(within(keyboard()).queryByRole("button", { name: "Voice" })).toBeNull();
  });
});
