<p align="center">
  <img src="assets/logo.png" alt="snag" width="280">
</p>

<p align="center">Pipe your tools into notes, and keep only the lines you want.</p>

snag started as a personal project, made for working through TryHackMe rooms and CTFs.

Run a command through snag and its output shows up live, exactly as without it.
When the command ends, snag asks what to keep: all of it, only the lines you pick, or
nothing. It goes into a new Markdown note named after the command, or gets added to a
note you already have:

```text
$ nmap -sV 10.10.11.5 | snag
Starting Nmap 7.95 ( https://nmap.org ) at 2026-12-16 21:04 CET
Nmap scan report for 10.10.11.5
Host is up (0.031s latency).
Not shown: 998 closed tcp ports (reset)
PORT   STATE SERVICE VERSION
22/tcp open  ssh     OpenSSH 9.6p1 Ubuntu 3ubuntu13.5 (Ubuntu Linux; protocol 2.0)
80/tcp open  http    nginx 1.24.0 (Ubuntu)
Service Info: OS: Linux; CPE: cpe:/o:linux:linux_kernel

Service detection performed. Please report any incorrect results at https://nmap.org/submit/ .
Nmap done: 1 IP address (1 host up) scanned in 8.43 seconds

snag ▸ 11 lines from nmap -sV 10.10.11.5
Save to a note?  y all   p pick lines   n no
Note title: nmap -sV 10.10.11.5  ↳ new note
snag: saved 11 lines to "nmap -sV 10.10.11.5"
```

## Why snag

- **Keep only the lines you want.** A long scan doesn't have to land in your notes
  whole. Pick single lines, a range, or a whole block, like one nmap host, or save it all.
- **A new note, or one you already have.** Save it as a new note, or add it to an
  existing one, like one note per box. `Tab` at the title prompt finds your notes.
- **No copying from the scrollback.** Output passes straight through, so `cmd | snag`
  looks the same as `cmd`. snag only speaks up once the command ends.
- **Notes name themselves.** On Linux the note is titled after the command that fed
  it, even through `sudo` and for tools like `nxc` or impacket's scripts.
- **Passwords stay out of titles.** Passwords, hashes and tokens in the command become
  `•••`: `nxc smb 10.0.0.5 -u admin -p •••`.
- **Ctrl+C stops the scan, not snag.** A half-finished scan can still be saved.
- **Clean notes.** Colour codes are stripped and progress bars kept to their final
  line. Each capture is a section with the command and the time.
- **Your notes in the terminal.** Browse, search and write notes next to your
  captures, and make snag look your way in the settings.

```bash
snag                                  # open your notes
nmap -sV 10.10.11.5 | snag            # watch the scan, then keep it
nmap -sV 10.10.11.5 | snag -n box1    # add it to the note "box1"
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

The scripts download the latest [release](https://github.com/koocyy/snag/releases) for
your system, check its checksum, and put `snag` in `~/.local/bin` (Windows:
`%LOCALAPPDATA%\Programs\snag`, added to your PATH). You can also download a release
file yourself and put the `snag` program anywhere on your PATH.

## Updating

`snag update` installs the newest version over the one you have: it downloads the
release for your system, checks its checksum and swaps the program in place. Running
the install command again works too.

When a new version is out, the notes app tells you as it opens: the logo's full stop
blows up and the version and its name fall out of the blast. It shows at every start
until you update, also with the launch animation off. To know, snag asks GitHub each
time it opens, in the background, so it never slows the start. If the answer comes in
after the launch animation, a short message says a new version is out, and restarting
snag shows the full notice. Turn **Update notice** off in the settings and snag never
goes online.

## Catching output

- At the prompt: `y` saves it all, `p` picks lines, `n` saves nothing.
- Picking lines: `Space` one line, `v` a range, `b` a block (the lines between blank
  lines, e.g. one nmap host), `a` all, `Enter` save, `Esc` back.
- A title that matches an existing note adds to it, so one note can collect a whole
  box. `Tab` cycles through existing notes.
- Naming notes after the command works on Linux. Commands that finish instantly (like
  `cat file`), and other systems, get a timestamp title instead.
- A secret given as a bare positional argument can't be recognised, so check the title
  at the prompt. The captured output itself is saved as it is.
- To always save without asking, set **Piped output** to "save all" in the settings.

## Notes app

| Key | Does |
|---|---|
| `n` | new note |
| `Enter` / `e` | edit in the built-in editor (`Esc` saves and closes, `Ctrl+S` saves) |
| `E` | open the note in `$VISUAL` / `$EDITOR` |
| `r` / `d` | rename / delete |
| `/` | search titles and contents |
| `J` / `K` | scroll the preview |
| `s` | settings |
| `q` | quit |

On launch the logo builds up in the middle of the screen and the app fades in, in
about a second and a half. Any key skips it; `snag --no-splash` (or `SNAG_NO_SPLASH=1`)
or the settings turn it off.

## Settings

Press `s` in the notes list. `Tab` switches between the two tabs, `←` `→` change a
setting, and changes are saved right away. Colours are cyan, green, yellow, blue,
magenta, red, white or grey, as your terminal's theme draws them.

| Visuals | |
|---|---|
| Selector | how the selected note is marked: `arrow`, `reverse`, `bar`, `table`, `two-line` or `tint`, with a live preview |
| Boxes | boxes around the list and the note, or a line between them |
| List box style, Note box style | the lines of each box: plain, rounded, double, thick, double top, double sides, dashed, dotted, heavy dashed, ascii, half block, inset, thin, solid, blocky, corners, top line, left bar or shadow |
| List box colour, Note box colour | the colour of each box |
| Accent colour | colour of the selection, the keys and the editor frame |
| Dates | `Dec 16 10:57`, `12-16 10:57`, an age like `2h`, or none |
| List width | narrow, normal, wide or half the screen |
| Key hints | the keys at the bottom of the notes list |

| Tweaks | |
|---|---|
| Launch animation | on or off |
| Update notice | say when a new version is out (snag asks GitHub each time it opens); off, snag never goes online |
| Enter opens | the built-in editor or `$EDITOR` (`e` and `E` always open one each) |
| Line numbers | in the built-in editor |
| Piped output | ask, or save everything without asking, like `-y` |
| Hide messages | hide messages like "saved" after a while; off, they stay until the next key |
| Hide after | 1, 2, 3, 5 or 10 seconds |

They're kept in a plain text file, `settings.conf`, which you can also edit by hand:
`~/.config/snag/` on Linux, `%APPDATA%\snag\` on Windows,
`~/Library/Application Support/snag/` on macOS.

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
