import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { beforeEach, describe, expect, it, vi } from "vitest";

const ok = <T,>(data: T) => Promise.resolve({ status: "ok" as const, data });
const status = (allowed: boolean, ready: boolean) => ({ allowed, ready, bytes: 251_590_062, spoken: null, making: null });
const commands = {
  facesStatus: vi.fn(() => Promise.resolve({ allowed: false, ready: false, bytes: 0 })),
  subtitlesMadeStatus: vi.fn(() => Promise.resolve(status(true, false))),
  subtitlesGetModel: vi.fn(() => ok(null)),
  subtitlesRemoveModel: vi.fn(() => ok(null)),
};
vi.mock("@/lib/ipc", () => ({ commands }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn(() => Promise.resolve(() => undefined)) }));
const { MadeSubtitles } = await import("./MadeSubtitles");
const { SettingsSearch } = await import("./SettingsSearch");

function renderIt(what = <MadeSubtitles />) {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  return render(<QueryClientProvider client={client}>{what}</QueryClientProvider>);
}

describe("Settings, Subtitles: made on this PC (D100)", () => {
  beforeEach(() => vi.clearAllMocks());

  it("says its size and that a translation is rough, and fetches it only when asked", async () => {
    renderIt();
    const get = await screen.findByRole("button", { name: "Fetch it (252 MB)" });
    expect(screen.getByText(/the gist, not every word/)).toBeInTheDocument();
    expect(commands.subtitlesGetModel).not.toHaveBeenCalled();
    fireEvent.click(get);
    await waitFor(() => expect(commands.subtitlesGetModel).toHaveBeenCalledTimes(1));
  });

  it("once here, can be removed again", async () => {
    commands.subtitlesMadeStatus.mockImplementationOnce(() => Promise.resolve(status(true, true)));
    renderIt();
    fireEvent.click(await screen.findByRole("button", { name: "Remove it (252 MB)" }));
    await waitFor(() => expect(commands.subtitlesRemoveModel).toHaveBeenCalledTimes(1));
    expect(await screen.findByRole("button", { name: "Fetch it (252 MB)" })).toBeInTheDocument();
  });

  it("on a PC that does not run it, neither the setting nor Settings' search hints at it", async () => {
    commands.subtitlesMadeStatus.mockImplementation(() => Promise.resolve(status(false, false)));
    const { container } = renderIt();
    await waitFor(() => expect(commands.subtitlesMadeStatus).toHaveBeenCalled());
    expect(container).toBeEmptyDOMElement();
    renderIt(<SettingsSearch names={{} as never} onChoose={() => undefined} />);
    fireEvent.change(screen.getByRole("textbox", { name: "Search settings" }), { target: { value: "made on" } });
    expect(screen.queryByText("Made on this PC")).toBeNull();
  });
});
