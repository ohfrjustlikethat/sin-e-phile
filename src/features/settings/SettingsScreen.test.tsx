import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { useUi } from "@/lib/store";

// Each section stands in as its name: this tests the side list, not the sections.
vi.mock("./ProfilesSection", () => ({ ProfilesSection: () => <p>profiles here</p> }));
vi.mock("./LibrarySection", () => ({ LibrarySection: () => <section aria-label="Library">library here</section> }));
vi.mock("./CatalogueSection", () => ({ CatalogueSection: () => <p>catalogue here</p> }));
vi.mock("./TmdbSection", () => ({ TmdbSection: () => <p>tmdb here</p> }));
vi.mock("./ArtworkSection", () => ({ ArtworkSection: () => <p>posters here</p> }));
vi.mock("./SourcesSection", () => ({ SourcesSection: () => <section aria-label="Add a source">add-ons here</section> }));
vi.mock("./PlaybackSection", () => ({ PlaybackSection: () => <p>playback here</p> }));
vi.mock("./SubtitlesSection", () => ({ SubtitlesSection: () => <p>subtitles here</p> }));
vi.mock("./NetworkSection", () => ({ NetworkSection: () => <p>network here</p> }));
vi.mock("./ControllerSection", () => ({ ControllerSection: () => <p>controller here</p> }));
vi.mock("@/features/downloads/DownloadsScreen", () => ({ Settings: () => <p>downloads here</p> }));
vi.mock("@/lib/ipc", () => ({
  commands: {
    getHardwareProfile: vi.fn(() => new Promise(() => {})),
    getDataDir: vi.fn(() => Promise.resolve("D:/sin-e-phile/data")),
    setTierOverride: vi.fn(),
    capabilities: vi.fn(() => new Promise(() => {})),
    resetSettings: vi.fn(() => Promise.resolve({ status: "ok", data: null })),
  },
}));
const { SettingsScreen } = await import("./SettingsScreen");
const { openSettingsAt } = await import("@/lib/openSettings");

function renderIt() {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  return render(
    <QueryClientProvider client={client}>
      <SettingsScreen />
    </QueryClientProvider>,
  );
}

describe("Settings: a side list, one section at a time (Phase 16)", () => {
  beforeEach(() => useUi.setState({ settingsSection: "profile", settingsOpen: true }));

  it("lists the author's nine sections in order and shows only the chosen one", () => {
    renderIt();
    const nav = screen.getByRole("navigation", { name: "Settings sections" });
    expect(within(nav).getAllByRole("button").map((b) => b.textContent)).toEqual([
      "Profile", "Library", "Add-ons", "Playback", "Subtitles", "Downloads", "Network", "Controller", "About",
    ]);
    expect(screen.getByText("profiles here")).toBeInTheDocument();
    expect(screen.queryByText("add-ons here")).toBeNull();
    fireEvent.click(within(nav).getByRole("button", { name: "Add-ons" }));
    expect(screen.getByText("add-ons here")).toBeInTheDocument();
    expect(screen.queryByText("profiles here")).toBeNull();
    expect(within(nav).getByRole("button", { name: "Add-ons" })).toHaveAttribute("aria-current", "page");
  });

  it("a link from elsewhere opens the section that holds its place", () => {
    renderIt();
    act(() => openSettingsAt("Add a source"));
    expect(screen.getByText("add-ons here")).toBeInTheDocument();
    act(() => openSettingsAt("Library"));
    expect(screen.getByText("library here")).toBeInTheDocument();
  });
});

describe("search inside Settings, and a section reset (Appendix F, I55)", () => {
  beforeEach(() => useUi.setState({ settingsSection: "profile", settingsOpen: true }));

  it("finds a setting by its words and opens its section", () => {
    renderIt();
    fireEvent.change(screen.getByLabelText("Search settings"), { target: { value: "vpn adapter" } });
    const found = screen.getByRole("list", { name: "Settings found" });
    const hit = within(found).getByRole("button", { name: /Use only this network adapter/ });
    expect(hit).toHaveTextContent("Network · Downloads stop if your VPN's adapter drops.");
    fireEvent.click(hit);
    expect(useUi.getState().settingsSection).toBe("network");
    expect(screen.queryByRole("list", { name: "Settings found" })).toBeNull();
    fireEvent.change(screen.getByLabelText("Search settings"), { target: { value: "zebra" } });
    expect(screen.getByText("No setting has those words.")).toBeInTheDocument();
  });

  it("asks before a reset, then puts the section back as it started; keys are never reset", async () => {
    const { useControllerSettings } = await import("@/lib/controllerSettings");
    const { commands } = await import("@/lib/ipc");
    useControllerSettings.getState().set({ sounds: false, rumble: false });
    useUi.setState({ settingsSection: "controller" });
    renderIt();
    fireEvent.click(screen.getByRole("button", { name: "Reset this section" }));
    const ask = screen.getByRole("group", { name: "Reset Controller?" });
    fireEvent.click(within(ask).getByRole("button", { name: "Reset Controller" }));
    expect(useControllerSettings.getState().sounds).toBe(true);
    expect(useControllerSettings.getState().rumble).toBe(true);

    act(() => useUi.setState({ settingsSection: "subtitles" }));
    fireEvent.click(screen.getByRole("button", { name: "Reset this section" }));
    expect(screen.getByRole("group", { name: "Reset Subtitles?" })).toHaveTextContent("Your OpenSubtitles key stays.");
    fireEvent.click(screen.getByRole("button", { name: "Reset Subtitles" }));
    await waitFor(() => expect(commands.resetSettings).toHaveBeenCalledWith("subtitles"));

    act(() => useUi.setState({ settingsSection: "profile" }));
    expect(screen.queryByRole("button", { name: "Reset this section" })).toBeNull();
  });
});
