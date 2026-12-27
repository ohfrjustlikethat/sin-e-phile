import { useState } from "react";
import { Badge } from "@/design-system/primitives/Badge";

/**
 * PosterCard — the most-repeated object in the app.
 *
 * TWO STATES, and the second is not a fallback.
 *
 * ADR-0013 made TMDB optional, so a large fraction of a real library will have no
 * artwork at all. §9.4 therefore requires the artwork-free state to be *designed*
 * — "genuinely beautiful rather than a fallback", in the author's words. It is a
 * typographic title card: spine number, the title set in the editorial serif,
 * director and year in wide-tracked caps. For a film app that is arguably the
 * better card, because it selects on knowledge rather than on poster recognition.
 *
 * Card sizes are deliberately NOT uniform (§9.0): `size` exists so a rail can
 * lead with a larger card. A rail of identical tiles is the generated look the
 * brief bans.
 */

export interface PosterFilm {
  id: string;
  title: string;
  year: number;
  director: string;
  /** Catalogue number. The Criterion-ish quirk that ADR-0024 keeps. */
  spine?: number;
  /** Absent for most of a real library — see above. */
  artwork?: string;
  /** 0-1, drawn as a hairline across the bottom of the artwork. */
  progress?: number;
  availability?: "local" | "stream" | "download";
  /** A line under the card in both states: a search result's kind, when it is not a film (round 9). */
  tag?: string | undefined;
  /** A quieter line beside it: why a search result matched, when the card does not show it. */
  note?: string | undefined;
  /** What kind of title: a typographic card takes its kind's flat tone (Appendix F, I76; ADR-0058). */
  kind?: "film" | "series" | "anime" | "work" | undefined;
  /** What a work to read is (Phase 26): "Manga", "Light novel". Said on the card, as a series' kind is. */
  form?: string | undefined;
}

/** Each kind's tone for a typographic card (I76): flat, close in value, told apart by hue. */
const TONE: Record<NonNullable<PosterFilm["kind"]>, string> = {
  film: "var(--tone-film)",
  series: "var(--tone-series)",
  anime: "var(--tone-anime)",
  work: "var(--tone-page)",
};

/** `fill` takes its cell's width: the search grid (round 9), where the columns set the size. */
export type PosterSize = "sm" | "md" | "lead" | "fill";

const AVAILABILITY: Record<
  NonNullable<PosterFilm["availability"]>,
  { label: string; tone: "success" | "info" | "neutral" }
> = {
  local: { label: "On this PC", tone: "success" },
  // Appendix F, I43: what the built-in source serves whole, free.
  stream: { label: "Free to stream", tone: "info" },
  download: { label: "Download", tone: "neutral" },
};

/**
 * "Michael Mann · 1995", leaving out what the catalogue does not know. A line breaks between two facts and not inside
 * one, unless it is longer than a line by itself; and the dot is only ever between two on one line, never at its start or end:
 * each carries the one before it, and what hangs over the left edge is cut off.
 */
function Facts({ of }: { of: (string | number | null | undefined)[] }) {
  return (
    <span className="block overflow-hidden">
      <span className="-ml-[1.2em] flex flex-wrap">
        {of.filter(Boolean).map((fact, i) => (
          <span key={i} className="relative max-w-full pl-[1.2em] before:absolute before:left-[0.45em] before:content-['·']">
            {fact}
          </span>
        ))}
      </span>
    </span>
  );
}

export function PosterCard({
  film,
  size = "md",
  onOpen,
  buttonId,
}: {
  film: PosterFilm;
  size?: PosterSize;
  onOpen?: (id: string) => void;
  /** An id for the card's button, for a page that names it as a D-pad target (`data-pad-down`). */
  buttonId?: string | undefined;
}) {
  const [hovered, setHovered] = useState(false);
  const width = { lead: "w-[236px]", sm: "w-[152px]", md: "w-[176px]", fill: "w-full" }[size];
  const avail = film.availability ? AVAILABILITY[film.availability] : null;

  return (
    <article data-poster-card className={["shrink-0", width].join(" ")}>
      <button
        type="button"
        id={buttonId}
        data-focus-tile
        onClick={() => onOpen?.(film.id)}
        onMouseEnter={() => setHovered(true)}
        onMouseLeave={() => setHovered(false)}
        onFocus={() => setHovered(true)}
        onBlur={() => setHovered(false)}
        aria-label={[film.title, film.director || null, film.year || null, film.form || null, film.tag || null, film.note || null]
          .filter(Boolean)
          .join(", ")}
        className={[
          "relative block w-full overflow-hidden rounded-sm border text-left",
          // A book is taller than the poster's frame, and its title is often at the very top.
          film.kind === "work" ? "aspect-[2/3]" : "aspect-[3/4]",
          "bg-surface transition-colors",
          "duration-[var(--dur-standard)] ease-[var(--ease-standard)]",
          // Depth from the border and the surface value, never a shadow (§9.0).
          hovered ? "border-line-strong" : "border-line-subtle",
        ].join(" ")}
      >
        {film.artwork ? (
          <img
            src={film.artwork}
            alt=""
            loading="lazy"
            data-motion="scale"
            className={[
              "h-full w-full object-cover transition-transform",
              "duration-[220ms] ease-[var(--ease-standard)]",
              hovered ? "scale-[1.045]" : "scale-100",
            ].join(" ")}
          />
        ) : (
          <TypographicCard film={film} size={size} />
        )}

        {/* Legibility scrim. The spine number sits on an arbitrary frame, and a
            film still is frequently bright exactly where the number goes — the
            Potemkin and Night of the Living Dead frames both washed it out. §9.0
            bans shadows used for DEPTH; a scrim for legibility is what the hero
            already does, and it is the same fix. Artwork only: the typographic
            card controls its own background. */}
        {film.artwork && film.spine !== undefined && (
          <span
            aria-hidden
            // design-lint: gradient a legibility scrim over artwork, which §9.0 allows (not decoration)
            className="pointer-events-none absolute inset-x-0 top-0 h-14 bg-gradient-to-b from-void/70 to-transparent"
          />
        )}

        {film.spine !== undefined && film.artwork && (
          <span className="absolute left-2.5 top-2 font-mono text-[9.5px] tracking-[0.1em] text-ink/85">
            № {String(film.spine).padStart(3, "0")}
          </span>
        )}

        {film.progress !== undefined && film.progress > 0 && (
          <span className="absolute inset-x-0 bottom-0 h-[3px] bg-line">
            <span
              className="block h-full bg-oxblood-bright"
              style={{ width: `${Math.min(1, film.progress) * 100}%` }}
            />
          </span>
        )}
      </button>

      {/* The caption repeats nothing. An artwork-free card already sets the title
          and credits INSIDE the frame, so printing them again underneath said the
          same thing twice — visible immediately once the gallery was rendered with
          and without artwork side by side. Only the availability badge is common
          to both states. */}
      <div className="mt-2.5">
        {film.artwork && (
          <>
            <h3 className="font-serif text-[17px] leading-[1.12] text-ink">{film.title}</h3>
            <div className="mt-1 text-[10px] uppercase tracking-[0.08em] text-ink-faint">
              <Facts of={[film.director, film.year, film.form]} />
            </div>
          </>
        )}
        {(film.tag || film.note) && (
          <p className={`text-[10px] uppercase tracking-[0.08em] ${film.artwork ? "mt-1" : ""}`}>
            {film.tag && <span className="text-oxblood-text">{film.tag}</span>}
            {film.tag && film.note && <span className="text-ink-faint"> · </span>}
            {film.note && <span className="text-ink-faint">{film.note}</span>}
          </p>
        )}
        {avail && (
          <div className={film.artwork ? "mt-2" : ""}>
            <Badge tone={avail.tone}>{avail.label}</Badge>
          </div>
        )}
      </div>
    </article>
  );
}

/**
 * The artwork-free card (ADR-0013).
 *
 * Composed rather than filled: the spine number sits top, the title takes the
 * space it needs in the editorial serif, credits sit bottom. The oxblood rule on
 * the left is the only accent, and it is what makes the card read as *catalogued*
 * rather than as *missing something*.
 */
export function TypographicCard({
  film, size,
}: {
  film: PosterFilm;
  size: PosterSize;
}) {
  const titleSize =
    size === "lead" ? "text-[34px]" : size === "sm" || size === "fill" ? "text-[21px]" : "text-[26px]";
  return (
    <div
      data-kind={film.kind}
      className="relative flex h-full flex-col justify-between border-l-2 border-oxblood bg-surface p-4"
      style={film.kind ? { backgroundColor: TONE[film.kind] } : undefined}
    >
      <span className="spine">
        {/* Every card is a catalogue title: without a place to number, the line is left blank, never "Uncatalogued". */}
        {film.spine !== undefined ? `№ ${String(film.spine).padStart(3, "0")}` : "\u00a0"}
      </span>
      {/* The kind in words too, never the tone alone (WCAG 1.4.1): a film needs no mark. */}
      {film.kind && film.kind !== "film" && (
        // "Light novel" takes two lines: on one it runs into the number.
        <span className="absolute right-3.5 top-4 w-min text-right font-mono text-[9.5px] uppercase tracking-[0.08em] text-ink-faint">
          {film.form ?? film.kind}
        </span>
      )}
      <span
        className={[
          "font-serif leading-[1.02] tracking-[-0.02em] text-ink",
          titleSize,
        ].join(" ")}
      >
        {film.title}
      </span>
      <span className="label">
        <Facts of={[film.director, film.year]} />
      </span>
    </div>
  );
}
