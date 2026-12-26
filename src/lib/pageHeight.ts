import { useLayoutEffect, useState, type RefObject } from "react";

/**
 * The height of the scroll area a page is in, in the page's own pixels: what `100%` cannot say (the page's wrapper is as
 * tall as what it holds) and `vh` says wrongly (TV mode zooms the app, not the window). 0 until it is known.
 */
export function usePageHeight(el: RefObject<HTMLElement | null>): number {
  const [height, setHeight] = useState(0);
  useLayoutEffect(() => {
    const page = el.current?.closest("main");
    if (!page) return;
    const read = () => setHeight(page.clientHeight);
    read();
    const ro = new ResizeObserver(read);
    ro.observe(page);
    return () => ro.disconnect();
  }, [el]);
  return height;
}
