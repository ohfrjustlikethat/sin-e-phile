import { useEffect, useState } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Button } from "@/design-system";
import { onEvent } from "@/lib/events";
import { commands, type VoiceModelProgress } from "@/lib/ipc";
import { toast } from "@/lib/toast";

async function ok<T>(p: Promise<{ status: "ok"; data: T } | { status: "error"; error: string }>) {
  const r = await p;
  if (r.status === "error") throw new Error(r.error);
  return r.data;
}

const KEY = ["voice-status"];

/** "79 MB". */
export function megabytes(bytes: number): string {
  return `${Math.round(bytes / 1_000_000)} MB`;
}

/**
 * D100, in Settings, Controller: what hears the TV keyboard's voice key. Windows' own speech everywhere; on a Tier 2
 * PC, Whisper instead once its files are fetched, behind this button that says their size first (ADR-0014). It runs
 * on the PC: nothing is sent anywhere.
 */
export function VoiceSearch() {
  const client = useQueryClient();
  const status = useQuery({ queryKey: KEY, queryFn: () => ok(commands.voiceStatus()) });
  const [progress, setProgress] = useState<VoiceModelProgress | null>(null);
  useEffect(() => onEvent<VoiceModelProgress>("voice-model", setProgress), []);
  const get = useMutation({
    mutationFn: () => ok(commands.voiceGetWhisper()),
    onSuccess: () => {
      setProgress(null);
      toast("Voice search now hears with Whisper, on this PC.");
      void client.invalidateQueries({ queryKey: KEY });
    },
    onError: (e) => {
      setProgress(null);
      toast(`Whisper was not fetched: ${e.message}`, "danger");
    },
  });

  const v = status.data;
  if (!v) return null;
  return (
    <div role="group" aria-label="Voice search" className="mt-8 flex flex-col items-start gap-2">
      <h3 className="text-[13px] text-ink">Voice search</h3>
      <p className="text-[13px] text-ink-muted">
        {v.engine
          ? `The keyboard's voice key is heard by ${v.engine}.`
          : "This PC has no speech recogniser, so the keyboard has no voice key."}
      </p>
      {v.whisper.allowed && !v.whisper.ready && (
        <>
          <p className="text-[11px] leading-relaxed text-ink-faint">
            Whisper hears more accurately: in testing it found the film first for 33 spoken titles in 43, against 26
            for Windows&apos; own. It runs on this PC; nothing is sent anywhere.
          </p>
          <Button size="sm" variant="secondary" onClick={() => get.mutate()} disabled={get.isPending}>
            {get.isPending && progress
              ? `Fetching Whisper… ${megabytes(progress.done ?? 0)} of ${megabytes(progress.of ?? v.whisper.bytes ?? 0)}`
              : `Use Whisper (${megabytes(v.whisper.bytes ?? 0)})`}
          </Button>
        </>
      )}
      {!v.whisper.allowed && (
        <p className="text-[11px] leading-relaxed text-ink-faint">
          Whisper, which hears more accurately, needs a faster PC than this one.
        </p>
      )}
    </div>
  );
}
