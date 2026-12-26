import { useEffect, useRef, useState } from "react";

/** Where a book's pages are. */
export interface Source {
  address: string;
  /** Drawn anew at whatever size is asked for (a PDF). */
  drawn: boolean;
}

/**
 * The address of a page `width` of the screen's pixels wide, `own` pixels wide itself. A picture is asked for as it is,
 * by one address whatever its size on the screen, so that it is fetched and decoded once; only one far larger than it
 * is seen is asked for smaller (`serve` in commands/reading.rs reduces below a third). In steps, so that dragging a
 * window's edge does not ask for a hundred sizes.
 */
export function pageAddress(from: Source, page: number, width: number, own: number): string {
  const step = Math.ceil(width / 256) * 256;
  return from.drawn || step * 3 < own ? `${from.address}${page}?w=${step}` : `${from.address}${page}`;
}

/**
 * One page's picture. Asked for again at another size (a PDF looked at closer, a window made larger), the one there is
 * stays until the new one is ready to be painted, so a page never goes blank under the reader.
 */
export function PageImage({
  from,
  page,
  width,
  own,
  className = "",
  ahead = false,
  onBroken,
}: {
  from: Source;
  page: number;
  /** How wide it is drawn, in the screen's own pixels. Not known yet: nothing is asked for. */
  width: number;
  /** How wide the picture itself is; 0 when that is not known yet. */
  own: number;
  className?: string;
  /** Made ready before it is seen, so that turning to it shows it at once. */
  ahead?: boolean;
  onBroken?: ((page: number) => void) | undefined;
}) {
  const wanted = width > 0 ? pageAddress(from, page, width, own) : null;
  const [src, setSrc] = useState<string | null>(null);
  const [broken, setBroken] = useState(false);
  const tell = useRef(onBroken);
  tell.current = onBroken;
  useEffect(() => {
    if (!wanted || wanted === src) return;
    if (src === null) {
      setSrc(wanted);
      return;
    }
    let live = true;
    const next = new Image();
    next.src = wanted;
    next.decode().then(
      () => live && setSrc(wanted),
      () => {},
    );
    return () => {
      live = false;
    };
  }, [wanted, src]);
  if (broken) {
    return (
      <span className={`grid place-items-center bg-surface ${className}`}>
        <span className="label">This page is damaged</span>
      </span>
    );
  }
  if (src === null) return <span className={className} />;
  return (
    <img
      src={src}
      alt={`Page ${page + 1}`}
      draggable={false}
      // Painted with the frame it is turned to in, and not a moment after an empty one: it was decoded as it came.
      decoding={ahead ? "sync" : "async"}
      onLoad={(e) => ahead && void e.currentTarget.decode().catch(() => {})}
      className={className}
      onError={() => {
        setBroken(true);
        tell.current?.(page);
      }}
    />
  );
}
