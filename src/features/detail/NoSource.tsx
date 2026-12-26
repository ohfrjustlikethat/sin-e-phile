import { Button } from "@/design-system";
import { openSettingsAt } from "@/lib/openSettings";

/**
 * When nothing can play a film or an episode (Phase 16: the author could not download or stream anything and nothing
 * said why): what the app comes with, and the way to add a source.
 */
export function NoSource({ what }: { what: "films" | "shows" }) {
  return (
    <div className="mt-5 flex max-w-[62ch] flex-col items-start gap-3">
      <p className="text-[14px] text-ink-muted">
        Nothing you have set up can play or download this yet. sin·e·phile comes with no sources of its own: add one you
        have chosen, by its address, and {what} like this one can play.
      </p>
      <Button variant="secondary" onClick={() => openSettingsAt("Add a source")}>
        Add a source
      </Button>
    </div>
  );
}
