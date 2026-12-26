import { useCallback, useEffect, useRef, useState } from "react";
import { commands } from "@/lib/ipc";
import { follow, NOWHERE, partKey, partName, type Following, type Part } from "./skips";

/**
 * "Skip intro" — SPEC.md Phase 24. One button in the corner of the picture while there is something to skip, cut out
 * of the video like the player's bars. It goes after a few seconds and comes back with the controls.
 */

/** How long the button stays by itself, and how long what was done is said. */
const SHOWN_MS = 8000;
const SAID_MS = 5000;

export type Chip =
  | { kind: "offer"; part: Part }
  /** Skipped by itself, as they asked. */
  | { kind: "skipped"; part: Part }
  /** They have skipped so many in a row that it can be done for them. */
  | { kind: "always"; part: Part };

interface Skips {
  chip: Chip | null;
  /** The offer is taken, or what the chip says is answered yes. */
  take: () => void;
  /** "Go back", or "Keep asking". */
  decline: () => void;
}

/** What to show about skipping, following the film. `film` changes when another begins; `chrome`: the controls show. */
export function useSkips(
  film: unknown,
  parts: Part[],
  position: number | null,
  chrome: boolean,
  seek: (seconds: number) => void,
): Skips {
  const following = useRef<Following>(NOWHERE);
  /** What was done about each part of this film: it is asked about, and learnt from, once. */
  const settled = useRef(new Set<string>());
  const [chip, setChip] = useState<Chip | null>(null);
  const [fresh, setFresh] = useState(false);
  useEffect(() => {
    following.current = NOWHERE;
    settled.current = new Set();
    setChip(null);
  }, [film]);

  // Each thing said has its time: the offer goes back to the controls, what was done is only said once, and an offer
  // to do it always that nobody answers is a no.
  useEffect(() => {
    if (!chip) return;
    setFresh(true);
    const t = window.setTimeout(
      () => {
        setFresh(false);
        if (chip.kind === "offer") return;
        setChip(null);
        if (chip.kind === "always") void commands.chooseSkip(chip.part.kind, "ask");
      },
      chip.kind === "skipped" ? SAID_MS : SHOWN_MS,
    );
    return () => window.clearTimeout(t);
  }, [chip]);

  const learn = useCallback((part: Part, taken: boolean) => {
    if (settled.current.has(partKey(part))) return;
    settled.current.add(partKey(part));
    void commands.noteSkip(part.kind, taken);
  }, []);

  useEffect(() => {
    if (position === null) return;
    const was = following.current;
    const { now, step } = follow(was, parts, position);
    following.current = now;
    if (!step) return;
    if ("entered" in step) {
      const part = step.entered;
      if (settled.current.has(partKey(part)) || part.skip === "never" || part.to === null) return;
      if (part.skip === "by_itself") {
        settled.current.add(partKey(part));
        seek(part.to);
        setChip({ kind: "skipped", part });
      } else {
        setChip({ kind: "offer", part });
      }
      return;
    }
    setChip((c) => (c?.kind === "offer" ? null : c));
    if (step.how !== "back" && was.whole) learn(step.left, step.how === "taken");
  }, [parts, position, seek, learn]);

  const take = useCallback(() => {
    if (!chip) return;
    if (chip.kind === "always") {
      void commands.chooseSkip(chip.part.kind, "always");
      setChip(null);
    } else if (chip.kind === "offer" && chip.part.to !== null) {
      learn(chip.part, true);
      seek(chip.part.to);
      setChip(chip.part.skip === "ask_always" ? { kind: "always", part: chip.part } : null);
    }
  }, [chip, learn, seek]);

  const decline = useCallback(() => {
    if (chip?.kind === "always") void commands.chooseSkip(chip.part.kind, "ask");
    if (chip?.kind === "skipped") seek(chip.part.from);
    setChip(null);
  }, [chip, seek]);

  return { chip: chip && (fresh || chrome || chip.kind !== "offer") ? chip : null, take, decline };
}

const box = "absolute right-3 bottom-[var(--above-bar,96px)] flex items-center rounded-sm bg-surface text-[15px] text-ink";
const button = "rounded-sm px-5 py-3 hover:bg-raised";

/** `pad`: a controller is in use, and A takes it. */
export function SkipChip({ chip, take, decline, pad }: Skips & { pad: boolean }) {
  if (!chip) return null;
  const name = partName(chip.part.kind);
  if (chip.kind === "offer") {
    return (
      <div data-cutout data-skip className={box}>
        <button type="button" onClick={take} className={`${button} flex items-center gap-2.5`}>
          {pad && (
            <span className="hint-glyph" aria-hidden>
              A
            </span>
          )}
          Skip {name}
        </button>
      </div>
    );
  }
  if (chip.kind === "skipped") {
    return (
      <div data-cutout data-skip role="status" className={`${box} gap-1 pl-5`}>
        <span className="text-ink-muted">Skipped the {name}</span>
        <button type="button" onClick={decline} className={button}>
          Go back
        </button>
      </div>
    );
  }
  const many = name === "credits" ? name : `${name}s`;
  return (
    <div data-cutout data-skip role="dialog" aria-label={`Always skip ${many}?`} className={`${box} gap-1 pl-5`}>
      <span className="text-ink-muted">Always skip {many}?</span>
      <button type="button" onClick={take} className={button}>
        Always
      </button>
      <button type="button" onClick={decline} className={`${button} text-ink-muted hover:text-ink`}>
        Keep asking
      </button>
    </div>
  );
}
