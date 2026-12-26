import type { ReaderType } from "@/lib/ipc";
import type { Size } from "./spreads";

/** How somebody has their books set, every part of it said (`ReaderType` in commands/reading.rs). */
export type Type = Required<ReaderType>;

/** How a book of words is set on the screen there is. */
export interface Setting {
  /** Side by side; none when it is scrolled. */
  columns: 1 | 2;
  scrolled: boolean;
  /** Pixels: the letters, a line, a column, what is between two, and what is above and below. */
  size: number;
  line: number;
  column: number;
  gap: number;
  height: number;
  above: number;
}

export type Face = "serif" | "old" | "sans" | "readable";

/**
 * The faces there are on every Windows this runs on: made for reading on a screen, one for each taste, and no file to
 * ship. `letter` is how wide a letter is on average, spaces included, as a share of its size.
 */
export const FACES: Record<Face, { name: string; family: string; letter: number }> = {
  serif: { name: "Sitka", family: '"Sitka Text", "Sitka", Cambria, Georgia, serif', letter: 0.47 },
  old: { name: "Palatino", family: '"Palatino Linotype", "Book Antiqua", Georgia, serif', letter: 0.45 },
  sans: { name: "Segoe", family: '"Segoe UI Variable Text", "Segoe UI", system-ui, sans-serif', letter: 0.46 },
  readable: { name: "Verdana", family: 'Verdana, "Segoe UI", sans-serif', letter: 0.54 },
};

export const faceOf = (type: Pick<Type, "face">): Face =>
  type.face === "old" || type.face === "sans" || type.face === "readable" ? type.face : "serif";

export type Paper = "night" | "dark" | "sepia" | "paper";
export const PAPERS: [Paper, string][] = [
  ["dark", "Dark"],
  ["night", "Night"],
  ["sepia", "Sepia"],
  ["paper", "Paper"],
];
export const paperOf = (type: Pick<Type, "paper">): Paper => PAPERS.find(([p]) => p === type.paper)?.[0] ?? "dark";

export const SIZES = { least: 13, most: 44 };
export const MEASURES = { least: 40, most: 90, step: 5 };
export const LEADINGS = { least: 12, most: 22 };

/** Two columns narrower than this share of the line that was chosen are not worth having. */
const NARROW = 0.8;

export function setting(type: Type, view: Size, scale = 1): Setting {
  const size = Math.round(type.size * scale);
  const line = Math.round((size * type.leading) / 10);
  const side = Math.max(28, Math.min(96, view.width * 0.05));
  const gap = Math.round(Math.max(56, size * 3.4));
  const room = Math.max(120, view.width - side * 2);
  const wanted = type.measure * size * FACES[faceOf(type)].letter;
  const half = (room - gap) / 2;
  const scrolled = type.pages === "scroll";
  const two = !scrolled && (type.pages === "two" ? half > size * 12 : type.pages === "auto" && half >= wanted * NARROW);
  const above = Math.round(Math.max(44, Math.min(92, view.height * 0.085)));
  // Whole lines, so that the last of each column stands at one height on every page.
  const height = Math.max(1, Math.floor((view.height - above - Math.max(64, above)) / line)) * line;
  return {
    columns: two ? 2 : 1,
    scrolled,
    size,
    line,
    column: Math.floor(Math.min(wanted, two ? half : room)),
    gap,
    height,
    above,
  };
}
