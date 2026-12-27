import { useState, type ReactNode } from "react";
import type { BookView } from "@/lib/ipc";
import { timeLeft } from "./acts";
import { markAt } from "./Contents";
import { pageAddress, type Source } from "./PageImage";
import { shape, type Size } from "./spreads";
import type { Spot } from "./turner";

/** What is said over a page while it is asked for: where back goes and what this is, above; how far in it is, below. */

export function TopBar({ to, book, onBack, children }: { to: string; book: BookView; onBack: () => void; children: ReactNode }) {
  return (
    <div data-reader-chrome data-bar data-tauri-drag-region className="absolute inset-x-3 top-3 z-10 flex h-12 items-center gap-4 rounded-sm bg-surface pr-2 pl-3">
      <button type="button" onClick={onBack} aria-label={`Back to ${to}`} className="grid h-8 w-8 shrink-0 place-items-center text-ink-muted hover:text-ink">
        <svg width="16" height="16" viewBox="0 0 16 16" fill="none" aria-hidden>
          <path d="M10 3L5 8l5 5" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" />
        </svg>
      </button>
      <span data-tauri-drag-region className="shrink-0 truncate font-serif text-[21px] text-ink">
        {book.title}
      </span>
      {book.name !== book.title && (
        <span data-tauri-drag-region className="truncate text-[13px] text-ink-muted">
          {book.name}
        </span>
      )}
      <span data-tauri-drag-region className="flex-1 self-stretch" />
      {children}
    </div>
  );
}

export function BarButton({ name, onClick, children }: { name: string; onClick: () => void; children?: ReactNode }) {
  return (
    <button type="button" onClick={onClick} aria-label={children ? name : undefined} className="flex h-8 shrink-0 items-center rounded-sm px-2.5 text-[13px] text-ink-muted hover:bg-raised hover:text-ink">
      {children ?? name}
    </button>
  );
}

/** "Page 12", "Pages 12 and 13": as a person counts them. */
export function pagesSaid(spot: Spot): string {
  return spot.to > spot.at ? `Pages ${spot.at + 1}–${spot.to + 1} of ${spot.of}` : `Page ${spot.at + 1} of ${spot.of}`;
}

const percent = (at: number, of: number) => `${Math.min(100, Math.round((at / Math.max(1, of)) * 100))}%`;

export function BottomBar({
  book,
  from,
  sizes,
  spot,
  rightToLeft,
  onGo,
  children,
}: {
  book: BookView;
  from: Source;
  sizes: Size[];
  spot: Spot;
  rightToLeft: boolean;
  onGo: (at: number, done: boolean) => void;
  children?: ReactNode;
}) {
  const words = book.pages === 0;
  const most = words ? Math.max(1, book.chars - 1) : Math.max(1, spot.of - 1);
  // Where the pointer is on the line, as a place in the book.
  const [over, setOver] = useState<{ at: number; x: number } | null>(null);
  const mark = book.marks[markAt(book.marks, spot.at)];
  const next = book.marks.find((m) => m.at > spot.at);
  const left = words ? timeLeft((next?.at ?? book.chars) - spot.at) : null;
  const overMark = over && book.marks[markAt(book.marks, over.at)];
  return (
    <div data-reader-chrome data-bar className="absolute inset-x-3 bottom-3 z-10 rounded-sm bg-surface px-4 pt-3 pb-2.5">
      <div
        className={`relative ${rightToLeft ? "-scale-x-100" : ""}`}
        onPointerMove={(e) => {
          const box = e.currentTarget.getBoundingClientRect();
          const along = Math.min(1, Math.max(0, (e.clientX - box.left) / Math.max(1, box.width)));
          setOver({ at: Math.round((rightToLeft ? 1 - along : along) * most), x: rightToLeft ? 1 - along : along });
        }}
        onPointerLeave={() => setOver(null)}
      >
        <input
          type="range"
          aria-label="Place in the book"
          aria-valuetext={words ? percent(spot.at, spot.of) : pagesSaid(spot)}
          min={0}
          max={most}
          value={Math.min(most, spot.to >= spot.of - 1 ? most : spot.at)}
          onChange={(e) => onGo(Number(e.target.value), false)}
          onPointerUp={(e) => onGo(Number(e.currentTarget.value), true)}
          className="sinephile-range block h-4 w-full cursor-pointer appearance-none bg-transparent"
          style={{ ["--pct" as string]: `${(Math.min(most, spot.at) / most) * 100}%` }}
        />
        {over && (
          <div
            aria-hidden
            className={`pointer-events-none absolute bottom-7 -translate-x-1/2 rounded-sm border border-line bg-overlay p-1.5 text-center text-[12px] text-ink ${rightToLeft ? "-scale-x-100" : ""}`}
            style={{ left: `clamp(64px, ${over.x * 100}%, calc(100% - 64px))` }}
          >
            {!words && (
              <img
                src={pageAddress(from, over.at, 160, sizes[over.at]?.width ?? 0)}
                alt=""
                className="mb-1 block w-[108px] bg-surface object-contain"
                style={{ aspectRatio: shape(sizes[over.at]) }}
              />
            )}
            {overMark && <span className="block max-w-[220px] truncate">{overMark.title}</span>}
            {words ? percent(over.at, spot.of) : over.at + 1}
          </div>
        )}
      </div>
      <div className="mt-1.5 flex items-center gap-4 text-[12.5px] text-ink-muted">
        <span className="shrink-0 text-ink">{words ? percent(spot.at, spot.of) : pagesSaid(spot)}</span>
        {mark && <span className="truncate">{mark.title}</span>}
        {left && <span className="shrink-0 text-ink-faint">{left}{next ? " in this chapter" : ""}</span>}
        <span className="flex-1" />
        {children}
      </div>
    </div>
  );
}

/** Beneath the words, on their own paper: where this is, for when the bars are away. */
export function Foot({ book, spot }: { book: BookView; spot: Spot }) {
  const mark = book.marks[markAt(book.marks, spot.at)];
  return (
    <div className="pointer-events-none absolute inset-x-0 bottom-0 flex justify-between px-10 pb-5 text-[11.5px]" style={{ color: "var(--sheet-faint)" }}>
      <span className="truncate pr-8">{mark?.title ?? book.title}</span>
      <span className="shrink-0">{percent(spot.at, spot.of)}</span>
    </div>
  );
}
