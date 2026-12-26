# 0064 — Who is on screen: openly licensed models, the film's own cast, and nothing kept of the frame

- **Status:** Accepted 2026-12-26 (ADR-0040: decided and recorded, not waited on).
- **Date:** 2026-12-26
- **Phase:** 23
- **Adds to `tools/guard/allowlist.txt`:** `wikimedia.org` (ADR-0010 asks for this record; the case is below).

## Context

Phase 23 names the actors in a paused frame on Tier 2. `SPEC.md` section 15 fixes the shape: a small face detector and
a face-recognition model on ONNX Runtime, compared with the title's cast photos "fetched from TMDB", under 400 ms, and
nothing said when unsure. Four things it leaves open.

1. **Which models.** Most published face models are free for research only: InsightFace's packs (SCRFD, ArcFace,
   MobileFaceNet) say so, and models trained on their data inherit the question. This repository is GPL-3.0.
2. **Where the cast's photos come from.** TMDB needs the profile's own key (ADR-0027). The author has none and most
   people will not, so a TMDB-only feature would be built and then never seen.
3. **What the overlay shows.** A photo from Wikimedia Commons must be credited wherever it is shown.
4. **What a face-recognition feature in a film player must not become.**

## Decision

1. **YuNet** (MIT, 0.2 MB) finds faces and **SFace** (Apache 2.0, 38.7 MB) tells them apart, both as OpenCV publishes
   them. Fetched once, behind a button that states the size and the purpose (ADR-0014), each checked against a pinned
   SHA-256. Tier 2 only (`Capability::FaceRecognition`).
2. **Two sources of cast photos, both by id, never by searching for a name:**
   - **Wikidata and Wikimedia Commons**, with no key: each cast member's IMDb id (the `id` in the catalogue's
     `people` table is IMDb's own number) gives their Wikidata item (P345), and its portrait (P18) is fetched from Commons.
   - **TMDB**, as well, when the profile has its own key.

   A person's face is compared with every photo they have, and the likeliest counts.
3. **The overlay shows the face cut from the paused frame itself**, with the name and the character. No published photo
   is ever displayed by this feature, so there is nothing to credit and nothing that needs a key, and it is the person
   as they look in this film.
4. **Limits, as rules of the code rather than intentions:**
   - The only question asked is "is this one of this film's listed cast?". There is no list of people to search.
   - A face that matches no one is forgotten at once. The frame, and anything computed from it, is never kept or
     sent anywhere. (The player hands its still over through a temporary file, deleted as soon as it is read.)
   - What is kept is the numbers made from the cast's published photos, one small file per title, at most 400 titles.
   - It never runs on a person's own pictures (profile pictures, screenshots).
   - Nothing is asked of Wikidata or Commons until the models have been fetched by choice, and the button says so.

### The allowlist line

`wikimedia.org` serves Commons' images (`commons.wikimedia.org`, `upload.wikimedia.org`). It is a free-content image
archive run by the foundation behind Wikidata and Wikipedia, which are on the list already (ADR-0033). What is asked of
it is portraits of people, by file name; it is not asked for films and it is no source of them. It is contacted only
after the person fetches the models, so it is opt-in.

## Not chosen

- **InsightFace's models**: more accurate, and licensed for non-commercial research. Not worth an unclear licence in a
  public GPL repository.
- **Showing Commons portraits with their credits**: a line of licence text under every face in a pause screen.
- **Asking only TMDB**, as section 15 says: the feature would be missing for everyone without a key. Section 15's
  "(fetched from TMDB...)" is amended to name both.
- **The photo on a person's Wikipedia page or in their Commons category**: these are often group pictures or somebody
  else entirely; a wrong reference photo makes a confident wrong name.

## Consequences

- Recognition depends on a portrait existing. A cast member with none is never named; the full cast is always below.
- A portrait taken forty years after the film is a harder comparison; `eval faces` measures how often that costs a name.
- The threshold is chosen from measurements (`eval faces --tune`), and the feature errs towards saying nothing.
