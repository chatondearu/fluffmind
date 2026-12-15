//! One process per vault folder (ADR-034 § 5): `serve` and `fluffmind mcp` lock the folder, keyed
//! on its canonical path, so the same folder opened by id or by path, through a symlink, in
//! another case, or from two data dirs, is refused while another process holds it.

use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

struct Machine {
    home: tempfile::TempDir,
}

impl Machine {
    fn new() -> Self {
        let machine = Self {
            home: tempfile::tempdir().unwrap(),
        };
        std::fs::create_dir_all(machine.vault()).unwrap();
        std::fs::write(machine.vault().join("index.md"), "# Index\n").unwrap();
        machine
    }

    fn path(&self, rel: &str) -> PathBuf {
        self.home.path().join(rel)
    }

    fn vault(&self) -> PathBuf {
        self.path("notes")
    }

    /// The binary as this machine's user: one HOME and one state dir for every process.
    fn command(&self) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_fluffmind"));
        command
            .env_clear()
            .env("HOME", self.home.path())
            .env("XDG_STATE_HOME", self.path("state"));
        command
    }

    /// A data dir whose `fluffmind.toml` names the vault folder as `docs`.
    fn data_dir(&self, name: &str) -> PathBuf {
        let data = self.path(name);
        std::fs::create_dir_all(&data).unwrap();
        let toml = format!(
            "[[vaults]]\nid = \"docs\"\npath = \"{}\"\n",
            self.vault().display()
        );
        std::fs::write(data.join("fluffmind.toml"), toml).unwrap();
        data
    }

    /// `serve` on `data`, once it listens; its port.
    fn serve(&self, data: &Path) -> (Running, u16) {
        let port = free_port();
        let mut child = self
            .command()
            .args(["serve", "--port", &port.to_string(), "--data-dir"])
            .arg(data)
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let lines = BufReader::new(child.stdout.take().unwrap()).lines();
        let running = Running(child);
        for line in lines {
            if line.unwrap().starts_with("fluffmind listening") {
                return (running, port);
            }
        }
        panic!("serve did not start");
    }

    /// `fluffmind mcp --vault <vault>` with stdin closed: refused, it exits non-zero at once;
    /// its stderr.
    fn mcp_refused(&self, vault: &Path) -> String {
        let output = self
            .command()
            .args(["mcp", "--vault"])
            .arg(vault)
            .stdin(Stdio::null())
            .output()
            .unwrap();
        let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
        assert!(!output.status.success(), "{}: {stderr}", vault.display());
        stderr
    }

    /// `fluffmind mcp --vault <vault>` answers `initialize`, then exits 0 when stdin closes.
    fn mcp_serves(&self, vault: &Path) {
        use std::io::Write;
        let mut child = self
            .command()
            .args(["mcp", "--vault"])
            .arg(vault)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let mut stdin = child.stdin.take().unwrap();
        writeln!(
            stdin,
            r#"{{"jsonrpc":"2.0","id":1,"method":"initialize","params":{{"protocolVersion":"2025-03-26","capabilities":{{}},"clientInfo":{{"name":"t","version":"1"}}}}}}"#
        )
        .unwrap();
        let mut answer = String::new();
        BufReader::new(child.stdout.take().unwrap())
            .read_line(&mut answer)
            .unwrap();
        assert!(answer.contains("serverInfo"), "{answer}");
        drop(stdin);
        assert!(child.wait().unwrap().success());
    }
}

fn free_port() -> u16 {
    std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
}

/// A `serve` child, stopped when dropped (a failed assertion included).
struct Running(Child);

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn stop(serve: Running) {
    drop(serve);
}

#[test]
fn mcp_on_a_folder_serve_holds_is_refused_until_serve_stops() {
    let machine = Machine::new();
    let data = machine.data_dir("data");
    let (serve, port) = machine.serve(&data);
    let url = format!("http://127.0.0.1:{port}/api/mcp");

    let mut names = vec![machine.vault()];
    #[cfg(unix)]
    {
        let link = machine.path("link");
        std::os::unix::fs::symlink(machine.vault(), &link).unwrap();
        names.push(link);
    }
    // Where the file system folds case (macOS, Windows), another case is the same folder.
    let upper = machine.path("NOTES");
    if upper.is_dir() {
        names.push(upper);
    }
    for name in &names {
        let stderr = machine.mcp_refused(name);
        assert!(
            stderr.contains("Fluffmind is running on this vault") && stderr.contains(&url),
            "{}: {stderr}",
            name.display()
        );
    }

    stop(serve);
    machine.mcp_serves(&machine.vault());
}

/// A `serve` whose stdout reader went away (as `serve` above once its first line is read) keeps
/// serving and keeps the folder: its status lines never panic on the broken pipe.
#[test]
fn serve_keeps_its_vault_when_its_stdout_closes() {
    let machine = Machine::new();
    let port = free_port();
    let mut child = machine
        .command()
        .args(["serve", "--port", &port.to_string(), "--data-dir"])
        .arg(machine.data_dir("data"))
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    drop(child.stdout.take());
    let mut serve = Running(child);
    // Listening: the status lines were written (to the closed pipe) by then.
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while std::net::TcpStream::connect(("127.0.0.1", port)).is_err() {
        assert!(std::time::Instant::now() < deadline, "serve did not start");
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    std::thread::sleep(std::time::Duration::from_millis(200));
    assert!(serve.0.try_wait().unwrap().is_none(), "serve exited");
    machine.mcp_refused(&machine.vault());
    stop(serve);
}

#[test]
fn a_second_data_dir_naming_the_same_folder_does_not_serve_it() {
    let machine = Machine::new();
    let (first, port) = machine.serve(&machine.data_dir("one"));
    let output = machine
        .command()
        .args(["serve", "--port", &free_port().to_string(), "--data-dir"])
        .arg(machine.data_dir("two"))
        .output()
        .unwrap();
    stop(first);
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("Fluffmind is running on this vault")
            && stderr.contains(&format!("http://127.0.0.1:{port}/api/mcp")),
        "{stderr}"
    );
}
