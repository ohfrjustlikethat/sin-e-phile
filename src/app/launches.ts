import { useEffect } from "react";
import { onEvent } from "@/lib/events";
import { commands, type LaunchView } from "@/lib/ipc";
import { useUi, type Playing } from "@/lib/store";
import { toast } from "@/lib/toast";
import { titleFromPath } from "@/features/player/useDropToPlay";
import { surpriseMe } from "@/features/home/surprise";

function inTauri(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

/** The folder holding `path` (either slash). */
export function folderOf(path: string): string {
  const i = Math.max(path.lastIndexOf("\\"), path.lastIndexOf("/"));
  return i > 0 ? path.slice(0, i) : path;
}

/**
 * What a launch from Windows asks (ADR-0060): play a file (an Explorer verb or Open with), add a file's folder to the
 * library, or open a clicked magnet link (Phase 21 E3), which the torrent engine resolves while the person is told; from
 * the jump list, a title to resume, Search, Surprise me or Downloads.
 */
export async function handleLaunch(launch: LaunchView, play: (p: Playing) => void): Promise<void> {
  if (launch.kind === "play") {
    play({ target: launch.target, title: titleFromPath(launch.target), mediaItemId: null, start: null });
  } else if (launch.kind === "add") {
    const folder = folderOf(launch.target);
    const r = await commands.addLibraryFolder(folder);
    if (r.status === "ok") toast(`Added ${folder} to your library. Its films appear as they are recognised.`);
    else toast(`${folder} could not be added: ${r.error}`, "danger");
  } else if (launch.kind === "link") {
    toast("Opening the link: finding its film…", "neutral");
    const r = await commands.openLink(launch.target);
    if (r.status === "ok") play({ target: r.data.url, title: r.data.title, mediaItemId: null, start: null });
    else toast(`That link could not be opened: ${r.error}`, "danger");
  } else if (launch.kind === "resume") {
    // The jump list's Continue watching: the title's page, its Resume first.
    const id = Number(launch.target);
    if (Number.isInteger(id) && id > 0) useUi.getState().openDetail(id);
  } else if (launch.kind === "search") {
    useUi.getState().searchNow();
  } else if (launch.kind === "surprise") {
    await surpriseMe();
  } else if (launch.kind === "downloads") {
    useUi.getState().setDownloadsOpen(true);
  }
}

/** The first launch's request, then every later launch's as it is forwarded. */
export function useLaunches(): void {
  const play = useUi((s) => s.play);
  useEffect(() => {
    if (!inTauri()) return;
    void commands.launchRequest().then((l) => {
      if (l) void handleLaunch(l, play);
    });
    return onEvent<LaunchView>("shell-launch", (l) => void handleLaunch(l, play));
  }, [play]);
}
