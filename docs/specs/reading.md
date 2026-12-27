# Reading

Phase 26. Manga, webtoons, comics, light novels and books: what there is, what is on this PC, how one is opened and read,
and how it is part of the same taste as films. The rules are in `crates/reading` (files), `crates/works` (finding one),
`crates/library/src/books.rs` and `reading.rs` (the shelf and the place), `crates/taste/src/reading.rs` (what to read and
to watch), the screens in `src/features/reading/`, and the numbers in `docs/eval-results.md`, Phase 26.

Decisions: ADR-0067 (what there is to read), ADR-0068 (how a book is opened). AniList is `docs/specs/sync.md` §6, and a
source of chapters `docs/specs/addon-protocol.md` §3.1. **No source is shipped, named or suggested.**

## 1. What there is (`crates/catalogue/src/works.rs`)

In the background, once the films' catalogue is ready, and best known first:

| Step | What | When |
|---|---|---|
| List | Wikidata: every manga, webtoon, light novel and comic with an English article, and every book the screen was made from; what was made of what | weekly; a quarter of the known asked about again each time |
| Story | Wikipedia's opening of each, without the facts of its publishing; its plot where the opening tells none (`crates/embedding/src/story.rs`) | for what has none |
| Meaning | A vector from the films' model, in one flat file searched whole (`vector-index/src/flat.rs`) | at most 2,000 a launch on Tier 0 |

A work is kept in the tables made for films, with no migration: a `media_items` row (`manga_chapter` or `comic_issue`),
its form and whom it is for as keywords, its parts as episodes of one season. "Best known" is by how many languages have
an article on it, within its own form; a book is ranked by how many rated the film made of it.

## 2. What is on this PC (`crates/library/src/books.rs`)

`.cbz .cbr .cb7 .epub .mobi .azw3` are books in any library folder. `.pdf .zip .rar .7z` and folders of three pictures or
more are books only in a folder added as **Folder of books**, since elsewhere they can be anything.

- **What a file is** comes from its name and folders (`crates/reading/src/names.rs`) and from what it says inside
  (`ComicInfo.xml`, an EPUB's package, a MOBI's header). A file that calls itself a chapter is one; a comic's bare number is
  an issue; an ebook's own date is when the file was made, not when the book was written.
- **Which work it is**: the catalogue's, when one alone fits its names and nothing of its maker disagrees. Otherwise it is
  a work of its own, by its own name, with nothing asked. "Wrong work?" on its page puts it right.
- **Its cover** is its first page, made small once; of a page that is one long strip (taller than twice its width), the top of it,
  in a cover's shape. A work's card is 2:3, a book's own shape, so that a title at the very top is not cut off.
- **Its parts are in the order they are read** (`in_order`), whatever their files and sources say of them: chapters by their number, with
  or without a volume; a whole volume after the chapters of the volumes before it, or first when nothing says where those end.
  Only where the numbers begin again in every volume, as American issues do, does the volume come first.

## 3. Opening one (`crates/reading`)

Told apart by first bytes, never by name. A zip is read in place, RAR and 7z are unpacked in order while the first pages are
already read. A PDF is drawn by Windows. Bounds: 256 MB a file, 8 GB a book, 50,000 files, 60 seconds for a page.

| When | What the person is told |
|---|---|
| DRM | Which shop's it is, and that the app does not open those. Nothing is decrypted. |
| A password | That it has one. |
| Cut short | It opens as far as it goes. |
| A page is damaged | That page says so; the rest can be read. |
| Too large, not a book, empty | Which of them. |

*(tests: `crates/reading/tests/files.rs`, with every format cut, garbled and lied about.)*

**Words are written again** (`clean.rs`) from a short list of elements. No script, style, frame, form or address of a
book's gets through. A place in one is a number of characters, so it is the same in any size of letters or window.

## 4. The reader (`src/features/reading/reader/`)

| | Pictures | Words |
|---|---|---|
| Shown | Automatic, one page, two pages, a continuous strip, Guided View | One or two columns, or scrolled |
| Set | Direction, fit, first page alone | Letters, lines, line length, four faces, four papers |
| Kept | for each work | for every book |

**Automatic**: a strip when most pages are over twice as tall as wide (2.2); two pages when they fit side by side; else one.
The first page stands alone, as a cover does, and a double page scanned as one stands alone. From right to left when the
book says so or its form does.

| | Keyboard | Pad |
|---|---|---|
| On: the next panel, the rest of a page, a screen of a strip, a page | Space, ↓ | A |
| A whole page | Page Down, Page Up | RB, LB |
| The side pressed | →, ← | D-pad |
| Next, previous part | ], [ | RT, LT |
| Closer, and about the page | + − 0, drag, Ctrl + wheel | right stick |
| Scroll a strip | wheel | left stick |
| Guided View | G | X |
| Contents, how it is shown | T, O | Y, Menu |
| One page, two, a strip, Guided View; fit | 1 2 3 4; W | |
| The bars, full screen, every key | Enter, F, ? | left stick pressed, View |
| Back to the shelf | Esc | B |

**A strip** keeps only the pages near the one looked at, each with its place from the first bytes of its file, so nothing
moves as pages arrive.

**Guided View** (`panels.rs`) divides a page by its clearest gutter and each part again. A gutter is a band of paper, nearly
straight, open at both ends, with a panel's edge along each side. A black line on a page that is not black is a border; bands
close together are a screen of dots. Unsure means the whole page. Panels are found ahead of the page they are on.

**A part ends** when its last page was looked at. What comes next is then one press away, and it is fetched while the one
before is read.

## 5. Chapters from the person's own add-ons (`crates/sources/src/parts.rs`, `crates/downloads/src/chapters.rs`)

A source is asked once for all it has of a work. What it lists is put among the parts that are here, in one language: the
one chosen, else English, else the one with most. A chapter in a volume that is here is not listed.

Opening one asks its source for it, fetches its pages four at a time with how far it has come, and makes a CBZ. It goes in a
cache of 4 GB, least recently read out first. It is not the person's own: it gives no cover, is not on the shelf, and does
not count as on this PC. One that did not come says which page and why, and offers to try again.

## 6. One taste (`crates/taste/src/reading.rs`)

A work and a film lie in one space. What is suggested is ranked by nearness, then pushed a little by three things: how known
it is (0.05), whether its genres are the person's (0.03), and who loves both (0.12: AniList's readers and viewers, MovieLens'
audiences through what was made of what). What the screen made of a loved book is said first, as itself.

- **Reading, For you**: what is being read; on your shelf; saved; the books behind films you loved; from what you watch; and
  what is best known of each kind, for somebody new.
- **Home**: Keep reading, and From what you read. Neither is there for somebody who reads nothing.
- **A film's page**: Made from, and Like it, to read. **A work's page**: On the screen, and Like it, to watch and to read.
- **Search** puts works first, among or after films, by which the words are more likely to mean.

Never suggested: works that fewer than ten encyclopaedias tell of, what a child's profile may not see, and books written to
make a people hated. All of them are found by name.
