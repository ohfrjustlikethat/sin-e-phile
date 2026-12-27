import { useEffect } from "react";
import { keepPreviousData, useQuery, useQueryClient } from "@tanstack/react-query";
import { commands, type WorkForm, type WorkPart } from "@/lib/ipc";
import { onEvent } from "@/lib/events";
import { useUi, type WorkFilter } from "@/lib/store";

/** What the Reading screens ask for, in one place, so that a change anywhere refreshes all of it. */

export async function ok<T>(p: Promise<{ status: "ok"; data: T } | { status: "error"; error: string }>) {
  const r = await p;
  if (r.status === "error") throw new Error(r.error);
  return r.data;
}

export const READING = ["reading"] as const;

/**
 * Read everything of Reading's again when the backend says that something changed. For the whole app, once: while a book
 * is open no page is there to hear that a chapter was finished, and each would come back as it was.
 */
export function useReadingChanges() {
  const client = useQueryClient();
  useEffect(() => {
    let queued = 0;
    const off = onEvent("reading-changed", () => {
      window.clearTimeout(queued);
      queued = window.setTimeout(() => void client.invalidateQueries({ queryKey: READING }), 250);
    });
    return () => {
      window.clearTimeout(queued);
      off();
    };
  }, [client]);
}

export const useReadingHome = () =>
  useQuery({
    queryKey: [...READING, "home"],
    queryFn: () => ok(commands.readingHome()),
    // While the list of works is being asked for, what there is grows.
    refetchInterval: (q) => (q.state.data?.asking ? 15_000 : false),
  });

/** What Home shows of reading: nothing, for somebody who reads nothing. */
export const useReadingOnHome = () =>
  useQuery({ queryKey: [...READING, "on-home"], queryFn: () => ok(commands.readingOnHome()), retry: false });

const FIVE_MINUTES = 5 * 60_000;

/** What a film or a show was made from. */
export const useMadeFrom = (id: number) =>
  useQuery({ queryKey: [...READING, "made-from", id], queryFn: () => ok(commands.madeFrom(id)), staleTime: FIVE_MINUTES, retry: false });

/** What is like a title, to watch and to read. Not under READING: it takes a while, and nothing read here changes it. */
export const useLikeIt = (id: number, enabled = true) =>
  useQuery({ queryKey: ["like-it", id], queryFn: () => ok(commands.likeIt(id)), staleTime: FIVE_MINUTES, retry: false, enabled });

/** The parts the person's own sources have of a work, among those that are here. */
export const useFromSources = (id: number) =>
  useQuery({ queryKey: [...READING, "from-sources", id], queryFn: () => ok(commands.fromSources(id, null)), staleTime: FIVE_MINUTES, retry: false });

/** A part's id. One that only a source has gets one the first time anything is done with it. */
export const idOf = async (work: number, part: WorkPart): Promise<number> =>
  part.id > 0 ? part.id : ok(
        commands.takePart(work, {
          name: part.name,
          volume: part.volume,
          chapter: part.chapter,
          read: part.standing === "finished",
        }),
      );

/** How many works are on a page of the list (`A_PAGE` in commands/reading.rs). */
export const A_PAGE = 60;

export const useWorks = (filter: WorkFilter, letter: string | null) =>
  useQuery({
    queryKey: [...READING, "works", filter, letter],
    queryFn: () => ok(commands.browseWorks({ ...filter, letter })),
    placeholderData: keepPreviousData,
  });

export const useWork = (id: number) => useQuery({ queryKey: [...READING, "work", id], queryFn: () => ok(commands.work(id)) });

/** What a work is called on its card. */
export const FORM_NAMES: Record<WorkForm, string> = {
  manga: "Manga",
  webtoon: "Webtoon",
  comic: "Comic",
  light_novel: "Light novel",
  book: "Book",
};
/** The forms, as the list names them. */
export const FORMS: [WorkForm, string][] = [
  ["manga", "Manga"],
  ["webtoon", "Webtoons"],
  ["comic", "Comics"],
  ["light_novel", "Light novels"],
  ["book", "Books"],
];

/** Open the part a work is at, without going by its page. */
export async function goOn(work: number): Promise<void> {
  const found = await commands.work(work);
  const next = found.status === "ok" ? found.data?.next : null;
  if (next) useUi.getState().openBook(next.part);
  else useUi.getState().openDetail(work);
}
