import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { useUi } from "@/lib/store";
import type { BrowseAsk, HomeCard } from "@/lib/ipc";

const ok = <T,>(data: T) => Promise.resolve({ status: "ok" as const, data });
const card = (id: number, title: string, year: number, kind: "film" | "series" = "film"): HomeCard => ({
  id, title, year, made_by: null, runtime_minutes: null, note: null, progress: null, is_show: kind === "series", kind,
});

/** A fake index: answers what the page asked, and remembers it. */
const page = (ask: BrowseAsk) => {
  const films = [card(3, "Heat", 1995), card(4, "Thief", 1981), card(5, "Manhunter", 1986)];
  const shows = [card(6, "Twin Peaks", 1990, "series")];
  let cards = ask.shows ? shows : films;
  if (ask.on_this_pc) cards = [];
  if (ask.genre === "Crime") cards = cards.slice(0, 2);
  const pages = ask.shows ? 1 : 3;
  return { cards, total: cards.length * pages, page: Math.min(ask.page, pages - 1), pages, letters: ["H", "M", "T"], focus: ask.letter ? 1 : null };
};
const commands = {
  continueWatching: vi.fn((_shows: boolean) => ok([] as HomeCard[])),
  browse: vi.fn((ask: BrowseAsk) => ok(page(ask))),
  browseFacets: vi.fn((_shows: boolean) =>
    ok({
      genres: [{ name: "Crime", count: 2 }, { name: "Drama", count: 1 }],
      decades: [{ name: "1980", count: 2 }, { name: "1990", count: 1 }],
      countries: [{ name: "United States", count: 3 }],
      movements: [],
    }),
  ),
  browseMakers: vi.fn((_prefix: string) => ok(["Michael Mann"])),
};
vi.mock("@/lib/ipc", () => ({ commands }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn(() => Promise.resolve(() => undefined)) }));
globalThis.ResizeObserver = class {
  observe() {}
  unobserve() {}
  disconnect() {}
} as unknown as typeof ResizeObserver;
const { LibraryShelf } = await import("./LibraryShelf");
const { EMPTY_FILTER } = await import("./BrowseIndex");

function renderIt(shows: boolean) {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  return render(
    <QueryClientProvider client={client}>
      <LibraryShelf shows={shows} />
    </QueryClientProvider>,
  );
}

const lastAsk = () => commands.browse.mock.calls.at(-1)![0];

/** Phase 19 (ADR-0058): Films and TV Shows are one index each, filtered, sorted and paged. */
describe("the Films and TV Shows index", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    useUi.setState({ detail: null, railOpen: null, browse: { films: EMPTY_FILTER, tv: EMPTY_FILTER } });
  });

  it("lists the catalogue most seen first, and a card opens its page", async () => {
    renderIt(false);
    const grid = await screen.findByRole("list", { name: "Films, page 1" });
    expect(within(grid).getByRole("button", { name: /^Heat/ })).toBeInTheDocument();
    expect(lastAsk()).toMatchObject({ shows: false, sort: "most_seen", page: 0, genre: null });
    expect(screen.getByText("Page 1 of 3")).toBeInTheDocument();
    fireEvent.click(within(grid).getByRole("button", { name: /^Thief/ }));
    expect(useUi.getState().detail).toBe(4);
  });

  it("TV Shows asks for shows", async () => {
    renderIt(true);
    expect(await screen.findByRole("button", { name: /^Twin Peaks/ })).toBeInTheDocument();
    expect(lastAsk().shows).toBe(true);
  });

  it("a filter narrows, shows as a chip, and the chip takes it off", async () => {
    renderIt(false);
    await screen.findByRole("list", { name: "Films, page 1" });
    fireEvent.click(within(screen.getByRole("region", { name: "Genre" })).getByRole("button", { name: /Crime/ }));
    await waitFor(() => expect(lastAsk().genre).toBe("Crime"));
    fireEvent.click(screen.getByRole("button", { name: "Remove Crime" }));
    await waitFor(() => expect(lastAsk().genre).toBeNull());
    fireEvent.click(screen.getByRole("button", { name: "1980s" }));
    await waitFor(() => expect(lastAsk().decade).toBe(1980));
    fireEvent.click(screen.getByRole("radio", { name: "A–Z" }));
    await waitFor(() => expect(lastAsk()).toMatchObject({ sort: "title", decade: 1980 }));
  });

  it("a director is typed, chosen from the names the index holds, and filters", async () => {
    renderIt(false);
    await screen.findByRole("list", { name: "Films, page 1" });
    fireEvent.change(screen.getByRole("textbox", { name: "A director's name" }), { target: { value: "mich" } });
    fireEvent.click(await screen.findByRole("button", { name: "Michael Mann" }));
    await waitFor(() => expect(lastAsk().maker).toBe("Michael Mann"));
  });

  it("pages by the pager, PageDown, and the pad's triggers; a letter jumps to where it starts", async () => {
    renderIt(false);
    const grid = await screen.findByRole("list", { name: "Films, page 1" });
    fireEvent.click(screen.getByRole("button", { name: "Next page →" }));
    await waitFor(() => expect(lastAsk().page).toBe(1));
    fireEvent.keyDown(await screen.findByRole("list", { name: "Films, page 2" }), { key: "PageDown" });
    await waitFor(() => expect(lastAsk().page).toBe(2));
    const last = await screen.findByRole("list", { name: "Films, page 3" });
    last.dispatchEvent(new CustomEvent("pad-jump", { detail: { by: "page", next: false } }));
    await waitFor(() => expect(lastAsk().page).toBe(1));
    fireEvent.click(screen.getByRole("button", { name: "Titles starting with M" }));
    await waitFor(() => expect(lastAsk().letter).toBe("M"));
    // The letter's page becomes the page, in A-to-Z order.
    await waitFor(() => expect(useUi.getState().browse.films.sort).toBe("title"));
    expect(grid).toBeDefined();
  });

  it("letters no title has are not offered", async () => {
    renderIt(false);
    await screen.findByRole("list", { name: "Films, page 1" });
    expect(screen.getByRole("button", { name: "Titles starting with H" })).toBeEnabled();
    expect(screen.getByRole("button", { name: "Titles starting with Q" })).toBeDisabled();
  });

  it("with nothing on this PC, says how to add a folder rather than showing an empty page", async () => {
    renderIt(false);
    await screen.findByRole("list", { name: "Films, page 1" });
    fireEvent.click(screen.getByRole("button", { name: "Only what is on this PC" }));
    expect(await screen.findByText(/No films on this PC yet/)).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Add a folder" })).toBeInTheDocument();
  });

  it("says plainly what the catalogue cannot filter by yet", async () => {
    renderIt(false);
    expect(await screen.findByText(/Language, collections, awards and curated lists/)).toBeInTheDocument();
  });

  it("while the index is still being built, says so", async () => {
    commands.browse.mockImplementationOnce(() => ok(null as unknown as ReturnType<typeof page>));
    renderIt(false);
    expect(await screen.findByText(/Preparing the index/)).toBeInTheDocument();
  });

  it("starts with Continue watching, of this page's kind only (round 8)", async () => {
    commands.continueWatching.mockImplementation((shows: boolean) =>
      ok(shows ? [{ ...card(94345, "Twin Peaks", 1990, "series"), note: "S2 E4 · next", progress: 0.4 }] : []),
    );
    renderIt(true);
    const going = await screen.findByRole("region", { name: "Continue watching" });
    expect(within(going).getByRole("button", { name: /^Twin Peaks/ })).toBeInTheDocument();
    expect(commands.continueWatching).toHaveBeenLastCalledWith(true);
    commands.continueWatching.mockImplementation(() => ok([] as HomeCard[]));
  });
});

describe("See all (E3)", () => {
  it("opens the index with the rail's filter, or the rail whole as a grid", () => {
    useUi.setState({ browse: { films: { ...EMPTY_FILTER, genre: "Drama" }, tv: EMPTY_FILTER }, railOpen: null });
    useUi.getState().seeAll({ key: "new", title: "New releases", items: [] });
    expect(useUi.getState().destination).toBe("films");
    expect(useUi.getState().browse.films).toMatchObject({ sort: "newest", genre: null });
    useUi.getState().seeAll({ key: "library", title: "Your library", items: [] }, true);
    expect(useUi.getState().destination).toBe("tv");
    expect(useUi.getState().browse.tv.on_this_pc).toBe(true);
    const taste = { key: "taste", title: "Where your taste points", items: [card(1, "Heat", 1995)] };
    useUi.getState().seeAll(taste);
    expect(useUi.getState().railOpen).toEqual(taste);
    expect(useUi.getState().back()).toBe(true);
    expect(useUi.getState().railOpen).toBeNull();
  });
});
