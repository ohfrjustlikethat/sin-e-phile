import { useEffect, useRef, type ReactNode } from "react";
import { useUi } from "@/lib/store";

/** A panel over the reader, from the right: what is in the book, or how it is shown. The app's Back closes it. */
export function SidePanel({ name, onClose, children }: { name: string; onClose: () => void; children: ReactNode }) {
  const box = useRef<HTMLDivElement>(null);
  const close = useRef(onClose);
  close.current = onClose;
  useEffect(() => {
    useUi.setState({ panelBack: () => close.current() });
    const first =
      box.current?.querySelector<HTMLElement>("[data-first]") ?? box.current?.querySelector<HTMLElement>("button");
    first?.focus({ preventScroll: true });
    first?.scrollIntoView({ block: "center" });
    return () => {
      useUi.setState({ panelBack: null });
    };
  }, []);
  return (
    <div className="absolute inset-0 z-20" onClick={(e) => e.target === e.currentTarget && onClose()}>
      <div
        ref={box}
        role="dialog"
        aria-label={name}
        data-reader-chrome
        className="absolute inset-y-0 right-0 flex w-[380px] max-w-[92%] flex-col overflow-y-auto border-l border-line bg-base px-7 pb-10"
      >
        <div className="sticky top-0 z-10 -mx-7 mb-1 flex items-baseline justify-between bg-base px-7 pt-6 pb-4">
          <h2 className="font-display text-[20px] font-extrabold tracking-[-0.03em] text-ink">{name}</h2>
          <button type="button" className="label hover:text-ink" onClick={onClose}>
            Close
          </button>
        </div>
        {children}
      </div>
    </div>
  );
}

/** One of a few choices, as a row that says whether it is the one. */
export function Choice({
  on,
  first,
  says,
  onClick,
  children,
}: {
  on: boolean;
  /** Focus begins here. */
  first?: boolean;
  says?: string | undefined;
  onClick: () => void;
  children: ReactNode;
}) {
  return (
    <button
      type="button"
      role="radio"
      aria-checked={on}
      data-first={first || undefined}
      onClick={onClick}
      className={`flex w-full items-baseline justify-between gap-4 py-[7px] text-left text-[14px] ${
        on ? "border-l-[3px] border-oxblood-bright pl-3 text-ink" : "text-ink-muted hover:text-ink"
      }`}
    >
      <span>{children}</span>
      {says && <span className="shrink-0 text-[12px] text-ink-faint">{says}</span>}
    </button>
  );
}

export function Group({ name, children }: { name: string; children: ReactNode }) {
  return (
    <section role="radiogroup" aria-label={name} className="mb-7">
      <h3 className="label mb-2">{name}</h3>
      {children}
    </section>
  );
}

/** A number changed a step at a time: two buttons, which a pad presses as easily as a mouse. */
export function Stepper({
  name,
  says,
  onLess,
  onMore,
  first,
}: {
  name: string;
  says: string;
  /** Absent at its end. */
  onLess: (() => void) | undefined;
  onMore: (() => void) | undefined;
  first?: boolean;
}) {
  // Not disabled at an end: the button under the thumb would lose the focus as it got there.
  const button = "grid h-9 w-11 place-items-center rounded-sm border border-line-interactive text-[17px] text-ink hover:bg-raised";
  return (
    <div className="flex items-center justify-between py-1.5">
      <span className="text-[14px] text-ink-muted">{name}</span>
      <span className="flex items-center gap-3">
        <button type="button" data-first={first || undefined} aria-label={`${name}: less`} aria-disabled={!onLess} onClick={() => onLess?.()} className={`${button} ${onLess ? "" : "opacity-45"}`}>
          −
        </button>
        <span className="w-14 text-center text-[13px] text-ink">{says}</span>
        <button type="button" aria-label={`${name}: more`} aria-disabled={!onMore} onClick={() => onMore?.()} className={`${button} ${onMore ? "" : "opacity-45"}`}>
          +
        </button>
      </span>
    </div>
  );
}
