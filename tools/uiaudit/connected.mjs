/**
 * Another screen, and a friend (Phase 27), by pad alone: a room opened from a film's page, its panel over the film with
 * what is said typed in it, a friend's pause, a wait for them, and the film sent to a television and brought back.
 * Part of `controller.mjs`; `--connected` there runs only this. Begins on a film's page, and ends there.
 *
 * The friend and the screens are the fake backend's (`fake.mjs`).
 */
export async function connectedByPad(kit) {
  const { B, press, evalJs, waitFor, check, active, lands, calls, steerToButton, fillByPad, shoot, layoutAtSizes, sleep } = kit;
  const room = (part) => evalJs(`__room(${JSON.stringify(part)})`);
  const has = (text) => evalJs(`document.body.textContent.includes(${JSON.stringify(text)})`);
  const open = (label) => evalJs(`!!document.querySelector('[role="dialog"][aria-label=${JSON.stringify(label)}]')`);
  const said = async () => (await active())?.text ?? "";
  const film = (at) => evalJs(`__emit("player-state", ${JSON.stringify({ position: 1200, duration: 5640, paused: false, buffered_until: null,
    volume: 100, muted: false, speed: 1, hwdec: null, ended: false, started: true, chapter: 0, dropped_frames: 0, stall: null,
    elsewhere: null, tracks: [], ...at })})`);

  // The whole flow has films opened and closed before this part begins; alone, it has none.
  const already = (await calls("player_close")).length;
  const closed = async () => (await calls("player_close")).length - already;

  // The room, from the film's page.
  await steerToButton("Watch together");
  await press(B.A);
  await waitFor(() => open("Watch together"), "the room's panel", 25);
  check(await lands("Open a room"), `"Watch together" on a film's page opens its panel, on "Open a room" (${await said()})`);
  await layoutAtSizes("Watch together, before a room");
  await press(B.B);
  await waitFor(async () => !(await open("Watch together")), "the panel to close", 25);
  check(await lands("Watch together"), "B closes it, back where it was opened");
  await press(B.A);
  await waitFor(() => open("Watch together"), "the panel again", 25);
  await lands("Open a room");
  const typed = await fillByPad("A friend's code", "abcd-efgx");
  await steerToButton("Join them");
  await press(B.A);
  await waitFor(() => has("A letter of the code is wrong or missing"), "what is wrong with the code", 25);
  check((await calls("together_join")).at(-1)?.code === typed, `a friend's code is typed by pad (${typed}), and a wrong one is told what is wrong with it`);
  await steerToButton("Open a room");
  await press(B.A);
  check(await lands("Copy"), `a room opens on its code, ready to copy (${await said()})`);
  await shoot("27-room");
  await layoutAtSizes("Watch together, in a room");
  await room({ people: [{ id: 0, name: "Jon", watching: false }, { id: 1, name: "Sam", watching: false }] });
  await press(B.B);
  await waitFor(async () => !(await open("Watch together")), "the panel to close", 25);
  check(await evalJs(`!!document.querySelector('header [aria-label="Watch together, 2 here"]')`), "the masthead says how many are here");
  await crowded(kit);

  // Over the film.
  for (let i = 0; i < 4 && !/^(Play|Resume)/.test(await said()); i++) await press(B.UP);
  const before = (await calls("player_open")).length;
  await press(B.A);
  await waitFor(async () => (await calls("player_open")).length > before, "the player", 25);
  await film({});
  await room({ people: [{ id: 0, name: "Jon", watching: true }, { id: 1, name: "Sam", watching: true }] });
  await press(B.MENU);
  await waitFor(() => open("Player menu"), "the player's menu", 25);
  await steerToButton("Watch together2 here");
  await press(B.A);
  await waitFor(() => open("Watch together"), "the room over the film", 25);
  check(await lands("Copy"), "the player's menu opens the room over the film");
  const holes = async () => ((await calls("player_layout")).at(-1)?.cutouts ?? []).length;
  const without = await holes();
  const pauses = (await calls("player_pause_still")).length;
  let withKeys = 0;
  const line = await fillByPad("Say something", "hello", async () => {
    await sleep(200);
    withKeys = await holes();
    await shoot("27-room-typing");
  });
  await waitFor(async () => (await calls("together_say")).length === 1, "what was typed to be said", 25).catch(() => {});
  if ((await calls("together_say")).length === 0) {
    await steerToButton("Send");
    await press(B.A);
  }
  const told = (await calls("together_say")).at(-1)?.text;
  check(told === "hello", `what is typed by pad is said to the friend ("${told}", from "${line}")`);
  check(withKeys > without, `the keyboard is cut out of the picture while it is up (${without} pieces, then ${withKeys})`);
  check((await calls("player_pause_still")).length === pauses && (await closed()) === 0, "and none of it paused the film or left it");
  // B with the keyboard up puts the keyboard away, not the room, nor the film.
  await steerToButton("Close");
  for (let i = 0; i < 12 && !(await evalJs(`document.activeElement?.getAttribute("aria-label") === "Say something"`)); i++) await press(B.DOWN);
  await press(B.A);
  await waitFor(() => evalJs(`!!document.querySelector('[aria-label="On-screen keyboard"]')`), "the keyboard again", 25);
  await press(B.B);
  await waitFor(() => evalJs(`!document.querySelector('[aria-label="On-screen keyboard"]')`), "the keyboard to go", 25);
  await sleep(200);
  check((await open("Watch together")) && (await closed()) === 0, "B with the keyboard up closes only the keyboard");
  await press(B.B);
  await waitFor(async () => !(await open("Watch together")), "the room to close", 25);

  // What the friend does.
  await film({ paused: true });
  await waitFor(() => has("Paused"), "the friend's pause to show", 25);
  check((await calls("player_pause_still")).at(-1)?.still === "friend", "a friend's pause shows here as one's own");
  await film({ paused: false });
  await waitFor(async () => !(await has("Paused")), "the friend's play to show", 25);
  check((await calls("player_resume_video")).at(-1)?.friend === true, "and so does their play");
  await room({ waiting_for: ["Sam"] });
  await film({ paused: true });
  await waitFor(() => has("Waiting for Sam"), "whom it waits for", 25);
  await sleep(700);
  check(!(await has("Paused")), "a friend whose film is loading is waited for, with a line saying so and no pause screen");
  await shoot("27-waiting");
  await room({ waiting_for: [] });
  await film({ paused: false });

  // A television: not while a friend is here.
  const playOn = async () => {
    await press(B.MENU);
    await waitFor(() => open("Player menu"), "the player's menu", 25);
    const row = await evalJs(`[...document.querySelectorAll('[aria-label^="Play on:"]')][0]?.getAttribute("aria-label")`);
    await steerToButton(row);
    await press(B.A);
    await waitFor(() => open("Play on"), "the screens", 25);
    return row;
  };
  await playOn();
  check(await lands("This PC"), `"Play on" lists this PC first (${await said()})`);
  await press(B.DOWN);
  await press(B.A);
  await waitFor(() => has("Leave the room first"), "why it cannot be sent", 25);
  check((await calls("cast_start")).length === 0, "with a friend here it is not sent, or paused, and the panel says why");
  await press(B.B);
  await evalJs(`__room({ phase: "over", why: "Sam left." })`);
  await playOn();
  await lands("This PC");
  await shoot("27-screens");
  await press(B.DOWN);
  check((await said()).startsWith("Sitting room"), `Down reaches the television (${await said()})`);
  await press(B.A);
  await waitFor(async () => (await calls("cast_start")).length === 1, "it to be sent", 25);
  check((await calls("cast_start"))[0].id === "tv", "A sends the film there");
  const away = { name: "Sitting room", loading: false, made: "this screen does not play this kind of sound" };
  await film({ elsewhere: away });
  await waitFor(() => has("On Sitting room"), "where it plays", 25);
  await sleep(300);
  await shoot("27-elsewhere");
  await press(B.A);
  await waitFor(async () => (await calls("player_action")).at(-1)?.action?.kind === "pause", "a pause there", 25);
  check((await calls("player_action")).at(-1).action.paused === true, "A pauses it there");
  await film({ elsewhere: away, paused: true });
  await playOn();
  check(!(await has("With a friend")), "and with it there, the menu does not offer to watch it with a friend");
  await steerToButton("This PC");
  await press(B.A);
  await waitFor(async () => (await calls("cast_stop")).length === 1, "it to come back", 25);
  check(true, "and \"This PC\" brings it back");
  await film({ paused: false });
  await sleep(200);
  for (let i = 0; i < 4 && (await closed()) === 0; i++) await press(B.B);
  await waitFor(async () => (await closed()) === 1, "the player to close", 25);
  await waitFor(() => evalJs(`!!document.querySelector("main article h1")`), "the film's page", 25);
}

/**
 * Everything that comes and goes in the masthead, there at once: a room, a library scan, downloads and a private session.
 * It has to give way as they come, without the window changing size, and take its words back when they are gone.
 */
async function crowded({ B, press, evalJs, waitFor, check, layoutAtSizes, shoot, sleep }) {
  const click = (find) => evalJs(`(${find}).click()`);
  const words = () => evalJs(`document.querySelector("header").innerText.replace(/\\s+/g, " ").trim()`);
  const over = () => evalJs(`(() => { const h = document.querySelector("header"); return h.scrollWidth - h.clientWidth; })()`);
  const secret = async () => {
    await click(`document.querySelector('header [aria-label="Settings"]')`);
    // Settings opens where it was left.
    const section = `[...document.querySelectorAll('nav[aria-label="Settings sections"] button')].find((b) => b.textContent.trim() === "Profile")`;
    await waitFor(() => evalJs(`!!${section}`), "Settings", 25);
    await click(section);
    const toggle = `[...document.querySelectorAll('[role="switch"]')].find((b) => /Private session/.test(b.getAttribute("aria-label") ?? b.closest("label, div")?.textContent ?? ""))`;
    await waitFor(() => evalJs(`!!${toggle}`), "the private session's switch", 25);
    await click(toggle);
    await sleep(200);
    await press(B.B);
    await waitFor(() => evalJs(`!!document.querySelector("main article h1")`), "the film's page again", 25);
  };
  const plain = await words();
  const downloads = await evalJs(`JSON.stringify(window.__downloads)`);
  await secret();
  await evalJs(`(() => { window.__downloads = Array.from({ length: 12 }, (_, i) => ({ speed: 0, peers: 0, download: { id: i + 1, title: "Film " + i, state: "queued" } }));
    __emit("downloads-changed", null); __emit("library-scan", { folder_id: 1, phase: "identifying", done: 412, total: 1000 }); })()`);
  await waitFor(() => evalJs(`!!document.querySelector('header [aria-label^="Scanning your library"]') && !!document.querySelector('header [aria-label="Downloads, 12 in progress"]')
    && !!document.querySelector('header [aria-label^="Private session"]')`), "all of it in the masthead", 25);
  await sleep(200);
  check((await over()) <= 0, `the masthead gives way as things come into it ("${await words()}")`);
  await shoot("27-masthead");
  await layoutAtSizes("the masthead with a room, a scan, downloads and a private session", "27-masthead-1280");
  await evalJs(`(() => { window.__downloads = ${downloads}; __emit("downloads-changed", null); __emit("library-scan", { folder_id: 1, phase: "done", done: 1000, total: 1000 }); })()`);
  await secret();
  await evalJs(`[...document.querySelectorAll("main button")].find((b) => /^(Play|Resume)/.test(b.textContent.trim())).focus()`);
  await waitFor(async () => (await words()) === plain, "the masthead as it was", 25).catch(() => {});
  check((await words()) === plain, `and takes its words back when they are gone ("${await words()}")`);
}
