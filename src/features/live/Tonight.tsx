import { Rail } from "@/design-system";
import { TitleCard } from "@/features/home/TitleCard";
import { commands, type OnTonight } from "@/lib/ipc";
import { useTonight } from "./data";
import type { Chosen } from "./LiveScreen";
import type { Watch } from "./watch";
import { time, useNow } from "./when";

/**
 * On tonight: the films and shows of the next hours that this person would like most, by the same ranking as Home's
 * (Phase 25). One that is on is watched; one still to come opens as a programme, to be recorded. Absent when the guide
 * names nothing the catalogue knows.
 */
export function Tonight({ onWatch, onChoose }: { onWatch: Watch; onChoose: (c: Chosen) => void }) {
  const found = useTonight().data ?? [];
  const now = useNow();
  const open = async (t: OnTonight) => {
    if (t.start <= now) return onWatch({ id: t.channel_id, name: t.channel });
    const [channel, guide] = await Promise.all([
      commands.liveChannel(t.channel_id),
      commands.liveGuide([t.channel_id], t.start, t.start + 1),
    ]);
    if (channel.status === "error" || !channel.data || guide.status === "error") return;
    const programme = guide.data[0]?.programmes.find((p) => p.start === t.start) ?? null;
    onChoose({ channel: channel.data, programme });
  };
  if (found.length < 3) return null;
  return (
    <div className="mt-1 border-b border-line-subtle">
      <Rail
        within
        label="On tonight, for you"
        items={found}
        keyOf={(t) => `${t.channel_id}:${t.start}`}
        itemWidth={194}
        render={(t, i) => (
          <div>
            <TitleCard
              id={t.card.id}
              film={{
                id: String(t.card.id),
                title: t.card.title,
                year: t.card.year ?? 0,
                director: t.card.note ?? t.card.made_by ?? "",
                spine: i + 1,
                kind: t.card.kind,
              }}
              onOpen={() => void open(t)}
            />
            <p className="mt-1.5 truncate text-[12px] text-ink-muted">
              <span className="tabular-nums">{t.start <= now ? "On now" : time(t.start)}</span> · {t.channel}
            </p>
          </div>
        )}
      />
    </div>
  );
}
