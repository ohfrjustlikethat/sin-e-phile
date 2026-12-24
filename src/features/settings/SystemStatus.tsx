import { useQuery, useQueryClient } from "@tanstack/react-query";
import { commands } from "@/lib/ipc";
import { useUi, type SettingsSection } from "@/lib/store";
import { SETTINGS_HEADING } from "./heading";

/**
 * System status (Appendix F, I54): everything the app depends on, one line each, said plainly, each with its fix:
 * the catalogue's age, FFmpeg, libmpv, search by meaning's files, each add-on, the keys, the subtitle quota, the VPN
 * binding and the disk. Read from the commands the sections already use, and `system_tools` for the rest.
 */
type State = "fine" | "look" | "missing" | "note";

export interface StatusLine {
  name: string;
  state: State;
  says: string;
  fix?: { label: string; run: () => void };
}

const WORD: Record<State, string> = { fine: "Fine", look: "Look at this", missing: "Missing", note: "Your choice" };
const TONE: Record<State, string> = {
  fine: "text-success",
  look: "text-warning",
  missing: "text-danger",
  note: "text-ink-faint",
};

const DAY = 86_400_000;
const LOW_DISK = 5 * 1024 ** 3;

async function data<T>(p: Promise<{ status: "ok"; data: T } | { status: "error"; error: string }>): Promise<T | null> {
  const r = await p;
  return r.status === "ok" ? r.data : null;
}

/** "3 days ago", "today". */
export function age(iso: string, now: number): string {
  const days = Math.floor((now - Date.parse(iso)) / DAY);
  return days <= 0 ? "today" : days === 1 ? "yesterday" : `${days} days ago`;
}

export function SystemStatus() {
  const client = useQueryClient();
  const go = (s: SettingsSection) => useUi.getState().setSettingsSection(s);
  const tools = useQuery({ queryKey: ["system-tools"], queryFn: () => data(commands.systemTools()) });
  const catalogue = useQuery({ queryKey: ["status-catalogue"], queryFn: () => data(commands.catalogueStatus()) });
  const assets = useQuery({ queryKey: ["optional-assets"], queryFn: () => commands.optionalAssets() });
  const sources = useQuery({ queryKey: ["sources"], queryFn: () => data(commands.sourcesOverview()) });
  const tmdb = useQuery({ queryKey: ["status-tmdb"], queryFn: () => data(commands.tmdbStatus()) });
  const subtitles = useQuery({ queryKey: ["subtitle-settings"], queryFn: () => data(commands.subtitleSettings()) });
  const network = useQuery({ queryKey: ["torrent-settings"], queryFn: () => data(commands.torrentSettings()) });

  const lines: StatusLine[] = [];
  const now = Date.now();
  const refreshed = catalogue.data?.refreshed_at ?? null;
  if (catalogue.data !== undefined) {
    lines.push(
      refreshed === null
        ? { name: "Catalogue", state: "look", says: "Not checked yet.", fix: { label: "Check now", run: () => void commands.refreshCatalogue().then(() => client.invalidateQueries({ queryKey: ["status-catalogue"] })) } }
        : now - Date.parse(refreshed) > 7 * DAY
          ? { name: "Catalogue", state: "look", says: `Last updated ${age(refreshed, now)}; it checks every hour while the app is open.`, fix: { label: "Check now", run: () => void commands.refreshCatalogue().then(() => client.invalidateQueries({ queryKey: ["status-catalogue"] })) } }
          : { name: "Catalogue", state: "fine", says: `Updated ${age(refreshed, now)}.` },
    );
  }
  if (tools.data !== undefined) {
    const t = tools.data;
    lines.push(
      t?.ffprobe
        ? { name: "FFmpeg", state: "fine", says: `FFprobe ${t.ffprobe} reads your files' lengths and tracks.` }
        : { name: "FFmpeg", state: "missing", says: "Not found: without FFprobe your files' lengths and tracks are unknown. Install FFmpeg and put it on the PATH, then restart the app." },
      t?.libmpv
        ? { name: "Player (libmpv)", state: "fine", says: "Found beside the app." }
        : { name: "Player (libmpv)", state: "missing", says: "libmpv-2.dll is not beside the app, so nothing can play. Reinstall sin·e·phile." },
    );
    if (t?.free_bytes != null) {
      const gb = t.free_bytes / 1024 ** 3;
      lines.push({
        name: "Disk",
        state: t.free_bytes < LOW_DISK ? "look" : "fine",
        says: `${gb.toLocaleString(undefined, { maximumFractionDigits: 1 })} GB free where the app keeps its data.`,
        ...(t.free_bytes < LOW_DISK ? { fix: { label: "Downloads", run: () => go("downloads") } } : {}),
      });
    }
  }
  if (assets.data !== undefined) {
    lines.push(
      assets.data.complete
        ? { name: "Search by meaning", state: "fine", says: "Its model and index are on this PC." }
        : { name: "Search by meaning", state: "note", says: "Not on this PC: search finds titles by their words.", fix: { label: "Library", run: () => go("library") } },
    );
  }
  for (const s of (sources.data?.sources ?? []).filter((x) => x.addon_host !== null)) {
    lines.push({
      name: s.name,
      state: !s.enabled ? "note" : s.last_error ? "look" : "fine",
      says: !s.enabled ? "Switched off." : (s.last_error ?? s.health),
      ...(s.last_error || !s.enabled ? { fix: { label: "Add-ons", run: () => go("addons") } } : {}),
    });
  }
  if (tmdb.data) {
    lines.push(
      tmdb.data.has_key
        ? { name: "TMDB key", state: "fine", says: "Saved for this profile." }
        : { name: "TMDB key", state: "note", says: "None: titles show the designed cards, or keyless posters.", fix: { label: "Library", run: () => go("library") } },
    );
  }
  if (subtitles.data) {
    const s = subtitles.data;
    lines.push(
      s.has_key
        ? { name: "OpenSubtitles key", state: "fine", says: "Saved for this profile." }
        : { name: "OpenSubtitles key", state: "note", says: "None: subtitles beside your files still show.", fix: { label: "Subtitles", run: () => go("subtitles") } },
    );
    if (s.has_key) {
      lines.push({
        name: "Subtitle downloads today",
        state: s.used_today >= s.budget ? "look" : "fine",
        says:
          s.used_today >= s.budget
            ? `All ${s.budget} used; more tomorrow (the day turns at midnight UTC).`
            : `${s.used_today} of ${s.budget} used.`,
      });
    }
  }
  if (network.data) {
    const bound = network.data.bind_interface;
    const adapter = network.data.adapters.find((a) => a.name === bound);
    lines.push(
      bound === null
        ? { name: "VPN binding", state: "note", says: "Downloads use any connection.", fix: { label: "Network", run: () => go("network") } }
        : adapter?.connected
          ? { name: "VPN binding", state: "fine", says: `Downloads use only ${bound}, which is connected.` }
          : { name: "VPN binding", state: "look", says: `Downloads use only ${bound}, which is not connected: they wait.`, fix: { label: "Network", run: () => go("network") } },
    );
  }

  return (
    <section aria-label="System status" className="mb-12">
      <h2 className={SETTINGS_HEADING}>System status</h2>
      <ul className="flex flex-col border-t border-line-subtle">
        {lines.map((l) => (
          <li key={l.name} className="grid grid-cols-[11rem_7rem_1fr_auto] items-baseline gap-4 border-b border-line-subtle py-3 text-[14px]">
            <span className="text-ink">{l.name}</span>
            <span className={`label ${TONE[l.state]}`}>{WORD[l.state]}</span>
            <span className="min-w-0 text-[13px] leading-snug text-ink-muted">{l.says}</span>
            {l.fix ? (
              <button type="button" onClick={l.fix.run} className="label transition-colors hover:text-ink">
                {l.fix.label}
              </button>
            ) : (
              <span />
            )}
          </li>
        ))}
      </ul>
    </section>
  );
}
