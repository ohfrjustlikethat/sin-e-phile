import { useMutation, useQueryClient } from "@tanstack/react-query";
import { Button } from "@/design-system";
import { commands } from "@/lib/ipc";
import { MADE, useGetModel, useMade } from "@/lib/madeSubtitles";
import { megabytes } from "@/lib/size";
import { toast } from "@/lib/toast";

/**
 * D100, in Settings, Subtitles: the model that writes a film's subtitles from its sound, for a film nobody has made
 * any for. An optional download behind a button that says its size (ADR-0014); asked for in the player, film by film.
 * On a PC that does not run it there is nothing here at all.
 */
export function MadeSubtitles() {
  const client = useQueryClient();
  const { data } = useMade();
  const { get, here } = useGetModel(
    () => toast("Any film's subtitles panel can make them now."),
    (why) => toast(`It was not fetched: ${why}`, "danger"),
  );
  const remove = useMutation({
    mutationFn: async () => {
      const r = await commands.subtitlesRemoveModel();
      if (r.status === "error") throw new Error(r.error);
    },
    onSuccess: () => {
      toast("Removed. The subtitles it made are kept.");
      void client.invalidateQueries({ queryKey: MADE });
    },
    onError: (e) => toast(`It was not removed: ${e.message}`, "danger"),
  });

  if (!data?.allowed) return null;
  const size = megabytes(data.bytes ?? 0);
  return (
    <div role="group" aria-label="Made on this PC" className="mt-6 flex flex-col items-start border-t border-line-subtle pt-4">
      <h3 className="text-[13px] text-ink">Made on this PC</h3>
      <p className="mt-0.5 mb-3 max-w-[62ch] text-[11px] leading-relaxed text-ink-faint">
        When a film has no subtitles anywhere, this PC can listen to it and write them. Speech in another language is
        put into English: the gist, not every word. It runs only when you ask, in a film&apos;s subtitles panel, and
        nothing leaves this PC.
      </p>
      {data.ready ? (
        <Button size="sm" variant="secondary" onClick={() => remove.mutate()} disabled={remove.isPending}>
          Remove it ({size})
        </Button>
      ) : (
        <Button size="sm" variant="secondary" onClick={() => get.mutate()} disabled={get.isPending}>
          {get.isPending ? `Fetching… ${megabytes(here)} of ${size}` : `Fetch it (${size})`}
        </Button>
      )}
    </div>
  );
}
