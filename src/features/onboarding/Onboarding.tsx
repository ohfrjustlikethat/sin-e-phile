import { useEffect, useRef, useState } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Button, Input } from "@/design-system";
import { commands } from "@/lib/ipc";
import { AVATAR_COLOURS, Avatar, colourOf, type AvatarColour } from "@/features/profiles/Avatar";
import { ImportHistory } from "@/features/profiles/ImportHistory";
import { TasteInput } from "@/features/profiles/TasteInput";
import { PROFILES, useProfiles } from "@/features/profiles/useProfiles";
import { LibrarySection } from "@/features/settings/LibrarySection";
import { SourcesSection } from "@/features/settings/SourcesSection";
import { SubtitlesSection } from "@/features/settings/SubtitlesSection";
import { NetworkSection } from "@/features/settings/NetworkSection";
import { ArtworkChoice } from "./ArtworkChoice";
import { Settings as DownloadsSettings } from "@/features/downloads/DownloadsScreen";
import { TitleCards } from "./TitleCards";
import { PickStrip } from "./PickStrip";
import type { TastePick } from "@/lib/ipc";
import { ChoosePicture } from "@/features/profiles/ChoosePicture";
import { PICTURE } from "@/features/profiles/ProfileAvatar";
import { MeaningDownload } from "@/features/search/MeaningDownload";
import { BuildStrip, useCatalogueBuild } from "./CatalogueBuild";

/**
 * First run (SPEC.md Phase 14; Phase 16 makes it leave the viewer ready to watch): who this
 * is for; what they like; their films on this PC; where films come from (add-ons by the
 * address they chose — the app names none, §2.1); subtitles (their languages and their own
 * OpenSubtitles key, checked as it is entered); and downloads (the built-in engine or their
 * own qBittorrent, and the VPN adapter). Every step can be skipped and none is a dead end:
 * skipping everything still lands on a Home with films on it. No launch intro (ADR-0043).
 * The author found in Phase 15's review that skipping the old third step left nothing to
 * play or download from, and nothing said so; each step now says what it is for.
 *
 * Pad: the D-pad moves, A chooses, B goes back a step.
 */

async function ok<T>(p: Promise<{ status: "ok"; data: T } | { status: "error"; error: string }>) {
  const r = await p;
  if (r.status === "error") throw new Error(r.error);
  return r.data;
}

const STEPS = [
  "Who's this for?",
  "What do you like?",
  "Your films on this PC",
  "Where films come from",
  "Subtitles",
  "Artwork",
  "Downloads",
] as const;
type Way = "cards" | "words" | "import";

/** `onLeave`: opened again from Settings (I56), it can be left; the first time it cannot. */
export function Onboarding({ onDone, onLeave }: { onDone: () => void; onLeave?: () => void }) {
  const client = useQueryClient();
  const { active } = useProfiles();
  const [step, setStep] = useState(0);
  const [name, setName] = useState("");
  const [colour, setColour] = useState<AvatarColour>("sage");
  const [way, setWay] = useState<Way>("cards");
  // The films picked in "What do you like?", shown back in the steps after it (Phase 16: imagery from the picks).
  const [picks, setPicks] = useState<TastePick[]>([]);
  const first = useRef<HTMLDivElement>(null);
  const dialog = useRef<HTMLDivElement>(null);
  // The profile's picture, if one is chosen here (Phase 16): the large avatar shows it.
  const picture = useQuery({
    queryKey: PICTURE(active?.id ?? 0),
    queryFn: async () => {
      const r = await commands.profilePicture(active?.id ?? 0);
      return r.status === "ok" ? r.data : null;
    },
    enabled: active !== undefined && active !== null,
    staleTime: Infinity,
  });
  // The catalogue builds while the viewer sets up (Phase 16): its progress is in the footer.
  const build = useCatalogueBuild();

  // The profile made on install is "You": its name is the first question.
  useEffect(() => {
    if (active && !name) {
      setName(active.name === "You" ? "" : active.name);
      setColour(colourOf(active.avatar_colour ?? "sage"));
    }
  }, [active]); // the name is filled once, from the profile

  // Each step starts at its top, with focus on its first control, for the pad. The wizard scrolls
  // as one, so without the reset a step reached from a scrolled one opened part-way down, its
  // "N of 7" and heading out of view; focusing without scrolling, then scrolling only as far as
  // the control needs, keeps the heading in view whenever the control fits below it.
  useEffect(() => {
    const box = dialog.current;
    box?.scrollTo?.({ top: 0 });
    const control = first.current?.querySelector<HTMLElement>("input, button, textarea");
    control?.focus({ preventScroll: true });
    // Scroll to the control only as far as keeps the step's "N of 7" in view: a control far down (a section
    // that loaded before the one above it) is reached by the pad's first move, which scrolls to it, rather than
    // opening the step part-way down (Phase 21: found when the Network form grew).
    const label = box?.querySelector('[aria-label^="Step "]');
    if (box && control && label) {
      const need = control.getBoundingClientRect().bottom - box.getBoundingClientRect().bottom + 16;
      const room = label.getBoundingClientRect().top - box.getBoundingClientRect().top;
      // Only when the whole control then fits: a step scrolled at all is moved again by the browser's scroll
      // anchoring as the sections above it load, which is what pushed the heading out.
      if (need > 0 && need <= room) box.scrollBy?.({ top: need });
    }
  }, [step, way]);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const t = e.target as HTMLElement | null;
      if (e.key !== "Escape" || (t && ["INPUT", "TEXTAREA"].includes(t.tagName))) return;
      // Its own: the app's Back must not also close Settings underneath it.
      e.preventDefault();
      e.stopImmediatePropagation();
      setStep((s) => {
        if (s === 0) onLeave?.();
        return Math.max(0, s - 1);
      });
    };
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  }, [onLeave]);

  const saveProfile = useMutation({
    mutationFn: async () => {
      if (active && name.trim()) await ok(commands.updateProfile(active.id, name.trim(), colour, active.is_kids));
    },
    onSuccess: () => {
      void client.invalidateQueries({ queryKey: PROFILES });
      setStep(1);
    },
  });

  const finish = useMutation({
    mutationFn: () => ok(commands.finishOnboarding()),
    onSuccess: () => {
      void client.invalidateQueries();
      onDone();
    },
  });

  const next = () => {
    if (step === 0) saveProfile.mutate();
    else if (step < STEPS.length - 1) setStep(step + 1);
    else finish.mutate();
  };

  return (
    <div
      ref={dialog}
      role="dialog"
      aria-modal="true"
      aria-label="Setting up sin·e·phile"
      // The footer stays on screen as the step scrolls, so whatever takes focus is kept clear
      // of it (Phase 16): without this a long step put its last fields half under the footer,
      // and the D-pad, finding nothing below them, could not reach Continue.
      className="fixed inset-0 z-50 scroll-pb-32 overflow-auto bg-base text-ink"
    >
      <div className="mx-auto flex min-h-full max-w-[880px] flex-col px-10 py-14">
        {/* Where the first run is, at a glance: one segment a step, the done ones in oxblood. */}
        <div aria-hidden className="flex gap-1.5">
          {STEPS.map((s, i) => (
            <span key={s} className={`h-[3px] flex-1 ${i <= step ? "bg-oxblood-bright" : "bg-line"}`} />
          ))}
        </div>
        <div className="mt-6 flex items-end justify-between gap-8">
          <div>
            <p className="label" aria-label={`Step ${step + 1} of ${STEPS.length}`}>
              {step + 1} of {STEPS.length}
            </p>
            <h1 className="mt-3 font-display text-[56px] font-extrabold leading-none tracking-[-0.03em]">
              {STEPS[step]}
            </h1>
          </div>
          {step >= 2 && <PickStrip picks={picks} />}
        </div>

        <div ref={first} key={step} className="mt-10 flex-1" style={{ animation: "step-in 240ms var(--ease-standard)" }}>
          {step === 0 && (
            <div className="flex flex-col gap-6">
              <div className="flex items-end gap-5">
                <Avatar name={name || "?"} colour={colour} size="lg" picture={picture.data ?? null} />
                <div className="flex w-80 flex-col gap-3">
                  <Input
                    label="Your name"
                    placeholder="What should we call you?"
                    value={name}
                    maxLength={40}
                    onChange={(e) => setName(e.target.value)}
                  />
                  {active && <ChoosePicture profile={active.id} />}
                </div>
              </div>
              <div role="radiogroup" aria-label="Colour" className="flex gap-2">
                {AVATAR_COLOURS.map((c) => (
                  <button
                    key={c}
                    type="button"
                    role="radio"
                    aria-checked={colour === c}
                    aria-label={c}
                    onClick={() => setColour(c)}
                    className={`rounded-sm p-0.5 ${colour === c ? "outline outline-1 outline-ink" : ""}`}
                  >
                    <Avatar name={name || "?"} colour={c} />
                  </button>
                ))}
              </div>
              <p className="max-w-[60ch] text-[13px] leading-relaxed text-ink-muted">
                Everyone in the house can have their own profile later, each with their own taste, history and
                watchlist.
              </p>
            </div>
          )}

          {step === 1 && (
            <div className="flex flex-col gap-6">
              <div className="flex gap-2" role="tablist" aria-label="Ways to tell us">
                {(
                  [
                    ["cards", "Pick films you love"],
                    ["words", "Say what you like"],
                    ["import", "Import from Letterboxd, Trakt, IMDb"],
                  ] as const
                ).map(([w, label]) => (
                  <Button
                    key={w}
                    size="sm"
                    variant={way === w ? "secondary" : "ghost"}
                    role="tab"
                    aria-selected={way === w}
                    onClick={() => setWay(w)}
                  >
                    {label}
                  </Button>
                ))}
              </div>
              {way === "cards" && <TitleCards onChosen={setPicks} />}
              {way === "words" && <TasteInput />}
              {way === "import" && <ImportHistory />}
              {/* The author: the search model is downloaded during setup (ADR-0050). Said here with its size: it
                  starts by itself once the catalogue can be searched; it is what "Where your taste points" ranks
                  with. */}
              <MeaningDownload setup />
            </div>
          )}

          {step === 2 && (
            <div className="flex flex-col gap-2">
              <p className="mb-6 max-w-[62ch] text-[15px] leading-relaxed text-ink-muted">
                Choose the folders your films and shows are in. They are read at once, shows by their folders and
                seasons, and appear on Home as soon as they are found.
              </p>
              <LibrarySection />
            </div>
          )}
          {step === 3 && (
            <div className="flex flex-col gap-2">
              <p className="mb-3 max-w-[62ch] text-[15px] leading-relaxed text-ink-muted">
                sin·e·phile comes with no sources of its own: public-domain films from the Internet Archive play
                already, and everything else comes from add-ons you choose. An add-on is a small service someone
                else runs that knows where films can be watched, or manga and books read; Stremio add-ons work here.
              </p>
              <p className="mb-6 max-w-[62ch] text-[15px] leading-relaxed text-ink-muted">
                Paste each one&apos;s address (or its stremio:// link), one at a time: it is checked, you see what it
                offers, and once added it joins the list below. Add as many as you like. The app suggests none.
                Without one, a film you do not have here has nothing to play or download from.
              </p>
              <SourcesSection />
            </div>
          )}
          {step === 4 && (
            <div className="flex flex-col gap-2">
              <p className="mb-6 max-w-[62ch] text-[15px] leading-relaxed text-ink-muted">
                Which languages you want subtitles in, and, if you like, your own OpenSubtitles key, so a film
                without subtitles can find them.
              </p>
              <SubtitlesSection />
            </div>
          )}
          {step === 5 && (
            <div className="flex flex-col gap-2">
              <p className="mb-6 max-w-[62ch] text-[15px] leading-relaxed text-ink-muted">
                How titles look. Set in type is the design itself, not a fallback; either can be changed later in
                Settings, Library.
              </p>
              <ArtworkChoice />
            </div>
          )}
          {step === 6 && (
            <div className="flex flex-col gap-2">
              <p className="mb-6 max-w-[62ch] text-[15px] leading-relaxed text-ink-muted">
                Downloads use the built-in engine. If you already use qBittorrent, connect it here and it does the
                downloading instead. If you use a VPN, choose its network adapter so downloads stop if it drops.
              </p>
              <DownloadsSettings />
              <NetworkSection />
            </div>
          )}
        </div>

        {/* Always on screen: a long step scrolls, and Continue never goes below the fold. */}
        <div className="sticky bottom-0 mt-12 flex items-center gap-3 border-t border-line-subtle bg-base py-6">
          {step > 0 && (
            <Button variant="ghost" onClick={() => setStep(step - 1)}>
              Back
            </Button>
          )}
          {step === 0 && onLeave && (
            <Button variant="ghost" onClick={onLeave}>
              Leave setup
            </Button>
          )}
          <div className="min-w-0 flex-1 px-4">
            <BuildStrip build={build} />
          </div>
          <Button variant="ghost" onClick={() => (step === STEPS.length - 1 ? finish.mutate() : setStep(step + 1))}>
            {step === STEPS.length - 1 ? "Skip, and start" : "Skip"}
          </Button>
          <Button variant="primary" onClick={next} disabled={saveProfile.isPending || finish.isPending}>
            {step === STEPS.length - 1 ? "Start watching" : "Continue"}
          </Button>
        </div>
      </div>
    </div>
  );
}
