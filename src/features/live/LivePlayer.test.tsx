import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import type { LiveChannelView, LiveStateView, ProgrammeView, RecordingView } from "@/lib/ipc";
import { EVERY_CHANNEL, useUi } from "@/lib/store";

const ok = <T,>(data: T) => Promise.resolve({ status: "ok" as const, data });
const NOW = Math.floor(Date.now() / 1000);
const programme = (over: Partial<ProgrammeView>): ProgrammeView => ({
  start: NOW - 1200, stop: NOW + 1800, title: "The evening film", subtitle: null, about: null, category: null, year: null,
  season: null, episode: null, new: false, media_item_id: null, kept: false, recording: null, ...over,
});
const channel = (id: number): LiveChannelView => ({
  id, source_id: 1, number: id, name: `Channel ${id}`, picture: null, category: null, country: null, has_logo: false, gone: false,
  dead: null, favourite: false, kept_days: 0, now: programme({ title: `Now on ${id}` }), next: null,
});
let kept = false;
let recordings: RecordingView[] = [];
const commands = {
  liveChannel: vi.fn((id: number) => ok(channel(id))),
  liveGuide: vi.fn((ids: number[]) =>
    ok(ids.map((id) => ({ channel_id: id, programmes: [
      programme({ title: `Now on ${id}`, kept, media_item_id: 40 }),
      programme({ title: `Next on ${id}`, start: NOW + 1800, stop: NOW + 5400 }),
    ] }))),
  ),
  livePage: vi.fn((_ask: unknown, from: number, count: number) =>
    ok({ total: 30, from, channels: Array.from({ length: Math.min(count, 30 - from) }, (_, i) => channel(from + i + 1)) }),
  ),
  livePlace: vi.fn((_ask: unknown, id: number) => ok(id - 1)),
  liveOpen: vi.fn((_id: number, _anyway: boolean) => ok({ busy: null } as { busy: string | null })),
  liveBeside: vi.fn((_ask: unknown, id: number, step: number) => ok(channel(((id + step - 1 + 30) % 30) + 1))),
  liveNumber: vi.fn((_ask: unknown, n: number) => ok(n <= 30 ? channel(n) : null)),
  liveSeek: vi.fn(() => ok(null)),
  livePause: vi.fn(() => ok(null)),
  liveQuality: vi.fn(() => ok(null)),
  liveWatched: vi.fn(() => ok(null)),
  liveRecordings: vi.fn(() => ok(recordings)),
  liveRecord: vi.fn(() => ok({ id: 5, warning: null })),
  liveStopRecording: vi.fn(() => ok(null)),
  playerClose: vi.fn(() => ok(null)),
  playerLayout: vi.fn(() => ok(null)),
  playerAction: vi.fn(() => ok(null)),
  playerCursor: vi.fn(() => ok(null)),
  nightMode: vi.fn(() => ok(false)),
  setNightMode: vi.fn(() => ok(null)),
  playerStats: vi.fn(() => ok([])),
};
vi.mock("@/lib/ipc", () => ({ commands }));
const events = vi.hoisted(() => ({ on: {} as Record<string, (e: { payload: unknown }) => void> }));
vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn((name: string, cb: (e: { payload: unknown }) => void) => {
    events.on[name] = cb;
    return Promise.resolve(() => undefined);
  }),
}));
const fullscreen = vi.hoisted(() => vi.fn((_on?: boolean) => Promise.resolve()));
vi.mock("@/lib/fullscreen", () => ({ setWindowFullscreen: fullscreen }));
const { LivePlayer } = await import("./LivePlayer");
const { onChannel } = await import("./watch");
const { sendPlayerIntent } = await import("@/features/player/intentBus");
const { useEvening } = await import("@/features/player/evening");
const { toast } = await import("@/lib/toast");

/** As the app mounts it: while a channel is playing. */
function Slot({ mini = false }: { mini?: boolean }) {
  const playing = useUi((s) => s.playing);
  return playing?.channel === undefined ? null : <LivePlayer mini={mini} />;
}
function show(id = 3, mini = false) {
  useUi.setState({ playing: onChannel(channel(id)), mini });
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  return render(
    <QueryClientProvider client={client}>
      <Slot mini={mini} />
    </QueryClientProvider>,
  );
}
/** What the backend says twice a second. The player holds ten minutes, and is at the present unless told. */
async function says(over: Partial<LiveStateView> = {}) {
  await waitFor(() => expect(events.on["live-state"]).toBeDefined());
  const state: LiveStateView = {
    channel_id: useUi.getState().playing?.channel ?? 0, started: true, paused: false, from: 0, to: 600, at: 598, heights: [],
    height: null, wanted: null, again: false, gave_up: null, ...over,
  };
  act(() => events.on["live-state"]!({ payload: state }));
}
const key = (k: string) => fireEvent.keyDown(window, { key: k });

beforeAll(() => {
  globalThis.ResizeObserver = class {
    observe() {}
    unobserve() {}
    disconnect() {}
  } as unknown as typeof ResizeObserver;
});
beforeEach(() => {
  vi.clearAllMocks();
  kept = false;
  recordings = [];
  (window as unknown as Record<string, unknown>)["__TAURI_INTERNALS__"] = {};
  useUi.setState({ playing: null, mini: false, liveAsk: EVERY_CHANNEL });
  useEvening.getState().setSleep(null);
});
afterEach(() => {
  vi.useRealTimers();
  delete (window as unknown as Record<string, unknown>)["__TAURI_INTERNALS__"];
});

describe("a channel on the screen (Phase 25)", () => {
  it("opens it, and says what it is until its picture comes", async () => {
    show();
    await waitFor(() => expect(commands.liveOpen).toHaveBeenCalledWith(3, false));
    expect(await screen.findByRole("heading", { name: "Channel 3" })).toBeInTheDocument();
    expect(await screen.findByText("Next on 3")).toBeInTheDocument();
    await says();
    expect(screen.queryByRole("heading", { name: "Channel 3" })).toBeNull();
    expect(screen.getByText("Live")).toBeInTheDocument();
    expect(screen.getByRole("slider", { name: "Where in the programme" })).toHaveAttribute("aria-valuemin", String(NOW - 1200));
  });

  it("changing channel says the new one at once, and four quick presses open one", async () => {
    show();
    await waitFor(() => expect(commands.liveOpen).toHaveBeenCalledTimes(1));
    await says();
    // As fast as a thumb is: each is said, and only the last is opened.
    for (const name of ["Channel 4", "Channel 5", "Channel 6", "Channel 7"]) {
      act(() => void sendPlayerIntent({ kind: "volume", delta: 5 }, "dpad"));
      expect(await screen.findByRole("heading", { name })).toBeInTheDocument();
      await act(() => new Promise((r) => setTimeout(r, 40)));
    }
    expect(commands.liveOpen).toHaveBeenCalledTimes(1);
    await waitFor(() => expect(commands.liveOpen).toHaveBeenCalledTimes(2));
    expect(commands.liveOpen).toHaveBeenLastCalledWith(7, false);
    expect(commands.playerClose).not.toHaveBeenCalled();
  });

  it("a number goes to its channel when Enter is pressed, or by itself", async () => {
    show();
    await says();
    key("1");
    key("2");
    expect(screen.getByRole("status", { name: "Channel 12" })).toBeInTheDocument();
    key("Enter");
    await waitFor(() => expect(useUi.getState().playing?.channel).toBe(12));
    key("9");
    key("9");
    await waitFor(() => expect(commands.liveNumber).toHaveBeenLastCalledWith(EVERY_CHANNEL, 99), { timeout: 2500 });
    expect(await screen.findByText("There is no channel 99")).toBeInTheDocument();
    expect(useUi.getState().playing?.channel).toBe(12);
  });

  it("goes back within what is kept, and to live again", async () => {
    show();
    await says();
    act(() => void sendPlayerIntent({ kind: "seek", seconds: 10 }));
    expect(await screen.findByText("This is live")).toBeInTheDocument();
    expect(commands.liveSeek).not.toHaveBeenCalled();
    act(() => void sendPlayerIntent({ kind: "seek", seconds: -30 }));
    const to = (commands.liveSeek.mock.calls[0] as unknown as [number])[0];
    expect(to).toBeGreaterThan(565);
    expect(to).toBeLessThan(570);
    await says({ at: 300 });
    expect(screen.getByText("5 min behind")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Go to live" }));
    expect(commands.liveSeek).toHaveBeenLastCalledWith(null);
  });

  it("a channel that does not come says why, and A goes to the next", async () => {
    show();
    await says({ started: false, gave_up: "It did not answer in ten seconds." });
    const card = screen.getByRole("alertdialog", { name: "This channel did not come" });
    expect(card).toHaveTextContent("It did not answer in ten seconds.");
    const next = within(card).getByRole("button", { name: "Next channel" });
    expect(next).toHaveFocus();
    // The pad's A and D-pad are the card's now, not the picture's.
    expect(sendPlayerIntent({ kind: "toggle_pause" }, "a")).toBe(false);
    expect(sendPlayerIntent({ kind: "volume", delta: 5 }, "dpad")).toBe(false);
    fireEvent.click(next);
    await waitFor(() => expect(useUi.getState().playing?.channel).toBe(4));
    expect(screen.queryByRole("alertdialog")).toBeNull();
  });

  it("asks before a recording is broken by watching something else", async () => {
    commands.liveOpen.mockImplementationOnce(() => ok({ busy: "The late film" }));
    show();
    const card = await screen.findByRole("alertdialog", { name: "The late film is being recorded" });
    expect(within(card).getByRole("button", { name: "Leave it recording" })).toHaveFocus();
    fireEvent.click(within(card).getByRole("button", { name: "Watch all the same" }));
    expect(commands.liveOpen).toHaveBeenLastCalledWith(3, true);
  });

  it("R records what is on, and says until when", async () => {
    show();
    await says();
    await screen.findByText("Next on 3");
    key("r");
    await waitFor(() => expect(commands.liveRecord).toHaveBeenCalledWith(3, NOW - 1200));
    expect(await screen.findByText(/^Recording until /)).toBeInTheDocument();
  });

  it("Y opens the channels on this one, with the focus in them, and one of them goes on", async () => {
    show();
    await says();
    act(() => void sendPlayerIntent({ kind: "subtitles_menu" }));
    const list = await screen.findByRole("dialog", { name: "Channels" });
    await waitFor(() => expect(within(list).getByRole("button", { current: true })).toHaveFocus());
    expect(within(list).getByRole("button", { current: true })).toHaveTextContent("Channel 3");
    // The D-pad walks the list while it is open.
    expect(sendPlayerIntent({ kind: "volume", delta: -5 }, "dpad")).toBe(false);
    fireEvent.click(within(list).getByRole("button", { name: /Channel 5/ }));
    await waitFor(() => expect(useUi.getState().playing?.channel).toBe(5));
    expect(screen.queryByRole("dialog", { name: "Channels" })).toBeNull();
  });

  it("its menu offers the pictures it is sent in, and its start when that was kept", async () => {
    kept = true;
    show();
    await says({ heights: [1080, 720], height: 720 });
    await screen.findByText("Next on 3");
    key("o");
    const menu = screen.getByRole("dialog", { name: "Channel menu" });
    fireEvent.click(within(menu).getByRole("button", { name: /^1080p/ }));
    expect(commands.liveQuality).toHaveBeenCalledWith(1080);
    fireEvent.click(within(menu).getByRole("button", { name: /^Watch it from the start/ }));
    // A film takes over: the player is not closed under it, and no address is in what is asked for.
    expect(useUi.getState().playing).toEqual({
      target: `live-archive://3/${NOW - 1200}/${NOW + 1800}`, title: "Now on 3", mediaItemId: 40, start: null,
    });
    expect(commands.playerClose).not.toHaveBeenCalled();
  });

  it("the app's messages are cut out of the picture, where they were said beneath it", async () => {
    show(3);
    act(() => toast("Saved evening.png to Pictures", "neutral"));
    const said = await screen.findByText("Saved evening.png to Pictures");
    expect(said).toHaveAttribute("data-cutout");
    expect(screen.getByLabelText("Watching Channel 3")).toContainElement(said);
  });

  it("leaving closes it and gives back the window", async () => {
    show();
    await says();
    key("Escape");
    expect(useUi.getState().playing).toBeNull();
    expect(commands.playerClose).toHaveBeenCalledTimes(1);
    expect(fullscreen).toHaveBeenLastCalledWith(false);
  });

  it("the sleep timer turns it off: paused, it would fill the disk all night", async () => {
    show();
    await says();
    act(() => useEvening.getState().setSleep({ at: Date.now() + 30 }));
    await waitFor(() => expect(useUi.getState().playing).toBeNull());
    expect(commands.livePause).not.toHaveBeenCalled();
  });

  it("in the corner it gives up every key but its own", async () => {
    show(3, true);
    await says();
    expect(sendPlayerIntent({ kind: "volume", delta: 5 }, "dpad")).toBe(false);
    key("5");
    expect(screen.queryByRole("status", { name: "Channel 5" })).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "Stop" }));
    expect(useUi.getState().playing).toBeNull();
  });
});
