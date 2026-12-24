/**
 * Live Channels before they exist (Phase 19, E7; ADR-0058 kept the tab, I78 declined): not a placeholder card but the
 * page itself, honest about what is not built — what it will hold, how a person will fill it (their own playlist and
 * guide; none ships, SPEC.md §2.1), and the guide's shape drawn in the design's own rules, empty.
 */

const COLUMNS = ["Now", "Next", "Later"];
const ROWS = 5;

export function LiveScreen() {
  return (
    <section aria-label="Live Channels" className="grid" style={{ gridTemplateColumns: "var(--index-col) 1fr" }}>
      <div className="border-r border-line-subtle" />
      <div className="min-w-0 pt-10 pr-14 pl-8 pb-24">
        <h1 className="font-display text-[40px] font-extrabold leading-none tracking-[-0.04em] text-ink">Live Channels</h1>
        <p className="label mt-4">Not built yet: it arrives in a later version (Phase 25 of the plan)</p>
        <div className="mt-8 grid max-w-[1100px] gap-10" style={{ gridTemplateColumns: "minmax(0, 1fr) minmax(0, 1.4fr)" }}>
          <div className="text-[15px] leading-relaxed text-ink-muted">
            <p>
              Live television from a playlist you supply: an M3U address from a service you subscribe to, and its programme
              guide (XMLTV). sin-e-phile ships with none and suggests none.
            </p>
            <p className="mt-4">
              The guide will sit here, a channel a row and the hours across, with what is on now first; switching channel
              will take under three seconds, by pad as by keyboard.
            </p>
          </div>
          {/* The guide's shape, empty: hairlines and its column names, nothing pretending to be a channel. */}
          <div aria-hidden className="border-t border-line-strong">
            <div className="grid grid-cols-[120px_repeat(3,minmax(0,1fr))] border-b border-line">
              <span className="label py-2.5">Channel</span>
              {COLUMNS.map((c) => (
                <span key={c} className="label border-l border-line-subtle py-2.5 pl-3">
                  {c}
                </span>
              ))}
            </div>
            {Array.from({ length: ROWS }, (_, r) => (
              <div key={r} className="grid h-12 grid-cols-[120px_repeat(3,minmax(0,1fr))] border-b border-line-subtle">
                <span className="font-mono text-[11px] leading-[48px] text-ink-faint">{String(r + 1).padStart(3, "0")}</span>
                {COLUMNS.map((c) => (
                  <span key={c} className="border-l border-line-subtle" />
                ))}
              </div>
            ))}
          </div>
        </div>
      </div>
    </section>
  );
}
