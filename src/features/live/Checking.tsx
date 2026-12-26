import { useEffect, useState } from "react";
import { useQueryClient } from "@tanstack/react-query";
import { onEvent } from "@/lib/events";
import { commands, type LiveAsk, type LiveCheckView } from "@/lib/ipc";
import { toast } from "@/lib/toast";
import { LIVE } from "./data";

/**
 * Which of these channels answer (Phase 25, E5). Only when asked: a playlist of thousands is thousands of requests to
 * somebody's service. A few at a time, no more than the service allows, and it can be stopped; what is known by then is
 * kept.
 */
export function Checking({ ask }: { ask: LiveAsk }) {
  const client = useQueryClient();
  const [far, setFar] = useState<LiveCheckView | null>(null);
  useEffect(
    () =>
      onEvent<LiveCheckView>("live-checking", (now) => {
        setFar(now.over ? null : now);
        if (!now.over) return;
        toast(said(now), now.dead > 0 ? "neutral" : "success");
        void client.invalidateQueries({ queryKey: LIVE });
      }),
    [client],
  );
  const start = async () => {
    const r = await commands.liveCheck(ask);
    if (r.status === "error") toast(r.error, "danger");
  };
  if (!far) {
    return (
      <button type="button" onClick={() => void start()} className="mt-2.5 block text-left text-ink-muted hover:text-ink">
        See which of these answer
      </button>
    );
  }
  return (
    <div className="mt-3 border-l border-line pl-2.5" role="status">
      <p className="tabular-nums text-ink">
        {far.done.toLocaleString()} of {far.all.toLocaleString()} asked
      </p>
      <p className="mt-0.5 tabular-nums text-ink-faint">
        {far.dead === 0 ? "All of them answer so far" : `${far.dead.toLocaleString()} did not answer`}
      </p>
      <button type="button" onClick={() => void commands.liveCheckStop()} className="mt-1.5 text-ink-muted underline hover:text-ink">
        Stop
      </button>
    </div>
  );
}

/** What came of it, in a line. */
export function said({ done, dead }: Pick<LiveCheckView, "done" | "dead">): string {
  if (done === 0) return "No channel was asked.";
  const asked = `${done.toLocaleString()} ${done === 1 ? "channel" : "channels"} asked`;
  return dead === 0 ? `${asked}: every one answers.` : `${asked}: ${dead.toLocaleString()} did not answer.`;
}
