import { useCallback, useEffect, useRef } from "react";
import { commands, type LiveAsk, type LiveChannelView, type ProgrammeView } from "@/lib/ipc";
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

/**
 * Back from the picture, the list and the guide take the focus to the channel just watched: a pad has nothing else to
 * start from, and after some zapping it is rarely the one that was chosen. `go` is given its place in the list, or the
 * first when the list does not hold it.
 */
export function useCameBack(ask: LiveAsk, go: (row: number) => void) {
  const goes = useRef(go);
  goes.current = go;
  const asked = useRef(ask);
  useEffect(() => {
    const id = useUi.getState().liveLeft;
    if (id === null) return;
    let gone = false;
    void commands.livePlace(asked.current, id).then((r) => {
      if (gone) return;
      useUi.setState({ liveLeft: null });
      const at = document.activeElement;
      if (r.status === "ok" && (!at || at === document.body)) goes.current(r.data ?? 0);
    });
    return () => {
      gone = true;
    };
  }, []);
}
