import { useEffect, useRef } from "react";
import { commands, type TrackView } from "@/lib/ipc";
import { trackLabel } from "@/features/player/trackLabel";
import type { LiveNow } from "./acts";

/** What a channel can be asked beyond its buttons (the pad's Menu, More in the bar): its picture, sound and subtitles. */
export function LivePanel(p: {
  state: LiveNow | null;
  tracks: TrackView[];
  stats: boolean;
  onStats: () => void;
  night: boolean | null;
  onNight: () => void;
  sleep: string;
  onSleep: () => void;
  /** Set when the service kept the programme's beginning. */
  onFromStart: (() => void) | null;
  onMini: () => void;
  onPip: () => void;
  onKeys: () => void;
  onClose: () => void;
}) {
  const box = useRef<HTMLDivElement>(null);
  useEffect(() => box.current?.querySelector("button")?.focus(), []);
  const audio = p.tracks.filter((t) => t.kind === "audio");
  const subs = p.tracks.filter((t) => t.kind === "sub");
  const heights = p.state?.heights ?? [];
  const playing = p.state?.height ?? null;
  const wanted = p.state?.wanted ?? null;
  return (
    <div
      ref={box}
      data-cutout
      role="dialog"
      aria-label="Channel menu"
      className="absolute top-[68px] right-3 bottom-[var(--above-bar,96px)] flex w-[min(400px,38%)] flex-col gap-5 overflow-y-auto rounded-sm bg-surface px-5 py-5"
    >
      {p.onFromStart && (
        <section aria-label="From the start">
          <Row name="Watch it from the start" says="Your service kept its beginning" onClick={p.onFromStart} />
        </section>
      )}
      {heights.length > 1 && (
        <section aria-label="Picture">
          <h2 className="label mb-1.5">Picture</h2>
          <Row
            name="Automatic"
            says={wanted === null && playing !== null ? `${playing}p now, as large as your connection carries` : undefined}
            on={wanted === null}
            onClick={() => void commands.liveQuality(null)}
          />
          {heights.map((h) => (
            <Row key={h} name={`${h}p`} on={wanted === h} onClick={() => void commands.liveQuality(h)} />
          ))}
        </section>
      )}
      <section aria-label="Sound">
        <h2 className="label mb-1.5">Sound</h2>
        {audio.length > 1 &&
          audio.map((t) => (
            <Row key={t.id} name={trackLabel(t)} on={t.selected} onClick={() => void commands.playerAction({ kind: "audio", id: t.id })} />
          ))}
        <Row name="Night mode" says="Speech brought up, loud scenes held down" value={p.night ? "On" : "Off"} onClick={p.onNight} />
      </section>
      {subs.length > 0 && (
        <section aria-label="Subtitles">
          <h2 className="label mb-1.5">Subtitles</h2>
          <Row name="Off" on={!subs.some((t) => t.selected)} onClick={() => void commands.playerAction({ kind: "subtitles", id: null })} />
          {subs.map((t) => (
            <Row key={t.id} name={trackLabel(t)} on={t.selected} onClick={() => void commands.playerAction({ kind: "subtitles", id: t.id })} />
          ))}
        </section>
      )}
      <section aria-label="More">
        <h2 className="label mb-1.5">More</h2>
        <Row name="Sleep timer" value={p.sleep} onClick={p.onSleep} />
        <Row name="Statistics" value={p.stats ? "On" : "Off"} onClick={p.onStats} />
        <Row name="Keep watching while browsing" onClick={p.onMini} />
        <Row name="Picture in picture" onClick={p.onPip} />
        <Row name="Shortcuts" onClick={p.onKeys} />
        <Row name="Close" quiet onClick={p.onClose} />
      </section>
    </div>
  );
}

function Row({ name, says, value, on, quiet, onClick }: {
  name: string;
  says?: string | undefined;
  value?: string;
  on?: boolean;
  quiet?: boolean;
  onClick: () => void;
}) {
  return (
    <button type="button" onClick={onClick} aria-current={on || undefined}
      className="flex w-full items-center justify-between gap-4 rounded-sm px-2 py-1.5 text-left text-[14px] hover:bg-raised">
      <span>
        <span className={`block ${quiet ? "text-ink-muted" : "text-ink"}`}>{name}</span>
        {says && <span className="block text-[12px] text-ink-faint">{says}</span>}
      </span>
      {(value || on) && <span className="label shrink-0 text-ink-faint">{value ?? "Now"}</span>}
    </button>
  );
}
