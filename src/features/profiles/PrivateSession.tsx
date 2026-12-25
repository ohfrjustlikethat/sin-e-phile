import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Toggle } from "@/design-system";
import { commands } from "@/lib/ipc";

/**
 * A private session (Appendix F, I59): while it is on, nothing watched is kept as history, noticed as a signal, saved
 * as a place to resume, or told to Trakt, until it is turned off or the app closes. The masthead says so whenever it
 * is on, so it is never on by surprise.
 */

const KEY = ["private-session"];

function usePrivate() {
  const client = useQueryClient();
  const on = useQuery({
    queryKey: KEY,
    queryFn: async () => {
      const r = await commands.privateSession();
      return r.status === "ok" ? r.data : false;
    },
  });
  const set = useMutation({
    mutationFn: async (next: boolean) => {
      const r = await commands.setPrivateSession(next);
      if (r.status === "error") throw new Error(r.error);
    },
    onSettled: () => void client.invalidateQueries({ queryKey: KEY }),
  });
  return { on: on.data === true, set: (next: boolean) => set.mutate(next) };
}

/** The masthead's mark: shown only while a private session is on; pressing it ends the session. */
export function PrivateMark() {
  const { on, set } = usePrivate();
  if (!on) return null;
  return (
    <button
      type="button"
      onClick={() => set(false)}
      aria-label="Private session: on. End it"
      title="Private session: nothing watched is kept. Press to end it."
      className="rounded-sm border border-oxblood-bright px-2 py-0.5 text-[11px] uppercase tracking-[0.08em] text-ink"
    >
      Private
    </button>
  );
}

/** Settings, Profile's switch. */
export function PrivateToggle() {
  const { on, set } = usePrivate();
  return (
    <Toggle
      checked={on}
      onChange={set}
      label="Private session"
      description="Watch without keeping history, changing your recommendations or telling Trakt, until you turn it off or close the app."
    />
  );
}
