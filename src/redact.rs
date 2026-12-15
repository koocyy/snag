//! Keep secrets out of note titles. When snag names a capture after the command
//! that produced it, passwords, hashes and tokens in that command become •••.
//! Masking too much is fine; leaking is not. A secret passed as a plain
//! positional argument can't be spotted, which is one reason the title stays
//! editable at the prompt.

#![cfg_attr(not(target_os = "linux"), allow(dead_code))]

const MASK: &str = "•••";

/// Tools where `-p` takes a password. (In nmap or ssh it's a port, so `-p`
/// can't be masked everywhere.)
const P_IS_PASSWORD: &[&str] = &[
    "hydra",
    "medusa",
    "sshpass",
    "nxc",
    "netexec",
    "crackmapexec",
    "cme",
    "evil-winrm",
    "smbmap",
    "enum4linux",
    "enum4linux-ng",
    "rdesktop",
    "ldapdomaindump",
    "bloodhound-python",
    "bloodhound-ce-python",
    "certipy",
    "certipy-ad",
];

/// Tools where `-H` takes an NTLM hash (elsewhere it's usually an HTTP header).
const H_IS_HASH: &[&str] = &["nxc", "netexec", "crackmapexec", "cme", "evil-winrm"];

/// Mask secrets in a command line. `args[0]` is the program's bare name.
pub fn redact(args: &mut [String]) {
    let Some(first) = args.first() else { return };
    let prog = program(first);
    let mut i = 1;
    while i < args.len() {
        let arg = args[i].clone();
        if let Some((flag, value)) = arg.split_once('=')
            && flag.starts_with('-')
        {
            // --password=hunter2
            if let Some(masked) = mask_value(&prog, flag, value) {
                args[i] = format!("{flag}={masked}");
                i += 1;
                continue;
            }
        } else if arg.starts_with('-') && !attached_password(&prog, &arg) && i + 1 < args.len() {
            // --password hunter2 (a value that looks like another flag isn't one)
            let next = &args[i + 1];
            if !(next.starts_with('-') && next.len() > 1)
                && let Some(masked) = mask_value(&prog, &arg, next)
            {
                args[i + 1] = masked;
                i += 2;
                continue;
            }
        }
        args[i] = mask_inline(&prog, &arg);
        i += 1;
    }
}

/// "secretsdump.py" -> "secretsdump", so script names match the tool lists.
fn program(name: &str) -> String {
    let name = name.to_lowercase();
    for ext in [".py", ".rb", ".pl", ".sh"] {
        if let Some(stem) = name.strip_suffix(ext) {
            return stem.to_string();
        }
    }
    name
}

/// mysql only takes a password glued to the flag: `-pS3cret`.
fn attached_password(prog: &str, arg: &str) -> bool {
    matches!(prog, "mysql" | "mariadb") && arg.starts_with("-p") && !arg.starts_with("--") && arg.len() > 2
}

/// The masked value of `flag`, or None if the value isn't secret.
fn mask_value(prog: &str, flag: &str, value: &str) -> Option<String> {
    let name = flag.trim_start_matches('-').to_lowercase();
    if name.chars().count() > 1 {
        // Long flags (--password) and impacket-style single-dash ones (-hashes).
        if is_secret_name(&name) && !is_switch(&name) {
            return Some(MASK.into());
        }
        return match name.as_str() {
            "user" | "username" => mask_user(prog, value),
            "header" => mask_header(value),
            _ => None,
        };
    }
    match flag {
        "-p" if P_IS_PASSWORD.contains(&prog) => Some(MASK.into()),
        "-H" if H_IS_HASH.contains(&prog) => Some(MASK.into()),
        "-H" => mask_header(value),
        "-w" if prog == "ldapsearch" => Some(MASK.into()),
        "-u" if matches!(prog, "curl" | "wget") => mask_user(prog, value),
        "-U" => mask_user(prog, value),
        _ => None,
    }
}

/// Does this flag or key name hold a secret? (password, api-key, creds.http, aesKey...)
fn is_secret_name(name: &str) -> bool {
    const ANYWHERE: &[&str] =
        &["password", "passwd", "token", "secret", "apikey", "aeskey", "hash", "authorization"];
    const WHOLE_PART: &[&str] =
        &["pass", "pwd", "pw", "key", "cookie", "cookies", "cred", "creds", "credentials", "bearer", "auth"];
    let name = name.to_lowercase();
    ANYWHERE.iter().any(|w| name.contains(w)) || name.split(['-', '_', '.']).any(|part| WHOLE_PART.contains(&part))
}

/// On/off flags like -no-pass or --ask-pass don't take a value.
fn is_switch(name: &str) -> bool {
    ["no-", "no_", "ask-", "show-", "prompt"].iter().any(|p| name.starts_with(p))
}

/// smbclient -U 'corp\admin%pass', curl -u admin:pass
fn mask_user(prog: &str, value: &str) -> Option<String> {
    if let Some((user, _)) = value.split_once('%') {
        return Some(format!("{user}%{MASK}"));
    }
    if matches!(prog, "curl" | "wget")
        && let Some((user, _)) = value.split_once(':')
    {
        return Some(format!("{user}:{MASK}"));
    }
    None
}

/// "Authorization: Bearer x" -> "Authorization: •••"; "Host: x" stays.
fn mask_header(value: &str) -> Option<String> {
    let (name, _) = value.split_once(':')?;
    let name = name.trim();
    is_secret_name(name).then(|| format!("{name}: {MASK}"))
}

/// Secrets inside a single argument.
fn mask_inline(prog: &str, arg: &str) -> String {
    if attached_password(prog, arg) {
        return format!("-p{MASK}");
    }
    if prog.starts_with("xfreerdp") {
        for prefix in ["/p:", "/pth:"] {
            if arg.starts_with(prefix) {
                return format!("{prefix}{MASK}");
            }
        }
    }
    mask_pairs(&mask_userinfo(arg))
}

/// corp/admin:Passw0rd@10.0.0.5 and http://admin:pass@host
fn mask_userinfo(arg: &str) -> String {
    if let Some(at) = arg.find('@')
        && let Some(colon) = arg[..at].rfind(':')
    {
        let secret = &arg[colon + 1..at];
        // "http://10.0.0.5:8080/x@y" has a port there, not a password.
        if !secret.is_empty() && !secret.contains('/') {
            return format!("{}{MASK}{}", &arg[..=colon], &arg[at..]);
        }
    }
    arg.to_string()
}

/// key=value pairs with a secret key: ?token=abc&page=2, creds.http=admin:pass
fn mask_pairs(arg: &str) -> String {
    let mut out = String::with_capacity(arg.len());
    let mut rest = arg;
    while let Some(eq) = rest.find('=') {
        let key_start = rest[..eq]
            .char_indices()
            .rev()
            .find(|(_, c)| !(c.is_alphanumeric() || "_-.".contains(*c)))
            .map_or(0, |(i, c)| i + c.len_utf8());
        let secret = is_secret_name(rest[key_start..eq].trim_start_matches('-'));
        out.push_str(&rest[..=eq]);
        rest = &rest[eq + 1..];
        if secret {
            let end = rest.find(['&', ',', ';', ' ', '"', '\'']).unwrap_or(rest.len());
            if end > 0 {
                out.push_str(MASK);
            }
            rest = &rest[end..];
        }
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::redact;

    fn r(args: &[&str]) -> String {
        let mut args: Vec<String> = args.iter().map(|s| s.to_string()).collect();
        redact(&mut args);
        args.join(" ")
    }

    #[test]
    fn masks_passwords_and_hashes_in_pentest_tools() {
        assert_eq!(r(&["hydra", "-l", "admin", "-p", "Winter2024!", "ssh://10.0.0.5"]), "hydra -l admin -p ••• ssh://10.0.0.5");
        assert_eq!(r(&["nxc", "smb", "10.0.0.5", "-u", "admin", "-p", "pw"]), "nxc smb 10.0.0.5 -u admin -p •••");
        assert_eq!(r(&["evil-winrm", "-i", "x", "-u", "a", "-H", "aad3b435:31d6cfe0"]), "evil-winrm -i x -u a -H •••");
        assert_eq!(r(&["sshpass", "-p", "secret", "ssh", "user@host"]), "sshpass -p ••• ssh user@host");
        assert_eq!(r(&["smbclient", "//x/share", "-U", "admin%secret"]), "smbclient //x/share -U admin%•••");
        assert_eq!(r(&["ldapsearch", "-x", "-H", "ldap://dc", "-D", "cn=admin", "-w", "pw"]), "ldapsearch -x -H ldap://dc -D cn=admin -w •••");
        assert_eq!(r(&["xfreerdp", "/u:admin", "/p:secret", "/v:x"]), "xfreerdp /u:admin /p:••• /v:x");
        assert_eq!(r(&["mysql", "-u", "root", "-pS3cret", "-h", "db"]), "mysql -u root -p••• -h db");
    }

    #[test]
    fn masks_impacket_credentials() {
        assert_eq!(r(&["psexec", "corp/admin:Passw0rd@10.0.0.5"]), "psexec corp/admin:•••@10.0.0.5");
        assert_eq!(r(&["secretsdump.py", "-hashes", "aad3:31d6", "corp/admin@x"]), "secretsdump.py -hashes ••• corp/admin@x");
        assert_eq!(r(&["getTGT.py", "-aesKey", "abcd", "corp/admin"]), "getTGT.py -aesKey ••• corp/admin");
        assert_eq!(r(&["impacket-psexec", "-no-pass", "corp/admin@x"]), "impacket-psexec -no-pass corp/admin@x");
    }

    #[test]
    fn masks_web_credentials() {
        assert_eq!(
            r(&["curl", "-u", "admin:secret", "-H", "Authorization: Bearer abc", "http://x/api?token=abc&page=2"]),
            "curl -u admin:••• -H Authorization: ••• http://x/api?token=•••&page=2"
        );
        assert_eq!(r(&["wget", "--password=hunter2", "http://x"]), "wget --password=••• http://x");
        assert_eq!(r(&["curl", "http://admin:pw@10.0.0.5/"]), "curl http://admin:•••@10.0.0.5/");
        assert_eq!(r(&["nmap", "--script-args", "creds.http=admin:pass", "x"]), "nmap --script-args creds.http=••• x");
    }

    #[test]
    fn leaves_ordinary_commands_alone() {
        for cmd in [
            &["nmap", "-sV", "-p", "22,80", "10.0.0.5"][..],
            &["ssh", "-p", "2222", "user@host"],
            &["ffuf", "-u", "http://x:8080/FUZZ", "-w", "words.txt", "-H", "Host: FUZZ.x"],
            &["amass", "enum", "-passive", "-d", "example.com"],
            &["gobuster", "dir", "-u", "http://x/a%20b", "-w", "list.txt"],
            &["git", "clone", "git@github.com:koocyy/snag"],
        ] {
            assert_eq!(r(cmd), cmd.join(" "));
        }
    }
}
