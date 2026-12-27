import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { useUi } from "@/lib/store";
import { usePlaybackChoice } from "@/lib/playbackChoice";

const ok = <T,>(data: T) => Promise.resolve({ status: "ok" as const, data });

const DETAIL = {
  id: 7, title: "Sunrise", year: 1927, kind: "film", runtime_minutes: 94,
  synopsis: "A married farmer falls under the spell of a woman from the city.",
  credits: [
    { person_id: 1, name: "F. W. Murnau", role: "director", character: null },
    { person_id: 2, name: "George O'Brien", role: "actor", character: "The Man" },
  ],
  rating: 8.1, votes: 60_000, genres: ["Drama", "Romance"], countries: ["United States"],
};

const NO_OFFERS = { languages: [], original_language: null, qualities: [], unmet: null, why: "", candidates: [] };
const PLAN = { title: "Sunrise", open: "https://films.example/s.mp4", start: null, from: "Internet Archive", offered: 3, why: "", candidates: [] };
const term = (name: string, value: number, weight: number, why: string) => ({ name, value, weight, why });
const RANKED = [
  {
    title: "Sunrise (1927)", from: "Internet Archive", transport: "http", quality: "720p", codec: "h264", total: 5.5, sunk: null, unmet: null,
    local: false, chosen: true,
    terms: [term("language", 1, 4, "en audio"), term("quality", 0.5, 3, "720p, below the 1080p this machine plays")],
    index: 0, hdr: false, size_bytes: 1_200_000_000, seeders: null, direct: true, audio: ["en"], subtitles: [], weak: null, downloadable: true,
  },
  {
    title: "Sunrise", from: "Your folder", transport: "local", quality: "1080p", codec: "unknown", total: -3, sunk: "not a video file (.exe)", unmet: null,
    local: true, chosen: false, terms: [term("encoding", -1, 1, "not a video file (.exe)"), term("quality", -0.67, 3, "x")],
    index: 1, hdr: false, size_bytes: null, seeders: null, direct: true, audio: [], subtitles: [], weak: null, downloadable: false,
  },
];

/** Three streams from two add-ons, as the streams panel shows them (Phase 16). */
const STREAMS = [
  {
    ...RANKED[0], title: "Sunrise.1927.1080p.BluRay.x265.HDR-GRP", from: "Torrents Add-on", transport: "torrent", quality: "1080p",
    codec: "h265", hdr: true, size_bytes: 2_254_857_830, seeders: 340, direct: false, audio: ["en", "de"], subtitles: ["fr"],
    index: 0, chosen: true,
  },
  {
    ...RANKED[0], title: "Sunrise 1927 720p", from: "Internet Archive", index: 1, chosen: false, size_bytes: 900_000_000,
  },
  {
    ...RANKED[0], title: "Sunrise.1927.2160p.WEB", from: "Torrents Add-on", transport: "torrent", quality: "4K", codec: "h264",
    hdr: false, seeders: 12, direct: false, audio: [], subtitles: [], index: 2, chosen: false,
    weak: "4K with 12 seeders: it needs 50 to stream smoothly",
  },
];

let resolvePlan: (v: unknown) => void = () => {};
/** The fake watchlist: whether the film on the page is saved. */
let saved = false;
const commands = {
  itemDetail: vi.fn(() => ok(DETAIL)),
  moreLikeThis: vi.fn((_id: number) => ok([] as unknown[])),
  // Appendix F, I80: none without a TMDB key.
  castPhotos: vi.fn((_id: number) => ok([] as { name: string; url: string }[])),
  // Appendix F, I15: none unless a test gives some.
  titleExtras: vi.fn((_id: number) => ok([] as { label: string; path: string }[])),
  // ADR-0069: nowhere unless a test names a place.
  titleElsewhere: vi.fn((_id: number) => ok([] as { name: string; terms: string; url: string; by: string | null }[])),
  openElsewhere: vi.fn((_url: string) => ok(null)),
  // No poster source unless a test chooses one (ADR-0048).
  artworkSettings: vi.fn(() => ok({ posters: false, tmdb: false })),
  poster: vi.fn((_id: number) => ok<string | null>(null)),
  backdrop: vi.fn((_id: number) => ok<string | null>(null)),
  preparePlay: vi.fn(() => new Promise((r) => (resolvePlan = r))),
  downloads: vi.fn(() => ok<unknown[]>([])),
  downloadTitle: vi.fn((_id: number, _tonight: boolean, _reason: string | null, _candidate: number | null) =>
    ok({ id: 1, media_item_id: 7, title: "Sunrise", state: "queued" }),
  ),
  playCandidate: vi.fn((_id: number, index: number) => ok(`http://127.0.0.1:9/stream/${index}`)),
  sourcesOverview: vi.fn(() =>
    ok({ sources: [{ name: "Internet Archive" }, { name: "Torrents Add-on" }], refused_addons: [] }),
  ),
  seriesDetail: vi.fn(() =>
    ok({ seasons: [{ number: 0, episodes: 1 }, { number: 1, episodes: 2 }, { number: 2, episodes: 1 }], next_airing: { episode: 7, airs_at: 4102444800 }, watched: 1, on_this_pc: 0, also_here: [] as { path: string; season: number | null; episode: number | null; title: string | null }[] }),
  ),
  // Phase 24: a show's episodes, read when its page is opened and it has none.
  findEpisodes: vi.fn((_series: number) => ok(0)),
  // Phase 24: a season fetched in one press, the next few kept, an episode at random.
  seasonFetch: vi.fn((_series: number) => Promise.resolve<unknown>(null)),
  downloadSeason: vi.fn((series: number, season: number | null, _audio: string | null, _preferred: string | null) =>
    ok({ series, season, asked: 2, done: 0, added: 0, missing: [], full: false, running: true, error: null }),
  ),
  keepNext: vi.fn((_series: number, _episodes: number, _audio: string | null, _preferred: string | null) => ok(null)),
  showFollowed: vi.fn((_id: number) => ok(false)),
  randomEpisode: vi.fn((_series: number, _after: number | null, _here: boolean) =>
    ok<unknown>({ id: 81, season: 2, episode: 1, title: "May the Giant Be with You", air_date: null, watched: false, on_this_pc: false }),
  ),
  titleWatched: vi.fn(() => ok(false)),
  titleWatchlisted: vi.fn(() => ok(saved)),
  setWatchlisted: vi.fn((_id: number, on: boolean) => {
    saved = on;
    return ok(null);
  }),
  setWatched: vi.fn((_scope: unknown, _watched: boolean) => ok(1)),
  seasonEpisodes: vi.fn((_id: number, season: number | null) =>
    ok(
      season === 1
        ? [{ id: 71, season: 1, episode: 1, title: "Pilot", air_date: "1990-04-08", watched: true, on_this_pc: false }, { id: 72, season: 1, episode: 2, title: "Traces to Nowhere", air_date: null, watched: false, on_this_pc: true }]
        : [{ id: 81, season: 2, episode: 1, title: "May the Giant Be with You", air_date: null, watched: false, on_this_pc: false }],
    ),
  ),
};
vi.mock("@/lib/ipc", () => ({ commands }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn(() => Promise.resolve(() => undefined)) }));
const { DetailScreen } = await import("./DetailScreen");

function renderIt() {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  return render(
    <QueryClientProvider client={client}>
      <DetailScreen />
    </QueryClientProvider>,
  );
}

describe("DetailScreen (SPEC.md Phase 8)", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    useUi.setState({ detail: 7, playing: null });
    usePlaybackChoice.setState({ audio: null, quality: null, preferred: null, details: false });
  });

  it("names where else it can be watched, once the sources have answered, and opens it in the browser (ADR-0069)", async () => {
    commands.titleElsewhere.mockImplementationOnce(() =>
      ok([{ name: "Example Plus", terms: "Subscription", url: "https://plus.example/title/1", by: "JustWatch" }]),
    );
    renderIt();
    await screen.findByRole("heading", { level: 1, name: "Sunrise" });
    expect(commands.titleElsewhere).not.toHaveBeenCalled();
    act(() => resolvePlan({ status: "error", error: "none of your sources has this" }));
    const places = await screen.findByRole("region", { name: "Where to watch" });
    expect(places).toHaveTextContent("Listed by JustWatch, through TMDB. Opens in your browser.");
    fireEvent.click(within(places).getByRole("button", { name: /Example Plus.*Subscription/ }));
    await waitFor(() => expect(commands.openElsewhere).toHaveBeenCalledWith("https://plus.example/title/1"));
  });

  it("says nothing of elsewhere when no add-on names a place", async () => {
    renderIt();
    await screen.findByRole("heading", { level: 1, name: "Sunrise" });
    act(() => resolvePlan({ status: "ok", data: PLAN }));
    await waitFor(() => expect(commands.titleElsewhere).toHaveBeenCalledWith(7));
    expect(screen.queryByRole("region", { name: "Where to watch" })).toBeNull();
  });

  it("with posters on, shows the title's still behind the top of the page and its poster on the right (round 9)", async () => {
    commands.artworkSettings.mockImplementation(() => ok({ posters: true, tmdb: false }));
    commands.poster.mockImplementation(() => ok("data:image/webp;base64,UE9TVEVS"));
    commands.backdrop.mockImplementation(() => ok("data:image/webp;base64,U1RJTEw="));
    try {
      const { container } = renderIt();
      await screen.findByRole("heading", { level: 1, name: "Sunrise" });
      await waitFor(() =>
        expect(container.querySelector("[data-backdrop] img")).toHaveAttribute("src", "data:image/webp;base64,U1RJTEw="),
      );
      await waitFor(() =>
        expect(container.querySelector("[data-title-poster] img")).toHaveAttribute("src", "data:image/webp;base64,UE9TVEVS"),
      );
      expect(commands.backdrop).toHaveBeenCalledWith(7);
    } finally {
      commands.artworkSettings.mockImplementation(() => ok({ posters: false, tmdb: false }));
      commands.poster.mockImplementation(() => ok(null));
      commands.backdrop.mockImplementation(() => ok(null));
    }
  });

  it("with a TMDB key, the leading players' photos stand beside their names; without one, none (I80)", async () => {
    const { container, unmount } = renderIt();
    const cast = await screen.findByRole("region", { name: "Cast" });
    await waitFor(() => expect(commands.castPhotos).toHaveBeenCalledWith(7));
    expect(cast.querySelector("[data-cast-photo]")).toBeNull();
    unmount();
    commands.castPhotos.mockImplementation(() => ok([{ name: "George O'Brien", url: "data:image/webp;base64,UklGRg==" }]));
    renderIt();
    const again = await screen.findByRole("region", { name: "Cast" });
    await waitFor(() => expect(again.querySelector("[data-cast-photo]")?.getAttribute("src")).toMatch(/^data:image/));
    expect(again.querySelector("[data-cast-photo]")?.closest("li")).toHaveTextContent("George O'Brien");
    commands.castPhotos.mockImplementation(() => ok([]));
    void container;
  });

  it("offers the extras found beside the film, and plays one as it is (I15)", async () => {
    commands.titleExtras.mockImplementation(() =>
      ok([{ label: "Making of Sunrise", path: "D:/Films/Sunrise/Extras/Making.of_Sunrise.mkv" }]),
    );
    useUi.setState({ playing: null });
    renderIt();
    const extras = await screen.findByRole("region", { name: "Extras" });
    fireEvent.click(within(extras).getByRole("button", { name: "Making of Sunrise" }));
    expect(useUi.getState().playing).toEqual({
      target: "D:/Films/Sunrise/Extras/Making.of_Sunrise.mkv",
      title: "Sunrise: Making of Sunrise",
      mediaItemId: null,
      start: null,
    });
    commands.titleExtras.mockImplementation(() => ok([]));
    useUi.setState({ playing: null });
  });

  it("without a poster source, the lettered card stands on the right and nothing is fetched", async () => {
    const { container } = renderIt();
    await screen.findByRole("heading", { level: 1, name: "Sunrise" });
    await waitFor(() => expect(commands.artworkSettings).toHaveBeenCalled());
    const aside = container.querySelector("[data-title-poster]")!;
    expect(aside).toHaveTextContent("Sunrise");
    expect(aside).toHaveTextContent("F. W. Murnau");
    expect(aside).toHaveTextContent("1927");
    expect(aside.querySelector("img")).toBeNull();
    expect(container.querySelector("[data-backdrop]")).toBeNull();
    expect(commands.poster).not.toHaveBeenCalled();
    expect(commands.backdrop).not.toHaveBeenCalled();
  });

  it("asks the sources the moment it opens, before Play is pressed", async () => {
    renderIt();
    expect(await screen.findByRole("heading", { level: 1, name: "Sunrise" })).toBeInTheDocument();
    expect(commands.preparePlay).toHaveBeenCalledWith(7, null, null, null);
    expect(screen.getByText("Asking your sources…")).toBeInTheDocument();
    // Focus is on Play from the start, or a pad's first press would go to the masthead.
    expect(screen.getByRole("button", { name: "Play" })).toHaveFocus();
  });

  it("Play pressed while the sources are asked plays once, as soon as one answers", async () => {
    renderIt();
    await screen.findByRole("heading", { level: 1, name: "Sunrise" });
    fireEvent.click(screen.getByRole("button", { name: "Play" }));
    expect(screen.getByText("Asking your sources… It plays as soon as one answers.")).toBeInTheDocument();
    expect(useUi.getState().playing).toBeNull();
    resolvePlan({ status: "ok", data: { title: "Sunrise", open: "https://films.example/s.mp4", start: 1200, from: "Internet Archive", offered: 3, ...NO_OFFERS } });
    await waitFor(() =>
      expect(useUi.getState().playing).toEqual({ target: "https://films.example/s.mp4", title: "Sunrise", mediaItemId: 7, start: 1200 }),
    );
    act(() => useUi.setState({ playing: null }));
    expect(useUi.getState().playing).toBeNull();
  });

  it("Play pressed while the sources are asked, and none has it, says so and plays nothing", async () => {
    renderIt();
    await screen.findByRole("heading", { level: 1, name: "Sunrise" });
    fireEvent.click(screen.getByRole("button", { name: "Play" }));
    resolvePlan({ status: "error", error: "none of your sources has this" });
    expect(await screen.findByText("none of your sources has this")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Play" })).toBeDisabled();
    expect(useUi.getState().playing).toBeNull();
  });

  it("offers to resume, says where from, and starts the player", async () => {
    renderIt();
    await screen.findByRole("heading", { level: 1, name: "Sunrise" });
    resolvePlan({ status: "ok", data: { title: "Sunrise", open: "https://films.example/s.mp4", start: 1200, from: "Internet Archive", offered: 3, ...NO_OFFERS } });
    const button = await screen.findByRole("button", { name: "Resume from 20:00" });
    expect(screen.getByText("From Internet Archive")).toBeInTheDocument();
    fireEvent.click(button);
    await waitFor(() =>
      expect(useUi.getState().playing).toEqual({ target: "https://films.example/s.mp4", title: "Sunrise", mediaItemId: 7, start: 1200 }),
    );
  });

  it("plays by itself when opened from Home's Play, once there is something to play (19.3)", async () => {
    useUi.setState({ detail: 7, playing: null, playOnOpen: 7 });
    renderIt();
    await screen.findByRole("heading", { level: 1, name: "Sunrise" });
    expect(useUi.getState().playing).toBeNull();
    resolvePlan({ status: "ok", data: { title: "Sunrise", open: "https://films.example/s.mp4", start: 1200, from: "Internet Archive", offered: 3, ...NO_OFFERS } });
    await waitFor(() =>
      expect(useUi.getState().playing).toEqual({ target: "https://films.example/s.mp4", title: "Sunrise", mediaItemId: 7, start: 1200 }),
    );
    expect(useUi.getState().playOnOpen).toBeNull();
  });

  it("plays nothing by itself when opened any other way", async () => {
    useUi.setState({ detail: 7, playing: null, playOnOpen: null });
    renderIt();
    await screen.findByRole("heading", { level: 1, name: "Sunrise" });
    resolvePlan({ status: "ok", data: { title: "Sunrise", open: "https://films.example/s.mp4", start: 1200, from: "Internet Archive", offered: 3, ...NO_OFFERS } });
    await screen.findByRole("button", { name: "Resume from 20:00" });
    expect(useUi.getState().playing).toBeNull();
  });

  it("offers to start over beside Resume, and only when there is a place to resume from", async () => {
    renderIt();
    await screen.findByRole("heading", { level: 1, name: "Sunrise" });
    resolvePlan({ status: "ok", data: { title: "Sunrise", open: "https://films.example/s.mp4", start: 1200, from: "Internet Archive", offered: 3, ...NO_OFFERS } });
    fireEvent.click(await screen.findByRole("button", { name: "Start over" }));
    await waitFor(() =>
      expect(useUi.getState().playing).toEqual({ target: "https://films.example/s.mp4", title: "Sunrise", mediaItemId: 7, start: null }),
    );
  });

  it("offers no Start over for a film that has not been started", async () => {
    renderIt();
    await screen.findByRole("heading", { level: 1, name: "Sunrise" });
    resolvePlan({ status: "ok", data: { ...PLAN, ...NO_OFFERS } });
    await screen.findByRole("button", { name: "Play" });
    expect(screen.queryByRole("button", { name: "Start over" })).not.toBeInTheDocument();
  });

  it("says why nothing can play", async () => {
    renderIt();
    await screen.findByRole("heading", { level: 1, name: "Sunrise" });
    resolvePlan({ status: "error", error: "none of your sources has this" });
    expect(await screen.findByText("none of your sources has this")).toBeInTheDocument();
    // Phase 16: said plainly, with the way to fix it one press away.
    expect(screen.getByText(/comes with no sources of its own/)).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Add a source" }));
    expect(useUi.getState().settingsOpen).toBe(true);
    expect(screen.getByRole("button", { name: "Play" })).toBeDisabled();
  });

  it("offers the languages and qualities the copies carry, original and dub told apart", async () => {
    renderIt();
    await screen.findByRole("heading", { level: 1, name: "Sunrise" });
    resolvePlan({
      status: "ok",
      data: { ...PLAN, languages: ["ja", "en"], original_language: "ja", qualities: ["full_hd", "hd"], unmet: null, candidates: STREAMS },
    });
    // Phase 16: the choices live at the top of the streams panel.
    fireEvent.click(await screen.findByRole("button", { name: "Streams · 3" }));
    const audio = await screen.findByRole("radiogroup", { name: "Audio" });
    expect(within(audio).getAllByRole("radio").map((b) => b.textContent)).toEqual([
      "Auto",
      "Japanese · original",
      "English · dub",
    ]);
    const quality = screen.getByRole("radiogroup", { name: "Quality" });
    expect(within(quality).getAllByRole("radio").map((b) => b.textContent)).toEqual(["Best", "1080p", "720p"]);
    expect(within(audio).getByRole("radio", { name: "Auto" })).toHaveAttribute("aria-checked", "true");

    fireEvent.click(within(audio).getByRole("radio", { name: "English · dub" }));
    expect(commands.preparePlay).toHaveBeenLastCalledWith(7, "en", null, null);
    expect(usePlaybackChoice.getState().audio).toBe("en");
    // While it re-plans, the panel stays, with the list it had: it does not vanish under the D-pad.
    expect(screen.getByRole("dialog", { name: "Streams" })).toBeInTheDocument();
    expect(screen.getByRole("radiogroup", { name: "Audio" })).toBeInTheDocument();
    // Closed before the new plan comes, focus goes back to its button, which can still take it.
    fireEvent.click(within(screen.getByRole("dialog", { name: "Streams" })).getByRole("button", { name: "Back to Sunrise" }));
    expect(screen.queryByRole("dialog", { name: "Streams" })).toBeNull();
    expect(screen.getByRole("button", { name: "Streams · 3" })).toHaveFocus();
  });

  it("says plainly when no copy has the chosen language", async () => {
    usePlaybackChoice.setState({ audio: "hi", quality: null });
    renderIt();
    await screen.findByRole("heading", { level: 1, name: "Sunrise" });
    expect(commands.preparePlay).toHaveBeenCalledWith(7, "hi", null, null);
    resolvePlan({
      status: "ok",
      data: { ...PLAN, languages: ["en"], qualities: [], unmet: "carries en, not hi", original_language: null, candidates: STREAMS },
    });
    expect(await screen.findByText("None of your sources has Hindi audio.")).toBeInTheDocument();
    // Still playable, and the choice stays visible (in Streams) so it can be changed.
    expect(screen.getByRole("button", { name: "Play" })).toBeEnabled();
    fireEvent.click(screen.getByRole("button", { name: "Streams · 3" }));
    expect(screen.getByRole("radio", { name: "Hindi" })).toHaveAttribute("aria-checked", "true");
  });

  it("says why this source, under Play", async () => {
    renderIt();
    await screen.findByRole("heading", { level: 1, name: "Sunrise" });
    resolvePlan({ status: "ok", data: { ...PLAN, ...NO_OFFERS, why: "1080p · plays everywhere · 120 seeders" } });
    expect(await screen.findByLabelText("Why this source")).toHaveTextContent("1080p · plays everywhere · 120 seeders");
  });

  it("Ctrl+Shift+S shows every source with the arithmetic of its score (E5)", async () => {
    renderIt();
    await screen.findByRole("heading", { level: 1, name: "Sunrise" });
    resolvePlan({ status: "ok", data: { ...PLAN, ...NO_OFFERS, candidates: RANKED } });
    await screen.findByText("From Internet Archive");
    expect(screen.queryByRole("region", { name: "Sources, ranked" })).not.toBeInTheDocument();

    fireEvent.keyDown(window, { key: "S", ctrlKey: true, shiftKey: true });
    const panel = await screen.findByRole("region", { name: "Sources, ranked" });
    const items = within(panel).getAllByRole("listitem");
    expect(items).toHaveLength(2);
    // Value × weight = points, and the points sum to the total the backend ranked by.
    const first = items[0]!;
    const points = [...first.querySelectorAll("[data-points]")].map((e) => e.textContent);
    expect(points).toEqual(["+4.00", "+1.50"]);
    expect(first.querySelector("[data-total]")).toHaveTextContent("+5.50");
    expect(first).toHaveTextContent("Plays");
    expect(items[1]).toHaveTextContent("Last: not a video file (.exe)");

    fireEvent.keyDown(window, { key: "S", ctrlKey: true, shiftKey: true });
    expect(screen.queryByRole("region", { name: "Sources, ranked" })).not.toBeInTheDocument();
  });

  it("the Settings switch keeps the panel on", async () => {
    usePlaybackChoice.setState({ details: true });
    renderIt();
    await screen.findByRole("heading", { level: 1, name: "Sunrise" });
    resolvePlan({ status: "ok", data: { ...PLAN, ...NO_OFFERS, candidates: RANKED } });
    expect(await screen.findByRole("region", { name: "Sources, ranked" })).toBeInTheDocument();
  });

  it("a series lists its seasons and episodes, says when the next airs, and asks no sources", async () => {
    commands.itemDetail.mockImplementationOnce(() => ok({ ...DETAIL, title: "Twin Peaks", kind: "series" }));
    renderIt();
    expect(await screen.findByText("Pilot")).toBeInTheDocument();
    expect(screen.getByLabelText("Next episode")).toHaveTextContent(/^Episode 7 airs/);
    expect(commands.preparePlay).not.toHaveBeenCalled();
    expect(screen.queryByRole("button", { name: "Play" })).not.toBeInTheDocument();
    // Season 1 first, not the specials; season 2 on choosing it.
    expect(commands.seasonEpisodes).toHaveBeenCalledWith(7, 1);
    fireEvent.click(screen.getByRole("radio", { name: "Season 2" }));
    expect(await screen.findByText("May the Giant Be with You")).toBeInTheDocument();
    fireEvent.click(screen.getByText("May the Giant Be with You"));
    expect(useUi.getState().detail).toBe(81);
  });

  it("a show started opens ready to resume its episode, on that episode's season (Phase 16, round 8)", async () => {
    commands.itemDetail.mockImplementationOnce(() => ok({ ...DETAIL, title: "Twin Peaks", kind: "series" }));
    commands.seriesDetail.mockImplementationOnce(() =>
      ok({
        seasons: [{ number: 1, episodes: 2 }, { number: 2, episodes: 1 }], next_airing: null as never, watched: 1,
        on_this_pc: 0, also_here: [],
        up_next: { id: 72, season: 1, episode: 2, line: "S1 E2 · Traces to Nowhere", progress: 0.03 },
      } as never),
    );
    renderIt();
    const resume = await screen.findByRole("button", { name: "Resume S1 E2" });
    expect(screen.getByText("S1 E2 · Traces to Nowhere")).toBeInTheDocument();
    // The list opens on that season, the episode marked.
    expect(commands.seasonEpisodes).toHaveBeenCalledWith(7, 1);
    expect(await screen.findByText("Resume", { selector: "span" })).toBeInTheDocument();
    await waitFor(() => expect(document.activeElement).toBe(resume));
    fireEvent.click(resume);
    expect(commands.preparePlay).toHaveBeenCalledWith(72, null, null, null);
    resolvePlan({ status: "ok", data: { ...PLAN, open: "https://films.example/tp-1-2.mp4", start: 76 } });
    await waitFor(() =>
      expect(useUi.getState().playing).toEqual({
        target: "https://films.example/tp-1-2.mp4", title: "Twin Peaks · S1 E2", mediaItemId: 72, start: 76,
      }),
    );
  });

  it("a show few people voted on has its episodes read when it is opened (Phase 24)", async () => {
    commands.itemDetail.mockImplementationOnce(() => ok({ ...DETAIL, title: "Decoy", kind: "series" }));
    commands.seriesDetail.mockImplementationOnce(() =>
      ok({ seasons: [], next_airing: null as never, watched: 0, on_this_pc: 0, also_here: [] }),
    );
    let found = (_: unknown) => {};
    commands.findEpisodes.mockImplementationOnce(() => new Promise((r) => (found = r)) as never);
    renderIt();
    expect(await screen.findByText("Reading its episodes from the catalogue…")).toBeInTheDocument();
    expect(commands.findEpisodes).toHaveBeenCalledWith(7);
    found({ status: "ok", data: 39 });
    expect(await screen.findByText("Pilot")).toBeInTheDocument();
    expect(screen.queryByText(/Reading its episodes/)).not.toBeInTheDocument();
    expect(commands.findEpisodes).toHaveBeenCalledTimes(1);
  });

  it("a show the catalogue has no episodes for says so, once it has looked (Phase 24)", async () => {
    commands.itemDetail.mockImplementationOnce(() => ok({ ...DETAIL, title: "Decoy", kind: "series" }));
    commands.seriesDetail.mockImplementationOnce(() =>
      ok({ seasons: [], next_airing: null as never, watched: 0, on_this_pc: 0, also_here: [] }),
    );
    renderIt();
    expect(await screen.findByText("The catalogue lists no episodes for this show yet.")).toBeInTheDocument();
  });

  it("a show not begun has its first episode to press, and says when nothing can play it (Phase 24)", async () => {
    commands.itemDetail.mockImplementationOnce(() => ok({ ...DETAIL, title: "Twin Peaks", kind: "series" }));
    commands.seriesDetail.mockImplementationOnce(() =>
      ok({
        seasons: [{ number: 1, episodes: 2, to_fetch: 0 }], next_airing: null as never, watched: 0, on_this_pc: 0,
        also_here: [], keep_next: 0, any_will_do: false,
        up_next: { id: 71, season: 1, episode: 1, line: "S1 E1", progress: null, begins: true },
      } as never),
    );
    renderIt();
    const start = await screen.findByRole("button", { name: "Play S1 E1" });
    expect(screen.getByText("The first one you haven't seen")).toBeInTheDocument();
    // Nothing of it is under way: no episode in the list is "up next".
    expect(screen.queryByText("Up next")).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Add a source" })).not.toBeInTheDocument();
    fireEvent.click(start);
    resolvePlan({ status: "error", error: "No source has this." });
    expect(await screen.findByText("No source has this.")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Add a source" })).toBeInTheDocument();
  });

  it("a season is fetched in one press, and says how it goes (Phase 24, I13)", async () => {
    const show = (toFetch: number, keep: number) =>
      ok({
        seasons: [{ number: 1, episodes: 2, to_fetch: toFetch }], next_airing: null as never, watched: 1, on_this_pc: 0,
        also_here: [], up_next: null, keep_next: keep, any_will_do: false,
      } as never);
    commands.itemDetail.mockImplementationOnce(() => ok({ ...DETAIL, title: "Twin Peaks", kind: "series" }));
    commands.seriesDetail.mockImplementationOnce(() => show(1, 0));
    usePlaybackChoice.setState({ audio: "en", preferred: "full_hd" });
    renderIt();
    // One of the two was seen: the other is what a press fetches.
    fireEvent.click(await screen.findByRole("button", { name: "Download the one you have not seen" }));
    await waitFor(() => expect(commands.downloadSeason).toHaveBeenCalledWith(7, 1, "en", "full_hd"));
    expect(await screen.findByText("Finding episode 1 of 2…")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /^Download the/ })).not.toBeInTheDocument();
    // Keeping the next few, from now on.
    commands.seriesDetail.mockImplementationOnce(() => show(1, 3));
    fireEvent.click(within(screen.getByRole("radiogroup", { name: "Keep here" })).getByRole("radio", { name: "The next 3" }));
    await waitFor(() => expect(commands.keepNext).toHaveBeenCalledWith(7, 3, "en", "full_hd"));
    expect(await screen.findByText(/The next 3 episodes are downloaded ahead of you/)).toBeInTheDocument();
    // A drama half seen is not shuffled.
    expect(screen.queryByRole("button", { name: "Random episode" })).not.toBeInTheDocument();
  });

  it("a show whose order does not matter plays any episode, from its start, and another after it (I12)", async () => {
    commands.itemDetail.mockImplementationOnce(() => ok({ ...DETAIL, title: "Twin Peaks", kind: "series" }));
    commands.seriesDetail.mockImplementationOnce(() =>
      ok({
        seasons: [{ number: 1, episodes: 2, to_fetch: 0 }], next_airing: null as never, watched: 0, on_this_pc: 0,
        also_here: [], up_next: null, keep_next: 0, any_will_do: true,
      } as never),
    );
    renderIt();
    fireEvent.click(await screen.findByRole("button", { name: "Random episode" }));
    await waitFor(() => expect(commands.preparePlay).toHaveBeenCalledWith(81, null, null, null));
    resolvePlan({ status: "ok", data: { ...PLAN, open: "https://films.example/tp-2-1.mp4", start: 900 } });
    await waitFor(() =>
      expect(useUi.getState().playing).toEqual({
        target: "https://films.example/tp-2-1.mp4", title: "Twin Peaks · S2 E1", mediaItemId: 81, start: null, shuffle: true,
      }),
    );
  });

  it("a random episode no source has gives way to one on this PC (I12)", async () => {
    commands.itemDetail.mockImplementationOnce(() => ok({ ...DETAIL, title: "Twin Peaks", kind: "series" }));
    commands.seriesDetail.mockImplementationOnce(() =>
      ok({
        seasons: [{ number: 1, episodes: 2, to_fetch: 0 }], next_airing: null as never, watched: 0, on_this_pc: 1,
        also_here: [], up_next: null, keep_next: 0, any_will_do: true,
      } as never),
    );
    renderIt();
    fireEvent.click(await screen.findByRole("button", { name: "Random episode" }));
    await waitFor(() => expect(commands.preparePlay).toHaveBeenCalledWith(81, null, null, null));
    commands.randomEpisode.mockImplementationOnce(() =>
      ok<unknown>({ id: 72, season: 1, episode: 2, title: "Traces to Nowhere", air_date: null, watched: false, on_this_pc: true }),
    );
    resolvePlan({ status: "error", error: "none of your sources has this" });
    await waitFor(() => expect(commands.preparePlay).toHaveBeenCalledWith(72, null, null, null));
    expect(commands.randomEpisode).toHaveBeenLastCalledWith(7, null, true);
    resolvePlan({ status: "ok", data: { ...PLAN, open: "D:/TV/tp-1-2.mkv", start: null } });
    await waitFor(() => expect(useUi.getState().playing?.mediaItemId).toBe(72));
  });

  it("a series says what is on this PC, and lists its own files the catalogue cannot place, in order", async () => {
    // Phase 16: the author's Twin Peaks, whose third season IMDb lists as another series.
    commands.itemDetail.mockImplementationOnce(() => ok({ ...DETAIL, title: "Twin Peaks", kind: "series" }));
    commands.seriesDetail.mockImplementationOnce(() =>
      ok({
        seasons: [{ number: 1, episodes: 2 }], next_airing: null as never, watched: 0, on_this_pc: 1,
        also_here: [
          { path: "D:/TV/Twin Peaks/Season 3/Twin Peaks - S03E01 - Part 1.mkv", season: 3, episode: 1, title: "Part 1" },
          { path: "D:/TV/Twin Peaks/Season 3/Twin Peaks - S03E02 - Part 2.mkv", season: 3, episode: 2, title: null },
        ],
      }),
    );
    renderIt();
    expect(await screen.findByLabelText("On this PC")).toHaveTextContent("3 episodes on this PC");
    const traces = (await screen.findByText("Traces to Nowhere")).closest("button") as HTMLElement;
    expect(traces).toHaveTextContent("On this PC");
    expect(screen.getByText("Pilot").closest("button")).not.toHaveTextContent("On this PC");
    const also = screen.getByRole("region", { name: "Also on this PC" });
    const rows = within(also).getAllByRole("button");
    expect(rows.map((r) => r.textContent)).toEqual(["S3 · E1Part 1Play", "S3 · E2Twin Peaks - S03E02 - Part 2Play"]);
    fireEvent.click(rows[1] as HTMLElement);
    expect(useUi.getState().playing?.target).toBe("D:/TV/Twin Peaks/Season 3/Twin Peaks - S03E02 - Part 2.mkv");
  });

  it("marks a film watched, and Resume no longer offers a place that is gone (Appendix F, I21)", async () => {
    renderIt();
    await screen.findByRole("heading", { level: 1, name: "Sunrise" });
    resolvePlan({ status: "ok", data: { title: "Sunrise", open: "https://films.example/s.mp4", start: 1200, from: "Internet Archive", offered: 3, ...NO_OFFERS } });
    await screen.findByRole("button", { name: "Resume from 20:00" });
    fireEvent.click(await screen.findByRole("button", { name: "Mark watched" }));
    await waitFor(() => expect(commands.setWatched).toHaveBeenCalledWith({ kind: "title", id: 7 }, true));
    expect(await screen.findByRole("button", { name: "Play" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Start over" })).not.toBeInTheDocument();
  });

  it("a film already watched offers the way back", async () => {
    commands.titleWatched.mockImplementationOnce(() => ok(true));
    renderIt();
    await screen.findByRole("heading", { level: 1, name: "Sunrise" });
    const watched = await screen.findByRole("button", { name: "Watched" });
    // Filled when on: pressed, so its state is said as well as shown.
    await waitFor(() => expect(watched).toHaveAttribute("aria-pressed", "true"));
    fireEvent.click(watched);
    await waitFor(() => expect(commands.setWatched).toHaveBeenCalledWith({ kind: "title", id: 7 }, false));
  });

  it("a film watched can be hidden from history, asked once more first (I59)", async () => {
    commands.titleWatched.mockImplementation(() => ok(true));
    (commands as Record<string, unknown>).hideFromHistory = vi.fn(() => ok(2));
    try {
      renderIt();
      const hide = await screen.findByRole("button", { name: "Hide from your history" });
      fireEvent.click(hide);
      expect((commands as unknown as { hideFromHistory: ReturnType<typeof vi.fn> }).hideFromHistory).not.toHaveBeenCalled();
      fireEvent.click(screen.getByRole("button", { name: /Hide it: its watches and place go/ }));
      await waitFor(() => expect((commands as unknown as { hideFromHistory: ReturnType<typeof vi.fn> }).hideFromHistory).toHaveBeenCalledWith(7));
    } finally {
      commands.titleWatched.mockImplementation(() => ok(false));
    }
  });

  it("a series says how much is seen, ticks watched episodes, and marks a season or the show", async () => {
    commands.itemDetail.mockImplementationOnce(() => ok({ ...DETAIL, title: "Twin Peaks", kind: "series" }));
    renderIt();
    const pilot = (await screen.findByText("Pilot")).closest("button")!;
    expect(within(pilot).getByText("Watched")).toBeInTheDocument();
    expect(within(screen.getByText("Traces to Nowhere").closest("button")!).queryByText("Watched")).not.toBeInTheDocument();
    expect(screen.getByLabelText("Watched")).toHaveTextContent("Seen 1 of 4");
    // One of season 1's two is seen, so the season is offered as watched, not as unwatched.
    fireEvent.click(screen.getByRole("button", { name: "Mark this season as watched" }));
    await waitFor(() => expect(commands.setWatched).toHaveBeenCalledWith({ kind: "season", series: 7, season: 1 }, true));
    fireEvent.click(screen.getByRole("button", { name: "Mark the whole show as watched" }));
    await waitFor(() => expect(commands.setWatched).toHaveBeenCalledWith({ kind: "series", id: 7 }, true));
  });

  it("saves a film to the watchlist and takes it off again (Appendix F, I39)", async () => {
    renderIt();
    await screen.findByRole("heading", { level: 1, name: "Sunrise" });
    fireEvent.click(await screen.findByRole("button", { name: "Watchlist" }));
    await waitFor(() => expect(commands.setWatchlisted).toHaveBeenCalledWith(7, true));
    const on = await screen.findByRole("button", { name: "On watchlist" });
    expect(on).toHaveAttribute("aria-pressed", "true");
    fireEvent.click(on);
    await waitFor(() => expect(commands.setWatchlisted).toHaveBeenCalledWith(7, false));
    expect(await screen.findByRole("button", { name: "Watchlist" })).toBeInTheDocument();
  });

  it("a series can be saved too", async () => {
    commands.itemDetail.mockImplementationOnce(() => ok({ ...DETAIL, title: "Twin Peaks", kind: "series" }));
    renderIt();
    await screen.findByText("Pilot");
    expect(await screen.findByRole("button", { name: "Watchlist" })).toBeInTheDocument();
  });

  describe("the title page's round buttons and streams (Phase 16)", () => {
    it("asks for the preferred quality from Settings", async () => {
      usePlaybackChoice.setState({ preferred: "full_hd" });
      renderIt();
      await screen.findByRole("heading", { level: 1, name: "Sunrise" });
      expect(commands.preparePlay).toHaveBeenCalledWith(7, null, null, "full_hd");
    });

    it("the round Download takes the best stream, then says how far it has got", async () => {
      renderIt();
      await screen.findByRole("heading", { level: 1, name: "Sunrise" });
      resolvePlan({ status: "ok", data: { ...PLAN, ...NO_OFFERS, candidates: STREAMS } });
      const download = await screen.findByRole("button", { name: "Download" });
      await waitFor(() => expect(download).toBeEnabled());
      commands.downloads.mockImplementation(() =>
        ok([{ download: { id: 1, media_item_id: 7, state: "active", done_bytes: 42, total_bytes: 100 }, speed: 1, peers: 3 }]),
      );
      fireEvent.click(download);
      await waitFor(() => expect(commands.downloadTitle).toHaveBeenCalledWith(7, false, null, null));
      const going = await screen.findByRole("button", { name: "Downloading 42%" });
      fireEvent.click(going);
      expect(useUi.getState().downloadsOpen).toBe(true);
      commands.downloads.mockImplementation(() => ok([]));
    });

    it("lists every stream by add-on in Settings' order, each with what it is", async () => {
      renderIt();
      await screen.findByRole("heading", { level: 1, name: "Sunrise" });
      resolvePlan({ status: "ok", data: { ...PLAN, ...NO_OFFERS, candidates: STREAMS } });
      fireEvent.click(await screen.findByRole("button", { name: "Streams · 3" }));
      const panel = await screen.findByRole("dialog", { name: "Streams" });
      await waitFor(() =>
        expect(within(panel).getAllByRole("region").map((r) => r.getAttribute("aria-label"))).toEqual([
          "Internet Archive",
          "Torrents Add-on",
        ]),
      );
      const torrents = within(panel).getByRole("region", { name: "Torrents Add-on" });
      const [best, thin] = within(torrents).getAllByRole("listitem");
      expect(best).toHaveTextContent("1080p");
      expect(best).toHaveTextContent("HDR");
      expect(best).toHaveTextContent("H265");
      expect(best).toHaveTextContent("340 seeders");
      expect(best).toHaveTextContent("Sunrise.1927.1080p.BluRay.x265.HDR-GRP");
      expect(best).toHaveTextContent("EN");
      expect(best).toHaveTextContent("FR");
      expect(thin).toHaveTextContent("4K with 12 seeders");
      expect(within(panel).getByRole("region", { name: "Internet Archive" })).toHaveTextContent("direct");
    });

    it("plays or downloads exactly the stream chosen in the panel", async () => {
      renderIt();
      await screen.findByRole("heading", { level: 1, name: "Sunrise" });
      resolvePlan({ status: "ok", data: { ...PLAN, ...NO_OFFERS, candidates: STREAMS } });
      fireEvent.click(await screen.findByRole("button", { name: "Streams · 3" }));
      const panel = await screen.findByRole("dialog", { name: "Streams" });
      fireEvent.click(within(panel).getByRole("button", { name: /^Download 4K from Torrents Add-on/ }));
      await waitFor(() => expect(commands.downloadTitle).toHaveBeenCalledWith(7, false, null, 2));
      fireEvent.click(within(panel).getByRole("button", { name: /^Play 1080p from Torrents Add-on/ }));
      await waitFor(() => expect(commands.playCandidate).toHaveBeenCalledWith(7, 0));
      await waitFor(() => expect(useUi.getState().playing?.target).toBe("http://127.0.0.1:9/stream/0"));
    });

    it("opens after Settings has listed the add-ons (the author's crash: one cache key, two shapes)", async () => {
      const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
      // What Settings' add-on list leaves in the cache under the same key.
      client.setQueryData(["sources"], { sources: [{ name: "Internet Archive" }, { name: "Torrents Add-on" }], refused_addons: [] });
      render(
        <QueryClientProvider client={client}>
          <DetailScreen />
        </QueryClientProvider>,
      );
      await screen.findByRole("heading", { level: 1, name: "Sunrise" });
      resolvePlan({ status: "ok", data: { ...PLAN, ...NO_OFFERS, candidates: STREAMS } });
      fireEvent.click(await screen.findByRole("button", { name: "Streams · 3" }));
      const panel = await screen.findByRole("dialog", { name: "Streams" });
      expect(within(panel).getAllByRole("region").map((r) => r.getAttribute("aria-label"))).toEqual([
        "Internet Archive",
        "Torrents Add-on",
      ]);
    });

    it("Escape (and the pad's B) closes the panel and leaves the title page where it is", async () => {
      // The app's one Back, as App wires it: the open panel is its first step (found by the pad audit,
      // where B closed the panel and also left the film's page).
      const { handleBack } = await import("@/app/backKey");
      useUi.getState().openDetail(7);
      const onKey = (e: KeyboardEvent) => void handleBack(e, false);
      window.addEventListener("keydown", onKey);
      try {
        renderIt();
        await screen.findByRole("heading", { level: 1, name: "Sunrise" });
        resolvePlan({ status: "ok", data: { ...PLAN, ...NO_OFFERS, candidates: STREAMS } });
        fireEvent.click(await screen.findByRole("button", { name: "Streams · 3" }));
        await screen.findByRole("dialog", { name: "Streams" });
        fireEvent.keyDown(window, { key: "Escape" });
        await waitFor(() => expect(screen.queryByRole("dialog", { name: "Streams" })).toBeNull());
        expect(useUi.getState().detail).toBe(7);
        expect(useUi.getState().panelBack).toBeNull();
      } finally {
        window.removeEventListener("keydown", onKey);
      }
    });
  });

  it("a name opens that person's page, and the facts column is never half empty (19.5, I46, I73)", async () => {
    useUi.setState({ detail: 7, trails: { ...useUi.getState().trails, home: [7] }, tab: "home" });
    renderIt();
    await screen.findByRole("heading", { level: 1, name: "Sunrise" });
    const facts = document.querySelector("[data-title-facts]")!;
    expect(facts.textContent).toContain("8.1 · 60,000 votes");
    expect(facts.textContent).toContain("Drama, Romance");
    expect(facts.textContent).toContain("United States");
    fireEvent.click(screen.getByRole("button", { name: "George O'Brien" }));
    expect(useUi.getState().detail).toBe(-2);
    expect(useUi.getState().personNames[2]).toBe("George O'Brien");
    expect(useUi.getState().back()).toBe(true);
    expect(useUi.getState().detail).toBe(7);
  });
});
