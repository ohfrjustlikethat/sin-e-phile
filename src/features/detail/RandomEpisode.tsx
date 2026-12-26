import { useMutation } from "@tanstack/react-query";
import { shortPlace } from "@/features/player/place";
import { commands } from "@/lib/ipc";
import { usePlaybackChoice } from "@/lib/playbackChoice";
import { useUi } from "@/lib/store";
import { toast } from "@/lib/toast";
import { RoundAction } from "./RoundAction";
import { useSeries } from "./SeriesSection";

const stroke = { stroke: "currentColor", strokeWidth: 1.7, strokeLinecap: "round", strokeLinejoin: "round" } as const;

/** Two paths that cross, drawn as lines. */
const SHUFFLE = (
  <svg width="26" height="26" viewBox="0 0 26 26" fill="none">
    <path d="M4 8.5h4l9 9h5M4 17.5h4l2.7-2.7M14.3 11.2L17 8.5h5M19.5 6L22 8.5 19.5 11M19.5 15l2.5 2.5-2.5 2.5" {...stroke} />
  </svg>
);

/** Appendix F, I12: any episode of a show whose order does not matter, and another at random after it. */
export function RandomEpisode({ id, show }: { id: number; show: string }) {
  const series = useSeries(id);
  const play = useUi((s) => s.play);
  const { audio, quality, preferred } = usePlaybackChoice();
  const go = useMutation({
    mutationFn: async () => {
      const draw = async (here: boolean) => {
        const r = await commands.randomEpisode(id, null, here);
        if (r.status === "error") throw new Error(r.error);
        if (r.data === null) return null;
        return { e: r.data, plan: await commands.preparePlay(r.data.id, audio, quality, preferred) };
      };
      const any = await draw(false);
      if (any === null) throw new Error("There is no episode to play yet.");
      // Any will do, so one no source has is no reason to stop while others are on this PC.
      const { e, plan } = any.plan.status === "error" ? ((await draw(true)) ?? any) : any;
      if (plan.status === "error") throw new Error(plan.error);
      const title = [show, shortPlace(e.season, e.episode)].filter(Boolean).join(" · ");
      // From its start: picked at random, not gone back to.
      play({ target: plan.data.open, title, mediaItemId: e.id, start: null, shuffle: true });
    },
    onError: (e) => toast(e.message, "danger"),
  });
  if (!series.data?.any_will_do) return null;
  return <RoundAction label={go.isPending ? "Finding one…" : "Random episode"} icon={SHUFFLE} disabled={go.isPending} onClick={() => go.mutate()} />;
}
