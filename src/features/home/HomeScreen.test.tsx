import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { describe, expect, it, vi } from "vitest";
import { useUi } from "@/lib/store";

const ok = <T,>(data: T) => Promise.resolve({ status: "ok" as const, data });
const commands = {
  home: vi.fn(() =>
    ok([
      { key: "continue", title: "Continue watching", items: [{ id: 1, title: "Heat", year: 1995, made_by: "Michael Mann", runtime_minutes: 170 }] },
      { key: "loved", title: "Widely loved", items: [{ id: 7, title: "Sunrise", year: 1927, made_by: null, runtime_minutes: 94 }] },
    ]),
  ),
  // What the "Finish setting up" card reads (Appendix F, I38): a fresh install.
  libraryFolders: vi.fn(() => ok([] as { id: number }[])),
  sourcesOverview: vi.fn(() =>
    ok({ sources: [{ id: "archive", name: "Internet Archive", addon_host: null as string | null }], refused_addons: [] }),
  ),
  subtitleSettings: vi.fn(() => ok({ has_key: false })),
  torrentSettings: vi.fn(() => ok({ bind_interface: null as string | null })),
  readingOnHome: vi.fn(() => ok({ going: [] as unknown[], to_watch: [] as unknown[] })),
  // Phase 18: Surprise me.
  surpriseMe: vi.fn((_hour: number | null) =>
    ok({ id: 7, note: "Like Stalker, but from the 1920s", on_this_pc: false } as {
      id: number;
      note: string | null;
      on_this_pc: boolean;
    } | null),
  ),
};
vi.mock("@/lib/ipc", () => ({ commands }));
// jsdom has no layout: the rail measures nothing, and renders its first cards.
globalThis.ResizeObserver = class {
  observe() {}
  unobserve() {}
  disconnect() {}
} as unknown as typeof ResizeObserver;
const { HomeScreen, withReading } = await import("./HomeScreen");

describe("Home, first version (Phase 14)", () => {
  it("shows each rail, with a reason, and a card opens its film", async () => {
    useUi.setState({ detail: null });
    const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    render(
      <QueryClientProvider client={client}>
        <HomeScreen />
      </QueryClientProvider>,
    );
    const loved = await screen.findByRole("region", { name: "Widely loved" });
    expect(within(loved).getByText("The films most people have seen and rated")).toBeInTheDocument();
    // No director known: the byline says the year alone, never " · 1927" or "Uncatalogued".
    expect(within(loved).getByText("1927")).toBeInTheDocument();
    expect(screen.queryByText("Uncatalogued")).toBeNull();
    fireEvent.click(within(screen.getByRole("region", { name: "Continue watching" })).getByRole("button", { name: /^Heat/ }));
    expect(useUi.getState().detail).toBe(1);
  });

  const renderHome = () => {
    const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    return render(
      <QueryClientProvider client={client}>
        <HomeScreen />
      </QueryClientProvider>,
    );
  };

  it("a fresh install is told what is left to set up, and each line opens its setting (I38)", async () => {
    useUi.setState({ settingsOpen: false });
    renderHome();
    const card = await screen.findByRole("region", { name: "Finish setting up" });
    expect(within(card).getByText("0 of 4 done")).toBeInTheDocument();
    // A built-in source is not a source the viewer chose: the line stays undone.
    expect(within(card).getByText(/no sources of its own/)).toBeInTheDocument();
    fireEvent.click(within(card).getByRole("button", { name: /Somewhere to watch from/ }));
    expect(useUi.getState().settingsOpen).toBe(true);
    useUi.setState({ settingsOpen: false });
  });

  it("with everything set up the card is not there; hidden, it stays hidden", async () => {
    commands.libraryFolders.mockImplementationOnce(() => ok([{ id: 1 }]));
    commands.sourcesOverview.mockImplementationOnce(() =>
      ok({ sources: [{ id: "a", name: "Mine", addon_host: "films.example" }], refused_addons: [] }),
    );
    commands.subtitleSettings.mockImplementationOnce(() => ok({ has_key: true }));
    commands.torrentSettings.mockImplementationOnce(() => ok({ bind_interface: "VPN" }));
    const done = renderHome();
    await screen.findByRole("region", { name: "Widely loved" });
    await waitFor(() => expect(commands.torrentSettings).toHaveBeenCalled());
    expect(screen.queryByRole("region", { name: "Finish setting up" })).toBeNull();
    done.unmount();

    renderHome();
    const card = await screen.findByRole("region", { name: "Finish setting up" });
    fireEvent.click(within(card).getByRole("button", { name: "Hide" }));
    expect(screen.queryByRole("region", { name: "Finish setting up" })).toBeNull();
  });

  it("Home has no length choice and no Surprise me row: both left Home (ADR-0056)", async () => {
    renderHome();
    await screen.findByRole("region", { name: "Widely loved" });
    expect(screen.queryByRole("radiogroup", { name: "How long you have" })).toBeNull();
    expect(screen.queryByRole("button", { name: "Surprise me" })).toBeNull();
    expect(commands.home).toHaveBeenLastCalledWith(expect.any(Number));
  });

  it("leads with a feature band that follows focus, and Play plays (19.3, ADR-0058)", async () => {
    useUi.setState({ detail: null, playOnOpen: null });
    renderHome();
    // It opens on the first recommendation there is: here widely loved, before Continue watching.
    expect(await screen.findByRole("region", { name: "Featured: Sunrise" })).toBeInTheDocument();
    // Focus moves to a card in another rail, and the band goes with it.
    const heat = within(screen.getByRole("region", { name: "Continue watching" })).getByRole("button", { name: /^Heat/ });
    fireEvent.focus(heat);
    const band = await screen.findByRole("region", { name: "Featured: Heat" });
    expect(within(band).getByText("Michael Mann · 1995 · 2 h 50")).toBeInTheDocument();
    // More opens its page; Play opens it and asks the page to play once it can.
    fireEvent.click(within(band).getByRole("button", { name: "More" }));
    expect(useUi.getState().detail).toBe(1);
    expect(useUi.getState().playOnOpen).toBeNull();
    fireEvent.click(within(band).getByRole("button", { name: "Play" }));
    expect(useUi.getState().playOnOpen).toBe(1);
  });

  it("numbers each rail in the index column", async () => {
    renderHome();
    await screen.findByRole("region", { name: "Widely loved" });
    const numbers = [...document.querySelectorAll("[data-rail-number]")].map((n) => n.textContent);
    expect(numbers).toEqual(["01", "02"]);
  });
});

describe("what is read, on Home (Phase 26)", () => {
  const card = (id: number, title: string) => ({ id, title, year: 1990, made_by: null, note: null, progress: null });

  it("is after Continue watching, and the films of it after the first of what is recommended", async () => {
    commands.readingOnHome.mockReturnValueOnce(
      ok({
        going: [{ ...card(20, "Harbour Lights"), form: "manga", genres: [], cover: null, here: 1, note: "Volume 3", progress: 0.4 }],
        to_watch: [{ ...card(30, "The Harbour"), runtime_minutes: 90, is_show: false, kind: "film", note: "Made from Harbour Lights, which you read" }],
      }),
    );
    const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    render(
      <QueryClientProvider client={client}>
        <HomeScreen />
      </QueryClientProvider>,
    );
    await screen.findByRole("region", { name: "Keep reading" });
    const names = ["Continue watching", "Keep reading", "Widely loved", "From what you read"];
    const rails = screen.getAllByRole("region").map((r) => r.getAttribute("aria-label"));
    expect(rails.filter((r) => names.includes(r ?? ""))).toEqual(names);
    expect(screen.getByRole("button", { name: /^Harbour Lights.*Volume 3/ })).toBeInTheDocument();
  });

  it("shows no film of it twice", () => {
    const film = (id: number) => ({ ...card(id, `Film ${id}`), runtime_minutes: 90, is_show: false, kind: "film" as const });
    const rails = [
      { key: "continue", title: "Continue watching", items: [film(1)] },
      { key: "for_you", title: "Where your taste points", items: [film(2)] },
    ];
    const made = withReading(rails, [film(1), film(2), film(3)]).find((r) => r.key === "from_reading");
    expect(made?.items.map((i) => i.id)).toEqual([3]);
    expect(withReading(rails, [film(1), film(2)])).toBe(rails);
  });

  it("is nothing for somebody who reads nothing, and no reason for Home to wait when it fails", async () => {
    commands.readingOnHome.mockReturnValueOnce(Promise.resolve({ status: "error", error: "no" }) as never);
    const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    render(
      <QueryClientProvider client={client}>
        <HomeScreen />
      </QueryClientProvider>,
    );
    expect(await screen.findByRole("region", { name: "Widely loved" })).toBeInTheDocument();
    expect(screen.queryByRole("region", { name: "Keep reading" })).toBeNull();
    expect(screen.queryByRole("region", { name: "From what you read" })).toBeNull();
  });
});
