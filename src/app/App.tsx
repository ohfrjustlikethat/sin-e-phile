import { lazy, Suspense, useCallback, useEffect, useRef, useState } from "react";
import { Masthead } from "@/app/Masthead";
import { useReadingChanges } from "@/features/reading/data";
import { PlayerScreen } from "@/features/player/PlayerScreen";
import { DetailScreen } from "@/features/detail/DetailScreen";
import { useDropToPlay } from "@/features/player/useDropToPlay";
import { useLaunches } from "./launches";
import { useDesktop, useTvStart } from "./desktop";
import { sendPlayerIntent } from "@/features/player/intentBus";
import { adjustValue, moveFocus, moveHeld, pressMenuKey, startGamepad } from "@/lib/gamepad";
import { LiveNotices } from "@/features/live/LiveNotices";
import { PadKeyboard, closePadKeyboard } from "@/app/PadKeyboard";
import { PadPicker, closePadPicker, openPadPicker } from "@/app/PadPicker";
import { SystemMenu, closeSystemMenu, openSystemMenu } from "@/app/SystemMenu";
import { QuitAsk, closeQuitAsk } from "@/app/QuitAsk";
import { SettingsScreen } from "@/features/settings/SettingsScreen";
import { ReviewScreen } from "@/features/library/ReviewScreen";
import { DownloadsScreen } from "@/features/downloads/DownloadsScreen";
import { RateScreen } from "@/features/ratings/RateScreen";
import { StatsScreen } from "@/features/stats/StatsScreen";
import { TasteProfile } from "@/features/taste/TasteProfile";
import { DownloadNotices } from "@/features/downloads/DownloadNotices";
import { ToastStack } from "@/design-system";
import { useToasts } from "@/lib/toast";
import { ProfilePicker } from "@/features/profiles/ProfilePicker";
import { Onboarding } from "@/features/onboarding/Onboarding";
import { useFirstRunAgain } from "@/features/onboarding/again";
import { GettingReady, useCatalogueBuild } from "@/features/onboarding/CatalogueBuild";
import { PersonScreen } from "@/features/detail/PersonScreen";
import { AmbientScreen } from "./AmbientScreen";
import { LibraryOpening } from "./LibraryOpening";
import { ResumeOffer } from "./ResumeOffer";
import { RoomKeeper, RoomOffer, useRoom } from "@/features/together";
import { recordPlaying, startSession, watchForClose } from "@/lib/continuity";
import { toast } from "@/lib/toast";
import { useMadeNotice } from "@/lib/madeSubtitles";
import { RailGrid } from "@/features/home/RailGrid";
import { HomeScreen } from "@/features/home/HomeScreen";
import { WatchlistScreen } from "@/features/watchlist/WatchlistScreen";
import { LibraryShelf } from "@/features/library/LibraryShelf";
import { useQuery } from "@tanstack/react-query";
import { commands as ipc } from "@/lib/ipc";
import { useProfileSync, useProfiles } from "@/features/profiles/useProfiles";
import { SearchScreen } from "@/features/search/SearchScreen";
import { DesignGallery } from "@/features/design/DesignGallery";
import { CommandPalette, type Command } from "@/design-system";
import { DESTINATIONS, useUi, type Destination } from "@/lib/store";
import { FocusLayer } from "@/design-system/focus/FocusLayer";
import { play, rumble } from "@/design-system/focus/feedback";
import { useControllerSettings } from "@/lib/controllerSettings";
import { setWindowFullscreen } from "@/lib/fullscreen";
import { useScrollMemory } from "@/lib/scrollMemory";
import { BackBar, usePageName } from "./BackBar";
import { handleBack } from "./backKey";
import { surpriseMe } from "@/features/home/surprise";

// Live is a tenth of the app's script, and many people have no channels: it is read when it is first opened.
const live = () => import("@/features/live");
const LiveScreen = lazy(() => live().then((m) => ({ default: m.LiveScreen })));
const LivePlayer = lazy(() => live().then((m) => ({ default: m.LivePlayer })));
// So is Reading (Phase 26).
const reading = () => import("@/features/reading");
const ReadingScreen = lazy(() => reading().then((m) => ({ default: m.ReadingScreen })));
const WorkScreen = lazy(() => reading().then((m) => ({ default: m.WorkScreen })));
const Reader = lazy(() => reading().then((m) => ({ default: m.Reader })));

/** The kinds that are read (`MediaKind::is_reading`): their page is a work's. */
const READ = new Set(["manga_chapter", "comic_issue"]);

/** A title's page: a film's or a show's, or a work's. The kind is what the page asks first in any case. */
function TitlePage({ id }: { id: number }) {
  const item = useQuery({
    queryKey: ["item", id],
    queryFn: async () => {
      const r = await ipc.itemDetail(id);
      if (r.status === "error") throw new Error(r.error);
      return r.data;
    },
  });
  if (!READ.has(item.data?.kind ?? "")) return <DetailScreen />;
  return (
    <Suspense>
      <WorkScreen id={id} />
    </Suspense>
  );
}

/** Full screen for the whole app window (ADR-0042: View, or picking the pad up), from any window state. */
async function fullscreen(on?: boolean) {
  await setWindowFullscreen(on);
}

/**
 * A jump by letter or by page for the long grid that has focus (Appendix F, I45): sent to it as a `pad-jump` event, and
 * true if there was one. Outside a grid the pad's bumpers and triggers keep their meaning (tabs, Surprise me).
 */
function jumpInGrid(by: "letter" | "page", next: boolean): boolean {
  const grid = (document.activeElement as HTMLElement | null)?.closest<HTMLElement>("[data-pad-grid]");
  if (!grid) return false;
  grid.dispatchEvent(new CustomEvent("pad-jump", { detail: { by, next } }));
  return true;
}

/**
 * A step within a part of the page that knows its own way better than the nearest box does (the guide, Phase 25: down
 * is what is on there at the same hour): sent to it as `pad-move`, and true if it took it.
 */
function moveWithin(direction: string): boolean {
  const own = (document.activeElement as HTMLElement | null)?.closest<HTMLElement>("[data-pad-own]");
  return !!own && !own.dispatchEvent(new CustomEvent("pad-move", { detail: direction, cancelable: true }));
}

/** The focused tile, if focus is on one (ADR-0042's tilt and press apply to tiles only). */
function focusedTile(): HTMLElement | null {
  const a = document.activeElement as HTMLElement | null;
  return a?.closest<HTMLElement>("[data-focus-tile]") ?? null;
}

/**
 * The gallery is a DEV-ONLY route (SPEC.md Phase 2, subtask 2.2). It is reached at
 * `#design`, and `import.meta.env.DEV` keeps it out of a production bundle
 * entirely rather than merely hiding it.
 */
const DESIGN_ROUTE = import.meta.env.DEV && window.location.hash === "#design";

const LABELS: Record<Destination, string> = {
  home: "Home",
  films: "Films",
  tv: "TV Shows",
  watchlist: "Watchlist",
  live: "Live Channels",
  reading: "Reading",
};

export function App() {
  const { destination, settingsOpen, setDestination, setSettingsOpen } =
    useUi();
  const playing = useUi((s) => s.playing);
  // Phase 21: the media keys' flyout and the media keys themselves.
  useDesktop(playing);
  // Appendix F, I63: TV mode from launch with --tv or a controller connected.
  useTvStart();
  const reviewOpen = useUi((s) => s.reviewOpen);
  const tasteOpen = useUi((s) => s.tasteOpen);
  const statsOpen = useUi((s) => s.statsOpen);
  const downloadsOpen = useUi((s) => s.downloadsOpen);
  const rateOpen = useUi((s) => s.rateOpen);
  const railOpen = useUi((s) => s.railOpen !== null);
  const pickerOpen = useUi((s) => s.pickerOpen);
  const setPickerOpen = useUi((s) => s.setPickerOpen);
  const { profiles, loading: profilesLoading } = useProfiles();
  useProfileSync();
  // First run (Phase 14): the wizard, once. `null` until asked.
  const [onboarding, setOnboarding] = useState<boolean | null>(null);
  // Appendix F, I56: opened again from Settings.
  const again = useFirstRunAgain();
  // A fresh install's catalogue (Phase 16): Home, Films, TV and search wait until it is built.
  const build = useCatalogueBuild();
  useEffect(() => {
    // Inside a promise: outside the Tauri shell (the UI audit's browser) the call throws at
    // once, and that is "no wizard", not a crashed page.
    void Promise.resolve()
      .then(() => ipc.onboardingDone())
      .then((r) => setOnboarding(r.status === "ok" ? !r.data : false))
      .catch(() => setOnboarding(false));
  }, []);
  // ADR-0043: ask who is watching on launch only when there is more than one profile.
  useEffect(() => {
    if (pickerOpen === null && !profilesLoading) setPickerOpen(profiles.length >= 2, true);
  }, [pickerOpen, profilesLoading, profiles.length, setPickerOpen]);
  // Opened from the avatar, Who's watching? goes back to the page it covers (round 10).
  const pickerAtLaunch = useUi((s) => s.pickerAtLaunch);
  const pageName = usePageName();
  const mini = useUi((s) => s.mini);
  const detail = useUi((s) => s.detail);
  const book = useUi((s) => s.book);
  // Seamless resume (ADR-0044, E12): what the last run left, read once; a crash said once; the film playing kept as it
  // changes; a clean close recorded, so the next launch knows it was not a crash.
  const [resumed] = useState(startSession);
  useEffect(() => {
    if (resumed.crashed) toast("sin-e-phile closed unexpectedly last time. You're back where you were.", "neutral");
    const off = useUi.subscribe((s, was) => {
      if (s.playing === was.playing) return;
      // A file dropped on the window has no catalogue id: nothing to offer back.
      const id = s.playing?.mediaItemId ?? null;
      recordPlaying(s.playing && id !== null ? { mediaItemId: id, title: s.playing.title } : null);
    });
    const unwatch = watchForClose();
    return () => {
      off();
      unwatch();
    };
  }, [resumed]);
  useReadingChanges();
  useDropToPlay();
  // Phase 21: a file, a folder or a magnet link handed over by Windows (ADR-0060).
  useLaunches();
  const [palette, setPalette] = useState(false);
  // Search keeps its own trail and words while away (Phase 16); see `Tab` in src/lib/store.ts.
  const searching = useUi((s) => s.tab === "search");
  // Search opens from anywhere: over Settings and over a film's page, which would
  // otherwise take precedence and leave search switched on but invisible.
  const openSearch = useCallback(() => useUi.getState().searchNow(), []);
  // What has its own Escape: the first run and the palette (the key handler reads this when a key comes).
  const blocking = useRef(false);
  blocking.current = Boolean(onboarding) || palette;
  // One scroll area holds every page; each page's position is kept and put back (Phase 16).
  const pageKey = useUi((s) =>
    s.rateOpen
      ? "rate"
      : s.reviewOpen
      ? "review"
      : s.tasteOpen
        ? "taste"
        : s.statsOpen
        ? "stats"
        : s.settingsOpen
          ? `settings|${s.settingsSection}`
          : s.downloadsOpen
            ? "downloads"
            : `${s.tab}|${s.trails[s.tab].join(",")}`,
  );
  const navSeq = useUi((s) => s.navSeq);
  const mainRef = useScrollMemory(pageKey, navSeq);

  // TV mode's scale must not apply while the player positions its native window.
  useEffect(() => {
    // The mini player leaves the app as it is, TV scale included.
    if (playing && !mini) document.documentElement.dataset["playing"] = "";
    else delete document.documentElement.dataset["playing"];
  }, [playing, mini]);

  // ADR-0041: an Xbox controller as a remote. The player takes its intents while it is
  // on screen; everywhere else the pad moves focus and acts on it.
  useEffect(
    () =>
      startGamepad({
        player: sendPlayerIntent,
        nav: (action) => {
          // The ambient screen: any press brings the page back and goes no further (ADR-0043).
          if (useUi.getState().ambient) {
            useUi.getState().setAmbient(false);
            return;
          }
          switch (action.kind) {
            case "move": {
              // A line picked up on a list moves with Up and Down, not focus (Phase 20).
              if (moveHeld(action.direction)) {
                play("move");
                break;
              }
              if (moveWithin(action.direction)) {
                play("move");
                break;
              }
              // Left and Right set a focused slider rather than leave it (Phase 16).
              const adjusted = adjustValue(action.direction);
              if (adjusted) play(adjusted === "changed" ? "move" : "edge");
              else play(moveFocus(action.direction) ? "move" : "edge");
              break;
            }
            case "activate": {
              play("select");
              rumble();
              const el = document.activeElement;
              // A select's own list cannot be opened from a script; the pad gets its own.
              if (el instanceof HTMLSelectElement && openPadPicker(el)) break;
              (el as HTMLElement | null)?.click();
              break;
            }
            case "back":
              if (closeQuitAsk()) break;
              if (closeSystemMenu()) break;
              if (closePadPicker()) break;
              if (closePadKeyboard()) break;
              // Cancelable, as a real key's is: a screen that handles B marks it so, and the app's
              // Back then leaves it alone (Phase 16: B in the streams panel also left the title page).
              window.dispatchEvent(
                new KeyboardEvent("keydown", { key: "Escape", cancelable: true }),
              );
              break;
            case "tab": {
              // Inside a long grid the bumpers jump a letter, not a tab (Appendix F, I45).
              if (jumpInGrid("letter", action.next)) break;
              const ui = useUi.getState();
              const i = DESTINATIONS.indexOf(ui.destination);
              const next =
                DESTINATIONS[
                  (i + (action.next ? 1 : DESTINATIONS.length - 1)) %
                    DESTINATIONS.length
                ];
              if (next) ui.goTab(next);
              break;
            }
            case "search":
              openSearch();
              break;
            case "settings":
              useUi.getState().setSettingsOpen(true);
              break;
            case "system":
              play("select");
              openSystemMenu();
              break;
            case "surprise":
              // Inside a long grid RT is the next page, as LT is the one before (I45).
              if (jumpInGrid("page", true)) break;
              void surpriseMe();
              break;
            case "page":
              jumpInGrid("page", action.next);
              break;
            case "options":
              // To whatever has focus: a card opens its menu (Phase 18), a programme its panel (Phase 25);
              // anything else ignores it.
              pressMenuKey(document.activeElement);
              break;
          }
        },
        tilt: (rx, ry) => {
          const tile = focusedTile();
          tile?.style.setProperty("--tilt-x", `${rx}deg`);
          tile?.style.setProperty("--tilt-y", `${ry}deg`);
          tile?.style.setProperty("--sheen-shift", `${ry * 3}%`);
        },
        press: (down) => {
          const tile = focusedTile();
          if (!tile) return;
          if (down) tile.dataset["pressed"] = "";
          else delete tile.dataset["pressed"];
        },
        view: () => void fullscreen(),
        pickup: () => {
          if (useControllerSettings.getState().fullscreenOnPickup)
            void fullscreen(true);
        },
      }),
    [],
  );

  // SEARCH IS A MODE, NOT A DESTINATION. §3.1 names five top-level surfaces and the rail
  // comment is explicit that the navigation shape must never change under the user, so
  // search does not join them — it is reached the way it is reached everywhere else:
  // "/" or Ctrl+F from anywhere, Escape to leave.
  //
  // The guard matters. Someone typing "/" into the search box means a slash, not a
  // shortcut, and a shortcut that fires inside a text field is the kind of bug that
  // makes an app feel hostile.
  useEffect(() => {
    function onKey(event: KeyboardEvent) {
      const target = event.target as HTMLElement | null;
      const typing =
        target?.tagName === "INPUT" ||
        target?.tagName === "TEXTAREA" ||
        target?.isContentEditable;

      // One step back (Phase 16): Escape, Backspace outside a field, and the pad's B. See backKey.ts.
      if (handleBack(event, blocking.current)) return;
      // The reader has its own keys, and nothing of the page is under it.
      if (typing || useUi.getState().book !== null) return;
      if (
        event.key === "/" ||
        (event.key.toLowerCase() === "f" && event.ctrlKey)
      ) {
        event.preventDefault();
        openSearch();
      }
    }
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [openSearch]);

  // §3.1: the palette searches "media, actions, and settings". Phase 5 supplies
  // media; these are the actions and settings that exist today.
  const commands: Command[] = [
    ...DESTINATIONS.map((d) => ({
      id: `go-${d}`,
      label: `Go to ${LABELS[d]}`,
      group: "Navigate",
      run: () => {
        setSettingsOpen(false);
        setDestination(d);
      },
    })),
    {
      id: "downloads",
      label: "Open downloads",
      group: "Navigate",
      run: () => useUi.getState().setDownloadsOpen(true),
    },
    {
      id: "taste",
      label: "Your taste",
      group: "Navigate",
      run: () => useUi.getState().setTasteOpen(true),
    },
    {
      id: "together",
      label: "Watch together",
      group: "Navigate",
      run: () => useRoom.getState().show(),
    },
    {
      id: "settings",
      label: "Open settings",
      group: "Settings",
      run: () => setSettingsOpen(true),
    },
    {
      id: "search",
      label: "Search",
      group: "Navigate",
      hint: "/",
      run: openSearch,
    },
  ];

  if (DESIGN_ROUTE) {
    return (
      <div className="flex h-full flex-col bg-base text-ink">
        <Masthead />
        <DesignGallery />
      </div>
    );
  }

  // The player is immersive: no masthead, its own top bar (with a drag region). Its
  // chrome sits under a native video window, so it keeps per-element outlines rather
  // than the drawn ring, and TV mode's scale is off while it is open (focus.css).
  //
  // The mini player (ADR-0043) keeps the SAME PlayerScreen mounted in a corner over the
  // app: the slot below never moves, so shrinking or expanding does not reopen the film.
  const full = playing !== null && !mini;
  // A book open in the reader has the window as a film does; a film in the corner goes on over it.
  const read = !full && book !== null;
  return (
    <>
      {read && (
        <div className="fixed inset-0 bg-void text-ink">
          <Suspense>
            <Reader key={book} part={book} />
          </Suspense>
          <FocusLayer />
        </div>
      )}
      {!full && !read && (
        <div className="relative flex h-full flex-col bg-base text-ink">
          <Masthead />
          {/* Panels that slide over the page (the streams panel) render here: inside the app's frame and under
              the masthead, so TV mode's scale and safe margin apply to them too. */}
          <div id="panel-slot" className="pointer-events-none absolute inset-x-0 top-14 bottom-0 z-40" />
          <main ref={mainRef} className="min-h-0 min-w-0 flex-1 overflow-auto">
            <BackBar />
            <LibraryOpening />
            <ResumeOffer film={resumed.film} />
            <RoomOffer />
            <AmbientScreen />
            {/* A page change fades the new page in over 180 ms (Phase 19); switching Settings' sections is not one. */}
            <div key={pageKey.startsWith("settings|") ? "settings" : pageKey} className="page-in">
            {rateOpen ? (
              <RateScreen />
            ) : settingsOpen && reviewOpen ? (
              <ReviewScreen />
            ) : settingsOpen && tasteOpen ? (
              <TasteProfile />
            ) : settingsOpen && statsOpen ? (
              <StatsScreen />
            ) : settingsOpen ? (
              <SettingsScreen />
            ) : downloadsOpen ? (
              <DownloadsScreen />
            ) : detail !== null && detail < 0 ? (
              <PersonScreen />
            ) : detail !== null ? (
              <TitlePage id={detail} />
            ) : railOpen ? (
              <RailGrid />
            ) : !build.ready && (searching || ["home", "films", "tv"].includes(destination)) ? (
              <GettingReady build={build} />
            ) : searching ? (
              <SearchScreen />
            ) : destination === "home" ? (
              <HomeScreen />
            ) : destination === "watchlist" ? (
              <WatchlistScreen />
            ) : destination === "films" || destination === "tv" ? (
              <LibraryShelf shows={destination === "tv"} />
            ) : (
              <Suspense>{destination === "live" ? <LiveScreen /> : <ReadingScreen />}</Suspense>
            )}
            </div>
          </main>
          <CommandPalette
            commands={commands}
            open={palette}
            onOpenChange={setPalette}
          />
          <PadKeyboard />
          <PadPicker />
          <SystemMenu profiles={profiles.length} />
          <QuitAsk />
          <FocusLayer />
        </div>
      )}
      <RoomKeeper />
      <DownloadNotices />
      <LiveNotices />
      <MadeNotices />
      <Toaster />
      {onboarding && !full && !read && <Onboarding onDone={() => setOnboarding(false)} />}
      {again.open && !onboarding && !full && <Onboarding onDone={() => again.set(false)} onLeave={() => again.set(false)} />}
      {pickerOpen && !onboarding && !full && (
        <ProfilePicker back={pickerAtLaunch ? null : pageName} onDone={() => setPickerOpen(false)} />
      )}
      {playing && (
        <div
          className={
            full
              ? "fixed inset-0 bg-black text-ink"
              : "fixed right-4 bottom-4 z-40 h-[262px] w-[400px] shadow-none"
          }
          data-no-focus-ring
        >
          {playing.channel === undefined ? <PlayerScreen mini={mini} /> : <Suspense><LivePlayer mini={mini} /></Suspense>}
          {full && <FocusLayer />}
        </div>
      )}
    </>
  );
}

/** Subtitles made on this PC go on being made after the player closes; then this says how it ended. */
function MadeNotices() {
  const playing = useUi((s) => s.playing);
  useMadeNotice((line, bad) => !playing && toast(line, bad ? "danger" : "success"));
  return null;
}

/** Every add, save and connect, said where focus went (src/lib/toast.ts). Over a film the player says them. */
function Toaster() {
  const toasts = useToasts((s) => s.toasts);
  const dismiss = useToasts((s) => s.dismiss);
  const watching = useUi((s) => !!s.playing && !s.mini);
  if (watching) return null;
  return <ToastStack toasts={toasts} onDismiss={dismiss} />;
}
