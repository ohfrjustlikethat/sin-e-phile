import { act, fireEvent, render as rtlRender, screen, waitFor, within } from "@testing-library/react";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { SearchHit, SearchResponse, WorkCard, WorksFound } from "@/lib/ipc";
import { useUi } from "@/lib/store";

/** ADR-0030 layer 3 on the search screen: a miss is put to the sources after it shows. */

const ok = <T,>(data: T) => Promise.resolve({ status: "ok" as const, data });

const EMPTY: SearchResponse = {
  hits: [], searchable_titles: 900_000, catalogue_partial: false, semantic: true, ready: true, person: null,
};
const FOUND: SearchResponse = {
  ...EMPTY,
  hits: [{
    id: 9, title: "The Phantom Carriage", year: 1921, kind: "film", why: "exact_title",
    made_by: null, runtime_minutes: null, excerpt: null,
  }],
};

const commands = {
  search: vi.fn(),
  searchBackfill: vi.fn(),
  searchWorks: vi.fn((_: string) => ok({ works: [], meant: false } as WorksFound)),
  optionalAssets: vi.fn(() => Promise.resolve({ assets: [], outstanding_bytes: 0, complete: true, running: false })),
  // The result cards are Home's (round 9); no poster source here, so they are the lettered cards.
  artworkSettings: vi.fn(() => ok({ posters: false, tmdb: false })),
  poster: vi.fn(() => ok(null)),
  recordSignal: vi.fn(() => ok(null)),
  // Appendix F, I41: what plays free now.
  playableIds: vi.fn(() => ok([12])),
};
vi.mock("@/lib/ipc", () => ({ commands }));
const { SearchScreen, filmsFirst, personNote } = await import("./SearchScreen");
const { readingFirst } = await import("./ReadingResults");
const { useScrollMemory } = await import("@/lib/scrollMemory");

function render(ui: React.ReactElement) {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  return rtlRender(<QueryClientProvider client={client}>{ui}</QueryClientProvider>);
}

const hit = (id: number, title: string, kind: string, why: SearchHit["why"] = "keyword"): SearchHit => ({
  id, title, year: 1990, kind, why, made_by: null, runtime_minutes: null, excerpt: null,
});

describe("coming back to the results (Phase 25)", () => {
  function Main({ seq }: { seq: number }) {
    const page = seq === 1 ? "search|9" : "search|";
    const remember = useScrollMemory(page, seq);
    return <main ref={remember}>{seq === 1 ? <button type="button">Play</button> : <SearchScreen key={seq} />}</main>;
  }

  it("takes the focus to the result it was opened from, and the search key takes it to the field", async () => {
    commands.search.mockReturnValue(ok(FOUND));
    useUi.setState({ searchQuery: "phantom" });
    const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    const at = (seq: number) => <QueryClientProvider client={client}><Main seq={seq} /></QueryClientProvider>;
    const { rerender } = rtlRender(at(0));
    expect(screen.getByLabelText("Search the catalogue")).toHaveFocus();
    const result = () => screen.findByRole("button", { name: /^The Phantom Carriage/ });
    (await result()).focus();
    rerender(at(1));
    rerender(at(2));
    const back = await result();
    await waitFor(() => expect(back).toHaveFocus());
    act(() => useUi.getState().searchNow());
    rerender(at(3));
    const field = screen.getByLabelText<HTMLInputElement>("Search the catalogue");
    expect(field).toHaveFocus();
    // The last search is there to be typed over.
    expect([field.selectionStart, field.selectionEnd]).toEqual([0, "phantom".length]);
    useUi.setState({ searchQuery: "", tab: "home" });
  });
});

describe("SearchScreen backfill", () => {
  beforeEach(() => vi.clearAllMocks());

  it("shows the miss first, then asks the sources, then shows what one found", async () => {
    commands.search.mockReturnValueOnce(ok(EMPTY)).mockReturnValueOnce(ok(FOUND));
    let answer: (v: unknown) => void = () => {};
    commands.searchBackfill.mockReturnValueOnce(new Promise((r) => (answer = r)));

    render(<SearchScreen />);
    fireEvent.change(screen.getByLabelText("Search the catalogue"), {
      target: { value: "The Phantom Carriage" },
    });

    // The empty result is on screen BEFORE the sources have answered.
    expect(await screen.findByText("Not in the catalogue")).toBeInTheDocument();
    expect(commands.searchBackfill).toHaveBeenCalledWith("The Phantom Carriage");

    answer({ status: "ok", data: { id: 9, title: "The Phantom Carriage", year: 1921, found_by: "Internet Archive" } });
    expect(await screen.findByRole("status")).toHaveTextContent(
      "Not in the catalogue until now: Internet Archive has The Phantom Carriage (1921), so it has been added.",
    );
    expect(commands.search).toHaveBeenCalledTimes(2);
  });

  it("says nothing was found only once the sources have also said no", async () => {
    commands.search.mockReturnValue(ok(EMPTY));
    commands.searchBackfill.mockReturnValue(ok(null));
    render(<SearchScreen />);
    fireEvent.change(screen.getByLabelText("Search the catalogue"), { target: { value: "zzzz" } });
    await waitFor(() => expect(screen.getByText("Nothing found")).toBeInTheDocument());
    expect(screen.getByText(/none of your sources has it/)).toBeInTheDocument();
  });

  it("Down or Enter in the field goes to the first result, which opens its title", async () => {
    // Ranked a series first: the grid still starts with the film (round 9).
    commands.search.mockReturnValue(ok({ ...FOUND, hits: [hit(11, "Twin Peaks", "series"), hit(10, "Häxan", "film")] }));
    useUi.setState({ detail: null });
    render(<SearchScreen />);
    const field = screen.getByLabelText("Search the catalogue");
    fireEvent.change(field, { target: { value: "carriage" } });
    await screen.findByText("Häxan");
    fireEvent.keyDown(field, { key: "ArrowDown" });
    expect(document.activeElement).toHaveAccessibleName(/^Häxan/);
    field.focus();
    fireEvent.keyDown(field, { key: "Enter" });
    expect(document.activeElement).toHaveAccessibleName(/^Häxan/);
    fireEvent.click(document.activeElement!);
    expect(useUi.getState().detail).toBe(10);
  });

  it("keeps titles of the very name best known first, whatever kind they are", () => {
    const found = [
      hit(1, "One Piece", "anime_series", "exact_title"),
      hit(2, "One Piece", "film", "exact_title"),
      hit(3, "One Piece: Strong World", "series"),
      hit(4, "One Piece Film: Red", "film"),
    ];
    expect(filmsFirst(found).map((h) => h.id)).toEqual([1, 2, 4, 3]);
  });

  it("shows one grid, films first, each other kind marked (round 9)", async () => {
    commands.search.mockReturnValue(
      ok({
        ...FOUND,
        hits: [
          hit(1, "Twin Peaks", "series", "exact_title"),
          hit(2, "Fire Walk with Me", "film"),
          hit(3, "Perfect Blue", "anime_film", "semantic"),
          hit(4, "Lost Highway", "film", "fuzzy"),
        ],
      }),
    );
    render(<SearchScreen />);
    fireEvent.change(screen.getByLabelText("Search the catalogue"), { target: { value: "peaks" } });
    const grid = await screen.findByRole("list", { name: "Results" });
    const cards = [...grid.querySelectorAll("button")].map((b) => b.getAttribute("aria-label"));
    // The exact title first, though a series; then films first among the rest of each tier.
    expect(cards).toEqual([
      "Twin Peaks, 1990, Series",
      "Fire Walk with Me, 1990",
      "Lost Highway, 1990, close spelling",
      "Perfect Blue, 1990, Anime film, similar in meaning",
    ]);
    // No headings between kinds: one grid.
    expect(screen.queryByRole("heading", { level: 2 })).toBeNull();
  });

  it("does not ask the sources while the catalogue is still being built", async () => {
    commands.search.mockReturnValue(ok({ ...EMPTY, catalogue_partial: true }));
    render(<SearchScreen />);
    fireEvent.change(screen.getByLabelText("Search the catalogue"), { target: { value: "zzzz" } });
    expect(await screen.findByText("Still building the catalogue")).toBeInTheDocument();
    expect(commands.searchBackfill).not.toHaveBeenCalled();
  });

  it("puts films first among equally good matches, and never a film found by meaning above a series found by name", () => {
    const ordered = filmsFirst([
      hit(1, "a", "episode"),
      hit(2, "b", "film"),
      hit(3, "c", "series"),
      hit(4, "d", "film"),
      hit(5, "the series by name", "series", "keyword"),
      hit(6, "a film by meaning", "film", "semantic"),
    ]);
    // All but the last matched by their words: films (2, 4), then series in rank order (3, 5), then the episode;
    // the film found only by meaning comes after all of them.
    expect(ordered.map((h) => h.id)).toEqual([2, 4, 3, 5, 1, 6]);
  });

  it("keeps the engine's order between films and anime films, and between series and anime series", () => {
    const ordered = filmsFirst([
      hit(1, "an anime series", "anime_series", "semantic"),
      hit(2, "an anime film", "anime_film", "semantic"),
      hit(3, "a film", "film", "semantic"),
      hit(4, "a series", "series", "semantic"),
    ]);
    expect(ordered.map((h) => h.id)).toEqual([2, 3, 1, 4]);
  });

  it("offers search by meaning at the top of the empty page, with its size (round 8)", async () => {
    // The author's install: never downloaded, and the offer under the results went unseen.
    commands.optionalAssets.mockImplementation(() =>
      Promise.resolve({
        assets: [{ name: "Meaning index", purpose: "by meaning", bytes: 329_537_568, state: "absent", unusable_reason: null }],
        outstanding_bytes: 329_537_568, complete: false, running: false,
      } as never),
    );
    // The query is kept in the store between visits (Phase 16); this page is the empty one.
    useUi.setState({ searchQuery: "" });
    try {
      render(<SearchScreen />);
      expect(await screen.findByRole("region", { name: "Search by meaning" })).toBeInTheDocument();
      expect(screen.getByRole("button", { name: "Download 314 MB" })).toBeInTheDocument();
      expect(commands.search).not.toHaveBeenCalled();
    } finally {
      commands.optionalAssets.mockImplementation(() =>
        Promise.resolve({ assets: [], outstanding_bytes: 0, complete: true, running: false }),
      );
    }
  });
});

/** ADR-0057, the author: "i searched zendaya and it did not display a single movie of hers". */
describe("a person's name", () => {
  beforeEach(() => vi.clearAllMocks());

  it("shows their work, each card saying what they did in it", async () => {
    commands.search.mockReturnValue(
      ok({
        ...EMPTY,
        person: "Zendaya",
        hits: [hit(1, "Dune: Part Two", "film", "starring"), hit(2, "Euphoria", "series", "starring")],
      }),
    );
    useUi.setState({ searchQuery: "zendaya" });
    render(<SearchScreen />);
    expect(await screen.findByText("Dune: Part Two")).toBeInTheDocument();
    expect(screen.getAllByText("With Zendaya")).toHaveLength(2);
  });

  it("says directed and written too, and nothing without a person", () => {
    expect(personNote("directed", "Christopher Nolan")).toBe("Directed by Christopher Nolan");
    expect(personNote("written", "Charlie Kaufman")).toBe("Written by Charlie Kaufman");
    expect(personNote("keyword", "Zendaya")).toBeUndefined();
    expect(personNote("starring", null)).toBeUndefined();
  });

  it("puts a person's work after an exact title and before words that merely matched", () => {
    const order = filmsFirst([
      hit(1, "Zendaya Talks", "film", "keyword"),
      hit(2, "Challengers", "film", "starring"),
      hit(3, "Zendaya", "series", "exact_title"),
    ]).map((h) => h.id);
    expect(order).toEqual([3, 2, 1]);
  });
});


describe("SearchScreen's chips and examples (I34, I35)", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    useUi.setState({ searchQuery: "" });
  });

  it("offers example searches while nothing is typed, and one fills the field", async () => {
    commands.search.mockReturnValue(ok(FOUND));
    render(<SearchScreen />);
    const tries = screen.getByRole("region", { name: "Try" });
    fireEvent.click(within(tries).getByRole("button", { name: "like Wong Kar-wai but Korean" }));
    expect(screen.getByLabelText("Search the catalogue")).toHaveValue("like Wong Kar-wai but Korean");
    await waitFor(() => expect(commands.search).toHaveBeenCalled());
    expect(screen.queryByRole("region", { name: "Try" })).toBeNull();
  });

  it("numbers the results by their place, as a rail does, never 'Uncatalogued'", async () => {
    commands.search.mockReturnValue(ok({ ...FOUND, hits: [hit(11, "Twin Peaks", "series"), hit(12, "Häxan", "film")] }));
    render(<SearchScreen />);
    fireEvent.change(screen.getByLabelText("Search the catalogue"), { target: { value: "peaks" } });
    await screen.findByText("Häxan");
    expect(screen.getByText("№ 001")).toBeInTheDocument();
    expect(screen.getByText("№ 002")).toBeInTheDocument();
    expect(screen.queryByText("Uncatalogued")).toBeNull();
  });

  it("narrows the results to films, to series, or to a decade", async () => {
    const old = { ...hit(12, "Häxan", "film"), year: 1922 };
    commands.search.mockReturnValue(ok({ ...FOUND, hits: [hit(11, "Twin Peaks", "series"), old] }));
    render(<SearchScreen />);
    fireEvent.change(screen.getByLabelText("Search the catalogue"), { target: { value: "peaks" } });
    await screen.findByText("Häxan");
    const chips = screen.getByRole("group", { name: "Narrow the results" });
    fireEvent.click(within(chips).getByRole("button", { name: "Series" }));
    expect(screen.queryByText("Häxan")).toBeNull();
    expect(screen.getByText("Twin Peaks")).toBeInTheDocument();
    fireEvent.click(within(chips).getByRole("button", { name: "Series" }));
    fireEvent.click(within(chips).getByRole("button", { name: "1920s" }));
    expect(screen.queryByText("Twin Peaks")).toBeNull();
    expect(screen.getByText("Häxan")).toBeInTheDocument();
  });

  it("narrows the results to what plays free now, and says so on its tile (I41, I43)", async () => {
    const old = { ...hit(12, "Häxan", "film"), year: 1922 };
    commands.search.mockReturnValue(ok({ ...FOUND, hits: [hit(11, "Twin Peaks", "series"), old] }));
    render(<SearchScreen />);
    fireEvent.change(screen.getByLabelText("Search the catalogue"), { target: { value: "haxan" } });
    await screen.findByText("Häxan");
    await waitFor(() => expect(screen.getByText("Free to stream")).toBeInTheDocument());
    const chips = screen.getByRole("group", { name: "Narrow the results" });
    fireEvent.click(within(chips).getByRole("button", { name: "Playable now" }));
    expect(screen.queryByText("Twin Peaks")).toBeNull();
    expect(screen.getByText("Häxan")).toBeInTheDocument();
  });
});

describe("what there is to read (Phase 26)", () => {
  const work = (id: number, title: string, more: Partial<WorkCard> = {}): WorkCard => ({
    id, title, year: 1990, form: "manga", made_by: "Hana Mori", genres: [], cover: null, here: 0, note: null, progress: null, ...more,
  });
  const type = async (text: string) => {
    render(<SearchScreen />);
    fireEvent.change(screen.getByLabelText("Search the catalogue"), { target: { value: text } });
    await screen.findByRole("region", { name: "To read" });
  };
  const order = () => {
    const read = screen.getByRole("region", { name: "To read" });
    const watch = screen.getByRole("list", { name: "Results" });
    return read.compareDocumentPosition(watch) & Node.DOCUMENT_POSITION_FOLLOWING ? "read first" : "watch first";
  };
  beforeEach(() => {
    vi.clearAllMocks();
    useUi.setState({ searchQuery: "", detail: null });
    commands.search.mockReturnValue(ok({ ...FOUND, hits: [hit(9, "Lamps of the Harbour", "film", "keyword")] }));
  });

  it("goes under the films, unless something to read is what was meant", async () => {
    commands.searchWorks.mockReturnValue(ok({ works: [work(1, "Harbour Lights")], meant: false }));
    await type("harbour");
    expect(order()).toBe("watch first");
    expect(screen.getByText(/^2 results, 1 of them to read/)).toBeInTheDocument();
    // Down from the field is the first film.
    expect(document.getElementById("search-first-result")).toHaveAccessibleName(/^Lamps of the Harbour/);
  });

  it("goes first when a manga was asked for, and the field goes down to it", async () => {
    commands.searchWorks.mockReturnValue(ok({ works: [work(1, "Harbour Lights")], meant: true }));
    await type("manga about a harbour");
    expect(order()).toBe("read first");
    expect(document.getElementById("search-first-result")).toHaveAccessibleName(/^Harbour Lights/);
    fireEvent.click(screen.getByRole("button", { name: /^Harbour Lights/ }));
    expect(useUi.getState().detail).toBe(1);
  });

  it("is chosen by itself, and by its decade", async () => {
    const many = Array.from({ length: 20 }, (_, i) => work(i + 1, `Harbour ${i + 1}`, { year: i < 18 ? 1990 : 2004 }));
    commands.searchWorks.mockReturnValue(ok({ works: many, meant: false }));
    await type("harbour");
    const cards = () => within(screen.getByRole("region", { name: "To read" })).getAllByRole("listitem").length;
    expect(cards()).toBe(16);
    fireEvent.click(screen.getByRole("button", { name: "To read" }));
    expect(cards()).toBe(20);
    expect(screen.queryByRole("list", { name: "Results" })).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "Films" }));
    expect(screen.queryByRole("region", { name: "To read" })).toBeNull();
  });

  it("comes after the likeliest films when both are called what was typed, and the rest of the films after it", async () => {
    const films = Array.from({ length: 30 }, (_, i) => hit(100 + i, `Lamps ${i + 1}`, "film", i === 0 ? "exact_title" : "keyword"));
    commands.search.mockReturnValue(ok({ ...FOUND, hits: films }));
    const works = Array.from({ length: 12 }, (_, i) => work(i + 1, `Lamps, book ${i + 1}`));
    commands.searchWorks.mockReturnValue(ok({ works, meant: true }));
    await type("lamps");
    const count = (el: HTMLElement) => within(el).getAllByRole("listitem").length;
    const more = screen.getByRole("list", { name: "More results" });
    expect([count(screen.getByRole("list", { name: "Results" })), count(more)]).toEqual([16, 14]);
    const read = screen.getByRole("region", { name: "To read" });
    expect(count(read)).toBe(8);
    expect(order()).toBe("watch first");
    expect(read.compareDocumentPosition(more) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
  });

  it("is not in the way of the films when it cannot be asked", async () => {
    commands.searchWorks.mockRejectedValue(new Error("no list of works yet"));
    render(<SearchScreen />);
    fireEvent.change(screen.getByLabelText("Search the catalogue"), { target: { value: "lamps" } });
    expect(await screen.findByRole("button", { name: /^Lamps of the Harbour/ })).toBeInTheDocument();
    expect(screen.queryByRole("region", { name: "To read" })).toBeNull();
  });

  it("does not come before a film of just that name", () => {
    const found = { works: [work(1, "Heat")], meant: true };
    expect(readingFirst(found, [hit(9, "Heat", "film", "exact_title")])).toBe(false);
    expect(readingFirst(found, [hit(9, "Heat Wave", "film", "keyword")])).toBe(true);
    expect(readingFirst({ ...found, meant: false }, [])).toBe(true);
    expect(readingFirst(null, [])).toBe(false);
  });
});
