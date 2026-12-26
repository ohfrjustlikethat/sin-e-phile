import { useState } from "react";
import { useMutation, useQueryClient } from "@tanstack/react-query";
import { Button, Input, Spinner } from "@/design-system";
import { commands, type LivePlace, type LiveSourceView } from "@/lib/ipc";
import { toast } from "@/lib/toast";
import { LIVE, ok, useSources } from "./data";
import { time, day, useNow } from "./when";

/**
 * Where the channels come from (Phase 25): playlists the person has, by address, by file, or by the server and sign-in
 * their service gave them. Nothing is suggested, filled in or named here (§2.1): the placeholders use the reserved
 * example domain.
 */
export function Playlists({ first = false }: { first?: boolean }) {
  const sources = useSources().data ?? [];
  const [adding, setAdding] = useState(first);
  if (first) {
    return (
      <div className="mt-10 grid gap-14" style={{ gridTemplateColumns: "minmax(0, 1fr) minmax(320px, 400px)" }}>
        <div>
          <p className="max-w-[24ch] text-balance font-serif text-[44px] leading-[1.04] tracking-[-0.015em] text-ink">
            Television, from a playlist of your own.
          </p>
          <p className="mt-6 max-w-[56ch] text-[14.5px] leading-relaxed text-ink-muted">
            If you have a playlist of channels, from a service you pay for, a receiver on your own network, or a broadcaster
            who publishes one, add it here. Its channels appear as a list and as a guide; you can pause them, go back, and
            record them into your library.
          </p>
          <p className="mt-4 max-w-[56ch] text-[13px] leading-relaxed text-ink-faint">
            sin·e·phile comes with no channels and points to none. What you add stays on this PC, sign-ins encrypted for
            your Windows account.
          </p>
          <Listing />
        </div>
        <Add onDone={() => undefined} />
      </div>
    );
  }
  return (
    <div className="mt-8 max-w-[860px]">
      <ul className="border-t border-line">
        {sources.map((s) => (
          <Source key={s.id} s={s} />
        ))}
      </ul>
      {adding ? (
        <div className="mt-10 max-w-[420px]">
          <h2 className="label mb-4">Another playlist</h2>
          <Add onDone={() => setAdding(false)} onCancel={() => setAdding(false)} />
        </div>
      ) : (
        <div className="mt-6">
          <Button onClick={() => setAdding(true)}>Add a playlist</Button>
        </div>
      )}
    </div>
  );
}

/** The guide's shape with nothing in it: what will be here. No channel is named. */
function Listing() {
  const rows = [
    [2, 3, 1.5, 2.5],
    [1, 4, 2, 2],
    [3, 1.5, 2.5, 2],
    [2.5, 2, 1, 3.5],
  ];
  const now = useNow(60);
  const hour = Math.floor(now / 3600) * 3600;
  return (
    <div aria-hidden className="mt-12 max-w-[640px] border-t border-line">
      <div className="flex border-b border-line-subtle pl-[92px] font-mono text-[10.5px] tabular-nums text-ink-faint">
        {[0, 1, 2, 3].map((h) => (
          <span key={h} className="flex-1 border-l border-line-subtle py-1.5 pl-2">
            {time(hour + h * 3600)}
          </span>
        ))}
      </div>
      {rows.map((r, i) => (
        <div key={i} className="flex h-11 border-b border-line-subtle">
          <span className="w-[92px] shrink-0 pt-3.5 pr-4">
            <span className="block h-2.5 rounded-sm bg-raised" />
          </span>
          {r.map((w, j) => (
            <span key={j} className="border-l border-line-subtle pt-3.5 pl-2" style={{ flex: w }}>
              <span className="block h-2.5 rounded-sm bg-surface" style={{ width: "60%" }} />
            </span>
          ))}
        </div>
      ))}
    </div>
  );
}

type Way = LivePlace["kind"];
const WAYS: [Way, string][] = [
  ["address", "An address"],
  ["file", "A file"],
  ["account", "A sign-in"],
];

function usePlace(way: Way) {
  const [address, setAddress] = useState("");
  const [path, setPath] = useState("");
  const [server, setServer] = useState("");
  const [user, setUser] = useState("");
  const [password, setPassword] = useState("");
  const place: LivePlace =
    way === "address" ? { kind: "address", address } : way === "file" ? { kind: "file", path } : { kind: "account", server, user, password };
  const filled = way === "address" ? address.trim() !== "" : way === "file" ? path !== "" : !!(server.trim() && user.trim() && password);
  const fields =
    way === "address" ? (
      <Input label="The playlist's address" placeholder="https://tv.example/channels.m3u" value={address} onChange={(e) => setAddress(e.target.value)}
        hint="It ends in .m3u or .m3u8, or is a long link from your service." />
    ) : way === "file" ? (
      <div className="flex items-end gap-2.5">
        <Input className="min-w-0 flex-1" label="The playlist file" value={path} placeholder="An .m3u file on this PC" onChange={(e) => setPath(e.target.value)} />
        <Button onClick={() => void commands.livePickFile().then((p) => p && setPath(p))}>Choose</Button>
      </div>
    ) : (
      <>
        <Input label="Server" placeholder="http://tv.example:8080" value={server} onChange={(e) => setServer(e.target.value)} />
        <Input label="User name" autoComplete="off" value={user} onChange={(e) => setUser(e.target.value)} />
        <Input label="Password" type="password" autoComplete="off" value={password} onChange={(e) => setPassword(e.target.value)} />
      </>
    );
  return { place, filled, fields };
}

function Ways({ way, onPick }: { way: Way; onPick: (way: Way) => void }) {
  return (
    <div role="group" aria-label="How you have it" className="flex gap-6 border-b border-line">
      {WAYS.map(([w, name]) => (
        <button key={w} type="button" aria-pressed={way === w} onClick={() => onPick(w)}
          className={`-mb-px border-b-2 pb-2.5 text-[13.5px] ${way === w ? "border-oxblood-bright text-ink" : "border-transparent text-ink-faint hover:text-ink"}`}>
          {name}
        </button>
      ))}
    </div>
  );
}

function Add({ onDone, onCancel }: { onDone: () => void; onCancel?: () => void }) {
  const client = useQueryClient();
  const [way, setWay] = useState<Way>("address");
  const { place, filled, fields } = usePlace(way);
  const [name, setName] = useState("");
  const [guide, setGuide] = useState("");
  const add = useMutation({
    mutationFn: () => ok(commands.liveAdd(place, name.trim(), guide.trim() || null)),
    onSuccess: () => {
      toast("The channels are here. Their guide is being read, and appears as it comes.", "success");
      void client.invalidateQueries({ queryKey: LIVE });
      onDone();
    },
  });
  return (
    <form
      aria-label="Add a playlist"
      className="flex flex-col gap-5"
      onSubmit={(e) => {
        e.preventDefault();
        if (filled && !add.isPending) add.mutate();
      }}
    >
      <Ways way={way} onPick={(w) => (setWay(w), add.reset())} />
      {fields}
      <Input label="What to call it (optional)" value={name} onChange={(e) => setName(e.target.value)} />
      {way !== "account" && (
        <Input label="Its guide's address (optional)" placeholder="https://tv.example/guide.xml" value={guide} onChange={(e) => setGuide(e.target.value)}
          hint="An XMLTV guide. Many playlists name their own; then leave this empty." />
      )}
      {add.isError && <p role="alert" className="border-l-[3px] border-danger pl-3 text-[13px] leading-relaxed text-ink-muted">{add.error.message}</p>}
      <div className="flex items-center gap-2.5">
        <Button type="submit" variant="primary" disabled={!filled} loading={add.isPending}>
          {add.isPending ? "Reading it" : "Add"}
        </Button>
        {onCancel && <Button variant="ghost" onClick={onCancel}>Cancel</Button>}
      </div>
    </form>
  );
}

function Source({ s }: { s: LiveSourceView }) {
  const now = useNow(60);
  const [open, setOpen] = useState<"edit" | "again" | "remove" | null>(null);
  const [name, setName] = useState(s.name);
  const [guide, setGuide] = useState(s.guide ?? "");
  const again = usePlace(s.kind as Way);
  const act = useMutation({
    mutationFn: (p: Promise<{ status: "ok"; data: unknown } | { status: "error"; error: string }>) => ok(p),
    onSuccess: () => setOpen(null),
  });
  /** Its name, and its guide only if that was touched: a guide with a sign-in is shown here without it. */
  const change = async () => {
    const named = await commands.liveRename(s.id, name);
    if (named.status === "error" || guide === (s.guide ?? "")) return named;
    return commands.liveSetGuide(s.id, guide.trim() || null);
  };
  const read = (at: number | null) => (at === null ? "not yet" : `${day(at, now).toLowerCase()} at ${time(at)}`);
  const ends = s.ends !== null && s.ends - now < 14 * 86_400 ? s.ends : null;
  return (
    <li className="border-b border-line-subtle py-5">
      <div className="flex items-baseline gap-4">
        <h3 className="min-w-0 truncate font-display text-[19px] font-extrabold tracking-[-0.02em] text-ink">{s.name}</h3>
        <span className="shrink-0 text-[13px] tabular-nums text-ink-muted">
          {s.channels.toLocaleString()} {s.channels === 1 ? "channel" : "channels"}
        </span>
        <span className="flex-1" />
        {s.reading && <Spinner />}
        <Button size="sm" variant="ghost" disabled={s.reading} onClick={() => void commands.liveRefresh(s.id)}>
          {s.reading ? "Reading" : "Read again"}
        </Button>
        <Button size="sm" variant="ghost" onClick={() => setOpen(open === "edit" ? null : "edit")}>Change</Button>
        <Button size="sm" variant="ghost" onClick={() => setOpen(open === "remove" ? null : "remove")}>Remove</Button>
      </div>
      <p className="mt-1.5 text-[12.5px] leading-relaxed text-ink-faint">
        Channels read {read(s.read_at)}. Guide read {read(s.guide_read_at)}.
        {s.at_once !== null && ` It sends ${s.at_once === 1 ? "one channel" : `${s.at_once} channels`} at a time.`}
        {ends !== null && ` The subscription ends ${day(ends, now).toLowerCase()}.`}
      </p>
      {(s.trouble || s.guide_trouble) && (
        <div className="mt-3 border-l-[3px] border-danger pl-3 text-[13px] leading-relaxed text-ink-muted">
          {s.trouble && <p>{s.trouble} The channels read before are kept.</p>}
          {s.guide_trouble && <p>The guide could not be read: {s.guide_trouble}</p>}
          {s.trouble && (
            <Button size="sm" variant="ghost" onClick={() => setOpen("again")}>Enter it again</Button>
          )}
        </div>
      )}
      {act.isError && <p role="alert" className="mt-3 text-[13px] text-danger">{act.error.message}</p>}
      {open === "edit" && (
        <form className="mt-5 flex max-w-[420px] flex-col gap-4"
          onSubmit={(e) => (e.preventDefault(), act.mutate(change()))}>
          <Input label="What to call it" value={name} onChange={(e) => setName(e.target.value)} />
          <Input label="Its guide's address" value={guide} placeholder="The one it names itself" onChange={(e) => setGuide(e.target.value)} />
          <div className="flex gap-2.5">
            <Button type="submit" loading={act.isPending}>Save</Button>
            <Button variant="ghost" onClick={() => setOpen("again")}>{s.kind === "account" ? "Sign in again" : "Move it"}</Button>
          </div>
        </form>
      )}
      {open === "again" && (
        <form className="mt-5 flex max-w-[420px] flex-col gap-4"
          onSubmit={(e) => (e.preventDefault(), again.filled && act.mutate(commands.liveSignInAgain(s.id, again.place)))}>
          {again.fields}
          <div className="flex gap-2.5">
            <Button type="submit" disabled={!again.filled} loading={act.isPending}>Read it</Button>
            <Button variant="ghost" onClick={() => setOpen(null)}>Cancel</Button>
          </div>
        </form>
      )}
      {open === "remove" && (
        <div className="mt-4 flex items-center gap-3">
          <p className="text-[13px] text-ink-muted">Its channels and favourites go. What was recorded stays in your library.</p>
          <Button size="sm" variant="danger" loading={act.isPending} onClick={() => act.mutate(commands.liveRemove(s.id))}>Remove it</Button>
          <Button size="sm" variant="ghost" onClick={() => setOpen(null)}>Keep it</Button>
        </div>
      )}
    </li>
  );
}
