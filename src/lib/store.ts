import { create } from "zustand";
import { persist } from "zustand/middleware";
import { forgetFocus, forgetScroll } from "./scrollMemory";
import type { BrowseSort, LiveAsk, RailView, WorkAsk } from "./ipc";

/**
 * The six top-level surfaces from SPEC.md §3.1. Reading (Phase 26) is the last, so that no other changed its place.
 */
export const DESTINATIONS = ["home", "films", "tv", "watchlist", "live", "reading"] as const;
export type Destination = (typeof DESTINATIONS)[number];

/**
 * Where the main area is: one of the destinations, or search. Search stays a mode in the masthead
 * (§3.1: the navigation shape never changes), but like each destination it keeps its own trail
 * (Phase 16, the author: "each tab remembers its place").
 */
export type Tab = Destination | "search";

/** Settings' sections, in the side list's order (Phase 16, the author's answer). */
export const SETTINGS_SECTIONS = [
  "profile",
  "library",
  "addons",
  "playback",
  "subtitles",
  "downloads",
  "network",
  "controller",
  "about",
] as const;
export type SettingsSection = (typeof SETTINGS_SECTIONS)[number];
const TABS: readonly Tab[] = [...DESTINATIONS, "search"];
const NO_TRAILS = Object.fromEntries(TABS.map((t) => [t, [] as number[]])) as unknown as Record<Tab, number[]>;

const last = (trail: number[]): number | null => (trail.length > 0 ? trail[trail.length - 1]! : null);

/** What the player is showing. Not persisted: a restart resumes from the saved position. */
/** What the Films or TV Shows index is showing (Phase 19, ADR-0058): kept per tab, as the rest of a tab is. */
export interface BrowseFilter {
  genre: string | null;
  decade: number | null;
  country: string | null;
  movement: string | null;
  maker: string | null;
  on_this_pc: boolean;
  sort: BrowseSort;
  page: number;
}

const NO_FILTER: BrowseFilter = {
  genre: null,
  decade: null,
  country: null,
  movement: null,
  maker: null,
  on_this_pc: false,
  sort: "most_seen",
  page: 0,
};

/** Rails whose "See all" is the index with a filter (E3): the rest open a grid of their own. */
const SEE_ALL: Record<string, Partial<BrowseFilter>> = {
  loved: { sort: "most_seen" },
  new: { sort: "newest" },
  library: { on_this_pc: true },
};

export interface Playing {
  /** An http(s) address or a file path, as the player opens it. */
  target: string;
  title: string;
  /** The catalogue item, for saving the position. */
  mediaItemId: number | null;
  /** Seconds to start from (position resume). */
  start: number | null;
  /** It goes on from the episode before it, made ready while that one ended (Phase 24): no "Opening" in between. */
  follows?: boolean;
  /** Picked at random from its show (Phase 24, I12): another at random comes after it. */
  shuffle?: boolean;
  /** The live channel it is (Phase 25). The live player shows it, and takes the player over from a film. */
  channel?: number;
}

/** Live Channels' own pages, and which of its channels are shown (Phase 25). Kept, as the rest of a tab is. */
export type LiveTab = "channels" | "guide" | "recordings" | "playlists";
export const EVERY_CHANNEL: LiveAsk = {
  of: "all",
  category: null,
  country: null,
  source_id: null,
  text: null,
  hide_dead: false,
};

/** What the list of works shows (Phase 26). Kept, as the rest of a tab is. */
export type WorkFilter = Omit<WorkAsk, "letter">;
export const EVERY_WORK: WorkFilter = { forms: [], genre: null, audience: null, decade: null, here: false, order: "known", page: 0 };
/** Reading's own two pages: what is for this person, and everything there is. */
export type ReadingTab = "you" | "all";

interface UiState {
  /** The Settings section shown beside the side list. */
  settingsSection: SettingsSection;
  setSettingsSection: (section: SettingsSection) => void;
  /** The last destination shown; what the masthead marks, and what leaving search returns to. */
  destination: Destination;
  /** Where the main area is now. */
  tab: Tab;
  /** The title pages opened from each tab, oldest first: Back walks it, the tab keeps it while away. */
  trails: Record<Tab, number[]>;
  /** Search's words, kept while away from it. */
  searchQuery: string;
  setSearchQuery: (query: string) => void;
  /** Bumped by every move between pages (a page's scroll position is put back on each). */
  navSeq: number;
  /**
   * A panel open over the page (the streams panel), closed as the first step of `back`: one way back, so Escape,
   * Backspace and the pad's B never both close it and leave the page (Phase 16, found by the pad audit).
   */
  panelBack: (() => void) | null;
  /** Go to a tab, as its masthead entry does: where it was left, or its start if it is already showing. */
  goTab: (tab: Tab) => void;
  /**
   * The search box itself, with its words: what "/", Ctrl+F and the pad's Y mean ("I want to type"). The masthead's
   * Search button is a tab and returns to where search was left; these go to its start.
   */
  searchNow: () => void;
  /**
   * One step back: an open sub-screen or overlay first (the review queue or taste profile to Settings; Settings
   * or Downloads to the page under them), then the tab's previous page, then from search to the destination.
   * `false` when there is nowhere to go back to.
   */
  back: () => boolean;
  settingsOpen: boolean;
  /** The library's review queue (Phase 12), opened from Settings → Library. */
  reviewOpen: boolean;
  setReviewOpen: (open: boolean) => void;
  /** The taste profile (Phase 15), a settings sub-screen like the review queue. */
  tasteOpen: boolean;
  setTasteOpen: (open: boolean) => void;
  /** Watch stats (Phase 20, ADR-0043), a settings sub-screen like the taste profile. */
  statsOpen: boolean;
  setStatsOpen: (open: boolean) => void;
  /** The Downloads page (Phase 13), opened from the masthead. */
  downloadsOpen: boolean;
  setDownloadsOpen: (open: boolean) => void;
  /** Rate films one after another (ADR-0056), over the page it was opened from (Home, or Your taste). */
  rateOpen: boolean;
  /** The Films and TV Shows indexes' filters. */
  browse: { films: BrowseFilter; tv: BrowseFilter };
  setBrowse: (kind: "films" | "tv", filter: BrowseFilter) => void;
  liveTab: LiveTab;
  setLiveTab: (tab: LiveTab) => void;
  liveAsk: LiveAsk;
  /** The channel just watched, for the page that comes back to land on: with channels changed, rarely where it began. */
  liveLeft: number | null;
  setLiveAsk: (ask: LiveAsk) => void;
  readingTab: ReadingTab;
  setReadingTab: (tab: ReadingTab) => void;
  works: WorkFilter;
  setWorks: (works: WorkFilter) => void;
  /** The part of a work open in the reader (Phase 26), which is over everything, as the player is. */
  book: number | null;
  openBook: (part: number) => void;
  closeBook: () => void;
  /** A rail shown whole as a grid: its "See all" when no filter says the same (Phase 19, E3). */
  railOpen: RailView | null;
  /** A rail's "See all": the index with its filter, the watchlist's page, or the rail as a grid. */
  seeAll: (rail: RailView, shows?: boolean) => void;
  setRateOpen: (open: boolean) => void;
  /** Who's watching? (Phase 14): `null` until launch has decided whether to ask. */
  pickerOpen: boolean | null;
  /**
   * Whether launch asked (ADR-0043), rather than the masthead's avatar: launch's question has no way back but an
   * answer; the avatar's says where back goes (round 10).
   */
  pickerAtLaunch: boolean;
  setPickerOpen: (open: boolean, atLaunch?: boolean) => void;
  playing: Playing | null;
  /** The in-app mini player (ADR-0043): watching in a corner while browsing. */
  mini: boolean;
  setMini: (mini: boolean) => void;
  /** The catalogue item whose detail page is open: the end of the current tab's trail. */
  detail: number | null;
  /** The same as `goTab` for a destination. */
  setDestination: (d: Destination) => void;
  setSettingsOpen: (open: boolean) => void;
  play: (p: Playing) => void;
  /** Open a title's page on top of the current tab's trail. */
  openDetail: (id: number) => void;
  /** The ambient screen is showing (ADR-0043): the next press only brings the page back. */
  ambient: boolean;
  setAmbient: (on: boolean) => void;
  /** People's names by id, for their pages and the Back bar (Phase 19, I46). */
  personNames: Record<number, string>;
  /** Open a person's page on the current tab's trail, as `-id`: Back walks film, person, film as it walks films. */
  openPerson: (id: number, name: string) => void;
  /** A title whose page should start playing once it can (Home's feature band, 19.3). */
  playOnOpen: number | null;
  /** Open a title's page and play it as soon as there is something to play; `fromStart`, from the beginning. */
  openAndPlay: (id: number, fromStart?: boolean) => void;
  /** Whether that play starts over rather than resuming (a tile's Start over, I22). */
  playFromStart: boolean;
  clearPlayOnOpen: () => void;
  /** Leave the title page that is showing, back to the page before it. */
  closeDetail: () => void;
  stopPlaying: () => void;
}

export const useUi = create<UiState>()(
  persist(
    (set, get) => ({
      settingsSection: "profile",
      setSettingsSection: (settingsSection) => set({ settingsSection }),
      destination: "home",
      tab: "home",
      trails: NO_TRAILS,
      searchQuery: "",
      setSearchQuery: (searchQuery) => set({ searchQuery }),
      navSeq: 0,
      panelBack: null,
      browse: { films: NO_FILTER, tv: NO_FILTER },
      setBrowse: (kind, filter) => set((s) => ({ browse: { ...s.browse, [kind]: filter } })),
      liveTab: "channels",
      setLiveTab: (liveTab) => set({ liveTab }),
      liveAsk: EVERY_CHANNEL,
      liveLeft: null,
      setLiveAsk: (liveAsk) => set({ liveAsk }),
      readingTab: "you",
      setReadingTab: (readingTab) => set({ readingTab }),
      works: EVERY_WORK,
      setWorks: (works) => set({ works }),
      book: null,
      openBook: (book) => set({ book }),
      closeBook: () => set((s) => ({ book: null, navSeq: s.navSeq + 1 })),
      railOpen: null,
      seeAll: (rail, shows = false) => {
        const filter = SEE_ALL[rail.key];
        if (filter) {
          const kind = shows ? "tv" : "films";
          set((s) => ({ browse: { ...s.browse, [kind]: { ...NO_FILTER, ...filter } } }));
          get().goTab(kind);
        } else if (rail.key === "watchlist") {
          get().goTab("watchlist");
        } else {
          set((s) => ({ railOpen: rail, navSeq: s.navSeq + 1 }));
        }
      },
      goTab: (tab) =>
        set((s) => {
          const overlay = s.settingsOpen || s.downloadsOpen || s.reviewOpen || s.tasteOpen || s.statsOpen;
          // Pressed while it is already showing: back to its start.
          const again = s.tab === tab && !overlay;
          if (again) forgetScroll(`${tab}|`);
          const trails = again ? { ...s.trails, [tab]: [] } : s.trails;
          return {
            tab,
            destination: tab === "search" ? s.destination : tab,
            trails,
            detail: last(trails[tab]),
            settingsOpen: false,
            downloadsOpen: false,
            reviewOpen: false,
            tasteOpen: false,
            statsOpen: false,
            rateOpen: false,
            railOpen: null,
            book: null,
            navSeq: s.navSeq + 1,
          };
        }),
      searchNow: () => {
        // Asked for by its key: the field, not the result that was looked at before.
        forgetFocus("search|");
        set((s) => ({
          tab: "search",
          trails: { ...s.trails, search: [] },
          detail: null,
          settingsOpen: false,
          downloadsOpen: false,
          reviewOpen: false,
          tasteOpen: false,
          statsOpen: false,
          rateOpen: false,
          book: null,
          navSeq: s.navSeq + 1,
        }));
      },
      back: () => {
        const s = get();
        const step = { navSeq: s.navSeq + 1 };
        if (s.panelBack) s.panelBack();
        else if (s.book !== null) s.closeBook();
        else if (s.rateOpen) set({ ...step, rateOpen: false });
        else if (s.reviewOpen) set({ ...step, reviewOpen: false });
        else if (s.tasteOpen) set({ ...step, tasteOpen: false });
        else if (s.statsOpen) set({ ...step, statsOpen: false });
        else if (s.settingsOpen) set({ ...step, settingsOpen: false });
        else if (s.downloadsOpen) set({ ...step, downloadsOpen: false });
        else if (s.trails[s.tab].length > 0) {
          const trail = s.trails[s.tab].slice(0, -1);
          set({ ...step, trails: { ...s.trails, [s.tab]: trail }, detail: last(trail) });
        } else if (s.railOpen) set({ ...step, railOpen: null });
        else if (s.tab === "search") {
          set({ ...step, tab: s.destination, detail: last(s.trails[s.destination]) });
        } else return false;
        return true;
      },
      settingsOpen: false,
      reviewOpen: false,
      setReviewOpen: (reviewOpen) => set({ reviewOpen }),
      tasteOpen: false,
      setTasteOpen: (tasteOpen) =>
        set(tasteOpen ? { tasteOpen, statsOpen: false, settingsOpen: true, reviewOpen: false, downloadsOpen: false } : { tasteOpen }),
      statsOpen: false,
      setStatsOpen: (statsOpen) =>
        set(statsOpen ? { statsOpen, tasteOpen: false, settingsOpen: true, reviewOpen: false, downloadsOpen: false } : { statsOpen }),
      downloadsOpen: false,
      rateOpen: false,
      setRateOpen: (rateOpen) => set({ rateOpen }),
      pickerOpen: null,
      pickerAtLaunch: false,
      setPickerOpen: (pickerOpen, atLaunch = false) => set({ pickerOpen, pickerAtLaunch: pickerOpen && atLaunch }),
      setDownloadsOpen: (downloadsOpen) =>
        set(
          downloadsOpen
            ? { downloadsOpen, book: null, settingsOpen: false, reviewOpen: false, tasteOpen: false, statsOpen: false, rateOpen: false }
            : { downloadsOpen },
        ),
      playing: null,
      mini: false,
      setMini: (mini) => set((s) => ({ mini, liveLeft: mini ? (s.playing?.channel ?? null) : s.liveLeft })),
      detail: null,
      setDestination: (destination) => get().goTab(destination),
      setSettingsOpen: (settingsOpen) =>
        set(
          settingsOpen
            ? { settingsOpen, book: null, reviewOpen: false, tasteOpen: false, statsOpen: false, downloadsOpen: false, rateOpen: false }
            : { settingsOpen, reviewOpen: false, tasteOpen: false, statsOpen: false },
        ),
      play: (playing) => set({ playing, book: null }),
      playOnOpen: null,
      ambient: false,
      setAmbient: (ambient) => set({ ambient }),
      personNames: {},
      openPerson: (id, name) => {
        set((s) => ({ personNames: { ...s.personNames, [id]: name } }));
        get().openDetail(-id);
      },
      openAndPlay: (id, fromStart = false) => {
        set({ playOnOpen: id, playFromStart: fromStart });
        get().openDetail(id);
      },
      playFromStart: false,
      clearPlayOnOpen: () => set({ playOnOpen: null }),
      openDetail: (detail) =>
        set((s) => {
          const trail = s.trails[s.tab];
          const next = last(trail) === detail ? trail : [...trail, detail];
          return {
            trails: { ...s.trails, [s.tab]: next },
            detail,
            settingsOpen: false,
            downloadsOpen: false,
            reviewOpen: false,
            tasteOpen: false,
            statsOpen: false,
            rateOpen: false,
            book: null,
            navSeq: s.navSeq + 1,
          };
        }),
      closeDetail: () =>
        set((s) => {
          if (s.trails[s.tab].length === 0) return {};
          const trail = s.trails[s.tab].slice(0, -1);
          return { trails: { ...s.trails, [s.tab]: trail }, detail: last(trail), navSeq: s.navSeq + 1 };
        }),
      // Stopped in the corner of a page, the page is already there and keeps its place.
      stopPlaying: () => set((s) => ({ playing: null, mini: false, liveLeft: (!s.mini && s.playing?.channel) || null })),
    }),
    {
      name: "sin-e-phile.ui",
      // What survives a restart (ADR-0044, E12: the same page): the tab, every tab's trail (a title's or a person's
      // page comes back), the indexes' filters, people's names and search's words. Settings and other overlays do not:
      // reopening into a modal would be surprising.
      partialize: (s) => ({
        destination: s.destination,
        tab: s.tab,
        trails: s.trails,
        browse: s.browse,
        liveTab: s.liveTab,
        readingTab: s.readingTab,
        works: s.works,
        personNames: s.personNames,
        searchQuery: s.searchQuery,
      }),
      merge: (saved, current) => {
        const s = (saved ?? {}) as Partial<UiState>;
        const destination = s.destination ?? current.destination;
        const tab = s.tab ?? destination;
        const trails = { ...current.trails, ...(s.trails ?? {}) };
        return {
          ...current,
          destination,
          tab,
          trails,
          detail: last(trails[tab] ?? []),
          browse: { ...current.browse, ...(s.browse ?? {}) },
          personNames: { ...current.personNames, ...(s.personNames ?? {}) },
          searchQuery: s.searchQuery ?? current.searchQuery,
          liveTab: s.liveTab ?? current.liveTab,
          readingTab: s.readingTab ?? current.readingTab,
          works: { ...current.works, ...(s.works ?? {}) },
        };
      },
    },
  ),
);
