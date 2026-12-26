import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { MadeView, SubtitlesMade } from "@/lib/ipc";

const ok = <T,>(data: T) => Promise.resolve({ status: "ok" as const, data });
let view: MadeView;
const commands = {
  subtitlesMadeStatus: vi.fn(() => Promise.resolve(view)),
  subtitlesGetModel: vi.fn(() => {
    view = { ...view, ready: true };
    return ok(null);
  }),
  subtitlesMake: vi.fn((title: string) => {
    view = { ...view, making: { title, playing: true, done: 0 } };
    return ok(null);
  }),
  subtitlesMakeStop: vi.fn(() => Promise.resolve()),
};
const events = new Map<string, (e: { payload: unknown }) => void>();
vi.mock("@/lib/ipc", () => ({ commands }));
vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn((name: string, handler: (e: { payload: unknown }) => void) => {
    events.set(name, handler);
    return Promise.resolve(() => undefined);
  }),
}));
const { MadeHere, whatTheyAre } = await import("./MadeHere");
const { howItEnded } = await import("@/lib/madeSubtitles");

const tell = (e: SubtitlesMade) => act(() => events.get("subtitles-made")?.({ payload: e }));
function renderIt() {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  return render(
    <QueryClientProvider client={client}>
      <MadeHere title="Sunrise" />
    </QueryClientProvider>,
  );
}

describe("Subtitles made on this PC, in the player (D100)", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    view = { allowed: true, ready: false, bytes: 251_590_062, spoken: "en", making: null };
  });

  it("says the size first; one press fetches the model and then makes them, and focus never leaves the row", async () => {
    renderIt();
    const row = await screen.findByRole("button", { name: /Make them on this PC.*252 MB, once/ });
    expect(screen.getByText(/Nothing leaves this PC/)).toBeInTheDocument();
    expect(commands.subtitlesGetModel).not.toHaveBeenCalled();
    row.focus();
    fireEvent.click(row);
    await waitFor(() => expect(commands.subtitlesMake).toHaveBeenCalledWith("Sunrise"));
    expect(commands.subtitlesGetModel).toHaveBeenCalledTimes(1);
    const making = await screen.findByRole("button", { name: "Making subtitles, stop" });
    expect(making).toHaveFocus();
    tell({ title: "Sunrise", done: 0.349, ended: false, problem: null });
    expect(making).toHaveTextContent("Making subtitles 34%");
    fireEvent.click(making);
    expect(commands.subtitlesMakeStop).toHaveBeenCalledTimes(1);
  });

  it("for another film, says which, and offers to stop that one", async () => {
    view = { ...view, ready: true, making: { title: "Nosferatu", playing: false, done: 0.5 } };
    renderIt();
    expect(await screen.findByRole("button", { name: "Making them for Nosferatu, stop" })).toHaveTextContent("50%");
  });

  it("says why when it could not start, in the row's own place", async () => {
    view = { ...view, ready: true };
    commands.subtitlesMake.mockImplementationOnce(
      () => Promise.resolve({ status: "error", error: "nothing is playing" }) as never,
    );
    renderIt();
    fireEvent.click(await screen.findByRole("button", { name: "Make them on this PC" }));
    expect(await screen.findByRole("status")).toHaveTextContent("nothing is playing");
  });

  it("on a PC that does not run it, there is nothing at all", async () => {
    view = { ...view, allowed: false };
    const { container } = renderIt();
    await waitFor(() => expect(commands.subtitlesMadeStatus).toHaveBeenCalled());
    expect(container).toBeEmptyDOMElement();
  });

  it("calls a translation what it is, and is quiet about being stopped", () => {
    expect(whatTheyAre("de")).toBe("Its German, put into English: the gist, not every word.");
    expect(whatTheyAre("en")).not.toMatch(/gist/);
    expect(whatTheyAre(null)).toMatch(/Another language is put into English: the gist/);
    const end = { title: "Sunrise", ended: true, problem: null };
    expect(howItEnded({ ...end, done: 1 })).toBe("The subtitles for Sunrise are made, and kept with it.");
    expect(howItEnded({ ...end, done: 0 })).toBeNull();
    expect(howItEnded({ ...end, done: 0, problem: "no sound" })).toMatch(/were not made: no sound/);
    expect(howItEnded({ ...end, ended: false, done: 0.2 })).toBeNull();
  });
});
