import { useEffect, useState } from "react";
import type { LibraryScanEvent } from "@/lib/ipc";
import { onEvent } from "@/lib/events";
import { useUi } from "@/lib/store";

/**
 * Appendix F, I25: a library scan says how far it has got in the masthead, wherever you are, and opens Settings,
 * Library. Nothing shows when nothing is scanning.
 */
export function ScanProgress({ compact }: { compact: boolean }) {
  const [scans, setScans] = useState<Record<number, LibraryScanEvent>>({});
  useEffect(
    () =>
      onEvent<LibraryScanEvent>("library-scan", (e) =>
        setScans((s) => {
          const next = { ...s };
          if (e.phase === "walking" || e.phase === "identifying") next[e.folder_id] = e;
          else delete next[e.folder_id];
          return next;
        }),
      ),
    [],
  );
  const live = Object.values(scans);
  if (live.length === 0) return null;
  const identifying = live.filter((e) => e.phase === "identifying");
  const total = identifying.reduce((n, e) => n + e.total, 0);
  const done = identifying.reduce((n, e) => n + e.done, 0);
  const found = live.reduce((n, e) => n + (e.phase === "walking" ? e.done : e.total), 0);
  const percent = total > 0 ? Math.floor((100 * done) / total) : null;
  const said =
    percent === null
      ? `Scanning your library: ${found.toLocaleString()} files found so far`
      : `Scanning your library: ${done.toLocaleString()} of ${total.toLocaleString()} identified`;
  return (
    <button
      type="button"
      aria-label={`${said}. Open Settings, Library`}
      onClick={() => {
        useUi.getState().setSettingsSection("library");
        useUi.getState().setSettingsOpen(true);
      }}
      className={`whitespace-nowrap ${compact ? "px-2" : "px-3"} text-[12px] text-ink-muted transition-colors hover:text-ink`}
    >
      {compact ? (percent === null ? "Scanning" : `${percent}%`) : percent === null ? "Scanning\u2026" : `Scanning ${percent}%`}
    </button>
  );
}
