import { useEffect, useRef, useState } from "react";
import { usePreview } from "./preview";
import { useQuery } from "@tanstack/react-query";
import { PosterCard, type PosterFilm, type PosterSize } from "@/design-system";
import { commands } from "@/lib/ipc";
import { grow } from "@/design-system/focus/transition";

/**
 * A title's card with its poster, when the person chose a source for posters (ADR-0048): their TMDB key, or the
 * keyless poster service switched on. The poster is asked for only once the card is near the screen, once per
 * session; until it arrives, and whenever there is none, the designed text card stands (ADR-0013).
 */

export const ARTWORK = ["artwork-settings"] as const;

/** Whether this profile has any source of posters. One query for every card. */
/** Hover previews for films on this PC (Phase 22, D96): on unless this profile switched them off. */
export function usePreviewsOn(): boolean {
  const s = useQuery({
    queryKey: ARTWORK,
    queryFn: async () => {
      const r = await commands.artworkSettings();
      return r.status === "ok" ? r.data : { posters: false, tmdb: false, previews: true };
    },
    staleTime: 60_000,
  });
  return s.data?.previews !== false;
}

export function useArtworkOn(): boolean {
  const s = useQuery({
    queryKey: ARTWORK,
    queryFn: async () => {
      const r = await commands.artworkSettings();
      return r.status === "ok" ? r.data : { posters: false, tmdb: false, previews: true };
    },
    staleTime: 60_000,
  });
  return s.data ? s.data.posters || s.data.tmdb : false;
}

/** One of a title's images from the person's chosen sources, or null: none chosen, or none found. The same key
 * and shape as a card's poster below, so a poster seen in a rail is not fetched again. */
export function useTitleImage(kind: "poster" | "backdrop", id: number, on: boolean) {
  return useQuery({
    queryKey: [kind, id],
    queryFn: async () => {
      const r = await (kind === "poster" ? commands.poster(id) : commands.backdrop(id));
      return r.status === "ok" ? r.data : null;
    },
    enabled: on,
    staleTime: Infinity,
  });
}

/** Whether a title's pictures are asked for: artwork chosen, or the title is on this PC (I24: its own pictures). */
export function useImagesOn(id: number): boolean {
  const on = useArtworkOn();
  const local = useLibraryIds().has(id);
  return on || local;
}

/** What is on this PC, films and shows: one query for every card's mark (Appendix F, I43), as search's chip reads. */
export function useLibraryIds(): Set<number> {
  const q = useQuery({
    queryKey: ["library-ids"],
    queryFn: async () => {
      const [films, shows] = await Promise.all([commands.libraryTitles(false), commands.libraryTitles(true)]);
      return new Set([films, shows].flatMap((r) => (r.status === "ok" ? r.data.map((c) => c.id) : [])));
    },
    staleTime: 60_000,
  });
  return q.data ?? NONE;
}
const NONE = new Set<number>();

/** The films the built-in source serves whole (Appendix F, I41): their tiles say "Free to stream" (I43). */
export function usePlayableIds(): Set<number> {
  const q = useQuery({
    queryKey: ["playable-ids"],
    queryFn: async () => {
      const r = await commands.playableIds();
      return new Set(r.status === "ok" ? (r.data ?? []) : []);
    },
    staleTime: 10 * 60_000,
  });
  return q.data ?? NONE;
}

/** True once `el` comes within a screen of the viewport (and stays true). */
function useNear(el: React.RefObject<HTMLElement | null>): boolean {
  const [near, setNear] = useState(false);
  useEffect(() => {
    if (near) return;
    const node = el.current;
    if (!node || typeof IntersectionObserver === "undefined") {
      setNear(true);
      return;
    }
    const seen = new IntersectionObserver(
      (entries) => {
        if (entries.some((e) => e.isIntersecting)) setNear(true);
      },
      { rootMargin: "100% 100%" },
    );
    seen.observe(node);
    return () => seen.disconnect();
  }, [el, near]);
  return near;
}

export function TitleCard({
  id,
  film,
  size,
  onOpen,
  buttonId,
}: {
  id: number;
  film: Omit<PosterFilm, "artwork">;
  size?: PosterSize;
  onOpen: () => void;
  buttonId?: string | undefined;
}) {
  const local = useLibraryIds().has(id);
  // Appendix F, I24: a library title's own pictures show whatever artwork was chosen; they ask no one anything.
  const on = useArtworkOn() || local;
  const free = usePlayableIds().has(id);
  const box = useRef<HTMLDivElement>(null);
  const near = useNear(box);
  const poster = useQuery({
    queryKey: ["poster", id],
    queryFn: async () => {
      const r = await commands.poster(id);
      return r.status === "ok" ? r.data : null;
    },
    enabled: on && near,
    staleTime: Infinity,
  });
  // Phase 22, D96: a film on this PC shows a few of its own frames after a rest on its card.
  const previews = usePreviewsOn();
  const preview = usePreview(id, local && previews, box);
  return (
    // `data-focus-key`: coming back to this page puts focus back on this card (src/lib/scrollMemory.ts).
    <div ref={box} data-focus-key={`title-${id}`}>
      <PosterCard
        size={size ?? "md"}
        film={{
          ...film,
          ...(on && poster.data ? { artwork: poster.data } : {}),
          ...(preview ? { artwork: preview } : {}),
          ...(local && !film.availability ? { availability: "local" as const } : {}),
          ...(free && !local && !film.availability ? { availability: "stream" as const } : {}),
        }}
        // A poster grows into its title's page (ADR-0044).
        onOpen={() => grow(box.current?.querySelector<HTMLElement>("[data-poster-card] button") ?? null, onOpen)}
        buttonId={buttonId}
      />
    </div>
  );
}
