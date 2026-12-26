import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { beforeEach, describe, expect, it, vi } from "vitest";

const ok = <T,>(data: T) => Promise.resolve({ status: "ok" as const, data });
const status = (allowed: boolean, ready: boolean) => ({ allowed, ready, bytes: 38_928_942 });
const commands = {
  facesStatus: vi.fn(() => Promise.resolve(status(true, false))),
  facesGet: vi.fn(() => ok(null)),
  facesRemove: vi.fn(() => ok(null)),
};
vi.mock("@/lib/ipc", () => ({ commands }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn(() => Promise.resolve(() => undefined)) }));
const { WhoIsOnScreen } = await import("./WhoIsOnScreen");
const { SettingsSearch } = await import("./SettingsSearch");

function renderIt(what = <WhoIsOnScreen />) {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  return render(<QueryClientProvider client={client}>{what}</QueryClientProvider>);
}

describe("Settings, Playback: who is on screen (Phase 23)", () => {
  beforeEach(() => vi.clearAllMocks());

  it("says its size and whom it asks before anything is fetched, and fetches it only when asked", async () => {
    renderIt();
    expect(await screen.findByRole("button", { name: "Fetch it (39 MB)" })).toBeInTheDocument();
    expect(screen.getByText(/asks Wikimedia for the cast's photos/)).toBeInTheDocument();
    expect(screen.getByText(/never kept or sent/)).toBeInTheDocument();
    expect(commands.facesGet).not.toHaveBeenCalled();
    fireEvent.click(screen.getByRole("button", { name: "Fetch it (39 MB)" }));
    await waitFor(() => expect(commands.facesGet).toHaveBeenCalledTimes(1));
  });

  it("once here, can be removed again", async () => {
    commands.facesStatus.mockImplementationOnce(() => Promise.resolve(status(true, true)));
    renderIt();
    fireEvent.click(await screen.findByRole("button", { name: "Remove it (39 MB)" }));
    await waitFor(() => expect(commands.facesRemove).toHaveBeenCalledTimes(1));
    expect(await screen.findByRole("button", { name: "Fetch it (39 MB)" })).toBeInTheDocument();
  });

  it("on a PC that does not run it, neither the setting nor Settings' search hints at it (E4)", async () => {
    commands.facesStatus.mockImplementation(() => Promise.resolve(status(false, false)));
    try {
      const { container } = renderIt();
      await waitFor(() => expect(commands.facesStatus).toHaveBeenCalled());
      expect(container).toBeEmptyDOMElement();

      const names = new Proxy({}, { get: () => "Playback" }) as Parameters<typeof SettingsSearch>[0]["names"];
      renderIt(<SettingsSearch names={names} onChoose={() => undefined} />);
      fireEvent.change(screen.getByRole("textbox", { name: "Search settings" }), { target: { value: "on screen" } });
      expect(screen.queryByText("Who is on screen")).toBeNull();
    } finally {
      commands.facesStatus.mockImplementation(() => Promise.resolve(status(true, false)));
    }
    renderIt(<SettingsSearch names={{} as never} onChoose={() => undefined} />);
    fireEvent.change(screen.getAllByRole("textbox", { name: "Search settings" }).at(-1)!, { target: { value: "on screen" } });
    expect(await screen.findByText("Who is on screen")).toBeInTheDocument();
  });
});
