//! Vault list (PRD-043): `<data dir>/fluffmind.toml`, or one `--vault` folder.
//!
//! ```toml
//! [[vaults]]
//! id = "default"
//! path = "/srv/notes"   # relative paths resolve against the data dir
//! content_roots = ["foam"]   # optional (ADR-012); omitted or [] = the whole folder
//! git = "commit"   # optional snapshot (R3): "off" (default) | "commit" | "sync"
//! git_init = true  # optional: allow `git init` when the folder is in no repository
//! ```

use std::io::ErrorKind;
use std::net::IpAddr;
use std::path::{Path, PathBuf};

use serde::Deserialize;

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

/// `localhost`, `127.0.0.0/8` or `::1` (the bind check and the `Host` guard share it).
pub fn is_loopback(host: &str) -> bool {
    host.eq_ignore_ascii_case("localhost")
        || host.parse::<IpAddr>().is_ok_and(|ip| ip.is_loopback())
}

/// Without a token (auth mode `none`) the UI and the API are open, so they may only listen
/// on loopback unless `allow_open` (`FLUFFMIND_ALLOW_OPEN=1`): the Node server's S0 rule.
pub fn check_bind(host: &str, token: Option<&str>, allow_open: bool) -> Result<(), String> {
    if token.is_none() && !allow_open && !is_loopback(host) {
        return Err([
            format!("[fluffmind] Refusing to start: authentication is off and it binds a non-loopback host ({host}), so anyone who reaches this server can read and write the vault."),
            "Listen on loopback only (--host 127.0.0.1). To run an open instance on purpose, set FLUFFMIND_ALLOW_OPEN=1.".into(),
            "Behind the Node server (FLUFFMIND_CORE_URL), set FLUFFMIND_CORE_TOKEN instead.".into(),
        ]
        .join("\n"));
    }
    Ok(())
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
        assert!(check_bind("127.0.0.1", None, false).is_ok());
        assert!(check_bind("::1", None, false).is_ok());
        assert!(check_bind("localhost", None, false).is_ok());
        let refused = check_bind("0.0.0.0", None, false).unwrap_err();
        assert!(
            refused.contains("Refusing to start: authentication is off"),
            "{refused}"
        );
        assert!(refused.contains("FLUFFMIND_ALLOW_OPEN=1"), "{refused}");
        assert!(check_bind("0.0.0.0", None, true).is_ok());
        assert!(check_bind("0.0.0.0", Some("secret"), false).is_ok());
    }
}
