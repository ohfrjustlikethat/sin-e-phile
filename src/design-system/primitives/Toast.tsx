import { useEffect } from "react";

export interface ToastMessage {
  id: string;
  text: string;
  tone?: "neutral" | "success" | "danger";
}

/**
 * Toast.
 *
 * Non-blocking, which is what §4 asks for in place of a modal for routine
 * feedback. `role="status"` and `aria-live="polite"` so a screen reader announces
 * it without interrupting.
 */
export function ToastStack({
  toasts, onDismiss, over = false,
}: {
  toasts: ToastMessage[];
  onDismiss: (id: string) => void;
  /** Over a film: at the top, and each cut out of the video (`data-cutout`, src/features/player/shell.ts). */
  over?: boolean;
}) {
  return (
    <div
      role="status"
      aria-live="polite"
      data-toasts={over ? undefined : ""}
      className={[
        "pointer-events-none z-50 flex flex-col gap-2",
        over ? "absolute top-[72px] left-1/2 w-max max-w-[60%] -translate-x-1/2 items-center" : "fixed bottom-6 right-6",
      ].join(" ")}
    >
      {toasts.map((t) => (
        <Toast key={t.id} toast={t} onDismiss={onDismiss} over={over} />
      ))}
    </div>
  );
}

function Toast({ toast, onDismiss, over }: { toast: ToastMessage; onDismiss: (id: string) => void; over: boolean }) {
  useEffect(() => {
    const t = window.setTimeout(() => onDismiss(toast.id), 5000);
    return () => window.clearTimeout(t);
  }, [toast.id, onDismiss]);

  const accent =
    toast.tone === "success" ? "border-l-success"
    : toast.tone === "danger" ? "border-l-danger"
    : "border-l-line-strong";

  return (
    <div
      data-cutout={over ? "" : undefined}
      className={[
        "pointer-events-auto min-w-[260px] rounded-sm border border-line border-l-2 bg-overlay",
        "px-4 py-3 font-ui text-ink",
        over ? "text-[14px]" : "text-[12.5px]",
        accent,
      ].join(" ")}
    >
      {toast.text}
    </div>
  );
}
