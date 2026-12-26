import { useCallback } from "react";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { commands } from "@/lib/ipc";

const KEY = ["night-mode"] as const;

/** Appendix F, I04: whether this profile hears films in night mode, in the player's menu and in Settings alike. */
export function useNightMode(): { on: boolean | null; toggle: () => void } {
  const client = useQueryClient();
  const kept = useQuery({
    queryKey: KEY,
    queryFn: async () => {
      const r = await commands.nightMode();
      if (r.status === "error") throw new Error(r.error);
      return r.data;
    },
  });
  const on = kept.data ?? null;
  const toggle = useCallback(() => {
    client.setQueryData(KEY, !on);
    // Whatever came of it is what is shown.
    void commands.setNightMode(!on).finally(() => client.invalidateQueries({ queryKey: KEY }));
  }, [client, on]);
  return { on, toggle };
}
