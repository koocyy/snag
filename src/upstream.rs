//! Work out which command is piping into snag, so a capture can be titled
//! "nmap -sV 10.0.0.5" instead of "capture 2026-12-15 14:03".
//!
//! Linux only: the other commands in a shell pipeline share snag's process group
//! and were started by the same shell, and /proc shows their command lines, even
//! for `sudo nmap ...`. Elsewhere this returns nothing and snag uses a timestamp.

/// The commands feeding snag, left to right.
#[cfg(target_os = "linux")]
pub fn commands() -> Vec<String> {
    let me = std::process::id();
    let Some((parent, group)) = ids(me) else { return Vec::new() };
    let Ok(procs) = std::fs::read_dir("/proc") else { return Vec::new() };
    let mut siblings: Vec<u32> = procs
        .flatten()
        .filter_map(|e| e.file_name().to_str()?.parse().ok())
        .filter(|&pid| {
            // Usually siblings (same parent shell). But a shell may exec the last
            // command of a pipeline in its own process, making the others our children.
            pid != me && ids(pid).is_some_and(|(p, g)| g == group && (p == parent || p == me))
        })
        .collect();
    siblings.sort_unstable(); // pipelines start left to right, so lower pids come first
    // A sibling that still looks like our shell is a fork that hasn't started its command yet.
    let shell = cmdline(parent);
    siblings.into_iter().filter_map(cmdline).filter(|c| Some(c) != shell.as_ref()).collect()
}

#[cfg(not(target_os = "linux"))]
pub fn commands() -> Vec<String> {
    Vec::new()
}

/// (parent pid, process group) from /proc/<pid>/stat.
#[cfg(target_os = "linux")]
fn ids(pid: u32) -> Option<(u32, u32)> {
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    // "pid (name) state ppid pgrp ...": the name may contain spaces, so start after ')'.
    let mut fields = stat[stat.rfind(')')? + 1..].split_whitespace().skip(1);
    Some((fields.next()?.parse().ok()?, fields.next()?.parse().ok()?))
}

#[cfg(target_os = "linux")]
fn cmdline(pid: u32) -> Option<String> {
    let raw = std::fs::read(format!("/proc/{pid}/cmdline")).ok()?;
    let mut args: Vec<String> = raw
        .split(|&b| b == 0)
        .filter(|a| !a.is_empty())
        .map(|a| String::from_utf8_lossy(a).into_owned())
        .collect();
    tidy(&mut args);
    (!args.is_empty()).then(|| args.join(" "))
}

/// "/usr/bin/sudo -E /usr/bin/nmap -sV x" reads better as "nmap -sV x", and
/// "python3 /usr/bin/nxc smb x" as "nxc smb x". Secrets become •••.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn tidy(args: &mut Vec<String>) {
    let base = |a: &str| a.rsplit('/').next().unwrap_or(a).to_string();
    if args.first().is_some_and(|a| base(a) == "sudo") {
        args.drain(..sudo_prefix_len(args));
    }
    // Many tools are scripts (nxc and impacket are Python, evil-winrm is Ruby),
    // so the process is "python3 /usr/bin/nxc ...". Name them after the script.
    if args.len() > 1 && is_interpreter(&base(&args[0])) && !args[1].starts_with('-') {
        args.remove(0);
    }
    if let Some(first) = args.first_mut() {
        *first = base(first);
    }
    crate::redact::redact(args);
    for arg in args.iter_mut().skip(1) {
        if arg.contains(char::is_whitespace) {
            *arg = format!("\"{arg}\"");
        }
    }
}

/// How many leading args belong to sudo: "sudo -E -u root nmap" -> 4.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn sudo_prefix_len(args: &[String]) -> usize {
    const TAKES_VALUE: &[&str] = &["-u", "-g", "-h", "-p", "-C", "-D", "-r", "-t", "-T", "-U"];
    let mut i = 1;
    while let Some(arg) = args.get(i) {
        if arg == "--" {
            return i + 1;
        }
        if !arg.starts_with('-') {
            break;
        }
        i += if TAKES_VALUE.contains(&arg.as_str()) { 2 } else { 1 };
    }
    i.min(args.len())
}

#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn is_interpreter(name: &str) -> bool {
    name.starts_with("python") || matches!(name, "perl" | "ruby" | "node" | "bash" | "sh" | "zsh" | "dash")
}

#[cfg(test)]
mod tests {
    use super::tidy;

    fn tidied(args: &[&str]) -> String {
        let mut args = args.iter().map(|s| s.to_string()).collect();
        tidy(&mut args);
        args.join(" ")
    }

    #[test]
    fn drops_sudo_and_paths_and_quotes_spaces() {
        assert_eq!(tidied(&["/usr/bin/nmap", "-sV", "10.0.0.5"]), "nmap -sV 10.0.0.5");
        assert_eq!(tidied(&["sudo", "-E", "nmap", "-sS", "x"]), "nmap -sS x");
        assert_eq!(tidied(&["grep", "open port"]), "grep \"open port\"");
    }

    #[test]
    fn handles_sudo_options_and_script_interpreters() {
        assert_eq!(tidied(&["sudo", "-u", "root", "nmap", "-sS", "x"]), "nmap -sS x");
        assert_eq!(
            tidied(&["/usr/bin/python3", "/usr/bin/nxc", "smb", "x", "-u", "a", "-p", "pw"]),
            "nxc smb x -u a -p •••"
        );
        assert_eq!(tidied(&["ruby", "/usr/bin/evil-winrm", "-i", "x", "-H", "hash"]), "evil-winrm -i x -H •••");
        assert_eq!(tidied(&["python3", "-m", "http.server"]), "python3 -m http.server");
    }
}
