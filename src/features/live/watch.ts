import { useCallback } from "react";
import type { LiveChannelView, ProgrammeView } from "@/lib/ipc";
import { useUi, type Playing } from "@/lib/store";

/** A channel, as the player is given one. */
export const onChannel = (c: Pick<LiveChannelView, "id" | "name">): Playing => ({
  target: `live://${c.id}`,
  title: c.name,
  mediaItemId: null,
  start: null,
  channel: c.id,
});

/** A programme the service kept, as a film is given: by channel and time, never by its address (ADR-0066). */
export const fromStart = (channel: number, p: Pick<ProgrammeView, "start" | "stop" | "title" | "media_item_id">): Playing => ({
  target: `live-archive://${channel}/${p.start}/${p.stop}`,
  title: p.title,
  mediaItemId: p.media_item_id,
  start: null,
});

/** Put a channel on, or a programme of it from its start when it is over or begun and the service keeps it. */
export function useWatch() {
  const play = useUi((s) => s.play);
  return useCallback(
    (channel: Pick<LiveChannelView, "id" | "name">, from?: ProgrammeView) => {
      play(from ? fromStart(channel.id, from) : onChannel(channel));
    },
    [play],
  );
}
export type Watch = ReturnType<typeof useWatch>;
