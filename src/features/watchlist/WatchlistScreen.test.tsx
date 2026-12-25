import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { useUi } from "@/lib/store";

const ok = <T,>(data: T) => Promise.resolve({ status: "ok" as const, data });
const card = (id: number, title: string, year: number) => ({
  id, title, year, made_by: "F. W. Murnau", runtime_minutes: 94, note: null, progress: null, is_show: false, kind: "film" as const,
});
const entry = (c: ReturnType<typeof card>, extra: Partial<{ priority: number; note: string | null; tags: string[] }> = {}) => ({
  card: c, priority: 0, note: null, added_at: "2026-12-25 10:00:00", tags: [] as string[], ...extra,
});
const SUNRISE = card(7, "Sunrise", 1927);
const NOSFERATU = card(8, "Nosferatu", 1922);
const TABU = card(9, "Tabu", 1931);

// The Watchlist as the backend keeps it: a move is stored, so a refetch after it reads the new order.
let saved: ReturnType<typeof entry>[] = [];
const fresh = () => [entry(SUNRISE, { tags: ["noir"] }), entry(NOSFERATU), entry(TABU, { priority: 3, note: "with Mia" })];
const commands = {
  lists: vi.fn(() => ok([{ id: 4, name: "Silent", description: null, count: 1 }])),
  listEntries: vi.fn((list: number | null) => ok(list === null ? [...saved] : [entry(TABU)])),
  moveInList: vi.fn((_list: number | null, id: number, to: number) => {
    const it = saved.find((e) => e.card.id === id)!;
    saved = saved.filter((e) => e !== it);
    saved.splice(to, 0, it);
    return ok(null);
  }),
  setListEntry: vi.fn(() => ok(null)),
  setTitleTags: vi.fn(() => ok(null)),
  setWatchlisted: vi.fn(() => ok(null)),
  removeFromList: vi.fn(() => ok(true)),
  createList: vi.fn(() => ok(5)),
  renameList: vi.fn(() => ok(null)),
  deleteList: vi.fn(() => ok(null)),
  // Phase 20, 20.2: the smart views, as the backend chooses them.
  listViews: vi.fn((_list: number | null, mood: string | null) =>
    ok({
      available: [
        { id: 9, why: "here", streams: null, at: null, minutes: null, done_by: null, closeness: null },
        { id: 7, why: "sources", streams: 3, at: "2026-12-23T10:00:00Z", minutes: null, done_by: null, closeness: null },
      ],
      hard: [{ id: 8, why: "none_found", streams: null, at: "2026-12-12T10:00:00Z", minutes: null, done_by: null, closeness: null }],
      tonight: [{ id: 7, why: "fits", streams: null, at: null, minutes: 94, done_by: 22 * 60 + 40, closeness: null }],
      tonight_unknown: 1,
      tonight_limit: 120,
      tonight_ends: 23 * 60 + 30,
      mood: mood === "mood_tense" ? [{ id: 8, why: "mood", streams: null, at: null, minutes: null, done_by: null, closeness: 0.61 }] : null,
      newly: [],
      moods: [{ key: "mood_slow", title: "Slow and beautiful" }, { key: "mood_tense", title: "Tense, under 100 minutes" }],
    }),
  ),
  setTonightEnds: vi.fn(() => ok(null)),
  poster: vi.fn(() => ok(null)),
  artworkSettings: vi.fn(() => ok({ posters: false, tmdb: false })),
  libraryTitles: vi.fn(() => ok([])),
};
vi.mock("@/lib/ipc", () => ({ commands }));
const { WatchlistScreen } = await import("./WatchlistScreen");

function renderIt() {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  return render(
    <QueryClientProvider client={client}>
      <WatchlistScreen />
    </QueryClientProvider>,
  );
}

const order = () =>
  within(screen.getByRole("list", { name: /in order/ }))
    .getAllByRole("button", { name: /, \d+ of \d+(, picked up)?$/ })
    .map((b) => b.textContent);

beforeEach(() => {
  vi.clearAllMocks();
  saved = fresh();
});

describe("WatchlistScreen (Appendix F, I39; Phase 20, 20.1)", () => {
  it("lists what was saved in its order, says how many, and opens a title", async () => {
    renderIt();
    expect(await screen.findByText("Sunrise")).toBeInTheDocument();
    expect(order()).toEqual(["Sunrise", "Nosferatu", "Tabu"]);
    expect(screen.getByText(/3 titles/)).toBeInTheDocument();
    expect(screen.getByText(/with Mia/)).toBeInTheDocument();
    expect(screen.getByRole("img", { name: "Top priority" })).toBeInTheDocument();
    fireEvent.click(screen.getByText("Nosferatu"));
    expect(useUi.getState().detail).toBe(8);
  });

  it("with nothing saved, says how to save something rather than showing an empty page", async () => {
    commands.listEntries.mockImplementationOnce(() => ok([]));
    renderIt();
    expect(await screen.findByRole("heading", { name: "Nothing saved yet" })).toBeInTheDocument();
    expect(screen.getByText(/Add to watchlist/)).toBeInTheDocument();
  });

  it("Alt+Down moves a title one place, shown at once and stored", async () => {
    renderIt();
    const sunrise = await screen.findByRole("button", { name: "Sunrise, 1927, 1 of 3" });
    fireEvent.keyDown(sunrise, { key: "ArrowDown", altKey: true });
    await waitFor(() => expect(order()).toEqual(["Nosferatu", "Sunrise", "Tabu"]));
    await waitFor(() => expect(commands.moveInList).toHaveBeenCalledWith(null, 7, 1));
  });

  it("on a pad, X picks a line up, Up and Down move it, A puts it down without opening it; LB/RB stay the tabs", async () => {
    const { useUi } = await import("@/lib/store");
    const { moveHeld } = await import("@/lib/gamepad");
    useUi.setState({ detail: null });
    renderIt();
    const list = await screen.findByRole("list", { name: /in order/ });
    // Not a pad grid: the bumpers keep switching tabs on this page (a list that took them trapped the pad).
    expect(list).not.toHaveAttribute("data-pad-grid");
    const nosferatu = screen.getByRole("button", { name: "Nosferatu, 1922, 2 of 3" });
    nosferatu.focus();
    fireEvent.keyDown(nosferatu, { key: "ContextMenu" }); // the pad's X
    expect(screen.getByRole("button", { name: "Nosferatu, 1922, 2 of 3, picked up" })).toBe(document.activeElement);
    act(() => void moveHeld("down")); // the D-pad, as App sends it
    await waitFor(() => expect(commands.moveInList).toHaveBeenCalledWith(null, 8, 2));
    await waitFor(() => expect(order()).toEqual(["Sunrise", "Tabu", "Nosferatu"]));
    expect(moveHeld("left")).toBe(true); // held: Left goes nowhere
    fireEvent.click(document.activeElement as HTMLElement); // A
    expect(useUi.getState().detail).toBeNull();
    expect(screen.getByRole("button", { name: "Nosferatu, 1922, 3 of 3" })).toBeInTheDocument();
    expect(moveHeld("down")).toBe(false); // put down: the D-pad moves focus again
  });

  it("B puts a held line down and stays on the list", async () => {
    const { useUi } = await import("@/lib/store");
    renderIt();
    const sunrise = await screen.findByRole("button", { name: "Sunrise, 1927, 1 of 3" });
    fireEvent.keyDown(sunrise, { key: "ContextMenu" });
    expect(await screen.findByRole("button", { name: /picked up/ })).toBeInTheDocument();
    act(() => void useUi.getState().back());
    await waitFor(() => expect(screen.queryByRole("button", { name: /picked up/ })).not.toBeInTheDocument());
    expect(screen.getByRole("list", { name: /in order/ })).toBeInTheDocument();
  });

  it("a line dragged onto another takes its place", async () => {
    renderIt();
    await screen.findByText("Tabu");
    const rows = screen.getAllByRole("listitem");
    const data = { setData: vi.fn(), effectAllowed: "" };
    fireEvent.dragStart(rows[2]!, { dataTransfer: data });
    fireEvent.dragOver(rows[0]!, { dataTransfer: data });
    fireEvent.drop(rows[0]!, { dataTransfer: data });
    await waitFor(() => expect(order()).toEqual(["Tabu", "Sunrise", "Nosferatu"]));
    await waitFor(() => expect(commands.moveInList).toHaveBeenCalledWith(null, 9, 0));
  });

  it("Edit sets priority, a note and tags, parted by commas", async () => {
    renderIt();
    fireEvent.click(await screen.findByRole("button", { name: "Edit Nosferatu" }));
    const form = screen.getByRole("form", { name: "Edit Nosferatu" });
    fireEvent.click(within(form).getByRole("radio", { name: "Priority" }));
    fireEvent.change(within(form).getByLabelText("Note"), { target: { value: " at night " } });
    fireEvent.change(within(form).getByLabelText("Tags, parted by commas"), { target: { value: "noir, Noir,  silent ," } });
    fireEvent.click(within(form).getByRole("button", { name: "Save" }));
    await waitFor(() => expect(commands.setListEntry).toHaveBeenCalledWith(null, 8, 2, "at night"));
    expect(commands.setTitleTags).toHaveBeenCalledWith(8, ["noir", "silent"]);
  });

  it("a tag shows only its titles, and moving waits until every title shows", async () => {
    renderIt();
    fireEvent.click(await screen.findByRole("button", { name: "#noir" }));
    expect(order()).toEqual(["Sunrise"]);
    fireEvent.keyDown(screen.getByRole("button", { name: "Sunrise, 1927, 1 of 3" }), { key: "ArrowDown", altKey: true });
    expect(commands.moveInList).not.toHaveBeenCalled();
    expect(screen.getByText(/choose “Every title” to move lines/)).toBeInTheDocument();
  });

  it("Remove takes a title off the Watchlist with the Watchlist's own command", async () => {
    renderIt();
    fireEvent.click(await screen.findByRole("button", { name: "Remove Nosferatu" }));
    await waitFor(() => expect(commands.setWatchlisted).toHaveBeenCalledWith(8, false));
  });

  it("a named list opens from its tab, removes with its own command, and deletes only when asked twice", async () => {
    renderIt();
    fireEvent.click(await screen.findByRole("button", { name: /^Silent/ }));
    expect(await screen.findByRole("heading", { name: "Silent" })).toBeInTheDocument();
    expect(commands.listEntries).toHaveBeenCalledWith(4);
    fireEvent.click(screen.getByRole("button", { name: "Remove Tabu" }));
    await waitFor(() => expect(commands.removeFromList).toHaveBeenCalledWith(4, 9));
    fireEvent.click(screen.getByRole("button", { name: "Delete list" }));
    expect(commands.deleteList).not.toHaveBeenCalled();
    fireEvent.click(screen.getByRole("button", { name: /Delete “Silent”\?/ }));
    await waitFor(() => expect(commands.deleteList).toHaveBeenCalledWith(4));
  });

  it("New list makes one by its name", async () => {
    renderIt();
    fireEvent.click(await screen.findByRole("button", { name: "New list" }));
    fireEvent.change(screen.getByLabelText("A name for the list"), { target: { value: "Date night" } });
    fireEvent.click(screen.getByRole("button", { name: "Make it" }));
    await waitFor(() => expect(commands.createList).toHaveBeenCalledWith("Date night", null));
  });
});

describe("smart views (Phase 20, 20.2)", () => {
  it("each view says how many it holds; one shows its titles in its order, each with why, and moving waits", async () => {
    renderIt();
    const views = await screen.findByRole("group", { name: "Views" });
    const available = await within(views).findByRole("button", { name: "Available now, 2" });
    expect(within(views).getByRole("button", { name: "Hard to find, 1" })).toBeInTheDocument();
    expect(within(views).getByRole("button", { name: "Newly available, 0" })).toBeInTheDocument();
    fireEvent.click(available);
    expect(order()).toEqual(["Tabu", "Sunrise"]);
    expect(screen.getByText("On this PC")).toBeInTheDocument();
    expect(screen.getByText(/^3 copies found, /)).toBeInTheDocument();
    fireEvent.keyDown(screen.getByRole("button", { name: "Tabu, 1931, 3 of 3" }), { key: "ArrowDown", altKey: true });
    expect(commands.moveInList).not.toHaveBeenCalled();
    expect(screen.getByText(/choose “Your order” to move lines/)).toBeInTheDocument();
  });

  it("Short enough for tonight says the limit, what it leaves out, and when tonight ends, which can be changed", async () => {
    renderIt();
    fireEvent.click(await screen.findByRole("button", { name: /^Short enough for tonight/ }));
    expect(order()).toEqual(["Sunrise"]);
    expect(screen.getByText("94 min · done by 22:40")).toBeInTheDocument();
    expect(screen.getByText(/Up to 120 minutes now · 1 without a runtime is left out/)).toBeInTheDocument();
    fireEvent.change(screen.getByLabelText("Tonight ends at"), { target: { value: String(24 * 60 - 60) } });
    await waitFor(() => expect(commands.setTonightEnds).toHaveBeenCalledWith(23 * 60));
  });

  it("Matches your mood asks for the mood chosen, and says so when nothing is chosen yet", async () => {
    renderIt();
    fireEvent.click(await screen.findByRole("button", { name: "Matches your mood" }));
    expect(screen.getByText("Choose a mood above.")).toBeInTheDocument();
    fireEvent.click(await screen.findByRole("button", { name: "Tense, under 100 minutes" }));
    await waitFor(() => expect(commands.listViews).toHaveBeenLastCalledWith(null, "mood_tense", expect.any(Number)));
    expect(await screen.findByText("Close to “Tense, under 100 minutes”")).toBeInTheDocument();
    expect(order()).toEqual(["Nosferatu"]);
  });

  it("an empty view says why rather than showing nothing", async () => {
    renderIt();
    fireEvent.click(await screen.findByRole("button", { name: /^Newly available/ }));
    expect(screen.getByText("Nothing on this list has become available in the last two weeks.")).toBeInTheDocument();
  });
});
