import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import type { ReactElement } from "react";
import { beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { useUi } from "@/lib/store";

/** A film on another screen (Phase 27): sent there, driven from here, and back. */
const ok = <T,>(data: T) => Promise.resolve({ status: "ok" as const, data });
const no = (error: string) => Promise.resolve({ status: "error" as const, error });
type Answer = ReturnType<typeof ok<null>> | ReturnType<typeof no>;

const TV = { id: "uuid:tv", name: "Living room", model: "BRAVIA", chromecast: false };
const CAST = { id: "cast-1", name: "Bedroom", model: null, chromecast: true };
const commands = {
  castDevices: vi.fn(() => ok([TV, CAST])),
  castStart: vi.fn((_id: string, _item: number | null, _title: string): Answer => ok(null)),
  castStop: vi.fn(() => ok(null)),
  playerOpen: vi.fn(() => ok(null)),
  playerClose: vi.fn(() => ok(null)),
  playerLayout: vi.fn((..._a: unknown[]) => ok(null)),
  playerAction: vi.fn((_a: { kind: string }) => ok(null)),
  playerCursor: vi.fn(() => ok(null)),
  playerPauseStill: vi.fn(() => ok("data:image/jpeg;base64,AAAA")),
  playerResumeVideo: vi.fn(() => ok(null)),
  playerChapters: vi.fn(() => ok([])),
  playerParts: vi.fn(() => ok([])),
  savePosition: vi.fn(() => ok(null)),
  endViewing: vi.fn(() => ok(null)),
  traktScrobble: vi.fn(() => ok(null)),
  pauseDetails: vi.fn(() => ok({ cast: [], crew: [], ratings: [], more_like_this: [] })),
  episodeNeighbours: vi.fn(() => ok({ previous: null, next: null })),
  scrubThumbs: vi.fn(() => ok(null)),
  nightMode: vi.fn(() => ok(false)),
  facesStatus: vi.fn(() => Promise.resolve({ allowed: false, ready: false, bytes: 0 })),
  titleRating: vi.fn(() => ok(null)),
};
vi.mock("@/lib/ipc", () => ({ commands }));
const events = vi.hoisted(() => ({ on: {} as Record<string, (e: { payload: unknown }) => void> }));
vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn((name: string, cb: (e: { payload: unknown }) => void) => {
    events.on[name] = cb;
    return Promise.resolve(() => {});
  }),
}));
vi.mock("@tauri-apps/api/window", () => ({
  getCurrentWindow: () => ({
    setFullscreen: () => Promise.resolve(),
    isFullscreen: () => Promise.resolve(false),
    isMaximized: () => Promise.resolve(false),
  }),
}));
const { PlayerScreen } = await import("@/features/player/PlayerScreen");
const { useToasts } = await import("@/lib/toast");

const HERE = {
  open: 1, position: 600, duration: 5400, paused: false, buffered_until: 700, volume: 80, muted: false, speed: 1,
  hwdec: null, ended: false, started: true, chapter: null, dropped_frames: 0, stall: null, tracks: [], elsewhere: null,
};
const THERE = { ...HERE, buffered_until: null, elsewhere: { name: "Living room", loading: false, made: null as string | null } };
const say = (state: object) => act(() => events.on["player-state"]?.({ payload: state }));

function Show({ mini = false }: { mini?: boolean }): ReactElement {
  return (
    <QueryClientProvider client={client}>
      <PlayerScreen mini={mini} />
    </QueryClientProvider>
  );
}
let client: QueryClient;

async function playing() {
  render(<Show />);
  await waitFor(() => expect(events.on["player-state"]).toBeDefined());
  say(HERE);
}
async function onTv(extra: object = {}) {
  await playing();
  say({ ...THERE, ...extra });
}

beforeAll(() => {
  Object.assign(window, { __TAURI_INTERNALS__: {} });
  globalThis.ResizeObserver = class {
    observe() {}
    unobserve() {}
    disconnect() {}
  } as unknown as typeof ResizeObserver;
});

describe("a film on another screen", () => {
  beforeEach(() => {
    client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    vi.clearAllMocks();
    events.on = {};
    useToasts.setState({ toasts: [] });
    useUi.setState({ mini: false, playing: { target: "C:/films/a.mkv", title: "Sunrise", mediaItemId: 1, start: null } });
  });

  it("lists the screens of the home and sends the film to the one chosen", async () => {
    await playing();
    fireEvent.keyDown(window, { key: "d" });
    const panel = await screen.findByRole("dialog", { name: "Play on" });
    expect(panel).toHaveTextContent("This PC");
    fireEvent.click(await screen.findByRole("button", { name: /Living room/ }));
    await waitFor(() => expect(commands.castStart).toHaveBeenCalledWith("uuid:tv", 1, "Sunrise"));
    // The frame it left at is asked for first: once it is away there is none.
    expect(commands.playerPauseStill.mock.invocationCallOrder[0]!).toBeLessThan(commands.castStart.mock.invocationCallOrder[0]!);
    await waitFor(() => expect(screen.queryByRole("dialog", { name: "Play on" })).toBeNull());
    say(THERE);
    expect(screen.getByRole("heading", { name: "Living room" })).toBeInTheDocument();
    expect(screen.getByText("Playing on")).toBeInTheDocument();
  });

  it("keeps a film that would not go, paused here, and says why", async () => {
    commands.castStart.mockImplementationOnce(() => no("Living room is not answering."));
    await playing();
    fireEvent.keyDown(window, { key: "d" });
    fireEvent.click(await screen.findByRole("button", { name: /Living room/ }));
    expect(await screen.findByRole("alert")).toHaveTextContent("Living room is not answering.");
    expect(screen.getByRole("dialog", { name: "Paused" })).toBeInTheDocument();
  });

  it("says when nothing answered, and looks again when asked", async () => {
    commands.castDevices.mockImplementation(() => ok([]));
    await playing();
    fireEvent.keyDown(window, { key: "d" });
    expect(await screen.findByText(/No television or Chromecast answered/)).toBeInTheDocument();
    commands.castDevices.mockImplementation(() => ok([TV, CAST]));
    fireEvent.click(screen.getByRole("button", { name: "Look again" }));
    const cast = await screen.findByRole("button", { name: /Bedroom/ });
    expect(cast).toHaveTextContent("Chromecast");
  });

  it("is paused, sought and turned up over there, with the keys there are", async () => {
    await onTv();
    fireEvent.keyDown(window, { key: " " });
    await waitFor(() => expect(commands.playerAction).toHaveBeenCalledWith({ kind: "pause", paused: true }));
    expect(commands.playerPauseStill).not.toHaveBeenCalled();
    say({ ...THERE, paused: true });
    expect(screen.getByText("Paused on")).toBeInTheDocument();
    fireEvent.keyDown(window, { key: " " });
    await waitFor(() => expect(commands.playerResumeVideo).toHaveBeenCalled());
    fireEvent.keyDown(window, { key: "ArrowRight" });
    expect(commands.playerAction).toHaveBeenCalledWith({ kind: "seek_by", seconds: 5 });
    say({ ...THERE, volume: 98 });
    fireEvent.keyDown(window, { key: "ArrowUp" });
    expect(commands.playerAction).toHaveBeenCalledWith({ kind: "volume", percent: 100 });
  });

  it("offers nothing the other screen cannot do, and says so when asked by key", async () => {
    await onTv();
    commands.playerAction.mockClear();
    for (const key of ["]", ".", "r", "s"]) fireEvent.keyDown(window, { key });
    expect(commands.playerAction).not.toHaveBeenCalled();
    expect(screen.getByText("Not on Living room")).toBeInTheDocument();
    fireEvent.keyDown(window, { key: "o" });
    const menu = await screen.findByRole("dialog", { name: "Player menu" });
    expect(menu).not.toHaveTextContent(/Speed|Zoom|Night mode|Repeat a part|Picture in picture/);
    expect(screen.getByRole("button", { name: "Play on: Living room" })).toBeInTheDocument();
    expect(menu).toHaveTextContent(/Subtitles/);
  });

  it("says why it is converted", async () => {
    await onTv({ elsewhere: { ...THERE.elsewhere, made: "this screen does not open this kind of file" } });
    expect(screen.getByText("Converted as you watch, because this screen does not open this kind of file.")).toBeInTheDocument();
  });

  it("goes on over there when the viewer goes back to the app", async () => {
    await onTv();
    fireEvent.keyDown(window, { key: "Escape" });
    expect(useUi.getState().mini).toBe(true);
    expect(useUi.getState().playing).not.toBeNull();
    expect(commands.playerClose).not.toHaveBeenCalled();
  });

  it("comes back where it was when asked", async () => {
    await onTv();
    fireEvent.click(screen.getByRole("button", { name: "Play here instead" }));
    await waitFor(() => expect(commands.playerResumeVideo).toHaveBeenCalled());
    expect(commands.castStop.mock.invocationCallOrder[0]!).toBeLessThan(commands.playerResumeVideo.mock.invocationCallOrder[0]!);
  });

  it("waits here, paused, when somebody stopped it over there", async () => {
    await onTv();
    act(() => events.on["cast-over"]?.({ payload: { name: "Living room", why: "It was stopped on Living room. It waits here." } }));
    say({ ...HERE, position: 900, paused: true });
    expect(useToasts.getState().toasts.some((t) => JSON.stringify(t).includes("stopped on Living room"))).toBe(true);
    await waitFor(() => expect(commands.playerPauseStill).toHaveBeenCalled(), { timeout: 2000 });
    expect(await screen.findByRole("dialog", { name: "Paused" })).toBeInTheDocument();
  });

  it("cuts no holes in a picture that is not here", async () => {
    await onTv();
    const last = commands.playerLayout.mock.calls.at(-1) as unknown[];
    expect(last[5]).toEqual([]);
  });

  it("does not count as watched while it is only starting there", async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    await onTv({ elsewhere: { ...THERE.elsewhere, loading: true } });
    expect(screen.getByText("Starting on")).toBeInTheDocument();
    act(() => vi.advanceTimersByTime(5000));
    act(() => useUi.setState({ playing: null }));
    await waitFor(() => expect(commands.endViewing).toHaveBeenCalled());
    expect((commands.endViewing.mock.calls[0] as unknown[])[1]).toBe(0);
    vi.useRealTimers();
  });
});
