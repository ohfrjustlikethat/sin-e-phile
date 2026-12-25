import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Button, Toggle } from "@/design-system";
import { commands, type ShellChoices } from "@/lib/ipc";

async function ok<T>(p: Promise<{ status: "ok"; data: T } | { status: "error"; error: string }>) {
  const r = await p;
  if (r.status === "error") throw new Error(r.error);
  return r.data;
}

const KEY = ["shell-status"];
const OFF: ShellChoices = { menu: false, open_with: false, links: false, start_with_windows: false, thumbnails: false };

const ROWS: Array<{ key: keyof ShellChoices; label: string; description: string }> = [
  {
    key: "menu",
    label: "Play in sin-e-phile and Add to library",
    description:
      "On video files in Explorer (Windows 11 shows them under Show more options). Add to library adds the file's folder.",
  },
  {
    key: "open_with",
    label: "Offer sin-e-phile for video files",
    description: "In Open with, and as a choice in Windows' default apps. Windows keeps whichever app you chose.",
  },
  {
    key: "links",
    label: "Offer sin-e-phile for magnet links",
    description: "A link clicked in a browser opens here and starts playing, fetching only the film you watch.",
  },
  {
    key: "thumbnails",
    label: "Posters as Explorer thumbnails",
    description:
      "Library films show their poster in Explorer, with a mark once watched; every other video keeps Windows' own picture.",
  },
  { key: "start_with_windows", label: "Start with Windows", description: "Opens on the taskbar, not in the way." },
];

/**
 * This PC and Windows (Phase 21, ADR-0060), in Settings, About: each registration a switch, all of it per user, taken
 * back exactly by Remove from Windows (and by the uninstaller). Windows decides which app opens a file: the app is
 * offered, never made the default, and Windows' own page is a button away.
 */
export function WindowsIntegration() {
  const client = useQueryClient();
  const view = useQuery({ queryKey: KEY, queryFn: () => ok(commands.shellStatus()) });
  const set = useMutation({
    mutationFn: (choices: ShellChoices) => ok(commands.setShell(choices)),
    onSuccess: (v) => client.setQueryData(KEY, v),
  });
  const v = set.data ?? view.data;
  const choices = v?.choices ?? OFF;
  const any = Object.values(choices).some(Boolean);
  return (
    <section aria-label="Windows" className="mb-10 border-b border-line-subtle pb-8">
      <h2 className="mb-2 font-serif text-[26px] text-ink">Windows</h2>
      <p className="mb-4 max-w-[62ch] text-[13px] leading-relaxed text-ink-muted">
        Everything here is for your account on this PC alone, needs no administrator, and comes out cleanly with Remove
        from Windows or when the app is uninstalled.
      </p>
      {v?.other_copy && (
        <p role="alert" className="mb-3 max-w-[62ch] text-[13px] text-danger">
          Windows is set up for the copy at {v.other_copy}. Turn a switch off and on again to point it at this one.
        </p>
      )}
      <div className="max-w-[640px] space-y-3">
        {ROWS.map((row) => (
          <Toggle
            key={row.key}
            checked={choices[row.key]}
            onChange={(on) => set.mutate({ ...choices, [row.key]: on })}
            label={row.label}
            description={row.description}
            disabled={!v || set.isPending}
          />
        ))}
      </div>
      {v?.links_held_elsewhere && (
        <p className="mt-3 max-w-[62ch] text-[13px] text-ink-muted">
          Magnet links open another app on this PC. sin-e-phile is offered beside it: choose it in Windows&apos; default
          apps if you want links to open here.
        </p>
      )}
      <div className="mt-4 flex flex-wrap gap-3">
        {(choices.open_with || choices.links) && (
          <Button variant="secondary" size="sm" onClick={() => void commands.openDefaultApps()}>
            Choose in Windows&apos; default apps…
          </Button>
        )}
        {any && (
          <Button variant="ghost" size="sm" onClick={() => set.mutate(OFF)} disabled={set.isPending}>
            Remove from Windows
          </Button>
        )}
      </div>
      {set.isError && (
        <p role="alert" className="mt-3 text-[13px] text-danger">
          Windows refused that: {set.error.message}
        </p>
      )}
    </section>
  );
}
