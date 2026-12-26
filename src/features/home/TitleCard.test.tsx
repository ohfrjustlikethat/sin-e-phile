import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { beforeEach, describe, expect, it, vi } from "vitest";

const ok = <T,>(data: T) => Promise.resolve({ status: "ok" as const, data });
let sources = { posters: false, tmdb: false, previews: true };
const commands = {
  artworkSettings: vi.fn(() => ok(sources)),
  setShowPosters: vi.fn((on: boolean) => {
    sources = { ...sources, posters: on };
    return ok(null);
  }),
  poster: vi.fn((_id: number) => ok<string | null>("data:image/webp;base64,UklGRg==")),
  previewFrame: vi.fn((_id: number, index: number) => ok<string | null>(`data:image/jpeg;base64,FRAME${index}`)),
  setShowPreviews: vi.fn((on: boolean) => {
    sources = { ...sources, previews: on };
    return ok(null);
  }),
  playableIds: vi.fn(() => ok([] as number[])),
  libraryTitles: vi.fn((_shows: boolean) => ok([] as { id: number }[])),
};
vi.mock("@/lib/ipc", () => ({ commands }));
const { TitleCard } = await import("./TitleCard");
const { ArtworkSection } = await import("@/features/settings/ArtworkSection");

function show(ui: React.ReactNode) {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  return render(<QueryClientProvider client={client}>{ui}</QueryClientProvider>);
}

const film = { id: "7", title: "Nosferatu", year: 1922, director: "F. W. Murnau" };

describe("Posters, only when chosen (ADR-0048)", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    sources = { posters: false, tmdb: false, previews: true };
  });

  it("asks for nothing and keeps the designed text card when no source is on", async () => {
    const { container } = show(<TitleCard id={7} film={film} onOpen={() => {}} />);
    await waitFor(() => expect(commands.artworkSettings).toHaveBeenCalled());
    expect(commands.poster).not.toHaveBeenCalled();
    expect(container.querySelector("img")).toBeNull();
    expect(screen.getByText("Nosferatu")).toBeInTheDocument();
  });

  it("a title on this PC shows its own picture with no poster source chosen (I24)", async () => {
    commands.libraryTitles.mockImplementation((shows: boolean) => ok(shows ? [] : [{ id: 7 }]));
    const { container } = show(<TitleCard id={7} film={film} onOpen={() => {}} />);
    await waitFor(() => expect(commands.poster).toHaveBeenCalledWith(7));
    await waitFor(() => expect(container.querySelector("img")?.getAttribute("src")).toMatch(/^data:image\/webp/));
    commands.libraryTitles.mockImplementation(() => ok([]));
  });

  it("shows the poster once posters are on", async () => {
    sources = { posters: true, tmdb: false, previews: true };
    const { container } = show(<TitleCard id={7} film={film} onOpen={() => {}} />);
    await waitFor(() => expect(commands.poster).toHaveBeenCalledWith(7));
    await waitFor(() => expect(container.querySelector("img")?.getAttribute("src")).toMatch(/^data:image\/webp/));
  });

  it("the switch says what it sends, saves, and says it is on", async () => {
    const { useToasts } = await import("@/lib/toast");
    show(<ArtworkSection />);
    const toggle = await screen.findByRole("switch", { name: /Show posters/ });
    expect(screen.getByText(/sees which titles you look at, and nothing else/)).toBeInTheDocument();
    await waitFor(() => expect(toggle).toBeEnabled());
    fireEvent.click(toggle);
    await waitFor(() => expect(commands.setShowPosters).toHaveBeenCalledWith(true));
    await waitFor(() => expect(useToasts.getState().toasts.at(-1)?.text).toMatch(/^Posters on/));
  });
});

describe("Hover previews for films on this PC (Phase 22, D96)", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    sources = { posters: false, tmdb: false, previews: true };
    commands.libraryTitles.mockImplementation((shows: boolean) => ok(shows ? [] : [{ id: 7 }]));
  });

  const card = (c: HTMLElement) => c.querySelector("[data-focus-key='title-7']") as HTMLElement;
  const shown = (c: HTMLElement) => c.querySelector("img")?.getAttribute("src") ?? "";

  it("after a rest on the card, its frames one after another; leaving shows the poster again", async () => {
    const { container } = show(<TitleCard id={7} film={film} onOpen={() => {}} />);
    await waitFor(() => expect(shown(container)).toMatch(/^data:image\/webp/));
    fireEvent.pointerEnter(card(container));
    await waitFor(() => expect(shown(container)).toBe("data:image/jpeg;base64,FRAME0"), { timeout: 2000 });
    expect(commands.previewFrame).toHaveBeenCalledWith(7, 0);
    await waitFor(() => expect(shown(container)).toBe("data:image/jpeg;base64,FRAME1"), { timeout: 3000 });
    fireEvent.pointerLeave(card(container));
    await waitFor(() => expect(shown(container)).toMatch(/^data:image\/webp/));
  });

  it("a pass across the card shorter than the rest asks for nothing", async () => {
    const { container } = show(<TitleCard id={7} film={film} onOpen={() => {}} />);
    await waitFor(() => expect(shown(container)).toMatch(/^data:image\/webp/));
    fireEvent.pointerEnter(card(container));
    fireEvent.pointerLeave(card(container));
    await new Promise((r) => setTimeout(r, 600));
    expect(commands.previewFrame).not.toHaveBeenCalled();
  });

  it("switched off, or a title not on this PC, shows no preview", async () => {
    sources = { posters: true, tmdb: false, previews: false };
    const { container, unmount } = show(<TitleCard id={7} film={film} onOpen={() => {}} />);
    await waitFor(() => expect(commands.artworkSettings).toHaveBeenCalled());
    fireEvent.pointerEnter(card(container));
    await new Promise((r) => setTimeout(r, 600));
    expect(commands.previewFrame).not.toHaveBeenCalled();
    unmount();
    sources = { posters: true, tmdb: false, previews: true };
    commands.libraryTitles.mockImplementation(() => ok([]));
    const other = show(<TitleCard id={7} film={film} onOpen={() => {}} />);
    await waitFor(() => expect(commands.poster).toHaveBeenCalled());
    fireEvent.pointerEnter(card(other.container));
    await new Promise((r) => setTimeout(r, 600));
    expect(commands.previewFrame).not.toHaveBeenCalled();
  });

  it("Settings switches them off for this profile", async () => {
    show(<ArtworkSection />);
    const toggle = await screen.findByRole("switch", { name: /Previews of your films/ });
    await waitFor(() => expect(toggle).toBeChecked());
    fireEvent.click(toggle);
    await waitFor(() => expect(commands.setShowPreviews).toHaveBeenCalledWith(false));
  });
});
