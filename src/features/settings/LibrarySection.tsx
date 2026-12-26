import { useEffect, useRef, useState } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { toast } from "@/lib/toast";
import { Button, Input } from "@/design-system";
import { onEvent } from "@/lib/events";
import { commands, type LibraryFolderView, type LibraryScanEvent } from "@/lib/ipc";
import { useUi } from "@/lib/store";
import { SETTINGS_HEADING } from "./heading";
import { LibraryHealth } from "./LibraryHealth";

/**
 * Settings → Library — SPEC.md Phase 12.
 *
 * The folders the app looks in, how many films and episodes each holds, and a scan's
 * progress as it happens. A folder is chosen with Windows' own picker, or typed — the
 * picker cannot be driven with a controller, and the TV keyboard can fill the field.
 * Changes in a folder are picked up as they happen; Rescan is for the impatient.
 */

async function ok<T>(p: Promise<{ status: "ok"; data: T } | { status: "error"; error: string }>) {
  const r = await p;
  if (r.status === "error") throw new Error(r.error);
  return r.data;
}

const KEY = ["library-folders"];
const REVIEW = ["library-review-count"];

/** "D:\Media\Films\" -> "Films"; a drive alone stays as it is ("E:\"). */
export function folderName(path: string): string {
  const parts = path.split(/[\\/]+/).filter(Boolean);
  return parts.length > 1 ? parts[parts.length - 1]! : path;
}

/** "Identifying 120 of 900", "Looking… 3,400 files so far". */
/**
 * Phase 21: whether a folder is watched, in words. Watched, new files appear as they arrive; not, they are found at
 * each launch and on Rescan. `now` and `lastChange` are seconds since 1970.
 */
export function watchLine(
  f: Pick<LibraryFolderView, "watching" | "watch_error" | "reachable" | "last_change">,
  now: number,
): string | null {
  if (!f.reachable) return null; // the drive line says it all
  if (!f.watching) {
    return f.watch_error
      ? "Not watched (Windows does not report changes here): new files are found at each launch, and on Rescan."
      : null; // not watched yet: its first scan has not finished
  }
  if (f.last_change === null) return "Watched: new files appear as they arrive.";
  const mins = Math.max(0, Math.round((now - f.last_change) / 60));
  const ago = mins < 1 ? "just now" : mins < 60 ? `${mins} min ago` : `${Math.round(mins / 60)} h ago`;
  return `Watched: new files appear as they arrive. Last change ${ago}.`;
}

export function scanLine(e: LibraryScanEvent | undefined): string | null {
  if (!e) return null;
  switch (e.phase) {
    case "walking":
      return `Looking… ${e.done.toLocaleString()} files so far`;
    case "identifying":
      return `Identifying ${e.done.toLocaleString()} of ${e.total.toLocaleString()}`;
    case "failed":
      return "The scan stopped. Rescan to try again.";
    case "waiting":
      return "Waiting for the catalogue: its films are matched as soon as it is ready.";
    default:
      return null;
  }
}

export function LibrarySection() {
  const client = useQueryClient();
  const folders = useQuery({ queryKey: KEY, queryFn: () => ok(commands.libraryFolders()) });
  const review = useQuery({ queryKey: REVIEW, queryFn: () => ok(commands.libraryReviewCount()) });
  const [progress, setProgress] = useState<Record<number, LibraryScanEvent>>({});
  const [typed, setTyped] = useState("");
  const [error, setError] = useState<string | null>(null);
  const setReviewOpen = useUi((s) => s.setReviewOpen);
  // Folders just added: each says "Added ✓", and its first scan's result is said in a toast (Phase 16, the author:
  // "adding local library feels like you did nothing").
  const [added, setAdded] = useState<Set<number>>(new Set());
  const awaiting = useRef(new Set<number>());

  useEffect(() => {
    const refresh = () => {
      void client.invalidateQueries({ queryKey: KEY });
      void client.invalidateQueries({ queryKey: REVIEW });
    };
    const scanned = onEvent<LibraryScanEvent>("library-scan", (e) => {
      setProgress((p) => ({ ...p, [e.folder_id]: e }));
      if (e.phase === "done" || e.phase === "failed") refresh();
      if (!awaiting.current.has(e.folder_id)) return;
      if (e.phase === "done") {
        awaiting.current.delete(e.folder_id);
        const files = `${e.files.toLocaleString()} ${e.files === 1 ? "file" : "files"} found`;
        const asked = e.asked > 0 ? `, ${e.asked.toLocaleString()} to check` : "";
        toast(`Library folder added: ${files}, ${e.accepted.toLocaleString()} recognised${asked}.`);
      } else if (e.phase === "failed") {
        awaiting.current.delete(e.folder_id);
        toast("The folder was added, but its scan stopped. Rescan it to try again.", "danger");
      } else if (e.phase === "waiting") {
        toast("Library folder added. Its films are matched as soon as the catalogue is ready.", "neutral");
      }
    });
    const changed = onEvent<number>("library-changed", refresh);
    return () => {
      scanned();
      changed();
    };
  }, [client]);

  const add = useMutation({
    mutationFn: (path: string) => ok(commands.addLibraryFolder(path)),
    onSuccess: (id) => {
      setTyped("");
      setError(null);
      awaiting.current.add(id);
      setAdded((a) => new Set(a).add(id));
      void client.invalidateQueries({ queryKey: KEY });
    },
    onError: (e) => {
      setError(e.message);
      toast(`The folder was not added: ${e.message}`, "danger");
    },
  });
  const remove = useMutation({
    mutationFn: (id: number) => ok(commands.removeLibraryFolder(id)),
    onSuccess: () => {
      void client.invalidateQueries({ queryKey: KEY });
      void client.invalidateQueries({ queryKey: REVIEW });
    },
  });
  const books = useMutation({
    mutationFn: ({ id, on }: { id: number; on: boolean }) => ok(commands.setFolderOfBooks(id, on)),
    onSuccess: () => void client.invalidateQueries({ queryKey: KEY }),
    onError: (e) => toast(`Not changed: ${e.message}`, "danger"),
  });
  const rescan = useMutation({ mutationFn: (id: number) => ok(commands.rescanLibraryFolder(id)) });

  async function choose() {
    const picked = await ok(commands.pickLibraryFolder());
    if (picked) add.mutate(picked);
  }

  const list = folders.data ?? [];
  return (
    <section className="mb-9" aria-label="Library">
      <h2 className={SETTINGS_HEADING}>Library</h2>
      <p className="mb-4 text-sm text-ink-muted">
        Folders of films, episodes, manga, comics and books on this PC. Each film is identified from its name, its
        folders and its length; anything uncertain waits for you rather than being guessed.
      </p>

      {list.length === 0 && !folders.isPending && (
        <p className="mb-4 text-sm text-ink-faint">No folders yet. Add the one your films live in.</p>
      )}
      <ul className="mb-4 flex flex-col">
        {list.map((f) => (
          <FolderRow
            key={f.id}
            folder={f}
            line={scanLine(progress[f.id])}
            added={added.has(f.id)}
            onBooks={(on) => books.mutate({ id: f.id, on })}
            onRescan={() => rescan.mutate(f.id)}
            onRemove={() => remove.mutate(f.id)}
          />
        ))}
      </ul>

      {(review.data ?? 0) > 0 && (
        // On the page's left edge with every other control, so a pad going up or down the
        // column meets it (Phase 16: at the far right, the D-pad passed it by).
        <div className="mb-5 flex flex-col items-start gap-3 rounded-sm border border-line px-4 py-3">
          <p className="text-sm text-ink">
            {review.data} {review.data === 1 ? "file needs" : "files need"} a quick check.
          </p>
          <Button variant="secondary" size="sm" onClick={() => setReviewOpen(true)}>
            Check them
          </Button>
        </div>
      )}

      <div className="flex flex-wrap items-end gap-2">
        <Button variant="secondary" onClick={() => void choose()} disabled={add.isPending}>
          Add a folder…
        </Button>
        <form
          className="flex flex-1 items-end gap-2"
          onSubmit={(e) => {
            e.preventDefault();
            if (typed.trim()) add.mutate(typed.trim());
          }}
        >
          <Input
            label="Or type its path"
            value={typed}
            onChange={(e) => setTyped(e.target.value)}
            placeholder="D:\Films"
            className="flex-1"
          />
          <Button type="submit" variant="ghost" disabled={!typed.trim() || add.isPending}>
            Add
          </Button>
        </form>
      </div>
      {error && <p className="mt-2 text-sm text-danger">{error}</p>}
      {list.length > 0 && <LibraryHealth />}
    </section>
  );
}

function FolderRow(p: {
  folder: LibraryFolderView;
  line: string | null;
  added?: boolean;
  onBooks: (on: boolean) => void;
  onRescan: () => void;
  onRemove: () => void;
}) {
  const { folder } = p;
  // Appendix F, I28: a drive not connected keeps its films; it is said, not counted as gone.
  const status =
    p.line ??
    (folder.reachable
      ? `${folder.files.toLocaleString()} ${folder.files === 1 ? "file" : "files"}`
      : `Drive not connected: its ${folder.files.toLocaleString()} ${folder.files === 1 ? "file stays" : "files stay"} in your library`);
  return (
    <li className="flex items-center justify-between gap-4 border-t border-line-subtle py-3">
      <div className="min-w-0">
        {/* The folder's own name first: a long path truncated at the end hides it. */}
        <p className="truncate text-sm text-ink">
          {folderName(folder.path)}
          {p.added && <span className="ml-3 text-[12px] text-success">Added ✓</span>}
        </p>
        <p className="truncate text-xs text-ink-faint" title={folder.path}>
          {folder.path}
        </p>
        <p className="mt-0.5 text-xs text-ink-muted" aria-live="polite">
          {status}
        </p>
        {!p.line && watchLine(folder, Date.now() / 1000) && (
          <p className="mt-0.5 text-xs text-ink-faint">{watchLine(folder, Date.now() / 1000)}</p>
        )}
        {folder.reading && (
          <p className="mt-0.5 text-xs text-ink-faint">A folder of books: PDFs and folders of pictures in it are read too.</p>
        )}
      </div>
      <div className="flex shrink-0 gap-1">
        <Button
          variant="ghost"
          size="sm"
          aria-pressed={folder.reading}
          onClick={() => p.onBooks(!folder.reading)}
          aria-label={`${folder.path} is a folder of books`}
        >
          {folder.reading ? "Folder of books ✓" : "Folder of books"}
        </Button>
        <Button variant="ghost" size="sm" onClick={p.onRescan} aria-label={`Rescan ${folder.path}`}>
          Rescan
        </Button>
        <Button variant="ghost" size="sm" onClick={p.onRemove} aria-label={`Remove ${folder.path}`}>
          Remove
        </Button>
      </div>
    </li>
  );
}
