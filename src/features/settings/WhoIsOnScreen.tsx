import { useEffect, useState } from "react";
import { useMutation, useQueryClient } from "@tanstack/react-query";
import { Button } from "@/design-system";
import { onEvent } from "@/lib/events";
import { commands, type FacesModelProgress } from "@/lib/ipc";
import { FACES, useFaces } from "@/lib/onScreen";
import { toast } from "@/lib/toast";
import { megabytes } from "./VoiceSearch";

async function ok<T>(p: Promise<{ status: "ok"; data: T } | { status: "error"; error: string }>) {
  const r = await p;
  if (r.status === "error") throw new Error(r.error);
  return r.data;
}

/**
 * Phase 23, in Settings, Playback: naming the actors in a paused frame. An optional download behind a button that says
 * its size and what it asks of whom (ADR-0014, ADR-0064). On a PC that does not run it there is nothing here at all:
 * the pause screen's cast list is complete without it.
 */
export function WhoIsOnScreen() {
  const client = useQueryClient();
  const status = useFaces();
  const [progress, setProgress] = useState<FacesModelProgress | null>(null);
  useEffect(() => onEvent<FacesModelProgress>("faces-model", setProgress), []);
  const get = useMutation({
    mutationFn: () => ok(commands.facesGet()),
    onSuccess: () => {
      toast("From the next film on, pausing names who is on screen.");
      void client.invalidateQueries({ queryKey: FACES });
    },
    onError: (e) => toast(`It was not fetched: ${e.message}`, "danger"),
    onSettled: () => setProgress(null),
  });
  const remove = useMutation({
    mutationFn: () => ok(commands.facesRemove()),
    onSuccess: () => {
      toast("Removed, with what was kept of each cast.");
      void client.invalidateQueries({ queryKey: FACES });
    },
    onError: (e) => toast(`It was not removed: ${e.message}`, "danger"),
  });

  const v = status.data;
  if (!v?.allowed) return null;
  const size = megabytes(v.bytes ?? 0);
  return (
    <div role="group" aria-label="Who is on screen" className="mt-8 flex flex-col items-start gap-2">
      <h3 className="text-[13px] text-ink">Who is on screen</h3>
      <p className="max-w-[62ch] text-[13px] text-ink-muted">
        {v.ready
          ? "Pause a film and the actors in the frame come first, with the parts they play. When it is not sure, it says nothing."
          : "Pause a film and see the actors in the frame first, with the parts they play."}
      </p>
      <p className="max-w-[62ch] text-[11px] leading-relaxed text-ink-faint">
        Worked out on this PC, against the film&apos;s own cast only. As a film plays it asks Wikimedia for the cast&apos;s
        photos (and TMDB, if you added your key); the frame itself is never kept or sent.
      </p>
      {v.ready ? (
        <Button size="sm" variant="secondary" onClick={() => remove.mutate()} disabled={remove.isPending}>
          Remove it ({size})
        </Button>
      ) : (
        <Button size="sm" variant="secondary" onClick={() => get.mutate()} disabled={get.isPending}>
          {get.isPending ? `Fetching… ${megabytes(progress?.done ?? 0)} of ${size}` : `Fetch it (${size})`}
        </Button>
      )}
    </div>
  );
}
