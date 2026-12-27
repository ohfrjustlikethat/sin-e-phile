import { RoundAction } from "@/features/detail/RoundAction";
import { useRoom, useRoomNow } from "./room";

const stroke = { stroke: "currentColor", strokeWidth: 1.7, strokeLinecap: "round", strokeLinejoin: "round" } as const;

/** Two people, side by side. */
const ICON = (
  <svg width="26" height="26" viewBox="0 0 26 26" fill="none">
    <circle cx="9" cy="9.5" r="3" {...stroke} />
    <circle cx="17.5" cy="9.5" r="3" {...stroke} />
    <path d="M3.5 20c.4-3.4 2.6-5 5.5-5s5.1 1.6 5.5 5M16.6 15.1c3.2-.3 5.5 1.4 5.9 4.9" {...stroke} />
  </svg>
);

/** On a title's page: watch it with a friend (Phase 27). Filled while there is a room. */
export function TogetherAction() {
  const room = useRoomNow();
  const show = useRoom((s) => s.show);
  return <RoundAction label="Watch together" icon={ICON} on={room !== null} aria-haspopup="dialog" onClick={show} />;
}
