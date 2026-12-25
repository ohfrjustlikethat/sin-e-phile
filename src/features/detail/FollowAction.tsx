import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { commands } from "@/lib/ipc";
import { RoundAction } from "./RoundAction";

async function ok<T>(p: Promise<{ status: "ok"; data: T } | { status: "error"; error: string }>) {
  const r = await p;
  if (r.status === "error") throw new Error(r.error);
  return r.data;
}

const stroke = { stroke: "currentColor", strokeWidth: 1.7, strokeLinecap: "round", strokeLinejoin: "round" } as const;

/** A bell, drawn as lines. */
const BELL = (
  <svg width="26" height="26" viewBox="0 0 26 26" fill="none">
    <path d="M8 17.5V12a5 5 0 0 1 10 0v5.5l1.5 1.5h-13L8 17.5zM11 21.5a2 2 0 0 0 4 0" {...stroke} />
  </svg>
);

/** Follow a show (Appendix F, I47): its new episodes and next airings come to the Watchlist page's Upcoming. */
export function FollowAction({ id }: { id: number }) {
  const client = useQueryClient();
  const followed = useQuery({ queryKey: ["followed", id], queryFn: () => ok(commands.showFollowed(id)) });
  const set = useMutation({
    mutationFn: (on: boolean) => ok(commands.followShow(id, on)),
    onSettled: () => {
      void client.invalidateQueries({ queryKey: ["followed", id] });
      void client.invalidateQueries({ queryKey: ["upcoming"] });
    },
  });
  const on = followed.data === true;
  return (
    <RoundAction
      label={on ? "Following" : "Follow"}
      icon={BELL}
      on={on}
      pressed={on}
      disabled={followed.data === undefined || set.isPending}
      onClick={() => set.mutate(!on)}
    />
  );
}
