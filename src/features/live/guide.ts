import type { ProgrammeView } from "@/lib/ipc";

/**
 * Where things are in the guide (Phase 25, E2): hours across, channels down. Plain arithmetic, so that ten days of five
 * thousand channels are never in the page at once, and so that the D-pad can walk it: a programme is minutes wide and
 * the one below it starts at another time, so "down" means "what is on there at the time I am looking at".
 */

/** Pixels a minute, a channel's height, and the width of the channels' own column. */
export const MINUTE = 4;
export const ROW = 60;
export const NAMES = 236;
/** What is asked for at once: six hours of twenty channels. */
export const HOURS = 6 * 3600;
export const CHANNELS = 20;
const HALF = 1800;

export const xOf = (at: number, from: number) => ((at - from) / 60) * MINUTE;
export const atX = (x: number, from: number) => from + (x / MINUTE) * 60;
/** The half hour a moment is in. */
export const halfHour = (at: number) => Math.floor(at / HALF) * HALF;

/** The half hours between two moments, for the ruler. */
export function ticks(from: number, until: number): number[] {
  const out: number[] = [];
  for (let t = halfHour(from); t < until; t += HALF) out.push(t);
  return out;
}

/** The stretches of `size` that two moments touch, counted from 1970, so that the same one is always asked for. */
export function stretches(from: number, until: number, size: number): number[] {
  const out: number[] = [];
  for (let i = Math.floor(from / size); i * size < until; i++) out.push(i);
  return out;
}

/** A programme asked for in two stretches comes twice. In order, once each. */
export function joined(parts: (ProgrammeView[] | undefined)[]): ProgrammeView[] {
  const seen = new Map<number, ProgrammeView>();
  for (const p of parts.flatMap((p) => p ?? [])) seen.set(p.start, p);
  return [...seen.values()].sort((a, b) => a.start - b.start);
}

/** What is on at a moment; between two programmes, the one that comes next, or else the last. */
export function onAt(programmes: ProgrammeView[], at: number): ProgrammeView | null {
  return programmes.find((p) => p.stop > at) ?? programmes.at(-1) ?? null;
}

/** The programme before or after the one that starts at `start`. */
export function beside(programmes: ProgrammeView[], start: number, next: boolean): ProgrammeView | null {
  const i = programmes.findIndex((p) => p.start === start);
  return i < 0 ? null : (programmes[i + (next ? 1 : -1)] ?? null);
}

/** How far to scroll so that a stretch from `a` to `b` shows in a window of `size` that starts at `at`. */
export function reveal(at: number, size: number, a: number, b: number): number {
  // Longer than the window: its start.
  if (b - a > size || a < at) return a;
  return b > at + size ? b - size : at;
}

/** The part of a programme that is over, from 0 to 1. */
export function done(p: { start: number; stop: number }, now: number): number {
  return p.stop > p.start ? Math.min(1, Math.max(0, (now - p.start) / (p.stop - p.start))) : 0;
}
