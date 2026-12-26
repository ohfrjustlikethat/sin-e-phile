import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import type { LiveAsk, LiveChannelView, LiveSourceView, ProgrammeView, RecordingView } from "@/lib/ipc";
import { EVERY_CHANNEL, useUi } from "@/lib/store";

const ok = <T,>(data: T) => Promise.resolve({ status: "ok" as const, data });
const NOW = Math.floor(Date.now() / 1000);
const HOUR = 3600;

const programme = (over: Partial<ProgrammeView>): ProgrammeView => ({
  start: NOW - 1200, stop: NOW + 1800, title: "The evening film", subtitle: null, about: null, category: null, year: null,
  season: null, episode: null, new: false, media_item_id: null, kept: false, recording: null, ...over,
});
const channel = (id: number, over: Partial<LiveChannelView> = {}): LiveChannelView => ({
  id, source_id: 1, number: id, name: `Channel ${id}`, picture: "HD", category: "Film", country: "GB", has_logo: false,
  gone: false, dead: null, favourite: false, kept_days: 0, now: programme({ title: `Now on ${id}` }),
  next: programme({ title: `Next on ${id}`, start: NOW + 1800, stop: NOW + 5400 }), ...over,
});
const source: LiveSourceView = {
  id: 1, kind: "address", name: "My television", guide: null, channels: 5000, at_once: 2, ends: null, read_at: NOW - 600,
  guide_read_at: NOW - 500, trouble: null, guide_trouble: null, reading: false,
};
const recording = (over: Partial<RecordingView>): RecordingView => ({
  id: 1, channel_id: 3, channel: "Channel 3", title: "The late film", subtitle: null, season: null, episode: null,
  start: NOW + HOUR, stop: NOW + 3 * HOUR, state: "waiting", why: null, files: [], bytes: 0, media_item_id: null, ...over,
});

let sources: LiveSourceView[] = [];
let recordings: RecordingView[] = [];
/** What each channel shows, by channel: three programmes that do not begin together. */
const shows = (id: number): ProgrammeView[] => [
  programme({ title: `Now on ${id}`, start: NOW - 1200 - id * 60, stop: NOW + 1200 + id * 60 }),
  programme({ title: `Next on ${id}`, start: NOW + 1200 + id * 60, stop: NOW + 4800 }),
  programme({ title: `Later on ${id}`, start: NOW + 4800, stop: NOW + 8400 }),
];
const TOTAL = 5000;
const commands = {
  livePlace: vi.fn((_ask: unknown, id: number) => ok(id - 1)),
  liveSources: vi.fn(() => ok(sources)),
  liveRecordings: vi.fn(() => ok(recordings)),
  liveCounts: vi.fn(() =>
    ok({
      all: TOTAL, favourites: 1, recent: 0, kept_days: 0, guide_until: NOW + 2 * 86_400,
      categories: [{ of: "Film", count: 40 }, { of: "News", count: 12 }],
      countries: [{ of: "GB", count: 900 }, { of: "JP", count: 20 }],
    }),
  ),
  livePage: vi.fn((ask: LiveAsk, from: number, count: number) => {
    const total = ask.text ? 1 : ask.of === "favourites" ? 0 : TOTAL;
    const channels = Array.from({ length: Math.max(0, Math.min(count, total - from)) }, (_, i) =>
      channel(from + i + 1, from + i + 1 === 2 ? { dead: "It did not answer in time." } : {}),
    );
    return ok({ total, from, channels });
  }),
  liveGuide: vi.fn((ids: number[], from: number, until: number) =>
    ok(ids.map((id) => ({ channel_id: id, programmes: shows(id).filter((p) => p.stop > from && p.start < until) }))),
  ),
  liveTonight: vi.fn(() => ok([])),
  liveFavourite: vi.fn(() => ok(null)),
  liveRecord: vi.fn(() => ok({ id: 9, warning: null })),
  liveStopRecording: vi.fn(() => ok(null)),
  liveRemoveRecording: vi.fn(() => ok(null)),
  liveAdd: vi.fn((_place: unknown, _name: string, _guide: string | null) => ok(1)),
  liveRename: vi.fn(() => ok(null)),
  liveSetGuide: vi.fn(() => ok(null)),
  liveCheck: vi.fn(() => ok(null)),
  liveCheckOne: vi.fn(() => ok("It did not answer in time." as string | null)),
  liveCheckStop: vi.fn(() => Promise.resolve(null)),
  liveRefresh: vi.fn(() => ok(null)),
  liveRemove: vi.fn(() => ok(null)),
};
vi.mock("@/lib/ipc", () => ({ commands }));
const events = vi.hoisted(() => ({ on: {} as Record<string, (e: { payload: unknown }) => void> }));
vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn((name: string, cb: (e: { payload: unknown }) => void) => {
    events.on[name] = cb;
    return Promise.resolve(() => undefined);
  }),
}));
const { LiveScreen } = await import("./LiveScreen");

function show() {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  return render(
    <QueryClientProvider client={client}>
      <main>
        <LiveScreen />
      </main>
    </QueryClientProvider>,
  );
}

beforeAll(() => {
  globalThis.ResizeObserver = class {
    observe() {}
    unobserve() {}
    disconnect() {}
  } as unknown as typeof ResizeObserver;
  // jsdom lays nothing out and scrolls nothing.
  Element.prototype.scrollTo = function (this: Element, to?: ScrollToOptions | number) {
    if (typeof to !== "object") return;
    if (to.left !== undefined) this.scrollLeft = to.left;
    if (to.top !== undefined) this.scrollTop = to.top;
    this.dispatchEvent(new Event("scroll"));
  } as Element["scrollTo"];
  Element.prototype.scrollBy = () => undefined;
});
beforeEach(() => {
  vi.clearAllMocks();
  sources = [source];
  recordings = [];
  useUi.setState({ playing: null, liveTab: "channels", liveAsk: EVERY_CHANNEL, panelBack: null });
});
afterEach(() => useUi.setState({ playing: null }));

describe("Live Channels with no playlist (Phase 25)", () => {
  beforeEach(() => {
    sources = [];
  });

  it("is the way to add one, and says that none ships", async () => {
    show();
    expect(await screen.findByText(/comes with no channels and points to none/)).toBeInTheDocument();
    fireEvent.change(screen.getByLabelText("The playlist's address"), { target: { value: "https://tv.example/c.m3u" } });
    fireEvent.click(screen.getByRole("button", { name: "Add" }));
    await waitFor(() =>
      expect(commands.liveAdd).toHaveBeenCalledWith({ kind: "address", address: "https://tv.example/c.m3u" }, "", null),
    );
  });

  it("a sign-in needs all three of its fields", async () => {
    show();
    fireEvent.click(await screen.findByRole("button", { name: "A sign-in" }));
    fireEvent.change(screen.getByLabelText("Server"), { target: { value: "http://tv.example" } });
    fireEvent.change(screen.getByLabelText("User name"), { target: { value: "me" } });
    expect(screen.getByRole("button", { name: "Add" })).toBeDisabled();
    fireEvent.change(screen.getByLabelText("Password"), { target: { value: "secret" } });
    expect(screen.getByRole("button", { name: "Add" })).toBeEnabled();
    expect(screen.getByLabelText("Password")).toHaveAttribute("type", "password");
  });

  it("says why a playlist could not be read, and keeps what was typed", async () => {
    commands.liveAdd.mockImplementationOnce(
      () => Promise.resolve({ status: "error" as const, error: "That address has a web page, not a playlist." }) as never,
    );
    show();
    const field = await screen.findByLabelText("The playlist's address");
    fireEvent.change(field, { target: { value: "https://tv.example/" } });
    fireEvent.click(screen.getByRole("button", { name: "Add" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("a web page, not a playlist");
    expect(field).toHaveValue("https://tv.example/");
  });

  it("what was recorded is still here when its playlist went", async () => {
    recordings = [recording({ state: "done", files: ["D:/Recordings/The late film.mkv"], bytes: 2e9 })];
    show();
    expect(await screen.findByRole("region", { name: "Recorded" })).toHaveTextContent("The late film");
  });
});

describe("the channels (Phase 25, E1)", () => {
  it("five thousand are a few lines in the page, each with what is on and next", async () => {
    show();
    expect(await screen.findByText("5,000 channels")).toBeInTheDocument();
    const list = screen.getByRole("list", { name: "Channels" });
    await waitFor(() => expect(within(list).getByText("Now on 1")).toBeInTheDocument());
    expect(within(list).getByText("Next on 1")).toBeInTheDocument();
    expect(list.querySelectorAll("[data-line]").length).toBeLessThan(40);
    // The page is as long as all of them.
    expect(Number.parseFloat(list.style.height)).toBe(5000 * 68);
  });

  it("a channel that did not answer says so in its line, and is still there to try", async () => {
    show();
    const dead = await screen.findByRole("button", { name: /^Channel 2\..*did not answer/ });
    expect(dead).toHaveTextContent("It did not answer in time.");
    fireEvent.click(dead);
    expect(useUi.getState().playing).toMatchObject({ channel: 2, target: "live://2" });
  });

  it("a line puts its channel on, and its star keeps it", async () => {
    show();
    fireEvent.click(await screen.findByRole("button", { name: "Add Channel 1 to the favourites" }));
    expect(commands.liveFavourite).toHaveBeenCalledWith(1, true);
    expect(screen.getByRole("button", { name: "Take Channel 1 out of the favourites" })).toHaveAttribute("aria-pressed", "true");
    fireEvent.click(screen.getByRole("button", { name: /^Channel 1\. on now, Now on 1/ }));
    expect(useUi.getState().playing).toEqual({ target: "live://1", title: "Channel 1", mediaItemId: null, start: null, channel: 1 });
  });

  it("filters by category, country and words, in the order asked", async () => {
    show();
    fireEvent.click(await screen.findByRole("button", { name: /^News/ }));
    await waitFor(() => expect(commands.livePage).toHaveBeenLastCalledWith(expect.objectContaining({ category: "News" }), 0, expect.anything()));
    fireEvent.click(screen.getByRole("button", { name: /^Japan/ }));
    await waitFor(() => expect(useUi.getState().liveAsk).toMatchObject({ category: "News", country: "JP" }));
    fireEvent.change(screen.getByLabelText("Find a channel or a programme"), { target: { value: " noir " } });
    await waitFor(() => expect(useUi.getState().liveAsk).toMatchObject({ category: "News", country: "JP", text: "noir" }));
    expect(await screen.findByText("1 channel")).toBeInTheDocument();
  });

  it("an empty list says what would fill it", async () => {
    show();
    fireEvent.click(await screen.findByRole("button", { name: /^Favourites/ }));
    expect(await screen.findByText(/No favourites yet/)).toBeInTheDocument();
  });

  it("asks which of them answer only when told to, says how far it is, and stops", async () => {
    const w = window as unknown as Record<string, unknown>;
    w.__TAURI_INTERNALS__ = {};
    try {
      show();
      const ask = await screen.findByRole("button", { name: "See which of these answer" });
      expect(commands.liveCheck).not.toHaveBeenCalled();
      fireEvent.click(ask);
      expect(commands.liveCheck).toHaveBeenCalledWith(EVERY_CHANNEL);
      act(() => events.on["live-checking"]!({ payload: { done: 120, all: 5000, dead: 7, over: false } }));
      expect(screen.getByText("120 of 5,000 asked")).toBeInTheDocument();
      expect(screen.getByText("7 did not answer")).toBeInTheDocument();
      fireEvent.click(screen.getByRole("button", { name: "Stop" }));
      expect(commands.liveCheckStop).toHaveBeenCalled();
      act(() => events.on["live-checking"]!({ payload: { done: 130, all: 5000, dead: 8, over: true } }));
      expect(screen.getByRole("button", { name: "See which of these answer" })).toBeInTheDocument();
    } finally {
      delete w.__TAURI_INTERNALS__;
    }
  });
});

describe("a programme (Phase 25)", () => {
  it("X on a channel's line opens what is on, to watch or to record", async () => {
    show();
    fireEvent.contextMenu(await screen.findByRole("button", { name: /^Channel 1\. on now/ }));
    const panel = screen.getByRole("dialog", { name: "Now on 1" });
    expect(within(panel).getByRole("button", { name: "Watch" })).toHaveFocus();
    fireEvent.click(within(panel).getByRole("button", { name: "Record" }));
    await waitFor(() => expect(commands.liveRecord).toHaveBeenCalledWith(1, NOW - 1200));
    expect(await within(panel).findByRole("button", { name: "Stop recording" })).toBeInTheDocument();
    // The app's one way back closes it (Escape, B).
    act(() => useUi.getState().panelBack!());
    expect(screen.queryByRole("dialog")).toBeNull();
  });

  it("asks one channel whether it is there, and says why it is not", async () => {
    show();
    fireEvent.contextMenu(await screen.findByRole("button", { name: /^Channel 1\. on now/ }));
    fireEvent.click(screen.getByRole("button", { name: "Is it there?" }));
    await waitFor(() => expect(commands.liveCheckOne).toHaveBeenCalledWith(1));
    const { useToasts } = await import("@/lib/toast");
    await waitFor(() => expect(useToasts.getState().toasts.at(-1)?.text).toBe("Channel 1: It did not answer in time."));
  });
});

describe("the guide (Phase 25, E2)", () => {
  beforeEach(() => useUi.setState({ liveTab: "guide" }));
  const cell = (name: RegExp) => screen.findByRole("gridcell", { name });

  it("is walked by time: down is what is on there at the same hour, right is what follows", async () => {
    show();
    const first = await cell(/^Now on 1,/);
    act(() => first.focus());
    fireEvent.keyDown(first, { key: "ArrowRight" });
    await waitFor(async () => expect(await cell(/^Next on 1,/)).toHaveFocus());
    fireEvent.keyDown(document.activeElement!, { key: "ArrowDown" });
    await waitFor(async () => expect(await cell(/^Next on 2,/)).toHaveFocus());
    fireEvent.keyDown(document.activeElement!, { key: "ArrowLeft" });
    await waitFor(async () => expect(await cell(/^Now on 2,/)).toHaveFocus());
    fireEvent.keyDown(document.activeElement!, { key: "ArrowUp" });
    await waitFor(async () => expect(await cell(/^Now on 1,/)).toHaveFocus());
  });

  it("steps pressed faster than the page draws are all taken", async () => {
    show();
    const first = await cell(/^Now on 1,/);
    act(() => first.focus());
    act(() => {
      for (const key of ["ArrowRight", "ArrowDown", "ArrowDown"]) {
        first.dispatchEvent(new KeyboardEvent("keydown", { key, bubbles: true, cancelable: true }));
      }
    });
    // At the hour the first step went to, the third channel is still on its first programme.
    await waitFor(async () => expect(await cell(/^Now on 3,/)).toHaveFocus());
  });

  it("the pad's steps are the guide's own, until there is nothing that way", async () => {
    show();
    const first = await cell(/^Now on 1,/);
    act(() => first.focus());
    const grid = screen.getByRole("grid", { name: "Guide" });
    const step = (direction: string) => {
      let left = true;
      act(() => {
        left = grid.dispatchEvent(new CustomEvent("pad-move", { detail: direction, cancelable: true }));
      });
      return !left;
    };
    expect(step("down")).toBe(true);
    await waitFor(async () => expect(await cell(/^Now on 2,/)).toHaveFocus());
    expect(step("up")).toBe(true);
    await waitFor(async () => expect(await cell(/^Now on 1,/)).toHaveFocus());
    // Up from the first channel is the page's to answer: the days, the tabs, the masthead.
    expect(step("up")).toBe(false);
  });

  it("the channels' names are a column of their own: down is the next name, right is what is on", async () => {
    show();
    await cell(/^Now on 1,/);
    const name = (n: number) => screen.getByRole("button", { name: `Watch Channel ${n}` });
    act(() => name(1).focus());
    fireEvent.keyDown(document.activeElement!, { key: "ArrowDown" });
    expect(name(2)).toHaveFocus();
    expect(await screen.findByText(/^Channel 2 · /)).toBeInTheDocument();
    fireEvent.keyDown(document.activeElement!, { key: "ArrowRight" });
    await waitFor(async () => expect(await cell(/^Now on 2,/)).toHaveFocus());
    act(() => name(3).focus());
    fireEvent.contextMenu(name(3));
    expect(screen.getByRole("dialog", { name: "Channel 3" })).toBeInTheDocument();
  });

  it("says in full what is looked at, and one place takes Tab", async () => {
    show();
    const first = await cell(/^Now on 1,/);
    expect(first).toHaveAttribute("tabindex", "0");
    expect(screen.getAllByRole("gridcell").filter((c) => c.tabIndex === 0)).toHaveLength(1);
    fireEvent.mouseEnter(await cell(/^Next on 2,/));
    expect(await screen.findByText(/^Channel 2 · /)).toBeInTheDocument();
  });

  it("what is on is watched at once; what is to come is asked about", async () => {
    show();
    fireEvent.click(await cell(/^Next on 1,/));
    const panel = screen.getByRole("dialog", { name: "Next on 1" });
    expect(useUi.getState().playing).toBeNull();
    expect(within(panel).queryByRole("button", { name: "Watch" })).toBeNull();
    expect(within(panel).getByRole("button", { name: "Record" })).toHaveFocus();
    act(() => useUi.getState().panelBack!());
    fireEvent.click(await cell(/^Now on 1,/));
    expect(useUi.getState().playing).toMatchObject({ channel: 1 });
  });
});

describe("back from the picture (Phase 25)", () => {
  it.each(["channels", "guide"] as const)("the %s take the focus to the channel just watched", async (liveTab) => {
    useUi.setState({ liveTab, playing: { target: "live://5", title: "Channel 5", mediaItemId: null, start: null, channel: 5 }, mini: false });
    act(() => useUi.getState().stopPlaying());
    expect(useUi.getState().liveLeft).toBe(5);
    show();
    await waitFor(() => expect(document.activeElement?.getAttribute("aria-label")).toMatch(liveTab === "guide" ? /^Now on 5,/ : /^Channel 5\./));
    expect(useUi.getState().liveLeft).toBeNull();
  });

  it("stopped in the corner of the page, it leaves the focus where it is", () => {
    useUi.setState({ playing: { target: "live://5", title: "Channel 5", mediaItemId: null, start: null, channel: 5 }, mini: true, liveLeft: null });
    act(() => useUi.getState().stopPlaying());
    expect(useUi.getState().liveLeft).toBeNull();
  });
});

describe("recordings and playlists (Phase 25)", () => {
  it("what runs, what waits and what there is, and removing asks first", async () => {
    recordings = [
      recording({ id: 1, state: "recording", start: NOW - 600, stop: NOW + 600, title: "Running" }),
      recording({ id: 2, title: "Waiting" }),
      recording({ id: 3, state: "done", title: "There", files: ["D:/Recordings/There.mkv"], bytes: 3e9, media_item_id: 7 }),
    ];
    useUi.setState({ liveTab: "recordings" });
    show();
    expect(await screen.findByRole("region", { name: "Recording now" })).toHaveTextContent("Running");
    fireEvent.click(within(screen.getByRole("region", { name: "To be recorded" })).getByRole("button", { name: "Do not record" }));
    expect(commands.liveStopRecording).toHaveBeenCalledWith(2);
    const there = screen.getByRole("region", { name: "Recorded" });
    fireEvent.click(within(there).getByRole("button", { name: "Watch" }));
    expect(useUi.getState().playing).toMatchObject({ target: "D:/Recordings/There.mkv", mediaItemId: 7 });
    fireEvent.click(within(there).getByRole("button", { name: "Remove There" }));
    expect(commands.liveRemoveRecording).not.toHaveBeenCalled();
    fireEvent.click(within(there).getByRole("button", { name: "To the Recycle Bin" }));
    expect(commands.liveRemoveRecording).toHaveBeenCalledWith(3, true);
  });

  it("a playlist's guide is written back only when it was changed", async () => {
    sources = [{ ...source, guide: "a guide at tv.example" }];
    useUi.setState({ liveTab: "playlists" });
    show();
    fireEvent.click(await screen.findByRole("button", { name: "Change" }));
    fireEvent.change(screen.getByLabelText("What to call it"), { target: { value: "Ours" } });
    fireEvent.click(screen.getByRole("button", { name: "Save" }));
    await waitFor(() => expect(commands.liveRename).toHaveBeenCalledWith(1, "Ours"));
    await waitFor(() => expect(screen.queryByLabelText("What to call it")).toBeNull());
    expect(commands.liveSetGuide).not.toHaveBeenCalled();
    fireEvent.click(screen.getByRole("button", { name: "Change" }));
    fireEvent.change(screen.getByLabelText("Its guide's address"), { target: { value: "https://tv.example/g.xml" } });
    fireEvent.click(screen.getByRole("button", { name: "Save" }));
    await waitFor(() => expect(commands.liveSetGuide).toHaveBeenCalledWith(1, "https://tv.example/g.xml"));
  });
});
