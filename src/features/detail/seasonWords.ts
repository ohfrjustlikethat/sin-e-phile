import type { SeasonFetchView } from "@/lib/ipc";

const episodes = (n: number) => (n === 1 ? "1 episode" : `${n} episodes`);

/** "E4", "E4 and E5", "E4, E5 and 3 more". */
function listed(numbers: number[]): string {
  const said = numbers.slice(0, 3).map((n) => `E${n}`);
  const rest = numbers.length - said.length;
  if (rest > 0) said.push(`${rest} more`);
  return said.length < 2 ? (said[0] ?? "") : `${said.slice(0, -1).join(", ")} and ${said.at(-1)}`;
}

/** What Download season would do, on the button itself (Appendix F, I13): the rest of a season half seen, or all of it. */
export function downloadWords(toFetch: number, seen: number, total: number): string {
  if (seen > 0 && seen < total) return `Download the ${toFetch === 1 ? "one" : toFetch} you have not seen`;
  return `Download this season · ${episodes(toFetch)}`;
}

/** How it stands, while its episodes are found and after. */
export function fetchWords(f: SeasonFetchView): string {
  if (f.running) return `Finding episode ${Math.min(f.done + 1, f.asked)} of ${f.asked}…`;
  if (f.error) return `It stopped: ${f.error}`;
  const added = f.added > 0 ? `${episodes(f.added)} in Downloads.` : null;
  if (f.full) return [added, "There is no room for the rest."].filter(Boolean).join(" ");
  const none = f.missing.length > 0 ? `None of your sources has ${listed(f.missing)}.` : null;
  if (added === null && f.missing.length === f.asked && f.asked > 1) return "None of your sources has this season.";
  return [added, none].filter(Boolean).join(" ") || "All of it is in Downloads already.";
}
