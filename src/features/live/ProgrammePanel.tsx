import { useEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { useQueryClient } from "@tanstack/react-query";
import { Button } from "@/design-system";
import { useScreenHints, type Hint } from "@/design-system/focus/FocusLayer";
import { commands } from "@/lib/ipc";
import { useUi } from "@/lib/store";
import { toast } from "@/lib/toast";
import { Favourite, Logo } from "./ChannelList";
import { LIVE, useProgrammes, useSources } from "./data";
import type { Chosen } from "./LiveScreen";
import type { Watch } from "./watch";
import { day, long, span, time, useNow, when } from "./when";

const HINTS: Hint[] = [
  ["A", "Select"],
  ["B", "Close"],
];

/**
 * A programme, or a channel, in full (Phase 25): what it is, and what can be done with it. From the right, as the
 * streams of a title are; the first step of the app's Back closes it.
 */
export function ProgrammePanel({ channel, programme: p, onWatch, onClose }: Chosen & { onWatch: Watch; onClose: () => void }) {
  const box = useRef<HTMLDivElement>(null);
  const client = useQueryClient();
  const now = useNow();
  const openDetail = useUi((s) => s.openDetail);
  const source = useSources().data?.find((s) => s.id === channel.source_id);
  const [busy, setBusy] = useState(false);
  const [recording, setRecording] = useState(p?.recording ?? null);
  const programmes = useProgrammes([channel.id], now, now + 12 * 3600);
  const after = programmes(channel.id).filter((x) => x.start >= (p?.stop ?? now)).slice(0, 6);

  useScreenHints(HINTS);

  const close = useRef(onClose);
  close.current = onClose;
  useEffect(() => {
    const from = document.activeElement as HTMLElement | null;
    useUi.setState({ panelBack: () => close.current() });
    box.current?.querySelector<HTMLElement>("[data-first]")?.focus();
    return () => {
      useUi.setState({ panelBack: null });
      from?.focus();
    };
  }, []);

  const on = p !== null && p.start <= now && p.stop > now;
  const over = p !== null && p.stop <= now;
  const record = async () => {
    setBusy(true);
    const r = recording === null ? await commands.liveRecord(channel.id, p?.start ?? null) : await commands.liveStopRecording(recording);
    setBusy(false);
    if (r.status === "error") return toast(r.error, "danger");
    if (recording !== null) {
      setRecording(null);
      toast(on ? "Recording stopped. What there is of it is in your library." : "It will not be recorded.", "neutral");
    } else if (r.data) {
      setRecording(r.data.id);
      toast(r.data.warning ?? (p ? `${p.title} will be in your library when it is over.` : "Recording for an hour."), r.data.warning ? "neutral" : "success");
    }
    void client.invalidateQueries({ queryKey: LIVE });
  };
  const check = async () => {
    setBusy(true);
    const r = await commands.liveCheckOne(channel.id);
    setBusy(false);
    if (r.status === "error") toast(r.error, "danger");
    else toast(r.data === null ? `${channel.name} answers.` : `${channel.name}: ${r.data}`, r.data === null ? "success" : "danger");
  };

  return createPortal(
    <div className="fixed inset-0 z-40" style={{ background: "var(--scrim)" }} onClick={(e) => e.target === e.currentTarget && onClose()}>
      <div ref={box} role="dialog" aria-modal="true" aria-label={p?.title ?? channel.name}
        data-side-panel
        className="absolute inset-y-0 right-0 flex w-[min(520px,94%)] flex-col overflow-y-auto border-l border-line bg-base px-9 py-9">
        <div className="flex items-center gap-4">
          <Logo channel={channel} size={52} />
          <div className="min-w-0 flex-1">
            <p className="truncate font-display text-[19px] font-extrabold tracking-[-0.02em] text-ink">{channel.name}</p>
            <p className="truncate text-[12.5px] text-ink-faint">
              {[channel.number, channel.category, channel.picture, source?.name].filter((x) => x !== null && x !== undefined).join(" · ")}
            </p>
          </div>
        </div>

        {p ? (
          <>
            <p className="label mt-9">
              {when(p, now)} · {long(p.stop - p.start)}
              {p.new ? " · New" : ""}
            </p>
            <h2 className="mt-3 font-serif text-[38px] leading-[1.04] tracking-[-0.015em] text-ink">{p.title}</h2>
            {(p.subtitle || p.season !== null || p.year !== null) && (
              <p className="mt-2 text-[15px] text-ink-muted">
                {[p.season !== null && p.episode !== null ? `Season ${p.season}, episode ${p.episode}` : null, p.subtitle, p.year].filter(Boolean).join(" · ")}
              </p>
            )}
            {p.about && <p className="mt-5 text-[14px] leading-relaxed text-ink-muted">{p.about}</p>}
          </>
        ) : (
          <p className="mt-9 text-[14px] leading-relaxed text-ink-muted">
            This channel has no guide, so what is on is not known here. Its playlist can be given one in Playlists.
          </p>
        )}
        {channel.dead && <p className="mt-5 border-l-[3px] border-danger pl-3 text-[13px] text-ink-muted">{channel.dead}</p>}

        <div className="mt-8 flex flex-wrap gap-2.5">
          {(on || !p) && (
            <Button data-first variant="primary" onClick={() => (onClose(), onWatch(channel))}>Watch</Button>
          )}
          {p?.kept && (
            <Button data-first={over || undefined} variant={over ? "primary" : "secondary"} onClick={() => (onClose(), onWatch(channel, p))}>
              {over ? "Watch" : "From the start"}
            </Button>
          )}
          {!over && (
            <Button data-first={(!on && p !== null) || undefined} loading={busy} onClick={() => void record()}>
              {recording === null ? "Record" : on ? "Stop recording" : "Do not record"}
            </Button>
          )}
          {p?.media_item_id != null && (
            <Button onClick={() => (onClose(), openDetail(p.media_item_id!))}>About the title</Button>
          )}
          {over && !p?.kept && <p className="text-[13px] text-ink-faint">It is over, and this service does not keep what it showed.</p>}
        </div>

        {after.length > 0 && (
          <section aria-label="Next on this channel" className="mt-10">
            <h3 className="label border-t border-line pt-3">Next on this channel</h3>
            <ul className="mt-2">
              {after.map((x) => (
                <li key={x.start} className="flex gap-4 py-1.5 text-[13.5px]">
                  <span className="w-[72px] shrink-0 tabular-nums text-ink-faint">{time(x.start)}</span>
                  <span className="min-w-0 truncate text-ink-muted" title={`${day(x.start, now)}, ${span(x)}`}>{x.title}</span>
                </li>
              ))}
            </ul>
          </section>
        )}
        <div className="mt-8 flex flex-wrap items-center gap-2 border-t border-line pt-4">
          <Favourite channel={channel} words />
          <Button variant="ghost" size="sm" loading={busy} onClick={() => void check()}>Is it there?</Button>
          <span className="flex-1" />
          <Button variant="ghost" size="sm" onClick={onClose}>Close</Button>
        </div>
      </div>
    </div>,
    // Out of the page, whose arrival animates it, and still within what TV mode enlarges.
    document.getElementById("root") ?? document.body,
  );
}
