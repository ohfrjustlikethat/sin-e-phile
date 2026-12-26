import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { useUi } from "@/lib/store";
import { usePlaybackChoice } from "@/lib/playbackChoice";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import type { ReactElement } from "react";

const ok = <T,>(data: T) => Promise.resolve({ status: "ok" as const, data });

/** The fake profile's night mode. */
let night = false;
const commands = {
  playerOpen: vi.fn((_target: string, _start: number | null, _id: number | null) => ok(null)),
  playerClose: vi.fn(() => ok(null)),
  playerLayout: vi.fn(() => ok(null)),
  playerAction: vi.fn(() => ok(null)),
  playerCursor: vi.fn((_hidden: boolean) => ok(null)),
  playerPauseStill: vi.fn(() => ok("data:image/jpeg;base64,AAAA")),
  playerResumeVideo: vi.fn(() => ok(null)),
  savePosition: vi.fn(() => ok(null)),
  endViewing: vi.fn(() => ok(null)),
  traktScrobble: vi.fn(() => ok(null)),
  subtitleNudge: vi.fn((ms: number) => ok(ms * 3)),
  pauseDetails: vi.fn(() =>
    ok({
      cast: [{ person_id: 5, name: "Max Schreck", part: "Count Orlok" }],
      crew: [{ person_id: 6, name: "F. W. Murnau", part: "director" }],
      ratings: [{ source: "IMDb", score: 7.9, votes: 120000 }],
      more_like_this: [{ id: 9, title: "Vampyr", year: 1932, kind: "film", part: null }],
    }),
  ),
  filmography: vi.fn(() => ok([{ id: 11, title: "Faust", year: 1926, kind: "film", part: "Mephisto" }])),
  playerChapters: vi.fn(() => ok([] as { time: number | null; title: string | null }[])),
  episodeNeighbours: vi.fn(() =>
    ok({ previous: null, next: null } as { previous: unknown; next: unknown }),
  ),
  playerParts: vi.fn(() => ok([] as { kind: string; from: number; to: number | null; skip: string }[])),
  noteSkip: vi.fn(() => ok(null)),
  chooseSkip: vi.fn(() => ok(null)),
  prepareNext: vi.fn(() => ok({ title: "Next", open: "https://films.example/ready.mp4", start: null })),
  preparePlay: vi.fn(() => ok({ title: "Next", open: "https://films.example/next.mp4", start: null })),
  rateTitle: vi.fn(() => ok(null)),
  scrubThumbs: vi.fn(() => ok({ interval: 10, cols: 10, rows: 10, tile_width: 160, tile_height: 90, count: 1 })),
  scrubSheet: vi.fn(() => ok("data:image/jpeg;base64,AAAA")),
  playerStats: vi.fn(() => ok([{ name: "Decoder", value: "d3d11va" }, { name: "Dropped frames", value: "0" }])),
  titleRating: vi.fn(() => ok(null)),
  playerSoundRetry: vi.fn(() => ok(true)),
  nightMode: vi.fn(() => ok(night)),
  setNightMode: vi.fn((on: boolean) => {
    night = on;
    return ok(null);
  }),
  subtitleNext: vi.fn(() => ok({ language: "en", title: "beside the film" } as { language: string; title: string } | null)),
  downloadTitle: vi.fn(() => ok(null)),
  facesStatus: vi.fn(() => Promise.resolve({ allowed: false, ready: false, bytes: 38_928_942 })),
  facesWatch: vi.fn(() => ok(null)),
  facesOnScreen: vi.fn(() => ok([] as { person_id: number; face: string }[])),
};
vi.mock("@/lib/ipc", () => ({ commands }));
// Inert unless a test marks the page as inside Tauri.
const events = vi.hoisted(() => ({ on: {} as Record<string, (e: { payload: unknown }) => void> }));
vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn((name: string, cb: (e: { payload: unknown }) => void) => {
    events.on[name] = cb;
    return Promise.resolve(() => {});
  }),
}));
const fullscreen = vi.hoisted(() => vi.fn((_on: boolean) => Promise.resolve()));
vi.mock("@tauri-apps/api/window", () => ({
  getCurrentWindow: () => ({
    setFullscreen: fullscreen,
    isFullscreen: () => Promise.resolve(false),
    isMaximized: () => Promise.resolve(false),
  }),
}));
const { PlayerScreen: Bare } = await import("./PlayerScreen");
/** The player inside the query client the app gives it. */
// Fresh for each test (beforeEach), shared by a test's rerenders.
let client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
function PlayerScreen(): ReactElement {
  return (
    <QueryClientProvider client={client}>
      <Bare />
    </QueryClientProvider>
  );
}
function MiniPlayerScreen(): ReactElement {
  return (
    <QueryClientProvider client={client}>
      <Bare mini />
    </QueryClientProvider>
  );
}
const { sendPlayerIntent } = await import("./intentBus");
const { useEvening } = await import("./evening");

beforeAll(() => {
  globalThis.ResizeObserver = class {
    observe() {}
    unobserve() {}
    disconnect() {}
  } as unknown as typeof ResizeObserver;
});

describe("PlayerScreen (SPEC.md Phase 8)", () => {
  beforeEach(() => {
    client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    vi.clearAllMocks();
    useEvening.getState().begin();
    useEvening.getState().setSleep(null);
    useUi.setState({ playing: { target: "https://films.example/a.mp4", title: "Nosferatu", mediaItemId: 1, start: 42 } });
  });

  it("opens what was asked for, from where it was left", () => {
    render(<PlayerScreen />);
    expect(commands.playerOpen).toHaveBeenCalledWith("https://films.example/a.mp4", 42, 1);
  });

  it("says what is opening until the first frame, not a black screen", () => {
    render(<PlayerScreen />);
    expect(screen.getByText("Resuming from 0:42")).toBeInTheDocument();
    expect(screen.getByRole("heading", { name: "Nosferatu" })).toBeInTheDocument();
  });

  it("cuts both chrome panels out of the video while they show (ADR-0020)", () => {
    render(<PlayerScreen />);
    const calls = commands.playerLayout.mock.calls as unknown as unknown[][];
    const cutouts = calls.at(-1)?.[5] as unknown[];
    expect(cutouts).toHaveLength(2);
  });

  it("pauses into a still frame and resumes from it (ADR-0021)", async () => {
    render(<PlayerScreen />);
    fireEvent.keyDown(window, { key: " " });
    await waitFor(() => expect(commands.playerPauseStill).toHaveBeenCalled());
    expect(await screen.findByText(/Paused/)).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Resume" }));
    await waitFor(() => expect(commands.playerResumeVideo).toHaveBeenCalled());
  });

  it("maps the spec's keys and the controller's intents to actions", async () => {
    render(<PlayerScreen />);
    fireEvent.keyDown(window, { key: "l" });
    expect(commands.playerAction).toHaveBeenCalledWith({ kind: "seek_by", seconds: 10 });
    fireEvent.keyDown(window, { key: "." });
    expect(commands.playerAction).toHaveBeenCalledWith({ kind: "frame_step", forward: true });
    act(() => {
      sendPlayerIntent({ kind: "seek", seconds: -30 });
    });
    expect(commands.playerAction).toHaveBeenCalledWith({ kind: "seek_by", seconds: -30 });
  });

  it("saves the position it reached on the way out (Phase 8 E4), and the viewing (Phase 15)", async () => {
    events.on = {};
    const w = window as unknown as Record<string, unknown>;
    w.__TAURI_INTERNALS__ = {};
    try {
      const { unmount } = render(<PlayerScreen />);
      await waitFor(() => expect(events.on["player-state"]).toBeDefined());
      act(() =>
        events.on["player-state"]?.({
          payload: {
            position: 2712.4, duration: 5700, paused: false, buffered_until: null, volume: 100,
            muted: false, speed: 1, hwdec: null, ended: false, started: true, tracks: [],
          },
        }),
      );
      // Three seconds of playing, then two paused: only the playing counts (Phase 15).
      await act(async () => {
        await new Promise((r) => setTimeout(r, 3_100));
      });
      act(() =>
        events.on["player-state"]?.({
          payload: {
            position: 2715.4, duration: 5700, paused: true, buffered_until: null, volume: 100,
            muted: false, speed: 1, hwdec: null, ended: false, started: true, tracks: [],
          },
        }),
      );
      await act(async () => {
        await new Promise((r) => setTimeout(r, 2_100));
      });
      unmount();
      expect(commands.savePosition).toHaveBeenCalledWith(1, 2715.4, 5700);
      expect(commands.endViewing).toHaveBeenCalledWith(1, 3, 2715.4, 5700);
      // Phase 20 (sync rule 9): Trakt heard the start and the pause, each once, with the progress.
      expect(commands.traktScrobble.mock.calls).toEqual([
        [1, (2712.4 / 5700) * 100, "start"],
        [1, (2715.4 / 5700) * 100, "pause"],
      ]);
    } finally {
      delete w.__TAURI_INTERNALS__;
    }
    // Real seconds pass: the count is of seconds played, so the test waits for them.
  }, 10_000);

  it("a click on the picture pauses, and moving over it shows the controls (Phase 16)", async () => {
    events.on = {};
    const w = window as unknown as Record<string, unknown>;
    w.__TAURI_INTERNALS__ = {};
    try {
      render(<PlayerScreen />);
      await waitFor(() => expect(events.on["player-pointer"]).toBeDefined());
      act(() =>
        events.on["player-state"]?.({
          payload: {
            position: 60, duration: 5700, paused: false, buffered_until: null, volume: 100,
            muted: false, speed: 1, hwdec: null, ended: false, started: true, tracks: [],
          },
        }),
      );
      act(() => events.on["player-pointer"]?.({ payload: "click" }));
      await waitFor(() => expect(commands.playerPauseStill).toHaveBeenCalled());
      act(() => events.on["player-pointer"]?.({ payload: "move" }));
      expect(screen.getByRole("button", { name: "Mute" })).toBeInTheDocument();
      expect(screen.queryByText(/^Volume \d/)).toBeNull();
    } finally {
      delete w.__TAURI_INTERNALS__;
    }
  });

  it("the bars and the pointer hide after 3 s still; only a real movement brings them back (Phase 16)", async () => {
    vi.useFakeTimers();
    try {
      render(<PlayerScreen />);
      act(() => vi.advanceTimersByTime(100));
      const stage = screen.getByLabelText("Playing Nosferatu");
      fireEvent.mouseMove(stage, { screenX: 400, screenY: 300 });
      expect(screen.getByRole("button", { name: "Mute" })).toBeInTheDocument();
      act(() => vi.advanceTimersByTime(2900));
      expect(screen.getByRole("button", { name: "Mute" })).toBeInTheDocument();
      act(() => vi.advanceTimersByTime(200));
      expect(screen.queryByRole("button", { name: "Mute" })).toBeNull();
      expect(commands.playerCursor).toHaveBeenLastCalledWith(true);
      // What the page hears as the bars go from under a still pointer: not a movement.
      fireEvent.mouseMove(stage, { screenX: 400, screenY: 300 });
      expect(screen.queryByRole("button", { name: "Mute" })).toBeNull();
      fireEvent.mouseMove(stage, { screenX: 420, screenY: 300 });
      expect(screen.getByRole("button", { name: "Mute" })).toBeInTheDocument();
      expect(commands.playerCursor).toHaveBeenLastCalledWith(false);
    } finally {
      vi.useRealTimers();
    }
  });

  it("a click on the still picture plays again; two quick clicks also go full screen (Phase 16)", async () => {
    events.on = {};
    const w = window as unknown as Record<string, unknown>;
    w.__TAURI_INTERNALS__ = {};
    let clock = 1000;
    const now = vi.spyOn(performance, "now").mockImplementation(() => clock);
    const playing = {
      position: 60, duration: 5700, paused: false, buffered_until: null, volume: 100,
      muted: false, speed: 1, hwdec: null, ended: false, started: true, tracks: [],
    };
    try {
      render(<PlayerScreen />);
      await waitFor(() => expect(events.on["player-pointer"]).toBeDefined());
      act(() => events.on["player-state"]?.({ payload: playing }));

      // One click on the film pauses it; a click on the still, a second later, plays it.
      act(() => events.on["player-pointer"]?.({ payload: "click" }));
      await waitFor(() => expect(commands.playerPauseStill).toHaveBeenCalledTimes(1));
      clock += 1000;
      fireEvent.click(await screen.findByTestId("pause-picture"));
      await waitFor(() => expect(commands.playerResumeVideo).toHaveBeenCalledTimes(1));
      expect(fullscreen).not.toHaveBeenCalled();

      // Two clicks 200 ms apart: paused and played again, and full screen.
      clock += 2000;
      act(() => events.on["player-pointer"]?.({ payload: "click" }));
      await waitFor(() => expect(commands.playerPauseStill).toHaveBeenCalledTimes(2));
      clock += 200;
      fireEvent.click(await screen.findByTestId("pause-picture"));
      await waitFor(() => expect(commands.playerResumeVideo).toHaveBeenCalledTimes(2));
      await waitFor(() => expect(fullscreen).toHaveBeenCalledWith(true));
    } finally {
      now.mockRestore();
      delete w.__TAURI_INTERNALS__;
    }
  });

  it("the wheel is volume, over the picture and over the page (I14)", async () => {
    const playing = {
      position: 60, duration: 5700, paused: false, buffered_until: null, volume: 100,
      muted: false, speed: 1, hwdec: null, ended: false, started: true, tracks: [],
    };
    render(<PlayerScreen />);
    await waitFor(() => expect(events.on["player-pointer"]).toBeDefined());
    act(() => events.on["player-state"]?.({ payload: playing }));
    const volumes = () =>
      commands.playerAction.mock.calls
        .map((c) => (c as unknown[])[0] as { kind: string })
        .filter((a) => a.kind === "volume");
    act(() => events.on["player-pointer"]?.({ payload: "wheel-up" }));
    await waitFor(() => expect(volumes().at(-1)).toEqual({ kind: "volume", percent: 105 }));
    act(() => events.on["player-pointer"]?.({ payload: "wheel-down" }));
    await waitFor(() => expect(volumes().at(-1)).toEqual({ kind: "volume", percent: 95 }));
    fireEvent.wheel(screen.getByLabelText(/^Playing /), { deltaY: -100 });
    await waitFor(() => expect(volumes()).toHaveLength(3));
    expect(volumes().at(-1)).toEqual({ kind: "volume", percent: 105 });
  });

  it("leaves on Escape and closes the player", async () => {
    const { unmount } = render(<PlayerScreen />);
    fireEvent.keyDown(window, { key: "Escape" });
    // Leaving first takes the frame on screen, to shrink it into its tile (ADR-0044, E11).
    await waitFor(() => expect(useUi.getState().playing).toBeNull());
    unmount();
    expect(commands.playerClose).toHaveBeenCalled();
  });

  it("says so when no copy would start, after trying them all (Phase 9)", async () => {
    const w = window as unknown as { __TAURI_INTERNALS__?: object };
    w.__TAURI_INTERNALS__ = {};
    try {
      render(<PlayerScreen />);
      await waitFor(() => expect(events.on["player-failed"]).toBeDefined());
      act(() => events.on["player-failed"]?.({ payload: "no copy would start: echo: did not load: 404" }));
      expect(await screen.findByText("no copy would start: echo: did not load: 404")).toBeInTheDocument();
      expect(screen.queryByText("Resuming from 0:42")).not.toBeInTheDocument();
    } finally {
      delete w.__TAURI_INTERNALS__;
    }
  });

  it("a busy sound device is said, shown beside the time, and tried again from the menu (I20)", async () => {
    const w = window as unknown as { __TAURI_INTERNALS__?: object };
    w.__TAURI_INTERNALS__ = {};
    try {
      render(<PlayerScreen />);
      await waitFor(() => expect(events.on["player-sound-busy"]).toBeDefined());
      act(() => events.on["player-sound-busy"]?.({ payload: true }));
      expect(await screen.findByText("No sound")).toBeInTheDocument();
      act(() => void sendPlayerIntent({ kind: "player_menu" }));
      const retry = await screen.findByRole("button", { name: "Try sound again" });
      await waitFor(() => expect(retry).toHaveFocus());
      fireEvent.click(retry);
      expect(commands.playerSoundRetry).toHaveBeenCalled();
      await waitFor(() => expect(screen.queryByText("No sound")).not.toBeInTheDocument());
      // A film whose device is free says nothing.
      act(() => events.on["player-sound-busy"]?.({ payload: false }));
      expect(screen.queryByText("No sound")).not.toBeInTheDocument();
    } finally {
      delete w.__TAURI_INTERNALS__;
    }
  });

  it("a film with no subtitles leads somewhere without a pad: Find more in its menu, More in the bar, and O (D100)", async () => {
    render(<PlayerScreen />);
    const panel = () => screen.queryByRole("dialog", { name: "Player menu" });
    fireEvent.click(await screen.findByRole("button", { name: "Subtitles" }));
    fireEvent.click(await screen.findByRole("menuitem", { name: "Find more…" }));
    expect(panel()).toBeInTheDocument();
    expect(screen.queryByRole("menuitem", { name: "Find more…" })).not.toBeInTheDocument();
    expect(await screen.findByRole("button", { name: /Find subtitles/ })).toBeInTheDocument();
    fireEvent.keyDown(window, { key: "Escape" });
    await waitFor(() => expect(panel()).not.toBeInTheDocument());
    fireEvent.click(screen.getByRole("button", { name: "More" }));
    expect(panel()).toBeInTheDocument();
    fireEvent.keyDown(window, { key: "o" });
    await waitFor(() => expect(panel()).not.toBeInTheDocument());
  });

  it("G nudges the subtitles and says where they are now (Phase 10)", async () => {
    render(<PlayerScreen />);
    fireEvent.keyDown(window, { key: "g" });
    expect(commands.subtitleNudge).toHaveBeenCalledWith(-100);
    expect(await screen.findByText("Subtitles −0.3 s")).toBeInTheDocument();
  });

  it("the pause panel shows who is in it and who made it, before the still arrives (Phase 11)", async () => {
    commands.playerPauseStill.mockImplementationOnce(() => new Promise(() => {}));
    render(<PlayerScreen />);
    await waitFor(() => expect(commands.pauseDetails).toHaveBeenCalledWith(1));
    fireEvent.keyDown(window, { key: " " });
    // No still yet: the overlay is already there.
    const panel = await screen.findByRole("complementary", { name: "About this film" });
    expect(panel).toHaveTextContent("Max Schreck");
    expect(panel).toHaveTextContent("Count Orlok");
    expect(panel).toHaveTextContent("Directed by F. W. Murnau");
    expect(panel).toHaveTextContent("IMDb 7.9");
    expect(panel).toHaveTextContent("Vampyr");
  });

  it("paused, the pad's D-pad and A are the pause screen's, and B steps back inside it first (ADR-0043)", async () => {
    commands.playerAction.mockClear();
    commands.playerClose.mockClear();
    render(<PlayerScreen />);
    await waitFor(() => expect(commands.pauseDetails).toHaveBeenCalledWith(1));
    // Playing, the D-pad is the film's.
    act(() => void expect(sendPlayerIntent({ kind: "seek", seconds: 10 }, "dpad")).toBe(true));
    act(() => void sendPlayerIntent({ kind: "toggle_pause" }, "a"));
    const cast = await screen.findByRole("region", { name: "Cast" });
    commands.playerAction.mockClear();
    // Paused, it is declined, so focus moves; A too, so it presses what has focus.
    act(() => {
      expect(sendPlayerIntent({ kind: "seek", seconds: 10 }, "dpad")).toBe(false);
      expect(sendPlayerIntent({ kind: "volume", delta: -5 }, "dpad")).toBe(false);
      expect(sendPlayerIntent({ kind: "toggle_pause" }, "a")).toBe(false);
    });
    expect(commands.playerAction).not.toHaveBeenCalled();
    fireEvent.click(within(cast).getByRole("button", { name: /Max Schreck/ }));
    const back = await screen.findByRole("button", { name: "← Cast" });
    expect(back).toHaveFocus();
    act(() => void sendPlayerIntent({ kind: "back" }));
    await waitFor(() => expect(screen.getByRole("button", { name: /Max Schreck/ })).toHaveFocus());
    expect(commands.playerClose).not.toHaveBeenCalled();
    // A media key still resumes, whatever has focus.
    act(() => void expect(sendPlayerIntent({ kind: "toggle_pause" })).toBe(true));
    await waitFor(() => expect(screen.queryByRole("dialog", { name: "Paused" })).toBeNull());
  });

  describe("who is on screen (Phase 23)", () => {
    const FACE = "data:image/jpeg;base64,RkFDRQ==";
    const here = (allowed: boolean, ready: boolean) =>
      commands.facesStatus.mockImplementation(() => Promise.resolve({ allowed, ready, bytes: 38_928_942 }));
    const w = window as unknown as Record<string, unknown>;
    // The film open and running, as the backend says it.
    const playing = async () => {
      events.on = {};
      w.__TAURI_INTERNALS__ = {};
      render(<PlayerScreen />);
      await waitFor(() => expect(events.on["player-state"]).toBeDefined());
      await waitFor(() => expect(commands.pauseDetails).toHaveBeenCalledWith(1));
      act(() =>
        events.on["player-state"]?.({
          payload: {
            position: 600, duration: 5700, paused: false, buffered_until: null, volume: 100,
            muted: false, speed: 1, hwdec: null, ended: false, started: true, tracks: [],
          },
        }),
      );
      await act(async () => {});
    };
    afterEach(() => {
      delete w.__TAURI_INTERNALS__;
      here(false, false);
      commands.facesOnScreen.mockImplementation(() => ok([]));
    });

    it("names the actor in the paused frame above the whole cast, by the part they play", async () => {
      here(true, true);
      commands.facesOnScreen.mockImplementation(() => ok([{ person_id: 5, face: FACE }]));
      await playing();
      await waitFor(() => expect(commands.facesWatch).toHaveBeenCalledWith(1));
      fireEvent.keyDown(window, { key: " " });
      const seen = await screen.findByRole("region", { name: "On screen" });
      expect(commands.facesOnScreen).toHaveBeenCalledWith(1, "data:image/jpeg;base64,AAAA");
      expect(seen).toHaveTextContent("Max Schreck");
      expect(seen).toHaveTextContent("Count Orlok");
      expect(seen.querySelector("img")).toHaveAttribute("src", FACE);
      // The cast is still there, whole.
      expect(screen.getByRole("region", { name: "Cast" })).toHaveTextContent("Max Schreck");
    });

    it("says nothing of someone who is not in the film's cast", async () => {
      here(true, true);
      commands.facesOnScreen.mockImplementation(() => ok([{ person_id: 999, face: FACE }]));
      await playing();
      fireEvent.keyDown(window, { key: " " });
      await waitFor(() => expect(commands.facesOnScreen).toHaveBeenCalled());
      await act(async () => {});
      expect(screen.queryByRole("region", { name: "On screen" })).toBeNull();
    });

    it("an answer that comes after the film plays on is dropped", async () => {
      here(true, true);
      let answer: (v: { status: "ok"; data: { person_id: number; face: string }[] }) => void = () => {};
      commands.facesOnScreen.mockImplementationOnce(() => new Promise((r) => (answer = r)));
      await playing();
      await waitFor(() => expect(commands.facesWatch).toHaveBeenCalled());
      fireEvent.keyDown(window, { key: " " });
      await waitFor(() => expect(commands.facesOnScreen).toHaveBeenCalledTimes(1));
      fireEvent.click(screen.getByRole("button", { name: "Resume" }));
      await act(async () => answer({ status: "ok", data: [{ person_id: 5, face: FACE }] }));
      // Paused again on another frame, in which no one is known.
      fireEvent.keyDown(window, { key: " " });
      await waitFor(() => expect(commands.facesOnScreen).toHaveBeenCalledTimes(2));
      await act(async () => {});
      expect(screen.queryByRole("region", { name: "On screen" })).toBeNull();
    });

    it.each([
      ["a slower PC", false, false],
      ["a PC without the models", true, false],
    ])("on %s nothing is asked, and the cast panel is the whole panel (E4, E5)", async (_what, allowed, ready) => {
      here(allowed, ready);
      await playing();
      fireEvent.keyDown(window, { key: " " });
      const panel = await screen.findByRole("complementary", { name: "About this film" });
      await act(async () => {});
      expect(panel).toHaveTextContent("Count Orlok");
      expect(panel).not.toHaveTextContent(/on screen/i);
      expect(commands.facesWatch).not.toHaveBeenCalled();
      expect(commands.facesOnScreen).not.toHaveBeenCalled();
    });
  });

  it("an episode pauses on its show's name, season, episode and what is next (Phase 16, round 8)", async () => {
    useUi.setState({ playing: { target: "https://films.example/tp.mp4", title: "Episode #1.2", mediaItemId: 72, start: null } });
    commands.pauseDetails.mockImplementationOnce(() =>
      ok({
        show: { id: 70, title: "Twin Peaks", season: 1, episode: 2, episode_title: "Traces to Nowhere" },
        cast: [{ person_id: 5, name: "Kyle MacLachlan", part: "Dale Cooper" }],
        crew: [], ratings: [], more_like_this: [],
      } as never),
    );
    commands.episodeNeighbours.mockImplementationOnce(() =>
      ok({ previous: null, next: { id: 73, season: 1, episode: 3, title: "Episode #1.3", air_date: null, watched: false, on_this_pc: false } }),
    );
    render(<PlayerScreen />);
    await waitFor(() => expect(commands.pauseDetails).toHaveBeenCalledWith(72));
    fireEvent.keyDown(window, { key: " " });
    const paused = await screen.findByRole("dialog", { name: "Paused" });
    expect(await within(paused).findByRole("heading", { name: "Twin Peaks" })).toBeInTheDocument();
    expect(within(paused).getByText("Season 1 · Episode 2 — Traces to Nowhere")).toBeInTheDocument();
    expect(within(paused).getByText("Next: S1 E3")).toBeInTheDocument();
    expect(within(paused).getByRole("complementary", { name: "About this show" })).toHaveTextContent("Kyle MacLachlan");
    expect(screen.queryByText("Episode #1.2")).toBeNull();
  });

  it("a file the catalogue does not know pauses without an empty panel (Phase 11 E5 run)", async () => {
    useUi.setState({ playing: { target: "C:/films/Garden.mkv", title: "Garden", mediaItemId: null, start: null } });
    render(<PlayerScreen />);
    fireEvent.keyDown(window, { key: " " });
    expect(await screen.findByRole("dialog", { name: "Paused" })).toHaveTextContent("Garden");
    expect(screen.queryByRole("complementary", { name: "About this film" })).toBeNull();
    expect(commands.pauseDetails).not.toHaveBeenCalled();
  });

  it("a cast member opens their films, and a film leaves the player for its page", async () => {
    render(<PlayerScreen />);
    await waitFor(() => expect(commands.pauseDetails).toHaveBeenCalled());
    fireEvent.keyDown(window, { key: " " });
    fireEvent.click(await screen.findByRole("button", { name: /Max Schreck/ }));
    expect(commands.filmography).toHaveBeenCalledWith(5);
    fireEvent.click(await screen.findByRole("button", { name: /Faust/ }));
    expect(useUi.getState().playing).toBeNull();
    expect(useUi.getState().detail).toBe(11);
  });

  const NEXT = { id: 42, season: 1, episode: 2, title: "Traces to Nowhere", air_date: null };
  const STATE = {
    position: 0, duration: 1440, paused: false, buffered_until: null, volume: 100, muted: false, speed: 1,
    hwdec: null, ended: false, started: true, chapter: null, tracks: [], stall: null,
  } as {
    position: number; duration: number; paused: boolean; buffered_until: number | null; volume: number; muted: boolean;
    speed: number; hwdec: null; ended: boolean; started: boolean; chapter: null; tracks: []; stall: object | null;
  };
  async function inTauri(run: () => Promise<void>) {
    const w = window as unknown as Record<string, unknown>;
    w.__TAURI_INTERNALS__ = {};
    try {
      await run();
    } finally {
      delete w.__TAURI_INTERNALS__;
    }
  }

  it("a long subtitle list keeps within the window and scrolls (the author, 2026-11-21)", async () => {
    const tracks = Array.from({ length: 40 }, (_, i) => ({
      id: i + 1, kind: "sub", lang: "en", title: `Subtitles ${i + 1}`, selected: false,
    }));
    await inTauri(async () => {
      render(<PlayerScreen />);
      await waitFor(() => expect(events.on["player-state"]).toBeDefined());
      act(() => events.on["player-state"]?.({ payload: { ...STATE, tracks } }));
      fireEvent.click(await screen.findByRole("button", { name: "Subtitles" }));
      const menu = screen.getByRole("menu", { name: "Subtitles" });
      expect(menu.querySelectorAll('[role="menuitem"]')).toHaveLength(42);
      expect(menu.className).toMatch(/max-h-\[60vh\]/);
      expect(menu.className).toMatch(/overflow-y-auto/);
    });
  });

  it("in a film the bumpers move by chapter, and say where they went (Phase 16)", async () => {
    commands.playerChapters.mockImplementation(() =>
      ok([{ time: 0, title: "Opening" }, { time: 600, title: "The city" }, { time: 1500, title: null }]),
    );
    await inTauri(async () => {
      render(<PlayerScreen />);
      await waitFor(() => expect(events.on["player-state"]).toBeDefined());
      act(() => events.on["player-state"]?.({ payload: { ...STATE, duration: 5640, position: 30 } }));
      await waitFor(() => expect(commands.playerChapters).toHaveBeenCalled());
      await waitFor(() => {
        act(() => void sendPlayerIntent({ kind: "episode", next: true }));
        expect(commands.playerAction).toHaveBeenCalledWith({ kind: "seek_to", seconds: 600 });
      });
      expect(await screen.findByText("Chapter: The city")).toBeInTheDocument();
      // Thirty seconds in, back restarts the opening chapter.
      act(() => void sendPlayerIntent({ kind: "episode", next: false }));
      expect(commands.playerAction).toHaveBeenCalledWith({ kind: "seek_to", seconds: 0 });
    });
    commands.playerChapters.mockImplementation(() => ok([]));
  });

  it("N plays the next episode (Phase 11)", async () => {
    commands.episodeNeighbours.mockImplementation(() => ok({ previous: null, next: NEXT }));
    render(<PlayerScreen />);
    await waitFor(() => expect(commands.episodeNeighbours).toHaveBeenCalledWith(1, false, false));
    await waitFor(() => {
      fireEvent.keyDown(window, { key: "n" });
      expect(commands.preparePlay).toHaveBeenCalledWith(42, null, null, null);
    });
    await waitFor(() => expect(useUi.getState().playing?.mediaItemId).toBe(42));
    commands.episodeNeighbours.mockImplementation(() => ok({ previous: null, next: null }));
  });

  it("offers the next episode in the last 30 s; B says not now, A plays it", async () => {
    commands.episodeNeighbours.mockImplementation(() => ok({ previous: null, next: NEXT }));
    usePlaybackChoice.setState({ autoplay: false });
    await inTauri(async () => {
      render(<PlayerScreen />);
      await waitFor(() => expect(events.on["player-state"]).toBeDefined());
      await waitFor(() => expect(commands.episodeNeighbours).toHaveBeenCalled());
      act(() => events.on["player-state"]?.({ payload: { ...STATE, position: 1300 } }));
      expect(screen.queryByRole("dialog", { name: "Next episode" })).not.toBeInTheDocument();
      act(() => events.on["player-state"]?.({ payload: { ...STATE, position: 1415 } }));
      expect(await screen.findByRole("dialog", { name: "Next episode" })).toHaveTextContent("Traces to Nowhere");
      // Autoplay off: no countdown, so nothing plays by itself.
      expect(screen.getByRole("button", { name: "Play" })).toBeInTheDocument();
      expect(screen.queryByText(/Play in/)).not.toBeInTheDocument();
      fireEvent.keyDown(window, { key: "Escape" });
      expect(screen.queryByRole("dialog", { name: "Next episode" })).not.toBeInTheDocument();
      // B dismisses the card; it does not leave the player.
      expect(useUi.getState().playing).not.toBeNull();
    });
    usePlaybackChoice.setState({ autoplay: true });
    commands.episodeNeighbours.mockImplementation(() => ok({ previous: null, next: null }));
  });

  it("autoplay plays the next episode when the countdown ends", async () => {
    commands.episodeNeighbours.mockImplementation(() => ok({ previous: null, next: NEXT }));
    await inTauri(async () => {
      render(<PlayerScreen />);
      await waitFor(() => expect(events.on["player-state"]).toBeDefined());
      await waitFor(() => expect(commands.episodeNeighbours).toHaveBeenCalled());
      report({ position: 1430 });
      // Nothing says where the credits start, so the next one waits for the end: the story is never cut.
      expect(await screen.findByRole("dialog", { name: "Next episode" })).toHaveTextContent("Play in 10");
      report({ position: 1438.5 });
      expect(screen.getByRole("dialog", { name: "Next episode" })).toHaveTextContent("Play in 2");
      expect(useUi.getState().playing?.mediaItemId).toBe(1);
      report({ position: 1440, ended: true });
      await waitFor(() => expect(useUi.getState().playing?.mediaItemId).toBe(42));
    });
    commands.episodeNeighbours.mockImplementation(() => ok({ previous: null, next: null }));
  });

  /** Every player command's order, for what must not happen between two episodes. */
  const report = (state: Partial<typeof STATE> & { open?: number }) =>
    act(() => events.on["player-state"]?.({ payload: { ...STATE, ...state } }));
  const partsAre = (...parts: { kind: string; from: number; to: number | null; skip: string }[]) =>
    commands.playerParts.mockImplementation(() => ok(parts));

  it("makes the next episode ready before the credits, and goes on to it in the same player (Phase 24)", async () => {
    commands.episodeNeighbours.mockImplementation(() => ok({ previous: null, next: NEXT }));
    partsAre({ kind: "credits", from: 1350, to: null, skip: "ask" });
    await inTauri(async () => {
      render(<PlayerScreen />);
      await waitFor(() => expect(events.on["player-state"]).toBeDefined());
      await waitFor(() => expect(commands.episodeNeighbours).toHaveBeenCalled());
      report({ position: 1000, buffered_until: 1300, open: 1 });
      await waitFor(() => expect(commands.playerParts).toHaveBeenCalled());
      expect(commands.prepareNext).not.toHaveBeenCalled();
      report({ position: 1240, buffered_until: 1440, open: 1 });
      await waitFor(() => expect(commands.prepareNext).toHaveBeenCalledWith(42, null, null, null));
      // The credits: ten seconds of them, and then the next.
      report({ position: 1351, open: 1 });
      expect(await screen.findByRole("dialog", { name: "Next episode" })).toHaveTextContent("Play in 10");
      report({ position: 1361.2, open: 1 });
      await waitFor(() => expect(useUi.getState().playing?.target).toBe("https://films.example/ready.mp4"));
      expect(commands.prepareNext).toHaveBeenCalledTimes(1);
      expect(commands.preparePlay).not.toHaveBeenCalled();
      expect(commands.playerOpen).toHaveBeenLastCalledWith("https://films.example/ready.mp4", null, 42);
      expect(commands.playerClose).not.toHaveBeenCalled();
      expect(fullscreen).not.toHaveBeenCalled();
      // What the player still says of the last one is not the new one's.
      commands.savePosition.mockClear();
      report({ position: 1361.4, open: 1 });
      expect(screen.queryByRole("dialog", { name: "Next episode" })).not.toBeInTheDocument();
      expect(screen.queryByText("Opening")).not.toBeInTheDocument();
      report({ position: 2, open: 2 });
      act(() => useUi.setState({ playing: null }));
      expect(commands.savePosition).toHaveBeenCalledWith(42, 2, 1440);
      expect(commands.playerClose).toHaveBeenCalledTimes(1);
    });
    partsAre();
    commands.episodeNeighbours.mockImplementation(() => ok({ previous: null, next: null }));
  });

  it("never offers a next episode nothing can play, and says so once this one is over (Phase 24)", async () => {
    commands.episodeNeighbours.mockImplementation(() => ok({ previous: null, next: NEXT }));
    const none = { status: "error" as const, error: "none of your sources has this" };
    commands.prepareNext.mockImplementationOnce(() => Promise.resolve(none) as never);
    await inTauri(async () => {
      render(<PlayerScreen />);
      await waitFor(() => expect(events.on["player-state"]).toBeDefined());
      await waitFor(() => expect(commands.episodeNeighbours).toHaveBeenCalled());
      report({ position: 1400, buffered_until: 1440 });
      await waitFor(() => expect(commands.prepareNext).toHaveBeenCalled());
      report({ position: 1420 });
      expect(screen.queryByRole("dialog", { name: "Next episode" })).not.toBeInTheDocument();
      // Asked for by hand, this one plays on: it is not taken away for one that cannot be played.
      commands.preparePlay.mockImplementation(() => Promise.resolve(none) as never);
      fireEvent.keyDown(window, { key: "n", code: "KeyN" });
      expect(await screen.findByText(/That episode cannot be played/)).toBeInTheDocument();
      expect(screen.queryByText("This could not be played")).not.toBeInTheDocument();
      report({ position: 1440, ended: true });
      const over = await screen.findByRole("dialog", { name: "Finished" });
      expect(over).toHaveTextContent("Not on this PC, and none of your sources has this.");
      // A source added since: it is found, and plays.
      commands.preparePlay.mockImplementation(() => ok({ title: "Next", open: "https://films.example/next.mp4", start: null }));
      fireEvent.click(within(over).getByRole("button", { name: "Look again" }));
      await waitFor(() => expect(useUi.getState().playing?.mediaItemId).toBe(42));
    });
    commands.episodeNeighbours.mockImplementation(() => ok({ previous: null, next: null }));
  });

  it("draws another at random, from those on this PC, when nothing can play the one it drew (Phase 24)", async () => {
    commands.episodeNeighbours.mockImplementation(((_id: number, _shuffle: boolean, here: boolean) =>
      ok({ previous: null, next: here ? { ...NEXT, id: 43, title: "Zen" } : NEXT })) as never);
    commands.prepareNext.mockImplementationOnce(() => Promise.resolve({ status: "error", error: "none of your sources has this" }) as never);
    act(() => useUi.setState((s) => ({ playing: s.playing && { ...s.playing, shuffle: true } })));
    await inTauri(async () => {
      render(<PlayerScreen />);
      await waitFor(() => expect(events.on["player-state"]).toBeDefined());
      await waitFor(() => expect(commands.episodeNeighbours).toHaveBeenCalledWith(1, true, false));
      report({ position: 1400, buffered_until: 1440 });
      await waitFor(() => expect(commands.prepareNext).toHaveBeenCalledWith(43, null, null, null));
      report({ position: 1420 });
      expect(await screen.findByRole("dialog", { name: "Next episode" })).toHaveTextContent("Zen");
    });
    commands.episodeNeighbours.mockImplementation(() => ok({ previous: null, next: null }));
  });

  it("offers to skip the intro with the pad's A or Enter, and learns from the answer (Phase 24)", async () => {
    partsAre({ kind: "opening", from: 60, to: 90, skip: "ask" });
    await inTauri(async () => {
      render(<PlayerScreen />);
      await waitFor(() => expect(events.on["player-state"]).toBeDefined());
      report({ position: 58 });
      await waitFor(() => expect(commands.playerParts).toHaveBeenCalled());
      expect(screen.queryByRole("button", { name: "Skip intro" })).not.toBeInTheDocument();
      report({ position: 60.2 });
      expect(await screen.findByRole("button", { name: "Skip intro" })).toBeInTheDocument();
      // Space still pauses: only the pad's A and Enter are the button's.
      act(() => void sendPlayerIntent({ kind: "toggle_pause" }, "a"));
      expect(commands.playerPauseStill).not.toHaveBeenCalled();
      expect(commands.playerAction).toHaveBeenCalledWith({ kind: "seek_to", seconds: 90 });
      expect(commands.noteSkip).toHaveBeenCalledWith("opening", true);
      expect(screen.queryByRole("button", { name: "Skip intro" })).not.toBeInTheDocument();
      // Back into it by hand: they want to see it, and are not asked again.
      report({ position: 90 });
      report({ position: 62 });
      expect(screen.queryByRole("button", { name: "Skip intro" })).not.toBeInTheDocument();
      expect(commands.noteSkip).toHaveBeenCalledTimes(1);
    });
    partsAre();
  });

  it("an intro watched to its end is an answer too; never means never (Phase 24)", async () => {
    partsAre({ kind: "opening", from: 60, to: 64, skip: "ask" }, { kind: "recap", from: 70, to: 90, skip: "never" });
    await inTauri(async () => {
      render(<PlayerScreen />);
      await waitFor(() => expect(events.on["player-state"]).toBeDefined());
      report({ position: 58 });
      await waitFor(() => expect(commands.playerParts).toHaveBeenCalled());
      for (const position of [60.1, 61, 62, 63, 64, 65]) report({ position });
      expect(commands.noteSkip).toHaveBeenCalledWith("opening", false);
      report({ position: 71 });
      expect(screen.queryByRole("button", { name: /Skip/ })).not.toBeInTheDocument();
    });
    partsAre();
  });

  it("skips by itself when asked to, once, and can be taken back (Phase 24)", async () => {
    partsAre({ kind: "opening", from: 60, to: 90, skip: "by_itself" });
    await inTauri(async () => {
      render(<PlayerScreen />);
      await waitFor(() => expect(events.on["player-state"]).toBeDefined());
      report({ position: 58 });
      await waitFor(() => expect(commands.playerParts).toHaveBeenCalled());
      report({ position: 60.1 });
      expect(await screen.findByText("Skipped the intro")).toBeInTheDocument();
      expect(commands.playerAction).toHaveBeenCalledWith({ kind: "seek_to", seconds: 90 });
      report({ position: 90 });
      fireEvent.click(screen.getByRole("button", { name: "Go back" }));
      expect(commands.playerAction).toHaveBeenLastCalledWith({ kind: "seek_to", seconds: 60 });
      commands.playerAction.mockClear();
      report({ position: 60 });
      report({ position: 61 });
      expect(commands.playerAction).not.toHaveBeenCalled();
    });
    partsAre();
  });

  it("offers to always skip to somebody who always does (Phase 24)", async () => {
    partsAre({ kind: "opening", from: 60, to: 90, skip: "ask_always" });
    await inTauri(async () => {
      render(<PlayerScreen />);
      await waitFor(() => expect(events.on["player-state"]).toBeDefined());
      report({ position: 58 });
      await waitFor(() => expect(commands.playerParts).toHaveBeenCalled());
      report({ position: 60.1 });
      fireEvent.keyDown(window, { key: "Enter" });
      const ask = await screen.findByRole("dialog", { name: "Always skip intros?" });
      fireEvent.click(within(ask).getByRole("button", { name: "Always" }));
      expect(commands.chooseSkip).toHaveBeenCalledWith("opening", "always");
      expect(screen.queryByRole("dialog", { name: "Always skip intros?" })).not.toBeInTheDocument();
    });
    partsAre();
  });

  it("asks whether anyone is still watching after three quiet episodes (I03)", async () => {
    commands.episodeNeighbours.mockImplementation(() => ok({ previous: null, next: NEXT }));
    useEvening.getState().nextEpisode();
    useEvening.getState().nextEpisode();
    await inTauri(async () => {
      render(<PlayerScreen />);
      await waitFor(() => expect(events.on["player-state"]).toBeDefined());
      await waitFor(() => expect(commands.episodeNeighbours).toHaveBeenCalled());
      report({ position: 1430 });
      const card = await screen.findByRole("dialog", { name: "Still watching?" });
      report({ position: 1440, ended: true });
      expect(useUi.getState().playing?.mediaItemId).toBe(1);
      fireEvent.click(within(card).getByRole("button", { name: "Keep watching" }));
      await waitFor(() => expect(useUi.getState().playing?.mediaItemId).toBe(42));
      expect(useEvening.getState().quiet).toBe(0);
    });
    commands.episodeNeighbours.mockImplementation(() => ok({ previous: null, next: null }));
  });

  it("the sleep timer pauses the film, or ends with the episode (I02)", async () => {
    commands.episodeNeighbours.mockImplementation(() => ok({ previous: null, next: NEXT }));
    await inTauri(async () => {
      render(<PlayerScreen />);
      await waitFor(() => expect(events.on["player-state"]).toBeDefined());
      await waitFor(() => expect(commands.episodeNeighbours).toHaveBeenCalled());
      report({ position: 100 });
      act(() => void sendPlayerIntent({ kind: "player_menu" }));
      fireEvent.click(await screen.findByRole("button", { name: "Sleep timer: Off" }));
      expect(screen.getByRole("button", { name: "Sleep timer: In 30 min" })).toBeInTheDocument();
      act(() => useEvening.getState().setSleep({ at: Date.now() + 30 }));
      await waitFor(() => expect(commands.playerPauseStill).toHaveBeenCalled());
      expect(useEvening.getState().sleep).toBeNull();
      act(() => useEvening.getState().setSleep("episode"));
      report({ position: 1430 });
      const card = await screen.findByRole("dialog", { name: "Next episode" });
      expect(card).not.toHaveTextContent("Play in");
      report({ position: 1440, ended: true });
      expect(useUi.getState().playing?.mediaItemId).toBe(1);
      expect(commands.prepareNext).not.toHaveBeenCalled();
    });
    commands.episodeNeighbours.mockImplementation(() => ok({ previous: null, next: null }));
  });

  it("says why a stream stopped once it has lasted, and hands it to Downloads (I07)", async () => {
    const stall = { coming: 4.2e5, needed: 1.1e6, peers: 3, again: false };
    await inTauri(async () => {
      render(<PlayerScreen />);
      await waitFor(() => expect(events.on["player-state"]).toBeDefined());
      vi.useFakeTimers();
      report({ position: 100, stall });
      act(() => vi.advanceTimersByTime(2500));
      expect(screen.queryByRole("status", { name: "Waiting for the film" })).not.toBeInTheDocument();
      act(() => vi.advanceTimersByTime(600));
      vi.useRealTimers();
      const note = screen.getByRole("status", { name: "Waiting for the film" });
      expect(note).toHaveTextContent("3 people are sharing it. It is coming at 420 KB/s, and needs 1.1 MB/s.");
      fireEvent.click(within(note).getByRole("button", { name: "Download instead" }));
      await waitFor(() => expect(note).toHaveTextContent("Downloading it"));
      expect(commands.downloadTitle).toHaveBeenCalledWith(1, false, expect.any(String), null);
      report({ position: 101, stall: null });
      expect(screen.queryByRole("status", { name: "Waiting for the film" })).not.toBeInTheDocument();
    });
  });

  it("repeats a part: R at its start, at its end, and to stop (I09)", async () => {
    await inTauri(async () => {
      const { container } = render(<PlayerScreen />);
      await waitFor(() => expect(events.on["player-state"]).toBeDefined());
      report({ position: 90 });
      fireEvent.keyDown(window, { key: "r" });
      expect(commands.playerAction).toHaveBeenLastCalledWith({ kind: "repeat", from: null, to: null });
      expect(await screen.findByText("Repeat: from 1:30")).toBeInTheDocument();
      report({ position: 100 });
      fireEvent.keyDown(window, { key: "r" });
      expect(commands.playerAction).toHaveBeenLastCalledWith({ kind: "repeat", from: 90, to: 100 });
      expect(container.querySelector("[data-repeat]")).not.toBeNull();
      fireEvent.keyDown(window, { key: "r" });
      expect(commands.playerAction).toHaveBeenLastCalledWith({ kind: "repeat", from: null, to: null });
      expect(container.querySelector("[data-repeat]")).toBeNull();
    });
  });

  it("tries the next subtitles, shows a second language, and hears night mode (I04, I06, I11)", async () => {
    const tracks = [
      { id: 1, kind: "sub", lang: "en", title: null, selected: true, second: false },
      { id: 2, kind: "sub", lang: "fr", title: null, selected: false, second: false },
    ];
    await inTauri(async () => {
      render(<PlayerScreen />);
      await waitFor(() => expect(events.on["player-state"]).toBeDefined());
      report({ position: 10, tracks } as never);
      fireEvent.keyDown(window, { key: "t" });
      expect(await screen.findByText("English · beside the film")).toBeInTheDocument();
      // The quick menu opens on what is showing, not on Off.
      fireEvent.click(screen.getByRole("button", { name: "Subtitles" }));
      await waitFor(() => expect(screen.getByRole("menuitem", { name: /^English/ })).toHaveFocus());
      expect(screen.getByRole("menuitem", { name: /^English/ })).toHaveAttribute("aria-current", "true");
      fireEvent.click(screen.getByRole("button", { name: "Subtitles" }));
      act(() => void sendPlayerIntent({ kind: "player_menu" }));
      const menu = await screen.findByRole("dialog", { name: "Player menu" });
      const night = await within(menu).findByRole("button", { name: /Night mode/ });
      await waitFor(() => expect(night).toBeEnabled());
      expect(night).toHaveFocus();
      fireEvent.click(night);
      expect(commands.setNightMode).toHaveBeenCalledWith(true);
      await waitFor(() => expect(night).toHaveAttribute("aria-pressed", "true"));
      fireEvent.click(within(menu).getByRole("button", { name: /A second language/ }));
      fireEvent.click(within(within(menu).getByLabelText("A second language", { selector: "div" })).getByRole("button", { name: "French" }));
      expect(commands.playerAction).toHaveBeenLastCalledWith({ kind: "second_subtitles", id: 2 });
      fireEvent.click(within(menu).getByRole("button", { name: /Try the next/ }));
      expect(commands.subtitleNext).toHaveBeenCalledTimes(2);
      commands.subtitleNext.mockImplementationOnce(() => ok(null));
      fireEvent.click(within(menu).getByRole("button", { name: /Try the next/ }));
      expect(await screen.findByText("No other subtitles for this one")).toBeInTheDocument();
    });
  });

  it("lists the chapters, and goes to the one chosen (I08)", async () => {
    commands.playerChapters.mockImplementation(() =>
      ok([{ time: 0, title: "Prologue" }, { time: 600, title: null }, { time: 1200, title: "00:20:00.000" }]),
    );
    await inTauri(async () => {
      render(<PlayerScreen />);
      await waitFor(() => expect(events.on["player-state"]).toBeDefined());
      report({ position: 700 });
      act(() => void sendPlayerIntent({ kind: "player_menu" }));
      fireEvent.click(await screen.findByRole("button", { name: /Chapters/ }));
      const list = await screen.findByRole("dialog", { name: "Chapters" });
      await waitFor(() => expect(within(list).getByRole("button", { name: /Chapter 2/ })).toHaveFocus());
      fireEvent.click(within(list).getByRole("button", { name: /Chapter 3/ }));
      expect(commands.playerAction).toHaveBeenCalledWith({ kind: "seek_to", seconds: 1200 });
      expect(screen.queryByRole("dialog", { name: "Chapters" })).not.toBeInTheDocument();
    });
    commands.playerChapters.mockImplementation(() => ok([]));
  });

  it("a film's credits play out, then the end card asks for a rating", async () => {
    await inTauri(async () => {
      render(<PlayerScreen />);
      await waitFor(() => expect(events.on["player-state"]).toBeDefined());
      act(() => events.on["player-state"]?.({ payload: { ...STATE, position: 1440, ended: true } }));
      expect(await screen.findByRole("dialog", { name: "Finished" })).toHaveTextContent("Nosferatu");
      expect(commands.playerClose).toHaveBeenCalled();
      // Half stars (ADR-0056): three and a half, saved once the stars settle.
      fireEvent.change(screen.getByRole("slider", { name: "Your rating" }), { target: { value: "7" } });
      await waitFor(() => expect(commands.rateTitle).toHaveBeenCalledWith(1, 7));
    });
  });

  it("Menu opens the player menu; inside it the D-pad moves focus instead of seeking (Phase 11)", async () => {
    render(<PlayerScreen />);
    act(() => void sendPlayerIntent({ kind: "player_menu" }));
    const menu = await screen.findByRole("dialog", { name: "Player menu" });
    expect(menu).toHaveTextContent("Keep watching while browsing");
    // Declined, so the app's focus movement handles it; nothing seeks.
    let taken = true;
    act(() => {
      taken = sendPlayerIntent({ kind: "seek", seconds: 10 });
    });
    expect(taken).toBe(false);
    expect(commands.playerAction).not.toHaveBeenCalledWith({ kind: "seek_by", seconds: 10 });
    fireEvent.click(screen.getByRole("button", { name: "More brightness" }));
    expect(commands.playerAction).toHaveBeenCalledWith({ kind: "picture", brightness: 10, contrast: 0, saturation: 0, aspect: "auto", zoom: 100 });
    // Phase 16: the picture's shape and zoom, each one press.
    fireEvent.click(screen.getByRole("button", { name: "Shape: As filmed" }));
    expect(commands.playerAction).toHaveBeenLastCalledWith({ kind: "picture", brightness: 10, contrast: 0, saturation: 0, aspect: "16:9", zoom: 100 });
    fireEvent.click(screen.getByRole("button", { name: "Zoom in" }));
    expect(commands.playerAction).toHaveBeenLastCalledWith({ kind: "picture", brightness: 10, contrast: 0, saturation: 0, aspect: "16:9", zoom: 110 });
    expect(screen.getByRole("button", { name: "Shape: 16:9" })).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Reset the picture" }));
    expect(commands.playerAction).toHaveBeenLastCalledWith({ kind: "picture", brightness: 0, contrast: 0, saturation: 0, aspect: "auto", zoom: 100 });
    fireEvent.keyDown(window, { key: "Escape" });
    expect(screen.queryByRole("dialog", { name: "Player menu" })).not.toBeInTheDocument();
    expect(useUi.getState().playing).not.toBeNull();
  });

  it("? lists the shortcuts, I shows statistics, Ctrl+[ moves the sound", async () => {
    render(<PlayerScreen />);
    fireEvent.keyDown(window, { key: "?" });
    const list = await screen.findByRole("dialog", { name: "Shortcuts" });
    expect(list).toHaveTextContent("Next or previous episode");
    fireEvent.keyDown(window, { key: "Escape" });
    fireEvent.keyDown(window, { key: "i" });
    expect(await screen.findByLabelText("Statistics")).toHaveTextContent("d3d11va");
    fireEvent.keyDown(window, { key: "[", ctrlKey: true });
    expect(commands.playerAction).toHaveBeenCalledWith({ kind: "audio_delay", seconds: -0.1 });
  });

  it("Ctrl+M shrinks to the mini player, which leaves the keys to the app, and back", async () => {
    const { rerender } = render(<PlayerScreen />);
    fireEvent.keyDown(window, { key: "m", ctrlKey: true });
    expect(useUi.getState().mini).toBe(true);
    rerender(<MiniPlayerScreen />);
    commands.playerPauseStill.mockClear();
    fireEvent.keyDown(window, { key: " " });
    expect(commands.playerPauseStill).not.toHaveBeenCalled();
    expect(screen.getByRole("button", { name: "Expand" })).toBeInTheDocument();
    fireEvent.keyDown(window, { key: "m", ctrlKey: true }); // and Ctrl+M brings it back
    expect(useUi.getState().mini).toBe(false);
  });
});

