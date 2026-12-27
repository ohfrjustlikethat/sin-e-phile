import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { useUi } from "@/lib/store";

const ok = <T,>(data: T) => Promise.resolve({ status: "ok" as const, data });
const card = (id: number, title: string, year: number) => ({ id, title, year, made_by: "Yasujirō Ozu", runtime_minutes: 136, note: null, progress: null, is_show: false, kind: "film" as const });
const STATS = {
  hours: 412.6,
  films: 230,
  episodes: 51,
  directors: [{ person_id: 10, name: "Yasujirō Ozu", films: 6 }],
  decades: [{ decade: 1950, titles: 40 }, { decade: 1960, titles: 20 }],
  year: {
    year: 2026, hours: 160.2, films: 74, episodes: 12, first_time: 61,
    by_month: [10, 4, 6, 5, 8, 7, 3, 5, 6, 7, 6, 7],
    top_genre: "Drama", top_country: "Japan",
    best: [{ card: card(1, "Tokyo Story", 1953), halves: 10 }],
    oldest: card(3, "Sunrise", 1927),
  },
  shelves: [{ resolution: "1080p", codec: "hevc", files: 120, bytes: 3.2 * 1024 ** 4, hours: 240 }],
};
const commands = {
  watchStats: vi.fn((_year: number) => ok(STATS)),
  saveShareCard: vi.fn(() => ok("D:/Pictures/sin-e-phile-2026-in-film.png")),
  showExport: vi.fn(() => ok(null)),
  profiles: vi.fn(() => ok([{ id: 1, name: "Ada", is_default: true, avatar_colour: null, is_kids: false, has_pin: false, active: true }])),
};
vi.mock("@/lib/ipc", () => ({ commands }));
vi.mock("./shareCard", async (orig) => ({ ...(await orig<typeof import("./shareCard")>()), render: vi.fn(async () => new Uint8Array([0x89, 80, 78, 71])) }));
const { StatsScreen } = await import("./StatsScreen");

function renderIt() {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  return render(
    <QueryClientProvider client={client}>
      <StatsScreen />
    </QueryClientProvider>,
  );
}

beforeEach(() => vi.clearAllMocks());

describe("Watch stats (Phase 20, ADR-0043; I32, I61)", () => {
  it("shows hours, films, the year in film, directors returned to, decades and what is on this PC", async () => {
    renderIt();
    expect(await screen.findByText("413")).toBeInTheDocument();
    expect(screen.getByText("230")).toBeInTheDocument();
    const year = screen.getByRole("region", { name: `${new Date().getFullYear()} in film` });
    expect(within(year).getByText(/74 films, 61 for the first time, in 160 hours, and 12 episodes\. Mostly drama, from Japan\. The oldest: Sunrise \(1927\)\./)).toBeInTheDocument();
    expect(within(year).getByRole("listitem", { name: "J: 10" })).toBeInTheDocument();
    expect(screen.getByText("6 films")).toBeInTheDocument();
    expect(screen.getByText("1950s")).toBeInTheDocument();
    expect(screen.getByText("3277 GB")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Yasujirō Ozu" }));
    expect(useUi.getState().detail).toBe(-10);
  });

  it("another year is asked for by its button", async () => {
    renderIt();
    const last = new Date().getFullYear() - 1;
    fireEvent.click(await screen.findByRole("button", { name: String(last) }));
    await waitFor(() => expect(commands.watchStats).toHaveBeenLastCalledWith(last));
  });

  it("shows somebody who only reads what they read, and no page of noughts", async () => {
    const read = { hours: 30.4, works: 4, parts: 41, year_parts: 12, makers: [{ name: "Junji Ito", works: 2 }] };
    const none = { hours: 0, films: 0, episodes: 0, directors: [], decades: [], shelves: [] };
    commands.watchStats.mockReturnValueOnce(ok({ ...STATS, ...none, read }) as never);
    renderIt();
    const reading = await screen.findByRole("region", { name: "Reading" });
    expect(within(reading).getByText("41")).toBeInTheDocument();
    expect(within(reading).getByText(/12 finished in \d{4}\. Most of it by Junji Ito \(2\)\./)).toBeInTheDocument();
    expect(screen.queryByText("Hours watched")).toBeNull();
    expect(screen.queryByRole("region", { name: "Decades" })).toBeNull();
    expect(screen.getByText(/No films or episodes on it yet/)).toBeInTheDocument();
  });

  it("saves the year as a card, and says where", async () => {
    renderIt();
    fireEvent.click(await screen.findByRole("button", { name: /^Save \d+ as a card$/ }));
    expect(await screen.findByRole("status")).toHaveTextContent("Saved to D:/Pictures/sin-e-phile-2026-in-film.png");
    expect(commands.saveShareCard).toHaveBeenCalledWith([0x89, 80, 78, 71], `${new Date().getFullYear()} in film`);
  });
});

describe("share card words (I61)", () => {
  it("a film with its rating, and a year in film", async () => {
    const { filmCard, yearCard } = await vi.importActual<typeof import("./shareCard")>("./shareCard");
    expect(filmCard({ title: "Tokyo Story", year: 1953, madeBy: "Yasujirō Ozu", halves: 9, name: "Ada" }).map((l) => l.text)).toEqual([
      "Ada's rating", "Tokyo Story", "Yasujirō Ozu · 1953", "★★★★½",
    ]);
    const y = yearCard({ name: "Ada", year: 2026, films: 74, firstTime: 61, hours: 160.2, topGenre: "Drama", best: ["Tokyo Story", "Ordet", "Sunrise", "Tabu"] });
    expect(y.map((l) => l.text)).toEqual([
      "Ada's 2026 in film", "74 films", "61 for the first time · 160 hours", "Mostly drama", "Rated highest", "Tokyo Story", "Ordet", "Sunrise",
    ]);
  });
});
