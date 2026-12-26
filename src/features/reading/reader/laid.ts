import { shape, type Size } from "./spreads";

/** A strip of pages one under another: where each lies, and which are near what is seen. */
export interface Strip {
  tops: number[];
  heights: number[];
  height: number;
}

export function laid(sizes: readonly Size[], width: number, gap: number): Strip {
  const tops: number[] = [];
  const heights: number[] = [];
  let y = 0;
  for (const size of sizes) {
    // Whole pixels, or a hairline of black shows between two halves of one drawing.
    const height = Math.round(width / shape(size));
    tops.push(y);
    heights.push(height);
    y += height + gap;
  }
  return { tops, heights, height: Math.max(0, y - gap) };
}

/** The page at a height, and how far down it that is, 0 to 1. */
export function pageAt(strip: Strip, y: number): { page: number; share: number } {
  let low = 0;
  let high = strip.tops.length - 1;
  if (high < 0) return { page: 0, share: 0 };
  while (low < high) {
    const middle = (low + high + 1) >> 1;
    if ((strip.tops[middle] ?? 0) <= y) low = middle;
    else high = middle - 1;
  }
  const share = (y - (strip.tops[low] ?? 0)) / Math.max(1, strip.heights[low] ?? 1);
  return { page: low, share: Math.min(1, Math.max(0, share)) };
}

/** The first and the last page touching a stretch of the strip. */
export function between(strip: Strip, from: number, to: number): [first: number, last: number] {
  return [pageAt(strip, from).page, pageAt(strip, to).page];
}

/** Where a place in the strip is, whatever width it is drawn at. */
export function heightOf(strip: Strip, at: { page: number; share: number }): number {
  return (strip.tops[at.page] ?? 0) + (strip.heights[at.page] ?? 0) * at.share;
}
