//! `fluffmind serve` on a fresh data dir creates vault `notes` (card rust-core-default-vault).

use std::io::{BufRead, BufReader};
use std::path::Path;
use std::process::{Command, Stdio};

fn serve(home: &Path, data: &Path, default_vault: Option<&Path>) -> Command {
    let port = std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let mut command = Command::new(env!("CARGO_BIN_EXE_fluffmind"));
    command
        .args(["serve", "--port", &port.to_string(), "--data-dir"])
        .arg(data)
        .env_clear()
        .env("HOME", home);
    if let Some(path) = default_vault {
        command.env("FLUFFMIND_DEFAULT_VAULT", path);
    }
    command
}

/// A machine with the image's `/vaults` volume uses it for the implicit default.
fn has_container_volume() -> bool {
    Path::new("/vaults").is_dir()
}

/// Runs `serve` until it listens; returns (stdout, stderr).
fn start_and_stop(mut command: Command) -> (String, String) {
    let mut child = command
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdout = String::new();
    for line in BufReader::new(child.stdout.take().unwrap()).lines() {
        let line = line.unwrap();
        stdout.push_str(&line);
        stdout.push('\n');
        if line.starts_with("fluffmind listening") {
            break;
        }
    }
    let _ = child.kill();
    let mut stderr = String::new();
    std::io::Read::read_to_string(&mut child.stderr.take().unwrap(), &mut stderr).unwrap();
    child.wait().unwrap();
    (stdout, stderr)
}

#[test]
fn an_implicit_default_that_cannot_be_created_warns_and_starts_empty() {
    if has_container_volume() {
        return;
    }
    let home = tempfile::tempdir().unwrap();
    // `~/FluffMind` is a file: the folder cannot be created (as a root-owned /vaults).
    std::fs::write(home.path().join("FluffMind"), "").unwrap();
    let data = home.path().join(".fluffmind");
    let (stdout, stderr) = start_and_stop(serve(home.path(), &data, None));
    assert!(stdout.contains("fluffmind listening"), "{stdout}\n{stderr}");
    assert!(!stdout.contains("vault notes"), "{stdout}");
    assert!(
        stderr.contains("warning: Cannot create the default vault"),
        "{stderr}"
    );
    assert!(stderr.contains("Starting without a vault"), "{stderr}");
    assert!(!data.join("fluffmind.toml").exists(), "nothing written");
}

#[test]
fn a_fresh_laptop_start_creates_notes_under_documents() {
    if has_container_volume() {
        return;
    }
    let home = tempfile::tempdir().unwrap();
    std::fs::create_dir(home.path().join("Documents")).unwrap();
    let data = home.path().join(".fluffmind");
    let mut child = serve(home.path(), &data, None)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut created = None;
    for line in BufReader::new(child.stdout.take().unwrap()).lines() {
        let line = line.unwrap();
        if let Some(path) = line.strip_prefix("created default vault notes at ") {
            created = Some(path.to_string());
        }
        if line.starts_with("vault notes = ") {
            break;
        }
    }
    let _ = child.kill();
    child.wait().unwrap();
    let notes = std::fs::canonicalize(home.path().join("Documents/FluffMind/notes")).unwrap();
    assert_eq!(created.as_deref(), Some(notes.to_str().unwrap()));
    let toml = std::fs::read_to_string(data.join("fluffmind.toml")).unwrap();
    assert!(toml.contains("default_vault = false"), "{toml}");
}

#[test]
fn an_explicit_default_vault_inside_the_data_dir_refuses_to_start() {
    let home = tempfile::tempdir().unwrap();
    let data = home.path().join("data");
    let output = serve(home.path(), &data, Some(&data.join("notes")))
        .output()
        .unwrap();
    assert!(!output.status.success());
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(
        stderr.contains("Cannot create the default vault"),
        "{stderr}"
    );
    assert!(stderr.contains("data dir"), "{stderr}");
}

#[test]
fn an_empty_default_vault_variable_turns_it_off() {
    let home = tempfile::tempdir().unwrap();
    let data = home.path().join("data");
    let output = serve(home.path(), &data, Some(Path::new("")))
        .output()
        .unwrap();
    // Solo with no vault and no default: the old message.
    assert!(!output.status.success());
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(stderr.contains("No vaults"), "{stderr}");
    assert!(!home.path().join("FluffMind").exists());
}
