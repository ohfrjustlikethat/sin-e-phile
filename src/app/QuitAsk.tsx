import { useEffect, useRef, useState } from "react";
import { Toggle } from "@/design-system";
import { onEvent } from "@/lib/events";
import { commands } from "@/lib/ipc";
import { toast } from "@/lib/toast";

let close: (() => boolean) | null = null;

/** Close the question if it is open, answering Cancel (B, or Escape). Returns whether it was. */
export function closeQuitAsk(): boolean {
  return close?.() ?? false;
}

/**
 * Appendix F, I50: closing the window while downloads run asks first. Keep downloading in the tray (the window goes,
 * the downloads carry on, a tray icon brings it back), quit and stop them, or cancel; either of the first two can
 * be made the answer every time, which Settings, Downloads can change again.
 */
export function QuitAsk() {
  const [running, setRunning] = useState<number | null>(null);
  const [remember, setRemember] = useState(false);
  // Read when answering, so B (whose handler is set when the question opens) sees the switch as it is now.
  const remembered = useRef(false);
  remembered.current = remember;
  const box = useRef<HTMLDivElement>(null);

  useEffect(() => onEvent<number>("quit-asked", (n) => setRunning(n)), []);

  const answer = async (choice: "quit" | "tray" | "cancel") => {
    setRunning(null);
    setRemember(false);
    const r = await commands.quitChoice(choice, remembered.current && choice !== "cancel");
    if (r.status === "error") toast(r.error, "danger");
  };

  useEffect(() => {
    close = () => {
      if (running === null) return false;
      void answer("cancel");
      return true;
    };
    if (running === null) return;
    box.current?.querySelector<HTMLElement>("button")?.focus({ preventScroll: true });
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== "Escape") return;
      e.preventDefault();
      e.stopImmediatePropagation();
      close?.();
    };
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
    // `answer` reads the switch through a ref; the effect only needs to follow whether the question is open.
  }, [running]);

  if (running === null) return null;
  const item = "px-6 py-3 text-left text-[15px] text-ink-muted hover:text-ink";
  return (
    <div className="fixed inset-0 z-[60] grid place-items-center" style={{ background: "var(--scrim)" }}>
      <div
        ref={box}
        role="dialog"
        aria-modal="true"
        aria-label="Downloads are running"
        className="w-full max-w-sm rounded-sm border border-line bg-overlay"
      >
        <header className="border-b border-line-subtle px-6 py-4">
          <h2 className="label text-ink">Downloads are running</h2>
        </header>
        <p className="px-6 pt-4 text-[13px] leading-relaxed text-ink-muted">
          {running === 1 ? "A download is" : `${running} downloads are`} still running. In the tray, they carry on
          with the window closed.
        </p>
        <div className="flex flex-col py-2">
          <button type="button" className={item} onClick={() => void answer("tray")}>
            Keep downloading in the tray
          </button>
          <button type="button" className={item} onClick={() => void answer("quit")}>
            Quit and stop {running === 1 ? "it" : "them"}
          </button>
          <button type="button" className={item} onClick={() => void answer("cancel")}>
            Cancel
          </button>
        </div>
        <div className="border-t border-line-subtle px-6 py-4">
          <Toggle
            checked={remember}
            onChange={setRemember}
            label="Do this every time"
            description="Settings, Downloads can change it."
          />
        </div>
      </div>
    </div>
  );
}
