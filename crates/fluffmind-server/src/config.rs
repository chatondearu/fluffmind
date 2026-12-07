//! Vault list (PRD-043): `<data dir>/fluffmind.toml`, or one `--vault` folder.
//!
//! ```toml
//! [[vaults]]
//! id = "default"
//! path = "/srv/notes"   # relative paths resolve against the data dir
//! content_roots = ["foam"]   # optional (ADR-012); omitted or [] = the whole folder
//! git = "commit"   # optional snapshot (R3): "off" (default) | "commit" | "sync"
//! git_init = true  # optional: allow `git init` when the folder is in no repository
//!
//! [auth]               # optional solo lock (R4b), written by `fluffmind set-pin|set-password`
//! mode = "password"    # "none" (default) | "pin" (loopback only) | "password"
//! hash = "$argon2id$…"
//! ```

use std::io::ErrorKind;
use std::net::IpAddr;
use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::auth::{check_hash, Lock, Secret};
use crate::snapshot::GitMode;

/// Vault id of a `--vault` folder; also the Node server's auth-off workspace id.
pub const DEFAULT_VAULT_ID: &str = "default";

pub const CONFIG_FILE: &str = "fluffmind.toml";

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct VaultEntry {
    pub id: String,
    pub path: PathBuf,
    /// Normalized vault-relative folders the index sees; empty = all.
    pub content_roots: Vec<String>,
    pub git: GitMode,
    pub git_init: bool,
}

// Other entry fields of PRD-043 (name, remote) belong to later slices; serde ignores
// them until then.
#[derive(Deserialize)]
struct RawConfig {
    #[serde(default)]
    vaults: Vec<RawVault>,
}

#[derive(Deserialize)]
struct RawVault {
    id: String,
    path: PathBuf,
    #[serde(default)]
    content_roots: Vec<String>,
    #[serde(default)]
    git: GitMode,
    #[serde(default)]
    git_init: bool,
}

/// `normalizeContentRoots` of `apps/web/server/vault/content-roots.ts`: trimmed, no outer
/// slashes, no empty / `.` / `..` segments, deduplicated.
fn normalize_content_roots(roots: Vec<String>) -> Result<Vec<String>, String> {
    let mut out: Vec<String> = Vec::new();
    for raw in roots {
        let root = raw.trim().trim_matches('/');
        if root.is_empty() {
            return Err("content root must not be empty".into());
        }
        if root.contains('\\') || root.contains('\0') {
            return Err(format!(
                "content root \"{raw}\" must use forward slashes only"
            ));
        }
        if root
            .split('/')
            .any(|s| s.is_empty() || s == "." || s == "..")
        {
            return Err(format!(
                "content root \"{raw}\" contains invalid path segments"
            ));
        }
        if !out.iter().any(|r| r == root) {
            out.push(root.to_string());
        }
    }
    Ok(out)
}

/// Vault ids appear in URLs and match Node workspace ids.
fn is_valid_id(id: &str) -> bool {
    !id.is_empty()
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
        && id != "."
        && id != ".."
}

/// Parse `fluffmind.toml` text; relative vault paths resolve against `base`.
pub fn parse(text: &str, base: &Path) -> Result<Vec<VaultEntry>, String> {
    let raw: RawConfig = toml::from_str(text).map_err(|e| format!("{CONFIG_FILE}: {e}"))?;
    if raw.vaults.is_empty() {
        return Err(format!("{CONFIG_FILE} lists no [[vaults]]"));
    }
    let mut entries: Vec<VaultEntry> = Vec::with_capacity(raw.vaults.len());
    for vault in raw.vaults {
        if !is_valid_id(&vault.id) {
            return Err(format!(
                "{CONFIG_FILE}: vault id \"{}\" must use letters, digits, \".\", \"_\" or \"-\"",
                vault.id
            ));
        }
        if entries.iter().any(|e| e.id == vault.id) {
            return Err(format!(
                "{CONFIG_FILE}: duplicate vault id \"{}\"",
                vault.id
            ));
        }
        let content_roots = normalize_content_roots(vault.content_roots)
            .map_err(|e| format!("{CONFIG_FILE}: vault \"{}\": {e}", vault.id))?;
        entries.push(VaultEntry {
            id: vault.id,
            path: base.join(vault.path),
            content_roots,
            git: vault.git,
            git_init: vault.git_init,
        });
    }
    Ok(entries)
}

/// `--vault` (snapshot mode `git`, no `git_init`) wins over the config file.
pub fn load(
    data_dir: &Path,
    vault: Option<&Path>,
    git: GitMode,
) -> Result<Vec<VaultEntry>, String> {
    if let Some(vault) = vault {
        return Ok(vec![VaultEntry {
            id: DEFAULT_VAULT_ID.into(),
            path: std::path::absolute(vault).map_err(|e| e.to_string())?,
            git,
            ..Default::default()
        }]);
    }
    let file = data_dir.join(CONFIG_FILE);
    match std::fs::read_to_string(&file) {
        Ok(text) => parse(&text, data_dir),
        Err(e) if e.kind() == ErrorKind::NotFound => Err(format!(
            "No vaults: pass --vault <path> or create {}",
            file.display()
        )),
        Err(e) => Err(format!("{}: {e}", file.display())),
    }
}

#[derive(Deserialize)]
struct RawAuthFile {
    #[serde(default)]
    auth: RawAuth,
}

#[derive(Deserialize, Default)]
struct RawAuth {
    mode: Option<String>,
    hash: Option<String>,
}

fn read_config(data_dir: &Path) -> Result<Option<String>, String> {
    let file = data_dir.join(CONFIG_FILE);
    match std::fs::read_to_string(&file) {
        Ok(text) => Ok(Some(text)),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("{}: {e}", file.display())),
    }
}

/// The `[auth]` table of `<data dir>/fluffmind.toml`, read even with `--vault`: the lock
/// belongs to the instance, not to a vault. No file, no table or mode `none` = no lock.
pub fn load_lock(data_dir: &Path) -> Result<Option<Lock>, String> {
    let Some(text) = read_config(data_dir)? else {
        return Ok(None);
    };
    let raw: RawAuthFile = toml::from_str(&text).map_err(|e| format!("{CONFIG_FILE}: {e}"))?;
    let secret = match raw.auth.mode.as_deref() {
        None | Some("none") => return Ok(None),
        Some("pin") => Secret::Pin,
        Some("password") => Secret::Password,
        Some(other) => {
            return Err(format!(
                "{CONFIG_FILE}: [auth] mode \"{other}\" must be \"none\", \"pin\" or \"password\""
            ))
        }
    };
    let name = secret.name();
    let hash = raw.auth.hash.ok_or_else(|| {
        format!("{CONFIG_FILE}: [auth] mode \"{name}\" needs a hash: run `fluffmind set-{name}`")
    })?;
    check_hash(&hash).map_err(|e| format!("{CONFIG_FILE}: {e}"))?;
    Ok(Some(Lock { secret, hash }))
}

/// `text` with `[auth] mode` and `hash` set; everything else (comments too) is kept.
fn with_lock(text: &str, lock: &Lock) -> Result<String, String> {
    let mut doc: toml_edit::DocumentMut =
        text.parse().map_err(|e| format!("{CONFIG_FILE}: {e}"))?;
    let auth = doc
        .entry("auth")
        .or_insert(toml_edit::table())
        .as_table_like_mut()
        .ok_or_else(|| format!("{CONFIG_FILE}: auth must be a table"))?;
    auth.insert("mode", toml_edit::value(lock.secret.name()));
    auth.insert("hash", toml_edit::value(lock.hash.as_str()));
    Ok(doc.to_string())
}

/// Writes the lock into `<data dir>/fluffmind.toml` (created if missing); returns its path.
/// The file and the data dir end up owner-only: the hash of a 6-digit PIN is cracked
/// offline in seconds by anyone who can read it.
pub async fn save_lock(data_dir: &Path, lock: &Lock) -> Result<PathBuf, String> {
    let file = data_dir.join(CONFIG_FILE);
    let text = with_lock(&read_config(data_dir)?.unwrap_or_default(), lock)?;
    crate::fsio::write_private(&file, text.as_bytes())
        .map_err(|e| format!("{}: {e}", file.display()))?;
    Ok(file)
}

/// The lock `serve` starts with: the one in `fluffmind.toml`, else, on a first start,
/// `admin_password` (`FLUFFMIND_ADMIN_PASSWORD`, for a container with no shell) is saved as
/// a password lock. Once a lock exists the variable is ignored.
pub async fn start_lock(
    data_dir: &Path,
    admin_password: Option<&str>,
) -> Result<Option<Lock>, String> {
    if let Some(lock) = load_lock(data_dir)? {
        return Ok(Some(lock));
    }
    let Some(password) = admin_password.filter(|p| !p.is_empty()) else {
        return Ok(None);
    };
    let lock = Lock::new(Secret::Password, password)
        .map_err(|e| format!("FLUFFMIND_ADMIN_PASSWORD: {e}"))?;
    let file = save_lock(data_dir, &lock).await?;
    println!(
        "FLUFFMIND_ADMIN_PASSWORD set the master password in {}",
        file.display()
    );
    Ok(Some(lock))
}

/// `localhost`, `127.0.0.0/8` or `::1` (the bind check and the `Host` guard share it).
pub fn is_loopback(host: &str) -> bool {
    host.eq_ignore_ascii_case("localhost")
        || host.parse::<IpAddr>().is_ok_and(|ip| ip.is_loopback())
}

/// A non-loopback bind needs a password lock (owner decision 5: never a PIN), or, without
/// a lock (auth mode `none`), a token or `allow_open` (`FLUFFMIND_ALLOW_OPEN=1`): the Node
/// server's S0 rule.
pub fn check_bind(
    host: &str,
    token: Option<&str>,
    allow_open: bool,
    lock: Option<Secret>,
) -> Result<(), String> {
    if is_loopback(host) {
        return Ok(());
    }
    match lock {
        Some(Secret::Pin) => Err([
            format!("[fluffmind] Refusing to start: a PIN only locks a loopback instance, and this binds {host}."),
            "A LAN or VPS bind needs a password: run `fluffmind set-password` (it replaces the PIN), or listen on loopback only (--host 127.0.0.1).".into(),
        ]
        .join("\n")),
        Some(Secret::Password) => Ok(()),
        None if token.is_none() && !allow_open => Err([
            format!("[fluffmind] Refusing to start: authentication is off and it binds a non-loopback host ({host}), so anyone who reaches this server can read and write the vault."),
            "Lock it with a password (`fluffmind set-password`, or FLUFFMIND_ADMIN_PASSWORD on a container's first start), or listen on loopback only (--host 127.0.0.1). To run an open instance on purpose, set FLUFFMIND_ALLOW_OPEN=1.".into(),
            "Behind the Node server (FLUFFMIND_CORE_URL), set FLUFFMIND_CORE_TOKEN instead.".into(),
        ]
        .join("\n")),
        None => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_vaults_and_resolves_relative_paths() {
        let entries = parse(
            "[[vaults]]\nid = \"a\"\npath = \"/srv/a\"\nname = \"A\"\ncontent_roots = [\" /foam/ \", \"docs/x\", \"foam\"]\ngit = \"sync\"\ngit_init = true\n\n[[vaults]]\nid = \"b\"\npath = \"b\"\n",
            Path::new("/data"),
        )
        .unwrap();
        assert_eq!(
            entries,
            vec![
                VaultEntry {
                    id: "a".into(),
                    path: "/srv/a".into(),
                    content_roots: vec!["foam".into(), "docs/x".into()],
                    git: GitMode::Sync,
                    git_init: true,
                },
                VaultEntry {
                    id: "b".into(),
                    path: "/data/b".into(),
                    ..Default::default()
                },
            ]
        );
        let bad = "[[vaults]]\nid = \"a\"\npath = \"p\"\ngit = \"live\"\n";
        assert!(parse(bad, Path::new("/data")).is_err());
    }

    #[test]
    fn rejects_bad_content_roots() {
        for roots in [
            "[\"\"]",
            "[\"/\"]",
            "[\"a/../b\"]",
            "[\"a//b\"]",
            "[\"a\\\\b\"]",
        ] {
            let text = format!("[[vaults]]\nid = \"a\"\npath = \"p\"\ncontent_roots = {roots}\n");
            assert!(parse(&text, Path::new("/data")).is_err(), "{roots}");
        }
    }

    #[test]
    fn rejects_bad_configs() {
        let base = Path::new("/data");
        assert!(parse("", base).unwrap_err().contains("no [[vaults]]"));
        assert!(parse("[[vaults]]\nid = \"a\"\n", base).is_err());
        assert!(parse("[[vaults]]\nid = \"../x\"\npath = \"p\"\n", base)
            .unwrap_err()
            .contains("must use"));
        let dup = "[[vaults]]\nid = \"a\"\npath = \"p\"\n[[vaults]]\nid = \"a\"\npath = \"q\"\n";
        assert!(parse(dup, base).unwrap_err().contains("duplicate"));
    }

    #[test]
    fn vault_flag_wins_and_missing_config_is_explained() {
        let dir = tempfile::tempdir().unwrap();
        let entries = load(dir.path(), Some(dir.path()), GitMode::Commit).unwrap();
        assert_eq!(entries[0].id, DEFAULT_VAULT_ID);
        assert_eq!(entries[0].git, GitMode::Commit);
        assert!(!entries[0].git_init);
        assert!(load(dir.path(), None, GitMode::Off)
            .unwrap_err()
            .contains("--vault"));
    }

    #[test]
    fn non_loopback_bind_needs_a_token_or_allow_open() {
        assert!(check_bind("127.0.0.1", None, false, None).is_ok());
        assert!(check_bind("::1", None, false, None).is_ok());
        assert!(check_bind("localhost", None, false, None).is_ok());
        let refused = check_bind("0.0.0.0", None, false, None).unwrap_err();
        assert!(
            refused.contains("Refusing to start: authentication is off"),
            "{refused}"
        );
        assert!(refused.contains("FLUFFMIND_ALLOW_OPEN=1"), "{refused}");
        assert!(check_bind("0.0.0.0", None, true, None).is_ok());
        assert!(check_bind("0.0.0.0", Some("secret"), false, None).is_ok());
    }

    #[test]
    fn a_pin_is_loopback_only_and_a_password_binds_anywhere() {
        assert!(check_bind("127.0.0.1", None, false, Some(Secret::Pin)).is_ok());
        for (token, open) in [(None, false), (None, true), (Some("t"), false)] {
            let refused = check_bind("192.168.1.5", token, open, Some(Secret::Pin)).unwrap_err();
            assert!(
                refused.contains("a PIN only locks a loopback instance"),
                "{refused}"
            );
            assert!(refused.contains("fluffmind set-password"), "{refused}");
        }
        assert!(check_bind("0.0.0.0", None, false, Some(Secret::Password)).is_ok());
    }

    fn a_hash() -> String {
        crate::auth::hash_secret("123456").unwrap()
    }

    #[test]
    fn the_lock_is_read_from_the_auth_table() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(load_lock(dir.path()).unwrap(), None, "no file");
        let write = |text: &str| std::fs::write(dir.path().join(CONFIG_FILE), text).unwrap();

        write("[[vaults]]\nid = \"a\"\npath = \"p\"\n");
        assert_eq!(load_lock(dir.path()).unwrap(), None, "no [auth]");
        write("[auth]\nmode = \"none\"\nhash = \"x\"\n");
        assert_eq!(load_lock(dir.path()).unwrap(), None);
        let hash = a_hash();
        write(&format!("[auth]\nmode = \"pin\"\nhash = \"{hash}\"\n"));
        assert_eq!(
            load_lock(dir.path()).unwrap(),
            Some(Lock {
                secret: Secret::Pin,
                hash
            })
        );
        for (text, error) in [
            ("[auth]\nmode = \"password\"\n", "set-password"),
            ("[auth]\nmode = \"users\"\n", "must be"),
            ("[auth]\nmode = \"pin\"\nhash = \"plain\"\n", "argon2id"),
        ] {
            write(text);
            let refused = load_lock(dir.path()).unwrap_err();
            assert!(refused.contains(error), "{text}: {refused}");
        }
    }

    #[tokio::test]
    async fn the_admin_password_locks_a_first_start_only() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(start_lock(dir.path(), None).await.unwrap(), None);
        assert_eq!(start_lock(dir.path(), Some("")).await.unwrap(), None);
        let short = start_lock(dir.path(), Some("short")).await.unwrap_err();
        assert!(short.contains("FLUFFMIND_ADMIN_PASSWORD"), "{short}");
        assert_eq!(load_lock(dir.path()).unwrap(), None, "nothing written");

        let first = start_lock(dir.path(), Some("first password"))
            .await
            .unwrap()
            .unwrap();
        assert_eq!(first.secret, Secret::Password);
        assert_eq!(load_lock(dir.path()).unwrap(), Some(first.clone()));
        // Later starts keep the saved lock, whatever the variable says.
        let later = start_lock(dir.path(), Some("other password"))
            .await
            .unwrap();
        assert_eq!(later, Some(first));
    }

    #[tokio::test]
    async fn saving_the_lock_keeps_the_rest_of_the_file() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join(CONFIG_FILE);
        std::fs::write(
            &file,
            "# my notes\n[[vaults]]\nid = \"a\"\npath = \"p\"\n\n[auth]\nmode = \"pin\" # was a PIN\nhash = \"old\"\n",
        )
        .unwrap();
        let lock = Lock {
            secret: Secret::Password,
            hash: a_hash(),
        };
        save_lock(dir.path(), &lock).await.unwrap();
        let text = std::fs::read_to_string(&file).unwrap();
        assert!(text.starts_with("# my notes\n[[vaults]]"), "{text}");
        assert_eq!(load_lock(dir.path()).unwrap(), Some(lock.clone()));
        assert_eq!(parse(&text, dir.path()).unwrap()[0].id, "a");

        // A fresh data dir gets a file with the [auth] table only.
        let fresh = dir.path().join("new");
        save_lock(&fresh, &lock).await.unwrap();
        assert_eq!(load_lock(&fresh).unwrap(), Some(lock));
    }
}
