import { useState } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Button, Input } from "@/design-system";
import { commands, type AniListStatus } from "@/lib/ipc";
import { Conflicts, said, when } from "./SyncSection";

async function ok<T>(p: Promise<{ status: "ok"; data: T } | { status: "error"; error: string }>) {
  const r = await p;
  if (r.status === "error") throw new Error(r.error);
  return r.data;
}

const KEY = ["anilist-status"];

/** What the last sync moved, in words: "2 read further there, 1 sent". */
export function readLine(moved: string | null): string {
  return said(moved, [
    ["read_in", "read further on AniList"],
    ["read_out", "sent to AniList"],
    ["ratings_in", "ratings in"],
    ["ratings_out", "ratings out"],
    ["saved_in", "waiting to be read in"],
    ["saved_out", "waiting to be read out"],
    ["added", "new to your catalogue"],
  ]);
}

/**
 * Settings, Sync (Phase 26; ADR-0067): AniList for what is read, through the person's own AniList app. AniList shows a
 * token in the browser and has no way to hand it over, so it is pasted here, once a year.
 */
export function AniListSync() {
  const client = useQueryClient();
  const status = useQuery({ queryKey: KEY, queryFn: () => ok(commands.anilistStatus()) });
  const s = status.data;
  const refresh = () => void client.invalidateQueries({ queryKey: KEY });
  return (
    <section aria-label="AniList" className="flex max-w-[680px] flex-col gap-6">
      <div>
        <h2 className="font-serif text-[26px] text-ink">AniList</h2>
        <p className="mt-2 text-[13px] leading-relaxed text-ink-muted">
          What you read kept the same here and on AniList, both ways: how far you are in each manga and light novel, your
          ratings, and what waits to be read. The furthest place wins, and nothing is taken back. Through your own AniList
          app, and nothing goes to AniList until you sign in.
        </p>
      </div>
      {s && !s.signed_in && <SignIn status={s} onDone={(now) => client.setQueryData(KEY, now)} />}
      {s?.signed_in && <Signed status={s} onChange={refresh} />}
      {status.isError && <p className="text-sm text-danger">{status.error.message}</p>}
    </section>
  );
}

function SignIn({ status, onDone }: { status: AniListStatus; onDone: (now: AniListStatus) => void }) {
  const [id, setId] = useState(status.client_id ?? "");
  const [token, setToken] = useState("");
  const [opened, setOpened] = useState(false);
  const page = useMutation({ mutationFn: () => ok(commands.openSignUp("anilist")) });
  const open = useMutation({
    mutationFn: () => ok(commands.openAnilistSignIn(id)),
    onSuccess: () => setOpened(true),
  });
  const finish = useMutation({ mutationFn: () => ok(commands.anilistSignIn(token)), onSuccess: onDone });
  const wrong = page.error ?? open.error ?? finish.error;
  const asksForToken = opened || !!status.client_id;
  return (
    <div className="flex flex-col gap-5">
      {status.last_error && <p className="text-[13px] text-danger">{status.last_error}</p>}
      <div>
        <p className="text-[13px] leading-relaxed text-ink-muted">
          <span className="text-ink">1.</span> On AniList, make an app of your own under Settings, Developer. Any name will do.
          Its redirect address must be exactly this:
        </p>
        <p className="mt-2 select-all border-l border-line-strong pl-4 font-mono text-[13px] text-ink">{status.comes_back_to}</p>
        <Button className="mt-3" size="sm" variant="secondary" onClick={() => page.mutate()}>
          Open AniList's Developer page
        </Button>
      </div>
      <div>
        <p className="mb-3 text-[13px] leading-relaxed text-ink-muted">
          <span className="text-ink">2.</span> Give the client ID it was given, and say yes in the browser.
        </p>
        <div className="flex items-end gap-3">
          <div className="w-48">
            <Input label="Client ID" inputMode="numeric" value={id} onChange={(e) => setId(e.target.value)} />
          </div>
          <Button variant={asksForToken ? "secondary" : "primary"} disabled={!id.trim() || open.isPending} onClick={() => open.mutate()}>
            Sign in on AniList
          </Button>
        </div>
      </div>
      {asksForToken && (
        <div>
          <p className="mb-3 text-[13px] leading-relaxed text-ink-muted">
            <span className="text-ink">3.</span> AniList shows a long token. Copy all of it and paste it here. It is good for a
            year, and is kept wrapped for your Windows account.
          </p>
          <div className="flex items-end gap-3">
            <div className="flex-1">
              <Input label="Token" type="password" autoComplete="off" value={token} onChange={(e) => setToken(e.target.value)} />
            </div>
            <Button disabled={!token.trim() || finish.isPending} onClick={() => finish.mutate()}>
              {finish.isPending ? "Asking AniList…" : "Finish"}
            </Button>
          </div>
        </div>
      )}
      {wrong && (
        <p role="alert" className="text-sm text-danger">
          {wrong.message}
        </p>
      )}
    </div>
  );
}

function Signed({ status, onChange }: { status: AniListStatus; onChange: () => void }) {
  const client = useQueryClient();
  const [forget, setForget] = useState(false);
  const now = useMutation({
    mutationFn: () => ok(commands.anilistSyncNow()),
    onSuccess: (s) => client.setQueryData(KEY, s),
  });
  const out = useMutation({ mutationFn: () => ok(commands.anilistSignOut(forget)), onSuccess: onChange });
  const settle = useMutation({
    mutationFn: ({ id, other }: { id: number; other: boolean }) => ok(commands.anilistSettle(id, other)),
    onSuccess: onChange,
  });
  return (
    <div className="flex flex-col gap-5">
      <div className="text-[13px] leading-relaxed">
        <p className="text-ink">
          {status.name ? `Signed in as ${status.name}. ` : "Signed in. "}
          {status.synced_at ? `Synced ${when(status.synced_at)}: ${readLine(status.moved)}.` : "The first sync is under way."}
        </p>
        {status.last_error && <p className="text-danger">The last sync stopped: {status.last_error}</p>}
      </div>
      <div className="flex flex-wrap items-center gap-3">
        <Button onClick={() => now.mutate()} disabled={now.isPending}>
          {now.isPending ? "Syncing…" : "Sync now"}
        </Button>
        <Button variant="ghost" onClick={() => out.mutate()} disabled={out.isPending}>
          Sign out
        </Button>
        <label className="flex items-center gap-2 text-[13px] text-ink-muted">
          <input type="checkbox" checked={forget} onChange={(e) => setForget(e.target.checked)} />
          and forget what was synced
        </label>
      </div>
      <Conflicts service="AniList" items={status.conflicts} onSettle={(id, other) => settle.mutate({ id, other })} />
      {status.unplaced.length > 0 && (
        <div>
          <h3 className="label mb-2">Not found on AniList ({status.unplaced.length})</h3>
          <p className="mb-2 text-[13px] text-ink-muted">Read here, and looked for again each month.</p>
          <ul className="max-h-48 overflow-auto text-[13px] text-ink-muted">
            {status.unplaced.map((title) => (
              <li key={title}>{title}</li>
            ))}
          </ul>
        </div>
      )}
    </div>
  );
}
