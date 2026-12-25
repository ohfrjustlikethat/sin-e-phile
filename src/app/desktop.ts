import { useEffect } from "react";
import { onEvent } from "@/lib/events";
import { commands } from "@/lib/ipc";
import type { Playing } from "@/lib/store";
import { sendPlayerIntent } from "@/features/player/intentBus";
import { setPadMode } from "@/lib/gamepad";
import { useControllerSettings } from "@/lib/controllerSettings";
import { setWindowFullscreen } from "@/lib/fullscreen";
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

/**
 * Appendix F, I63: start in TV mode when asked (`--tv`) or when a controller is connected at launch (the backend asks
 * XInput: the page itself sees a pad only after a button is pressed). TV mode as the first pad press would make it:
 * the ten-foot focus, and full screen if the controller settings say so.
 */
export function useTvStart(): void {
  useEffect(() => {
    if (!inTauri()) return;
    void commands.startInTv().then((tv) => {
      if (!tv) return;
      setPadMode(true);
      if (useControllerSettings.getState().fullscreenOnPickup) void setWindowFullscreen(true);
    });
  }, []);
}
