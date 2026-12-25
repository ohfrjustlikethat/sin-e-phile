/**
 * Calls `changed` whenever the window's scale (`devicePixelRatio`) changes: a move to a monitor of another scale, or a
 * change of Windows' scale setting (Phase 21, E5). Windows keeps a per-monitor-aware window's logical size across such
 * a move, so the page's CSS size may stay the same and no resize is seen; only the scale says it. Returns the way to
 * stop listening.
 */
export function onScaleChange(changed: () => void): () => void {
  if (typeof window === "undefined" || typeof window.matchMedia !== "function") return () => {};
  let query: MediaQueryList | null = null;
  const fire = () => {
    changed();
    listen();
  };
  const listen = () => {
    query?.removeEventListener("change", fire);
    // A media query for exactly the current scale stops matching when the scale changes.
    query = window.matchMedia(`(resolution: ${window.devicePixelRatio}dppx)`);
    query.addEventListener("change", fire);
  };
  listen();
  return () => query?.removeEventListener("change", fire);
}
