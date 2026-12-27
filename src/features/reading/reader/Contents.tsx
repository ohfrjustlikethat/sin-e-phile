import type { BookView } from "@/lib/ipc";
import { pageAddress, type Source } from "./PageImage";
import { shape, type Size } from "./spreads";
import { SidePanel } from "./SidePanel";

/** What is in the book: its chapters where it names them, and every page of a book of pictures. */
export function Contents({
  book,
  from,
  sizes,
  rightToLeft,
  at,
  onGo,
  onClose,
}: {
  book: BookView;
  from: Source;
  sizes: Size[];
  rightToLeft: boolean;
  /** The page or the character being read. */
  at: number;
  onGo: (at: number) => void;
  onClose: () => void;
}) {
  const marks = book.marks;
  const now = markAt(marks, at);
  return (
    <SidePanel name="In this book" onClose={onClose}>
      {marks.length > 0 && (
        <ol className="mb-7">
          {marks.map((m, i) => (
            <li key={i}>
              <button
                type="button"
                data-first={i === now || undefined}
                aria-current={i === now || undefined}
                onClick={() => onGo(m.at)}
                style={{ paddingLeft: 12 + m.deep * 16 }}
                className={`flex w-full items-baseline justify-between gap-4 border-l-[3px] py-[7px] text-left text-[14px] ${
                  i === now ? "border-oxblood-bright text-ink" : "border-transparent text-ink-muted hover:text-ink"
                }`}
              >
                <span className="line-clamp-2">{m.title}</span>
                <span className="shrink-0 text-[12px] text-ink-faint">
                  {book.pages > 0 ? m.at + 1 : `${Math.round((m.at / Math.max(1, book.chars)) * 100)}%`}
                </span>
              </button>
            </li>
          ))}
        </ol>
      )}
      {marks.length === 0 && book.pages === 0 && (
        <p className="text-[14px] text-ink-muted">This book has no list of what is in it.</p>
      )}
      {book.pages > 0 && (
        <section aria-label="Pages">
          {marks.length > 0 && <h3 className="label mb-3">Pages</h3>}
          <ol className={`grid grid-cols-4 gap-x-2.5 gap-y-3 ${rightToLeft ? "[direction:rtl]" : ""}`}>
            {sizes.map((size, i) => (
              <li key={i} className={shape(size) > 1 ? "col-span-2" : ""}>
                <button
                  type="button"
                  data-first={(marks.length === 0 && i === at) || undefined}
                  aria-label={`Page ${i + 1}`}
                  aria-current={i === at || undefined}
                  onClick={() => onGo(i)}
                  className={`block w-full text-[11px] ${i === at ? "text-ink" : "text-ink-faint hover:text-ink"}`}
                >
                  <span
                    className={`mb-1 block w-full overflow-hidden border bg-surface ${i === at ? "border-ink" : "border-line-subtle"}`}
                    style={{ aspectRatio: shape(size) }}
                  >
                    <img
                      src={pageAddress(from, i, 160, size.width)}
                      alt=""
                      loading="lazy"
                      decoding="async"
                      className="block h-full w-full object-cover"
                    />
                  </span>
                  {i + 1}
                </button>
              </li>
            ))}
          </ol>
        </section>
      )}
    </SidePanel>
  );
}

/** The last thing in the contents that begins at or before a place; -1 before the first. */
export function markAt(marks: readonly { at: number }[], at: number): number {
  let found = -1;
  marks.forEach((m, i) => {
    if (m.at <= at) found = i;
  });
  return found;
}
