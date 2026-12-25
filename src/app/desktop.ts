import { useEffect } from "react";
import { onEvent } from "@/lib/events";
import { commands } from "@/lib/ipc";
import type { Playing } from "@/lib/store";
import { sendPlayerIntent } from "@/features/player/intentBus";
import type { Intent } from "@/features/player/intents";

function inTauri(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

/**
 * Phase 21, 21.2: what is playing goes to Windows' media flyout (the backend adds the year, the series and the poster),
 * and a media key or flyout button comes back as the player's own intent, the path the keyboard takes.
 */
export function useDesktop(playing: Playing | null): void {
  const title = playing?.title ?? null;
  const id = playing?.mediaItemId ?? null;
  useEffect(() => {
    if (!inTauri() || title === null) return;
    void commands.nowPlaying(title, id);
  }, [title, id]);
  useEffect(() => {
    if (!inTauri()) return;
    return onEvent<Intent>("media-key", (intent) => void sendPlayerIntent(intent));
  }, []);
}
