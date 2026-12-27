import { useCallback, useEffect, useRef, useState } from "react";
import { commands } from "@/lib/ipc";
import { useUi } from "@/lib/store";
import { toast } from "@/lib/toast";
import { useRoom } from "@/features/together";

/**
 * The pad's system menu (Appendix F, I64): Menu held, from anywhere. Switch profile (with two or more, as the picker
 * is only offered then, ADR-0043), Settings, exit the app, sleep the PC, or shut it down after a confirmation. As a
 * TV's own menu: focus on the first choice, the D-pad moves (the dialog holds it), A chooses, B closes.
 */

let open: (() => void) | null = null;
let close: (() => boolean) | null = null;

/** Show the system menu. Returns false when it is not mounted. */
export function openSystemMenu(): boolean {
  if (!open) return false;
  open();
  return true;
}

/** Close it if it is open. Returns whether it was. */
export function closeSystemMenu(): boolean {
  return close?.() ?? false;
}

async function power(action: "exit" | "sleep" | "shutdown") {
  const r = await commands.systemPower(action);
  if (r.status === "error") toast(r.error, "danger");
}

export function SystemMenu({ profiles }: { profiles: number }) {
  const [shown, setShown] = useState(false);
  const [confirming, setConfirming] = useState(false);
  const box = useRef<HTMLDivElement>(null);
  const back = useRef<HTMLElement | null>(null);

  const finish = useCallback(() => {
    setShown(false);
    setConfirming(false);
    back.current?.focus({ preventScroll: true });
  }, []);

  useEffect(() => {
    open = () => {
      back.current = document.activeElement as HTMLElement | null;
      setConfirming(false);
      setShown(true);
    };
    return () => {
      open = null;
    };
  }, []);

  useEffect(() => {
    close = () => {
      if (!shown) return false;
      // B on the confirmation goes back to the menu, as a TV's does; on the menu, it closes it.
      if (confirming) setConfirming(false);
      else finish();
      return true;
    };
    if (!shown) return;
    box.current?.querySelector<HTMLElement>("button")?.focus({ preventScroll: true });
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== "Escape") return;
      e.preventDefault();
      e.stopImmediatePropagation();
      close?.();
    };
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  }, [shown, confirming, finish]);

  if (!shown) return null;
  const choose = (fn: () => void) => () => {
    finish();
    fn();
  };
  const item = "px-6 py-3 text-left text-[15px] text-ink-muted hover:text-ink";
  return (
    <div className="fixed inset-0 z-[60] grid place-items-center" style={{ background: "var(--scrim)" }}>
      <div
        ref={box}
        role="dialog"
        aria-modal="true"
        aria-label={confirming ? "Shut down the PC" : "System"}
        className="w-full max-w-sm rounded-sm border border-line bg-overlay"
      >
        <header className="border-b border-line-subtle px-6 py-4">
          <h2 className="label text-ink">{confirming ? "Shut down the PC?" : "System"}</h2>
        </header>
        {confirming ? (
          <div className="flex flex-col py-2">
            <p className="px-6 pb-2 pt-1 text-[13px] leading-relaxed text-ink-muted">
              Programs still open are asked to close first, as for any shutdown.
            </p>
            <button type="button" className={item} onClick={choose(() => void power("shutdown"))}>
              Shut down
            </button>
            <button type="button" className={item} onClick={() => setConfirming(false)}>
              Cancel
            </button>
          </div>
        ) : (
          <div className="flex flex-col py-2">
            {profiles >= 2 && (
              <button type="button" className={item} onClick={choose(() => useUi.getState().setPickerOpen(true))}>
                Switch profile
              </button>
            )}
            <button type="button" className={item} onClick={choose(() => useUi.getState().setSettingsOpen(true))}>
              Settings
            </button>
            <button type="button" className={item} onClick={choose(() => useRoom.getState().show())}>
              Watch together
            </button>
            <button type="button" className={item} onClick={choose(() => void power("exit"))}>
              Exit sin·e·phile
            </button>
            <button type="button" className={item} onClick={choose(() => void power("sleep"))}>
              Sleep the PC
            </button>
            <button type="button" className={item} onClick={() => setConfirming(true)}>
              Shut down the PC…
            </button>
          </div>
        )}
      </div>
    </div>
  );
}
