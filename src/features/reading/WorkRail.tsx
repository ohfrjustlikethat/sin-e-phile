import { useRef } from "react";
import { Rail } from "@/design-system";
import type { WorkCard } from "@/lib/ipc";
import { useNearScreen } from "@/lib/nearScreen";
import { WorkTile } from "./WorkTile";

/** A rail's height before its cards mount: its header, a card and what is said under it. */
const HEIGHT = 390;

/** One rail of works, as every rail is; on a page with its own index column (`within`) without another. */
export function WorkRail({
  name,
  why = "",
  works,
  number,
  going = false,
  within = false,
  onSeeAll,
}: {
  name: string;
  why?: string;
  works: WorkCard[];
  number?: number;
  going?: boolean;
  within?: boolean;
  onSeeAll?: () => void;
}) {
  const box = useRef<HTMLElement>(null);
  const near = useNearScreen(box);
  return (
    <section ref={box} aria-label={name} style={near ? undefined : { minHeight: HEIGHT }}>
      <Rail<WorkCard>
        label={name}
        why={why}
        within={within}
        {...(number !== undefined ? { number } : {})}
        {...(onSeeAll ? { onSeeAll } : {})}
        items={near ? works : []}
        keyOf={(w) => String(w.id)}
        render={(w, i) => <WorkTile work={w} number={i + 1} going={going} />}
      />
    </section>
  );
}
