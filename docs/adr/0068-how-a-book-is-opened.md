# 0068 — How a book is opened, drawn and fetched

- **Status:** Accepted 2026-12-27 (ADR-0040: decided and recorded, not waited on).
- **Date:** 2026-12-27
- **Phase:** 26

## Context

Nine kinds of file, all of them from strangers: an archive can be a bomb, an EPUB is a web site, a MOBI is a database
from 1996. UnRAR's source may not be used in a GPL program. A page of a book is several megabytes, and a webtoon has
hundreds to scroll through.

## Decision

1. **One crate opens everything** (`crates/reading`), in Rust, told apart by first bytes and never by name. RAR by `rars`,
   7z by `sevenz-rust2`, both openly licensed. **PDF is drawn by Windows' own renderer**, so none is carried.
2. **A zip is read where it stands; RAR and 7z are unpacked in order** by a thread, and the first pages are read while the
   rest come. Bounds: 256 MB a file, 8 GB a book, 50,000 files. A zip cut short is read as far as it goes.
3. **Words are written again, not passed on.** What reaches the page is made here from a short list of elements; no script,
   style, frame, form or address from a book gets through, and nothing in one can reach the network.
4. **DRM is refused by name** before anything else is read, and never worked around (ADR-0044).
5. **Pages come over an address of the app's own**, at the size they are shown. Only the pages near the one looked at are
   in the window.
6. **Guided View divides a page by its gutters** (`panels.rs`), with no model: 26 of 29 held-out pages right. Unsure means
   the whole page, which is never wrong.
7. **A place in a book of words is a number of characters**, so it is the same in any size of letters and window.
8. **A chapter is asked of the person's own add-ons as an episode is** (`docs/specs/addon-protocol.md`): a source says once
   which parts it has, and answers for one with pictures or a file. Only web addresses are taken. The app names, ships and
   suggests no source (§2.1).
9. **What is fetched to be read is a cache**, as a stream is (ADR-0057): 4 GB, least recently read out first, the place
   kept. It is not the person's: no cover, not on the shelf, not "on this PC".

## Options not taken

- **A panel model** (a YOLO trained on manga): better on borderless pages, a download of tens of megabytes, and trained on
  scans whose licence is not known.
- **pdf.js or PDFium**: 3 to 30 MB for what Windows already has. The cost: a PDF is drawn as Windows draws it.
- **The book's own styles**: truer to the publisher, and a stranger's CSS over the app.
- **A tray of downloads for chapters**: keeping a whole series is not offered. On `known_debt`.

## Consequences

- A comic printed with panels that touch, as a newspaper's were in 1908, is mostly not guided well (1 of 5).
- An EPUB's fixed layout is shown as pictures when its pages hold one each, and as words when they do not.
- A torrent is not taken for a chapter, and says so.
