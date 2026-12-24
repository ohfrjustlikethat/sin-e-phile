import { flushSync } from "react-dom";

/**
 * Shared-element motion (ADR-0044): a poster grows into its title's page. The View Transitions API takes a picture of
 * the card, the page changes, and the browser moves the card's picture into the place of the page's poster, which
 * carries the same `view-transition-name`; everything else cross-fades. Here, in `src/design-system/focus/`, because
 * it is the one place §9.0 allows transforms (ADR-0042).
 *
 * Without the API, under reduced motion, or with no card to grow from, the page simply changes.
 */

/** The name a poster and the page's poster share for the length of one transition. */
export const POSTER = "title-poster";

type WithTransitions = Document & {
  startViewTransition?: (update: () => void) => { finished: Promise<void> };
};

export function grow(from: HTMLElement | null, update: () => void): void {
  const doc = document as WithTransitions;
  const reduce = window.matchMedia?.("(prefers-reduced-motion: reduce)").matches ?? false;
  if (!from || !doc.startViewTransition || reduce) {
    update();
    return;
  }
  from.style.viewTransitionName = POSTER;
  doc.startViewTransition(() => {
    // The card gives up the name as the page takes it: two elements may not hold one name at once.
    from.style.viewTransitionName = "";
    flushSync(update);
  });
}
