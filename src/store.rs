//! Notes are plain Markdown files in one folder, one file per note.
//! A note's title is its file name without `.md`.

use anyhow::{Context, Result, bail};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

pub struct Note {
    pub title: String,
    pub body: String,
    pub modified: SystemTime,
}

pub struct Store {
    dir: PathBuf,
}

const MAX_TITLE: usize = 80;

impl Store {
    /// The notes folder: `$SNAG_DIR`, or the platform data folder
    /// (`~/.local/share/snag/notes`, `%APPDATA%\snag\notes`).
    pub fn open() -> Result<Self> {
        let dir = match std::env::var_os("SNAG_DIR") {
            Some(dir) => PathBuf::from(dir),
            None => dirs::data_dir()
                .context("can't find a data folder; set SNAG_DIR")?
                .join("snag")
                .join("notes"),
        };
        Self::at(dir)
    }

    pub fn at(dir: PathBuf) -> Result<Self> {
        fs::create_dir_all(&dir).with_context(|| format!("creating {}", dir.display()))?;
        Ok(Self { dir })
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    pub fn path(&self, title: &str) -> PathBuf {
        self.dir.join(format!("{}.md", clean_title(title)))
    }

    pub fn exists(&self, title: &str) -> bool {
        self.path(title).exists()
    }

    /// Every note, most recently changed first.
    pub fn list(&self) -> Result<Vec<Note>> {
        let mut notes = Vec::new();
        for entry in fs::read_dir(&self.dir)? {
            let path = entry?.path();
            if path.extension().is_none_or(|ext| ext != "md") {
                continue;
            }
            let Some(title) = path.file_stem().map(|s| s.to_string_lossy().into_owned()) else {
                continue;
            };
            let modified = fs::metadata(&path)
                .and_then(|m| m.modified())
                .unwrap_or(SystemTime::UNIX_EPOCH);
            let body = fs::read_to_string(&path).unwrap_or_default();
            notes.push(Note { title, body, modified });
        }
        notes.sort_by_key(|n| std::cmp::Reverse(n.modified));
        Ok(notes)
    }

    pub fn write(&self, title: &str, body: &str) -> Result<()> {
        fs::write(self.path(title), body).with_context(|| format!("saving note \"{title}\""))
    }

    /// Add `text` to the end of a note, creating the note if needed.
    pub fn append(&self, title: &str, text: &str) -> Result<()> {
        let mut body = fs::read_to_string(self.path(title)).unwrap_or_default();
        if !body.is_empty() {
            while !body.ends_with("\n\n") {
                body.push('\n');
            }
        }
        body.push_str(text);
        self.write(title, &body)
    }

    pub fn delete(&self, title: &str) -> Result<()> {
        fs::remove_file(self.path(title)).with_context(|| format!("deleting note \"{title}\""))
    }

    pub fn rename(&self, old: &str, new: &str) -> Result<()> {
        if self.exists(new) {
            bail!("a note called \"{new}\" already exists");
        }
        fs::rename(self.path(old), self.path(new))
            .with_context(|| format!("renaming \"{old}\" to \"{new}\""))
    }
}

/// Make a title safe to use as a file name on Linux, macOS and Windows.
pub fn clean_title(raw: &str) -> String {
    let mut title: String = raw
        .chars()
        .map(|c| if c.is_control() || r#"/\:*?"<>|"#.contains(c) { '_' } else { c })
        .collect();
    if let Some((cut, _)) = title.char_indices().nth(MAX_TITLE) {
        title.truncate(cut);
    }
    // Windows silently drops trailing dots and spaces from file names.
    let title = title.trim_start().trim_end_matches(|c: char| c == '.' || c.is_whitespace());
    if title.is_empty() { "untitled".to_string() } else { title.to_string() }
}

pub fn now() -> String {
    chrono::Local::now().format("%Y-%m-%d %H:%M").to_string()
}

/// A captured command output, formatted as a Markdown section for a note.
pub fn capture_block(source: &str, lines: &[String]) -> String {
    // The fence must be longer than any run of backticks inside the output.
    let longest = lines.iter().map(|l| longest_run(l, '`')).max().unwrap_or(0);
    let fence = "`".repeat((longest + 1).max(3));
    let mut block = format!("## {source}\n*{}*\n\n{fence}text\n", now());
    for line in lines {
        block.push_str(line);
        block.push('\n');
    }
    block.push_str(&fence);
    block.push('\n');
    block
}

fn longest_run(s: &str, ch: char) -> usize {
    let (mut best, mut run) = (0, 0);
    for c in s.chars() {
        run = if c == ch { run + 1 } else { 0 };
        best = best.max(run);
    }
    best
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_store() -> Store {
        let nanos = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap().as_nanos();
        Store::at(std::env::temp_dir().join(format!("snag-test-{nanos}"))).unwrap()
    }

    #[test]
    fn titles_become_safe_file_names() {
        assert_eq!(clean_title("nmap -sV 10.0.0.5"), "nmap -sV 10.0.0.5");
        assert_eq!(clean_title("box1: recon/web"), "box1_ recon_web");
        assert_eq!(clean_title("  trailing dots... "), "trailing dots");
        assert_eq!(clean_title("   "), "untitled");
        assert_eq!(clean_title(&"x".repeat(200)).len(), MAX_TITLE);
    }

    #[test]
    fn append_separates_sections_with_a_blank_line() {
        let store = temp_store();
        store.append("box1", "first\n").unwrap();
        store.append("box1", "second\n").unwrap();
        assert_eq!(fs::read_to_string(store.path("box1")).unwrap(), "first\n\nsecond\n");
        fs::remove_dir_all(store.dir()).unwrap();
    }

    #[test]
    fn capture_fence_outgrows_backticks_in_output() {
        let block = capture_block("cmd", &["has ``` inside".to_string()]);
        assert!(block.contains("````text\nhas ``` inside\n````\n"));
    }
}
