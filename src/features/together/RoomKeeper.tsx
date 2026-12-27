import { useEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { Button } from "@/design-system";
import { onEvent } from "@/lib/events";
import type { RoomView } from "@/lib/ipc";
import { useUi } from "@/lib/store";
import { toast } from "@/lib/toast";
import { hostName, named, news, others, useRoom, useRoomNow } from "./room";
import { RoomPanel, watchToo } from "./RoomPanel";
import { TWO_PEOPLE } from "./twoPeople";

/**
 * Listens to the room wherever in the app somebody is (Phase 27), and says what they would otherwise miss: who came
 * and went, what was said while the panel is shut, why it ended.
 */
export function RoomKeeper() {
  useEffect(
    () =>
      onEvent<RoomView>("together", (now) => {
        const { room: was, reading } = useRoom.getState();
        useRoom.setState({ room: now });
        // The panel says all of it itself.
        if (reading > 0) return;
        for (const line of news(was, now)) toast(line, "neutral");
      }),
    [],
  );
  const shown = useRoom((s) => s.shown);
  const watching = useUi((s) => s.playing !== null && !s.mini);
  return shown && !watching ? <RoomSide /> : null;
}

/** The panel over a page, from the right, as a title's streams are. */
function RoomSide() {
  const box = useRef<HTMLDivElement>(null);
  const hide = useRoom((s) => s.hide);
  // As it opens, not in the effect: by then what is in the panel has taken the focus.
  const [from] = useState(() => document.activeElement as HTMLElement | null);
  useEffect(() => {
    useUi.setState({ panelBack: () => useRoom.getState().hide() });
    return () => {
      useUi.setState({ panelBack: null });
      from?.focus();
    };
  }, [from]);
  return createPortal(
    <div className="fixed inset-0 z-40" style={{ background: "var(--scrim)" }} onClick={(e) => e.target === e.currentTarget && hide()}>
      <div
        ref={box}
        role="dialog"
        aria-modal="true"
        aria-label="Watch together"
        data-side-panel
        className="absolute inset-y-0 right-0 w-[min(480px,94%)] overflow-y-auto border-l border-line bg-base px-9 py-9"
      >
        <RoomPanel onClose={hide} />
      </div>
    </div>,
    document.body,
  );
}

/** At the top of every page, for somebody in a friend's room: what is on there, and their own copy of it. */
export function RoomOffer() {
  const room = useRoomNow();
  const playing = useUi((s) => s.playing !== null);
  const film = room?.film;
  if (!room || room.leading || !film || playing) return null;
  return (
    <section
      aria-label="In a friend's room"
      className="mx-16 mt-6 flex flex-wrap items-center gap-4 rounded-sm border border-line bg-surface px-5 py-4"
    >
      <p className="mr-auto text-[14px] text-ink-muted">
        {hostName(room)} is watching <span className="text-ink">{named(film)}</span>
        {film.item === null && ", which your catalogue does not have"}.
      </p>
      {film.item !== null && (
        <Button variant="primary" size="sm" onClick={() => watchToo(film.item!)}>
          Watch it too
        </Button>
      )}
    </section>
  );
}

/** In the masthead while there is a room: how many are in it, and the way back to it. */
export function RoomChip({ compact, small = false }: { compact: boolean; small?: boolean }) {
  const room = useRoomNow();
  const show = useRoom((s) => s.show);
  if (!room) return null;
  const count = others(room).length + 1;
  return (
    <button
      type="button"
      onClick={show}
      aria-label={room.phase === "in" ? `Watch together, ${count} here` : "Watch together, connecting"}
      className={`flex h-8 items-center whitespace-nowrap ${small ? "gap-1 px-1.5" : compact ? "gap-2 px-2.5" : "gap-2 px-3"} text-[13px] text-ink-muted transition-colors duration-[var(--dur-standard)] hover:text-ink`}
    >
      {!compact && "Together"}
      {small && (
        <svg width="16" height="16" viewBox="0 0 26 26" fill="none" stroke="currentColor" strokeWidth="2.2" strokeLinecap="round" strokeLinejoin="round" aria-hidden>
          {TWO_PEOPLE}
        </svg>
      )}
      <span className="tabular-nums text-ink">{room.phase === "in" ? count : "…"}</span>
      {compact && !small && "here"}
    </button>
  );
}
