import type { StallView } from "@/lib/ipc";
import { why } from "./stall";

/**
 * Appendix F, I07: the film stopped to wait for more of itself, and this says why, in the corner the other notes use
 * (cut out of the video like the player's bars). `onDownload` hands it to Downloads; it is absent when there is
 * nothing to download, and `asked` says what came of it.
 */
export function StallNote({
  stall, onDownload, asked,
}: {
  stall: StallView;
  onDownload?: (() => void) | undefined;
  asked: string | null;
}) {
  return (
    <div
      data-cutout
      role="status"
      aria-label="Waiting for the film"
      className="absolute bottom-[var(--above-bar,96px)] left-3 w-[min(420px,44%)] rounded-sm bg-surface px-5 py-4"
    >
      <p className="text-[17px] text-ink">{stall.again ? "The film keeps stopping" : "Waiting for more of the film"}</p>
      <p className="mt-1 text-[13px] text-ink-muted tabular-nums">{asked ?? why(stall)}</p>
      {onDownload && !asked && (
        <button
          type="button"
          onClick={onDownload}
          className="mt-3 rounded-sm border border-line-strong px-3 py-1.5 text-[13px] text-ink hover:bg-raised"
        >
          Download instead
        </button>
      )}
    </div>
  );
}
