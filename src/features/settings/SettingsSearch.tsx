import { useState } from "react";
import { useQueryClient } from "@tanstack/react-query";
import { Button, Input } from "@/design-system";
import { commands } from "@/lib/ipc";
import { DEFAULTS as CONTROLLER_DEFAULTS, useControllerSettings } from "@/lib/controllerSettings";
import { usePlaybackChoice } from "@/lib/playbackChoice";
import type { SettingsSection } from "@/lib/store";
import { toast } from "@/lib/toast";
import { useMade } from "@/lib/madeSubtitles";
import { useFaces } from "@/lib/onScreen";
import { findSettings, MADE_ON_THIS_PC, RESETTABLE, WHO_IS_ON_SCREEN, type IndexedSetting } from "./settingsIndex";

/**
 * Settings' search (Appendix F, I55): every setting by its words and its one line; choosing one opens its section
 * and brings it into view with focus on it.
 */
export function SettingsSearch({
  names,
  onChoose,
}: {
  names: Record<SettingsSection, string>;
  onChoose: (s: IndexedSetting) => void;
}) {
  const [query, setQuery] = useState("");
  const faces = useFaces();
  const made = useMade();
  const found = findSettings(query, [
    ...(faces.data?.allowed ? [] : [WHO_IS_ON_SCREEN]),
    ...(made.data?.allowed ? [] : [MADE_ON_THIS_PC]),
  ]);
  return (
    <div className="mb-6">
      <Input label="Search settings" placeholder="Search settings" value={query} onChange={(e) => setQuery(e.target.value)} />
      {query.trim() !== "" && (
        <ul aria-label="Settings found" className="mt-3 flex flex-col">
          {found.length === 0 && <li className="py-2 text-[13px] text-ink-muted">No setting has those words.</li>}
          {found.map((s) => (
            <li key={`${s.section}-${s.label}`}>
              <button
                type="button"
                onClick={() => {
                  setQuery("");
                  onChoose(s);
                }}
                className="w-full border-l-2 border-transparent py-2 pl-4 text-left hover:border-line-strong"
              >
                <span className="block text-[14px] text-ink">{s.label}</span>
                <span className="block text-[12px] leading-snug text-ink-faint">
                  {names[s.section]} · {s.says}
                </span>
              </button>
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}

/** Bring a setting into view in the open section, focus its control, and mark it a moment. */
export function reveal(label: string): void {
  requestAnimationFrame(() =>
    requestAnimationFrame(() => {
      const root = document.querySelector("[data-settings-content]");
      const all = [...(root?.querySelectorAll<HTMLElement>("label, h2, h3, legend, button, span, p") ?? [])];
      const hit = all.find((el) => el.textContent?.trim() === label) ?? all.find((el) => el.textContent?.trim().startsWith(label));
      if (!hit) return;
      const control =
        (hit instanceof HTMLLabelElement ? (hit.control as HTMLElement | null) : null) ??
        hit.closest<HTMLElement>("button, [role='switch']") ??
        hit.parentElement?.querySelector<HTMLElement>("input, select, textarea, button, [role='switch']") ??
        null;
      hit.scrollIntoView({ block: "center" });
      control?.focus({ preventScroll: true });
      hit.dataset["found"] = "";
      window.setTimeout(() => delete hit.dataset["found"], 1600);
    }),
  );
}

/** A section's reset, asked once more before it is done (I55). */
export function ResetSection({ section, name }: { section: SettingsSection; name: string }) {
  const client = useQueryClient();
  const [asking, setAsking] = useState(false);
  const says = RESETTABLE[section];
  if (!says) return null;
  const reset = async () => {
    if (section === "controller") useControllerSettings.getState().set(CONTROLLER_DEFAULTS);
    else if (section === "playback") usePlaybackChoice.setState({ preferred: null, details: false, autoplay: true });
    else {
      const r = await commands.resetSettings(section);
      if (r.status === "error") {
        toast(`Not reset: ${r.error}`, "danger");
        return;
      }
      void client.invalidateQueries();
    }
    setAsking(false);
    toast(`${name} is back to how it started.`);
  };
  return (
    <div className="mt-10 border-t border-line-subtle pt-5">
      {asking ? (
        <div role="group" aria-label={`Reset ${name}?`} className="flex flex-wrap items-center gap-3">
          <p className="mr-2 max-w-[56ch] text-[13px] text-ink-muted">{says}</p>
          <Button variant="secondary" onClick={() => void reset()}>
            Reset {name}
          </Button>
          <Button variant="ghost" onClick={() => setAsking(false)}>
            Keep as it is
          </Button>
        </div>
      ) : (
        <Button variant="ghost" onClick={() => setAsking(true)}>
          Reset this section
        </Button>
      )}
    </div>
  );
}
