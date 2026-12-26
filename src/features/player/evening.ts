import { create } from "zustand";

/**
 * An evening of episodes: the sleep timer (Appendix F, I02) and "Still watching?" (I03). Both outlive one episode and
 * neither outlives the app.
 */

export type Sleep = { at: number } | "episode" | null;

/** Episodes in a row that ended with nobody having touched anything, before the next one is asked about. */
export const QUIET_EPISODES = 3;

interface Evening {
  sleep: Sleep;
  setSleep: (sleep: Sleep) => void;
  /** Episodes in a row nobody touched anything in, before this one. */
  quiet: number;
  /** Somebody has touched something in this one. */
  touched: boolean;
  touch: () => void;
  /** This one is over and the next begins. */
  nextEpisode: () => void;
  /** Something else was chosen to watch: a new evening for "Still watching?". */
  begin: () => void;
}

export const useEvening = create<Evening>()((set, get) => ({
  sleep: null,
  setSleep: (sleep) => set({ sleep }),
  quiet: 0,
  touched: false,
  touch: () => {
    if (!get().touched) set({ touched: true });
  },
  nextEpisode: () => set((s) => ({ quiet: s.touched ? 0 : s.quiet + 1, touched: false })),
  begin: () => set({ quiet: 0, touched: false }),
}));

/** Whether to ask before the next one starts by itself. */
export function asks(s: Pick<Evening, "quiet" | "touched">): boolean {
  return !s.touched && s.quiet + 1 >= QUIET_EPISODES;
}

/** The timer's choices, as the menu goes round them. */
export const SLEEP_MINUTES = [30, 60, 90];

export function nextSleep(sleep: Sleep, now: number, episode: boolean): Sleep {
  if (sleep === "episode") return null;
  if (sleep === null) return { at: now + SLEEP_MINUTES[0]! * 60_000 };
  const left = (sleep.at - now) / 60_000;
  // From what is left rather than what was chosen: 30 minutes with 20 to go moves on to 60.
  const longer = SLEEP_MINUTES.find((m) => m > Math.ceil(left));
  if (longer !== undefined) return { at: now + longer * 60_000 };
  return episode ? "episode" : null;
}

export function sleepWords(sleep: Sleep, now: number): string {
  if (sleep === null) return "Off";
  if (sleep === "episode") return "After this episode";
  const left = Math.max(1, Math.ceil((sleep.at - now) / 60_000));
  return `In ${left} min`;
}
