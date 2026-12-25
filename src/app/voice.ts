import { useEffect, useState } from "react";
import { onEvent } from "@/lib/events";
import { commands } from "@/lib/ipc";

function inTauri(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

/** Whether Windows has a speech recogniser, so the TV keyboard shows its voice key (docs/specs/voice-search.md). */
export function useVoiceAvailable(): boolean {
  const [available, setAvailable] = useState(false);
  useEffect(() => {
    if (!inTauri()) return;
    let live = true;
    void commands.voiceStatus().then((r) => {
      if (live && r.status === "ok") setAvailable(r.data.available);
    });
    return () => {
      live = false;
    };
  }, []);
  return available;
}

/**
 * One listen on the default microphone: `heard` follows what is heard so far, and the cleaned phrase comes back (null
 * when nothing was heard or it was cancelled), or an Error saying why the microphone could not be used.
 */
export async function listen(heard: (soFar: string) => void): Promise<string | null | Error> {
  const off = onEvent<string>("voice-heard", heard);
  try {
    const r = await commands.voiceListen();
    return r.status === "ok" ? r.data : new Error(r.error);
  } finally {
    off();
  }
}

export function cancelListening(): void {
  void commands.voiceCancel();
}
