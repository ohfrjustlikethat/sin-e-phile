import { useEffect, useState } from "react";
import { Button, Select } from "@/design-system";
import {
  KEY_ACTIONS,
  NO_CHANGES,
  PAD_BUTTONS,
  PAD_FUNCTIONS,
  assignKey,
  assignPad,
  assignable,
  keyLabel,
  keysOf,
  padOf,
  useControls,
  type KeyAction,
  type PadFunction,
} from "@/lib/controls";

/**
 * Appendix F, I62, in Settings, Controller: the player's keys and the pad's player buttons, changed. A key is changed
 * by choosing it and pressing the new one (Esc leaves it as it was); a button by choosing what it does. Taking what
 * another key or button has swaps the two.
 */
export function Remap() {
  const { controls, set } = useControls();
  const [waiting, setWaiting] = useState<KeyAction | null>(null);
  const keys = keysOf(controls);
  const pad = padOf(controls);

  useEffect(() => {
    if (!waiting) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.ctrlKey || e.altKey || e.metaKey || e.key === "Shift") return;
      e.preventDefault();
      e.stopImmediatePropagation();
      if (e.key !== "Escape" && assignable(e.key)) set(assignKey(controls, waiting, e.key));
      setWaiting(null);
    };
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  }, [waiting, controls, set]);

  const keysChanged = Object.keys(controls.keys).length > 0;
  const padChanged = Object.keys(controls.pad).length > 0;
  return (
    <div className="mt-8 flex flex-col gap-6">
      <div role="group" aria-label="Keys in the player" className="flex flex-col items-start gap-2">
        <h3 className="text-[13px] text-ink">Keys in the player</h3>
        <p className="-mt-1 text-[11px] leading-relaxed text-ink-faint">
          Choose one and press the key you want; Esc leaves it. Space, the arrows, Esc and ? stay as they are.
        </p>
        <ul className="grid w-full grid-cols-1 gap-x-6 sm:grid-cols-2">
          {KEY_ACTIONS.map((a) => (
            <li key={a.id} className="flex items-center justify-between gap-3 border-t border-line-subtle py-1.5">
              <span className="text-[13px] text-ink-muted">{a.does}</span>
              <Button
                size="sm"
                variant="ghost"
                aria-label={`${a.does}: ${waiting === a.id ? "press a key" : keyLabel(keys[a.id])}`}
                onClick={() => setWaiting(a.id)}
              >
                {waiting === a.id ? "Press a key…" : keyLabel(keys[a.id])}
              </Button>
            </li>
          ))}
        </ul>
        {keysChanged && (
          <Button size="sm" variant="secondary" onClick={() => set({ ...controls, keys: NO_CHANGES.keys })}>
            Keys as they came
          </Button>
        )}
      </div>

      <div role="group" aria-label="Buttons in the player" className="flex flex-col items-start gap-2">
        <h3 className="text-[13px] text-ink">Buttons in the player</h3>
        <p className="-mt-1 text-[11px] leading-relaxed text-ink-faint">
          A, B, Menu and View stay as they are: choosing, back, the menus and full screen.
        </p>
        <div className="grid w-full grid-cols-2 gap-3 sm:grid-cols-3">
          {PAD_BUTTONS.map((b) => (
            <Select
              key={b.button}
              label={b.name}
              options={PAD_FUNCTIONS.map((f) => ({ value: f.id, label: f.does }))}
              value={pad[b.button]}
              onChange={(e) => set(assignPad(controls, b.button, e.target.value as PadFunction))}
            />
          ))}
        </div>
        {padChanged && (
          <Button size="sm" variant="secondary" onClick={() => set({ ...controls, pad: NO_CHANGES.pad })}>
            Buttons as they came
          </Button>
        )}
      </div>
    </div>
  );
}
