import { forwardRef, useEffect, useRef, useState } from "react";
import { commands, type ChapterView, type StatView, type TrackView } from "@/lib/ipc";
import { clock, SHORTCUTS, type Shortcut } from "./intents";
import { changes, useControls } from "@/lib/controls";
import { trackLabel } from "./trackLabel";
import { SubtitleTools } from "./SubtitleTools";

/**
 * Phase 11's controls, each a panel cut out of the video like the player's bars.
 *
 * `PlayerMenu` is the pad's way in (Menu, ADR-0041): every control the keyboard has, as
 * buttons the D-pad moves between. `StatsPanel` is "statistics for nerds". `ShortcutsPanel`
 * is `?`, generated from the same table the keys are tested against.
 */

export interface Picture {
  brightness: number;
  contrast: number;
  saturation: number;
  /** One of `ASPECTS`' values: the file's own shape, a forced ratio, or cropped to fill. */
  aspect: string;
  /** A percentage, 100 untouched. */
  zoom: number;
}

export const PICTURE_DEFAULT: Picture = { brightness: 0, contrast: 0, saturation: 0, aspect: "auto", zoom: 100 };

/** The shapes the panel cycles through, as mpv is told them and as the viewer reads them. */
export const ASPECTS: [string, string][] = [
  ["auto", "As filmed"],
  ["16:9", "16:9"],
  ["4:3", "4:3"],
  ["2.35:1", "2.35:1"],
  ["fill", "Fill the screen"],
];

/** The next shape, wrapping round. */
export function nextAspect(aspect: string): string {
  const i = ASPECTS.findIndex(([value]) => value === aspect);
  return (ASPECTS[(i + 1) % ASPECTS.length] ?? ASPECTS[0]!)[0];
}

export const ZOOM_MIN = 50;
export const ZOOM_MAX = 300;

interface MenuProps {
  /** The film, as its subtitles are said to be made for it. */
  title: string;
  tracks: TrackView[];
  picture: Picture;
  audioDelayMs: number;
  /** Another app holds the sound device: this film plays without sound (Appendix F, I20). */
  soundBusy?: boolean;
  onRetrySound?: () => void;
  /** Playback speed, 1 normal. */
  speed: number;
  stats: boolean;
  /** How many chapters it has, and the list of them (Appendix F, I08). */
  chapters: number;
  onChapters: () => void;
  /** The sleep timer, as it stands; each press moves it on (I02). */
  sleep: string;
  onSleep: () => void;
  /** The part played over and over, as it stands (I09). */
  repeat: string;
  onRepeat: () => void;
  /** Quiet speech brought up and loud scenes held down, for this profile (I04); null while it is asked. */
  night: boolean | null;
  onNight: () => void;
  /** The next best subtitles, when the ones showing are wrong (I11). */
  onNextSubtitles: () => void;
  /** A second language with the first (I06). */
  onSecondSubtitles: (id: number | null) => void;
  onSpeed: (faster: boolean) => void;
  onAudio: (id: number) => void;
  onSubtitles: (id: number | null) => void;
  onSubtitleDelay: (ms: number) => void;
  onAudioDelay: (ms: number) => void;
  onPicture: (p: Picture) => void;
  onStats: () => void;
  onMini: () => void;
  onPip: () => void;
  onShortcuts: () => void;
  onClose: () => void;
  /** The film is on another screen: what only the picture and sound here can do is not offered. */
  away?: boolean;
  /** Which screen it plays on (Phase 27). */
  screen: string;
  onScreens: () => void;
  /** How many are in the room (Phase 27); none, and there is no room. */
  together: number | null;
  onTogether: () => void;
}

const row = "flex w-full items-center justify-between gap-4 rounded-sm px-2 py-1.5 text-left text-[14px] hover:bg-raised";
const small = "h-8 w-8 rounded-sm border border-line-strong text-[15px] text-ink hover:bg-raised";

export const PlayerMenu = forwardRef<HTMLDivElement, MenuProps>(function PlayerMenu(p, ref) {
  const first = useRef<HTMLButtonElement>(null);
  const off = useRef<HTMLButtonElement>(null);
  // On another screen there may be nothing to choose of the sound: a remote still has to begin somewhere.
  useEffect(() => (first.current && !first.current.disabled ? first : off).current?.focus(), []);
  const [seconds, setSeconds] = useState(false);
  const audio = p.tracks.filter((t) => t.kind === "audio");
  const subs = p.tracks.filter((t) => t.kind === "sub");
  const second = subs.find((t) => t.second);
  // A second language is another one than the first's.
  const spoken = subs.find((t) => t.selected)?.lang;
  const others = subs.filter((t) => !t.selected && (t.second || t.lang === null || t.lang !== spoken));
  const step = (key: "brightness" | "contrast" | "saturation", by: number) =>
    p.onPicture({ ...p.picture, [key]: Math.max(-100, Math.min(100, p.picture[key] + by)) });
  const zoom = (by: number) =>
    p.onPicture({ ...p.picture, zoom: Math.max(ZOOM_MIN, Math.min(ZOOM_MAX, p.picture.zoom + by)) });
  const shape = ASPECTS.find(([value]) => value === p.picture.aspect)?.[1] ?? "As filmed";
  const label = trackLabel;

  return (
    <div
      ref={ref}
      data-cutout
      role="dialog"
      aria-label="Player menu"
      className="absolute top-[68px] right-3 bottom-[var(--above-bar,96px)] flex w-[min(420px,38%)] flex-col gap-5 overflow-y-auto rounded-sm bg-surface px-5 py-5"
    >
      {p.soundBusy && (
        <section aria-label="Sound device">
          <h2 className="label mb-1.5">Sound</h2>
          <p className="px-2 pb-1.5 text-[13px] text-ink-muted">
            Another app is using the sound device, so this is playing without sound. Close it, then try again.
          </p>
          <button type="button" ref={first} className={row} onClick={p.onRetrySound}>
            <span className="text-ink">Try sound again</span>
          </button>
        </section>
      )}
      <section aria-label="Sound">
        {!p.soundBusy && <h2 className="label mb-1.5">Sound</h2>}
        {audio.length > 1 &&
          audio.map((t, i) => (
            <button key={t.id} ref={i === 0 && !p.soundBusy ? first : undefined} type="button" className={row} onClick={() => p.onAudio(t.id)}>
              <span className="text-ink">{label(t)}</span>
              {t.selected && <span className="label text-ink-faint">Playing</span>}
            </button>
          ))}
        {!p.away && <button
          type="button"
          ref={audio.length > 1 || p.soundBusy ? undefined : first}
          className={row}
          aria-pressed={p.night === true}
          onClick={p.onNight}
          disabled={p.night === null}
        >
          <span>
            <span className="block text-ink">Night mode</span>
            <span className="block text-[12px] text-ink-faint">Speech brought up, loud scenes held down</span>
          </span>
          <span className="label text-ink-faint">{p.night ? "On" : "Off"}</span>
        </button>}
        {p.away && audio.length < 2 && (
          <p className="px-2 py-1.5 text-[13px] text-ink-muted">This film has one sound.</p>
        )}
      </section>
      <section aria-label="Subtitles">
        <h2 className="label mb-1.5">Subtitles</h2>
        <button type="button" ref={off} className={row} onClick={() => p.onSubtitles(null)}>
          <span className="text-ink">Off</span>
          {!subs.some((t) => t.selected) && <span className="label text-ink-faint">Now</span>}
        </button>
        {subs.map((t) => (
          <button key={t.id} type="button" className={row} onClick={() => p.onSubtitles(t.id)}>
            <span className="text-ink">{label(t)}</span>
            {t.selected && <span className="label text-ink-faint">Now</span>}
          </button>
        ))}
        {subs.some((t) => t.selected) && (
          <button type="button" className={row} onClick={p.onNextSubtitles}>
            <span className="text-ink-muted">Wrong ones? Try the next</span>
          </button>
        )}
        {!p.away && others.length > 0 && (
          <>
            <button type="button" className={row} aria-expanded={seconds} onClick={() => setSeconds((v) => !v)}>
              <span className="text-ink">A second language</span>
              <span className="truncate text-[13px] text-ink-muted">{second ? label(second) : "Off"}</span>
            </button>
            {seconds && (
              <div className="ml-2 flex flex-col border-l border-line-subtle pl-2" aria-label="A second language">
                {second && (
                  <button type="button" className={row} onClick={() => p.onSecondSubtitles(null)}>
                    <span className="text-[13px] text-ink">Off</span>
                  </button>
                )}
                {others.map((t) => (
                  <button key={t.id} type="button" className={row} onClick={() => p.onSecondSubtitles(t.id)}>
                    <span className="text-[13px] text-ink">{label(t)}</span>
                    {t.second && <span className="label text-ink-faint">Now</span>}
                  </button>
                ))}
              </div>
            )}
          </>
        )}
        <div className="mt-1 flex items-center gap-2 px-2">
          <span className="flex-1 text-[13px] text-ink-muted">Timing</span>
          <button type="button" className={small} aria-label="Subtitles earlier" onClick={() => p.onSubtitleDelay(-100)}>−</button>
          <button type="button" className={small} aria-label="Subtitles later" onClick={() => p.onSubtitleDelay(100)}>+</button>
        </div>
        <SubtitleTools title={p.title} />
      </section>
      {!p.away && <>
      <section aria-label="Sound timing">
        <div className="flex items-center gap-2 px-2">
          <span className="flex-1 text-[13px] text-ink-muted">
            Sound timing <span className="tabular-nums text-ink">{p.audioDelayMs > 0 ? "+" : ""}{p.audioDelayMs} ms</span>
          </span>
          <button type="button" className={small} aria-label="Sound earlier" onClick={() => p.onAudioDelay(-100)}>−</button>
          <button type="button" className={small} aria-label="Sound later" onClick={() => p.onAudioDelay(100)}>+</button>
        </div>
      </section>
      <section aria-label="Speed">
        <div className="flex items-center gap-2 px-2">
          <span className="flex-1 text-[13px] text-ink-muted">
            Speed <span className="tabular-nums text-ink">{p.speed === 1 ? "Normal" : `${p.speed}×`}</span>
          </span>
          <button type="button" className={small} aria-label="Slower" onClick={() => p.onSpeed(false)}>−</button>
          <button type="button" className={small} aria-label="Faster" onClick={() => p.onSpeed(true)}>+</button>
        </div>
      </section>
      <section aria-label="Picture">
        <h2 className="label mb-1.5">Picture</h2>
        <button
          type="button"
          className={row}
          aria-label={`Shape: ${shape}`}
          onClick={() => p.onPicture({ ...p.picture, aspect: nextAspect(p.picture.aspect) })}
        >
          <span className="text-ink-muted">Shape</span>
          <span className="text-ink">{shape}</span>
        </button>
        <div className="flex items-center gap-2 px-2 py-0.5">
          <span className="flex-1 text-[13px] text-ink-muted">
            Zoom <span className="tabular-nums text-ink">{p.picture.zoom}%</span>
          </span>
          <button type="button" className={small} aria-label="Zoom out" onClick={() => zoom(-10)}>−</button>
          <button type="button" className={small} aria-label="Zoom in" onClick={() => zoom(10)}>+</button>
        </div>
        {(["brightness", "contrast", "saturation"] as const).map((key) => (
          <div key={key} className="flex items-center gap-2 px-2 py-0.5">
            <span className="flex-1 text-[13px] capitalize text-ink-muted">
              {key} <span className="tabular-nums text-ink">{p.picture[key]}</span>
            </span>
            <button type="button" className={small} aria-label={`Less ${key}`} onClick={() => step(key, -10)}>−</button>
            <button type="button" className={small} aria-label={`More ${key}`} onClick={() => step(key, 10)}>+</button>
          </div>
        ))}
        <button type="button" className={`${row} mt-1`} onClick={() => p.onPicture(PICTURE_DEFAULT)}>
          <span className="text-ink-muted">Reset the picture</span>
        </button>
      </section>
      </>}
      <section aria-label="More" className="flex flex-col">
        <button type="button" className={row} aria-label={`Play on: ${p.screen}`} onClick={p.onScreens}>
          <span className="text-ink">Play on</span>
          <span className="truncate text-[13px] text-ink-muted">{p.screen}</span>
        </button>
        {!p.away && (
          <button type="button" className={row} onClick={p.onTogether}>
            <span className="text-ink">Watch together</span>
            <span className="text-[13px] text-ink-muted">{p.together === null ? "With a friend" : `${p.together} here`}</span>
          </button>
        )}
        {p.chapters > 1 && (
          <button type="button" className={row} onClick={p.onChapters}>
            <span className="text-ink">Chapters</span>
            <span className="tabular-nums text-ink-faint">{p.chapters}</span>
          </button>
        )}
        <button type="button" className={row} aria-label={`Sleep timer: ${p.sleep}`} onClick={p.onSleep}>
          <span className="text-ink">Sleep timer</span>
          <span className="tabular-nums text-ink-muted">{p.sleep}</span>
        </button>
        {!p.away && <>
        <button type="button" className={row} aria-label={`Repeat a part: ${p.repeat}`} onClick={p.onRepeat}>
          <span className="text-ink">Repeat a part</span>
          <span className="tabular-nums text-ink-muted">{p.repeat}</span>
        </button>
        <button type="button" className={row} onClick={p.onStats}>
          <span className="text-ink">Statistics</span>
          {p.stats && <span className="label text-ink-faint">On</span>}
        </button>
        </>}
        <button type="button" className={row} onClick={p.onMini}>
          <span className="text-ink">Keep watching while browsing</span>
        </button>
        {!p.away && (
          <button type="button" className={row} onClick={p.onPip}>
            <span className="text-ink">Picture in picture</span>
          </button>
        )}
        <button type="button" className={row} onClick={p.onShortcuts}>
          <span className="text-ink">Shortcuts</span>
        </button>
        <button type="button" className={row} onClick={p.onClose}>
          <span className="text-ink-muted">Close</span>
        </button>
      </section>
    </div>
  );
});

/** Appendix F, I08: every chapter, the one playing first in focus; choosing one goes there. */
export function ChaptersPanel({
  chapters, position, onPick, onClose,
}: {
  chapters: ChapterView[];
  position: number;
  onPick: (seconds: number) => void;
  onClose: () => void;
}) {
  const now = useRef<HTMLButtonElement>(null);
  useEffect(() => now.current?.focus(), []);
  // The last one that has begun.
  const at = Math.max(0, chapters.filter((c) => (c.time ?? 0) <= position + 0.5).length - 1);
  // A chapter named only by its time says what the clock beside it does.
  const name = (c: ChapterView, i: number) => (c.title && !/^[\d:.]+$/.test(c.title.trim()) ? c.title : `Chapter ${i + 1}`);
  return (
    <div
      data-cutout
      role="dialog"
      aria-label="Chapters"
      className="absolute top-[68px] right-3 bottom-[var(--above-bar,96px)] flex w-[min(420px,38%)] flex-col overflow-y-auto rounded-sm bg-surface px-5 py-5"
    >
      <h2 className="label mb-1.5">Chapters</h2>
      {chapters.map((c, i) => (
        <button key={i} ref={i === at ? now : undefined} type="button" className={row} onClick={() => onPick(c.time ?? 0)}>
          <span className={i === at ? "text-ink" : "text-ink-muted"}>{name(c, i)}</span>
          <span className="tabular-nums text-ink-faint">{clock(c.time)}</span>
        </button>
      ))}
      <button type="button" className={`${row} mt-2`} onClick={onClose}>
        <span className="text-ink-muted">Close</span>
      </button>
    </div>
  );
}

export const StatsPanel = forwardRef<HTMLDivElement, object>(function StatsPanel(_props, ref) {
  const [stats, setStats] = useState<StatView[]>([]);
  useEffect(() => {
    let live = true;
    const tick = () =>
      void commands.playerStats().then((r) => {
        if (live && r.status === "ok") setStats(r.data);
      });
    tick();
    const t = window.setInterval(tick, 1000);
    return () => {
      live = false;
      window.clearInterval(t);
    };
  }, []);
  return (
    <div ref={ref} data-cutout aria-label="Statistics" className="absolute top-[68px] left-3 rounded-sm bg-surface px-4 py-3">
      <table className="text-[12px]">
        <tbody>
          {stats.map((s) => (
            <tr key={s.name}>
              <td className="pr-4 text-ink-faint">{s.name}</td>
              <td className="tabular-nums text-ink">{s.value}</td>
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  );
});

/** What the keys and buttons do: a film's, unless told of others (a channel's, Phase 25). */
export const ShortcutsPanel = forwardRef<
  HTMLDivElement,
  { onClose: () => void; of?: Pick<Shortcut, "keys" | "pad" | "does">[] }
>(function ShortcutsPanel({ onClose, of = SHORTCUTS }, ref) {
  const close = useRef<HTMLButtonElement>(null);
  useEffect(() => close.current?.focus(), []);
  return (
    <div
      ref={ref}
      data-cutout
      role="dialog"
      aria-label="Shortcuts"
      className="absolute top-1/2 left-1/2 max-h-[80%] w-[min(720px,90%)] -translate-x-1/2 -translate-y-1/2 overflow-y-auto rounded-sm border border-line-strong bg-surface px-6 py-5"
    >
      <div className="mb-3 flex items-baseline justify-between">
        <h2 className="font-display text-[20px] font-semibold">Shortcuts</h2>
        <button ref={close} type="button" onClick={onClose} className="label hover:text-ink">
          Close
        </button>
      </div>
      <table className="w-full text-[13px]">
        <thead>
          <tr className="label text-left text-ink-faint">
            <th className="pb-2 font-normal">Keyboard</th>
            <th className="pb-2 font-normal">Controller</th>
            <th className="pb-2 font-normal" />
          </tr>
        </thead>
        <tbody>
          {of.map((s) => (
            <tr key={s.does} className="border-t border-line-subtle">
              <td className="py-1.5 pr-4 text-ink">{s.keys || "—"}</td>
              <td className="py-1.5 pr-4 text-ink">{s.pad ?? "—"}</td>
              <td className="py-1.5 text-ink-muted">{s.does}</td>
            </tr>
          ))}
        </tbody>
      </table>
      <ChangedControls />
    </div>
  );
});

/** Appendix F, I62: keys and buttons changed in Settings, Controller, which the list above shows as they came. */
function ChangedControls() {
  const changed = changes(useControls((s) => s.controls));
  if (changed.length === 0) return null;
  return (
    <p className="mt-3 text-[12px] leading-relaxed text-ink-muted">
      Changed in Settings, Controller: {changed.join("; ")}.
    </p>
  );
}
