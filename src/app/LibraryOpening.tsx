import { useEffect, useState } from "react";
import { commands } from "@/lib/ipc";

/** Longer than opening ever takes when there is nothing to change in it. */
const A_MOMENT = 1500;

/**
 * The library is opened after the window is, and every question waits for it (`sinephile_desktop::held`). Nearly always
 * that is a few milliseconds; after an update that changes how it is kept it can be a minute on a slow disk, and then
 * this says so. If it cannot be opened at all, it says why.
 */
export function LibraryOpening() {
  const [slow, setSlow] = useState(false);
  const [answer, setAnswer] = useState<{ why: string | null } | null>(null);
  useEffect(() => {
    // Not in the shell (a browser, a design review): there is no library to wait for.
    if (!("__TAURI_INTERNALS__" in window)) return;
    const timer = setTimeout(() => setSlow(true), A_MOMENT);
    commands
      .libraryOpen()
      .then((r) => setAnswer({ why: r.status === "ok" ? null : r.error }))
      .catch(() => setAnswer({ why: null }));
    return () => clearTimeout(timer);
  }, []);
  if (answer ? answer.why === null : !slow) return null;
  return (
    <section
      role="status"
      aria-label="Your library"
      className="mx-16 mt-6 rounded-sm border border-line bg-surface px-5 py-4 text-[14px] leading-relaxed text-ink-muted"
    >
      {answer ? (
        <p>
          <span className="text-ink">Your library could not be opened.</span> {sentence(answer.why ?? "")} Close any other
          copy of sin·e·phile, then start it again.
        </p>
      ) : (
        <p>
          <span className="text-ink">Getting your library ready.</span> After an update this can take a minute.
        </p>
      )}
    </section>
  );
}

/** Said as a sentence, whatever the system wrote. */
const sentence = (why: string) => `${why.charAt(0).toUpperCase()}${why.slice(1).replace(/[.\s]+$/, "")}.`;
