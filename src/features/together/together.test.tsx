import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import type { RoomView } from "@/lib/ipc";
import { useUi } from "@/lib/store";

/** Watching with a friend (Phase 27): the room as the page shows it, and the player in one. */
const ok = <T,>(data: T) => Promise.resolve({ status: "ok" as const, data });
const no = (error: string) => Promise.resolve({ status: "error" as const, error });
type Answer = ReturnType<typeof ok<null>> | ReturnType<typeof no>;

const commands = {
  togetherOpen: vi.fn((_name: string): Answer => ok(null)),
  togetherJoin: vi.fn((_code: string, _name: string): Answer => ok(null)),
  togetherSay: vi.fn((_text: string): Answer => ok(null)),
  togetherLeave: vi.fn(() => ok(null)),
  togetherSettings: vi.fn(() => ok({ name: "Sam", relay: "" })),
  playerOpen: vi.fn(() => ok(null)),
  playerClose: vi.fn(() => ok(null)),
  playerLayout: vi.fn((..._a: unknown[]) => ok(null)),
  playerAction: vi.fn((_a: { kind: string }) => ok(null)),
  playerCursor: vi.fn(() => ok(null)),
  playerPauseStill: vi.fn((_for: string) => ok("data:image/jpeg;base64,AAAA") as ReturnType<typeof ok<string>> | ReturnType<typeof no>),
  playerResumeVideo: vi.fn((_friend: boolean) => ok(null)),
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
  voiceStatus: vi.fn(() => ok({ available: false })),
  castDevices: vi.fn(() => ok([] as object[])),
  castStart: vi.fn(() => ok(null)),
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
const { RoomKeeper, RoomOffer, RoomChip } = await import("./RoomKeeper");
const { useRoom, chosenSpeed, news, otherCut } = await import("./room");
const { useToasts } = await import("@/lib/toast");
const { TogetherSection } = await import("@/features/settings/TogetherSection");

const FILM = { title: "Sunrise", year: 1927, season: null, episode: null, length: 5400, item: 7 };
const ALEX = { id: 0, name: "Alex", watching: true };
const SAM = { id: 1, name: "Sam", watching: false };
/** Alex's own view of their room, and Sam's of the same. */
const MINE: RoomView = {
  leading: true, phase: "in", why: null, me: 0, people: [ALEX], film: FILM, waiting_for: [], said: [], apart: null,
  code: "ABCD-EFGH", outside: null,
};
const THEIRS: RoomView = { ...MINE, leading: false, me: 1, people: [ALEX, SAM], code: null };
const say = (room: RoomView) => act(() => events.on["together"]?.({ payload: room }));
const film = (state: object) => act(() => events.on["player-state"]?.({ payload: { ...HERE, ...state } }));
const toasts = () => useToasts.getState().toasts.map((t) => t.text);
const HERE = {
  open: 1, position: 600, duration: 5400, paused: false, buffered_until: 700, volume: 80, muted: false, speed: 1,
  hwdec: null, ended: false, started: true, chapter: null, dropped_frames: 0, stall: null, tracks: [], elsewhere: null,
};

let client: QueryClient;
async function show(what: "page" | "player") {
  if (what === "player") useUi.setState({ playing: { target: "C:/films/a.mkv", title: "Sunrise", mediaItemId: 7, start: null } });
  render(
    <QueryClientProvider client={client}>
      <RoomKeeper />
      {what === "page" ? <><RoomChip compact={false} /><RoomOffer /></> : <PlayerScreen />}
    </QueryClientProvider>,
  );
  await waitFor(() => expect(events.on["together"]).toBeDefined());
  if (what === "player") {
    await waitFor(() => expect(events.on["player-state"]).toBeDefined());
    film({});
  }
}

beforeAll(() => {
  Object.assign(window, { __TAURI_INTERNALS__: {} });
  // As WebView2 does now: it answers, and an effect must not return that.
  Element.prototype.scrollIntoView = (() => Promise.resolve()) as unknown as typeof Element.prototype.scrollIntoView;
  globalThis.ResizeObserver = class {
    observe() {}
    unobserve() {}
    disconnect() {}
  } as unknown as typeof ResizeObserver;
});
beforeEach(() => {
  client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  vi.clearAllMocks();
  events.on = {};
  useToasts.setState({ toasts: [] });
  useRoom.setState({ room: null, shown: false, reading: 0 });
  useUi.setState({ mini: false, playing: null, playOnOpen: null });
});

describe("a room, over a page", () => {
  it("is opened under a name, and gives a code to send", async () => {
    const wrote = vi.fn((_t: string) => Promise.resolve());
    Object.assign(navigator, { clipboard: { writeText: wrote } });
    await show("page");
    act(() => useRoom.getState().show());
    const panel = await screen.findByRole("dialog", { name: "Watch together" });
    await waitFor(() => expect(within(panel).getByLabelText("Your name")).toHaveValue("Sam"));
    fireEvent.change(within(panel).getByLabelText("Your name"), { target: { value: "Alex" } });
    fireEvent.click(within(panel).getByRole("button", { name: "Open a room" }));
    await waitFor(() => expect(commands.togetherOpen).toHaveBeenCalledWith("Alex"));
    say({ ...MINE, film: null });
    expect(within(panel).getByText(/Nobody else has come yet/)).toBeInTheDocument();
    expect(within(panel).getByText(/Play a film or an episode/)).toBeInTheDocument();
    const button = within(panel).getByRole("button", { name: "Copy" });
    expect(button).toHaveFocus();
    fireEvent.click(button);
    await waitFor(() => expect(wrote).toHaveBeenCalledWith("ABCD-EFGH"));
    expect(await within(panel).findByRole("button", { name: /Copied/ })).toBeInTheDocument();
  });

  it("says whom it cannot let in, and why", async () => {
    await show("page");
    act(() => useRoom.getState().show());
    say({ ...MINE, outside: "Your router would not open a door, so a friend outside your home cannot reach you without a relay." });
    expect(await screen.findByText(/would not open a door.*In your home it works as it is/)).toBeInTheDocument();
    // Somebody came all the same: it has been answered.
    say({ ...MINE, people: [ALEX, SAM], outside: "Your router would not open a door." });
    expect(screen.queryByText(/would not open a door/)).not.toBeInTheDocument();
  });

  it("gives the focus back to whatever opened it", async () => {
    await show("page");
    say(MINE);
    const chip = screen.getByRole("button", { name: "Watch together, 1 here" });
    chip.focus();
    fireEvent.click(chip);
    const panel = await screen.findByRole("dialog", { name: "Watch together" });
    await waitFor(() => expect(panel).toContainElement(document.activeElement as HTMLElement));
    act(() => useUi.getState().panelBack?.());
    expect(chip).toHaveFocus();
  });

  it("is come into by a code, and what is wrong with one is said", async () => {
    commands.togetherJoin.mockImplementationOnce(() => no("A letter of the code is wrong or missing. Copy the whole of it."));
    await show("page");
    act(() => useRoom.getState().show());
    const code = await screen.findByLabelText("A friend's code");
    await waitFor(() => expect(screen.getByLabelText("Your name")).toHaveValue("Sam"));
    expect(screen.getByRole("button", { name: "Join them" })).toBeDisabled();
    fireEvent.submit(screen.getByRole("form", { name: "Join a friend" }));
    expect(commands.togetherJoin).not.toHaveBeenCalled();
    fireEvent.change(code, { target: { value: "ABCD-EFGX" } });
    fireEvent.click(screen.getByRole("button", { name: "Join them" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("A letter of the code is wrong");
    expect(commands.togetherJoin).toHaveBeenCalledWith("ABCD-EFGX", "Sam");
  });

  it("offers a friend's film to whoever is in their room, from their own catalogue", async () => {
    await show("page");
    say(THEIRS);
    const offer = screen.getByRole("region", { name: "In a friend's room" });
    expect(offer).toHaveTextContent("Alex is watching Sunrise (1927).");
    fireEvent.click(within(offer).getByRole("button", { name: "Watch it too" }));
    expect(useUi.getState().playOnOpen).toBe(7);
    say({ ...THEIRS, film: { ...FILM, item: null } });
    expect(screen.getByRole("region", { name: "In a friend's room" })).toHaveTextContent("which your catalogue does not have");
    expect(screen.queryByRole("button", { name: "Watch it too" })).toBeNull();
    // Nor is one who is watching something, and the host is offered nothing: it is their film.
    say(THEIRS);
    act(() => useUi.setState({ playing: { target: "C:/films/a.mkv", title: "Sunrise", mediaItemId: 7, start: null } }));
    expect(screen.queryByRole("region", { name: "In a friend's room" })).toBeNull();
    act(() => useUi.setState({ playing: null }));
    say(MINE);
    expect(screen.queryByRole("region", { name: "In a friend's room" })).toBeNull();
  });

  it("is counted in the masthead while there is one", async () => {
    await show("page");
    expect(screen.queryByRole("button", { name: /Watch together/ })).toBeNull();
    say({ ...MINE, people: [ALEX, SAM] });
    fireEvent.click(screen.getByRole("button", { name: "Watch together, 2 here" }));
    expect(await screen.findByRole("dialog", { name: "Watch together" })).toBeInTheDocument();
    act(() => useUi.getState().panelBack?.());
    expect(screen.queryByRole("dialog", { name: "Watch together" })).toBeNull();
    say({ ...MINE, phase: "over", why: "You closed the room." });
    expect(screen.queryByRole("button", { name: /Watch together/ })).toBeNull();
  });

  it("tells of who comes and goes, and of what is said while its panel is shut", async () => {
    await show("page");
    say(MINE);
    expect(toasts()).toEqual([]);
    say({ ...MINE, people: [ALEX, SAM] });
    expect(toasts()).toEqual(["Sam is here."]);
    const hello = { name: "Sam", text: "is that the tram?", mine: false };
    say({ ...MINE, people: [ALEX, SAM], said: [hello] });
    expect(toasts().at(-1)).toBe("Sam: is that the tram?");
    act(() => useRoom.getState().show());
    await screen.findByRole("dialog", { name: "Watch together" });
    const before = toasts().length;
    say({ ...MINE, people: [ALEX, SAM], said: [hello, { name: "Alex", text: "it is", mine: true }, { ...hello, text: "ah" }] });
    expect(toasts()).toHaveLength(before);
    expect(screen.getByRole("dialog", { name: "Watch together" })).toHaveTextContent("You it is");
    act(() => useRoom.getState().hide());
    say(MINE);
    expect(toasts().at(-1)).toBe("Sam left.");
  });
});

describe("the player in a room", () => {
  it("pauses and plays its page as a friend pauses and plays the film", async () => {
    await show("player");
    say(MINE);
    film({ paused: true });
    // Not at once: every press of one's own looks like this for a moment.
    expect(screen.queryByRole("dialog", { name: "Paused" })).toBeNull();
    expect(await screen.findByRole("dialog", { name: "Paused" }, { timeout: 2000 })).toBeInTheDocument();
    expect(commands.playerPauseStill).toHaveBeenCalledWith("friend");
    film({ paused: false });
    await waitFor(() => expect(screen.queryByRole("dialog", { name: "Paused" })).toBeNull(), { timeout: 2000 });
    expect(commands.playerResumeVideo).toHaveBeenCalledWith(true);
    expect(commands.playerAction).not.toHaveBeenCalled();
  });

  it("does not flicker for a pause that is over at once, nor for a press on its way", async () => {
    await show("player");
    say(MINE);
    film({ paused: true });
    await new Promise((r) => setTimeout(r, 200));
    film({ paused: false });
    await new Promise((r) => setTimeout(r, 500));
    expect(commands.playerPauseStill).not.toHaveBeenCalled();
  });

  it("has its panel in the player, and not a page's over it", async () => {
    act(() => useRoom.getState().show());
    await show("player");
    say(MINE);
    expect(screen.queryByRole("dialog", { name: "Watch together" })).toBeNull();
    say({ ...MINE, people: [ALEX, { ...SAM, watching: true }], waiting_for: ["Sam"] });
    fireEvent.keyDown(window, { key: "w" });
    const panel = await screen.findByRole("dialog", { name: "Watch together" });
    expect(within(panel).getByText("loading")).toBeInTheDocument();
  });

  it("is not sent to a television while a friend is here, nor paused to be", async () => {
    commands.castDevices.mockImplementation(() => ok([{ id: "tv", name: "Sitting room", model: null, chromecast: false }]));
    await show("player");
    say(MINE);
    fireEvent.click(screen.getByRole("button", { name: "Play on" }));
    fireEvent.click(await screen.findByRole("button", { name: /Sitting room/ }));
    expect(await screen.findByRole("alert")).toHaveTextContent("Leave the room first");
    expect(commands.playerPauseStill).not.toHaveBeenCalled();
    expect(commands.castStart).not.toHaveBeenCalled();
  });

  it("leaves the page alone when there is no room", async () => {
    await show("player");
    film({ paused: true });
    await new Promise((r) => setTimeout(r, 700));
    expect(screen.queryByRole("dialog", { name: "Paused" })).toBeNull();
  });

  it("lets go of a pause that was over before the page heard of it", async () => {
    commands.playerPauseStill.mockImplementationOnce(() => no("it is playing"));
    await show("player");
    say(MINE);
    film({ paused: true });
    await waitFor(() => expect(commands.playerPauseStill).toHaveBeenCalled(), { timeout: 2000 });
    film({ paused: false });
    await waitFor(() => expect(screen.queryByRole("dialog", { name: "Paused" })).toBeNull());
    expect(commands.playerAction).not.toHaveBeenCalled();
  });

  it("keeps the picture up while everybody waits, and says for whom", async () => {
    await show("player");
    say({ ...MINE, people: [ALEX, { ...SAM, watching: true }], waiting_for: ["Sam"] });
    film({ paused: true });
    expect(screen.getByRole("status", { name: "Waiting for a friend" })).toHaveTextContent("Waiting for Sam");
    await new Promise((r) => setTimeout(r, 700));
    expect(screen.queryByRole("dialog", { name: "Paused" })).toBeNull();
    expect(commands.playerPauseStill).not.toHaveBeenCalled();
  });

  it("is left without stopping the film for those who stay", async () => {
    await show("player");
    say(MINE);
    fireEvent.click(screen.getByRole("button", { name: "Back" }));
    await waitFor(() => expect(commands.playerPauseStill).toHaveBeenCalledWith("leaving"));
  });

  it("opens on W, and what is typed there does nothing to the film", async () => {
    await show("player");
    say({ ...MINE, people: [ALEX, SAM] });
    fireEvent.keyDown(window, { key: "w" });
    const panel = await screen.findByRole("dialog", { name: "Watch together" });
    const line = within(panel).getByLabelText("Say something");
    fireEvent.keyDown(line, { key: "m" });
    fireEvent.keyDown(line, { key: " " });
    expect(commands.playerAction).not.toHaveBeenCalled();
    expect(commands.playerPauseStill).not.toHaveBeenCalled();
    fireEvent.change(line, { target: { value: "  hello  " } });
    fireEvent.click(within(panel).getByRole("button", { name: "Send" }));
    await waitFor(() => expect(commands.togetherSay).toHaveBeenCalledWith("hello"));
    expect(line).toHaveValue("");
    fireEvent.keyDown(line, { key: "Escape" });
    expect(screen.queryByRole("dialog", { name: "Watch together" })).toBeNull();
  });

  it("does not show the hundredths a difference is walked off with, and leaves the speed to the host", async () => {
    await show("player");
    say({ ...THEIRS, people: [ALEX, { ...SAM, watching: true }] });
    film({ speed: 1.04 });
    expect(screen.queryByText(/1\.04×/)).toBeNull();
    fireEvent.keyDown(window, { key: "]" });
    expect(await screen.findByText("Alex sets the speed")).toBeInTheDocument();
    expect(commands.playerAction).not.toHaveBeenCalled();
  });

  it("is not offered while the film is on another screen, nor is what only this PC's picture and sound can do", async () => {
    await show("player");
    fireEvent.click(await screen.findByRole("button", { name: "More" }));
    const menu = await screen.findByRole("dialog", { name: "Player menu" });
    expect(within(menu).getByRole("button", { name: /Watch together/ })).toBeInTheDocument();
    expect(within(menu).getByRole("region", { name: "Sound timing" })).toBeInTheDocument();
    film({ elsewhere: { name: "Living room", loading: false, made: null } });
    await waitFor(() => expect(within(menu).queryByRole("button", { name: /Watch together/ })).toBeNull());
    expect(within(menu).queryByRole("region", { name: "Sound timing" })).toBeNull();
    expect(within(menu).getByRole("button", { name: /Play on/ })).toBeInTheDocument();
  });

  it("says when the two copies are not the same cut", async () => {
    await show("player");
    say({ ...THEIRS, people: [ALEX, { ...SAM, watching: true }], film: { ...FILM, length: 5160 } });
    fireEvent.keyDown(window, { key: "w" });
    expect(await screen.findByText(/Your copy is 4 minutes longer/)).toBeInTheDocument();
  });
});

describe("Settings, Watch together", () => {
  it("opens the way to a room, and is called yours once there is one", async () => {
    await show("page");
    render(
      <QueryClientProvider client={client}>
        <TogetherSection />
      </QueryClientProvider>,
    );
    fireEvent.click(await screen.findByRole("button", { name: "Open or join a room" }));
    expect(useRoom.getState().shown).toBe(true);
    say(MINE);
    expect(await screen.findByRole("button", { name: "Your room" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Open or join a room" })).toBeNull();
  });
});

describe("what a room is said to be", () => {
  it("has news only of what changed", () => {
    expect(news(null, THEIRS)).toEqual([]);
    const calling: RoomView = { ...THEIRS, phase: "calling", people: [SAM], film: null };
    expect(news(calling, THEIRS)).toEqual(["You are in Alex's room.", "Alex is watching Sunrise (1927)."]);
    expect(news({ ...calling, film: FILM }, THEIRS)).toHaveLength(2);
    expect(news(THEIRS, { ...THEIRS, phase: "lost" })).toEqual(["The line to Alex broke. Trying again…"]);
    expect(news({ ...THEIRS, phase: "lost" }, THEIRS)).toEqual(["Back with Alex."]);
    expect(news(THEIRS, { ...THEIRS, phase: "over", why: "Alex closed the room." })).toEqual(["Alex closed the room."]);
    const third = { ...THEIRS, film: { title: "Dark", year: 2017, season: 1, episode: 3, length: null, item: null } };
    expect(news(THEIRS, third)).toEqual(["Alex is watching Dark, season 1 episode 3."]);
    expect(news(THEIRS, { ...THEIRS, film: { ...FILM, length: 5401 } })).toEqual([]);
    expect(news(THEIRS, { ...THEIRS, said: [{ name: "Sam", text: "hello", mine: true }] })).toEqual([]);
  });

  it("finds the new lines when the oldest have been let go of", () => {
    const line = (n: number) => ({ name: "Alex", text: `line ${n}`, mine: false });
    const lines = (from: number) => Array.from({ length: 200 }, (_, i) => line(from + i));
    expect(news({ ...THEIRS, said: lines(0) }, { ...THEIRS, said: lines(2) })).toEqual(["Alex: line 200", "Alex: line 201"]);
    expect(news({ ...THEIRS, said: lines(0) }, { ...THEIRS, said: lines(0) })).toEqual([]);
  });

  it("tells another cut from a rounding of the same one", () => {
    expect(otherCut(5400, 5403)).toBeNull();
    expect(otherCut(5400, null)).toBeNull();
    expect(otherCut(5400, 5360)).toMatch(/40 seconds shorter/);
  });

  it("rounds a follower's speed to one somebody could have chosen", () => {
    expect([1.06, 0.94, 1.325, 2.12].map((s) => chosenSpeed(s, true))).toEqual([1, 1, 1.25, 2]);
    expect(chosenSpeed(1.1, false)).toBe(1.1);
  });
});
