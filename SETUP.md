# Setting up sin·e·phile

Everything the app needs or can use, where to get each piece from its official source, and how
to add it to the app. **Most of it is optional**, and the app says so where it matters. This is
for using the app; building it from source is [`docs/SETUP.md`](docs/SETUP.md).

> **sin·e·phile comes with no content sources.** It names none and links to none. It plays your
> own files, public-domain films from the Internet Archive, and whatever add-ons **you** choose
> to add by their address. What you add is your responsibility.

---

## The essentials

### 1. Windows 10 or 11, with WebView2

The app's screens run in Microsoft's WebView2. Windows 10 and 11 usually have it already.

- **Get it:** [WebView2 Evergreen Runtime](https://developer.microsoft.com/microsoft-edge/webview2/)
  (Microsoft).
- **Add it to the app:** nothing to do; the app finds it.

### 2. FFmpeg

Reads your files (length, tracks), lines subtitles up with the speech, and makes the scrub-bar
previews.

- **Get it:** in a terminal, `winget install Gyan.FFmpeg`, or the official builds linked from
  [ffmpeg.org/download.html](https://ffmpeg.org/download.html).
- **Add it to the app:** nothing to do, as long as `ffmpeg` and `ffprobe` are on your PATH
  (winget does this). Open a new terminal and run `ffmpeg -version` to check.

### 3. libmpv (the player)

The video player itself.

- **Get it:** a release build comes with it. From source, `python tools/mpv/fetch.py` fetches the
  pinned build from the
  [mpv-winbuild-cmake releases](https://github.com/shinchiro/mpv-winbuild-cmake/releases) and
  checks its checksum.
- **Add it to the app:** `libmpv-2.dll` beside `sin-e-phile.exe`, or in a `lib` folder beside it.
  To use one elsewhere, set the `SINEPHILE_LIBMPV` environment variable to its full path.

### 4. The catalogue

Every film and series the app knows about, from IMDb's free datasets.

- **Get it:** the app downloads and builds it itself on first launch, then **keeps it current on
  its own**: it checks every hour and adds new titles and episodes when IMDb publishes them,
  about once a day. Settings → Catalogue shows when it last changed, with **Refresh now**.
- **Licence:** IMDb's datasets are for personal, non-commercial use. Your copy stays on your PC.

---

## Making it yours

### 5. Your films and shows on this PC

- **Add them:** first run, step 3, or **Settings → Library → Add a folder…**. The app reads the
  folder at once. Shows are read from their folders:
  `Show (Year)/Season 1/Show - S01E01 - Title.mkv`. Featurettes, trailers and other extras are
  left out. Anything it cannot place for certain waits for you in **Check them**.

### 6. Sources: add-ons, by their address

An add-on lets the app find a film to stream or download. **The app suggests none.**

- **Add one:** first run, step 4, or **Settings → Sources → Add a source**. Paste the add-on's
  address (it ends in `manifest.json`). The app fetches it and shows you what it offers **before**
  you add it. Turn sources on or off, and put them in your order, in the same place.
- **Without one:** a film that is not on your PC (and not in the Internet Archive) says
  "Nothing you have set up can play or download this yet", with an **Add a source** button.

### 7. Subtitles: an OpenSubtitles key (optional)

For a film with no subtitles of its own in your languages.

- **Get it:** a free account at OpenSubtitles, then its API consumers page. In the app, **Get a free
  key** opens that page.
- **Add it to the app:** first run, step 5, or **Settings → Subtitles → OpenSubtitles**. It is
  checked as you save it; a refused key is not saved. Free accounts have a small daily download
  allowance, which Settings shows.
- **In the player:** **Menu** (≡ on a controller) → Subtitles: **Find subtitles**, **Load a
  file…**, **Align again**, timing in 0.1 s steps, and the style (size, position, colour, outline,
  box, font), kept for your profile.

### 8. What's showing now: a TMDB key (optional)

The catalogue knows each film's year; TMDB knows what is in cinemas and on the air this week.

- **Get it:** a free account at TMDB, then **Settings → API** on its site. In the app, **Get a free
  key** opens that page. Paste the **API Key** (32 characters).
- **Add it to the app:** first run, step 6, or **Settings → TMDB**. It is checked as you save it.
  Then Home's **New releases** starts with what is showing now, refreshed daily, and a title's page says which services
  show it in your country (**Where to watch**). Removing the key
  removes what it fetched.
- No key comes with the app; yours is kept on this PC, for your profile only.

### 9. Downloads: the built-in engine, or your own qBittorrent (optional)

- **Built in:** works with no setup. Downloads go to the `data` folder beside the app.
- **Your own qBittorrent:** if you already use it, **Downloads → Settings** (or first run, step 7):
  its Web UI address, user and password, and **Check**. The app uses it only to move files; it
  never reads its search plugins, feeds or tracker lists.
- **Get qBittorrent:** from its official website (search for "qBittorrent download").

### 10. Live channels (optional)

Television from a playlist **you** have: from your internet or television provider, a service you subscribe to, or your
own tuner's software. **The app comes with none and suggests none.**

- **Add it to the app:** **Live**, then paste the playlist's address, choose the file, or sign in with the server, name
  and password you were given. A programme guide comes with most lists; if yours has a separate one, its address goes
  in the same place.
- **It is kept like a password.** A playlist's address usually has your sign-in in it, so it is stored encrypted for
  your Windows account, and never written to a log. On another PC you will be asked for it again.
- **Recordings** go to `Recordings` in the app's data folder and are in your library when they are over. The PC wakes
  for one; it cannot if it is switched off.

### 11. Manga, comics and books (optional)

- **Your own files:** **Settings → Library → Add a folder…**. A folder of manga, comics or books is told apart by what
  is in it; if yours holds PDFs or scanned pages in folders, switch on **Folder of books** beside it. Name files as most
  people do ("Series v03.cbz", "Series 12.5.cbz", "Series #4.cbz") and they land on the right shelf; a wrong one is
  put right at the foot of its page.
- **What is refused:** a book bought with copy protection (DRM). The app says so and does not open it.
- **AniList (optional):** **Settings → Profiles**, under AniList, says how to make an access of your own, in about a minute. What you read,
  finish and rate then goes both ways. Nothing on your list there is ever lowered.
- **MyAnimeList (optional):** export your manga list on its site, and choose the file under
  **Settings → Profiles → Import your history**. It can be the `.xml.gz` as it came.
- Chapters can also come from an add-on **you** install, as films do. **The app comes with none and suggests none.**

### 12. A VPN (optional, recommended for torrents)

- **Add it to the app:** **Settings → Network**: choose your VPN's network adapter. Torrent
  traffic is then bound to it, and **stops if the VPN drops** rather than leaving by your ordinary
  connection.

### 13. An Xbox controller (optional)

- **Add it:** connect it (USB or Bluetooth). The whole app works with it: the D-pad and left stick
  move, **A** chooses, **B** goes back, the **right stick scrolls**. In the player, **↑ ↓** volume,
  **← →** seek, **Y** subtitles, **X** sound, **LB / RB** previous and next episode, **Menu** the
  full panel. On a channel, **↑ ↓** and **LB / RB** change channel, **Y** lists the channels and **X** records.
  In a book, **A** goes on, **LB / RB** turn whole pages, **LT / RT** change chapter, the **right stick** looks closer, **X** is
  Guided View and **Y** lists the pages.

### 14. A television or a Chromecast (optional)

- **Have it on the same network** as this PC, and switched on. In the player, **Play on** lists what answers.
- **Windows' firewall asks once** whether to let sin·e·phile be reached on private networks: say yes, or the television cannot
  fetch the film. If you said no, change it under **Windows Security → Firewall → Allow an app**.
- Your network must be marked **private** in Windows (**Settings → Network → its properties**).

### 15. Watching with a friend (optional)

- You both need sin·e·phile and **your own copy** of the film. **Watch together** is on a film's page and in the player (**W**).
  One opens a room and sends the code; the other pastes it.
- It goes through your router, which is asked to open a door for as long as the room is open (**UPnP**; most routers have it on).
  The app says when that did not work. Then either the friend opens the room instead, or one of you runs the relay
  (`docs/specs/connected.md`, section 3) and writes its address under **Settings → Network → Watch together**.

---

## Checking it all

From the source folder, `python tools/doctor/doctor.py` lists what is present and what is
missing, with how to fix each.
