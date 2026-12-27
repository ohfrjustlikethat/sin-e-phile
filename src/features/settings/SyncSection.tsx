import { useEffect, useState } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Button, Input, starWords } from "@/design-system";
import { commands, type ConflictView, type DeviceCodeView, type TraktStatus } from "@/lib/ipc";

async function ok<T>(p: Promise<{ status: "ok"; data: T } | { status: "error"; error: string }>) {
  const r = await p;
  if (r.status === "error") throw new Error(r.error);
  return r.data;
}

const KEY = ["trakt-status"];

/** The numbers of a sync's report that are not nothing, each with its words. */
export function said(moved: string | null, words: [string, string][]): string {
  if (!moved) return "";
  try {
    const m = JSON.parse(moved) as Record<string, number | string | null>;
    const parts = words.filter(([k]) => Number(m[k] ?? 0) > 0).map(([k, w]) => `${String(m[k])} ${w}`);
    return parts.length ? parts.join(", ") : "nothing new either way";
  } catch {
    return "";
  }
}

/** What the last sync moved, in words: "3 watches in, 2 ratings out". */
export function movedLine(moved: string | null): string {
  return said(moved, [
    ["watches_in", "watches in"],
    ["watches_out", "watches out"],
    ["ratings_in", "ratings in"],
    ["ratings_out", "ratings out"],
    ["saved_in", "saved in"],
    ["saved_out", "saved out"],
    ["collected_out", "added to your collection"],
    ["removed_here", "removed here"],
    ["removed_there", "removed on Trakt"],
  ]);
}

export function when(iso: string | null): string {
  if (!iso) return "";
  return new Date(iso).toLocaleString(undefined, { day: "numeric", month: "long", hour: "2-digit", minute: "2-digit" });
}

/**
 * Settings, Sync (Phase 20, 20.4; ADR-0059): Trakt through the person's own Trakt app. Three steps without it (make
 * the app, paste its client id, approve a code); signed in, what the last sync moved, what waits, ratings both sides
 * changed (each with "use the other"), what could not be placed, and the last error, in words. A sync never shows a
 * dialog of its own.
 */
export function SyncSection() {
  const client = useQueryClient();
  const status = useQuery({ queryKey: KEY, queryFn: () => ok(commands.traktStatus()) });
  const refresh = () => void client.invalidateQueries({ queryKey: KEY });
  const s = status.data;
  return (
    <section aria-label="Sync" className="flex max-w-[680px] flex-col gap-6">
      <div>
        <h2 className="font-serif text-[26px] text-ink">Trakt</h2>
        <p className="mt-2 text-[13px] leading-relaxed text-ink-muted">
          Your watches, ratings and watchlist kept the same here and on Trakt, both ways, and what you play told to Trakt
          as you watch. Through your own Trakt app: nothing of the app&apos;s own ships, and nothing goes to Trakt until
          you sign in.
        </p>
      </div>
      {s && !s.signed_in && <SignIn status={s} onDone={refresh} />}
      {s?.signed_in && <Signed status={s} onChange={refresh} />}
      {status.isError && <p className="text-sm text-danger">{status.error.message}</p>}
    </section>
  );
}

function SignIn({ status, onDone }: { status: TraktStatus; onDone: () => void }) {
  const [id, setId] = useState(status.client_id ?? "");
  const [code, setCode] = useState<DeviceCodeView | null>(null);
  const [said, setSaid] = useState<string | null>(null);
  const save = useMutation({ mutationFn: () => ok(commands.setTraktClientId(id)), onSuccess: onDone });
  const start = useMutation({
    mutationFn: () => ok(commands.traktSignIn()),
    onSuccess: (c) => {
      setSaid(null);
      setCode(c);
    },
  });
  // Ask Trakt at the interval it gave, until the code is approved, refused or runs out.
  useEffect(() => {
    if (!code) return;
    let wait = code.interval * 1000;
    let timer = 0;
    let stopped = false;
    const ask = async () => {
      const r = await commands.traktPoll();
      if (stopped) return;
      const answer = r.status === "ok" ? r.data : "pending";
      if (answer === "signed_in") {
        setCode(null);
        onDone();
        return;
      }
      if (answer === "denied" || answer === "expired") {
        setCode(null);
        setSaid(answer === "denied" ? "The code was refused on Trakt." : "The code ran out. Sign in again for a new one.");
        return;
      }
      if (answer === "slow_down") wait += 1000;
      timer = window.setTimeout(() => void ask(), wait);
    };
    timer = window.setTimeout(() => void ask(), wait);
    return () => {
      stopped = true;
      window.clearTimeout(timer);
    };
  }, [code, onDone]);

  return (
    <div className="flex flex-col gap-4">
      <ol className="list-decimal space-y-1 pl-5 text-[13px] leading-relaxed text-ink-muted">
        <li>On trakt.tv, under Settings, Your API Apps, make a new app (it needs a verified GitHub account). Name it as you like; it stays a Development app, which you own.</li>
        <li>Paste its client id below. No client secret is needed.</li>
        <li>Sign in, and approve the code it shows on Trakt&apos;s activation page, on this PC or your phone.</li>
      </ol>
      <div className="flex items-end gap-3">
        <div className="flex-1">
          <Input label="Your Trakt app's client id" value={id} onChange={(e) => setId(e.target.value)} />
        </div>
        <Button variant="secondary" disabled={!id.trim() || id.trim() === (status.client_id ?? "") || save.isPending} onClick={() => save.mutate()}>
          Save
        </Button>
      </div>
      {status.client_id && !code && (
        <div>
          <Button onClick={() => start.mutate()} disabled={start.isPending}>
            Sign in with Trakt
          </Button>
        </div>
      )}
      {code && (
        <div role="status" className="border-l border-oxblood-bright pl-4">
          <p className="text-[13px] text-ink-muted">On {code.verification_url}, enter</p>
          <p className="my-2 font-mono text-[40px] tracking-[0.2em] text-ink">{code.user_code}</p>
          <p className="text-[13px] text-ink-muted">Waiting for you to approve it on Trakt…</p>
        </div>
      )}
      {(said || start.isError || save.isError) && (
        <p role="alert" className="text-sm text-danger">
          {said ?? (start.error ?? save.error)?.message}
        </p>
      )}
    </div>
  );
}

/** Ratings both sides changed: the newer is kept, and each can be settled the other way. */
export function Conflicts({ service, items, onSettle }: { service: string; items: ConflictView[]; onSettle: (id: number, other: boolean) => void }) {
  if (items.length === 0) return null;
  return (
    <div>
      <h3 className="label mb-2">Rated differently on both sides</h3>
      <ul className="flex flex-col gap-2">
        {items.map((c) => (
          <li key={c.id} className="flex flex-wrap items-center gap-3 border-b border-line-subtle pb-2 text-[13px]">
            <span className="text-ink">{c.title}</span>
            <span className="text-ink-muted">
              kept {starWords(Number(c.kept))}; {c.other_side === "service" ? service : "this PC"} had {starWords(Number(c.other))} on{" "}
              {when(c.other_at)}
            </span>
            <Button size="sm" variant="secondary" onClick={() => onSettle(c.id, true)}>
              Use {starWords(Number(c.other))}
            </Button>
            <Button size="sm" variant="ghost" onClick={() => onSettle(c.id, false)}>
              Keep {starWords(Number(c.kept))}
            </Button>
          </li>
        ))}
      </ul>
    </div>
  );
}

function Signed({ status, onChange }: { status: TraktStatus; onChange: () => void }) {
  const client = useQueryClient();
  const [forget, setForget] = useState(false);
  const now = useMutation({
    mutationFn: () => ok(commands.traktSyncNow()),
    onSuccess: (s) => client.setQueryData(KEY, s),
  });
  const out = useMutation({ mutationFn: () => ok(commands.traktSignOut(forget)), onSuccess: onChange });
  const other = useMutation({ mutationFn: (id: number) => ok(commands.traktUseOther(id)), onSuccess: onChange });
  const keep = useMutation({ mutationFn: (id: number) => ok(commands.traktKeep(id)), onSuccess: onChange });
  return (
    <div className="flex flex-col gap-5">
      <div className="text-[13px] leading-relaxed">
        <p className="text-ink">
          {status.synced_at ? `Synced ${when(status.synced_at)}: ${movedLine(status.moved)}.` : "Signed in. The first sync is under way."}
        </p>
        {status.queued > 0 && (
          <p className="text-ink-muted">
            {status.queued} {status.queued === 1 ? "change waits" : "changes wait"} to go to Trakt; nothing is lost while it waits.
          </p>
        )}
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
      <Conflicts service="Trakt" items={status.conflicts} onSettle={(id, use) => (use ? other : keep).mutate(id)} />
      {status.unplaced.length > 0 && (
        <div>
          <h3 className="label mb-2">On Trakt, not matched yet ({status.unplaced.length})</h3>
          <p className="mb-2 text-[13px] text-ink-muted">Tried again after each catalogue update; nothing here is dropped.</p>
          <ul className="max-h-48 overflow-auto text-[13px] text-ink-muted">
            {status.unplaced.map((u, i) => (
              <li key={i}>
                {u.title}
                {u.year ? ` (${u.year})` : ""}
              </li>
            ))}
          </ul>
        </div>
      )}
    </div>
  );
}
