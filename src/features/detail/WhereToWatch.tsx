import { useMutation, useQuery } from "@tanstack/react-query";
import { commands } from "@/lib/ipc";

/**
 * Where else this can be watched (ADR-0069): the services showing it in this country, from TMDB with the profile's own
 * key, and any page one of the person's own add-ons names. Each opens in the browser. Nothing here without either,
 * which is how the app comes. Asked once the sources have answered (`ready`): the same add-ons are asked by both, and
 * one answer serves the two. TMDB's list is JustWatch's, and its terms ask that it be named.
 */
export function WhereToWatch({ id, ready }: { id: number; ready: boolean }) {
  const places = useQuery({
    queryKey: ["elsewhere", id],
    enabled: ready,
    staleTime: 60 * 60 * 1000,
    queryFn: async () => {
      const r = await commands.titleElsewhere(id);
      if (r.status === "error") throw new Error(r.error);
      return r.data;
    },
  });
  const open = useMutation({
    mutationFn: async (url: string) => {
      const r = await commands.openElsewhere(url);
      if (r.status === "error") throw new Error(r.error);
    },
  });
  if (!places.data?.length) return null;
  return (
    <section className="mt-10 max-w-[560px]" aria-label="Where to watch">
      <h2 className="label border-t border-line-strong pt-3">Where to watch</h2>
      <ul className="mt-2">
        {places.data.map((p) => (
          <li key={`${p.name} ${p.url}`}>
            <button
              type="button"
              className="flex min-h-11 w-full items-baseline justify-between gap-6 py-2 text-left text-[15px] text-ink hover:underline"
              onClick={() => open.mutate(p.url)}
            >
              <span className="min-w-0 truncate">{p.name}</span>
              <span className="shrink-0 text-[13px] text-ink-muted">{p.terms}</span>
            </button>
          </li>
        ))}
      </ul>
      <p className="mt-1 text-[13px] text-ink-faint" role="status">
        {open.isError
          ? open.error.message
          : `${places.data.some((p) => p.by) ? "Listed by JustWatch, through TMDB. " : ""}Opens in your browser.`}
      </p>
    </section>
  );
}
