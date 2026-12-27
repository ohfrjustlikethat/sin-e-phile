import { create } from "zustand";
import type { RoomFilm, RoomPerson, RoomView } from "@/lib/ipc";

/**
 * The room this PC is in (Phase 27, ADR-0071), as the backend last told it. One that is over is kept only until the
 * next, to say why.
 */
interface Store {
  room: RoomView | null;
  /** The panel, open over a page. In the player it is one of the player's own. */
  shown: boolean;
  /** Panels open now: what is said is read there, not also told of. */
  reading: number;
  show: () => void;
  hide: () => void;
}

export const useRoom = create<Store>()((set) => ({
  room: null,
  shown: false,
  reading: 0,
  show: () => set({ shown: true }),
  hide: () => set({ shown: false }),
}));

/** The room, while there is one. */
export function useRoomNow(): RoomView | null {
  const room = useRoom((s) => s.room);
  return room && room.phase !== "over" ? room : null;
}

/** Whoever opened a room is the first in it. */
const HOST = 0;

export const host = (room: RoomView): RoomPerson | undefined => room.people.find((p) => p.id === HOST);
export const others = (room: RoomView): RoomPerson[] => room.people.filter((p) => p.id !== room.me);
export const hostName = (room: RoomView): string => host(room)?.name ?? "Your friend";

/** "Metropolis (1927)", or "Dark, season 1 episode 3". */
export function named(film: RoomFilm): string {
  if (film.season !== null && film.episode !== null) return `${film.title}, season ${film.season} episode ${film.episode}`;
  return film.year === null ? film.title : `${film.title} (${film.year})`;
}

const sameFilm = (a: RoomFilm | null, b: RoomFilm | null) =>
  a === b || (a !== null && b !== null && a.title === b.title && a.season === b.season && a.episode === b.episode && a.year === b.year);

/** "Alex", "Alex and Sam", "Alex, Sam and Kim". */
export function list(names: string[]): string {
  return names.length < 2 ? (names[0] ?? "") : `${names.slice(0, -1).join(", ")} and ${names.at(-1)}`;
}

/** What somebody not looking at the panel should hear of, between one word of the room and the next. */
export function news(was: RoomView | null, now: RoomView): string[] {
  if (was === null || was.phase === "over") return [];
  if (now.phase === "over") return now.why ? [now.why] : [];
  const out: string[] = [];
  if (now.phase === "lost" && was.phase !== "lost") out.push(`The line to ${hostName(was)} broke. Trying again…`);
  if (now.phase !== "in") return out;
  if (was.phase === "lost") out.push(`Back with ${hostName(now)}.`);
  if (was.phase === "calling") out.push(`You are in ${hostName(now)}'s room.`);
  // Those who were already in it are not news to somebody who has just come.
  else if (was.phase === "in") {
    const before = new Set(others(was).map((p) => p.id));
    const after = new Set(others(now).map((p) => p.id));
    for (const p of others(now)) if (!before.has(p.id)) out.push(`${p.name} is here.`);
    for (const p of others(was)) if (!after.has(p.id)) out.push(`${p.name} left.`);
  }
  // The film is told before those who are there, so to somebody just come it is news either way.
  const known = was.phase === "calling" ? null : was.film;
  if (!now.leading && now.film && !sameFilm(known, now.film)) out.push(`${hostName(now)} is watching ${named(now.film)}.`);
  for (const l of newLines(was, now)) if (!l.mine) out.push(`${l.name}: ${l.text}`);
  return out;
}

/** The lines said since. Only so many are kept, so past that the oldest go as the newest come. */
function newLines(was: RoomView, now: RoomView) {
  const key = (l: RoomView["said"][number] | undefined) => (l ? `${l.name} ${l.text}` : "");
  let from = was.said.length;
  if (from > 0 && now.said.length <= from) {
    // Where the last line of before is now.
    from = now.said.length;
    while (from > 0 && key(now.said[from - 1]) !== key(was.said.at(-1))) from -= 1;
  }
  return now.said.slice(from);
}

/** Two copies this far apart in length are not the same cut, and the same moment is not at the same time in them. */
const SAME_CUT_S = 5;
export function otherCut(theirs: number | null | undefined, mine: number | null | undefined): string | null {
  if (!theirs || !mine || Math.abs(theirs - mine) <= SAME_CUT_S) return null;
  const apart = Math.abs(theirs - mine);
  const by = apart < 90 ? `${Math.round(apart)} seconds` : `${Math.round(apart / 60)} minutes`;
  return `Your copy is ${by} ${mine > theirs ? "longer" : "shorter"}: another cut of it, so you may be shown different moments.`;
}

/** The speed to say. In a room a small difference is walked off by a few hundredths, which is nobody's choice. */
export function chosenSpeed(speed: number, following: boolean): number {
  return following ? Math.round(speed * 4) / 4 : speed;
}
