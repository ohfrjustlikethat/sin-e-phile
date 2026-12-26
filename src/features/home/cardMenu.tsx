import { useEffect, useRef, useState, type ReactNode, type RefObject } from "react";

/**
 * A card's menu, whatever the card is of: X on a pad, the context-menu key or Shift+F10 on a keyboard, a right click
 * with a mouse. Focus goes into it and comes back to the card, and Back closes it and nothing else.
 */
export function useCardMenu(box: RefObject<HTMLElement | null>) {
  const [open, setOpen] = useState(false);
  const panel = useRef<HTMLDivElement>(null);
  const refocus = () =>
    requestAnimationFrame(() => box.current?.querySelector<HTMLElement>("[data-focus-tile]")?.focus());

  // Focus follows what is on screen: into the menu.
  useEffect(() => {
    if (open) panel.current?.querySelector<HTMLElement>("input, button")?.focus();
  }, [open]);

  // B on a pad arrives at the window, not at the menu: close the menu, and keep Back from also
  // leaving the page beneath it.
  useEffect(() => {
    if (!open) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== "Escape") return;
      e.preventDefault();
      setOpen(false);
      requestAnimationFrame(() => box.current?.querySelector<HTMLElement>("[data-focus-tile]")?.focus());
    };
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  }, [open, box]);

  /** For the element that holds the card and its menu. */
  const holds = {
    onKeyDown: (e: React.KeyboardEvent) => {
      if (open && e.key === "Escape") {
        e.preventDefault();
        setOpen(false);
        refocus();
      } else if (!open && (e.key === "ContextMenu" || (e.shiftKey && e.key === "F10"))) {
        e.preventDefault();
        setOpen(true);
      }
    },
    onContextMenu: (e: React.MouseEvent) => {
      e.preventDefault();
      setOpen(true);
    },
  };
  return { open, setOpen, panel, refocus, holds };
}

export const MENU_ITEM = "px-3 py-2 text-left font-ui text-[13px] text-ink hover:bg-raised focus-visible:bg-raised";

export function CardMenu({ title, panel, children }: { title: string; panel: RefObject<HTMLDivElement | null>; children: ReactNode }) {
  return (
    <div
      ref={panel}
      role="dialog"
      aria-label={`${title}: options`}
      className="absolute left-2 right-2 top-2 z-40 flex flex-col rounded-sm border border-line bg-overlay py-1.5"
    >
      {children}
    </div>
  );
}
