import { useEffect, useRef, useState, type FormEvent } from "react";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { Button, Input } from "@/design-system";
import { commands, type RoomView } from "@/lib/ipc";
import { useUi } from "@/lib/store";
import { toast } from "@/lib/toast";
import { hostName, list, named, otherCut, useRoom, useRoomNow } from "./room";

export const SETTINGS_KEY = ["together-settings"];

/** The app's settings for rooms: a name, and a relay if there is one. */
export function useTogetherSettings() {
  return useQuery({
    queryKey: SETTINGS_KEY,
    queryFn: async () => {
      const r = await commands.togetherSettings();
      if (r.status === "error") throw new Error(r.error);
      return r.data;
    },
  });
}

/** Open your own copy of what the room is watching. */
export function watchToo(item: number): void {
  const ui = useUi.getState();
  if (ui.playing) ui.stopPlaying();
  useRoom.getState().hide();
  ui.openAndPlay(item);
}

/** On the clipboard; the older way where the page may not write to it. */
async function copy(text: string, field: HTMLInputElement | null): Promise<boolean> {
  try {
    await navigator.clipboard.writeText(text);
    return true;
  } catch {
    field?.select();
    return document.execCommand?.("copy") ?? false;
  }
}

/**
 * Watch together (Phase 27, ADR-0071): open a room, or go into a friend's; once in one, who is there, what is watched
 * and what is said. The same in the player and over a page.
 */
export function RoomPanel({ length = null, onClose }: {
  /** How long the copy playing here is. */
  length?: number | null;
  onClose: () => void;
}) {
  const room = useRoomNow();
  const box = useRef<HTMLDivElement>(null);
  const within = room !== null;
  useEffect(() => {
    useRoom.setState((s) => ({ reading: s.reading + 1 }));
    return () => useRoom.setState((s) => ({ reading: s.reading - 1 }));
  }, []);
  // On what comes first, whenever that changes: a room opened puts its code there.
  useEffect(() => {
    box.current?.querySelector<HTMLElement>("[data-first]")?.focus({ preventScroll: true });
  }, [within]);
  return (
    <div ref={box} className="flex flex-col gap-7">
      <header className="flex items-baseline justify-between gap-4">
        <h2 className="font-serif text-[30px] leading-none tracking-[-0.015em] text-ink">Watch together</h2>
        <button type="button" onClick={onClose} className="px-1 py-1 text-[13px] text-ink-muted hover:text-ink">
          Close
        </button>
      </header>
      {room ? <Inside room={room} length={length} /> : <Door />}
    </div>
  );
}

/** Outside any room: open one, or go into one. */
function Door() {
  const settings = useTogetherSettings();
  const client = useQueryClient();
  const over = useRoom((s) => (s.room?.phase === "over" ? s.room.why : null));
  const [typed, setTyped] = useState<string | null>(null);
  const [code, setCode] = useState("");
  const [busy, setBusy] = useState<"open" | "join" | null>(null);
  const [wrong, setWrong] = useState<string | null>(null);
  const name = typed ?? settings.data?.name ?? "";
  const go = async (what: "open" | "join") => {
    setBusy(what);
    setWrong(null);
    const r = await (what === "open" ? commands.togetherOpen(name) : commands.togetherJoin(code, name));
    setBusy(null);
    if (r.status === "error") setWrong(r.error);
    void client.invalidateQueries({ queryKey: SETTINGS_KEY });
  };
  const join = (e: FormEvent) => {
    e.preventDefault();
    if (code.trim() && busy === null) void go("join");
  };
  return (
    <>
      {over && <p className="border-l-[3px] border-line-strong pl-3 text-[14px] text-ink">{over}</p>}
      <p className="max-w-[46ch] text-[14px] leading-relaxed text-ink-muted">
        A friend with sin·e·phile plays their own copy, wherever they are, and the two stay in step: when one of you pauses or
        goes back, so does the other. The film itself is never sent.
      </p>
      <Input
        label="Your name"
        hint="What your friend sees."
        placeholder="Someone"
        maxLength={24}
        value={name}
        onChange={(e) => setTyped(e.target.value)}
      />
      <section aria-label="Open a room" className="border-t border-line-subtle pt-6">
        <Button data-first variant="primary" className="w-full" loading={busy === "open"} disabled={busy !== null} onClick={() => void go("open")}>
          {busy === "open" ? "Asking your router to let them in…" : "Open a room"}
        </Button>
        <p className="mt-2.5 text-[13px] leading-relaxed text-ink-faint">You get a code to send them.</p>
      </section>
      <form aria-label="Join a friend" onSubmit={join} className="flex flex-col gap-3 border-t border-line-subtle pt-6">
        <Input
          label="A friend's code"
          placeholder="Paste it here"
          spellCheck={false}
          autoComplete="off"
          value={code}
          onChange={(e) => setCode(e.target.value)}
        />
        <Button type="submit" loading={busy === "join"} disabled={!code.trim() || busy !== null}>
          Join them
        </Button>
      </form>
      {wrong && (
        <p role="alert" className="text-[13px] leading-relaxed text-ink">
          {wrong}
        </p>
      )}
    </>
  );
}

function Inside({ room, length }: { room: RoomView; length: number | null }) {
  const [leaving, setLeaving] = useState(false);
  const leave = async () => {
    setLeaving(true);
    await commands.togetherLeave();
  };
  if (room.phase === "calling") {
    return (
      <>
        <p role="status" className="text-[14px] text-ink-muted">Looking for your friend's PC…</p>
        <Button data-first onClick={() => void leave()} loading={leaving}>Stop</Button>
      </>
    );
  }
  const theirs = !room.leading && room.film;
  const cut = theirs && room.people.find((p) => p.id === room.me)?.watching ? otherCut(theirs.length, length) : null;
  return (
    <>
      {room.leading && <Code room={room} />}
      {room.phase === "lost" && (
        <p role="status" className="text-[14px] text-ink">The line to {hostName(room)} broke. Trying again…</p>
      )}
      {!room.leading && <Watching room={room} />}
      {cut && <p className="text-[13px] leading-relaxed text-ink-muted">{cut}</p>}
      <section aria-label="Here">
        <h3 className="label mb-2">Here</h3>
        <ul className="flex flex-col">
          {room.people.map((p) => (
            <li key={p.id} className="flex items-baseline justify-between gap-4 border-t border-line-subtle py-2 text-[15px]">
              <span className="truncate text-ink">{p.name}</span>
              <span className="shrink-0 text-[13px] text-ink-faint">
                {[p.id === room.me ? "you" : null, room.waiting_for.includes(p.name) ? "loading" : p.watching ? "watching" : "not watching yet"]
                  .filter(Boolean)
                  .join(" · ")}
              </span>
            </li>
          ))}
        </ul>
        {room.leading && room.people.length === 1 && <p className="mt-2 text-[13px] text-ink-faint">Nobody else has come yet.</p>}
        {room.waiting_for.length > 0 && (
          <p role="status" className="mt-2 text-[13px] text-ink-muted">Waiting for {list(room.waiting_for)}, whose film is loading.</p>
        )}
        {room.leading && room.film === null && (
          <p className="mt-3 text-[13px] leading-relaxed text-ink-muted">Play a film or an episode, and they are told which.</p>
        )}
      </section>
      <Talk room={room} />
      <button
        type="button"
        disabled={leaving}
        onClick={() => void leave()}
        className="self-start text-[13px] text-ink-muted underline hover:text-ink disabled:opacity-60"
      >
        {room.leading ? "Close the room" : "Leave the room"}
      </button>
    </>
  );
}

/** What lets a friend in, and whom it cannot. */
function Code({ room }: { room: RoomView }) {
  const field = useRef<HTMLInputElement>(null);
  const [copied, setCopied] = useState(false);
  const code = room.code ?? "";
  const send = async () => {
    if (await copy(code, field.current)) {
      setCopied(true);
      window.setTimeout(() => setCopied(false), 2500);
    } else toast("It could not be copied. Select it and press Ctrl+C.", "danger");
  };
  return (
    <section aria-label="The room's code">
      <h3 className="label mb-2">The code to send</h3>
      <div className="flex items-stretch gap-2">
        <input
          ref={field}
          readOnly
          aria-label="Code"
          value={code}
          onFocus={(e) => e.target.select()}
          className="h-10 min-w-0 flex-1 rounded-sm border border-line bg-surface px-3 font-mono text-[13px] text-ink"
        />
        <Button data-first variant="primary" onClick={() => void send()}>
          {copied ? "Copied ✓" : "Copy"}
        </Button>
      </div>
      <p className="mt-2.5 text-[13px] leading-relaxed text-ink-faint">
        Whoever has it can come in, until you close the room. It says where this PC is on the internet, so send it only to your
        friend.
      </p>
      {/* Once a friend has come, it has been answered. */}
      {room.outside && room.people.length < 2 && (
        <p className="mt-3 border-l-[3px] border-line-strong pl-3 text-[13px] leading-relaxed text-ink-muted">
          {room.outside} In your home it works as it is.
        </p>
      )}
    </section>
  );
}

/** For somebody in a friend's room: what is on, and their own copy of it. */
function Watching({ room }: { room: RoomView }) {
  const film = room.film;
  const me = room.people.find((p) => p.id === room.me);
  if (!film) return <p className="text-[14px] text-ink-muted">{hostName(room)} has not opened a film yet.</p>;
  return (
    <section aria-label="What is on" className="flex flex-col items-start gap-3">
      <p className="label">{hostName(room)} is watching</p>
      <p className="font-serif text-[26px] leading-[1.08] text-ink">{named(film)}</p>
      {me?.watching ? (
        <p className="text-[13px] text-ink-muted">So are you, in step.</p>
      ) : film.item === null ? (
        <p className="text-[13px] leading-relaxed text-ink-muted">Your catalogue does not have it, so there is no copy to open here.</p>
      ) : (
        <Button data-first variant="primary" onClick={() => watchToo(film.item!)}>
          Watch it too
        </Button>
      )}
    </section>
  );
}

function Talk({ room }: { room: RoomView }) {
  const [text, setText] = useState("");
  const end = useRef<HTMLLIElement>(null);
  const count = room.said.length;
  useEffect(() => {
    // Not returned: in newer WebView2s it answers with a promise, which React would call as a clean-up.
    void end.current?.scrollIntoView?.({ block: "nearest" });
  }, [count]);
  const say = async (e: FormEvent) => {
    e.preventDefault();
    const line = text.trim();
    if (!line) return;
    setText("");
    const r = await commands.togetherSay(line);
    if (r.status === "error") {
      setText(line);
      toast(r.error, "danger");
    }
  };
  return (
    <section aria-label="Talk">
      <h3 className="label mb-2">Talk</h3>
      {count > 0 && (
        <ol aria-live="polite" className="mb-3 flex max-h-[30vh] flex-col gap-1.5 overflow-y-auto text-[14px] leading-snug">
          {room.said.map((l, i) => (
            <li key={i} ref={i === count - 1 ? end : undefined} className="text-ink">
              <span className="text-ink-faint">{l.mine ? "You" : l.name}</span> {l.text}
            </li>
          ))}
        </ol>
      )}
      <form onSubmit={(e) => void say(e)} className="flex items-end gap-2">
        <Input
          aria-label="Say something"
          placeholder="Say something"
          maxLength={300}
          className="min-w-0 flex-1"
          value={text}
          onChange={(e) => setText(e.target.value)}
        />
        <Button type="submit" disabled={!text.trim()}>
          Send
        </Button>
      </form>
    </section>
  );
}
