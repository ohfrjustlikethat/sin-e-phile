import { useEffect } from "react";
import { onEvent } from "@/lib/events";
import { toast } from "@/lib/toast";

/**
 * Completion notices (SPEC.md Phase 13): "Sunrise has downloaded" wherever the viewer
 * is, from the backend's `download-finished` and `download-failed`. Toasts, not a modal
 * (§4): they say it and go.
 */
export function DownloadNotices() {
  useEffect(() => {
    const off = [
      onEvent<string>("download-finished", (title) => toast(`${title} has downloaded, and is in your library.`)),
      onEvent<string>("download-failed", (title) => toast(`${title} stopped downloading. Downloads says why.`, "danger")),
      // Appendix F, I48: the storage rule says what it deleted.
      onEvent<string>("download-cleared", (title) =>
        toast(`${title} was watched, and deleted to stay within the space set aside.`, "neutral"),
      ),
    ];
    return () => off.forEach((f) => f());
  }, []);
  return null;
}
