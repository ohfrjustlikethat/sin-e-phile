import { useEffect, useState } from "react";
import { useQuery } from "@tanstack/react-query";
import { commands, type HomeCard } from "@/lib/ipc";
import { useUi } from "@/lib/store";
import { useArtworkOn, useTitleImage } from "@/features/home/TitleCard";

/** Five minutes without a press, in TV mode, and the ambient screen comes (ADR-0043). */
export const IDLE_MS = 5 * 60_000;
/** Each title stays this long; the next fades in over the last. */
export const SLIDE_MS = 12_000;

/** Whether the app is in TV mode (a pad in use) and nothing is playing: the only time the ambient screen may come. */
function tvAndIdle(): boolean {
  const html = document.documentElement;
  return html.dataset["input"] === "pad" && !("playing" in html.dataset) && useUi.getState().playing === null;
}

/**
 * The ambient screen (ADR-0043): after five idle minutes in TV mode, a slow slideshow of what Home recommends, each
 * title's backdrop with artwork or its typographic card without, and the clock. Any button returns to where the viewer
 * was; that first press only brings the page back (App's pad handler and the key listener here swallow it), so nothing
 * moves under the screen as it goes.
 */
export function AmbientScreen() {
  const ambient = useUi((s) => s.ambient);
  const setAmbient = useUi((s) => s.setAmbient);
  // Home's rails, asked for while it shows: kept only five minutes after Home was last on screen, they are gone by the
  // time the viewer has been idle that long on another page (Home is kept by the backend, so this costs nothing).
  const home = useQuery({
    queryKey: ["home"],
    queryFn: async () => {
      const r = await commands.home(new Date().getHours());
      return r.status === "ok" ? r.data : [];
    },
    enabled: ambient,
  });
  const [slide, setSlide] = useState(0);
  const [now, setNow] = useState(() => new Date());

  // Idle: any key, pointer, wheel, focus move or click (a pad's presses move focus or click) starts the count again.
  useEffect(() => {
    let timer = setTimeout(() => tvAndIdle() && setAmbient(true), IDLE_MS);
    const again = () => {
      clearTimeout(timer);
      timer = setTimeout(() => tvAndIdle() && setAmbient(true), IDLE_MS);
    };
    const events = ["keydown", "pointerdown", "pointermove", "wheel", "focusin", "click"];
    for (const e of events) window.addEventListener(e, again, { capture: true, passive: true });
    return () => {
      clearTimeout(timer);
      for (const e of events) window.removeEventListener(e, again, { capture: true });
    };
  }, [setAmbient]);

  // While it shows: a key or a pointer press brings the page back, and goes no further.
  useEffect(() => {
    if (!ambient) return;
    const back = (e: Event) => {
      e.preventDefault();
      e.stopPropagation();
      setAmbient(false);
    };
    window.addEventListener("keydown", back, { capture: true });
    window.addEventListener("pointerdown", back, { capture: true });
    const tick = setInterval(() => {
      setNow(new Date());
      setSlide((n) => n + 1);
    }, SLIDE_MS);
    return () => {
      window.removeEventListener("keydown", back, { capture: true });
      window.removeEventListener("pointerdown", back, { capture: true });
      clearInterval(tick);
    };
  }, [ambient, setAmbient]);

  if (!ambient) return null;
  const rails = home.data ?? [];
  const cards: HomeCard[] = rails.filter((r) => r.key !== "continue").flatMap((r) => r.items.slice(0, 6));
  const card = cards.length > 0 ? cards[slide % cards.length]! : null;
  return (
    <div
      role="dialog"
      aria-modal="true"
      aria-label="Ambient screen: press any button to return"
      data-ambient
      className="fixed inset-0 z-[90] bg-void"
    >
      {card && <Slide key={`${card.id}-${slide}`} card={card} />}
      <p className="absolute right-[5vw] top-[5vh] font-display text-[clamp(32px,4vw,64px)] font-semibold tabular-nums tracking-[-0.03em] text-ink">
        {now.toLocaleTimeString(undefined, { hour: "2-digit", minute: "2-digit" })}
      </p>
      <p className="label absolute bottom-[5vh] right-[5vw]">Press any button to return</p>
    </div>
  );
}

/** One title: its backdrop when there is artwork, its typographic card when not; faded in slowly. */
function Slide({ card }: { card: HomeCard }) {
  const on = useArtworkOn();
  const still = useTitleImage("backdrop", card.id, on);
  const byline = [card.made_by, card.year].filter(Boolean).join(" · ");
  return (
    <div className="ambient-fade absolute inset-0">
      {on && still.data && <img src={still.data} alt="" className="absolute inset-0 h-full w-full object-cover opacity-60" />}
      <div className="absolute bottom-[12vh] left-[5vw] max-w-[60vw]">
        <p className="font-serif text-[clamp(56px,7vw,120px)] leading-[0.92] tracking-[-0.02em] text-ink">{card.title}</p>
        {byline && <p className="label mt-5">{byline}</p>}
      </div>
    </div>
  );
}
