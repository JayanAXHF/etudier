# étudier

A terminal app for revising **CBSE Class 10 Social Science** with flashcards, active recall and spaced repetition.

![demo](demo.gif)

- **751 cards across 22 chapters**: History (5), Geography (7), Political Science (5) and Economics (5).
- **Eight card kinds**: flashcards, short and long answers (marking-scheme style, with key points), MCQ, Assertion–Reason, source/case-based questions, chronology ordering, and matching.
- **Three sources**, each card tagged by origin:
  - NCERT end-of-chapter exercises.
  - Official **CBSE Sample Question Papers 2022-23 to 2025-26**, each cited with its paper and question number.
  - **Original** questions written from the textbook chapters.
- **Follows the CBSE 2025-26 syllabus rationalisation.**
  - Content that is assessed only internally (project work, periodic assessment, map-only chapters) is marked, and hidden by default.
  - Turn it on with `:syllabus all`. Study, cram and Browse all follow this setting.
  - A chapter that is entirely internal can still be crammed with `c`. Typing `internal` in Browse lists those cards.
- **SM-2 spaced repetition** with learning steps, and SQLite persistence.
- **Clean look**: colour fills and accent stripes instead of borders, with a tint per subject. Four built-in themes, plus your own.

## Install

```sh
cargo install --path .
etudier
```

## Studying

**Home** lists every chapter with its mastery bar and due count.

| Key | Action |
|---|---|
| `j` / `k`, `g` / `G` | Move |
| `Enter` / `l` | Study the selected chapter (or everything, on a subject row) |
| `a` | Study everything due |
| `c` | Cram the selected chapter (no scheduling changes) |
| `b` / `/` | Browse the selected chapter's cards |
| `s` | Stats |
| `Tab` | Toggle recall mode (type ↔ flip) |
| `:` | Command line |
| `q` | Quit (or back, from other screens) |

**Review**

| Card | Keys |
|---|---|
| Written (flash, short, long, case) | **Type mode**: write your answer, then `Enter` to reveal. The model answer's key points are marked ● or ○ by how much they overlap with what you wrote. **Flip mode**: `Space` reveals. Then grade with `1` Again · `2` Hard · `3` Good · `4` Easy. |
| MCQ / Assertion–Reason | `a`–`d` or `1`–`4` to answer. These are graded automatically; then `Enter` continues, or `e` marks a correct answer Easy. |
| Chronology | `j` / `k` move the cursor, `Space` picks up or drops an item, and `Enter` submits. |
| Match | `j` / `k` choose a left item, and `1`–`9` assign a right item. |
| Any card | `PgUp` / `PgDn` scroll, `Tab` toggles the recall mode, `Esc` ends the session. |

After a session, the summary shows your accuracy and weakest topics. Press `r` to re-drill the cards you missed.

**Browse** (`/` to edit the query) filters by any mix of the following:

```
hist geo pol eco   ch:3   kind:mcq|ar|case|chrono|match|short|long|flash
origin:ncert|sample|novel   board|internal   free words…
```

`Enter` drills the selected card and then the rest of the results. `x` clears the query.

## Commands

| Command | Effect |
|---|---|
| `:study [subject] [ch]` / `:due` | Start a study session (due cards first, then new cards) |
| `:cram <subject> <ch>` | Drill a chapter without touching the schedule |
| `:browse <query>` | Open Browse with a query |
| `:mode [type\|flip]` | Set or toggle the recall mode |
| `:syllabus [board\|all]` | Hide or show internally assessed content |
| `:theme <name>` | `default`, `paper`, `rose`, `mono`, or a user theme |
| `:reset <subject> <ch>` | Forget the scheduling for a chapter |
| `:stats`, `:home`, `:q` | Stats, Home, Quit |

Subjects can be written as `hist`, `geo`, `pol` or `eco` (aliases such as `history`, `civics` and `econ` also work).

## Configuration

`config.toml` lives in the platform config directory (`~/.config/etudier/` on Linux). It has these settings:

- `theme`
- `recall_mode` (`type` or `flip`)
- `new_per_day`
- `session_size`
- `include_internal`

Other files and flags:

- **Themes**: `etudier --init-theme mytheme` writes a starter theme to `themes/mytheme.toml`.
- **Extra decks**: any `decks/*.toml` file in the config directory is loaded alongside the built-in bank. It uses the same format as `content/`.
- **Database**: progress is stored in `etudier.db` in the platform data directory. Use `--db <path>` to point somewhere else.

## Question bank

The cards live in `content/<subject>/<nn>-<slug>.toml` and are compiled into the binary. A card looks like this:

```toml
[[card]]
id = "hist-02-017"
kind = "short"            # flash | short | long | mcq | ar | case | chrono | match
topic = "Non-Cooperation"
origin = "sample-paper"   # ncert-exercise | sample-paper | novel
ref = "CBSE SQP 2024-25 Q22 · NCERT p.33"
marks = 3
prompt = "..."
answer = """..."""
points = ["...", "..."]
# assessment = "internal"  # optional: outside the board-exam syllabus
```

`etudier --check` validates the whole bank. It checks:

- ids and their chapter prefixes
- MCQ options
- chronology and match sizes
- key points on written answers
- references

It then prints a per-chapter summary. `cargo test` runs the same checks.

### Notes on sources

- **Sample papers**: the past-paper questions are from CBSE's official Sample Question Papers and marking schemes, not from board exam papers. No board papers could be verified.
- **Federalism and Economics**: these chapters were written from the NCERT chapters without a local PDF to check against. Their sample-paper cards were checked against the official papers.
