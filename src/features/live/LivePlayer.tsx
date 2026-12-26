import { useCallback, useEffect, useRef, useState } from "react";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { commands, type LiveChannelView, type LiveStateView, type PlayerStateView } from "@/lib/ipc";
import { usePadMode } from "@/design-system/focus/FocusLayer";
import { onPlayerIntent, type Hand } from "@/features/player/intentBus";
import { nextSleep, sleepWords, useEvening } from "@/features/player/evening";
import { ShortcutsPanel, StatsPanel } from "@/features/player/PlayerPanels";
import { useBars, useFullscreen, usePicturePointer, usePictureLayout, usePip, usePointerHidden, useTauriEvent } from "@/features/player/shell";
import { useNightMode } from "@/lib/night";
import { useUi } from "@/lib/store";
import { toast } from "@/lib/toast";
import { bar, behind, LIVE_SHORTCUTS, liveKey, livePad, numbers, toSeek, type LiveAct, type LiveNow } from "./acts";
import { ChannelsOver } from "./ChannelsOver";
import { LIVE, ok, useProgrammes, useRecordings } from "./data";
import { onAt } from "./guide";
import { LivePanel } from "./LivePanel";
import { fromStart, onChannel } from "./watch";
import { time, useNow } from "./when";

/**
 * A channel on the screen (SPEC.md Phase 25, ADR-0066). The picture and the bars over it work as the film player's do
 * (ADR-0020, `player/shell.ts`); what they say is a television's: the channel's number and name, what is on and how far
 * in, what is next, and whether this is the present or a while behind it.
 *
 * Changing channel changes what is said at once and asks for the channel a moment later, so that five presses past four
 * channels open one. A channel that does not come says why, and offers the next.
 */

/** How long after the last press a channel is asked for. */
const SETTLE_MS = 250;
/** How long a number waits for its next digit. */
const NUMBER_MS = 1500;

/** A channel's screen, from its opening to its end. Everything about it is `watching`'s. */
export function LivePlayer({ mini = false }: { mini?: boolean }) {
  const id = useUi((s) => s.playing?.channel ?? null);
  const play = useUi((s) => s.play);
  const stopPlaying = useUi((s) => s.stopPlaying);
  const setMini = useUi((s) => s.setMini);
  const ask = useUi((s) => s.liveAsk);
  const client = useQueryClient();
  const now = useNow(1);
  const pad = usePadMode();

  // The channel, with what is on. The one gone to is shown before it is asked about: it came with the answer.
  const channel = useQuery({
    queryKey: [...LIVE, "channel", id],
    queryFn: () => ok(commands.liveChannel(id ?? 0)),
    enabled: id !== null,
    refetchInterval: 60_000,
  }).data;
  const programmes = useProgrammes(id === null ? [] : [id], now - 4 * 3600, now + 6 * 3600);

  // What the backend says of it, twice a second; and the player's own state, for the sound.
  const [state, setState] = useState<LiveNow | null>(null);
  useTauriEvent<LiveStateView>("live-state", (s) => {
    if (s.channel_id === useUi.getState().playing?.channel) setState(numbers(s));
  });
  const [player, setPlayer] = useState<PlayerStateView | null>(null);
  useTauriEvent<PlayerStateView>("player-state", setPlayer);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState<string | null>(null);
  const [again, setAgain] = useState(0);

  const open = useCallback((wanted: number, anyway: boolean) => {
    setBusy(null);
    setError(null);
    setState(null);
    void commands.liveOpen(wanted, anyway).then((r) => {
      if (useUi.getState().playing?.channel !== wanted) return;
      if (r.status === "error") setError(r.error);
      else setBusy(r.data.busy);
    });
  }, []);
  const opened = useRef(false);
  useEffect(() => {
    if (id === null) return;
    setState(null);
    setError(null);
    setBusy(null);
    // The first at once; one gone to, when the pressing stops.
    const t = window.setTimeout(() => open(id, false), opened.current ? SETTLE_MS : 0);
    opened.current = true;
    return () => window.clearTimeout(t);
  }, [id, open, again]);

  const full = useFullscreen();
  const { pip, toggle: togglePip } = usePip(full);
  const leaving = useRef(full.set);
  leaving.current = full.set;
  useEffect(
    () => () => {
      // A film that takes over has the player already (what was on, from its start): it is not closed under it.
      const next = useUi.getState().playing;
      if (next && next.channel === undefined) return;
      void commands.playerClose();
      void leaving.current(false);
    },
    [],
  );

  // What is on at the moment of the picture, which may be a while behind the present.
  const shown = state ? now - (state.to - state.at) : now;
  const list = id === null ? [] : programmes(id);
  const found = onAt(list, shown);
  const on = found && found.start <= shown ? found : null;
  const next = list.find((p) => p.start >= (on?.stop ?? shown)) ?? null;
  const line = state ? bar(state, now, on) : null;

  // Seconds of each programme watched: a film seen on a channel counts as one seen anywhere else does.
  const watched = useRef<{ channel: number; start: number; seconds: number } | null>(null);
  const running = !!state?.started && !state.paused && !state.again && !state.gave_up;
  const say = useCallback(() => {
    const w = watched.current;
    watched.current = null;
    if (w && w.seconds >= 60) void commands.liveWatched(w.channel, w.start, w.seconds);
  }, []);
  const start = on?.start ?? null;
  useEffect(() => {
    if (!running || id === null || start === null) return;
    if (watched.current?.channel !== id || watched.current.start !== start) {
      say();
      watched.current = { channel: id, start, seconds: 0 };
    }
    const t = window.setInterval(() => {
      if (watched.current) watched.current.seconds += 1;
    }, 1000);
    return () => window.clearInterval(t);
  }, [running, id, start, say]);
  useEffect(() => say, [say]);

  const recordings = useRecordings().data ?? [];
  const recording = recordings.find(
    (r) => r.channel_id === id && (r.state === "recording" || r.state === "waiting") && r.start <= now + 60 && r.stop > now,
  );

  const [panel, setPanel] = useState<"channels" | "more" | "keys" | null>(null);
  const [stats, setStats] = useState(false);
  const [typed, setTyped] = useState("");
  const [nudge, setNudge] = useState<string | null>(null);
  useEffect(() => {
    if (!nudge) return;
    const t = window.setTimeout(() => setNudge(null), 2500);
    return () => window.clearTimeout(t);
  }, [nudge]);
  const night = useNightMode();
  const sleep = useEvening((s) => s.sleep);
  const setSleep = useEvening((s) => s.setSleep);
  useEffect(() => {
    if (sleep === null || sleep === "episode") return;
    const t = window.setTimeout(() => {
      setSleep(null);
      // Paused, it would keep the whole night on the disk.
      stopPlaying();
      toast("Turned off by the sleep timer.", "neutral");
    }, Math.max(0, sleep.at - Date.now()));
    return () => window.clearTimeout(t);
  }, [sleep, setSleep, stopPlaying]);

  const paused = !!state?.paused;
  const stopped = state?.gave_up ?? error;
  const [bars, wake] = useBars(paused || panel !== null);

  /** Go to a channel: said at once, opened when the pressing stops. */
  const to = useCallback(
    (c: LiveChannelView) => {
      client.setQueryData([...LIVE, "channel", c.id], c);
      play(onChannel(c));
      if (c.id === id) setAgain((n) => n + 1);
      wake();
    },
    [client, id, play, wake],
  );
  // Presses while the last one is looked up are added to it, not lost.
  const steps = useRef(0);
  const stepping = useRef(false);
  const step = useCallback(
    async (by: number) => {
      steps.current += by;
      if (stepping.current) return;
      stepping.current = true;
      while (steps.current !== 0) {
        const many = steps.current;
        steps.current = 0;
        const from = useUi.getState().playing?.channel;
        if (from == null) break;
        const r = await commands.liveBeside(ask, from, many);
        if (r.status === "ok" && r.data) to(r.data);
      }
      stepping.current = false;
    },
    [ask, to],
  );
  const number = useCallback(async () => {
    const wanted = Number(typed);
    setTyped("");
    if (!wanted) return;
    const r = await commands.liveNumber(ask, wanted);
    if (r.status === "ok" && r.data) to(r.data);
    else setNudge(`There is no channel ${wanted}`);
  }, [ask, typed, to]);
  useEffect(() => {
    if (!typed) return;
    const t = window.setTimeout(() => void number(), NUMBER_MS);
    return () => window.clearTimeout(t);
  }, [typed, number]);

  const record = useCallback(async () => {
    if (id === null) return;
    if (recording) {
      const r = await commands.liveStopRecording(recording.id);
      setNudge(r.status === "error" ? r.error : recording.state === "waiting" ? "It will not be recorded" : "Recording stopped");
    } else {
      const r = await commands.liveRecord(id, on?.start ?? null);
      if (r.status === "error") return setNudge(r.error);
      setNudge(on ? `Recording until ${time(on.stop)}` : "Recording for an hour");
      if (r.data.warning) toast(r.data.warning, "neutral");
    }
    void client.invalidateQueries({ queryKey: LIVE });
  }, [client, id, on, recording]);

  const seek = useCallback(
    (wall: number) => {
      if (!state) return;
      const to = toSeek(state, now, wall);
      if (to === null && state.to - state.at < 5) return setNudge("This is live");
      if (to === state.from && state.at - state.from < 3) return setNudge("It is kept from here on");
      void commands.liveSeek(to);
    },
    [now, state],
  );
  const pause = useCallback(() => {
    if (state?.started) void commands.livePause(!paused);
  }, [paused, state?.started]);

  /** False to leave it to the page: the corner player gives up all but its own key, and a panel keeps the D-pad. */
  const run = useCallback(
    (act: LiveAct, hand?: Hand): boolean => {
      useEvening.getState().touch();
      const intent = act.kind === "player" ? act.intent : null;
      if (mini) {
        if (intent?.kind !== "mini") return false;
        setMini(false);
        return true;
      }
      if (intent?.kind === "back" && panel) {
        setPanel(null);
        return true;
      }
      // A panel, or the card of a channel that did not come, is walked with the D-pad and pressed with A.
      if ((panel || stopped || busy) && (hand || act.kind === "enter")) return false;
      if (panel && (act.kind === "panel" || act.kind === "list" || act.kind === "keys")) {
        setPanel(null);
        return true;
      }
      wake();
      switch (act.kind) {
        case "channel":
          void step(act.up ? 1 : -1);
          return true;
        case "digit":
          setTyped((t) => (t + act.digit).slice(-4));
          return true;
        case "enter":
          if (!typed) return false;
          void number();
          return true;
        case "list":
          setPanel("channels");
          return true;
        case "panel":
          setPanel("more");
          return true;
        case "keys":
          setPanel("keys");
          return true;
        case "record":
          void record();
          return true;
        case "live":
          void commands.liveSeek(null);
          return true;
      }
      switch (act.intent.kind) {
        case "toggle_pause":
          pause();
          break;
        case "seek":
          seek(shown + act.intent.seconds);
          break;
        case "volume": {
          const percent = Math.min(130, Math.max(0, (player?.volume ?? 100) + act.intent.delta));
          void commands.playerAction({ kind: "volume", percent });
          setNudge(`Volume ${Math.round(percent)}%`);
          break;
        }
        case "mute":
          void commands.playerAction({ kind: "mute", muted: !player?.muted });
          break;
        case "fullscreen":
          void full.set(!full.on);
          break;
        case "stats":
          setStats((s) => !s);
          break;
        case "screenshot":
          void commands.playerScreenshot(act.intent.subtitles, on?.title ?? channel?.name ?? "sin-e-phile").then((r) =>
            r.status === "ok"
              ? toast(`Saved ${r.data.split(/[\\/]/).pop()} to Pictures`, "neutral")
              : toast(`The screenshot could not be saved: ${r.error}`, "danger"),
          );
          break;
        case "pip":
          void togglePip();
          break;
        case "mini":
          setMini(true);
          break;
        case "back":
          if (typed) setTyped("");
          else if (full.on) void full.set(false);
          else stopPlaying();
          break;
        default:
          return false;
      }
      return true;
    },
    [
      busy, channel?.name, full, mini, number, on?.title, panel, pause, player?.muted, player?.volume, record, seek,
      setMini, shown, step, stopPlaying, stopped, togglePip, typed, wake,
    ],
  );

  const stage = useRef<HTMLDivElement>(null);
  const bottom = useRef<HTMLDivElement>(null);
  const { click, move } = usePicturePointer({
    click: (double) => {
      run({ kind: "player", intent: { kind: "toggle_pause" } });
      if (double) run({ kind: "player", intent: { kind: "fullscreen" } });
    },
    wheel: (up) => run({ kind: "player", intent: { kind: "volume", delta: up ? 5 : -5 } }),
    move: () => {
      useEvening.getState().touch();
      wake();
    },
  });
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const at = document.activeElement;
      if (at instanceof HTMLInputElement && at.type !== "range") return;
      const act = liveKey(e);
      // Enter is the button's that has the focus, unless a number is being typed.
      if (act && run(act)) e.preventDefault();
    };
    window.addEventListener("keydown", onKey);
    const off = onPlayerIntent((intent, hand) => {
      const act = livePad(intent, hand);
      return act ? run(act, hand) : false;
    });
    return () => {
      window.removeEventListener("keydown", onKey);
      off();
    };
  }, [run]);

  const covered = !!(stopped || busy) || !state?.started;
  const showBars = !mini && (bars || paused || panel !== null || covered);
  usePictureLayout(stage, bottom, covered && !mini, `${showBars}${panel}${stats}${typed}${!!nudge}${state?.again}`);
  usePointerHidden(!mini && !showBars);
  // The card's first button, so that A or Enter answers it.
  const card = useRef<HTMLButtonElement>(null);
  useEffect(() => {
    if (stopped || busy) card.current?.focus();
  }, [stopped, busy]);

  if (id === null) return null;
  const name = channel?.name ?? useUi.getState().playing?.title ?? "";
  if (mini) {
    return (
      <div className="flex h-full w-full flex-col overflow-hidden rounded-sm bg-black text-ink" aria-label={`Watching ${name}`}>
        <div ref={stage} className="relative min-h-0 flex-1" />
        <div className="flex items-center gap-2 bg-surface px-3 py-2 text-[12px]">
          <span className="flex-1 truncate text-ink">{on ? `${name} · ${on.title}` : name}</span>
          <Small onClick={pause}>{paused ? "Play" : "Pause"}</Small>
          <Small onClick={() => setMini(false)}>Expand</Small>
          <Small onClick={stopPlaying} label="Stop">
            ✕
          </Small>
        </div>
      </div>
    );
  }

  return (
    <div
      ref={stage}
      onMouseMove={move}
      onWheel={(e) => {
        if ((e.target as HTMLElement).closest('[role="dialog"]')) return;
        if (e.deltaY !== 0) run({ kind: "player", intent: { kind: "volume", delta: e.deltaY < 0 ? 5 : -5 } });
      }}
      onClick={(e) => e.target === e.currentTarget && click()}
      className="relative h-full w-full overflow-hidden bg-black text-ink"
      style={{ cursor: showBars ? "default" : "none" }}
      aria-label={`Watching ${name}`}
    >
      {covered && (
        <div className="pointer-events-none absolute inset-x-0 top-[30%] flex flex-col items-center gap-3 px-16 text-center">
          <p className="label text-ink-muted tabular-nums">{channel?.number ?? "Opening"}</p>
          <h1 className="max-w-[80%] font-display text-[60px] font-extrabold leading-none tracking-[-0.045em]">{name}</h1>
          {!stopped && !busy && on && <p className="mt-1 max-w-[70%] font-serif text-[26px] leading-tight text-ink-muted">{on.title}</p>}
          {!stopped && !busy && on && <p className="text-[13px] tabular-nums text-ink-faint">until {time(on.stop)}</p>}
          {stopped && (
            <Card title="This channel did not come" why={stopped}>
              <Choice ref={card} onClick={() => void step(1)}>Next channel</Choice>
              <Choice onClick={() => setAgain((n) => n + 1)}>Try again</Choice>
              <Choice onClick={stopPlaying}>Back to the channels</Choice>
            </Card>
          )}
          {busy && (
            <Card title={`${busy} is being recorded`} why="This service sends one channel at a time, so watching another would stop the recording.">
              <Choice ref={card} onClick={stopPlaying}>Leave it recording</Choice>
              <Choice onClick={() => open(id, true)}>Watch all the same</Choice>
            </Card>
          )}
        </div>
      )}

      {typed && (
        <p data-cutout role="status" aria-label={`Channel ${typed}`}
          className="absolute top-[76px] right-6 rounded-sm bg-surface px-6 py-3 font-display text-[56px] font-extrabold leading-none tracking-[-0.04em] tabular-nums">
          {typed}
        </p>
      )}
      {state?.again && !stopped && (
        <p data-cutout role="status" className="absolute bottom-[var(--above-bar,96px)] left-3 rounded-sm bg-surface px-5 py-3 text-[14px] text-ink-muted">
          The channel stopped. It is being opened again.
        </p>
      )}
      {panel === "channels" && <ChannelsOver ask={ask} id={id} now={now} onPick={(c) => (setPanel(null), to(c))} />}
      {panel === "more" && (
        <LivePanel
          state={state}
          tracks={player?.tracks ?? []}
          stats={stats}
          onStats={() => setStats((s) => !s)}
          night={night.on}
          onNight={night.toggle}
          sleep={sleepWords(sleep, Date.now())}
          onSleep={() => setSleep(nextSleep(sleep, Date.now(), false))}
          onFromStart={
            on?.kept ? () => play(fromStart(id, on)) : null
          }
          onMini={() => (setPanel(null), setMini(true))}
          onPip={() => (setPanel(null), void togglePip())}
          onKeys={() => setPanel("keys")}
          onClose={() => setPanel(null)}
        />
      )}
      {panel === "keys" && <ShortcutsPanel of={LIVE_SHORTCUTS} onClose={() => setPanel(null)} />}
      {stats && <StatsPanel />}

      {showBars && (
        <>
          {!pip && (
            <div data-cutout data-tauri-drag-region className="absolute inset-x-3 top-3 flex h-12 items-center gap-4 rounded-sm bg-surface px-3">
              <button type="button" onClick={stopPlaying} aria-label="Back" className="grid h-8 w-8 place-items-center text-ink-muted hover:text-ink">
                <svg width="16" height="16" viewBox="0 0 16 16" fill="none" aria-hidden>
                  <path d="M10 3L5 8l5 5" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" />
                </svg>
              </button>
              {channel?.number != null && <span data-tauri-drag-region className="font-mono text-[13px] tabular-nums text-ink-muted">{channel.number}</span>}
              <span data-tauri-drag-region className="shrink-0 font-display text-[17px] font-semibold tracking-[-0.02em]">{name}</span>
              {on && <span data-tauri-drag-region className="truncate font-serif text-[17px] text-ink-muted">{on.title}</span>}
              <span data-tauri-drag-region className="flex-1" />
              {recording?.state === "recording" && <span className="label shrink-0 text-oxblood-text">Recording</span>}
              <span data-tauri-drag-region className="shrink-0 text-[13px] tabular-nums text-ink-muted">{time(now)}</span>
            </div>
          )}
          <div ref={bottom} data-cutout data-player-bar className="absolute inset-x-3 bottom-3 rounded-sm bg-surface px-4 pt-3 pb-2.5">
            {line && state?.started && <LiveBar line={line} onSeek={seek} programme={on !== null} />}
            <div className="mt-2 flex items-center gap-3 text-[12px]">
              <button type="button" onClick={pause} disabled={!state?.started} aria-label={paused ? "Play" : "Pause"}
                className="grid h-8 w-8 place-items-center rounded-sm hover:bg-raised disabled:opacity-40">
                {paused ? <PlayGlyph /> : <PauseGlyph />}
              </button>
              {line && state?.started && (line.live ? (
                <span className="label text-ink">Live</span>
              ) : (
                <>
                  <span className="tabular-nums text-ink-muted">{behind(state.to - state.at)}</span>
                  <Small onClick={() => run({ kind: "live" })}>Go to live</Small>
                </>
              ))}
              {next && !pip && (
                <span className="min-w-0 truncate text-ink-faint">
                  <span className="mr-2 tabular-nums">{time(next.start)}</span>
                  {next.title}
                </span>
              )}
              <div className="flex-1" />
              {pip ? (
                <Small onClick={() => void togglePip()}>Back to the window</Small>
              ) : (
                <>
                  {nudge && <span role="status" className="tabular-nums text-ink">{nudge}</span>}
                  <Small onClick={() => run({ kind: "list" })}>Channels</Small>
                  <Small onClick={() => run({ kind: "record" })}>{recording ? "Stop recording" : "Record"}</Small>
                  <Small onClick={() => run({ kind: "player", intent: { kind: "mute" } })}>{player?.muted ? "Unmute" : "Mute"}</Small>
                  <Small onClick={() => run({ kind: "panel" })}>More</Small>
                  <Small onClick={() => run({ kind: "player", intent: { kind: "fullscreen" } })}>{full.on ? "Exit full screen" : "Full screen"}</Small>
                </>
              )}
            </div>
            {pad && !pip && <PadHints recording={!!recording} />}
          </div>
        </>
      )}
    </div>
  );
}

function LiveBar({ line, programme, onSeek }: { line: ReturnType<typeof bar>; programme: boolean; onSeek: (wall: number) => void }) {
  const long = Math.max(1, line.until - line.from);
  const part = (at: number) => Math.min(1, Math.max(0, (at - line.from) / long)) * 100;
  const [a, b] = [part(line.kept[0]), part(line.kept[1])];
  return (
    <div className="flex items-center gap-3">
      <span className="text-[11.5px] tabular-nums text-ink-faint">{time(line.from)}</span>
      <div
        role="slider"
        tabIndex={0}
        aria-label="Where in the programme"
        aria-valuemin={Math.round(line.from)}
        aria-valuemax={Math.round(line.until)}
        aria-valuenow={Math.round(line.at)}
        aria-valuetext={line.live ? `${time(line.at)}, live` : time(line.at)}
        onClick={(e) => {
          const r = e.currentTarget.getBoundingClientRect();
          onSeek(line.from + ((e.clientX - r.left) / r.width) * long);
        }}
        className="relative h-1.5 flex-1 cursor-pointer rounded-sm bg-line"
      >
        {/* What is kept, and can be gone back to. */}
        <div className="absolute inset-y-0 rounded-sm bg-line-strong" style={{ left: `${a}%`, width: `${b - a}%` }} />
        <div className="absolute inset-y-0 rounded-sm bg-oxblood-bright" style={{ left: `${programme ? 0 : a}%`, width: `${part(line.at) - (programme ? 0 : a)}%` }} />
      </div>
      <span className="text-[11.5px] tabular-nums text-ink-faint">{programme ? time(line.until) : "now"}</span>
    </div>
  );
}

function Small({ onClick, label, children }: { onClick: () => void; label?: string; children: React.ReactNode }) {
  return (
    <button type="button" onClick={onClick} aria-label={label} className="shrink-0 px-2 py-1 text-ink-muted hover:text-ink">
      {children}
    </button>
  );
}

function Card({ title, why, children }: { title: string; why: string; children: React.ReactNode }) {
  return (
    <div role="alertdialog" aria-label={title} className="pointer-events-auto mt-6 max-w-[560px] border-t border-line pt-6">
      <p className="text-[17px] text-ink">{title}</p>
      <p className="mt-1.5 text-[13.5px] leading-relaxed text-ink-muted">{why}</p>
      <div className="mt-6 flex justify-center gap-2.5">{children}</div>
    </div>
  );
}

function Choice({ ref, onClick, children }: { ref?: React.Ref<HTMLButtonElement>; onClick: () => void; children: React.ReactNode }) {
  return (
    <button ref={ref} type="button" onClick={onClick}
      className="h-10 rounded-sm border border-line-interactive px-5 text-[11.5px] font-semibold uppercase tracking-[0.12em] text-ink hover:bg-raised">
      {children}
    </button>
  );
}

const HINTS: [string, string][] = [
  ["A", "Pause"],
  ["▲▼", "Channel"],
  ["◀▶", "Back and forward"],
  ["Y", "Channels"],
  ["X", "Record"],
  ["≡", "More"],
  ["B", "Back"],
];
function PadHints({ recording }: { recording: boolean }) {
  return (
    <div aria-label="Controller buttons" role="note" className="mt-2 flex flex-wrap items-center gap-x-5 gap-y-1 text-[12px] text-ink-muted">
      {HINTS.map(([b, what]) => (
        <span key={what} className="flex items-center gap-1.5">
          <span className="hint-glyph" aria-hidden>{b}</span>
          {b === "X" && recording ? "Stop recording" : what}
        </span>
      ))}
    </div>
  );
}

function PlayGlyph() {
  return (
    <svg width="14" height="14" viewBox="0 0 14 14" aria-hidden>
      <path d="M3 1.5v11l9-5.5z" fill="currentColor" />
    </svg>
  );
}
function PauseGlyph() {
  return (
    <svg width="14" height="14" viewBox="0 0 14 14" aria-hidden>
      <path d="M3 1.5h3v11H3zM8 1.5h3v11H8z" fill="currentColor" />
    </svg>
  );
}
