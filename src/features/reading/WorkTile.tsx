import { useRef } from "react";
import { useQueryClient } from "@tanstack/react-query";
import { PosterCard, type PosterSize } from "@/design-system";
import { grow } from "@/design-system/focus/transition";
import { CardMenu, MENU_ITEM, useCardMenu } from "@/features/home/cardMenu";
import { MenuStars } from "@/features/home/MenuCard";
import { commands, type WorkCard } from "@/lib/ipc";
import { toast } from "@/lib/toast";
import { useUi } from "@/lib/store";
import { FORM_NAMES, goOn, READING } from "./data";

/**
 * A work's card (Phase 26): the cover its file here has, or the lettered card every title without a picture has. No
 * cover is fetched from anywhere, so what is not on this PC is always set in type (ADR-0013's rule, for reading). Its
 * menu is every card's: X on a pad, a right click with a mouse.
 */
export function WorkTile({
  work,
  size = "md",
  number,
  going = false,
  buttonId,
  onOpen,
}: {
  work: WorkCard;
  size?: PosterSize;
  /** Its place in a list, as every card has. */
  number?: number;
  /** In Keep reading: it can be removed from the row. */
  going?: boolean;
  /** An id for the card's button, for a page that names it as a D-pad target. */
  buttonId?: string | undefined;
  onOpen?: () => void;
}) {
  const box = useRef<HTMLDivElement>(null);
  const { open: menu, setOpen: setMenu, panel, refocus, holds } = useCardMenu(box);
  const openDetail = useUi((s) => s.openDetail);
  const show = onOpen ?? (() => openDetail(work.id));
  const form = FORM_NAMES[work.form];
  return (
    <div ref={box} data-focus-key={`title-${work.id}`} className="relative" {...holds}>
      <PosterCard
        size={size}
        buttonId={buttonId}
        film={{
          id: String(work.id),
          title: work.title,
          year: work.year ?? 0,
          // Why it is here, or how far into it: otherwise who made it.
          director: work.note ?? work.made_by ?? "",
          kind: "work",
          form,
          // Not over a cover: a book's own title is there.
          ...(number !== undefined && !work.cover ? { spine: number } : {}),
          ...(work.cover ? { artwork: work.cover } : {}),
          ...(work.progress !== null ? { progress: work.progress } : {}),
          ...(work.here > 0 && !work.cover ? { availability: "local" as const } : {}),
        }}
        onOpen={() => grow(box.current?.querySelector<HTMLElement>("[data-poster-card] button") ?? null, show)}
      />
      {menu && (
        <CardMenu title={work.title} panel={panel}>
          <MenuStars id={work.id} />
          <WorkItems
            work={work}
            going={going}
            done={() => {
              setMenu(false);
              refocus();
            }}
          />
        </CardMenu>
      )}
    </div>
  );
}

function WorkItems({ work, going, done }: { work: WorkCard; going: boolean; done: () => void }) {
  const client = useQueryClient();
  const again = () => {
    for (const key of [READING, ["home"], ["watch-stats"]]) void client.invalidateQueries({ queryKey: key });
  };
  const act = async (what: Promise<{ status: "ok" } | { status: "error"; error: string }>, said: string) => {
    const r = await what;
    if (r.status === "error") toast(`Not changed: ${r.error}`, "danger");
    else toast(said, "neutral");
    again();
    done();
  };
  const save = async () => {
    const was = await commands.titleWatchlisted(work.id);
    const saved = was.status === "ok" && was.data;
    await act(commands.setWatchlisted(work.id, !saved), saved ? "Not saved to read any more" : "Saved to read");
  };
  return (
    <>
      {(going || work.here > 0) && (
        <button type="button" className={MENU_ITEM} onClick={() => void goOn(work.id)}>
          {work.progress !== null ? "Go on reading" : "Read"}
        </button>
      )}
      <button type="button" className={MENU_ITEM} onClick={() => void save()}>
        Save to read, or take it off
      </button>
      <button
        type="button"
        className={MENU_ITEM}
        onClick={() => void act(commands.markRead(work.id, true, true), `${work.title}: marked as read`)}
      >
        Mark as read
      </button>
      {going && (
        <button
          type="button"
          className={MENU_ITEM}
          onClick={() =>
            void act(
              commands.removeFromContinue(work.id),
              `${work.title}: removed from Keep reading. Open it again and it comes back.`,
            )
          }
        >
          Remove from Keep reading
        </button>
      )}
    </>
  );
}
