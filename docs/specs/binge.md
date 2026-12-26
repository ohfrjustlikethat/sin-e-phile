# A series that runs on

Phase 24. What an episode is made of (its opening, recap, credits and chapters), how each is found, and what the player
does with it. The method is in `crates/segments`, what to read and when in `crates/binge`, and the numbers in
`docs/eval-results.md`, Phase 24.

**The one rule over all of it: silent when unsure.** Every answer ends in a button that jumps over part of a film. No
button is a small loss; a wrong one skips the story.

## 1. Prints

A season's episodes are compared by *prints* and never by their sound or pictures themselves.

- **Sound**, ten times a second (`sound.rs`; Haitsma and Kalker, 2002): 33 bands from 300 to 3,000 Hz, and for each
  neighbouring pair one bit: did the balance between them go up or down since the moment before. Loudness and
  compression hardly change those bits. A second word says which bits are *sure* (the balance moved by about 2 dB), so
  that hiss on a worn copy counts for nothing.
- **Pictures**, four times a second (`look.rs`): a difference hash of 64 bits from a 36 by 32 grey picture, which bits
  could be told at all, and how much of the picture is one flat colour. Two pictures of which one tells less than 35%
  of what the other does are different ones: a scene, laid against one that is fading in from black.

FFmpeg makes the sound and the small pictures: one thread, below normal priority, so the player's own work goes first.
The first ten minutes and the last eight are read, but no more than three fifths of an episode as its start: a short
show's ending is not its opening.

## 2. What two episodes share (`compare.rs`)

The two are slid past each other. At each distance, moments that line up score for agreeing and lose for differing, and
the best-scoring run is a shared stretch, if it scores enough. A run of pictures must also beat itself laid two seconds
aside, because one fixed camera matches itself anywhere.

## 3. The opening (`season.rs`)

1. Each episode is compared with the three either side of it. Sound and picture at one distance are one match.
2. Half of the others must share a moment for it to count. Stretches parted by up to 8 seconds are one: a card with the
   episode's own name parts them. A gap longer than what came before it is not such a card, though: a maker's logo and
   then a scene are not the start of titles that come after the scene.
3. **8 to 180 seconds**, and somewhere the pictures must agree too, or 25 seconds of sound must. A short tune alone may
   be playing under someone who talks. One that starts within five seconds of the file's start starts with it: the
   first moments of an old copy are often too worn to match. Later than that, somebody is saying something.
4. **Where it ends** is where most of the others stop agreeing, in picture or in sound. A theme that plays on under the
   story stops somewhere else in every episode, while the pictures all stop at the cut; where the last card is the
   episode's own, it is the sound that agrees to the end. If as many say one as the other, the earlier. Pictures that
   come back while the theme has never stopped agreeing count too: clips of the episode are shown between them.
5. A last card held up to 2.25 seconds longer in this episode than in the others moves the end to the cut. A picture
   that stands for longer is the story's first shot.
6. A copy too worn to say where its opening ends borrows the end from the others, if two of them agree.
7. **A second opening** (headlines, then titles; two episodes in one file) must both look and sound the same, and
   counts only for as long as it does both: it is in the middle of the programme, with something to miss either side.

The rules were chosen on some sets of series and judged once on others, labelled by eye before the detector saw them.
`fixtures/intros/labels.tsv` has the labels; `cargo run --release -p eval -- intros <folder> [set]` runs them.

**What it cannot do.** The first episode of a season has nothing to be compared with, so it gets its button once a
second one is here. Titles that change halfway from one season to the next end early, where they start to differ. A
host who introduces each episode is the episode.

## 4. The rest

- **Recap** (`recap.rs`): four or more short clips, close together near the start, from different places in the episode
  before. A tune used twice is one long stretch, and stock footage is far from the next of its kind. Subtitles that say
  "Previously on" count when titles after them say where the recap ends.
- **Credits** (`credits.rs`): what a season's ends share, if it runs to the end of one of them; or, for a film too,
  twenty seconds and more of letters on one flat colour, within two minutes of the end (a night in an old film is as plain
  as a card); the long lists after the first names need not be so plain. They start where the sound starts to agree, if any does: a host
  who closes every episode in the same chair looks the same and says something else. A few seconds of sound under other
  pictures, before the end, are the last scene's. Something shown after them is noticed, so the last scene is never cut
  off.
- **Chapters** (`chapters.rs`): for a file with none, a mark every ten minutes or so, each on a cut where the sound
  falls away. A cut after which an earlier shot comes back is two people talking, and not a new scene. Only half a
  minute either side of a mark is read.
- **A file's own chapters win** (`named.rs`): where its maker named the opening or the credits, nothing is looked for.

## 5. What is read, and when (`crates/binge`)

- **While something plays**, only its season is read, the episode playing first. Otherwise the shows being watched, the
  latest first; on a PC with power to spare, the others after them. A film is read only once it is played.
- **Tier 0 reads nothing**: it has the chapters' own names, and no button beyond those.
- Prints are kept in `<data>/cache/prints` (100 MB, the least recently used out), so a new episode costs its own reading only.
- What was found is in `segments`, and that a copy was read in `segment_reads` (migration 0051), by copy: the same episode
  cut differently has its own.
  `sinephile_binge::RULES` is the version of the rules; raising it has every copy read again in its turn.

### Streams

- **A torrent** is on this PC as it comes, and FFmpeg reads it there.
- **A web stream** is only in the player's memory, and asking its server again would fetch it twice. So the player
  writes it to a file as it comes (mpv's `dump-cache`), once it holds the place (`Player::holds`: up to the next key
  frame, or the passage lacks its first seconds), its start and then its end, in `<data>/cache/coming`; each file
  goes once it is read. The name kept for a web copy is its episode and its size, never its address, which may carry a
  key. It needs 5 GB free, and writes at most 2 GB of a start.
- The start is read when 60, 120 and 240 seconds of it are here, so titles in the first minute are known within it.
- A web stream has no recap button (it would need the whole of the episode before), and the first episode streamed of a
  season gets no button at all.

## 6. In the player

- **Skip intro, Skip recap, Skip credits**: Enter, or A on a controller. Taken five times running, the button offers to
  always skip; let pass six times running, it stops being offered. Settings has the same three choices for each kind.
- **The next episode** is offered as the credits start, with ten seconds to say otherwise, or after what follows them.
  Where nothing says where they start, the card comes thirty seconds before the end and waits for the end: a guess must
  not cut the story short. It is made ready two minutes before the card, once the rest of this episode is here, and
  starts in the same player.
- **An episode nothing can play is never offered over this one.** It is found out while it is made ready, so the end
  card can say so and offer to look again.
- **An evening** (`evening.ts`): the sleep timer (30, 60 or 90 minutes, or after this episode; I02), and "Still
  watching?" after three episodes that nobody touched (I03).
- **Night mode** (I04), per profile: the volume evened out moment by moment (FFmpeg's `dynaudnorm`), so quiet speech is
  heard and loud scenes do not wake anyone.
  Passthrough is off while it is on: a receiver would get the sound before the filter does.
- **A show remembers** its sound, its subtitles and their shift (I05); a second language above the first (I06); one press
  for the next subtitle when this one is wrong (I11).
- **A stall says why** (I07): who is sharing it, how fast it comes and how fast it must, and offers to download instead.
  A film that stops again within a minute gathers twice as much before it plays on, up to ten seconds
  (`crates/player/src/patience.rs`): a few long stops are easier to live with than one every other second. From its
  second stop the note is there at once, and stays eight seconds after the picture moves.
- **A part played over and over** (I09, R or the menu), from its start as soon as its end is marked; interlaced film is put right by itself (I10).

## 7. On the show's page

- **A season in one press**, or the next one, three or five episodes kept on this PC (I13). A season is its episodes not
  seen, or all of it once all were. One that no source has is named; one that failed or was cancelled is left alone.
- **A random episode** (I12) for shows whose episodes stand alone, or that were seen to the end: never one of the last
  few. When no source has the one drawn, another is drawn from those on this PC.
- **Episodes are read when the page opens** for a show too little known to have had them
  (`docs/specs/catalogue-freshness.md`).
