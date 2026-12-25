import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Toggle } from "@/design-system";
import { commands } from "@/lib/ipc";
import { ok } from "./lists";

/**
 * Settings, Sources (Phase 20, 20.2): whether the sources are asked daily about what is on the lists, which is what
 * the lists' Available now, Hard to find and Newly available read, and when they last were.
 */
export function ListCheck() {
  const client = useQueryClient();
  const check = useQuery({ queryKey: ["list-check"], queryFn: () => ok(commands.listCheck()) });
  const set = useMutation({
    mutationFn: (on: boolean) => ok(commands.setListCheck(on)),
    onSettled: () => void client.invalidateQueries({ queryKey: ["list-check"] }),
  });
  if (!check.data) return null;
  const last = check.data.checked_at
    ? new Date(check.data.checked_at).toLocaleString(undefined, { day: "numeric", month: "long", hour: "2-digit", minute: "2-digit" })
    : null;
  return (
    <div className="mt-8 border-t border-line-subtle pt-6">
      <Toggle
        checked={check.data.on}
        onChange={(on) => set.mutate(on)}
        label="Check my lists for new sources daily"
        description={`Once a day the sources above are asked about up to 12 titles on your lists, so a list knows what has become available. ${
          last ? `Last checked ${last}.` : "Not checked yet."
        }`}
      />
    </div>
  );
}
