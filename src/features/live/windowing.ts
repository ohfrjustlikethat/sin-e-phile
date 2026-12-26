import { useEffect, useState, type RefObject } from "react";

/**
 * Which rows of a long list are on the screen (Phase 25, E1: five thousand channels). The rows are all one height, so
 * it is arithmetic; what scrolls is the page, not the list, so the filters scroll with it as they do on every other
 * index. Over the picture there is no page, and the list's own box scrolls (`data-scroller`).
 */
export function useRows(list: RefObject<HTMLElement | null>, count: number, height: number, over = 8) {
  const [range, setRange] = useState({ from: 0, to: 30 });
  useEffect(() => {
    const el = list.current;
    const page = el?.closest<HTMLElement>("[data-scroller], main");
    if (!el || !page) return;
    let queued = 0;
    const look = () => {
      queued = 0;
      // How far down the page the list begins, in the page's own pixels whatever its zoom.
      const scale = el.offsetWidth > 0 ? el.getBoundingClientRect().width / el.offsetWidth : 1;
      const above = (page.getBoundingClientRect().top - el.getBoundingClientRect().top) / (scale || 1);
      const from = Math.max(0, Math.floor(above / height) - over);
      const to = Math.min(count, Math.ceil((above + page.clientHeight) / height) + over);
      setRange((was) => (was.from === from && was.to === to ? was : { from, to: Math.max(from, to) }));
    };
    const soon = () => {
      if (!queued) queued = requestAnimationFrame(look);
    };
    look();
    page.addEventListener("scroll", soon, { passive: true });
    const ro = new ResizeObserver(soon);
    ro.observe(page);
    ro.observe(el);
    return () => {
      page.removeEventListener("scroll", soon);
      ro.disconnect();
      cancelAnimationFrame(queued);
    };
  }, [list, count, height, over]);
  return range;
}
