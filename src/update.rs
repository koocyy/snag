//! New releases: the check behind the update notice, and `snag update`.
//!
//! This is the only place snag goes online, and only when the update notice is
//! on or `snag update` runs. Downloads go through curl (Windows 10 and later
//! have it), so snag needs no network code of its own.
//!
//! Each release carries a `release.txt` saying what it is:
//!
//! ```text
//! version = 0.3.0
//! name = your-way
//! ```

use anyhow::{Context, Result, bail};
use sha2::{Digest, Sha256};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::thread;
use std::time::{SystemTime, UNIX_EPOCH};

/// Where the newest release's files are. `SNAG_RELEASES` points elsewhere,
/// e.g. a `file://` folder in tests.
const RELEASES: &str = "https://github.com/koocyy/snag/releases/latest/download";
const CURRENT: &str = env!("CARGO_PKG_VERSION");

/// The build `snag update` downloads for this system, as the release names it.
const TARGET: Option<&str> = if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
    Some("x86_64-unknown-linux-musl")
} else if cfg!(all(target_os = "linux", target_arch = "aarch64")) {
    Some("aarch64-unknown-linux-musl")
} else if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
    Some("aarch64-apple-darwin")
} else if cfg!(all(target_os = "macos", target_arch = "x86_64")) {
    Some("x86_64-apple-darwin")
} else if cfg!(all(windows, target_arch = "x86_64")) {
    Some("x86_64-pc-windows-msvc")
} else {
    None
};
const ARCHIVE: &str = if cfg!(windows) { "zip" } else { "tar.gz" };
const EXE: &str = if cfg!(windows) { "snag.exe" } else { "snag" };

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Release {
    pub version: String,
    pub name: Option<String>,
}

impl Release {
    /// Reads a `release.txt`. None if it has no usable version.
    fn parse(text: &str) -> Option<Self> {
        let value = |key: &str| {
            text.lines()
                .filter_map(|l| l.split_once('='))
                .find(|(k, _)| k.trim() == key)
                .map(|(_, v)| v.trim().to_string())
                .filter(|v| !v.is_empty())
        };
        let version = value("version")?;
        numbers(&version)?;
        Some(Self { version, name: value("name") })
    }

    /// `0.3.0 "your-way"`, or `0.3.0` for a release without a name.
    pub fn show(&self) -> String {
        match &self.name {
            Some(name) => format!("{} \"{name}\"", self.version),
            None => self.version.clone(),
        }
    }

    fn is_newer(&self) -> bool {
        newer_than(&self.version, CURRENT)
    }
}

/// `0.3.0` as numbers. A suffix like `-beta` is ignored.
fn numbers(version: &str) -> Option<(u64, u64, u64)> {
    let mut parts = version.trim().trim_start_matches('v').split(['.', '-', '+']);
    let mut next = || parts.next()?.parse().ok();
    Some((next()?, next()?, next()?))
}

fn newer_than(version: &str, current: &str) -> bool {
    match (numbers(version), numbers(current)) {
        (Some(v), Some(c)) => v > c,
        _ => false,
    }
}

fn releases() -> String {
    env::var("SNAG_RELEASES").unwrap_or_else(|_| RELEASES.to_string())
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// The update notice's check. Each time snag opens it asks again, in the
/// background; until the answer is in, the last answer (saved in snag's cache
/// folder) stands.
pub struct Check {
    known: Option<Release>,
    pending: Option<Receiver<Option<Release>>>,
    /// The version the user has been told about, by the launch animation or a message.
    told: Option<String>,
}

impl Check {
    pub fn start() -> Self {
        let cache = dirs::cache_dir().map(|d| d.join("snag").join("latest-release"));
        Self::start_with(cache, releases(), now())
    }

    fn start_with(cache: Option<PathBuf>, base: String, now: u64) -> Self {
        let known = cache.as_deref().and_then(load).filter(Release::is_newer);
        let (tx, rx) = mpsc::channel();
        thread::spawn(move || {
            let found = fetch(&format!("{base}/release.txt"), 15).ok().and_then(|t| Release::parse(&t));
            if let (Some(release), Some(path)) = (&found, &cache) {
                let _ = save(path, now, release);
            }
            let _ = tx.send(found);
        });
        Self { known, pending: Some(rx), told: None }
    }

    /// The newer snag that's out, if one is known by now.
    pub fn news(&mut self) -> Option<Release> {
        let answer = self.pending.as_ref().map(Receiver::try_recv);
        match answer {
            Some(Ok(found)) => {
                self.pending = None;
                if let Some(release) = found {
                    self.known = release.is_newer().then_some(release);
                }
            }
            // The check's thread ended without an answer: nothing to wait for.
            Some(Err(TryRecvError::Disconnected)) => self.pending = None,
            Some(Err(TryRecvError::Empty)) | None => {}
        }
        self.known.clone()
    }

    /// News the user hasn't been told about yet.
    pub fn untold(&mut self) -> Option<Release> {
        self.news().filter(|release| self.told.as_deref() != Some(release.version.as_str()))
    }

    pub fn told(&mut self, release: &Release) {
        self.told = Some(release.version.clone());
    }

    /// Whether the background check has answered (or given up).
    pub fn done(&self) -> bool {
        self.pending.is_none()
    }
}

/// The last check's answer, kept in snag's cache folder.
fn load(path: &Path) -> Option<Release> {
    Release::parse(&fs::read_to_string(path).ok()?)
}

/// Saves an answer, with when it came (unix time) for anyone reading the file.
fn save(path: &Path, checked: u64, release: &Release) -> Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let name = release.name.as_deref().unwrap_or("");
    fs::write(path, format!("checked = {checked}\nversion = {}\nname = {name}\n", release.version))?;
    Ok(())
}

/// `snag update`: install the newest release over this snag.
pub fn run() -> Result<()> {
    let Some(target) = TARGET else {
        bail!("there's no release build for this system. Build snag from source instead (see the README).");
    };
    let base = releases();
    let text = fetch(&format!("{base}/release.txt"), 30).context("couldn't find out the newest version")?;
    let latest = Release::parse(&text).context("couldn't find out the newest version: release.txt has none")?;
    if !latest.is_newer() {
        say(&format!("you have the newest version ({CURRENT})"));
        return Ok(());
    }

    let exe = env::current_exe().context("can't find where snag is installed")?;
    // Replace the file itself, not a link to it.
    #[cfg(unix)]
    let exe = fs::canonicalize(&exe).unwrap_or(exe);
    let dir = exe.parent().context("can't find where snag is installed")?;

    let name = format!("snag-{target}");
    say(&format!("downloading snag {}", latest.show()));
    let tmp = TempDir::new()?;
    let archive = tmp.0.join(format!("{name}.{ARCHIVE}"));
    download(&format!("{base}/{name}.{ARCHIVE}"), &archive)?;
    let sums = fetch(&format!("{base}/SHA256SUMS"), 60).context("couldn't download the checksums")?;
    let want = checksum_for(&sums, &format!("{name}.{ARCHIVE}"))
        .with_context(|| format!("SHA256SUMS has no checksum for {name}.{ARCHIVE}"))?;
    if sha256(&fs::read(&archive)?) != want {
        bail!("checksum mismatch, the download is damaged. Nothing was changed.");
    }
    extract(&archive, &tmp.0)?;
    let new = tmp.0.join(&name).join(EXE);
    if !new.is_file() {
        bail!("the download has no {EXE} in it. Nothing was changed.");
    }

    // Put the new snag next to the old one first: same folder, so the swap
    // below is a rename, and it can run there (some systems don't let
    // programs run from the temp folder).
    let staged = dir.join(if cfg!(windows) { "snag.new.exe" } else { ".snag.new" });
    write_new(&staged, &fs::read(&new)?).map_err(|e| no_write(dir, e))?;
    if !starts(&staged) {
        let _ = fs::remove_file(&staged);
        bail!("the new version doesn't start on this system. Nothing was changed.");
    }
    swap(&exe, &staged).inspect_err(|_| {
        let _ = fs::remove_file(&staged);
    })?;
    say(&format!("updated to snag {} ({})", latest.show(), exe.display()));
    Ok(())
}

/// Puts `staged` where `exe` is. A running program can't be overwritten on
/// Windows, but it can be renamed: the old one moves aside to snag.old.exe,
/// which the next start deletes.
fn swap(exe: &Path, staged: &Path) -> Result<()> {
    if cfg!(windows) {
        let old = old_exe(exe);
        let _ = fs::remove_file(&old);
        fs::rename(exe, &old).map_err(|e| no_write(exe.parent().unwrap_or(exe), e))?;
        if let Err(e) = fs::rename(staged, exe) {
            let _ = fs::rename(&old, exe);
            return Err(no_write(exe.parent().unwrap_or(exe), e));
        }
    } else {
        fs::rename(staged, exe).map_err(|e| no_write(exe.parent().unwrap_or(exe), e))?;
    }
    Ok(())
}

/// Writes a new program file. Anything already at `path` is removed first and
/// the file is created afresh, so a leftover link there can't redirect it.
fn write_new(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    let _ = fs::remove_file(path);
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o755);
    }
    options.open(path)?.write_all(bytes)
}

fn old_exe(exe: &Path) -> PathBuf {
    exe.with_extension("old.exe")
}

/// Deletes the snag.old.exe an update left behind (Windows only).
pub fn tidy() {
    if cfg!(windows)
        && let Ok(exe) = env::current_exe()
    {
        let _ = fs::remove_file(old_exe(&exe));
    }
}

fn no_write(dir: &Path, e: std::io::Error) -> anyhow::Error {
    if e.kind() == std::io::ErrorKind::PermissionDenied {
        anyhow::anyhow!(
            "can't write to {}. Run snag update as the user who installed snag (or with sudo), or reinstall it.",
            dir.display()
        )
    } else {
        anyhow::anyhow!("couldn't replace snag in {}: {e}", dir.display())
    }
}

/// Whether the program runs and says it's snag.
fn starts(program: &Path) -> bool {
    let mut cmd = Command::new(program);
    cmd.arg("--version").stdin(Stdio::null()).stderr(Stdio::null());
    no_window(&mut cmd);
    cmd.output().is_ok_and(|o| o.status.success() && o.stdout.starts_with(b"snag "))
}

fn checksum_for(sums: &str, file: &str) -> Option<String> {
    sums.lines().find_map(|line| {
        let (hash, name) = line.split_once(char::is_whitespace)?;
        (name.trim().trim_start_matches('*') == file).then(|| hash.to_ascii_lowercase())
    })
}

fn sha256(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

fn say(message: &str) {
    eprintln!("snag: {message}");
}

/// A Windows system program (System32's curl and tar), or the one on PATH
/// elsewhere. (Git for Windows puts a tar first on PATH that can't open zips.)
fn system(program: &str) -> Command {
    #[cfg(windows)]
    if let Some(root) = env::var_os("SystemRoot") {
        let path = PathBuf::from(root).join("System32").join(format!("{program}.exe"));
        if path.is_file() {
            return Command::new(path);
        }
    }
    Command::new(program)
}

fn curl(max_seconds: u32) -> Command {
    let mut cmd = system("curl");
    cmd.args(["-fsSL", "--proto", "=https,file", "--proto-redir", "=https", "--connect-timeout", "10"]);
    cmd.args(["--max-time", &max_seconds.to_string(), "-A", concat!("snag/", env!("CARGO_PKG_VERSION"))]);
    cmd.stdin(Stdio::null());
    no_window(&mut cmd);
    cmd
}

/// The text at `url`.
fn fetch(url: &str, max_seconds: u32) -> Result<String> {
    let out = curl(max_seconds).arg(url).stderr(Stdio::piped()).output().map_err(not_found("curl"))?;
    if !out.status.success() {
        bail!("download failed: {url} ({})", String::from_utf8_lossy(&out.stderr).trim());
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

fn download(url: &str, to: &Path) -> Result<()> {
    let out = curl(300).arg("-o").arg(to).arg(url).stdout(Stdio::null()).stderr(Stdio::piped()).output();
    let out = out.map_err(not_found("curl"))?;
    if !out.status.success() {
        bail!("download failed: {url} ({})", String::from_utf8_lossy(&out.stderr).trim());
    }
    Ok(())
}

fn extract(archive: &Path, into: &Path) -> Result<()> {
    let mut cmd = system("tar");
    cmd.arg(if cfg!(windows) { "-xf" } else { "-xzf" }).arg(archive).arg("-C").arg(into);
    cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::piped());
    no_window(&mut cmd);
    let out = cmd.output().map_err(not_found("tar"))?;
    if !out.status.success() {
        bail!("couldn't unpack the download ({})", String::from_utf8_lossy(&out.stderr).trim());
    }
    Ok(())
}

fn not_found(program: &'static str) -> impl Fn(std::io::Error) -> anyhow::Error {
    move |e| {
        if e.kind() == std::io::ErrorKind::NotFound {
            anyhow::anyhow!("snag needs {program} to update, and it isn't installed")
        } else {
            anyhow::anyhow!("couldn't run {program}: {e}")
        }
    }
}

/// Helper programs get no console window of their own on Windows.
fn no_window(_cmd: &mut Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        _cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
}

/// A temp folder that's deleted when dropped. It's always new and, on Unix,
/// only its owner can get into it, so nobody else on the machine can swap the
/// download between its checksum check and the install.
struct TempDir(PathBuf);

impl TempDir {
    fn new() -> Result<Self> {
        let base = env::temp_dir();
        for attempt in 0..100 {
            let nanos = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.subsec_nanos());
            let path = base.join(format!("snag-update-{}-{nanos}-{attempt}", std::process::id()));
            #[cfg(unix)]
            let created = {
                use std::os::unix::fs::DirBuilderExt;
                fs::DirBuilder::new().mode(0o700).create(&path)
            };
            #[cfg(not(unix))]
            let created = fs::DirBuilder::new().create(&path);
            match created {
                Ok(()) => return Ok(Self(path)),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(e).with_context(|| format!("creating {}", path.display())),
            }
        }
        bail!("couldn't make a temp folder in {}", base.display())
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn release(version: &str, name: Option<&str>) -> Release {
        Release { version: version.into(), name: name.map(Into::into) }
    }

    #[test]
    fn reads_release_txt() {
        assert_eq!(Release::parse("version = 0.3.0\nname = your-way\n"), Some(release("0.3.0", Some("your-way"))));
        assert_eq!(Release::parse("name =\nversion=1.2.3"), Some(release("1.2.3", None)));
        assert_eq!(Release::parse("name = x\n"), None, "no version");
        assert_eq!(Release::parse("version = soon\n"), None);
        assert_eq!(release("0.3.0", Some("your-way")).show(), "0.3.0 \"your-way\"");
        assert_eq!(release("0.3.0", None).show(), "0.3.0");
    }

    #[test]
    fn compares_versions_as_numbers() {
        assert!(newer_than("0.10.0", "0.9.9"));
        assert!(newer_than("1.0.0", "0.2.0"));
        assert!(newer_than("v0.2.1", "0.2.0"));
        assert!(!newer_than("0.2.0", "0.2.0"));
        assert!(!newer_than("0.1.9", "0.2.0"));
        assert!(!newer_than("junk", "0.2.0"));
    }

    #[test]
    fn finds_the_checksum_for_a_file() {
        let sums = "AAA111  snag-x86_64-unknown-linux-musl.tar.gz\nbbb222 *snag-x86_64-pc-windows-msvc.zip\n";
        assert_eq!(checksum_for(sums, "snag-x86_64-unknown-linux-musl.tar.gz").as_deref(), Some("aaa111"));
        assert_eq!(checksum_for(sums, "snag-x86_64-pc-windows-msvc.zip").as_deref(), Some("bbb222"));
        assert_eq!(checksum_for(sums, "snag-aarch64-apple-darwin.tar.gz"), None);
        assert_eq!(sha256(b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    }

    #[test]
    fn temp_folders_are_new_and_private() {
        let a = TempDir::new().unwrap();
        let b = TempDir::new().unwrap();
        assert_ne!(a.0, b.0);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(fs::metadata(&a.0).unwrap().permissions().mode() & 0o777, 0o700);
        }
        let path = a.0.clone();
        drop(a);
        assert!(!path.exists(), "deleted when dropped");
    }

    #[test]
    fn new_program_files_replace_what_was_there() {
        let dir = temp("write");
        let path = dir.join("staged");
        fs::write(&path, "old").unwrap();
        write_new(&path, b"new").unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"new");
        #[cfg(unix)]
        {
            // A planted link is replaced, not followed.
            let target = dir.join("target");
            fs::write(&target, "keep").unwrap();
            fs::remove_file(&path).unwrap();
            std::os::unix::fs::symlink(&target, &path).unwrap();
            write_new(&path, b"new").unwrap();
            assert_eq!(fs::read(&target).unwrap(), b"keep");
            assert!(!fs::symlink_metadata(&path).unwrap().file_type().is_symlink());
        }
        fs::remove_dir_all(dir).unwrap();
    }

    fn temp(tag: &str) -> PathBuf {
        let nanos = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().subsec_nanos();
        let dir = env::temp_dir().join(format!("snag-update-test-{tag}-{}-{nanos}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn file_url(dir: &Path) -> String {
        let path = dir.to_string_lossy().replace('\\', "/");
        if path.starts_with('/') { format!("file://{path}") } else { format!("file:///{path}") }
    }

    /// The news once the background check has finished.
    fn wait(check: &mut Check) -> Option<Release> {
        for _ in 0..1000 {
            let news = check.news();
            if check.pending.is_none() {
                return news;
            }
            thread::sleep(std::time::Duration::from_millis(10));
        }
        panic!("the check never finished");
    }

    /// A folder with a release.txt saying `version`, as a file:// URL.
    fn site(dir: &Path, version: &str, name: &str) -> String {
        let site = dir.join("site");
        fs::create_dir_all(&site).unwrap();
        fs::write(site.join("release.txt"), format!("version = {version}\nname = {name}\n")).unwrap();
        file_url(&site)
    }

    #[test]
    fn every_start_asks_again_and_saves_the_answer() {
        let dir = temp("asks");
        let cache = dir.join("cache");
        save(&cache, 1000, &release("99.0.0", Some("old"))).unwrap();
        // Asked a second ago, and it asks again anyway.
        let mut check = Check::start_with(Some(cache.clone()), site(&dir, "99.1.0", "fresh"), 1001);
        assert_eq!(wait(&mut check), Some(release("99.1.0", Some("fresh"))));
        assert_eq!(fs::read_to_string(&cache).unwrap(), "checked = 1001\nversion = 99.1.0\nname = fresh\n");
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn the_last_answer_stands_until_the_new_one_is_in() {
        let dir = temp("offline");
        let cache = dir.join("cache");
        save(&cache, 1000, &release("99.0.0", None)).unwrap();
        let missing = file_url(&dir.join("not-there"));
        let mut check = Check::start_with(Some(cache.clone()), missing, 2000);
        assert_eq!(check.news(), Some(release("99.0.0", None)), "known right away");
        assert_eq!(wait(&mut check), Some(release("99.0.0", None)), "kept when the check fails");
        assert!(fs::read_to_string(&cache).unwrap().starts_with("checked = 1000\n"), "not saved");
        // Saved news that isn't newer than this snag is no news.
        save(&cache, 1000, &release("0.0.1", None)).unwrap();
        assert_eq!(Check::start_with(Some(cache), file_url(&dir), 2000).news(), None);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn nothing_newer_out_clears_old_news() {
        let dir = temp("cleared");
        let cache = dir.join("cache");
        save(&cache, 1000, &release("99.0.0", None)).unwrap();
        let mut check = Check::start_with(Some(cache), site(&dir, "0.0.1", "old"), 2000);
        assert_eq!(wait(&mut check), None);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_check_that_dies_counts_as_done() {
        let (tx, rx) = mpsc::channel::<Option<Release>>();
        drop(tx);
        let mut check = Check { known: Some(release("99.0.0", None)), pending: Some(rx), told: None };
        assert_eq!(check.news(), Some(release("99.0.0", None)));
        assert!(check.done());
    }

    #[test]
    fn news_is_told_once_per_version() {
        let dir = temp("told");
        let cache = dir.join("cache");
        save(&cache, 1000, &release("99.0.0", None)).unwrap();
        let mut check = Check::start_with(Some(cache), site(&dir, "99.1.0", "newer"), 2000);
        wait(&mut check);
        check.told(&release("99.0.0", None)); // told at launch, from the saved answer
        let newer = check.untold().expect("a newer version is news again");
        assert_eq!(newer.version, "99.1.0");
        check.told(&newer);
        assert_eq!(check.untold(), None);
        assert!(check.done());
        fs::remove_dir_all(dir).unwrap();
    }
}
