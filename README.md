<p align="center">
  <img src="assets/logo.png" alt="snag" width="280">
</p>

<p align="center">Terminal notes app that can also catch a command's output.</p>

Use it as a normal notes app, or pipe any command into it: the output shows up
live as usual, and when the command finishes snag asks whether to save it to a
note: all of it, or only the lines you pick.

```bash
snag                              # open your notes
nmap -sV 10.10.11.5 | snag        # watch the scan, then: y all / p pick lines / n no
nmap -sV 10.10.11.5 | snag -n box1    # save into the note "box1" (appends)
nmap -sV 10.10.11.5 | snag -yn box1   # same, without asking
```

> Early demo. Expect rough edges and changes.

## Install

Linux and macOS:

```bash
curl -fsSL https://raw.githubusercontent.com/koocyy/snag/main/install.sh | sh
```

Windows (PowerShell):

```powershell
irm https://raw.githubusercontent.com/koocyy/snag/main/install.ps1 | iex
```

Run the same command again to update. The scripts download the latest
[release](https://github.com/koocyy/snag/releases) for your system, check its checksum,
and put `snag` in `~/.local/bin` (Windows: `%LOCALAPPDATA%\Programs\snag`, added to
your PATH). You can also download a release file yourself and put the `snag` program
anywhere on your PATH.

## Notes app

| Key | Does |
|---|---|
| `n` | new note |
| `Enter` | edit in the built-in editor (`Esc` saves and closes, `Ctrl+S` saves) |
| `E` | open the note in `$VISUAL` / `$EDITOR` |
| `r` / `d` | rename / delete |
| `/` | search titles and contents |
| `J` / `K` | scroll the preview |
| `q` | quit |

On launch the logo builds up in the middle of the screen and the app fades in, in
about a second and a half. Any key skips it; `snag --no-splash` (or `SNAG_NO_SPLASH=1`)
turns it off.

## Pipe mode

- Output passes straight through, so `cmd | snag` looks the same as `cmd`.
- On Linux the note is titled after the command that fed it (`nmap -sV 10.10.11.5`),
  including through `sudo` and for script tools like `nxc` or impacket. Commands that
  finish instantly (like `cat file`) get a timestamp title instead.
- Credentials in that command never reach the title or heading: passwords, hashes,
  tokens and `user:pass@host` become `•••` (`nxc smb 10.0.0.5 -u admin -p •••`).
  A secret given as a bare positional argument can't be recognised, so check the title
  at the prompt. The captured output itself is saved as it is.
- A title that matches an existing note adds to it. `Tab` cycles through existing notes.
- Picking lines: `Space` one line, `v` a range, `b` a block (the lines between blank
  lines, e.g. one nmap host), `a` all, `Enter` save, `Esc` back.
- `Ctrl+C` stops the command but not snag, so a half-finished scan can still be saved.
- Colour codes are stripped before saving.

## Where notes live

Plain Markdown files, one per note:

- Linux: `~/.local/share/snag/notes`
- Windows: `%APPDATA%\snag\notes`
- macOS: `~/Library/Application Support/snag/notes`

`snag --dir` prints the folder; set `SNAG_DIR` to use another one.

## Build from source

```bash
cargo build --release
```

From Windows, a static Linux binary (e.g. for Kali on WSL), no Linux toolchain needed:

```bash
rustup target add x86_64-unknown-linux-musl
cargo build --release --target x86_64-unknown-linux-musl
```

## License

snag is source-available, not open source. It's licensed under the
[PolyForm Strict License 1.0.0](LICENSE.md):

- **Allowed:** using it for free for personal use, study, hobby projects, research,
  and at non-profits, schools and public institutions.
- **Not allowed:** commercial use (including on paid work), selling it, changing it,
  building other projects from it, or sharing copies. Get it from this repository.

For anything else, ask [@koocyy](https://github.com/koocyy).
