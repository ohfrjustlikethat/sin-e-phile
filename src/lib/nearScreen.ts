import { useEffect, useState, type RefObject } from "react";

/**
 * True once `el` is within a screen of the viewport (and stays true). A rail's cards mount then, not before: a Home of
 * twenty rails mounted every visible card of every rail at once, 874 ms before the first screen was painted at Tier 0's
 * pace (`tools/uiaudit/home.mjs`, E1). The rail is laid out at its height from the start, so nothing moves.
 */
export function useNearScreen(el: RefObject<HTMLElement | null>): boolean {
  const [near, setNear] = useState(false);
  useEffect(() => {
    if (near) return;
    const node = el.current;
    if (!node || typeof IntersectionObserver === "undefined") {
      setNear(true);
      return;
    }
    // Against the page's own scroller, not the window: a margin extends only the root, and the scroller clips what is
    // below it, so against the window a rail just off the screen never came near (the pad could not move down to it).
    const root = node.closest("main");
    const seen = new IntersectionObserver(
      (entries) => {
        if (entries.some((e) => e.isIntersecting)) setNear(true);
      },
      { root, rootMargin: "100% 0px" },
    );
    seen.observe(node);
    return () => seen.disconnect();
  }, [el, near]);
  return near;
}
