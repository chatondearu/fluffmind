//! The agent service (ADR-034 § 9, PRD-052 § 5, owner D4 and P1; card A5).
//!
//! On a desktop install, Settings → Agents' switch registers `fluffmind serve --agent-service`
//! the OS way, as the user: a macOS LaunchAgent, a Windows per-user logon task, a Linux systemd
//! user unit. Agents then reach the vaults with the window closed, and after a login. The
//! window's own server stops first (its vault folder locks go, ADR-034 § 5), then the service
//! starts and the window attaches to it (`supervise`): one writer, never two. Off removes the
//! registration and the window serves again. A Homebrew service (`brew services start
//! fluffmind`) already is an always-on `serve`: the switch shows it and registers nothing.
//!
//! The files are pure functions of the program they run (`render`); every OS command goes
//! through a `Runner`, which tests replace (never a real `launchctl`, `schtasks` or `systemctl`
//! from a test).

use std::future::IntoFuture;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use axum::body::Bytes;
use axum::extract::rejection::BytesRejection;
use axum::extract::State;
use axum::http::StatusCode;
use axum::routing::get;
use axum::{middleware, Json, Router};
use serde_json::{json, Value};
use tokio::net::TcpListener;
use tokio::sync::{mpsc, Notify};

use crate::server::{json_body, ApiError, Handle, Shared};

/// The LaunchAgent's label (and its plist's name).
pub const LABEL: &str = "io.github.chatondearu.fluffmind.agent";
/// The systemd user unit.
pub const UNIT: &str = "fluffmind-agent.service";
/// The scheduled task's name.
pub const TASK: &str = "Fluffmind Agent";
/// `serve`'s hidden flag: this process is the registered service.
pub const FLAG: &str = "--agent-service";
/// `brew services`' files for formula `fluffmind`: its current labels (`sh.brew.<formula>`)
/// and the older ones (`homebrew.mxcl.<formula>`, `homebrew.<formula>`).
const HOMEBREW_PLISTS: &[&str] = &["sh.brew.fluffmind.plist", "homebrew.mxcl.fluffmind.plist"];
const HOMEBREW_UNITS: &[&str] = &["sh.brew.fluffmind.service", "homebrew.fluffmind.service"];
/// The service's stdout and stderr (macOS; systemd has the journal), in the data dir.
const LOG: &str = "agent-service.log";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Os {
    MacOs,
    Windows,
    Linux,
}

impl Os {
    pub fn current() -> Option<Self> {
        if cfg!(target_os = "macos") {
            Some(Self::MacOs)
        } else if cfg!(windows) {
            Some(Self::Windows)
        } else if cfg!(target_os = "linux") {
            Some(Self::Linux)
        } else {
            None
        }
    }
}

/// What the service runs: this binary's `serve` on the window's data dir and address.
#[derive(Clone, Debug, PartialEq)]
pub struct Program {
    pub binary: PathBuf,
    pub data_dir: PathBuf,
    pub host: String,
    pub port: u16,
    /// The registering process's `PATH` (Git snapshots and GitHub vaults find `git` and `ssh`
    /// there); a LaunchAgent's own is `/usr/bin:/bin:/usr/sbin:/sbin`.
    pub path: Option<String>,
    /// Windows: the account the logon task runs as (`DOMAIN\user`).
    pub user: String,
}

impl Program {
    pub fn args(&self) -> Vec<String> {
        vec![
            "serve".into(),
            FLAG.into(),
            "--data-dir".into(),
            self.data_dir.to_string_lossy().into_owned(),
            "--host".into(),
            self.host.clone(),
            "--port".into(),
            self.port.to_string(),
        ]
    }

    /// A path that is not UTF-8 or holds a control character would not read back from the
    /// file it is written into.
    fn check(&self, os: Os) -> Result<(), String> {
        let text = |p: &Path| p.to_str().is_some_and(|s| !s.chars().any(char::is_control));
        if !text(&self.binary) || !text(&self.data_dir) {
            return Err(
                "The app's folder or its data folder has a name a service file cannot hold".into(),
            );
        }
        if os == Os::Windows && self.user.is_empty() {
            return Err("No Windows account to run the logon task as (USERNAME)".into());
        }
        Ok(())
    }
}

/// What to start this Fluffmind by later: the AppImage file (its binary sits in a mount that
/// goes with the process), else this binary as `stable_binary` names it.
pub fn own_binary() -> Option<PathBuf> {
    if let Some(appimage) = crate::appimage::file() {
        return Some(appimage);
    }
    Some(stable_binary(&std::env::current_exe().ok()?, Path::exists))
}

/// The path to register for `binary`: a binary Homebrew installed,
/// `<prefix>/Cellar/<formula>/<version>/<rest>`, by its stable `<prefix>/opt/<formula>/<rest>`
/// when that exists (`brew upgrade` and its cleanup remove the versioned folder); any other path
/// as is.
pub fn stable_binary(binary: &Path, exists: impl Fn(&Path) -> bool) -> PathBuf {
    let parts: Vec<_> = binary.components().collect();
    let Some(cellar) = parts.iter().position(|c| c.as_os_str() == "Cellar") else {
        return binary.to_path_buf();
    };
    if parts.len() < cellar + 4 {
        return binary.to_path_buf();
    }
    let opt: PathBuf = parts[..cellar]
        .iter()
        .chain(std::iter::once(&std::path::Component::Normal(
            "opt".as_ref(),
        )))
        .chain(std::iter::once(&parts[cellar + 1]))
        .chain(&parts[cellar + 3..])
        .collect();
    match exists(&opt) {
        true => opt,
        false => binary.to_path_buf(),
    }
}

/// The service's log (macOS: `agent-service.log` in the data dir) once over this at its start
/// is emptied: a restart loop never fills the disk.
pub const LOG_CAP: u64 = 1024 * 1024;

/// Empties the service's log when it is over `LOG_CAP` (`serve --agent-service` at its start).
pub fn trim_log(data_dir: &Path) {
    let path = data_dir.join(LOG);
    if std::fs::metadata(&path).is_ok_and(|m| m.len() > LOG_CAP) {
        let emptied = std::fs::OpenOptions::new()
            .write(true)
            .open(&path)
            .and_then(|file| file.set_len(0));
        if let Err(e) = emptied {
            eprintln!("agent service: {} not emptied: {e}", path.display());
        }
    }
}

/// Windows: the logon task starts the console binary, whose console window would stay open for
/// the service's life (closing it would end the service). The service leaves it at its start;
/// its output then goes nowhere. Elsewhere nothing.
pub fn detach_console() {
    #[cfg(windows)]
    {
        #[link(name = "kernel32")]
        extern "system" {
            fn FreeConsole() -> i32;
        }
        // SAFETY: no arguments; it only detaches this process from its console.
        unsafe {
            FreeConsole();
        }
    }
}

/// The registration file of `program` on `os`: a LaunchAgent plist, a task XML, a unit.
pub fn render(os: Os, program: &Program) -> String {
    let binary = program.binary.to_string_lossy();
    match os {
        Os::MacOs => {
            let args: String = std::iter::once(binary.into_owned())
                .chain(program.args())
                .map(|a| format!("\t\t<string>{}</string>\n", xml(&a)))
                .collect();
            let env = program.path.as_deref().map_or(String::new(), |path| {
                format!(
                    "\t<key>EnvironmentVariables</key>\n\t<dict>\n\t\t<key>PATH</key>\n\t\t<string>{}</string>\n\t</dict>\n",
                    xml(path)
                )
            });
            let log = xml(&program.data_dir.join(LOG).to_string_lossy());
            format!(
                r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
	<key>Label</key>
	<string>{LABEL}</string>
	<key>ProgramArguments</key>
	<array>
{args}	</array>
{env}	<key>RunAtLoad</key>
	<true/>
	<key>KeepAlive</key>
	<dict>
		<key>SuccessfulExit</key>
		<false/>
	</dict>
	<key>ProcessType</key>
	<string>Background</string>
	<key>StandardOutPath</key>
	<string>{log}</string>
	<key>StandardErrorPath</key>
	<string>{log}</string>
</dict>
</plist>
"#
            )
        }
        Os::Linux => {
            let exec: Vec<String> = std::iter::once(binary.into_owned())
                .chain(program.args())
                .map(|a| systemd_word(&a))
                .collect();
            let env = program.path.as_deref().map_or(String::new(), |path| {
                format!("Environment={}\n", systemd_word(&format!("PATH={path}")))
            });
            format!(
                "[Unit]\nDescription=Fluffmind agent service (Settings → Agents)\n\n[Service]\nExecStart={}\n{env}Restart=on-failure\nRestartSec=5\n\n[Install]\nWantedBy=default.target\n",
                exec.join(" ")
            )
        }
        Os::Windows => {
            let args: Vec<String> = program.args().iter().map(|a| windows_arg(a)).collect();
            format!(
                r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <RegistrationInfo>
    <Description>Fluffmind agent service (Settings → Agents)</Description>
  </RegistrationInfo>
  <Triggers>
    <LogonTrigger>
      <Enabled>true</Enabled>
      <UserId>{user}</UserId>
    </LogonTrigger>
  </Triggers>
  <Principals>
    <Principal id="Author">
      <UserId>{user}</UserId>
      <LogonType>InteractiveToken</LogonType>
      <RunLevel>LeastPrivilege</RunLevel>
    </Principal>
  </Principals>
  <Settings>
    <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
    <ExecutionTimeLimit>PT0S</ExecutionTimeLimit>
    <RestartOnFailure>
      <Interval>PT1M</Interval>
      <Count>999</Count>
    </RestartOnFailure>
  </Settings>
  <Actions Context="Author">
    <Exec>
      <Command>{binary}</Command>
      <Arguments>{args}</Arguments>
    </Exec>
  </Actions>
</Task>
"#,
                user = xml(&program.user),
                // Quoted: a folder name with a space must not split the program's path.
                binary = xml(&format!("\"{binary}\"")),
                args = xml(&args.join(" ")),
            )
        }
    }
}

/// The binary a registration file runs (`None`: not one of ours, or unreadable).
pub fn binary_of(os: Os, text: &str) -> Option<PathBuf> {
    let between = |text: &str, open: &str, close: &str| {
        let start = text.find(open)? + open.len();
        let end = text[start..].find(close)? + start;
        Some(unxml(&text[start..end]))
    };
    let path = match os {
        Os::MacOs => {
            let args = &text[text.find("<key>ProgramArguments</key>")?..];
            between(args, "<string>", "</string>")?
        }
        Os::Windows => {
            let command = between(text, "<Command>", "</Command>")?;
            command.trim_matches('"').to_string()
        }
        Os::Linux => {
            let exec = text
                .lines()
                .find_map(|line| line.strip_prefix("ExecStart="))?;
            first_systemd_word(exec)?
        }
    };
    // Absolute on that OS (read on any host: the fixtures).
    let absolute = match os {
        Os::Windows => {
            let b = path.as_bytes();
            path.starts_with(r"\\") || (b.len() > 2 && b[1] == b':' && b[2] == b'\\')
        }
        _ => path.starts_with('/'),
    };
    absolute.then(|| PathBuf::from(path))
}

fn xml(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

fn unxml(text: &str) -> String {
    text.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
}

/// One `ExecStart=` word, quoted: `\` and `"` escaped, `%` (a specifier) and `$` (a variable)
/// doubled.
fn systemd_word(word: &str) -> String {
    let mut out = String::from('"');
    for c in word.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '%' => out.push_str("%%"),
            '$' => out.push_str("$$"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn first_systemd_word(line: &str) -> Option<String> {
    let mut chars = line.trim_start().chars();
    if chars.next()? != '"' {
        return line.split_whitespace().next().map(str::to_string);
    }
    let mut out = String::new();
    while let Some(c) = chars.next() {
        match c {
            '\\' => out.push(chars.next()?),
            '"' => return Some(out.replace("%%", "%").replace("$$", "$")),
            c => out.push(c),
        }
    }
    None
}

/// One argument as `CommandLineToArgvW` reads it back.
fn windows_arg(arg: &str) -> String {
    if !arg.is_empty() && !arg.contains([' ', '\t', '"']) {
        return arg.to_string();
    }
    let mut out = String::from('"');
    let mut slashes = 0;
    for c in arg.chars() {
        if c == '\\' {
            slashes += 1;
            continue;
        }
        let escaped = if c == '"' { slashes * 2 + 1 } else { slashes };
        out.extend(std::iter::repeat_n('\\', escaped));
        slashes = 0;
        out.push(c);
    }
    out.extend(std::iter::repeat_n('\\', slashes * 2));
    out.push('"');
    out
}

/// The bytes written: `schtasks /XML` reads UTF-16 (a byte order mark, then little-endian).
fn file_bytes(os: Os, text: &str) -> Vec<u8> {
    match os {
        Os::Windows => std::iter::once(0xfeff)
            .chain(text.encode_utf16())
            .flat_map(u16::to_le_bytes)
            .collect(),
        _ => text.as_bytes().to_vec(),
    }
}

fn file_text(os: Os, bytes: &[u8]) -> Option<String> {
    match os {
        Os::Windows => {
            let units: Vec<u16> = bytes
                .as_chunks::<2>()
                .0
                .iter()
                .map(|pair| u16::from_le_bytes(*pair))
                .collect();
            let units = units.strip_prefix(&[0xfeff]).unwrap_or(&units);
            String::from_utf16(units).ok()
        }
        _ => String::from_utf8(bytes.to_vec()).ok(),
    }
}

/// Where the registrations are.
#[derive(Clone, Debug)]
pub struct Paths {
    /// Ours: the plist, the unit, or (Windows) the task's XML, kept as its record.
    pub ours: PathBuf,
    /// Homebrew's (`brew services`), on macOS and Linux: any of them registered counts.
    pub homebrew: Vec<PathBuf>,
}

/// Homebrew's registration files of formula `fluffmind` in the user's folder and the system's
/// (`sudo brew services`), under its current label and its older one.
pub fn homebrew_files(os: Os, user: &Path, system: &Path) -> Vec<PathBuf> {
    let names = match os {
        Os::MacOs => HOMEBREW_PLISTS,
        Os::Linux => HOMEBREW_UNITS,
        Os::Windows => return Vec::new(),
    };
    [user, system]
        .iter()
        .flat_map(|dir| names.iter().map(|name| dir.join(name)))
        .collect()
}

impl Paths {
    /// This user's; `None` without a home, config or state dir.
    pub fn of(os: Os) -> Option<Self> {
        Some(match os {
            Os::MacOs => {
                let agents = dirs::home_dir()?.join("Library/LaunchAgents");
                Self {
                    ours: agents.join(format!("{LABEL}.plist")),
                    homebrew: homebrew_files(os, &agents, Path::new("/Library/LaunchDaemons")),
                }
            }
            Os::Linux => {
                let units = dirs::config_dir()?.join("systemd/user");
                Self {
                    ours: units.join(UNIT),
                    homebrew: homebrew_files(os, &units, Path::new("/etc/systemd/system")),
                }
            }
            Os::Windows => Self {
                ours: crate::writer::state_dir()?
                    .join("fluffmind")
                    .join("agent-task.xml"),
                homebrew: Vec::new(),
            },
        })
    }

    fn homebrew(&self) -> bool {
        self.homebrew.iter().any(|p| p.exists())
    }
}

/// An agent service of this user's is registered (ours or Homebrew's): `agent login --desktop`
/// marks its credential `service = true`.
pub fn registered() -> bool {
    Os::current()
        .and_then(Paths::of)
        .is_some_and(|p| p.ours.exists() || p.homebrew())
}

/// This process, as `/health` names it (header `PROCESS_HEADER`): the switch tells another
/// fluffmind on its address from itself.
pub fn process_id() -> &'static str {
    static ID: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    ID.get_or_init(|| {
        let mut bytes = [0u8; 16];
        let _ = getrandom::fill(&mut bytes);
        bytes.iter().map(|b| format!("{b:02x}")).collect()
    })
}

pub const PROCESS_HEADER: &str = "x-fluffmind-process";

/// A fluffmind other than this process answers `/health` on `host:port` (a Homebrew service
/// under a label not known here, a `fluffmind serve` in a terminal).
pub async fn another_fluffmind(host: &str, port: u16) -> bool {
    let Some(answer) = crate::desktop::health(host, port).await else {
        return false;
    };
    let ours = format!("{PROCESS_HEADER}: {}", process_id());
    !answer.to_ascii_lowercase().contains(&ours)
}

/// One OS command.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cmd {
    pub program: &'static str,
    pub args: Vec<String>,
    /// Its failure stops the sequence.
    pub required: bool,
    /// Started, not waited for: it stops this very process (the service turning itself off).
    pub detach: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Step {
    Run(Cmd),
    /// Remove our registration file.
    RemoveFile,
}

fn run(program: &'static str, args: &[&str], required: bool) -> Step {
    Step::Run(Cmd {
        program,
        args: args.iter().map(|a| a.to_string()).collect(),
        required,
        detach: false,
    })
}

/// After the file is written: load and start it (a registration left from before, maybe failing,
/// is replaced).
pub fn on_steps(os: Os, paths: &Paths, uid: u32) -> Vec<Step> {
    let file = paths.ours.to_string_lossy();
    match os {
        Os::MacOs => vec![
            run(
                "launchctl",
                &["bootout", &format!("gui/{uid}/{LABEL}")],
                false,
            ),
            run(
                "launchctl",
                &["bootstrap", &format!("gui/{uid}"), &file],
                true,
            ),
        ],
        Os::Linux => vec![
            run("systemctl", &["--user", "daemon-reload"], true),
            run("systemctl", &["--user", "enable", UNIT], true),
            run("systemctl", &["--user", "restart", UNIT], true),
        ],
        Os::Windows => vec![
            run(
                "schtasks",
                &["/Create", "/TN", TASK, "/XML", &file, "/F"],
                true,
            ),
            run("schtasks", &["/Run", "/TN", TASK], true),
        ],
    }
}

/// Removes the registration, file included. `itself`: the service turning itself off. It is not
/// stopped (it exits 0 next, which none of the three restarts) but for macOS, whose `bootout`
/// it starts without waiting.
pub fn off_steps(os: Os, uid: u32, itself: bool) -> Vec<Step> {
    match os {
        Os::MacOs => vec![
            Step::RemoveFile,
            Step::Run(Cmd {
                program: "launchctl",
                args: vec!["bootout".into(), format!("gui/{uid}/{LABEL}")],
                required: false,
                detach: itself,
            }),
        ],
        // `disable` reads the unit's [Install] section: before the file goes.
        Os::Linux => {
            let mut steps = vec![
                run("systemctl", &["--user", "disable", UNIT], false),
                Step::RemoveFile,
                run("systemctl", &["--user", "daemon-reload"], false),
            ];
            if !itself {
                steps.push(run("systemctl", &["--user", "stop", UNIT], false));
            }
            steps
        }
        Os::Windows => {
            let mut steps = Vec::new();
            if !itself {
                steps.push(run("schtasks", &["/End", "/TN", TASK], false));
            }
            steps.push(run("schtasks", &["/Delete", "/TN", TASK, "/F"], false));
            steps.push(Step::RemoveFile);
            steps
        }
    }
}

/// Runs OS commands; tests give a fake.
pub trait Runner: Send + Sync {
    fn run(&self, cmd: &Cmd) -> Result<(), String>;
}

/// The real one.
pub struct OsRunner;

impl Runner for OsRunner {
    fn run(&self, cmd: &Cmd) -> Result<(), String> {
        let mut command = std::process::Command::new(cmd.program);
        command.args(&cmd.args).stdin(std::process::Stdio::null());
        let shown = || format!("`{} {}`", cmd.program, cmd.args.join(" "));
        if cmd.detach {
            command
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null());
            let mut child = command.spawn().map_err(|e| format!("{}: {e}", shown()))?;
            std::thread::spawn(move || child.wait());
            return Ok(());
        }
        let output = command.output().map_err(|e| format!("{}: {e}", shown()))?;
        match output.status.success() {
            true => Ok(()),
            false => Err(format!(
                "{} failed: {}",
                shown(),
                String::from_utf8_lossy(&output.stderr).trim()
            )),
        }
    }
}

/// What a switch asks of the process serving it (`supervise`).
#[derive(Debug, PartialEq, Eq)]
pub enum Handover {
    /// The service is registered: stop serving here, start it, attach to it.
    On,
    /// This process is the service and was turned off: unregister, then exit.
    Off,
}

pub struct Setup {
    pub os: Os,
    pub paths: Paths,
    pub program: Program,
    /// macOS: the `gui/<uid>` launchd domain.
    pub uid: u32,
    /// This process is the registered service (`serve --agent-service`).
    pub itself: bool,
    pub runner: Arc<dyn Runner>,
}

pub struct AgentService {
    setup: Setup,
    handovers: mpsc::UnboundedSender<Handover>,
}

impl AgentService {
    pub fn new(setup: Setup) -> (Arc<Self>, mpsc::UnboundedReceiver<Handover>) {
        let (handovers, received) = mpsc::unbounded_channel();
        (Arc::new(Self { setup, handovers }), received)
    }

    /// This machine's, for `serve`; `None` on another OS or without a home.
    pub fn here(program: Program, itself: bool) -> Option<Setup> {
        let os = Os::current()?;
        Some(Setup {
            os,
            paths: Paths::of(os)?,
            program,
            #[cfg(unix)]
            // SAFETY: getuid has no failure case.
            uid: unsafe { libc::getuid() },
            #[cfg(not(unix))]
            uid: 0,
            itself,
            runner: Arc::new(OsRunner),
        })
    }

    pub fn itself(&self) -> bool {
        self.setup.itself
    }

    fn ours(&self) -> Option<String> {
        file_text(self.setup.os, &std::fs::read(&self.setup.paths.ours).ok()?)
    }

    fn homebrew(&self) -> bool {
        self.setup.paths.homebrew()
    }

    /// Windows: the task itself, not only its XML record (`schtasks /Query`); elsewhere `None`.
    fn task_registered(&self) -> Option<bool> {
        let query = Cmd {
            program: "schtasks",
            args: vec!["/Query".into(), "/TN".into(), TASK.into()],
            required: false,
            detach: false,
        };
        (self.setup.os == Os::Windows).then(|| self.setup.runner.run(&query).is_ok())
    }

    /// A service is registered (ours or Homebrew's): credentials say `service = true`.
    pub fn on(&self) -> bool {
        self.setup.paths.ours.exists() || self.homebrew()
    }

    /// Ours is registered and its binary is there: the window waits for it, never serves
    /// beside it.
    pub fn awaited(&self) -> bool {
        self.ours()
            .and_then(|text| binary_of(self.setup.os, &text))
            .is_some_and(|binary| binary.exists())
    }

    /// `{ on, managedBy, state, binary, homebrew }` (`homebrew`: Homebrew's is registered too).
    /// On Windows it asks the Task Scheduler (blocking): a task gone, or one without its record,
    /// is `broken`.
    pub fn status(&self) -> Value {
        let homebrew = self.homebrew();
        let task = self.task_registered();
        if task == Some(true) && !self.setup.paths.ours.exists() {
            return json!({ "on": true, "managedBy": "fluffmind", "state": "broken", "binary": null, "homebrew": homebrew });
        }
        match self.ours() {
            Some(text) => {
                let binary = binary_of(self.setup.os, &text);
                let gone = task == Some(false) || !binary.as_ref().is_some_and(|b| b.exists());
                let state = if homebrew || gone {
                    "broken"
                } else if self.setup.itself {
                    "running"
                } else {
                    // Registered, but the window's own server answers: it does not run.
                    "stopped"
                };
                json!({ "on": true, "managedBy": "fluffmind", "state": state, "binary": binary, "homebrew": homebrew })
            }
            // Registered but unreadable: turning it off and on again replaces it.
            None if self.setup.paths.ours.exists() => {
                json!({ "on": true, "managedBy": "fluffmind", "state": "broken", "binary": null, "homebrew": homebrew })
            }
            None if homebrew => {
                json!({ "on": true, "managedBy": "homebrew", "state": "running", "binary": null, "homebrew": true })
            }
            None => self.off_status(),
        }
    }

    fn off_status(&self) -> Value {
        json!({ "on": false, "managedBy": null, "state": "stopped", "binary": self.setup.program.binary, "homebrew": false })
    }

    /// Writes our registration file (never Homebrew's).
    fn register(&self) -> Result<(), String> {
        let Setup {
            os, paths, program, ..
        } = &self.setup;
        program.check(*os)?;
        let bytes = file_bytes(*os, &render(*os, program));
        let dir = paths.ours.parent().unwrap_or(Path::new("."));
        let tmp = crate::fsio::temp_path(dir);
        std::fs::create_dir_all(dir)
            .and_then(|()| std::fs::write(&tmp, bytes))
            .and_then(|()| std::fs::rename(&tmp, &paths.ours))
            .map_err(|e| {
                let _ = std::fs::remove_file(&tmp);
                format!("Cannot write {}: {e}", paths.ours.display())
            })
    }

    fn steps(&self, steps: Vec<Step>) -> Result<(), String> {
        for step in steps {
            match step {
                Step::RemoveFile => match std::fs::remove_file(&self.setup.paths.ours) {
                    Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                        return Err(format!(
                            "Cannot remove {}: {e}",
                            self.setup.paths.ours.display()
                        ))
                    }
                    _ => {}
                },
                Step::Run(cmd) => match self.setup.runner.run(&cmd) {
                    Err(e) if cmd.required => return Err(e),
                    Err(e) => eprintln!("agent service: {e}"),
                    Ok(()) => {}
                },
            }
        }
        Ok(())
    }

    /// Loads and starts the registered service.
    pub fn start(&self) -> Result<(), String> {
        let Setup { os, paths, uid, .. } = &self.setup;
        self.steps(on_steps(*os, paths, *uid))
    }

    /// Unregisters ours; `itself`: from the service.
    pub fn unregister(&self, itself: bool) -> Result<(), String> {
        self.steps(off_steps(self.setup.os, self.setup.uid, itself))
    }
}

// --- HTTP ------------------------------------------------------------------------------------

/// `GET|PUT /api/system/agent-service`: only where `AppState::agent_service` holds (else an
/// unknown route), from a page of this machine (`remote::local_only`).
pub(crate) fn routes() -> Router<Shared> {
    Router::new()
        .route("/api/system/agent-service", get(status).put(switch))
        .route_layer(middleware::from_fn(crate::remote::local_only))
}

fn service(state: &Shared) -> Result<&AgentService, ApiError> {
    state
        .agent_service()
        .ok_or_else(|| ApiError::not_found("Not found"))
}

/// `AgentService::status` off the async runtime (Windows asks the Task Scheduler).
async fn current(state: &Shared) -> Result<Json<Value>, ApiError> {
    service(state)?;
    let state = state.clone();
    tokio::task::spawn_blocking(move || state.agent_service().expect("checked").status())
        .await
        .map(Json)
        .map_err(|e| ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()))
}

async fn status(State(state): State<Shared>) -> Result<Json<Value>, ApiError> {
    current(&state).await
}

/// `{ on }`. On writes our registration and hands over (`Handover::On`): the answer comes from
/// this server, the next ones from the service. Off unregisters ours; from the service, it
/// exits next (`Handover::Off`). Homebrew's is never touched (409 `homebrew`).
async fn switch(
    State(state): State<Shared>,
    body: Result<Bytes, BytesRejection>,
) -> Result<Json<Value>, ApiError> {
    let on = json_body(body)?
        .get("on")
        .and_then(Value::as_bool)
        .ok_or_else(|| ApiError::bad_request("\"on\" boolean is required"))?;
    let service = service(&state)?;
    let ours = service.setup.paths.ours.exists();
    if service.homebrew() && (on || !ours) {
        return Err(ApiError(
            StatusCode::CONFLICT,
            "Homebrew runs the agent service: `brew services stop fluffmind` turns it off".into(),
            Some("homebrew"),
        ));
    }
    let failed = |e: String| ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, &e);
    let blocking = |state: Shared, work: fn(&AgentService) -> Result<(), String>| async move {
        tokio::task::spawn_blocking(move || work(state.agent_service().expect("checked")))
            .await
            .map_err(|e| e.to_string())?
    };
    // Already so. The service itself only writes back a file removed under it; off still
    // clears a mark left by a service that did not start. A registration answered by this
    // server instead (stopped, broken) is written and started again below.
    if on && service.itself() {
        if !ours {
            blocking(state.clone(), AgentService::register)
                .await
                .map_err(failed)?;
        }
        return current(&state).await;
    }
    if !on && !ours {
        mark(&state, false);
        return current(&state).await;
    }
    if on {
        // Another fluffmind on the service's address (a Homebrew service under a label not
        // known here, a `serve` in a terminal): a second one would only fail on it.
        let program = &service.setup.program;
        if another_fluffmind(&program.host, program.port).await {
            return Err(ApiError(
                StatusCode::CONFLICT,
                format!(
                    "Another Fluffmind already serves {}:{} (a Homebrew service?): stop it first",
                    program.host, program.port
                ),
                Some("running"),
            ));
        }
        blocking(state.clone(), AgentService::register)
            .await
            .map_err(failed)?;
        mark(&state, true);
        let _ = service.handovers.send(Handover::On);
        return current(&state).await;
    }
    mark(&state, false);
    if service.itself() {
        let _ = service.handovers.send(Handover::Off);
        return Ok(Json(service.off_status()));
    }
    blocking(state.clone(), |s| s.unregister(false))
        .await
        .map_err(failed)?;
    current(&state).await
}

/// The command line's entries for this instance say whether a service answers there (card A6:
/// no answer is then an outage, not a permission state). A failure only loses the hint.
fn mark(state: &Shared, on: bool) {
    if let Some(Err(e)) = state.cli_link().map(|link| link.mark_service(on)) {
        eprintln!("agent service: credentials.toml not updated: {e}");
    }
}

// --- The process ---------------------------------------------------------------------------

/// How often an attached window checks the server it uses.
pub const POLL: Duration = Duration::from_secs(2);
/// A registered service silent this long: the window serves again (the page then says
/// `stopped`, with Turn off and on again).
pub const GRACE: Duration = Duration::from_secs(30);
/// Open requests (an event stream never ends by itself) get this long after a stop.
pub const DRAIN: Duration = Duration::from_secs(1);
/// Requests still holding a vault get this long to let its folder lock go before the service
/// starts (a refused service start is retried by the OS anyway).
const RELEASE: Duration = Duration::from_secs(10);

pub struct Supervise {
    pub host: String,
    pub port: u16,
    pub service: Option<(Arc<AgentService>, mpsc::UnboundedReceiver<Handover>)>,
    /// A fluffmind already answers on the port: the window uses it.
    pub attach: bool,
    /// The window closed, or a signal: drain and return.
    pub quit: Arc<Notify>,
    pub poll: Duration,
    pub grace: Duration,
    /// Sent once the process first serves or attaches (then the window opens).
    pub ready: Option<tokio::sync::oneshot::Sender<()>>,
}

/// Builds the server for the bound address, each time this process serves.
pub type Build = Box<
    dyn FnMut(
            SocketAddr,
        ) -> std::pin::Pin<
            Box<dyn std::future::Future<Output = Result<(Router, Handle), String>> + Send>,
        > + Send,
>;

enum Ended {
    Quit,
    On,
    Off,
}

/// Serves until `quit`, handing the vaults over to the agent service and back (ADR-034 § 9):
/// on `Handover::On` the server stops (listener first), closes its vaults and waits for their
/// folder locks to go, and only then starts the service; the process then waits while a
/// fluffmind answers on the port (or ours is registered, `GRACE` at most) and serves again once
/// none does. The service itself returns after `Handover::Off`.
pub async fn supervise(mut s: Supervise, mut build: Build) -> Result<(), String> {
    let mut attached = s.attach
        || s.service
            .as_ref()
            .is_some_and(|(svc, _)| !svc.itself() && svc.awaited());
    loop {
        if attached {
            if let Some(ready) = s.ready.take() {
                let _ = ready.send(());
            }
            if !detached(&s).await {
                return Ok(());
            }
            attached = false;
            println!("No fluffmind answers on the port: serving here");
        }
        let built = match TcpListener::bind((s.host.as_str(), s.port)).await {
            Ok(listener) => match listener.local_addr() {
                Ok(addr) => build(addr).await.map(|built| (listener, built)),
                Err(e) => Err(e.to_string()),
            },
            Err(e) => Err(format!("Cannot listen on {}:{}: {e}", s.host, s.port)),
        };
        let (listener, (app, handle)) = match built {
            Ok(built) => {
                if let Some(ready) = s.ready.take() {
                    let _ = ready.send(());
                }
                built
            }
            // A service is registered (slow, restarting, or it took the address or the vaults
            // meanwhile): the window waits for it and tries again, never exits.
            Err(e)
                if s.service
                    .as_ref()
                    .is_some_and(|(svc, _)| !svc.itself() && svc.on()) =>
            {
                eprintln!("{e}: waiting for the agent service");
                tokio::select! {
                    _ = s.quit.notified() => return Ok(()),
                    _ = tokio::time::sleep(s.poll) => {}
                }
                attached = true;
                continue;
            }
            Err(e) => return Err(e),
        };
        let handovers = s.service.as_mut().map(|(_, rx)| {
            // A second "on" sent before the first handover is no request of this server.
            while rx.try_recv().is_ok() {}
            rx
        });
        let ended = serve(listener, app, &s.quit, handovers).await?;
        handle.commit_pending().await;
        let Some((service, _)) = &s.service else {
            return Ok(());
        };
        match ended {
            Ended::Quit => return Ok(()),
            Ended::On => {
                handle.close_vaults();
                drop(handle);
                released().await;
                let start = service.clone();
                let started = tokio::task::spawn_blocking(move || start.start())
                    .await
                    .map_err(|e| e.to_string())?;
                match started {
                    Ok(()) => {
                        println!("Agent service started: this window uses it");
                        attached = true;
                    }
                    Err(e) => {
                        eprintln!("The agent service did not start: {e}");
                        let stop = service.clone();
                        let _ = tokio::task::spawn_blocking(move || stop.unregister(false)).await;
                    }
                }
            }
            Ended::Off => {
                handle.close_vaults();
                drop(handle);
                released().await;
                let stop = service.clone();
                tokio::task::spawn_blocking(move || stop.unregister(true))
                    .await
                    .map_err(|e| e.to_string())??;
                println!("Agent service turned off");
                return Ok(());
            }
        }
    }
}

/// Serves until `quit` or a handover; the listener closes at once, open requests get `DRAIN`.
async fn serve(
    listener: TcpListener,
    app: Router,
    quit: &Notify,
    handovers: Option<&mut mpsc::UnboundedReceiver<Handover>>,
) -> Result<Ended, String> {
    let (stop, stopped) = tokio::sync::oneshot::channel::<()>();
    let server = axum::serve(
        listener,
        // The peer address keys the per-client login limiter.
        app.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .with_graceful_shutdown(async move {
        let _ = stopped.await;
    });
    let mut server = tokio::spawn(server.into_future());
    let handover = async {
        match handovers {
            Some(rx) => rx.recv().await,
            None => std::future::pending().await,
        }
    };
    let ended = tokio::select! {
        result = &mut server => {
            result.map_err(|e| e.to_string())?.map_err(|e| e.to_string())?;
            return Ok(Ended::Quit);
        }
        _ = quit.notified() => Ended::Quit,
        handover = handover => match handover {
            Some(Handover::On) => Ended::On,
            Some(Handover::Off) => Ended::Off,
            None => Ended::Quit,
        },
    };
    let _ = stop.send(());
    let _ = tokio::time::timeout(DRAIN, server).await;
    Ok(ended)
}

/// Every vault folder lock of this process is gone, or `RELEASE` passed (logged).
async fn released() {
    let deadline = Instant::now() + RELEASE;
    while crate::writer::holds_any() {
        if Instant::now() >= deadline {
            eprintln!("A request still holds a vault: the agent service waits for it");
            return;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

/// Waits while a fluffmind answers on the port, or ours is registered and silent less than
/// `grace`; `false` on `quit`.
async fn detached(s: &Supervise) -> bool {
    let mut silent_since: Option<Instant> = None;
    loop {
        if !crate::desktop::is_fluffmind(&s.host, s.port).await {
            let awaited = s.service.as_ref().is_some_and(|(svc, _)| svc.awaited());
            let since = *silent_since.get_or_insert_with(Instant::now);
            if !awaited || since.elapsed() >= s.grace {
                return true;
            }
        } else {
            silent_since = None;
        }
        tokio::select! {
            _ = s.quit.notified() => return false,
            _ = tokio::time::sleep(s.poll) => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn program(binary: &str, data: &str) -> Program {
        Program {
            binary: binary.into(),
            data_dir: data.into(),
            host: "127.0.0.1".into(),
            port: 8788,
            path: Some("/usr/bin:/bin".into()),
            user: r"LAPTOP\ada".into(),
        }
    }

    fn fixture(name: &str) -> String {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/agent-service")
            .join(name);
        std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
    }

    #[test]
    fn each_registration_matches_its_fixture_and_reads_back() {
        let mac = program(
            "/Applications/Fluffmind.app/Contents/MacOS/fluffmind",
            "/Users/ada/.fluffmind",
        );
        let linux = program("/home/ada/bin/fluffmind", "/home/ada/.fluffmind");
        let windows = program(
            r"C:\Users\Ada Lovelace\Fluffmind\fluffmind.exe",
            r"C:\Users\Ada Lovelace\.fluffmind",
        );
        for (os, program, file) in [
            (Os::MacOs, &mac, "agent.plist"),
            (Os::Linux, &linux, "fluffmind-agent.service"),
            (Os::Windows, &windows, "agent-task.xml"),
        ] {
            let text = render(os, program);
            assert_eq!(text, fixture(file), "{file}");
            assert_eq!(
                binary_of(os, &text).as_ref(),
                Some(&program.binary),
                "{file}"
            );
            assert!(program.check(os).is_ok());
            assert_eq!(file_text(os, &file_bytes(os, &text)).unwrap(), text);
        }
        assert_eq!(
            file_bytes(Os::Windows, "<")[..4],
            [0xff, 0xfe, b'<', 0],
            "UTF-16LE with its byte order mark"
        );
        // The task's program is quoted: a space in a folder name does not split it.
        assert!(render(Os::Windows, &windows).contains(
            r"<Command>&quot;C:\Users\Ada Lovelace\Fluffmind\fluffmind.exe&quot;</Command>"
        ));
    }

    #[test]
    fn homebrew_is_looked_for_under_both_labels_in_both_folders() {
        let (user, system) = (Path::new("/u"), Path::new("/s"));
        let shown = |os| -> Vec<String> {
            homebrew_files(os, user, system)
                .iter()
                .map(|p| p.display().to_string())
                .collect()
        };
        assert_eq!(
            shown(Os::MacOs),
            [
                "/u/sh.brew.fluffmind.plist",
                "/u/homebrew.mxcl.fluffmind.plist",
                "/s/sh.brew.fluffmind.plist",
                "/s/homebrew.mxcl.fluffmind.plist",
            ]
        );
        assert_eq!(
            shown(Os::Linux),
            [
                "/u/sh.brew.fluffmind.service",
                "/u/homebrew.fluffmind.service",
                "/s/sh.brew.fluffmind.service",
                "/s/homebrew.fluffmind.service",
            ]
        );
        assert!(shown(Os::Windows).is_empty());
    }

    #[test]
    fn a_homebrew_binary_is_registered_by_its_opt_path() {
        let cellar = Path::new("/home/linuxbrew/.linuxbrew/Cellar/fluffmind/2.0.0/bin/fluffmind");
        let opt = Path::new("/home/linuxbrew/.linuxbrew/opt/fluffmind/bin/fluffmind");
        assert_eq!(stable_binary(cellar, |p| p == opt), opt);
        // No opt link: the path as it is; not Homebrew's: as is too.
        assert_eq!(stable_binary(cellar, |_| false), cellar);
        let plain = Path::new("/Applications/Fluffmind.app/Contents/MacOS/fluffmind");
        assert_eq!(stable_binary(plain, |_| true), plain);
        let short = Path::new("/opt/homebrew/Cellar/fluffmind");
        assert_eq!(stable_binary(short, |_| true), short);
    }

    #[test]
    fn a_log_over_the_cap_is_emptied_at_start() {
        let dir = tempfile::tempdir().unwrap();
        let log = dir.path().join(LOG);
        trim_log(dir.path()); // no log: nothing
        std::fs::write(&log, vec![b'x'; LOG_CAP as usize]).unwrap();
        trim_log(dir.path());
        assert_eq!(
            std::fs::metadata(&log).unwrap().len(),
            LOG_CAP,
            "at the cap: kept"
        );
        std::fs::write(&log, vec![b'x'; LOG_CAP as usize + 1]).unwrap();
        trim_log(dir.path());
        assert_eq!(std::fs::metadata(&log).unwrap().len(), 0);
    }

    #[test]
    fn odd_paths_are_quoted_and_read_back() {
        let odd = program("/opt/My Apps/fl\"uff%mind$1 & <b>", "/data/a b");
        let windows = program(r"C:\My Apps\a & <b>'s.exe", r"C:\data\a b");
        for (os, odd) in [
            (Os::MacOs, &odd),
            (Os::Linux, &odd),
            (Os::Windows, &windows),
        ] {
            let text = render(os, odd);
            assert_eq!(binary_of(os, &text).as_ref(), Some(&odd.binary), "{os:?}");
        }
        let unit = render(Os::Linux, &odd);
        assert!(
            unit.contains(r#"ExecStart="/opt/My Apps/fl\"uff%%mind$$1 & <b>""#),
            "{unit}"
        );
        assert_eq!(windows_arg(r"C:\a b\"), r#""C:\a b\\""#);
        assert_eq!(windows_arg(r#"say "hi""#), r#""say \"hi\"""#);
        assert_eq!(windows_arg("plain"), "plain");
        assert_eq!(windows_arg(""), r#""""#);
        // A newline would end the line it is written on.
        let broken = program("/opt/a\nExecStartPre=/bin/evil", "/data");
        assert!(broken.check(Os::Linux).is_err());
        assert!(program("/opt/fluffmind", "/data\r")
            .check(Os::MacOs)
            .is_err());
        let mut nobody = program(r"C:\f.exe", r"C:\d");
        nobody.user.clear();
        assert!(nobody.check(Os::Windows).is_err());
        assert!(nobody.check(Os::Linux).is_ok());
        // Not ours, or a relative path: no binary.
        assert_eq!(
            binary_of(Os::Linux, "[Service]\nExecStart=fluffmind\n"),
            None
        );
        assert_eq!(binary_of(Os::MacOs, "<plist/>"), None);
    }

    #[test]
    fn on_and_off_run_the_os_commands_in_order() {
        let paths = Paths {
            ours: "/home/ada/.config/systemd/user/fluffmind-agent.service".into(),
            homebrew: Vec::new(),
        };
        let shown = |steps: Vec<Step>| -> Vec<String> {
            steps
                .into_iter()
                .map(|s| match s {
                    Step::RemoveFile => "rm".into(),
                    Step::Run(c) => format!(
                        "{}{} {}",
                        if c.detach { "&" } else { "" },
                        c.program,
                        c.args.join(" ")
                    ),
                })
                .collect()
        };
        assert_eq!(
            shown(on_steps(Os::Linux, &paths, 501)),
            [
                "systemctl --user daemon-reload",
                "systemctl --user enable fluffmind-agent.service",
                "systemctl --user restart fluffmind-agent.service",
            ]
        );
        assert_eq!(
            shown(off_steps(Os::Linux, 501, false)),
            [
                "systemctl --user disable fluffmind-agent.service",
                "rm",
                "systemctl --user daemon-reload",
                "systemctl --user stop fluffmind-agent.service",
            ]
        );
        assert_eq!(
            shown(off_steps(Os::Linux, 501, true)),
            [
                "systemctl --user disable fluffmind-agent.service",
                "rm",
                "systemctl --user daemon-reload",
            ],
            "the service exits 0 by itself"
        );
        let plist = Paths {
            ours: "/Users/ada/Library/LaunchAgents/io.github.chatondearu.fluffmind.agent.plist"
                .into(),
            homebrew: Vec::new(),
        };
        assert_eq!(
            shown(on_steps(Os::MacOs, &plist, 501)),
            [
                "launchctl bootout gui/501/io.github.chatondearu.fluffmind.agent",
                "launchctl bootstrap gui/501 /Users/ada/Library/LaunchAgents/io.github.chatondearu.fluffmind.agent.plist",
            ]
        );
        assert_eq!(
            shown(off_steps(Os::MacOs, 501, true)),
            [
                "rm",
                "&launchctl bootout gui/501/io.github.chatondearu.fluffmind.agent"
            ]
        );
        let task = Paths {
            ours: r"C:\Users\ada\AppData\Local\fluffmind\agent-task.xml".into(),
            homebrew: Vec::new(),
        };
        assert_eq!(
            shown(on_steps(Os::Windows, &task, 0)),
            [
                r"schtasks /Create /TN Fluffmind Agent /XML C:\Users\ada\AppData\Local\fluffmind\agent-task.xml /F",
                "schtasks /Run /TN Fluffmind Agent",
            ]
        );
        assert_eq!(
            shown(off_steps(Os::Windows, 0, false)),
            [
                "schtasks /End /TN Fluffmind Agent",
                "schtasks /Delete /TN Fluffmind Agent /F",
                "rm",
            ]
        );
    }
}
