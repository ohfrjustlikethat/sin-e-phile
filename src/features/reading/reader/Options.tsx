import type { ReaderLook } from "@/lib/ipc";
import { Toggle } from "@/design-system";
import { MODE_NAMES, MODES, type Shown } from "./acts";
import { FACES, faceOf, LEADINGS, MEASURES, paperOf, PAPERS, SIZES, type Face, type Type } from "./setting";
import { Choice, Group, SidePanel, Stepper } from "./SidePanel";

const MODE_SAYS = {
  single: undefined,
  double: "As in print",
  strip: "Scrolled",
  panels: "Panel by panel",
} as const;

/** How a book of pictures is shown. What is chosen is kept for the work, not for this one part of it. */
export function PictureOptions({
  shown,
  look,
  onLook,
  onKeys,
  onClose,
}: {
  shown: Shown;
  look: ReaderLook;
  onLook: (change: Partial<ReaderLook>) => void;
  onKeys: () => void;
  onClose: () => void;
}) {
  return (
    <SidePanel name="How it is shown" onClose={onClose}>
      <Group name="Pages">
        <Choice on={!look.mode} first={!look.mode} says={look.mode ? undefined : MODE_NAMES[shown.mode]} onClick={() => onLook({ mode: null })}>
          Automatic
        </Choice>
        {MODES.map((m) => (
          <Choice key={m} on={look.mode === m} first={look.mode === m} says={MODE_SAYS[m]} onClick={() => onLook({ mode: m })}>
            {MODE_NAMES[m]}
          </Choice>
        ))}
      </Group>
      {shown.mode !== "strip" && (
        <Group name="Read from">
          <Choice on={!shown.rightToLeft} onClick={() => onLook({ right_to_left: false })}>
            Left to right
          </Choice>
          <Choice on={shown.rightToLeft} says="Manga" onClick={() => onLook({ right_to_left: true })}>
            Right to left
          </Choice>
        </Group>
      )}
      {shown.mode !== "panels" && (
        <Group name="Fit">
          <Choice on={shown.fit === "page"} onClick={() => onLook({ fit: "page" })}>
            {shown.mode === "strip" ? "A comfortable width" : "The whole page"}
          </Choice>
          <Choice on={shown.fit === "width"} onClick={() => onLook({ fit: "width" })}>
            The width of the screen
          </Choice>
          {shown.mode !== "strip" && (
            <Choice on={shown.fit === "height"} onClick={() => onLook({ fit: "height" })}>
              The height of the screen
            </Choice>
          )}
        </Group>
      )}
      {shown.mode === "double" && (
        <Toggle
          label="The first page stands alone"
          description="As a cover does. Turn it off if pages that belong together are a page apart."
          checked={shown.alone}
          onChange={(alone) => onLook({ alone })}
        />
      )}
      <button type="button" className="label mt-6 self-start hover:text-ink" onClick={onKeys}>
        Keys and buttons
      </button>
    </SidePanel>
  );
}

const COLUMNS: [string, string][] = [
  ["auto", "Automatic"],
  ["one", "One column"],
  ["two", "Two columns"],
  ["scroll", "Scrolled"],
];

/** How books of words are set: for every one of them, because it is the person's eyes it follows and not the book. */
export function WordOptions({
  type,
  onType,
  onKeys,
  onClose,
}: {
  type: Type;
  onType: (change: Partial<Type>) => void;
  onKeys: () => void;
  onClose: () => void;
}) {
  const step = (key: "size" | "leading" | "measure", by: number, least: number, most: number) => {
    const to = Math.min(most, Math.max(least, type[key] + by));
    return to === type[key] ? undefined : () => onType({ [key]: to });
  };
  return (
    <SidePanel name="How it is set" onClose={onClose}>
      <section aria-label="Size" className="mb-7">
        <Stepper
          first
          name="Letters"
          says={`${type.size}`}
          onLess={step("size", -1, SIZES.least, SIZES.most)}
          onMore={step("size", 1, SIZES.least, SIZES.most)}
        />
        <Stepper
          name="Between lines"
          says={(type.leading / 10).toFixed(1)}
          onLess={step("leading", -1, LEADINGS.least, LEADINGS.most)}
          onMore={step("leading", 1, LEADINGS.least, LEADINGS.most)}
        />
        <Stepper
          name="Line length"
          says={`${type.measure}`}
          onLess={step("measure", -MEASURES.step, MEASURES.least, MEASURES.most)}
          onMore={step("measure", MEASURES.step, MEASURES.least, MEASURES.most)}
        />
      </section>
      <Group name="Face">
        {(Object.keys(FACES) as Face[]).map((f) => (
          <Choice key={f} on={faceOf(type) === f} onClick={() => onType({ face: f })}>
            <span className="text-[17px]" style={{ fontFamily: FACES[f].family }}>
              {FACES[f].name}
            </span>
          </Choice>
        ))}
      </Group>
      <section role="radiogroup" aria-label="Paper" className="mb-7">
        <h3 className="label mb-3">Paper</h3>
        <div className="grid grid-cols-4 gap-2.5">
          {PAPERS.map(([p, name]) => {
            const on = paperOf(type) === p;
            return (
              <button
                key={p}
                type="button"
                role="radio"
                aria-checked={on}
                onClick={() => onType({ paper: p })}
                className={`text-[12px] ${on ? "text-ink" : "text-ink-muted hover:text-ink"}`}
              >
                <span
                  aria-hidden
                  data-paper={p}
                  className={`paper mb-1.5 grid h-14 place-items-center rounded-sm border text-[19px] ${on ? "border-ink" : "border-line-strong"}`}
                  style={{ fontFamily: FACES[faceOf(type)].family }}
                >
                  Aa
                </span>
                {name}
              </button>
            );
          })}
        </div>
      </section>
      <Group name="Pages">
        {COLUMNS.map(([c, name]) => (
          <Choice key={c} on={type.pages === c} onClick={() => onType({ pages: c })}>
            {name}
          </Choice>
        ))}
      </Group>
      <Toggle label="Straight right edge" checked={type.justified} onChange={(justified) => onType({ justified })} />
      <button type="button" className="label mt-6 self-start hover:text-ink" onClick={onKeys}>
        Keys and buttons
      </button>
    </SidePanel>
  );
}
