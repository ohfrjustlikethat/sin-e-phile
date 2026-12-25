/**
 * A share card (Appendix F, I61): a film with the person's rating, or their year in film, drawn as a PNG to save. The
 * words are chosen here ([`filmCard`], [`yearCard`]); [`render`] draws them in the app's own type and colours, flat, as
 * §9.0 asks: no gradient, no shadow. Nothing is sent anywhere; saving it is the person's to do.
 */

export interface CardLine {
  text: string;
  /** "display": the big serif; "label": small capitals; "body": the running face. */
  style: "display" | "label" | "body" | "accent";
}

function stars(halves: number): string {
  return "★".repeat(Math.floor(halves / 2)) + (halves % 2 ? "½" : "");
}

export function filmCard(f: { title: string; year: number | null; madeBy: string | null; halves: number; name: string }): CardLine[] {
  return [
    { text: `${f.name}'s rating`, style: "label" },
    { text: f.title, style: "display" },
    { text: [f.madeBy, f.year].filter(Boolean).join(" · "), style: "body" },
    { text: stars(f.halves), style: "accent" },
  ];
}

export function yearCard(y: {
  name: string;
  year: number;
  films: number;
  firstTime: number;
  hours: number;
  topGenre: string | null;
  best: string[];
}): CardLine[] {
  const lines: CardLine[] = [
    { text: `${y.name}'s ${y.year} in film`, style: "label" },
    { text: `${y.films} ${y.films === 1 ? "film" : "films"}`, style: "display" },
    { text: `${y.firstTime} for the first time · ${Math.round(y.hours)} hours`, style: "body" },
  ];
  if (y.topGenre) lines.push({ text: `Mostly ${y.topGenre.toLowerCase()}`, style: "body" });
  if (y.best.length) {
    lines.push({ text: "Rated highest", style: "label" });
    for (const b of y.best.slice(0, 3)) lines.push({ text: b, style: "body" });
  }
  return lines;
}

function token(name: string, fallback: string): string {
  const v = getComputedStyle(document.documentElement).getPropertyValue(name).trim();
  return v || fallback;
}

/** Draw the lines on a 1080 by 1350 card and give its PNG bytes; `null` where a canvas cannot be drawn. */
export async function render(lines: CardLine[]): Promise<Uint8Array | null> {
  const canvas = document.createElement("canvas");
  canvas.width = 1080;
  canvas.height = 1350;
  const g = canvas.getContext("2d");
  if (!g) return null;
  const base = token("--base", "#0b0b0c");
  const ink = token("--ink", "#ece8e1");
  const muted = token("--ink-muted", "#9a948a");
  const accent = token("--oxblood-bright", "#b0353f");
  const serif = getComputedStyle(document.documentElement).getPropertyValue("--font-serif").trim() || "Georgia, serif";
  const sans = getComputedStyle(document.body).fontFamily || "system-ui, sans-serif";
  g.fillStyle = base;
  g.fillRect(0, 0, canvas.width, canvas.height);
  g.fillStyle = accent;
  g.fillRect(96, 120, 64, 6);
  let y = 230;
  const wrap = (text: string, font: string, size: number, colour: string, lead: number) => {
    g.font = `${size}px ${font}`;
    g.fillStyle = colour;
    const words = text.split(" ");
    let line = "";
    for (const w of words) {
      const next = line ? `${line} ${w}` : w;
      if (g.measureText(next).width > 888 && line) {
        g.fillText(line, 96, y);
        y += lead;
        line = w;
      } else line = next;
    }
    if (line) {
      g.fillText(line, 96, y);
      y += lead;
    }
  };
  for (const l of lines) {
    if (l.style === "label") {
      y += 24;
      wrap(l.text.toUpperCase(), sans, 28, muted, 48);
    } else if (l.style === "display") wrap(l.text, serif, 96, ink, 108);
    else if (l.style === "accent") wrap(l.text, sans, 72, accent, 96);
    else wrap(l.text, sans, 36, ink, 54);
  }
  g.font = `28px ${sans}`;
  g.fillStyle = muted;
  g.fillText("sin·e·phile", 96, canvas.height - 96);
  const blob = await new Promise<Blob | null>((ok) => canvas.toBlob(ok, "image/png"));
  return blob ? new Uint8Array(await blob.arrayBuffer()) : null;
}
