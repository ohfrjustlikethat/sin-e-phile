import { useEffect, useState } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { commands } from "@/lib/ipc";
import { ARTWORK } from "@/features/home/TitleCard";
import { TmdbSection } from "@/features/settings/TmdbSection";

/**
 * The first run's one Artwork choice (Appendix F, I86, after Phase 19's mockups): set in type, posters without a key,
 * or posters with the profile's own TMDB key (which adds cast photos and what is on this week). One question in
 * place of a switch and a key field side by side. Settings keeps the two apart, for changing one later.
 */
type Choice = "type" | "posters" | "tmdb";

const CHOICES: { id: Choice; title: string; says: string }[] = [
  {
    id: "type",
    title: "Set in type",
    says: "Every title as a designed card of its name, year and maker. Nothing is asked of anyone.",
  },
  {
    id: "posters",
    title: "Posters",
    says:
      "Each poster is asked of Stremio's poster images by the title's IMDb id as it comes into view: that service " +
      "sees which titles you look at, and nothing else.",
  },
  {
    id: "tmdb",
    title: "Posters, cast photos and what's on, with a TMDB key",
    says:
      "Your own free key (about a minute to get): posters and backdrops first from TMDB, cast photos, and what is in " +
      "cinemas and on the air this week, so New releases is really new.",
  },
];

export function ArtworkChoice() {
  const client = useQueryClient();
  const artwork = useQuery({
    queryKey: ARTWORK,
    queryFn: async () => {
      const r = await commands.artworkSettings();
      if (r.status === "error") throw new Error(r.error);
      return r.data;
    },
  });
  const [choice, setChoice] = useState<Choice | null>(null);
  // What is set already, once known: a key means the third, posters alone the second.
  useEffect(() => {
    if (choice === null && artwork.data) setChoice(artwork.data.tmdb ? "tmdb" : artwork.data.posters ? "posters" : "type");
  }, [artwork.data, choice]);
  const posters = useMutation({
    mutationFn: async (on: boolean) => {
      const r = await commands.setShowPosters(on);
      if (r.status === "error") throw new Error(r.error);
    },
    onSuccess: () => {
      void client.invalidateQueries({ queryKey: ARTWORK });
      void client.invalidateQueries({ queryKey: ["poster"] });
    },
  });
  const choose = (c: Choice) => {
    setChoice(c);
    // With a key, the keyless posters stay on behind TMDB's, for titles TMDB has no poster of (ADR-0048).
    const on = c !== "type";
    if (artwork.data && artwork.data.posters !== on) posters.mutate(on);
  };
  return (
    <div className="flex flex-col gap-6">
      <div role="radiogroup" aria-label="Artwork" className="flex flex-col border-t border-line-strong">
        {CHOICES.map((c) => (
          <button
            key={c.id}
            type="button"
            role="radio"
            aria-checked={choice === c.id}
            disabled={!artwork.data}
            onClick={() => choose(c.id)}
            className={[
              "flex gap-4 border-b border-line-subtle py-4 pl-4 text-left transition-colors",
              choice === c.id ? "border-l-[3px] border-l-oxblood-bright" : "border-l-[3px] border-l-transparent",
            ].join(" ")}
          >
            <span className="min-w-0">
              <span className={`block text-[16px] ${choice === c.id ? "text-ink" : "text-ink-muted"}`}>{c.title}</span>
              <span className="mt-1 block max-w-[64ch] text-[13px] leading-relaxed text-ink-faint">{c.says}</span>
            </span>
          </button>
        ))}
      </div>
      {choice === "tmdb" && <TmdbSection />}
    </div>
  );
}
