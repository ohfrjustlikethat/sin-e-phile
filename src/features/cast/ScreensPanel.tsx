import { useEffect, useRef, useState } from "react";
import { useQuery } from "@tanstack/react-query";
import { commands, type ScreenView } from "@/lib/ipc";

const row = "flex w-full items-center justify-between gap-4 rounded-sm px-2 py-2 text-left text-[14px] hover:bg-raised disabled:opacity-60";

/** What a screen is, under its name. */
function kind(s: ScreenView): string {
  return s.model ?? (s.chromecast ? "Chromecast" : "Television");
}

/**
 * Where a film can play (Phase 27, ADR-0070): this PC, and the televisions and Chromecasts that answer on this home's
 * network. What the last search found is shown at once and asked for again behind it.
 */
export function ScreensPanel({
  on, onPick, onHere, onClose,
}: {
  /** The screen it is on now; null: this PC. */
  on: string | null;
  /** Send it there: what went wrong, or null. */
  onPick: (screen: ScreenView) => Promise<string | null>;
  onHere: () => void;
  onClose: () => void;
}) {
  const first = useRef<HTMLButtonElement>(null);
  useEffect(() => first.current?.focus(), []);
  const found = useQuery({
    queryKey: ["screens"],
    queryFn: async () => {
      const r = await commands.castDevices();
      if (r.status === "error") throw new Error(r.error);
      return r.data;
    },
    staleTime: 0,
    gcTime: Infinity,
    retry: false,
  });
  const [going, setGoing] = useState<string | null>(null);
  const [wrong, setWrong] = useState<string | null>(null);
  const live = useRef(true);
  useEffect(() => {
    live.current = true;
    return () => {
      live.current = false;
    };
  }, []);
  const pick = async (s: ScreenView) => {
    setGoing(s.id);
    setWrong(null);
    const why = await onPick(s);
    if (!live.current) return;
    setGoing(null);
    setWrong(why);
  };
  const screens = found.data ?? [];
  const now = <span className="label text-ink-faint">Now</span>;
  return (
    <div
      data-cutout
      role="dialog"
      aria-label="Play on"
      className="absolute top-[68px] right-3 bottom-[var(--above-bar,96px)] flex w-[min(420px,38%)] flex-col overflow-y-auto rounded-sm bg-surface px-5 py-5"
    >
      <h2 className="label mb-1.5">Play on</h2>
      <button ref={first} type="button" className={row} aria-current={on === null} disabled={going !== null} onClick={on === null ? onClose : onHere}>
        <span className="text-ink">This PC</span>
        {on === null && now}
      </button>
      {screens.map((s) => (
        <button
          key={s.id}
          type="button"
          className={row}
          aria-current={on === s.name}
          disabled={going !== null}
          onClick={() => (on === s.name ? onClose() : void pick(s))}
        >
          <span className="min-w-0">
            <span className="block truncate text-ink">{s.name}</span>
            <span className="block truncate text-[12px] text-ink-faint">{kind(s)}</span>
          </span>
          {going === s.id ? <span className="label text-ink-muted">Starting…</span> : on === s.name && now}
        </button>
      ))}
      {wrong && (
        <p role="alert" className="mt-2 px-2 text-[13px] leading-relaxed text-ink">
          {wrong}
        </p>
      )}
      <p role="status" className="mt-3 px-2 text-[13px] leading-relaxed text-ink-muted">
        {found.isFetching
          ? "Looking for screens in your home…"
          : found.isError
            ? `They could not be looked for: ${found.error.message}`
            : screens.length === 0
              ? "No television or Chromecast answered. It has to be on, and on the same network as this PC."
              : ""}
      </p>
      {!found.isFetching && (
        <button type="button" className={row} onClick={() => void found.refetch()}>
          <span className="text-ink-muted">Look again</span>
        </button>
      )}
      <button type="button" className={`${row} mt-2`} onClick={onClose}>
        <span className="text-ink-muted">Close</span>
      </button>
    </div>
  );
}
