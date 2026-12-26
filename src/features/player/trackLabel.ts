import { languageName } from "@/lib/playbackChoice";

/** What a sound or subtitle track is called wherever one is chosen: its language, its own name, and its kind. */
export function trackLabel(t: {
  id: number;
  lang: string | null;
  title: string | null;
  forced?: boolean;
  sdh?: boolean;
}): string {
  const language = t.lang && t.lang !== "und" ? languageName(t.lang) : null;
  const title = t.title?.trim() || null;
  const says = (words: RegExp) => title !== null && words.test(title);
  // "English (SDH)" says the language already.
  const named = title && language && title.toLowerCase().includes(language.toLowerCase());
  const kind = [
    t.forced && !says(/forced|foreign/i) ? "Forced" : null,
    t.sdh && !says(/\b(sdh|cc)\b|hearing/i) ? "SDH" : null,
  ];
  return [named ? null : language, ...kind, title].filter(Boolean).join(" · ") || `Track ${t.id}`;
}
