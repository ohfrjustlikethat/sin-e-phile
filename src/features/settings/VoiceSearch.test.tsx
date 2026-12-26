import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { beforeEach, describe, expect, it, vi } from "vitest";

const ok = <T,>(data: T) => Promise.resolve({ status: "ok" as const, data });
const status = (allowed: boolean, ready: boolean) => ({
  available: true,
  engine: ready && allowed ? "Whisper, on this PC" : "Microsoft Speech Recognizer 8.0",
  whisper: { allowed, ready, bytes: 78_638_715 },
});
const commands = {
  voiceStatus: vi.fn(() => ok(status(true, false))),
  voiceGetWhisper: vi.fn(() => ok(null)),
};
vi.mock("@/lib/ipc", () => ({ commands }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn(() => Promise.resolve(() => undefined)) }));
const { megabytes } = await import("@/lib/size");
const { VoiceSearch } = await import("./VoiceSearch");

function renderIt() {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  return render(
    <QueryClientProvider client={client}>
      <VoiceSearch />
    </QueryClientProvider>,
  );
}

describe("Settings, Controller: voice search (D100)", () => {
  beforeEach(() => vi.clearAllMocks());

  it("on a fast PC offers Whisper with its size first, and fetches it on asking", async () => {
    expect(megabytes(78_638_715)).toBe("79 MB");
    renderIt();
    expect(await screen.findByText(/heard by Microsoft Speech Recognizer/)).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Use Whisper (79 MB)" }));
    await waitFor(() => expect(commands.voiceGetWhisper).toHaveBeenCalled());
  });

  it("once fetched, says Whisper hears, and offers nothing more", async () => {
    commands.voiceStatus.mockImplementationOnce(() => ok(status(true, true)));
    renderIt();
    expect(await screen.findByText("The keyboard's voice key is heard by Whisper, on this PC.")).toBeInTheDocument();
    expect(screen.queryByRole("button")).toBeNull();
  });

  it("on a slower PC says why there is no Whisper, and fetches nothing", async () => {
    commands.voiceStatus.mockImplementationOnce(() => ok(status(false, false)));
    renderIt();
    expect(await screen.findByText(/needs a faster PC than this one/)).toBeInTheDocument();
    expect(screen.queryByRole("button")).toBeNull();
  });
});
