import { useState } from "react";
import { useMutation, useQueryClient } from "@tanstack/react-query";
import { commands } from "@/lib/ipc";
import { MADE, useGetModel, useMade } from "@/lib/madeSubtitles";
import { languageName } from "@/lib/playbackChoice";
import { megabytes } from "@/lib/size";

const row = "flex w-full items-center justify-between gap-4 rounded-sm px-2 py-1.5 text-left text-[14px] hover:bg-raised";

/** What they will be, said before they are asked for. A translation is called rough, because it is. */
export function whatTheyAre(spoken: string | null): string {
  if (spoken === "en") return "Written down from the film's own sound, starting here.";
  if (spoken) return `Its ${languageName(spoken)}, put into English: the gist, not every word.`;
  return "Written down from the film's own sound, starting here. Another language is put into English: the gist, not every word.";
}

/**
 * D100, in the player's subtitles: make them on this PC when none are to be found. One row that is the button, the
 * download's progress and the film's in turn. On a PC that does not run it there is nothing here at all.
 */
export function MadeHere({ title }: { title: string }) {
  const client = useQueryClient();
  const { data, making } = useMade();
  const [problem, setProblem] = useState<string | null>(null);
  const make = useMutation({
    mutationFn: async () => {
      setProblem(null);
      const r = await commands.subtitlesMake(title);
      if (r.status === "error") throw new Error(r.error);
    },
    onError: (e) => setProblem(e.message),
    onSettled: () => void client.invalidateQueries({ queryKey: MADE }),
  });
  const { get, here } = useGetModel(() => make.mutate(), (why) => setProblem(`It was not fetched: ${why}`));

  if (!data?.allowed) return null;
  const size = megabytes(data.bytes ?? 0);
  const says = making
    ? making.playing
      ? "Making subtitles"
      : `Making them for ${making.title}`
    : "Make them on this PC";
  const beside = making
    ? "Stop"
    : get.isPending
      ? `${megabytes(here)} of ${size}`
      : data.ready
        ? null
        : `${size}, once`;
  const press = () => {
    if (making) void commands.subtitlesMakeStop();
    else if (data.ready) make.mutate();
    else get.mutate();
  };
  return (
    <>
      {/* One button through every state: focus stays where the viewer pressed. */}
      <button
        type="button"
        className={row}
        aria-label={making ? `${says}, stop` : undefined}
        aria-disabled={get.isPending || make.isPending}
        onClick={() => !get.isPending && !make.isPending && press()}
      >
        <span className="min-w-0 truncate text-ink">
          {says}
          {making && <span className="tabular-nums text-ink-muted"> {Math.floor((making.done ?? 0) * 100)}%</span>}
        </span>
        {beside && <span className="label tabular-nums text-ink-faint">{beside}</span>}
      </button>
      {(problem || !making) && (
        <p role={problem ? "status" : undefined} className="px-2 text-[12px] leading-snug text-ink-faint">
          {problem ?? `${whatTheyAre(data.spoken)} Nothing leaves this PC.`}
        </p>
      )}
    </>
  );
}
