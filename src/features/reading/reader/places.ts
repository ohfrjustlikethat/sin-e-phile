/**
 * Places in a book of words. A place is a number of characters from the start, white space between words counted as
 * one, as `sinephile_reading::clean` counts them; every element that holds words says at which it begins (`data-c`).
 */

/** A run of text after a word, or after a gap? The first white space of a run is a character; the rest are not. */
export interface Counted {
  chars: number;
  gap: boolean;
}

const isGap = (c: string) => c !== "\u00a0" && /\s/.test(c);

/** How many characters `text` is, up to `end`. */
export function counted(text: string, gap: boolean, end = text.length): Counted {
  let chars = 0;
  for (let i = 0; i < end; ) {
    const c = String.fromCodePoint(text.codePointAt(i) ?? 0);
    i += c.length;
    if (isGap(c)) {
      if (!gap) chars += 1;
      gap = true;
    } else {
      chars += 1;
      gap = false;
    }
  }
  return { chars, gap };
}

/** Where in `text` its `n`th character is; its end, when there are not as many. */
export function indexOf(text: string, gap: boolean, n: number): number {
  let chars = 0;
  for (let i = 0; i < text.length; ) {
    const c = String.fromCodePoint(text.codePointAt(i) ?? 0);
    const counts = !isGap(c) || !gap;
    if (counts) {
      if (chars >= n) return i;
      chars += 1;
    }
    gap = isGap(c);
    i += c.length;
  }
  return text.length;
}

/** The elements that say where they begin and hold no other that does, in the order they are read. */
export function blocks(root: ParentNode): HTMLElement[] {
  return Array.from(root.querySelectorAll<HTMLElement>("[data-c]")).filter((el) => !el.querySelector("[data-c]"));
}

export const startOf = (el: HTMLElement): number => Number(el.dataset["c"]) || 0;

function* texts(el: Node): Generator<Text> {
  const walk = document.createTreeWalker(el, NodeFilter.SHOW_TEXT);
  for (let node = walk.nextNode(); node; node = walk.nextNode()) yield node as Text;
}

/** The character of the part that begins at `offset` of `node`, inside `block`. */
export function charAt(block: HTMLElement, node: Text, offset: number): number {
  let at = startOf(block);
  let gap = true;
  for (const text of texts(block)) {
    const said = counted(text.data, gap, text === node ? offset : undefined);
    at += said.chars;
    gap = said.gap;
    if (text === node) break;
  }
  return at;
}

/** The last block that begins at or before a character. */
export function blockOf(all: readonly HTMLElement[], char: number): HTMLElement | undefined {
  let low = 0;
  let high = all.length - 1;
  while (low < high) {
    const middle = (low + high + 1) >> 1;
    if (startOf(all[middle]!) <= char) low = middle;
    else high = middle - 1;
  }
  return all[low];
}

/** The place in the page of a character: a range of the one letter, or the element itself (a picture, an empty line). */
export function rangeOf(all: readonly HTMLElement[], char: number): Range | HTMLElement | undefined {
  const block = blockOf(all, char);
  if (!block) return undefined;
  let left = char - startOf(block);
  let gap = true;
  let last: Text | undefined;
  for (const text of texts(block)) {
    const said = counted(text.data, gap);
    if (left < said.chars) {
      const at = indexOf(text.data, gap, left);
      const range = document.createRange();
      range.setStart(text, at);
      range.setEnd(text, Math.min(text.length, at + 1));
      return range;
    }
    left -= said.chars;
    gap = said.gap;
    if (text.data.trim()) last = text;
  }
  if (!last) return block;
  const range = document.createRange();
  range.setStart(last, Math.max(0, last.data.trimEnd().length - 1));
  range.setEnd(last, last.data.trimEnd().length);
  return range;
}

/**
 * The first character that is not before a page. `before` says of a place whether it is; places come in order, so it
 * is asked of few.
 */
export function firstOn(
  all: readonly HTMLElement[],
  before: (at: Range | HTMLElement, whole: boolean) => boolean,
): number | null {
  let low = 0;
  let high = all.length;
  while (low < high) {
    const middle = (low + high) >> 1;
    // The whole block is before the page: its last line is.
    if (before(all[middle]!, true)) low = middle + 1;
    else high = middle;
  }
  const block = all[low];
  if (!block) return null;
  const range = document.createRange();
  for (const text of texts(block)) {
    if (!text.data.trim()) continue;
    range.setStart(text, text.data.trimEnd().length - 1);
    range.setEnd(text, text.data.trimEnd().length);
    if (before(range, false)) continue;
    let from = 0;
    let to = text.data.trimEnd().length - 1;
    while (from < to) {
      const middle = (from + to) >> 1;
      range.setStart(text, middle);
      range.setEnd(text, middle + 1);
      if (before(range, false)) from = middle + 1;
      else to = middle;
    }
    return charAt(block, text, from);
  }
  return startOf(block);
}

/** The languages written from the right: their pages turn that way too. */
export const fromTheRight = (language: string | null): boolean => /^(ar|he|iw|fa|ur|yi|ps|dv|ug|sd)\b/i.test(language ?? "");
