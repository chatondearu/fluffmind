//! Vault list (PRD-043): `<data dir>/fluffmind.toml`, or one `--vault` folder.
//!
//! ```toml
//! [[vaults]]
//! id = "default"
//! path = "/srv/notes"   # relative paths resolve against the data dir
//! ```

use std::io::ErrorKind;
use std::net::IpAddr;
use std::path::{Path, PathBuf};

use serde::Deserialize;

/// Vault id of a `--vault` folder; also the Node server's auth-off workspace id.
pub const DEFAULT_VAULT_ID: &str = "default";

pub const CONFIG_FILE: &str = "fluffmind.toml";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VaultEntry {
    pub id: String,
    pub path: PathBuf,
}

// Other entry fields of PRD-043 (name, content_roots, git, remote) belong to later
// slices; serde ignores them until then.
#[derive(Deserialize)]
struct RawConfig {
    #[serde(default)]
    vaults: Vec<RawVault>,
}

#[derive(Deserialize)]
struct RawVault {
    id: String,
    path: PathBuf,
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
        entries.push(VaultEntry {
            id: vault.id,
            path: base.join(vault.path),
        });
    }
    Ok(entries)
}

/// `--vault` wins over the config file.
pub fn load(data_dir: &Path, vault: Option<&Path>) -> Result<Vec<VaultEntry>, String> {
    if let Some(vault) = vault {
        return Ok(vec![VaultEntry {
            id: DEFAULT_VAULT_ID.into(),
            path: std::path::absolute(vault).map_err(|e| e.to_string())?,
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

fn is_loopback(host: &str) -> bool {
    host == "localhost" || host.parse::<IpAddr>().is_ok_and(|ip| ip.is_loopback())
}

/// Without a token the API is open, so it may only listen on loopback.
pub fn check_bind(host: &str, token: Option<&str>) -> Result<(), String> {
    if token.is_none() && !is_loopback(host) {
        return Err(format!(
            "Refusing to bind {host} without FLUFFMIND_CORE_TOKEN (required off-loopback)"
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_vaults_and_resolves_relative_paths() {
        let entries = parse(
            "[[vaults]]\nid = \"a\"\npath = \"/srv/a\"\nname = \"A\"\n\n[[vaults]]\nid = \"b\"\npath = \"b\"\n",
            Path::new("/data"),
        )
        .unwrap();
        assert_eq!(
            entries,
            vec![
                VaultEntry {
                    id: "a".into(),
                    path: "/srv/a".into()
                },
                VaultEntry {
                    id: "b".into(),
                    path: "/data/b".into()
                },
            ]
        );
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
        let entries = load(dir.path(), Some(dir.path())).unwrap();
        assert_eq!(entries[0].id, DEFAULT_VAULT_ID);
        assert!(load(dir.path(), None).unwrap_err().contains("--vault"));
    }

    #[test]
    fn non_loopback_bind_needs_a_token() {
        assert!(check_bind("127.0.0.1", None).is_ok());
        assert!(check_bind("::1", None).is_ok());
        assert!(check_bind("localhost", None).is_ok());
        assert!(check_bind("0.0.0.0", None).is_err());
        assert!(check_bind("0.0.0.0", Some("secret")).is_ok());
    }
}
