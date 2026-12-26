import { useEffect, useMemo, useRef, useState } from "react";
import type { LiveChannelView, ProgrammeView } from "@/lib/ipc";
import { Input, Skeleton, Tabs } from "@/design-system";
import { usePageHeight } from "@/lib/pageHeight";
import { useUi, type LiveTab } from "@/lib/store";
import { ChannelList } from "./ChannelList";
import { GuideGrid } from "./GuideGrid";
import { LiveFilters } from "./LiveFilters";
import { Playlists } from "./Playlists";
import { ProgrammePanel } from "./ProgrammePanel";
import { Recordings } from "./Recordings";
import { Tonight } from "./Tonight";
import { useChannels, useCounts, useLiveChanges, useRecordings, useSources } from "./data";
import { useWatch } from "./watch";

/**
 * Live Channels (SPEC.md Phase 25): television from a playlist the person supplies. In the index's own form (ADR-0058):
 * the filters on the left, what they leave on the right, as a list, as a guide with the hours across, and with what was
 * recorded. sin-e-phile ships no channel and suggests none (§2.1), so until there is a playlist this page is the way to
 * add one, beside the guide's empty shape.
 */

/** What a channel or a programme's panel is about. */
export interface Chosen {
  channel: LiveChannelView;
  programme: ProgrammeView | null;
}

export function LiveScreen() {
  useLiveChanges();
  const sources = useSources();
  const recordings = useRecordings();
  const tab = useUi((s) => s.liveTab);
  const setTab = useUi((s) => s.setLiveTab);
  const page = useRef<HTMLElement>(null);
  const height = usePageHeight(page);
  const none = sources.data?.length === 0;
  // What was recorded stays when its playlist goes.
  const kept = (recordings.data?.length ?? 0) > 0;

  return (
    <section
      ref={page}
      aria-label="Live Channels"
      className="grid"
      style={{ gridTemplateColumns: "var(--index-col) minmax(0, 1fr)", minHeight: height, ["--page-h" as string]: `${height}px` }}
    >
      <div className="border-r border-line-subtle" />
      {sources.isPending ? (
        <div className="pt-10 pr-14 pl-8">
          <Heading />
          <Skeleton className="mt-10 h-[420px] w-full" />
        </div>
      ) : none && !kept ? (
        <div className="min-w-0 pt-10 pr-14 pl-8 pb-24">
          <Heading />
          <Playlists first />
        </div>
      ) : (
        <Channels tab={none && tab !== "playlists" ? "recordings" : tab} setTab={setTab} />
      )}
    </section>
  );
}

function Heading({ count }: { count?: string | undefined }) {
  return (
    <header className="flex flex-wrap items-baseline gap-4">
      <h1 className="font-display text-[40px] font-extrabold leading-none tracking-[-0.04em] text-ink">Live Channels</h1>
      {count && <p className="label">{count}</p>}
    </header>
  );
}

const TABS = [
  { id: "channels", label: "Channels" },
  { id: "guide", label: "Guide" },
  { id: "recordings", label: "Recordings" },
  { id: "playlists", label: "Playlists" },
];

function Channels({ tab, setTab }: { tab: LiveTab; setTab: (tab: LiveTab) => void }) {
  const ask = useUi((s) => s.liveAsk);
  const setAsk = useUi((s) => s.setLiveAsk);
  const counts = useCounts();
  const [chosen, setChosen] = useState<Chosen | null>(null);
  const watch = useWatch();
  // Typed, and asked for once the typing stops.
  const [text, setText] = useState(ask.text ?? "");
  useEffect(() => {
    const t = window.setTimeout(() => {
      const wanted = text.trim() || null;
      if (wanted !== useUi.getState().liveAsk.text) setAsk({ ...useUi.getState().liveAsk, text: wanted });
    }, 200);
    return () => window.clearTimeout(t);
  }, [text, setAsk]);

  const browsing = tab === "channels" || tab === "guide";
  const first = useChannels(ask, 0, 1);
  const total = first.total;
  const plain = useMemo(() => ask.of === "all" && !ask.category && !ask.country && !ask.source_id && !ask.text, [ask]);
  const count = browsing && total !== null ? `${total.toLocaleString()} ${total === 1 ? "channel" : "channels"}` : undefined;

  return (
    <div className="grid min-w-0 gap-10 pt-10 pr-14 pl-8 pb-24" style={{ gridTemplateColumns: browsing ? "220px minmax(0, 1fr)" : "minmax(0, 1fr)" }}>
      {browsing && <LiveFilters ask={ask} set={(change) => setAsk({ ...ask, ...change })} counts={counts.data ?? null} />}
      <div className="min-w-0">
        <Heading count={count} />
        <div className="mt-6 flex flex-wrap items-end justify-between gap-x-8 gap-y-3 border-b border-line">
          <Tabs tabs={TABS} active={tab} onChange={(id) => setTab(id as LiveTab)} />
          {browsing && (
            <div className="mb-2 w-[300px]">
              <Input
                aria-label="Find a channel or a programme"
                placeholder="Find a channel, or what is on"
                value={text}
                onChange={(e) => setText(e.target.value)}
              />
            </div>
          )}
        </div>
        {tab === "channels" && plain && <Tonight onWatch={watch} onChoose={setChosen} />}
        {tab === "channels" && <ChannelList key={JSON.stringify(ask)} ask={ask} onWatch={watch} onChoose={setChosen} />}
        {tab === "guide" && <GuideGrid key={JSON.stringify(ask)} ask={ask} onWatch={watch} onChoose={setChosen} />}
        {tab === "recordings" && <Recordings />}
        {tab === "playlists" && <Playlists />}
      </div>
      {chosen && <ProgrammePanel {...chosen} onWatch={watch} onClose={() => setChosen(null)} />}
    </div>
  );
}
