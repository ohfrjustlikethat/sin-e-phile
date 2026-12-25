import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { describe, expect, it, vi } from "vitest";

const ok = <T,>(data: T) => Promise.resolve({ status: "ok" as const, data });
const commands = {
  exportHistory: vi.fn((format: string) => ok<string | null>(format === "letterboxd" ? "D:/Exports/sin-e-phile-letterboxd-2026-12-25.zip" : null)),
  showExport: vi.fn(() => ok(null)),
};
vi.mock("@/lib/ipc", () => ({ commands }));
const { ExportHistory } = await import("./ExportHistory");

function renderIt() {
  const client = new QueryClient({ defaultOptions: { mutations: { retry: false } } });
  return render(
    <QueryClientProvider client={client}>
      <ExportHistory />
    </QueryClientProvider>,
  );
}

describe("ExportHistory (Phase 20, 20.3)", () => {
  it("writes a Letterboxd export, says where, and shows it in Explorer", async () => {
    renderIt();
    fireEvent.click(screen.getByRole("button", { name: "Export for Letterboxd" }));
    expect(await screen.findByRole("status")).toHaveTextContent("Saved to D:/Exports/sin-e-phile-letterboxd-2026-12-25.zip");
    fireEvent.click(screen.getByRole("button", { name: "Show in Explorer" }));
    expect(commands.showExport).toHaveBeenCalledWith("D:/Exports/sin-e-phile-letterboxd-2026-12-25.zip");
  });

  it("a cancelled picker says nothing was written, and MyAnimeList is asked by its own name", async () => {
    renderIt();
    fireEvent.click(screen.getByRole("button", { name: "Export for MyAnimeList or AniList" }));
    await waitFor(() => expect(commands.exportHistory).toHaveBeenCalledWith("myanimelist"));
    expect(screen.queryByRole("status")).not.toBeInTheDocument();
  });
});
