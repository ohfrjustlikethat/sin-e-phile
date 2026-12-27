import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { beforeEach, describe, expect, it, vi } from "vitest";

const ok = <T,>(data: T) => Promise.resolve({ status: "ok" as const, data });
const base = {
  client_id: null as string | null,
  comes_back_to: "https://service.example/pin",
  signed_in: false,
  name: null as string | null,
  synced_at: null as string | null,
  moved: null as string | null,
  conflicts: [] as unknown[],
  unplaced: [] as string[],
  last_error: null as string | null,
};
let status = { ...base };
const commands = {
  anilistStatus: vi.fn(() => ok(status)),
  openSignUp: vi.fn(() => ok(null)),
  openAnilistSignIn: vi.fn(() => ok(null)),
  anilistSignIn: vi.fn((token: string) => {
    if (token === "junk") return Promise.resolve({ status: "error" as const, error: "That is not AniList's token." });
    status = { ...status, signed_in: true, name: "reader" };
    return ok(status);
  }),
  anilistSyncNow: vi.fn(() => ok({ ...status, synced_at: "2026-12-27T12:00:00Z", moved: '{"read_out":1}' })),
  anilistSignOut: vi.fn(() => ok(null)),
  anilistSettle: vi.fn(() => ok(null)),
};
vi.mock("@/lib/ipc", () => ({ commands }));
const { AniListSync, readLine } = await import("./AniListSync");

function renderIt() {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  return render(
    <QueryClientProvider client={client}>
      <AniListSync />
    </QueryClientProvider>,
  );
}

beforeEach(() => {
  vi.clearAllMocks();
  status = { ...base };
});

describe("Settings, AniList (Phase 26)", () => {
  it("says what moved in words", () => {
    expect(readLine('{"read_in":2,"read_out":1,"added":3,"error":null}')).toBe(
      "2 read further on AniList, 1 sent to AniList, 3 new to your catalogue",
    );
    expect(readLine('{"read_in":0}')).toBe("nothing new either way");
  });

  it("the person's own app, their yes in the browser, and the token pasted back", async () => {
    renderIt();
    expect(await screen.findByText("https://service.example/pin")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Open AniList's Developer page" }));
    await waitFor(() => expect(commands.openSignUp).toHaveBeenCalledWith("anilist"));
    // The token is asked for once there is a page to have copied it from.
    expect(screen.queryByLabelText("Token")).not.toBeInTheDocument();
    fireEvent.change(screen.getByLabelText("Client ID"), { target: { value: "12345" } });
    fireEvent.click(screen.getByRole("button", { name: "Sign in on AniList" }));
    await waitFor(() => expect(commands.openAnilistSignIn).toHaveBeenCalledWith("12345"));
    fireEvent.change(await screen.findByLabelText("Token"), { target: { value: "junk" } });
    fireEvent.click(screen.getByRole("button", { name: "Finish" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("That is not AniList's token.");
    fireEvent.change(screen.getByLabelText("Token"), { target: { value: "aa.bb.cc" } });
    fireEvent.click(screen.getByRole("button", { name: "Finish" }));
    expect(await screen.findByText(/Signed in as reader. The first sync is under way/)).toBeInTheDocument();
  });

  it("signed in: what moved, a rating to settle, what was not found, and out again", async () => {
    status = {
      ...base,
      client_id: "12345",
      signed_in: true,
      name: "reader",
      synced_at: "2026-12-26T10:00:00Z",
      moved: '{"read_in":2}',
      conflicts: [{ id: 4, title: "Harbour Lights", kept: "9", other: "6", other_at: "2026-12-22T10:00:00Z", other_side: "service" }],
      unplaced: ["Night Ferry"],
      last_error: "AniList answered 503; it is tried again later",
    };
    renderIt();
    expect(await screen.findByText(/2 read further on AniList/)).toBeInTheDocument();
    expect(screen.getByText(/The last sync stopped: AniList answered 503/)).toBeInTheDocument();
    expect(screen.getByText("Night Ferry")).toBeInTheDocument();
    expect(screen.getByText(/AniList had 3 stars/)).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Use 3 stars" }));
    await waitFor(() => expect(commands.anilistSettle).toHaveBeenCalledWith(4, true));
    fireEvent.click(screen.getByRole("button", { name: /^Keep/ }));
    await waitFor(() => expect(commands.anilistSettle).toHaveBeenCalledWith(4, false));
    fireEvent.click(screen.getByRole("button", { name: "Sync now" }));
    expect(await screen.findByText(/1 sent to AniList/)).toBeInTheDocument();
    fireEvent.click(screen.getByRole("checkbox"));
    fireEvent.click(screen.getByRole("button", { name: "Sign out" }));
    await waitFor(() => expect(commands.anilistSignOut).toHaveBeenCalledWith(true));
  });
});
