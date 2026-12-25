import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { beforeEach, describe, expect, it, vi } from "vitest";

const ok = <T,>(data: T) => Promise.resolve({ status: "ok" as const, data });
const HEALTH = {
  duplicates: [
    {
      title: "Tabu (1931)",
      keep: { id: 2, path: "D:\\Films\\Tabu.2160p.mkv", about: "4K · HEVC · 9.1 GB" },
      others: [{ id: 1, path: "D:\\Films\\Tabu.480p.mkv", about: "480p · H.264 · 700 MB" }],
    },
  ],
  gaps: [{ title: "Twin Peaks (1990)", season: 1, missing: [3, 4] }],
  unplayable: [{ id: 9, path: "D:\\TV\\Twin.Peaks.S01E02.mkv", about: "1 MB" }],
  unprobed: 312,
};
const commands = {
  libraryHealth: vi.fn(() => ok(HEALTH)),
  libraryCheckFiles: vi.fn(() => ok(312)),
  libraryRemoveCopy: vi.fn(() => ok(null)),
};
vi.mock("@/lib/ipc", () => ({ commands }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn(() => Promise.resolve(() => undefined)) }));
const { LibraryHealth, episodesLine } = await import("./LibraryHealth");

function renderIt() {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  return render(
    <QueryClientProvider client={client}>
      <LibraryHealth />
    </QueryClientProvider>,
  );
}

describe("Settings, Library: library health (Appendix F, I27)", () => {
  beforeEach(() => vi.clearAllMocks());

  it("names missing episodes in words", () => {
    expect(episodesLine([4])).toBe("episode 4");
    expect(episodesLine([4, 5])).toBe("episodes 4 and 5");
    expect(episodesLine([4, 5, 7])).toBe("episodes 4, 5 and 7");
  });

  it("shows second copies, gaps and files that will not play", async () => {
    renderIt();
    expect(await screen.findByText("Tabu (1931)")).toBeInTheDocument();
    expect(screen.getByText(/Keeping the better copy, 4K · HEVC · 9.1 GB/)).toBeInTheDocument();
    expect(screen.getByText("Twin Peaks (1990), season 1: episodes 3 and 4 are not on this PC.")).toBeInTheDocument();
    expect(screen.getByText("D:\\TV\\Twin.Peaks.S01E02.mkv")).toBeInTheDocument();
    expect(screen.getByText(/312 files have not been checked yet/)).toBeInTheDocument();
  });

  it("checks every file on asking", async () => {
    renderIt();
    fireEvent.click(await screen.findByRole("button", { name: "Check every file" }));
    await waitFor(() => expect(commands.libraryCheckFiles).toHaveBeenCalled());
  });

  it("moves a second copy to the Recycle Bin only once confirmed", async () => {
    renderIt();
    fireEvent.click(await screen.findByRole("button", { name: "Move this copy to the Recycle Bin…" }));
    expect(commands.libraryRemoveCopy).not.toHaveBeenCalled();
    fireEvent.click(screen.getByRole("button", { name: "Keep both" }));
    fireEvent.click(screen.getByRole("button", { name: "Move this copy to the Recycle Bin…" }));
    fireEvent.click(screen.getByRole("button", { name: "Move it" }));
    await waitFor(() => expect(commands.libraryRemoveCopy).toHaveBeenCalledWith(1));
  });

  it("says when there is nothing to fix", async () => {
    commands.libraryHealth.mockImplementationOnce(() => ok({ duplicates: [], gaps: [], unplayable: [], unprobed: 0 }));
    renderIt();
    expect(await screen.findByText("Nothing to fix: no second copies, no gaps, and every file plays.")).toBeInTheDocument();
  });
});
