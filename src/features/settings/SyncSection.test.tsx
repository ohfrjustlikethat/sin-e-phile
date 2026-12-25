import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { beforeEach, describe, expect, it, vi } from "vitest";

const ok = <T,>(data: T) => Promise.resolve({ status: "ok" as const, data });
const base = { client_id: null as string | null, signed_in: false, synced_at: null as string | null, moved: null as string | null, queued: 0, conflicts: [] as unknown[], unplaced: [] as unknown[], last_error: null as string | null };
let status = { ...base };
const commands = {
  traktStatus: vi.fn(() => ok(status)),
  setTraktClientId: vi.fn((id: string) => {
    status = { ...status, client_id: id };
    return ok(null);
  }),
  traktSignIn: vi.fn(() => ok({ user_code: "5A7B3C", verification_url: "https://trakt.tv/activate", expires_in: 600, interval: 1 })),
  traktPoll: vi.fn(() => {
    status = { ...status, signed_in: true };
    return ok("signed_in");
  }),
  traktSyncNow: vi.fn(() => ok(status)),
  traktSignOut: vi.fn(() => ok(null)),
  traktUseOther: vi.fn(() => ok(null)),
  traktKeep: vi.fn(() => ok(null)),
};
vi.mock("@/lib/ipc", () => ({ commands }));
const { SyncSection, movedLine } = await import("./SyncSection");

function renderIt() {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  return render(
    <QueryClientProvider client={client}>
      <SyncSection />
    </QueryClientProvider>,
  );
}

beforeEach(() => {
  vi.clearAllMocks();
  status = { ...base };
});

describe("Settings, Sync (Phase 20, 20.4)", () => {
  it("says what moved in words", () => {
    expect(movedLine('{"watches_in":3,"ratings_out":2,"removed_there":1,"error":null}')).toBe(
      "3 watches in, 2 ratings out, 1 removed on Trakt",
    );
    expect(movedLine('{"watches_in":0}')).toBe("nothing new either way");
  });

  it("without an app of the person's own: the steps, then the client id, then a code to approve", async () => {
    renderIt();
    expect(await screen.findByText(/make a new app/)).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Sign in with Trakt" })).not.toBeInTheDocument();
    fireEvent.change(screen.getByLabelText("Your Trakt app's client id"), { target: { value: " cid " } });
    fireEvent.click(screen.getByRole("button", { name: "Save" }));
    await waitFor(() => expect(commands.setTraktClientId).toHaveBeenCalledWith(" cid "));
    fireEvent.click(await screen.findByRole("button", { name: "Sign in with Trakt" }));
    expect(await screen.findByText("5A7B3C")).toBeInTheDocument();
    // Trakt is asked at its interval; approved, the page shows the signed-in state.
    await act(async () => {
      await new Promise((r) => setTimeout(r, 1_100));
    });
    await waitFor(() => expect(commands.traktPoll).toHaveBeenCalled());
    expect(await screen.findByRole("button", { name: "Sync now" })).toBeInTheDocument();
  });

  it("signed in: what moved, what waits, a conflict to choose, what waits to be placed", async () => {
    status = {
      ...base,
      client_id: "cid",
      signed_in: true,
      synced_at: "2026-12-25T10:00:00Z",
      moved: '{"watches_in":2}',
      queued: 1,
      conflicts: [{ id: 4, title: "Sunrise", kept: "9", other: "6", other_at: "2026-12-22T10:00:00Z", other_side: "here" }],
      unplaced: [{ title: "Unknown Film", year: 2030, kind: "watch" }],
      last_error: "Trakt answered 503; it is tried again later",
    };
    renderIt();
    expect(await screen.findByText(/2 watches in/)).toBeInTheDocument();
    expect(screen.getByText(/1 change waits to go to Trakt/)).toBeInTheDocument();
    expect(screen.getByText(/The last sync stopped: Trakt answered 503/)).toBeInTheDocument();
    expect(screen.getByText("Unknown Film (2030)")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Use 3 stars" }));
    await waitFor(() => expect(commands.traktUseOther).toHaveBeenCalledWith(4));
    fireEvent.click(screen.getByRole("button", { name: "Sync now" }));
    await waitFor(() => expect(commands.traktSyncNow).toHaveBeenCalled());
    fireEvent.click(screen.getByRole("checkbox"));
    fireEvent.click(screen.getByRole("button", { name: "Sign out" }));
    await waitFor(() => expect(commands.traktSignOut).toHaveBeenCalledWith(true));
  });
});
