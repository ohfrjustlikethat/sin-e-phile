import { RoundAction } from "@/features/detail/RoundAction";
import { useRoom, useRoomNow } from "./room";
import { TWO_PEOPLE } from "./twoPeople";

const stroke = { stroke: "currentColor", strokeWidth: 1.7, strokeLinecap: "round", strokeLinejoin: "round" } as const;

/** Two people, side by side. */
const ICON = (
  <svg width="26" height="26" viewBox="0 0 26 26" fill="none">
    <g {...stroke}>{TWO_PEOPLE}</g>
  </svg>
);

/** On a title's page: watch it with a friend (Phase 27). Filled while there is a room. */
export function TogetherAction() {
  const room = useRoomNow();
  const show = useRoom((s) => s.show);
  return <RoundAction label="Watch together" icon={ICON} on={room !== null} aria-haspopup="dialog" onClick={show} />;
}
