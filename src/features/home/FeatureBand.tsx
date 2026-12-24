import { Button } from "@/design-system";
import type { HomeCard, RailView } from "@/lib/ipc";
import { useUi } from "@/lib/store";
import { useArtworkOn, useTitleImage } from "./TitleCard";

/** A card Home can feature: the card, the rail it sits in, and its place there. */
export interface Featured {
  card: HomeCard;
  rail: RailView;
  index: number;
}

/** "1 h 42", or nothing. */
function runtime(minutes: number | null): string | null {
  if (!minutes) return null;
  return `${Math.floor(minutes / 60)} h ${String(minutes % 60).padStart(2, "0")}`;
}

/**
 * The feature band: ADR-0042's billboard in the Index form the author chose (ADR-0058).
 *
 * Type on the left (where the card sits and its number, the title in the display face, who made it and when, the line
 * that says why it is here, Play and More); on the right the card's backdrop when the person chose a source of
 * artwork, and the designed plate when not, which is the default (§9.4 designs the artwork-free state first).
 *
 * It follows focus: Home sets `featured` to whichever card the keyboard, the pad or the pointer is on, and both halves
 * cross-fade to it (`feature-fade`, 200 ms of opacity only, so the compositor does it at 60 fps; reduced motion
 * shortens it, §9.3). Keyed by the card, so a new card is a new element that fades in rather than a text swap.
 */
export function FeatureBand({ featured }: { featured: Featured }) {
  const { card, rail, index } = featured;
  const openDetail = useUi((s) => s.openDetail);
  const openAndPlay = useUi((s) => s.openAndPlay);
  const on = useArtworkOn();
  const still = useTitleImage("backdrop", card.id, on);
  const byline = [card.made_by, card.year, runtime(card.runtime_minutes)].filter(Boolean).join(" · ");
  const number = String(index + 1).padStart(3, "0");
  return (
    <section
      data-feature-band
      aria-label={`Featured: ${card.title}`}
      className="grid items-stretch gap-12 px-16 pt-8"
      style={{ gridTemplateColumns: "minmax(0, 5fr) minmax(0, 6fr)" }}
    >
      <div key={card.id} data-feature-copy className="feature-fade flex min-w-0 flex-col justify-end pb-1">
        <p className="flex items-baseline gap-3.5 border-t border-line-strong pt-3">
          <span className="spine">
            {rail.title} · {number}
          </span>
        </p>
        <h1 className="mt-5 font-serif text-[clamp(48px,5.2vw,92px)] leading-[0.92] tracking-[-0.02em] text-ink">
          {card.title}
        </h1>
        {byline && <p className="label mt-4">{byline}</p>}
        {card.note && <p className="mt-3 max-w-[46ch] text-[16px] leading-snug text-ink-muted">{card.note}</p>}
        <div className="mt-6 flex gap-3">
          {/* A series is not played itself, its episodes are: its page opens at the next one. */}
          <Button
            variant="primary"
            onClick={() => (card.is_show ? openDetail(card.id) : openAndPlay(card.id))}
          >
            {card.progress ? "Resume" : "Play"}
          </Button>
          <Button variant="secondary" onClick={() => openDetail(card.id)}>
            More
          </Button>
        </div>
      </div>
      <div
        aria-hidden
        data-feature-plate
        className="relative hidden aspect-video overflow-hidden rounded-sm border border-line-subtle bg-surface md:block"
      >
        {on && still.data ? (
          <img
            key={card.id}
            src={still.data}
            alt=""
            className="feature-fade absolute inset-0 h-full w-full object-cover"
          />
        ) : (
          <Plate key={card.id} number={number} kind={card.kind} />
        )}
      </div>
    </section>
  );
}

/**
 * The plate without artwork: a hairline grid, the card's number large and faint, and what kind of title it is. Drawn
 * with rules rather than a gradient (§9.0 bans gradients as decoration).
 */
function Plate({ number, kind }: { number: string; kind: HomeCard["kind"] }) {
  return (
    <div className="feature-fade absolute inset-0">
      {[25, 50, 75].map((x) => (
        <span key={`v${x}`} className="absolute inset-y-0 w-px bg-line-subtle" style={{ left: `${x}%` }} />
      ))}
      {[33.3, 66.6].map((y) => (
        <span key={`h${y}`} className="absolute inset-x-0 h-px bg-line-subtle" style={{ top: `${y}%` }} />
      ))}
      <span className="absolute left-7 top-6 spine">№ {number}</span>
      <span className="absolute bottom-6 right-7 font-mono text-[clamp(96px,11vw,200px)] leading-[0.8] tracking-[-0.04em] text-ink/[0.07]">
        {number}
      </span>
      <span className="label absolute bottom-7 left-7">{kind === "series" ? "Series" : kind === "anime" ? "Anime" : "Film"}</span>
    </div>
  );
}
