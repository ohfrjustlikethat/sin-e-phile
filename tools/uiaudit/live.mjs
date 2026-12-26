/**
 * Live Channels by pad alone (Phase 25): a playlist typed in, five thousand channels walked, the guide, a recording,
 * and the channel player, which is a remote's own ground. Part of `controller.mjs`; `--live` there runs only this.
 *
 * The channels and their guide are the fake backend's (`fake.mjs`): none of them exists.
 */
export async function liveByPad(kit) {
  const { B, press, evalJs, waitFor, check, active, lands, calls, steerToButton, steerToEl, fillByPad, shoot, layoutAtSizes, sleep } = kit;
  const has = (text) => evalJs(`document.body.textContent.includes(${JSON.stringify(text)})`);
  const inPad = () => evalJs(`document.documentElement.dataset.input === "pad"`);
  const open = async () => (await calls("live_open")).at(-1)?.id;
  /** A button by the start of its label: a channel's says what is on, which changes with the hour. */
  const starting = (where, label) => `(() => [...document.querySelectorAll(${JSON.stringify(where)})]
    .find((x) => (x.getAttribute("aria-label") || x.textContent || "").trim().startsWith(${JSON.stringify(label)})))`;

  check(await has("Television, from a playlist"), "Live begins with what it is for, and a playlist's form");
  await layoutAtSizes("Live, before a playlist");
  await press(B.DOWN);
  check(!(await evalJs(`!!document.activeElement?.closest("header")`)), "Down from the masthead reaches the page");
  const ADDRESS = "https://tv.example/a.m3u";
  const typed = await fillByPad("The playlist's address", ADDRESS);
  await steerToButton("Add");
  await press(B.A);
  await waitFor(() => evalJs(`!!document.querySelector('[data-line="0"] button')`), "the channels", 25);
  check(typed === ADDRESS && (await calls("live_add")).length === 1, `a playlist's address is typed and added by pad (${typed})`);
  check(await has("5,000 channels"), "and its five thousand channels are there");
  await layoutAtSizes("the channels");

  // E1: five thousand channels, of which only what is on the screen is in the page.
  await steerToEl(starting('[data-line="0"] button', "Harbour News"), "the first channel");
  const place = () => evalJs(`Number(document.activeElement?.closest("[data-line]")?.dataset.line ?? -1)`);
  await press(B.DOWN);
  await press(B.DOWN);
  // The audits hide every scroll bar; what the page asks of one is all that can be checked here.
  const bars = `[...document.querySelectorAll("[data-rail-viewport], aside[aria-label=Filters], main")].map((e) => getComputedStyle(e).scrollbarWidth)`;
  check((await evalJs(`(() => { const r = ${bars}; return r.includes("none") && !r.includes("thin"); })()`)), "a rail has no scroll bar, and no bar is Windows' own with arrows");
  check((await place()) === 2, `the D-pad walks the channels (line ${await place()})`);
  for (let i = 0; i < 4; i++) await press(B.RT);
  await waitFor(async () => (await place()) === 34, "four screens down", 20).catch(() => {});
  check((await place()) === 34, `RT goes down a screen of them at a time (line ${await place()})`);
  const mounted = await evalJs(`document.querySelectorAll('ul[aria-label="Channels"] > li').length`);
  check(mounted < 60, `of 5,000 channels ${mounted} are in the page (E1)`);
  const run = await evalJs(`(async () => {
    const main = document.querySelector("main"); const out = []; let last = performance.now();
    for (let i = 0; i < 150; i++) {
      main.scrollTop += 90;
      await new Promise((r) => requestAnimationFrame(r));
      const now = performance.now(); out.push(now - last); last = now;
    }
    await new Promise((r) => setTimeout(r, 400));
    const lines = [...document.querySelectorAll('ul[aria-label="Channels"] > li')];
    return { slow: out.slice(1).filter((x) => x > 25).length, frames: out.length - 1, worst: Math.round(Math.max(...out.slice(1))),
      named: lines.filter((l) => l.querySelector("button")).length, lines: lines.length };
  })()`);
  check(run.slow <= 3, `scrolling through 13,500 px of channels: ${run.slow} of ${run.frames} frames over 25 ms (three allowed), worst ${run.worst} ms (E1)`);
  check(run.named === run.lines, `and every line has its channel once it stops (${run.named} of ${run.lines})`);

  // A channel's own panel, on X, and back to the channel.
  await evalJs(`document.querySelector("main").scrollTo(0, 0)`);
  await sleep(300);
  await evalJs(`document.querySelector('[data-line="1"] button').focus()`);
  await press(B.X);
  check(await evalJs(`!!document.querySelector('[role="dialog"] [data-first]')`), "X on a channel opens what can be done with it");
  check(await inPad(), "and X, sent on as the menu key, does not end TV mode");
  await press(B.B);
  check(!(await evalJs(`!!document.querySelector('[role="dialog"]')`)) && (await lands("Quiet Cinema")), "B closes it, back on the channel");
  check(await inPad(), "and TV mode is still on");

  // The guide (E2).
  await steerToButton("Guide");
  await press(B.A);
  await waitFor(() => evalJs(`!!document.querySelector('[role="gridcell"]')`), "the guide", 25);
  await layoutAtSizes("the guide");
  for (let i = 0; i < 6 && !(await evalJs(`document.activeElement?.getAttribute("role") === "gridcell"`)); i++) await press(B.DOWN);
  const cell = async () => {
    const a = (await active())?.text ?? "";
    return { said: a, at: await evalJs(`document.activeElement?.dataset?.at ?? ""`) };
  };
  const first = await cell();
  check(first.at.startsWith("0:"), `Down from the days lands on what is on now (${first.said})`);
  await press(B.RIGHT);
  const next = await cell();
  check(next.at.startsWith("0:") && next.at !== first.at, `Right is the programme after it (${next.said})`);
  await press(B.DOWN);
  await press(B.DOWN);
  const below = await cell();
  check(below.at.startsWith("2:"), `Down is the channel below, at the same hour (${below.said})`);
  await shoot("25-guide");
  await press(B.X);
  await waitFor(() => evalJs(`!!document.querySelector('[role="dialog"]')`), "the programme's panel", 20);
  await steerToButton("Record");
  await press(B.A);
  await waitFor(async () => (await calls("live_record")).length === 1, "the recording asked for", 20);
  check((await calls("live_record"))[0].channelId === 3 && (await calls("live_record"))[0].start !== null,
    "a programme is set to record from the guide, by pad");
  await press(B.B);
  check(await lands(below.said.split(",")[0]), "B goes back to the programme");
  const before = await evalJs(`document.querySelector('[role="grid"]').scrollLeft`);
  await press(B.RT);
  await sleep(300);
  check((await evalJs(`document.querySelector('[role="grid"]').scrollLeft`)) > before, "RT goes hours on");
  await press(B.LT);
  await sleep(300);

  // Watching (E3, E5): the pad is a television's remote.
  for (let i = 0; i < 4 && !(await cell()).at.startsWith("0:"); i++) await press(B.UP);
  for (let i = 0; i < 6 && (await cell()).at !== first.at; i++) await press(B.LEFT);
  await press(B.A);
  await waitFor(async () => (await open()) === 1, "the channel to be opened", 20);
  await waitFor(() => evalJs(`!document.querySelector("h1")`), "its picture", 20);
  check(true, "A on what is on now opens the channel");
  await shoot("25-watching");
  await press(B.UP);
  await waitFor(async () => (await open()) === 2, "the next channel", 20).catch(() => {});
  check((await open()) === 2, `Up is the next channel (${await open()})`);
  await press(B.LB);
  await waitFor(async () => (await open()) === 1, "the channel before", 20).catch(() => {});
  check((await open()) === 1, `and LB the one before (${await open()})`);
  await sleep(300);
  await press(B.A);
  check((await calls("live_pause")).at(-1)?.paused === true, "A pauses it");
  await press(B.A);
  check((await calls("live_pause")).at(-1)?.paused === false, "and plays on");
  await press(B.LEFT);
  check((await calls("live_seek")).length === 1, "Left goes back within what is kept");
  await press(B.X);
  await waitFor(async () => (await calls("live_record")).length === 2, "the recording", 20).catch(() => {});
  check((await calls("live_record")).at(-1)?.channelId === 1, "X records what is on");
  await press(B.Y);
  await waitFor(() => evalJs(`!!document.querySelector('[role="dialog"][aria-label="Channels"]')`), "the channels over the picture", 20);
  check(await lands("1HNHarbour News"), "Y lists the channels over the picture, on this one");
  await shoot("25-list-over");
  for (let i = 0; i < 8; i++) await press(B.DOWN);
  await press(B.A);
  await waitFor(() => has("This channel did not come"), "the card of a channel that does not come", 25);
  check((await open()) === 9 && (await has("It did not answer in ten seconds.")), "a channel that does not come says why (E5)");
  check(await lands("Next channel"), "with the next one a press away");
  await press(B.A);
  await waitFor(async () => (await open()) === 10, "the next channel", 20).catch(() => {});
  check((await open()) === 10, "and A opens it");
  await waitFor(() => evalJs(`!document.querySelector("h1")`), "its picture", 20);
  // The first key after the pad ends TV mode inside its own event; it was lost (Phase 25).
  await kit.key("1");
  await kit.key("7");
  check((await evalJs(`document.querySelector('[role="status"][aria-label^="Channel "]')?.textContent`)) === "17",
    "a number typed after the pad was used keeps its first digit");
  await kit.key("Enter");
  await waitFor(async () => (await open()) === 17, "channel 17", 20).catch(() => {});
  check((await open()) === 17, "and Enter goes to it");
  await press(B.MENU);
  await waitFor(() => has("As large as your connection carries").then((x) => x || has("as large as your connection carries")), "the menu", 20);
  check(true, "Menu opens its picture and sound");
  await press(B.B);
  await press(B.B);
  await waitFor(() => evalJs(`!!document.querySelector('[role="grid"]')`), "the guide again", 25);
  check((await calls("player_close")).length > 0, "B leaves the channel for the guide");
  check(await inPad(), "in TV mode still");
  await waitFor(async () => ((await active())?.text ?? "").includes("Harbour News 3"), "the channel just watched", 15).catch(() => {});
  check(((await active())?.text ?? "").includes("Harbour News 3"), `on the channel that was watched, not where it began (${(await active())?.text})`);

  // What was set to record, and stopping it.
  await steerToButton("Recordings");
  await press(B.A);
  await waitFor(() => has("Recording now"), "the recordings", 20);
  await layoutAtSizes("the recordings");
  await steerToButton("Stop");
  await press(B.A);
  await waitFor(async () => (await calls("live_stop_recording")).length === 1, "the recording stopped", 20);
  check(true, "a recording is stopped by pad");
  await steerToButton("Playlists");
  await press(B.A);
  await waitFor(() => has("It sends 2 channels at a time."), "the playlists", 20);
  await layoutAtSizes("the playlists");
  for (let i = 0; i < 8 && !(await evalJs(`!!document.activeElement?.closest("header nav")`)); i++) await press(B.UP);
}
