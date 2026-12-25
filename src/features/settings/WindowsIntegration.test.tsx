import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { beforeEach, describe, expect, it, vi } from "vitest";

const ok = <T,>(data: T) => Promise.resolve({ status: "ok" as const, data });
const OFF = { menu: false, open_with: false, links: false, start_with_windows: false, thumbnails: false };
let current = { choices: OFF, other_copy: null as string | null, links_held_elsewhere: false };
const commands = {
  shellStatus: vi.fn(() => ok(current)),
  setShell: vi.fn((choices: typeof OFF) => {
    current = { ...current, choices };
    return ok(current);
  }),
  openDefaultApps: vi.fn(() => Promise.resolve({ status: "ok" as const, data: null })),
};
vi.mock("@/lib/ipc", () => ({ commands }));
const { WindowsIntegration } = await import("./WindowsIntegration");

function renderIt() {
  return render(
    <QueryClientProvider client={new QueryClient()}>
      <WindowsIntegration />
    </QueryClientProvider>,
  );
}

beforeEach(() => {
  vi.clearAllMocks();
  current = { choices: OFF, other_copy: null, links_held_elsewhere: false };
});

describe("WindowsIntegration (Phase 21, ADR-0060)", () => {
  it("nothing registered offers no Remove", async () => {
    renderIt();
    await waitFor(() => expect(screen.getByLabelText("Start with Windows")).toBeEnabled());
    expect(screen.queryByRole("button", { name: "Remove from Windows" })).toBeNull();
  });

  it("turns one registration on with the others as they were, and Remove from Windows turns all off", async () => {
    current = { ...current, choices: { ...OFF, menu: true } };
    renderIt();
    const links = await screen.findByLabelText("Offer sin-e-phile for magnet links");
    await waitFor(() => expect(links).toBeEnabled());
    fireEvent.click(links);
    await waitFor(() => expect(commands.setShell).toHaveBeenCalledWith({ ...OFF, menu: true, links: true }));
    fireEvent.click(await screen.findByRole("button", { name: "Choose in Windows' default apps…" }));
    expect(commands.openDefaultApps).toHaveBeenCalled();
    fireEvent.click(screen.getByRole("button", { name: "Remove from Windows" }));
    await waitFor(() => expect(commands.setShell).toHaveBeenLastCalledWith(OFF));
  });

  it("says when links go to another app, and when Windows points at another copy", async () => {
    current = { choices: { ...OFF, links: true }, other_copy: "E:\\Old\\sin-e-phile.exe", links_held_elsewhere: true };
    renderIt();
    expect(await screen.findByText(/Windows is set up for the copy at E:\\Old\\sin-e-phile\.exe/)).toBeInTheDocument();
    expect(screen.getByText(/Magnet links open another app on this PC/)).toBeInTheDocument();
  });
});
