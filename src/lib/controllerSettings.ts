import { create } from "zustand";

/**
 * Controller preferences — ADR-0042, Settings → Controller.
 *
 * A per-machine convenience, so it lives in the WebView's own storage rather than the
 * database. Storage can be missing or throw (a private profile, cleared data); every
 * read and write is guarded, and the defaults below are always a working state.
 */

export interface ControllerSettings {
  sounds: boolean;
  /** 0–1. Very quiet by default: the author chose "on, very subtle". */
  volume: number;
  rumble: boolean;
  /** Enter full screen the first time the pad is used after launch. */
  fullscreenOnPickup: boolean;
  /** Keep the button hints on screen; otherwise they fade after the first few sessions with a pad (I57). */
  keepHints: boolean;
}

export const DEFAULTS: ControllerSettings = {
  sounds: true,
  volume: 0.15,
  rumble: true,
  fullscreenOnPickup: true,
  keepHints: false,
};

const KEY = "sinephile.controller";

function load(): ControllerSettings {
  try {
    const raw = window.localStorage.getItem(KEY);
    return raw ? { ...DEFAULTS, ...(JSON.parse(raw) as Partial<ControllerSettings>) } : DEFAULTS;
  } catch {
    return DEFAULTS;
  }
}

interface Store extends ControllerSettings {
  set: (patch: Partial<ControllerSettings>) => void;
}

export const useControllerSettings = create<Store>((set, get) => ({
  ...load(),
  set: (patch) => {
    set(patch);
    try {
      const { sounds, volume, rumble, fullscreenOnPickup, keepHints } = get();
      window.localStorage.setItem(KEY, JSON.stringify({ sounds, volume, rumble, fullscreenOnPickup, keepHints }));
    } catch {
      /* storage unavailable: the setting still holds for this run */
    }
  },
}));

/** After this many sessions with a pad the hints have been learnt: they show when a screen changes, then fade. */
export const HINT_SESSIONS = 5;
/** How long they stay before fading, once learnt. */
export const HINT_SHOW_MS = 6000;
const SESSIONS = "sinephile.padSessions";
let prior: number | null = null;

/**
 * How many earlier sessions used the pad. The first call in a session counts this one, once; storage that is
 * missing or throws counts nothing, so the hints simply never fade.
 */
export function padSessionsBefore(): number {
  if (prior !== null) return prior;
  try {
    prior = Number(window.localStorage.getItem(SESSIONS) ?? 0) || 0;
    window.localStorage.setItem(SESSIONS, String(prior + 1));
  } catch {
    prior = 0;
  }
  return prior;
}

/** Tests only: forget this session's count. */
export function resetPadSessionsForTest(): void {
  prior = null;
}
