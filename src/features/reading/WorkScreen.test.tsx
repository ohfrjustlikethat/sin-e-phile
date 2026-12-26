import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { FromSources, LikeIt, PartKey, WorkPart, WorkView } from "@/lib/ipc";
import { useUi } from "@/lib/store";

const ok = <T,>(data: T) => Promise.resolve({ status: "ok" as const, data });

const part = (id: number, name: string, more: Partial<WorkPart> = {}): WorkPart => ({
  id, name, cover: null, here: true, fetched: false, path: null, standing: "unread", progress: null, volume: null, chapter: null, from: null, ...more,
});
const READ = { standing: "finished" } as const;
const AWAY = { here: false, standing: "finished" } as const;

const WORK: WorkView = {
  card: { id: 7, title: "Harbour Lights", year: 1998, form: "manga", made_by: "Aya Mori", genres: ["Drama"], cover: null, here: 3, note: null, progress: null },
  makers: [{ name: "Aya Mori", did: "Story" }, { name: "Ken Sato", did: "Art" }],
  genres: ["Drama", "Mystery"],
  audience: "seinen",
  ended: 2004,
  volumes: 12,
  chapters: 140,
  about: "A lighthouse keeper finds a boat.",
  article: "https://en.wikipedia.org/wiki/Harbour_Lights",
  parts: [part(1, "Volume 1"), part(2, "Volume 2"), part(3, "Volume 3")],
  next: { part: 1, name: "Volume 1", begun: false },
  saved: false,
  on_screen: [],
};

const NOBODY: FromSources = { asked: false, silent: [], offered: 0, parts: [], next: null, languages: [], language: null };

const commands = {
  fromSources: vi.fn((_id: number, _language: string | null) => ok<FromSources>(NOBODY)),
  takePart: vi.fn((_id: number, _part: PartKey) => ok(50)),
  work: vi.fn((_id: number) => ok<WorkView | null>(WORK)),
  likeIt: vi.fn((_id: number) => ok<LikeIt>({ to_watch: [], to_read: [] })),
  markRead: vi.fn((_id: number, _whole: boolean, _read: boolean) => ok(null)),
  setWatchlisted: vi.fn(() => ok(null)),
  titleRating: vi.fn(() => ok(null)),
  titleLists: vi.fn(() => ok([])),
  showRatings: vi.fn(() => ok({ seasons: [], average: null })),
};
vi.mock("@/lib/ipc", () => ({ commands }));
const { WorkScreen, apartName, kindOf, partWay, reached, whatIsHere } = await import("./WorkScreen");

const show = async (more: Partial<WorkView> = {}) => {
  commands.work.mockReturnValue(ok({ ...WORK, ...more }));
  render(
    <QueryClientProvider client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}>
      <WorkScreen id={7} />
    </QueryClientProvider>,
  );
  await screen.findByRole("heading", { level: 1, name: "Harbour Lights" });
};

// jsdom has none, and a rail watches its own width.
vi.stubGlobal("ResizeObserver", class { observe() {} unobserve() {} disconnect() {} });
beforeEach(() => {
  vi.clearAllMocks();
  commands.fromSources.mockReturnValue(ok(NOBODY));
});

describe("a work's page (Phase 26)", () => {
  it("opens the next part, and says what of it is here, who made it and for whom", async () => {
    await show();
    fireEvent.click(screen.getByRole("button", { name: "Read: Volume 1" }));
    expect(useUi.getState().book).toBe(1);
    expect(screen.getByText("All 3 volumes on this PC")).toBeInTheDocument();
    expect(screen.getByText("Aya Mori, Ken Sato · 1998–2004 · Manga")).toBeInTheDocument();
    expect(screen.getByText("Story")).toBeInTheDocument();
    expect(screen.getByText("Art")).toBeInTheDocument();
    expect(screen.getByText(/From “Harbour Lights” on Wikipedia/)).toBeInTheDocument();
  });

  it("goes on from the middle of a part", async () => {
    await show({ parts: [part(1, "Volume 1", { standing: "begun", progress: 0.42 }), part(2, "Volume 2")], next: { part: 1, name: "Volume 1", begun: true } });
    expect(screen.getByRole("button", { name: "Go on: Volume 1" })).toBeInTheDocument();
    expect(screen.getByText("42% of the way through Volume 1")).toBeInTheDocument();
  });

  it("shows what is like it once that is known, and is itself there before", async () => {
    let told = (_: { status: "ok"; data: LikeIt }) => {};
    commands.likeIt.mockReturnValueOnce(new Promise((done) => (told = done)));
    await show();
    expect(screen.queryByText("Like it, to read")).toBeNull();
    told({ status: "ok", data: { to_watch: [], to_read: [{ ...WORK.card, id: 9, title: "Night Ferry" }] } });
    expect(await screen.findByRole("heading", { name: "Like it, to read" })).toBeInTheDocument();
    expect(screen.getByText("By what it is about, and by who loves it")).toBeInTheDocument();
    expect(commands.likeIt).toHaveBeenCalledWith(7);
  });

  it("offers what was read to the end again", async () => {
    await show({ parts: [part(1, "Volume 1", READ), part(2, "Volume 2", READ)] });
    expect(screen.getByRole("button", { name: "Read again: Volume 1" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Read", pressed: true })).toBeInTheDocument();
  });

  it("marks one part read with a right click, and all of it with its button", async () => {
    await show();
    fireEvent.contextMenu(screen.getByRole("button", { name: /^Volume 2/ }));
    await waitFor(() => expect(commands.markRead).toHaveBeenLastCalledWith(2, false, true));
    fireEvent.click(screen.getByRole("button", { name: "Mark as read" }));
    await waitFor(() => expect(commands.markRead).toHaveBeenLastCalledWith(7, true, true));
  });

  it("says how far somebody is in one that is not here, and does not call it read", async () => {
    await show({ parts: [part(9, "Chapter 92", AWAY)], next: null });
    expect(screen.getByText(/^You have read to chapter 92\. Not on this PC\./)).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Mark as read", pressed: false })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Your folders" })).toBeInTheDocument();
  });

  it("says plainly that one is not here", async () => {
    await show({ parts: [], next: null });
    expect(screen.getByText(/^Not on this PC\. When a file of it/)).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Mark as read" })).toBeNull();
  });
});

describe("what the person's own sources have", () => {
  const TIDE = { here: false, from: "Tidewater" } as const;
  const said = (more: Partial<FromSources>) => commands.fromSources.mockReturnValue(ok({ ...NOBODY, asked: true, ...more }));
  const CHAPTERS = [
    part(1, "Chapter 1", { from: "Tidewater", standing: "finished" }),
    part(-1, "Chapter 2: The Pier", { ...TIDE, chapter: 2 }),
    part(-2, "Chapter 3", { ...TIDE, chapter: 3 }),
  ];
  const SAID = { parts: CHAPTERS, offered: 2, next: { part: -1, name: "Chapter 2: The Pier", begun: true }, languages: ["en", "de"], language: "en" };

  it("opens a chapter that is not here like one that is, and makes it a part of the work first", async () => {
    useUi.setState({ book: null });
    said(SAID);
    await show();
    fireEvent.click(await screen.findByRole("button", { name: "Go on: Chapter 2" }));
    await waitFor(() => expect(useUi.getState().book).toBe(50));
    expect(commands.takePart).toHaveBeenCalledWith(7, { name: "Chapter 2: The Pier", volume: null, chapter: 2, read: false });
    expect(screen.getByText("The Pier")).toBeInTheDocument();
    expect(screen.getByText(/1 chapter on this PC, 2 more from Tidewater$/)).toBeInTheDocument();
  });

  it("is read in another language when somebody says so", async () => {
    said(SAID);
    await show();
    fireEvent.change(await screen.findByRole("combobox", { name: "Read in" }), { target: { value: "de" } });
    await waitFor(() => expect(commands.fromSources).toHaveBeenLastCalledWith(7, "de"));
  });

  it("lists nothing that nobody has and nobody read", async () => {
    said({ ...SAID, parts: [...CHAPTERS, part(8, "Chapter 8", { here: false }), part(9, "Chapter 9", AWAY)] });
    await show();
    expect(await screen.findByRole("button", { name: /^Chapter 9/ })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /^Chapter 8/ })).toBeNull();
  });

  it("marks one that is not here read", async () => {
    said(SAID);
    await show();
    fireEvent.contextMenu(await screen.findByRole("button", { name: /^Chapter 3/ }));
    await waitFor(() => expect(commands.markRead).toHaveBeenLastCalledWith(50, false, true));
  });

  it("says who was asked in vain", async () => {
    said({});
    await show({ parts: [], next: null });
    expect(await screen.findByText(/^Not on this PC\. Your sources do not have it\./)).toBeInTheDocument();
  });

  it("says who did not answer, which is not the same", async () => {
    said({ silent: ["Tidewater"] });
    await show({ parts: [], next: null });
    expect(await screen.findByText(/^Not on this PC\. Tidewater did not answer\./)).toBeInTheDocument();
  });
});

describe("how far somebody is", () => {
  const known = (parts: WorkPart[], volumes: number | null = null, chapters: number | null = null) => ({ parts, volumes, chapters });

  it("is said by a part read elsewhere only when nothing here was read after it", () => {
    const away = part(9, "Chapter 162", AWAY);
    expect(reached(known([part(1, "Volume 1"), away]))).toBe(away);
    expect(reached(known([away, part(1, "Volume 1", READ)]))).toBeNull();
    expect(reached(known([part(1, "Volume 1", { here: false })]))).toBeNull();
    expect(whatIsHere(known([part(1, "Volume 1"), part(2, "Volume 2"), away]))).toBe("2 volumes on this PC. You have read to chapter 162.");
  });

  it("is all of it only at its last chapter", () => {
    const at = (name: string) => [part(1, name, AWAY)];
    expect(partWay(known(at("Chapter 162"), 18, 162))).toBe(false);
    expect(partWay(known(at("Chapter 161"), 18, 162))).toBe(true);
    expect(partWay(known(at("Volume 18"), 18, 162))).toBe(false);
    expect(partWay(known(at("Volume 17"), 18, 162))).toBe(true);
    // One that is still coming out has no length: there is more of it.
    expect(partWay(known(at("Chapter 162")))).toBe(true);
    // A book of one file that was read and deleted was read.
    expect(partWay(known(at("Harbour Lights")))).toBe(false);
  });

  it("tells a chapter's number from its name", () => {
    expect(apartName("Chapter 10.5: The Pier: Night")).toEqual(["Chapter 10.5", "The Pier: Night"]);
    expect(apartName("Volumes 1–3")).toEqual(["Volumes 1–3", null]);
    expect(apartName("Harbour Lights: The Return")).toEqual(["Harbour Lights: The Return", null]);
  });

  it("counts what is here", () => {
    expect(whatIsHere(known([part(1, "Harbour Lights")]))).toBe("On this PC");
    expect(whatIsHere(known([part(1, "Volume 1"), part(2, "Volume 2")]))).toBe("Both volumes on this PC");
    expect(whatIsHere(known([part(1, "Volume 1"), part(2, "Volume 2", { here: false })]))).toBe("1 of 2 volumes on this PC");
    // What was fetched to be read is nobody's own.
    const lent = part(1, "Chapter 1", { fetched: true, from: "Tidewater" });
    expect(whatIsHere(known([lent, part(2, "Chapter 2", { here: false, from: "Tidewater" })]))).toBe("From Tidewater");
    // Somebody who is as far as it goes, by a list kept elsewhere.
    const read = part(2, "Chapter 2: The Pier", { here: false, from: "Tidewater", standing: "finished" });
    expect(whatIsHere(known([{ ...lent, standing: "finished" }, read]))).toBe("From Tidewater. You have read to chapter 2: The Pier.");
    expect(whatIsHere(known([{ ...lent, standing: "finished" }, read, part(3, "Chapter 3", { from: "Tidewater" })]))).not.toMatch(/You have read/);
    expect(whatIsHere(known([{ ...lent, from: null }, part(2, "Chapter 2", { here: false })]))).toBe("1 chapter still here from before");
    expect(kindOf([part(1, "Volume 1"), part(2, "Annual")])).toBe("part");
  });
});
