# Spelling correction in search (Appendix F, I36)

Code: `crates/search-engine/src/spell.rs` (pure), `Engine::respell` in `crates/search-engine/src/lib.rs`,
`SearchRepository::word_counts` / `common_words` in `crates/persistence/src/repositories/search.rs`, migration
`0047_search_vocabulary`. Measured by `eval search` against `fixtures/search/typos.tsv`; numbers in
`docs/eval-results.md` (Phase 22, 22.6: I36).

## 1. When it runs

Only after the exact-title tier finds nothing for the query as typed. A query whose words are all well known (every
meaning query) costs one capped count per word and pair (about 0.02 ms each) and nothing else.

## 2. What is a misspelling

The query is split and folded as the index's tokenizer does (`spell::words`). A word of 4 to 24 plain letters is
counted, up to 51, by a match capped at 51. It is a candidate for correction if the index has it in:

| times used | corrected to a word used at least |
|---|---|
| 0 | 20 times (`COMMON`) |
| 1 to 5 (`RARE_UP_TO`) | 10 times as often (`RARER_BY`), and at least 20 |
| 6 to 50 (`UNCOMMON_UP_TO`) | 100 times as often (`FAR_RARER_BY`) |
| more than 50 | never: a word that well known is meant |

So "samuri" (2) becomes "samurai" (782), and "deth" (16) becomes "death" (9,013). "mision" (353) and "grief" (449)
stay as typed.

## 3. Nearest words

The correction words are every plain word of 3 to 24 letters in 20 or more titles, names or people (about 120,000,
1.4 MB), read once from FTS5's vocabulary table (2.8 s; the launch warm-up does it, or else the first search that
needs it). The distance is optimal string alignment: a letter added, dropped or changed, or two neighbours swapped,
each count one. The limit is one edit for words up to 5 letters and two edits for longer ones. The three nearest are
offered, the nearest first, then the most used.

## 4. Joins

Two adjacent words whose concatenation is in 5 or more titles ("fire flies" to "fireflies", "full metal" to
"fullmetal") are offered joined, ahead of other guesses.

## 5. The judge

Each combination goes to the exact-title tier, fewest and nearest changes first, at most 8 tries. The first one that
names a title wins. That title goes first, the meaning half is skipped (as for any exact title), and the keyword tier
uses the respelt words. A respelling that names no title changes nothing, so a wrong guess costs a lookup, never a
result.

## 6. When nothing has every word (D107)

The keyword tier wants every word of the query. When it finds fewer than two titles (and no person's name was typed),
`SearchRepository::nearest` answers, in one of two ways:

- **A title typed wrongly**: three words or fewer, one of them in fewer than 100 titles ("atack" is in 71). Matched by
  its letters, three at a time, as before.
- **Anything else is a description**, and its words are spelt well enough. The answer is the titles with the most of its
  four rarest words, BM25-ranked. A word in 5,000 titles or more ("night", "love") says too little to be one of them,
  and so does one of two letters. If no word is left, there is no answer, which is better than a wrong one.

The letters of a sentence are in every title, so matching those read the whole catalogue: about a second, for noise. It
showed only without the meaning files, which otherwise answer a description.

## 7. Limits

- A misspelling that is itself a real word (WALL-E as "Walle") is not corrected.
- The words are read once a session, so titles added since are corrected to on the next launch.
- The trigram tier still answers what the speller cannot: about 400 ms, keyword-only, 3 of 26 on the typo set (D30).
- A description is matched by its words, not its sense: "films about grief" finds titles with "grief" in them.
