import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { beforeEach, describe, expect, it, vi } from "vitest";

const ok = <T,>(data: T) => Promise.resolve({ status: "ok" as const, data });
let integrity: string[] | null = [];
const commands = {
  backups: vi.fn(() => ok({ copies: [{ day: "2026-12-25", bytes: 48_000, path: "D:/sinephile/data/backups/sinephile-backup-2026-12-25.json" }], integrity })),
  backUpNow: vi.fn(() => ok("E:/Backups/sinephile-backup-2026-12-25.json")),
  restoreBackup: vi.fn(() => ok([{ profile: "Ada", watches: 412, ratings: 230, watchlist: 31, lists: 2, unmatched: 3 }])),
};
vi.mock("@/lib/ipc", () => ({ commands }));
const { Backups } = await import("./Backups");

function renderIt() {
  return render(
    <QueryClientProvider client={new QueryClient()}>
      <Backups />
    </QueryClientProvider>,
  );
}

beforeEach(() => vi.clearAllMocks());

describe("Backups (Appendix F, I58)", () => {
  it("says the database checked sound, lists the daily copies, backs up and restores one", async () => {
    integrity = [];
    renderIt();
    expect(await screen.findByText("The database checked sound at launch.")).toBeInTheDocument();
    expect(screen.getByText("47 KB")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Back up now…" }));
    expect(await screen.findByText("Saved to E:/Backups/sinephile-backup-2026-12-25.json")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: /^Restore the copy of / }));
    await waitFor(() => expect(commands.restoreBackup).toHaveBeenCalledWith("D:/sinephile/data/backups/sinephile-backup-2026-12-25.json"));
    expect(await screen.findByText("Ada: 412 watches, 230 ratings, 31 on the watchlist, 2 lists; 3 not in this catalogue")).toBeInTheDocument();
  });

  it("a failed check says so and points at the copies", async () => {
    integrity = ["row 12 missing from index idx_watchlist_order"];
    renderIt();
    expect(await screen.findByText(/The database failed its check at launch \(row 12 missing/)).toBeInTheDocument();
  });

  it("restoring from a file asks Windows' picker", async () => {
    renderIt();
    fireEvent.click(await screen.findByRole("button", { name: "Restore from a file…" }));
    await waitFor(() => expect(commands.restoreBackup).toHaveBeenCalledWith(null));
  });
});
