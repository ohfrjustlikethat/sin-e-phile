import { useState } from "react";
import { Button, ProgressBar } from "@/design-system";
import { size, n } from "@/features/downloads/format";
import { commands, type RecordingView } from "@/lib/ipc";
import { useUi } from "@/lib/store";
import { toast } from "@/lib/toast";
import { useRecordings } from "./data";
import { done } from "./guide";
import { day, long, span, time, useNow } from "./when";

/** What was asked to be recorded, what is being recorded now, and what there is (Phase 25, E4). */
export function Recordings() {
  const all = useRecordings().data ?? [];
  const now = useNow(5);
  const running = all.filter((r) => r.state === "recording");
  const coming = all.filter((r) => r.state === "waiting").sort((a, b) => a.start - b.start);
  const over = all.filter((r) => r.state !== "recording" && r.state !== "waiting").sort((a, b) => b.start - a.start);
  if (all.length === 0) {
    return (
      <div className="mt-10 max-w-[60ch]">
        <p className="font-serif text-[26px] leading-snug text-ink">Nothing is recorded, and nothing is waiting to be.</p>
        <p className="mt-3 text-[14px] leading-relaxed text-ink-muted">
          Choose a programme in the guide and press Record. It is kept on this PC, named for what it is, and appears in
          your library when it is over. This PC is woken for it if it sleeps; it cannot be if it is turned off, or if
          sin·e·phile is closed.
        </p>
      </div>
    );
  }
  return (
    <div className="mt-8 flex flex-col gap-10">
      {running.length > 0 && <Some title="Recording now" items={running} now={now} />}
      {coming.length > 0 && <Some title="To be recorded" items={coming} now={now} />}
      {over.length > 0 && <Some title="Recorded" items={over} now={now} />}
    </div>
  );
}

function Some({ title, items, now }: { title: string; items: RecordingView[]; now: number }) {
  return (
    <section aria-label={title}>
      <h2 className="label border-b border-line pb-2">{title}</h2>
      <ul>
        {items.map((r) => (
          <Recording key={r.id} r={r} now={now} />
        ))}
      </ul>
    </section>
  );
}

function Recording({ r, now }: { r: RecordingView; now: number }) {
  const play = useUi((s) => s.play);
  const [asked, setAsked] = useState(false);
  const say = (p: Promise<{ status: "ok"; data: unknown } | { status: "error"; error: string }>) =>
    void p.then((x) => x.status === "error" && toast(x.error, "danger"));
  const kept = r.files.length > 0;
  const live = r.state === "recording";
  return (
    <li className="grid items-center gap-6 border-b border-line-subtle py-3.5" style={{ gridTemplateColumns: "150px minmax(0,1fr) auto" }}>
      <p className="text-[12.5px] leading-snug text-ink-faint">
        {day(r.start, now)}
        <span className="block tabular-nums">{span(r)}</span>
      </p>
      <div className="min-w-0">
        <p className="truncate font-serif text-[20px] leading-tight text-ink">
          {r.title}
          {r.season !== null && r.episode !== null && <span className="ml-2.5 text-[14px] text-ink-faint">S{r.season} E{r.episode}</span>}
        </p>
        <p className="mt-0.5 truncate text-[12.5px] text-ink-muted">
          {[r.channel, long(r.stop - r.start), n(r.bytes) > 0 ? size(n(r.bytes)) : null].filter(Boolean).join(" · ")}
        </p>
        {r.why && <p className="mt-1 text-[12.5px] text-ink-muted">{r.why}</p>}
        {live && (
          <div className="mt-2 flex items-center gap-3">
            <ProgressBar value={done(r, now)} label={`${r.title} recorded`} />
            <span className="shrink-0 text-[11.5px] tabular-nums text-ink-faint">until {time(r.stop)}</span>
          </div>
        )}
      </div>
      <div className="flex items-center gap-2">
        {asked ? (
          <>
            {kept && (
              <Button size="sm" variant="danger" onClick={() => say(commands.liveRemoveRecording(r.id, true))}>
                To the Recycle Bin
              </Button>
            )}
            <Button size="sm" onClick={() => say(commands.liveRemoveRecording(r.id, false))}>{kept ? "Keep the file" : "Take it off the list"}</Button>
            <Button size="sm" variant="ghost" onClick={() => setAsked(false)}>Cancel</Button>
          </>
        ) : (
          <>
            {kept && !live && (
              <Button size="sm" onClick={() => play({ target: r.files[0]!, title: r.title, mediaItemId: r.media_item_id, start: null })}>
                Watch
              </Button>
            )}
            {live || r.state === "waiting" ? (
              <Button size="sm" onClick={() => say(commands.liveStopRecording(r.id))}>{live ? "Stop" : "Do not record"}</Button>
            ) : (
              <Button size="sm" variant="ghost" aria-label={`Remove ${r.title}`} onClick={() => setAsked(true)}>Remove</Button>
            )}
          </>
        )}
      </div>
    </li>
  );
}
