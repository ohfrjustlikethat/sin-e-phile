/**
 * Reading by pad alone (Phase 26 E8), in every form it has: the shelves, the list, a work's page, whole pages, two at a
 * time, Guided View, a strip, set words, a chapter from an add-on; and a strip of sixty pages at 60 frames (E2). Part of
 * `controller.mjs`; `--reading` there runs only this.
 *
 * The works are the fake backend's (`fakeReading.mjs`): none of them exists. The pages are `fixtures/reading/panels`.
 */
export async function readingByPad(kit) {
  const { B, press, axis, evalJs, waitFor, check, active, lands, calls, steerToButton, steerToEl, shoot, layoutAtSizes, still, sleep } = kit;
  const has = (text) => evalJs(`document.body.textContent.includes(${JSON.stringify(text)})`);
  const inPad = () => evalJs(`document.documentElement.dataset.input === "pad"`);
  const starting = (where, label) => `(() => [...document.querySelectorAll(${JSON.stringify(where)})]
    .find((x) => (x.getAttribute("aria-label") || x.textContent || "").trim().startsWith(${JSON.stringify(label)})))`;
  const heading = (text) => waitFor(() => evalJs(`document.querySelector("main h1")?.textContent === ${JSON.stringify(text)}`), `the page of ${text}`, 25);
  const surface = (mode) => evalJs(`document.querySelector('[role="document"]')?.dataset.mode ?? null`).then((m) => (mode ? m === mode : m));
  const opened = (mode) => waitFor(() => surface(mode), `the reader, ${mode}`, 30);
  /** Where the book that is open is said to be, since it was opened. */
  const place = async () => {
    const part = (await calls("open_book")).at(-1)?.part;
    return (await calls("keep_book_place")).filter((c) => c.part === part).at(-1)?.at ?? 0;
  };
  /** The place is kept a moment after it changes. */
  const placed = async (want) => {
    await waitFor(async () => want(await place()), "the place kept", 12).catch(() => {});
    return place();
  };
  /** Whether the bar of buttons at the foot says one does this. */
  const hinted = (what) => evalJs(`(document.querySelector(".hints-bar")?.textContent ?? "").includes(${JSON.stringify(what)})`);

  // ---- the shelves ----
  await heading("Reading");
  await waitFor(() => has("On your shelf"), "the shelves", 25);
  await layoutAtSizes("Reading, for you");
  await press(B.DOWN);
  check(!(await evalJs(`!!document.activeElement?.closest("header nav")`)), "Down from the masthead reaches the page");
  await steerToButton("Go on reading");
  await shoot("26-reading");
  await steerToButton("Everything");
  await press(B.A);
  await waitFor(() => evalJs(`document.querySelectorAll('ul[aria-label^="Works"] > li').length === 60`), "every work", 25);
  await layoutAtSizes("every work");
  await steerToEl(starting('ul[aria-label^="Works"] button', "Amber"), "the first work of the list");
  await press(B.RB);
  await sleep(400);
  const letter = ((await active())?.text ?? "").slice(0, 1);
  check(letter === "C", `inside the list RB jumps to the next letter (${letter})`);
  await press(B.RT);
  await waitFor(() => has("Page 2 of 3"), "its second page", 20).catch(() => {});
  check(await has("Page 2 of 3"), "and RT turns its page");
  for (let i = 0; i < 14 && !(await evalJs(`!!document.activeElement?.closest('[role="tablist"]')`)); i++) await press(B.UP);
  await steerToButton("For you");
  await press(B.A);
  await waitFor(() => has("On your shelf"), "the shelves again", 25);

  // ---- a work's page ----
  await steerToButton("More");
  await press(B.A);
  await heading("Harbour Lights");
  await waitFor(() => has("Chapter 4: The Pier"), "what the add-on has", 20);
  check(await lands("Read: Chapter 1"), `the page opens on its main button (${(await active())?.text})`);
  check(await has("3 chapters on this PC, 3 more from Tidewater"), "and says what is here and what an add-on has");
  await layoutAtSizes("a work's page");
  await steerToButton("Chapter 3, on this PC");
  await press(B.X);
  await waitFor(async () => (await calls("mark_read")).length === 1, "the mark", 20).catch(() => {});
  check((await calls("mark_read")).at(-1)?.id === 2003, "X on a chapter marks it read");
  await waitFor(async () => (await active())?.text === "Chapter 3, read", "it said", 15).catch(() => {});
  await press(B.X);
  await waitFor(async () => (await calls("mark_read")).length === 2, "the mark taken off", 20).catch(() => {});
  check((await calls("mark_read")).at(-1)?.read === false && (await inPad()), "and again, not read, in TV mode still");

  // ---- whole pages, two at a time ----
  await steerToButton("Read: Chapter 1");
  await press(B.A);
  await opened("double");
  await waitFor(() => evalJs(`[...document.querySelectorAll('[role="document"] img')].some((i) => i.complete && i.naturalWidth > 0)`), "its first page", 30);
  check(true, "A opens the book, two pages at a time on a wide screen");
  await shoot("26-pages");
  // The place is the first of the two pages showing.
  for (const [button, at, what] of [["A", 2, "A turns to pages 2 and 3"], ["RB", 4, "RB turns the page"], ["LB", 2, "and LB turns it back"],
    ["LEFT", 4, "Left is on, in a book read from the right"], ["RIGHT", 2, "and Right is back"]]) {
    await press(B[button]);
    check((await placed((now) => now === at)) === at, `${what} (at ${await place()})`);
  }
  // Closer, moved about, and the whole page again.
  const scale = () => evalJs(`(() => { const i = document.querySelector('[role="document"] img'); return i ? i.getBoundingClientRect().height / innerHeight : 0; })()`);
  const whole = await scale();
  await axis(3, -1, 700);
  const closer = await scale();
  check(closer > whole * 1.15, `the right stick looks closer (${whole.toFixed(2)} to ${closer.toFixed(2)} of the screen)`);
  await press(B.B);
  await sleep(300);
  check(Math.abs((await scale()) - whole) < 0.03 && (await surface()), "B lets go of it first, and does not leave the book");

  // ---- how it is shown ----
  await press(B.MENU);
  await waitFor(() => evalJs(`!!document.querySelector('[role="dialog"][aria-label="How it is shown"]')`), "how it is shown", 20);
  check(await lands("Automatic"), "Menu opens how it is shown, on what is chosen");
  await layoutAtSizes("how it is shown");
  await steerToEl(starting('[role="dialog"] button', "One page"), "one page");
  await press(B.A);
  await waitFor(() => surface("single"), "one page", 20);
  check((await calls("set_reader_look")).at(-1)?.look.mode === "single", "one page is chosen by pad, and kept");
  await press(B.B);
  check(await surface("single"), "B closes the panel and stays in the book");

  // ---- Guided View (E7) ----
  await press(B.X);
  await opened("panels");
  await waitFor(() => evalJs(`!!document.querySelector("[data-guided]")`), "the first panel", 20).catch(() => {});
  await sleep(500);
  const look = () => evalJs(`(() => { const r = document.querySelector('[role="document"] img').getBoundingClientRect(); return [r.x, r.y, r.width].map(Math.round).join(","); })()`);
  const first = await look();
  await press(B.A);
  await sleep(700);
  const second = await look();
  check(first !== second && (await place()) <= 3, `X begins Guided View, and A moves to the next panel of the same page (${first} to ${second})`);
  await shoot("26-guided");
  await press(B.X);
  await opened("double").catch(() => {});
  check((await surface()) !== "panels", "X again shows whole pages");

  // ---- what is in it ----
  await press(B.Y);
  await waitFor(() => evalJs(`!!document.querySelector('[role="dialog"][aria-label="In this book"]')`), "the contents", 20);
  await steerToButton("Page 9");
  await press(B.A);
  check((await placed((at) => at === 9)) === 9, `Y lists its pages, and A goes to one (${await place()})`);
  check(!(await evalJs(`!!document.querySelector('[role="dialog"]')`)) && (await surface()), "which closes the list, and the book is there");

  // ---- the end, and on to the next ----
  await press(B.A);
  await waitFor(() => has("The end of Chapter 1"), "the end of the chapter", 20);
  check(await lands("Go on reading"), "after the last page, the next chapter is a press away");
  await layoutAtSizes("after the last page");
  await press(B.A);
  await waitFor(async () => (await calls("open_book")).at(-1)?.part === 2002, "chapter 2", 20).catch(() => {});
  check((await calls("open_book")).at(-1)?.part === 2002, "and A opens it");
  check((await calls("put_book_down")).some((c) => c.part === 2001 && c.at === c.of), "the one before was finished");
  await opened();
  await press(B.RT);
  await waitFor(async () => (await calls("open_book")).at(-1)?.part === 2003, "chapter 3", 20).catch(() => {});
  check((await calls("open_book")).at(-1)?.part === 2003, "RT goes to the next chapter");
  await opened();
  await press(B.B);
  await heading("Harbour Lights");
  check(!(await surface()), "B leaves the book for its page");
  check((await lands("Go on: Chapter 2")) && (await inPad()), `with the focus on what comes next (${(await active())?.text})`);

  // ---- a chapter from an add-on ----
  await steerToButton("Chapter 4: The Pier");
  await evalJs(`void (window.__bookSlow = 700)`);
  await press(B.A);
  await waitFor(() => has("of 9 pages"), "how far it has come", 20);
  check(await has("Chapter 4 · from Tidewater"), "a chapter from an add-on says where it comes from, and how far it is");
  check((await calls("take_part")).at(-1)?.part.chapter === 4, "it is made a part of the work");
  await layoutAtSizes("a chapter on its way");
  await opened();
  check(true, "and opens when it is here");
  await press(B.B);
  await heading("Harbour Lights");
  await press(B.B);
  await waitFor(() => has("On your shelf"), "the shelves", 25);

  // ---- a strip (E2) ----
  await steerToEl(starting("main button", "Night Ferry"), "the webtoon");
  await press(B.A);
  await heading("Night Ferry");
  await waitFor(async () => ((await active())?.text ?? "").includes("Read") || ((await active())?.text ?? "").includes("Go on"), "its main button", 20).catch(() => {});
  await press(B.A);
  await opened("strip");
  await waitFor(() => evalJs(`[...document.querySelectorAll('[role="document"] img')].some((i) => i.complete && i.naturalWidth > 0)`), "its first page", 30);
  const scroller = `[...document.querySelectorAll('[role="document"], [role="document"] *')].find((e) => e.scrollHeight > e.clientHeight * 3 && getComputedStyle(e).overflowY !== "visible")`;
  const down = () => evalJs(`${scroller}?.scrollTop ?? -1`);
  const top = await down();
  await press(B.A);
  await sleep(700);
  const step = (await down()) - top;
  check(step > 300, `A goes down most of a screen of it (${Math.round(step)} px)`);
  await axis(1, 1, 900);
  check((await down()) > top + step + 300, `and the left stick scrolls it (${Math.round((await down()) - top - step)} px)`);
  // Somebody who wants nothing to move is taken there at once: seen from the frame after the press, it is there or not yet.
  await still(true);
  const from = await down();
  await evalJs(`void (window.__seen = new Set(), ${scroller}.addEventListener("scroll", (e) => window.__seen.add(Math.round(e.target.scrollTop))))`);
  await press(B.A);
  await sleep(500);
  const steps = await evalJs(`window.__seen.size`);
  check((await down()) > from + 300 && steps === 1, `under reduced motion A goes there in one step (${steps})`);
  await still(false);
  const run = await evalJs(`(async () => {
    const el = ${scroller}; const out = []; let last = performance.now(); let blank = 0;
    // Three screens a second, which is faster than anybody reads.
    for (let i = 0; i < 360; i++) {
      el.scrollTop += 54;
      await new Promise((r) => requestAnimationFrame(r));
      const now = performance.now(); out.push(now - last); last = now;
      const y = innerHeight / 2;
      const at = [...el.querySelectorAll("img")].find((i) => { const r = i.getBoundingClientRect(); return r.top <= y && r.bottom >= y; });
      if (!at || !at.complete || at.naturalWidth === 0) blank++;
    }
    const f = out.slice(1).sort((a, b) => a - b);
    return { frames: f.length, slow: f.filter((x) => x > 25).length, median: f[f.length >> 1], worst: Math.round(f.at(-1)), blank,
      images: el.querySelectorAll("img").length };
  })()`);
  check(run.slow <= 4, `19,000 px of strip: ${run.slow} of ${run.frames} frames over 25 ms (four allowed), median ${run.median.toFixed(1)} ms, worst ${run.worst} ms (E2)`);
  check(run.blank <= 4, `with a page always in the middle of the screen (${run.blank} frames without)`);
  check(run.images <= 24, `and only the pages near it kept (${run.images} of 60)`);
  await shoot("26-strip");
  await press(B.B);
  await heading("Night Ferry");
  await press(B.B);
  await waitFor(() => has("On your shelf"), "the shelves", 25);

  // ---- set words ----
  await steerToEl(starting("main button", "The Long Water"), "the novel");
  await press(B.A);
  await heading("The Long Water");
  await waitFor(async () => /^(Read|Go on)/.test((await active())?.text ?? ""), "its main button", 20).catch(() => {});
  await press(B.A);
  await opened("words");
  await waitFor(() => has("The river had been up"), "its first words", 20);
  const start = await place();
  await press(B.A);
  check((await placed((at) => at > start)) > start, "A turns a page of words");
  await shoot("26-words");
  await press(B.MENU);
  await waitFor(() => evalJs(`!!document.querySelector('[role="dialog"][aria-label="How it is set"]')`), "how it is set", 20);
  const was = await place();
  await layoutAtSizes("how it is set");
  await sleep(700);
  check((await place()) === was, `three other sizes of window leave it at the same words (${was}, and ${await place()})`);
  check(await has("Close") && !(await hinted("On")), "and the buttons it shows are the panel's own");
  await steerToEl(`(() => document.querySelector('[role="radiogroup"][aria-label="Paper"] [role="radio"]:last-child'))`, "paper");
  await press(B.A);
  await sleep(300);
  check((await calls("set_reader_type")).at(-1)?.set.paper === "paper", "the paper is chosen by pad");
  await shoot("26-paper");
  await press(B.B);
  const size = (await calls("set_reader_type")).at(-1)?.set.size;
  await axis(3, -1, 500);
  await sleep(200);
  check((await calls("set_reader_type")).at(-1)?.set.size > size, `the right stick makes the letters larger (${size} to ${(await calls("set_reader_type")).at(-1)?.set.size})`);
  await press(B.Y);
  await waitFor(() => evalJs(`!!document.querySelector('[role="dialog"][aria-label="In this book"]')`), "its chapters", 20);
  await steerToEl(starting('[role="dialog"] button', "The Sea"), "the last chapter");
  await press(B.A);
  check((await placed((at) => at > 20000)) > 20000, `Y lists its chapters, and A goes to one (${await place()})`);
  for (let i = 0; i < 3 && (await surface()); i++) await press(B.B);
  await heading("The Long Water");
  check(true, "B leaves it");
  await press(B.B);
  await waitFor(() => has("On your shelf"), "the shelves", 25);
  for (let i = 0; i < 14 && !(await evalJs(`!!document.activeElement?.closest("header nav")`)); i++) await press(B.UP);
}
