# Changelog

## [0.3.1] - 2026-12-16

- snag asks GitHub for a new version each time it opens, still in the background, so
  news shows up right away instead of up to a day later.
- When the answer comes in after the launch animation (a slow connection, or a key
  skipped it), a short message inside snag says a new version is out. Restart snag
  for the full notice. The Update notice setting turns this off too.

## [0.3.0] update-away - 2026-12-16

Coming from 0.2.0: run the install command once more. From then on, `snag update` does it.

- **`snag update`** installs the newest version over the one you have: it downloads the
  release for your system, checks its checksum and swaps the program in place.
- **Update notice.** When a new version is out, the logo's full stop heats up and blows
  up as snag opens, and the version and its name fall out of the blast. It shows at
  every start until you update, also with the launch animation off. snag asks GitHub at
  most once a day, in the background, and never waits for the answer. Turn the notice
  off in the settings and snag never goes online.

## [0.2.0] your-way - 2026-12-16

- **Settings.** Press `s` in the notes list. Visuals: six selector styles with a live
  preview, boxes on or off, the style and colour of each box (19 box styles, from
  rounded and double lines to half blocks and a drop shadow), the accent colour,
  date format, list width and key hints. Tweaks: the launch animation, what `Enter` opens, line
  numbers in the editor, saving piped output without asking, and how long messages
  stay. They're kept in `settings.conf` in snag's config folder.
- Messages like "saved" hide on their own after 3 seconds. Errors stay until the next key.
- Dates in the note list line up in a column.
- The line picker in pipe mode follows the selector style, the list box style and the
  accent colour. The editor follows the note box style.
- Key hints that don't fit the terminal are left out instead of cut off.

## [0.1.0] - 2026-12-15

The first release.

- **Notes app.** Run `snag` for a list of your notes with a preview. Write and edit
  them in the built-in editor or your own `$EDITOR`. Rename, delete and search them.
  Notes are plain Markdown files.
- **Pipe mode.** `cmd | snag` shows the output as usual. When the command finishes,
  snag asks whether to save it to a note: all of it, or only the lines you pick (one by
  one, as a range, or as a block such as one nmap host).
- On Linux, captured notes are titled after the command that produced them, and
  passwords, hashes and tokens in that command are masked as `•••`.
- `Ctrl+C` stops the command but not snag, so a half-finished scan can still be saved.
- A short launch animation with the snag. logo. Any key skips it; `--no-splash` turns it off.
- Builds for Linux (x86_64, ARM64), macOS (Intel, Apple Silicon) and Windows, with
  one-line install scripts.
