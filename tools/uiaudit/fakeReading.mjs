/**
 * What the fake backend knows of Reading (Phase 26), spliced into fake.mjs: a manga with three chapters here and three
 * more from an add-on, a webtoon of sixty pages, a novel, and a hundred and forty works that do not exist. The pages are
 * those of `fixtures/reading/panels`, which the audits serve at `/book/<n>`.
 */
import { readFileSync, readdirSync } from "node:fs";
import { resolve } from "node:path";

const PAGES = resolve("fixtures/reading/panels");
const names = readdirSync(PAGES).filter((n) => n.endsWith(".webp")).sort();

/** Answers `/book/<n>` with a page of the fixture set, sixty of which are thirty twice. False for any other path. */
export const servedPage = (path, res) => {
  const n = path.match(/^\/book\/(\d+)$/)?.[1];
  if (n === undefined) return false;
  res.writeHead(200, { "content-type": "image/webp" }).end(readFileSync(resolve(PAGES, names[Number(n) % names.length])));
  return true;
};

export const READING_FAKE = `
  const READ_FORMS = ["manga", "comic", "book", "webtoon", "light_novel"];
  const READ_FIRST = ["Harbour", "Paper", "Winter", "Glass", "Salt", "Quiet", "Amber", "Northern", "Second", "Clockwork", "Little", "Distant", "Velvet", "Iron"];
  const READ_LAST = ["Lights", "Lanterns", "Garden", "Orchard", "Signals", "Theatre", "Letters", "Rivers", "Machines", "Holiday"];
  const readNamed = { 1001: ["Harbour Lights", "manga", 1998, "Aya Mori"], 1002: ["Night Ferry", "webtoon", 2019, "Han Jiwoo"],
    1003: ["The Long Water", "book", 1911, "Edith Vane"] };
  const readCard = (id, over) => {
    const n = id - 1001;
    const [title, form, year, made_by] = readNamed[id] ?? [READ_FIRST[n % 14] + " " + READ_LAST[Math.floor(n / 14)], READ_FORMS[n % 5],
      1950 + (n * 7) % 75, ["Aya Mori", "Tomas Reed", "Edith Vane", "Ines Caldeira"][n % 4]];
    return { id, title, year, form, made_by, genres: ["Drama"], cover: null, here: id <= 1003 ? 1 : 0, note: null, progress: null, ...over };
  };
  const readEvery = Array.from({ length: 140 }, (_, i) => readCard(1001 + i)).sort((a, b) => a.title.localeCompare(b.title));
  window.__readParts = {};
  window.__readTo = {};
  const readPart = (id, name, over) => ({ id, name, cover: null, here: true, fetched: false, path: null, volume: null, chapter: null, from: null,
    standing: window.__readParts[id] ?? (window.__readTo[id] ? "begun" : "unread"), progress: window.__readTo[id] ?? null, ...over });
  const readParts = (id) => id === 1001 ? [1, 2, 3].map((n) => readPart(2000 + n, "Chapter " + n, { chapter: n }))
    : id === 1002 ? [readPart(2101, "Chapter 1", { chapter: 1 })] : id === 1003 ? [readPart(2201, "The Long Water")] : [];
  // What the add-on has beyond what is here; one that was opened has an id of its own from then on.
  window.__readTaken = {};
  const readOffered = () => [4, 5, 6].map((n) => readPart(window.__readTaken[n] ?? -n, "Chapter " + n + ": The Pier", { chapter: n, here: false, from: "Tidewater" }));
  const readNext = (parts) => { const p = parts.find((p) => p.standing !== "finished") ?? parts[0];
    return p ? { part: p.id, name: p.name, begun: parts.some((p) => p.standing !== "unread") } : null; };
  const readAll = (id) => [...readParts(id), ...(id === 1001 ? readOffered() : [])];
  const readBeside = (p) => (p ? { part: p.id, name: p.name, cover: null } : null);
  const readBook = (part) => {
    const work = part < 2100 ? 1001 : part < 2200 ? 1002 : 1003;
    const all = readAll(work), i = all.findIndex((p) => p.id === part);
    const words = work === 1003;
    return { book: part * 10, address: location.origin + "/book/", part, work, title: readCard(work).title, name: all[i].name, form: readCard(work).form,
      pages: words ? 0 : work === 1002 ? 60 : 9, drawn: false, right_to_left: work === 1001, strip: work === 1002,
      marks: words ? [0, 1, 2].map((n) => ({ title: ["The Weir", "The Mill", "The Sea"][n], at: n * READ_CHARS, part: n, deep: 0 })) : [],
      words: words ? [0, 1, 2].map((n) => ({ start: n * READ_CHARS, chars: READ_CHARS })) : [], chars: words ? 3 * READ_CHARS : 0,
      language: "en", at: 0, before: readBeside(all[i - 1]), after: readBeside(all[i + 1]) };
  };
  const READ_LINE = "The river had been up for three days, and nobody at the mill could say when it would go down again. ";
  const READ_CHARS = READ_LINE.length * 120;
  const readSize = (n) => new Promise((done) => { const i = new Image(); i.onload = () => done({ width: i.naturalWidth, height: i.naturalHeight });
    i.onerror = () => done({ width: 800, height: 1131 }); i.src = "/book/" + n; });
  let readSizes = null;
  const filmDetail = answers.item_detail;
  Object.assign(answers, {
    item_detail: (a) => (a.id > 1000 && a.id <= 1140
      ? { ...filmDetail(a), id: a.id, title: readCard(a.id).title, year: readCard(a.id).year, kind: "manga_chapter", runtime_minutes: null } : filmDetail(a)),
    reading_on_home: () => ({ going: window.__reads ? [readCard(1001, { note: "Chapter 1", progress: 0.4 })] : [], to_watch: [] }),
    reading_home: () => ({ going: [readCard(1001, { note: "Chapter 1", progress: 0.4 }), readCard(1002, { note: "Chapter 1", progress: 0.1 })],
      saved: [readCard(1010)], shelf: [1003, 1002, 1001].map((id) => readCard(id)), shelf_total: 3,
      rails: [["made_from", "The books behind films you loved", "book"], ["manga", "Manga to begin with", "manga"], ["comics", "Comics", "comic"]]
        .map(([key, title, form]) => ({ key, title, works: readEvery.filter((w) => w.form === form).slice(0, 18) })), known: 140, asking: false }),
    browse_works: ({ ask }) => {
      const found = readEvery.filter((w) => (ask.forms.length === 0 || ask.forms.includes(w.form)) && (!ask.here || w.here > 0));
      const at = ask.letter ? Math.max(0, found.findIndex((w) => w.title.startsWith(ask.letter))) : ask.page * 60;
      const page = Math.floor(at / 60);
      return { works: found.slice(page * 60, page * 60 + 60), total: found.length, page, pages: Math.max(1, Math.ceil(found.length / 60)),
        letters: [...new Set(found.map((w) => w.title[0]))].sort(), focus: ask.letter ? at % 60 : null,
        genres: [{ name: "Drama", works: found.length }], audiences: [], decades: [] };
    },
    search_works: (a) => ({ works: /harbour/i.test(a.query) ? [readCard(1001)] : [], meant: /harbour/i.test(a.query) }),
    work: ({ id }) => (id < 1001 || id > 1140 ? null : { card: readCard(id), makers: [{ name: readCard(id).made_by, did: null }], genres: ["Drama", "Mystery"],
      audience: id === 1001 ? "seinen" : null, ended: null, volumes: null, chapters: null, about: "A lighthouse keeper's daughter answers letters meant for her father.",
      article: null, parts: readParts(id), next: readNext(readParts(id)), saved: false, on_screen: [] }),
    from_sources: ({ id }) => (id === 1001 ? { asked: true, silent: [], offered: 3, parts: readAll(id), next: readNext(readAll(id)), languages: ["en", "de"], language: "en" }
      : { asked: false, silent: [], offered: 0, parts: [], next: null, languages: [], language: null }),
    take_part: ({ part }) => (window.__readTaken[part.chapter] = 2000 + part.chapter),
    made_from: () => [], like_it: () => ({ to_watch: [], to_read: [1020, 1025, 1030, 1035].map((id) => readCard(id)) }),
    mark_read: ({ id, whole, read }) => { for (const p of whole ? readParts(id) : [{ id }]) { window.__readParts[p.id] = read ? "finished" : "unread"; delete window.__readTo[p.id]; }
      window.__emit("reading-changed", null); return null; },
    open_book: async ({ part }) => {
      // One from the add-on comes page by page.
      if (part > 2003 && part < 2100) for (let done = 0; done <= 9; done += 3) {
        window.__emit("book-coming", { part, name: "Chapter " + (part - 2000), from: "Tidewater", done, of: 9, pages: true });
        await new Promise((r) => setTimeout(r, window.__bookSlow ?? 250));
      }
      return readBook(part);
    },
    book_sizes: async ({ book }) => { const n = book >= 21010 && book < 22000 ? 60 : 9; readSizes ??= await Promise.all(Array.from({ length: 60 }, (_, i) => readSize(i))); return readSizes.slice(0, n); },
    book_panels: ({ page }) => (page % 4 === 3 ? [{ x: 0, y: 0, width: 1, height: 1 }] : [{ x: 0.52, y: 0.05, width: 0.42, height: 0.4 },
      { x: 0.06, y: 0.05, width: 0.42, height: 0.4 }, { x: 0.06, y: 0.5, width: 0.88, height: 0.44 }]),
    book_part: ({ part }) => "<h2 data-c=0>" + ["The Weir", "The Mill", "The Sea"][part] + "</h2>"
      + Array.from({ length: 24 }, (_, i) => "<p data-c=" + (8 + i * READ_LINE.length * 5) + ">" + READ_LINE.repeat(5) + "</p>").join(""),
    book_around: ({ part }) => { const b = readBook(part); return { asked: b.work === 1001, before: b.before, after: b.after }; },
    keep_book_place: ({ part, at, of }) => { window.__readTo[part] = at / of; return null; },
    put_book_down: ({ part, at, of }) => { const done = at >= of; if (done) { window.__readParts[part] = "finished"; delete window.__readTo[part]; } window.__emit("reading-changed", null); return done; },
    reader_look: () => window.__look ?? { mode: null, right_to_left: null, fit: null, alone: null },
    set_reader_look: ({ look }) => { window.__look = look; return null; },
    reader_type: () => window.__type ?? {},
    set_reader_type: ({ set }) => { window.__type = set; return null; },
    anilist_status: () => ({ client_id: null, comes_back_to: "https://anilist.example/pin", signed_in: false, name: null, synced_at: null, moved: null, conflicts: [], unplaced: [], last_error: null }),
  });
`;
