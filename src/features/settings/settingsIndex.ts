import type { SettingsSection } from "@/lib/store";

/**
 * Every setting, with the section it is in and one line on what it does (Appendix F, I55): what Settings' search
 * finds. `label` is the setting's own words on screen, so a found setting is found again on its page.
 */
export interface IndexedSetting {
  section: SettingsSection;
  label: string;
  says: string;
}

/** Only on a PC that runs them: found nowhere else, or its search would point at nothing (Phase 23 E4). */
export const WHO_IS_ON_SCREEN = "Who is on screen";
export const MADE_ON_THIS_PC = "Made on this PC";

export const SETTINGS_INDEX: IndexedSetting[] = [
  { section: "profile", label: "Profiles", says: "Who watches here: names, colours, a picture, a kids profile, a PIN." },
  { section: "profile", label: "Kids profile", says: "Only titles suitable for children, and no way into Settings." },
  { section: "profile", label: "PIN (optional, four digits)", says: "A PIN to open this profile." },
  { section: "profile", label: "Import", says: "Bring ratings and history in from Letterboxd, Trakt, IMDb, MyAnimeList, Netflix or Kodi." },
  { section: "profile", label: "From your Jellyfin server", says: "What you played on your own Jellyfin server, with an API key from it." },
  { section: "profile", label: "Export for Letterboxd", says: "Your films, ratings, watchlist, tags and lists, as Letterboxd imports them." },
  { section: "profile", label: "Export for MyAnimeList or AniList", says: "Your anime with each status, as MyAnimeList and AniList import them." },
  { section: "profile", label: "Home", says: "Rails hidden from Home, shown again; Home's own order back." },
  { section: "profile", label: "Run the first run again", says: "The setup from the first launch, step by step." },
  { section: "library", label: "Library", says: "The folders of films and shows on this PC, scanned and kept current." },
  { section: "library", label: "Or type its path", says: "Add a library folder by typing where it is." },
  { section: "library", label: "Catalogue", says: "The films and shows the app knows, and when each source last updated." },
  { section: "library", label: "Search by meaning", says: "Describe a film in your own words and find it." },
  { section: "library", label: "Show posters", says: "Posters without a key; the poster service sees only which titles." },
  { section: "library", label: "TMDB API key", says: "Your own key: posters, cast photos, and what is on this week." },
  { section: "addons", label: "Add a source", says: "Paste an add-on's address; the app suggests none." },
  { section: "addons", label: "Sources, in the order they are asked", says: "Each source on or off, and its order." },
  { section: "addons", label: "Check my lists for new sources daily", says: "Ask the sources each day what on your lists has become available." },
  { section: "addons", label: "Your links", says: "Your own addresses for films, with a title and year." },
  { section: "playback", label: "Preferred quality", says: "The quality chosen first when a film has several." },
  { section: "playback", label: "Show source details on film pages", says: "The technical facts of each source." },
  { section: "playback", label: "Play the next episode automatically", says: "A series goes on after the credits." },
  { section: "subtitles", label: "Languages you read, in order", says: "The subtitles looked for, first to last." },
  {
    section: "subtitles",
    label: "Show subtitles even when the film is in one of these",
    says: "Subtitles on even for a language you read.",
  },
  { section: "subtitles", label: "Font", says: "The typeface subtitles are set in." },
  { section: "subtitles", label: "Size", says: "How large subtitles are." },
  { section: "subtitles", label: "Height", says: "How high on the picture subtitles sit." },
  { section: "subtitles", label: "Dark box behind the text", says: "A box behind subtitles, for bright pictures." },
  { section: "subtitles", label: "API key", says: "Your OpenSubtitles key, to find subtitles for any film." },
  { section: "subtitles", label: MADE_ON_THIS_PC, says: "Subtitles written from a film's own sound, when it has none." },
  { section: "downloads", label: "Downloading at once", says: "How many downloads run together." },
  { section: "downloads", label: "Space to set aside, GB", says: "How much of the disk downloads may use." },
  { section: "downloads", label: "Clear watched downloads to stay within it", says: "Watched downloads deleted, largest first, when over." },
  { section: "downloads", label: "Closing the window while downloads run", says: "Ask, keep downloading in the tray, or quit." },
  { section: "downloads", label: "Streamed films kept, at most", says: "The cache of streamed films, oldest out first." },
  { section: "downloads", label: "Web UI address", says: "Your own qBittorrent, to download with instead." },
  { section: "network", label: "Use only this network adapter", says: "Downloads stop if your VPN's adapter drops." },
  { section: "network", label: "When a download finishes", says: "Stop sharing, share back what it took, for a day, or keep." },
  { section: "network", label: "Download limit, KB/s", says: "The most downloads may take of your connection." },
  { section: "network", label: "Upload limit, KB/s", says: "The most sharing may send." },
  { section: "network", label: "Peers per torrent", says: "How many others one download talks to." },
  { section: "network", label: "Relay", says: "For watching together when neither router lets the other in." },
  { section: "profile", label: "Your Trakt app's client id", says: "Trakt through your own Trakt app: its client id, no secret." },
  { section: "profile", label: "Sign in with Trakt", says: "Approve a code on Trakt; your watches, ratings and watchlist then sync both ways." },
  { section: "profile", label: "Sync now", says: "Sync with Trakt now, and see what moved, what waits and what differs." },
  { section: "controller", label: "Navigation sounds", says: "A quiet tick as focus moves with the controller." },
  { section: "controller", label: "Sound volume", says: "How loud the navigation sounds are." },
  { section: "controller", label: "Rumble", says: "A light rumble when you select something." },
  { section: "controller", label: "Full screen when the controller is picked up", says: "TV mode fills the screen." },
  { section: "controller", label: "Always show button hints", says: "The hints stay instead of fading once learnt." },
  { section: "controller", label: "Keys in the player", says: "Change the player's keys." },
  { section: "controller", label: "Buttons in the player", says: "Swap what X, Y, the bumpers and triggers do." },
  { section: "controller", label: "Voice search", says: "What hears the voice key; Whisper on a fast PC." },
  { section: "playback", label: "Sound", says: "Which output films play through: speakers, headphones, a TV." },
  { section: "playback", label: "Pass surround sound to a receiver", says: "Dolby and DTS to an AV receiver, untouched." },
  { section: "playback", label: WHO_IS_ON_SCREEN, says: "Pausing names the actors in the frame, worked out on this PC." },
  { section: "about", label: "Back up now…", says: "Every profile's history, ratings, watchlist, lists and settings in one file." },
  { section: "about", label: "Restore from a file…", says: "Add a backup back to each profile by its name; nothing is removed." },
  { section: "about", label: "Play in sin-e-phile and Add to library", says: "On video files in Explorer." },
  { section: "about", label: "Offer sin-e-phile for video files", says: "Open with, and Windows' default apps." },
  { section: "about", label: "Offer sin-e-phile for magnet links", says: "A link clicked in a browser opens here." },
  { section: "about", label: "Posters as Explorer thumbnails", says: "Library films show their poster in Explorer." },
  { section: "about", label: "Start with Windows", says: "Opens on the taskbar when you sign in." },
  { section: "about", label: "Remove from Windows", says: "Takes back everything the app registered, exactly." },
  { section: "about", label: "System status", says: "FFmpeg, the player, keys, add-ons, the disk: each with its fix." },
  { section: "about", label: "Processor", says: "This PC, and what its tier enables." },
  { section: "about", label: "Location", says: "Where the app keeps its data." },
];

/** The settings whose label or line has every word typed, in the index's order, without those this PC does not have. */
export function findSettings(query: string, absent: string[] = []): IndexedSetting[] {
  const words = query.toLowerCase().split(/\s+/).filter(Boolean);
  if (words.length === 0) return [];
  return SETTINGS_INDEX.filter((s) => {
    if (absent.includes(s.label)) return false;
    const text = `${s.label} ${s.says}`.toLowerCase();
    return words.every((w) => text.includes(w));
  });
}

/** The sections a reset returns to how they started (I55); what is not a preference is never reset. */
export const RESETTABLE: Partial<Record<SettingsSection, string>> = {
  playback: "Quality, source details and the next episode go back to how they started.",
  subtitles: "Languages and the look of subtitles go back to how they started. Your OpenSubtitles key stays.",
  downloads: "Downloads at once and the space set aside go back to how they started. qBittorrent stays connected.",
  network: "Limits and the network adapter go back to how they started.",
  controller: "Sounds, rumble, full screen and hints go back to how they started.",
};
