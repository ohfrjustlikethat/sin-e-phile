import { useEffect, useRef, useState } from "react";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { Button } from "@/design-system";
import { commands, type SearchHit } from "@/lib/ipc";
import { toast } from "@/lib/toast";
import { useUi } from "@/lib/store";

/**
 * "Wrong film? Fix the match" on a title's page (Appendix F, I23): the files on this PC taken to be this title, and a
 * search for the one they are. Choosing it settles every file at once (`resolve_review`, the same answer the review
 * queue gives, remembered for files named the same way), and opens the right title's page.
 */
export function FixMatch({ id, title }: { id: number; title: string }) {
  const [open, setOpen] = useState(false);
  const [text, setText] = useState("");
  const [hits, setHits] = useState<SearchHit[]>([]);
  const field = useRef<HTMLInputElement>(null);
  const client = useQueryClient();
  const files = useQuery({
    queryKey: ["title-files", id],
    queryFn: async () => {
      const r = await commands.titleFiles(id);
      return r.status === "ok" ? r.data : [];
    },
  });
  useEffect(() => {
    if (open) field.current?.focus();
  }, [open]);
  useEffect(() => {
    const words = text.trim();
    if (words.length < 2) {
      setHits([]);
      return;
    }
    let live = true;
    void commands.search(words, 8).then((r) => {
      if (live && r.status === "ok") setHits(r.data.hits.filter((h) => h.id !== id));
    });
    return () => {
      live = false;
    };
  }, [text, id]);

  if (!files.data || files.data.length === 0) return null;
  const choose = async (hit: SearchHit) => {
    for (const f of files.data) await commands.resolveReview(f.file_id, hit.id);
    for (const key of [["title-files"], ["library-ids"], ["browse"], ["home"], ["item"]]) {
      void client.invalidateQueries({ queryKey: key });
    }
    toast(`Matched to ${hit.title}${hit.year ? ` (${hit.year})` : ""}`, "neutral");
    setOpen(false);
    useUi.getState().openDetail(hit.id);
  };
  return (
    <section aria-label="Fix the match" className="mt-12">
      {!open ? (
        <button type="button" className="label hover:text-ink" onClick={() => setOpen(true)}>
          {files.data.length === 1 ? "A file on this PC" : `${files.data.length} files on this PC`} · wrong {title}?
          Fix the match
        </button>
      ) : (
        <div className="max-w-[640px] border-t border-line-strong pt-3">
          <h2 className="label mb-3">Which title are these?</h2>
          <ul className="mb-4 text-[13px] text-ink-faint">
            {files.data.map((f) => (
              <li key={f.file_id} className="truncate">
                {f.name}
              </li>
            ))}
          </ul>
          <input
            ref={field}
            type="text"
            value={text}
            onChange={(e) => setText(e.target.value)}
            placeholder="Search for the right title"
            aria-label="Search for the right title"
            className="h-[38px] w-full rounded-sm border border-line-interactive bg-transparent px-3 text-[14px] text-ink placeholder:text-ink-faint"
          />
          <ul aria-label="Titles it could be" className="mt-2">
            {hits.map((h) => (
              <li key={h.id}>
                <button
                  type="button"
                  className="w-full py-2 text-left text-[14px] text-ink-muted hover:text-ink"
                  onClick={() => void choose(h)}
                >
                  {h.title}
                  {h.year ? <span className="text-ink-faint"> · {h.year}</span> : null}
                  {h.made_by ? <span className="text-ink-faint"> · {h.made_by}</span> : null}
                </button>
              </li>
            ))}
          </ul>
          <Button variant="ghost" size="sm" onClick={() => setOpen(false)}>
            Cancel
          </Button>
        </div>
      )}
    </section>
  );
}
