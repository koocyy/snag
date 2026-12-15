# Changelog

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
