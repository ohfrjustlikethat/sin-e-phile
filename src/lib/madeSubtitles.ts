import { useEffect, useRef, useState } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { onEvent } from "@/lib/events";
import { commands, type SubtitleModelProgress, type SubtitlesMade } from "@/lib/ipc";

/**
 * Subtitles made on this PC from a film's own sound (D100, Tier 2): whether it can, whether its model is here, and
 * which film it is hearing. The player's subtitle panel and Settings both read this.
 */
export const MADE = ["subtitles-made"];

export function useMade() {
  const client = useQueryClient();
  const status = useQuery({ queryKey: MADE, queryFn: () => commands.subtitlesMadeStatus() });
  const [heard, setHeard] = useState<number | null>(null);
  useEffect(
    () =>
      onEvent<SubtitlesMade>("subtitles-made", (e) => {
        setHeard(e.ended ? null : e.done);
        if (e.ended) void client.invalidateQueries({ queryKey: MADE });
      }),
    [client],
  );
  const making = status.data?.making;
  return { ...status, making: making ? { ...making, done: heard ?? making.done } : null };
}

/** How making them ended, in a line: `null` when it was told to stop, which the viewer knows. */
export function howItEnded(e: SubtitlesMade): string | null {
  if (!e.ended) return null;
  if (e.problem) return `The subtitles for ${e.title} were not made: ${e.problem}`;
  return e.done === 1 ? `The subtitles for ${e.title} are made, and kept with it.` : null;
}

/** Say how it ended through `say`: the player in its own bar, every other screen in a toast. */
export function useMadeNotice(say: (line: string, bad: boolean) => void) {
  const latest = useRef(say);
  latest.current = say;
  useEffect(
    () =>
      onEvent<SubtitlesMade>("subtitles-made", (e) => {
        const line = howItEnded(e);
        if (line) latest.current(line, e.problem !== null);
      }),
    [],
  );
}

/** Fetch its model: how much of it is here, while it comes. `then` runs once it is. */
export function useGetModel(then: () => void, failed: (why: string) => void) {
  const client = useQueryClient();
  const [here, setHere] = useState(0);
  useEffect(() => onEvent<SubtitleModelProgress>("subtitle-model", (p) => setHere(p.done ?? 0)), []);
  const get = useMutation({
    mutationFn: async () => {
      const r = await commands.subtitlesGetModel();
      if (r.status === "error") throw new Error(r.error);
    },
    onSuccess: async () => {
      await client.invalidateQueries({ queryKey: MADE });
      then();
    },
    onError: (e) => failed(e.message),
    onSettled: () => setHere(0),
  });
  return { get, here };
}
