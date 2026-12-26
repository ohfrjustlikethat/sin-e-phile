import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Select } from "@/design-system";
import { commands, type SkipView } from "@/lib/ipc";
import { toast } from "@/lib/toast";

/**
 * Settings → Playback (Phase 24): what is done at an opening, a recap or the credits. Left on "Ask", the player learns
 * from the answers: it stops asking someone who never skips, and offers to skip by itself to someone who always does.
 */
const KINDS = [
  { kind: "opening", label: "Openings" },
  { kind: "recap", label: "Previously on…" },
  { kind: "credits", label: "Credits" },
];
const CHOICES = [
  { value: "ask", label: "Offer to skip" },
  { value: "always", label: "Skip by itself" },
  { value: "never", label: "Never offer" },
];
const KEY = ["skip-choices"] as const;

/** What happens now, whether they chose it or the player learnt it. */
const shown = (now: SkipView | undefined) => (now === "by_itself" ? "always" : now === "never" ? "never" : "ask");

export function SkipSettings() {
  const client = useQueryClient();
  const kept = useQuery({
    queryKey: KEY,
    queryFn: async () => {
      const r = await commands.skipChoices();
      if (r.status === "error") throw new Error(r.error);
      return r.data;
    },
  });
  const choose = useMutation({
    mutationFn: async ({ kind, chosen }: { kind: string; chosen: string }) => {
      const r = await commands.chooseSkip(kind, chosen);
      if (r.status === "error") throw new Error(r.error);
    },
    onError: (e) => toast(`Not saved: ${e.message}`, "danger"),
    onSettled: () => void client.invalidateQueries({ queryKey: KEY }),
  });
  if (!kept.data) return null;
  return (
    <div className="mt-5" role="group" aria-label="Skipping">
      <div className="grid grid-cols-3 gap-x-6">
        {KINDS.map(({ kind, label }) => (
          <Select
            key={kind}
            label={label}
            options={CHOICES}
            value={shown(kept.data.find((c) => c.kind === kind)?.now)}
            onChange={(e) => choose.mutate({ kind, chosen: e.target.value })}
          />
        ))}
      </div>
      <p className="mt-2 max-w-[62ch] text-[13px] text-ink-muted">
        Found by comparing the episodes of a season with each other, on this PC, while nothing else needs it. A show
        that gives nothing away is left alone.
      </p>
    </div>
  );
}
