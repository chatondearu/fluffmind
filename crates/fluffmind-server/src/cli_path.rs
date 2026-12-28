//! The `fluffmind` command on `PATH` (card A8, PRD-052 § 6, ADR-034 D3).
//!
//! The binary is the CLI. Homebrew and the Linux desktop archive (`bin/`) put it on `PATH`; the
//! macOS `Fluffmind.app` of the archive and the Windows zip do not. Settings → Agents' button
//! does, as the user and without admin rights: macOS and Linux link `~/.local/bin/fluffmind` to
//! the running binary, Windows adds the binary's folder to the user `PATH` (`HKCU\Environment`).
//! It never replaces anything but a dangling link left by a moved Fluffmind, and Remove only
//! takes back what it made. A desktop install only (`AppState::cli_path`), from the app's own
//! page on this machine.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use axum::extract::{Request, State};
use axum::http::StatusCode;
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use serde_json::{json, Value};

use crate::server::{ApiError, Shared};

/// The command's name in the link folder (and the file name a Fluffmind binary has).
const COMMAND: &str = "fluffmind";

/// The longest environment value Windows takes, in UTF-16 units, its NUL aside.
const MAX_PATH_VALUE: usize = 32_766;

/// Where the command goes and what it runs.
#[derive(Clone, Debug)]
pub struct CliPath {
    /// The running binary (a Homebrew one by its `opt/` path: `service::stable_binary`).
    pub binary: PathBuf,
    /// macOS and Linux: the link's folder (`~/.local/bin`). Windows: the binary's folder, added
    /// to the user `PATH`.
    pub folder: PathBuf,
    /// The `PATH` this process started with: is `folder` on it.
    pub path: Option<OsString>,
}

/// What `<folder>/fluffmind` is now (macOS, Linux).
#[derive(Debug, PartialEq, Eq)]
enum Link {
    /// A link to this binary (the one the button makes; Remove takes it back).
    Ours,
    /// This binary itself (the Linux desktop archive unpacked in `~/.local`): installed, never
    /// removed.
    Itself,
    Missing,
    /// A dangling link to a binary named `fluffmind` (an app moved or deleted since): ours to
    /// replace.
    Stale,
    /// Anything else (a file, a folder, a link to a program that is there, another Fluffmind
    /// included): never touched.
    Taken,
}

fn link_state(link: &Path, binary: &Path) -> Link {
    let meta = match std::fs::symlink_metadata(link) {
        Ok(meta) => meta,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Link::Missing,
        Err(_) => return Link::Taken,
    };
    let symlink = meta.file_type().is_symlink();
    let resolved = |p: &Path| std::fs::canonicalize(p).ok();
    if resolved(link).is_some_and(|l| Some(l) == resolved(binary)) {
        return if symlink { Link::Ours } else { Link::Itself };
    }
    // A link to something that is there (Homebrew's binary, a dev build, a wrapper) is someone's.
    if !symlink || link.exists() {
        return Link::Taken;
    }
    match std::fs::read_link(link) {
        Ok(target) if target.file_name().is_some_and(fluffmind_name) => Link::Stale,
        _ => Link::Taken,
    }
}

/// The file names a Fluffmind has: the binary, and the AppImage as released.
fn fluffmind_name(name: &std::ffi::OsStr) -> bool {
    name.to_str()
        .is_some_and(|n| n == COMMAND || (n.starts_with("fluffmind-") && n.ends_with(".AppImage")))
}

/// A binary run from a place that goes away: a macOS App Translocation copy (an app opened from
/// its download folder), a mounted disk image (`/Volumes`), or the temporary folder (a Windows
/// exe run from inside its zip). A link or a `PATH` entry to it would break.
fn temporary(binary: &Path, temp: &Path) -> bool {
    binary
        .components()
        .any(|c| c.as_os_str() == "AppTranslocation")
        || binary.starts_with("/Volumes")
        || binary.starts_with(temp)
        || std::fs::canonicalize(temp).is_ok_and(|t| binary.starts_with(t))
}

/// Does a Windows `PATH` entry name `folder`: any case, quotes or a trailing separator aside,
/// `%VAR%`s expanded by `expand`.
fn names_folder(entry: &str, folder: &str, expand: &dyn Fn(&str) -> String) -> bool {
    let norm = |s: &str| {
        s.trim()
            .trim_matches('"')
            .trim_end_matches(['\\', '/'])
            .to_lowercase()
    };
    !entry.trim().is_empty() && norm(&expand(entry)) == norm(folder)
}

/// `current` (a `;`-separated Windows `PATH`) with `folder` appended, or `None` when an entry
/// already names it. Every other entry is kept as written.
pub fn with_folder(current: &str, folder: &str, expand: &dyn Fn(&str) -> String) -> Option<String> {
    if current.split(';').any(|e| names_folder(e, folder, expand)) {
        return None;
    }
    let sep = if current.is_empty() || current.ends_with(';') {
        ""
    } else {
        ";"
    };
    Some(format!("{current}{sep}{folder}"))
}

/// `current` without the entries naming `folder`, or `None` when none does. Every other entry is
/// kept as written.
pub fn without_folder(
    current: &str,
    folder: &str,
    expand: &dyn Fn(&str) -> String,
) -> Option<String> {
    let kept: Vec<&str> = current
        .split(';')
        .filter(|e| !names_folder(e, folder, expand))
        .collect();
    (kept.len() != current.split(';').count()).then(|| kept.join(";"))
}

/// The lines that put `folder` on `PATH`, one per shell family.
fn shell_lines(folder: &Path) -> Value {
    let text = folder.display().to_string();
    let sh: String = text
        .chars()
        .flat_map(|c| match c {
            '\\' | '"' | '$' | '`' => vec!['\\', c],
            c => vec![c],
        })
        .collect();
    let fish = text.replace('\\', "\\\\").replace('\'', "\\'");
    json!([
        { "shell": "bash, zsh", "line": format!("export PATH=\"{sh}:$PATH\"") },
        { "shell": "fish", "line": format!("fish_add_path '{fish}'") },
    ])
}

fn conflict(message: &str, reason: &'static str) -> ApiError {
    ApiError(StatusCode::CONFLICT, message.into(), Some(reason))
}

fn failed(e: impl std::fmt::Display) -> ApiError {
    ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string())
}

impl CliPath {
    /// This machine's: `None` without a path to this binary or a home folder.
    pub fn here() -> Option<Self> {
        let binary = crate::service::own_binary()?;
        let folder = if cfg!(windows) {
            binary.parent()?.to_path_buf()
        } else {
            dirs::home_dir()?.join(".local").join("bin")
        };
        Some(Self {
            binary,
            folder,
            path: std::env::var_os("PATH"),
        })
    }

    fn link(&self) -> PathBuf {
        self.folder.join(COMMAND)
    }

    fn on_path(&self) -> bool {
        self.path
            .as_ref()
            .is_some_and(|p| std::env::split_paths(p).any(|dir| dir == self.folder))
    }

    /// The folder as a `PATH` entry (Windows).
    fn folder_entry(&self) -> Result<&str, ApiError> {
        self.folder
            .to_str()
            .filter(|f| !f.contains(';'))
            .ok_or_else(|| {
                conflict(
                    "The app's folder has a name PATH cannot hold",
                    "folder-name",
                )
            })
    }

    /// `{ installed, removable, taken, path, onPath, lines }`: `path` is the link (the folder on
    /// Windows), `removable` what Remove takes back, `taken` a file there that is not ours to
    /// replace, `lines` the shell lines that put the folder on `PATH` when this process's `PATH`
    /// lacks it.
    pub fn status(&self) -> Result<Value, ApiError> {
        if cfg!(windows) {
            let current = windows::user_path()?.0;
            let installed = with_folder(&current, self.folder_entry()?, &windows::expand).is_none();
            return Ok(json!({
                "installed": installed,
                "removable": installed,
                "taken": false,
                "path": self.folder.display().to_string(),
                "onPath": installed || self.on_path(),
                "lines": null,
            }));
        }
        let state = link_state(&self.link(), &self.binary);
        let on_path = self.on_path();
        Ok(json!({
            "installed": state == Link::Ours || state == Link::Itself,
            "removable": state == Link::Ours,
            "taken": state == Link::Taken,
            "path": self.link().display().to_string(),
            "onPath": on_path,
            "lines": if on_path { Value::Null } else { shell_lines(&self.folder) },
        }))
    }

    /// Links the command (macOS, Linux) or adds the folder to the user `PATH` (Windows).
    pub fn install(&self) -> Result<(), ApiError> {
        if temporary(&self.binary, &std::env::temp_dir()) {
            return Err(conflict(
                "Fluffmind runs from a temporary place (a disk image, a zip, its download folder): copy it to a lasting folder (Applications on macOS) and open it from there first",
                "temporary",
            ));
        }
        if cfg!(windows) {
            let (current, kind) = windows::user_path()?;
            let Some(path) = with_folder(&current, self.folder_entry()?, &windows::expand) else {
                return Ok(());
            };
            if path.encode_utf16().count() > MAX_PATH_VALUE {
                return Err(conflict(
                    "Your user PATH is too long to take another folder",
                    "path-too-long",
                ));
            }
            return windows::set_user_path(&path, kind);
        }
        let link = self.link();
        let taken = || {
            conflict(
                &format!(
                    "{} already exists and is not a link to this app: remove or rename it first",
                    link.display()
                ),
                "exists",
            )
        };
        match link_state(&link, &self.binary) {
            Link::Ours | Link::Itself => return Ok(()),
            Link::Taken => return Err(taken()),
            Link::Stale => std::fs::remove_file(&link).map_err(failed)?,
            Link::Missing => {
                let mut folder = std::fs::DirBuilder::new();
                folder.recursive(true);
                #[cfg(unix)]
                std::os::unix::fs::DirBuilderExt::mode(&mut folder, 0o755);
                folder.create(&self.folder).map_err(failed)?;
            }
        }
        match symlink(&self.binary, &link) {
            // Something appeared there meanwhile: never replaced.
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => Err(taken()),
            result => result.map_err(failed),
        }
    }

    /// Takes back what `install` made: the link to this binary (never anything else), or the
    /// folder's entries in the user `PATH` (Windows).
    pub fn remove(&self) -> Result<(), ApiError> {
        if cfg!(windows) {
            let (current, kind) = windows::user_path()?;
            return match without_folder(&current, self.folder_entry()?, &windows::expand) {
                Some(path) => windows::set_user_path(&path, kind),
                None => Ok(()),
            };
        }
        match link_state(&self.link(), &self.binary) {
            Link::Ours => std::fs::remove_file(self.link()).map_err(failed),
            Link::Missing => Ok(()),
            _ => Err(conflict(
                "Only the link this app made is removed: this one is not it",
                "not-ours",
            )),
        }
    }
}

#[cfg(unix)]
fn symlink(target: &Path, link: &Path) -> std::io::Result<()> {
    std::os::unix::fs::symlink(target, link)
}

#[cfg(not(unix))]
fn symlink(_: &Path, _: &Path) -> std::io::Result<()> {
    Err(std::io::ErrorKind::Unsupported.into())
}

/// Windows: the user `PATH`, value `Path` of `HKCU\Environment`, read and written as stored
/// (`%VAR%` entries stay unexpanded; `expand` reads them for comparisons only). Elsewhere the
/// calls are stubs that fail, so this code type-checks on every OS.
mod windows {
    use std::ffi::c_void;
    use std::ptr::null_mut;

    use super::failed;
    use crate::server::ApiError;

    type Hkey = *mut c_void;
    const HKEY_CURRENT_USER: isize = 0x8000_0001_u32 as i32 as isize;
    const KEY_QUERY_VALUE: u32 = 0x0001;
    const KEY_SET_VALUE: u32 = 0x0002;
    const REG_SZ: u32 = 1;
    const REG_EXPAND_SZ: u32 = 2;
    const ERROR_FILE_NOT_FOUND: i32 = 2;
    const HWND_BROADCAST: isize = 0xffff;
    const WM_SETTINGCHANGE: u32 = 0x001A;
    const SMTO_ABORTIFHUNG: u32 = 0x0002;

    #[cfg(windows)]
    #[link(name = "advapi32")]
    extern "system" {
        fn RegOpenKeyExW(key: Hkey, sub: *const u16, options: u32, sam: u32, out: *mut Hkey)
            -> i32;
        fn RegQueryValueExW(
            key: Hkey,
            name: *const u16,
            reserved: *mut u32,
            kind: *mut u32,
            data: *mut u8,
            size: *mut u32,
        ) -> i32;
        fn RegSetValueExW(
            key: Hkey,
            name: *const u16,
            reserved: u32,
            kind: u32,
            data: *const u8,
            size: u32,
        ) -> i32;
        fn RegCloseKey(key: Hkey) -> i32;
    }

    #[cfg(windows)]
    #[link(name = "user32")]
    extern "system" {
        fn SendMessageTimeoutW(
            window: isize,
            msg: u32,
            wparam: usize,
            lparam: isize,
            flags: u32,
            timeout: u32,
            result: *mut usize,
        ) -> isize;
    }

    #[cfg(windows)]
    #[link(name = "kernel32")]
    extern "system" {
        fn ExpandEnvironmentStringsW(src: *const u16, dst: *mut u16, size: u32) -> u32;
    }

    // Same signatures, never called: `CliPath` takes the Unix branch there.
    #[cfg(not(windows))]
    #[allow(non_snake_case)]
    mod stubs {
        use super::Hkey;
        const UNSUPPORTED: i32 = 50;
        pub unsafe fn RegOpenKeyExW(_: Hkey, _: *const u16, _: u32, _: u32, _: *mut Hkey) -> i32 {
            UNSUPPORTED
        }
        pub unsafe fn RegQueryValueExW(
            _: Hkey,
            _: *const u16,
            _: *mut u32,
            _: *mut u32,
            _: *mut u8,
            _: *mut u32,
        ) -> i32 {
            UNSUPPORTED
        }
        pub unsafe fn RegSetValueExW(
            _: Hkey,
            _: *const u16,
            _: u32,
            _: u32,
            _: *const u8,
            _: u32,
        ) -> i32 {
            UNSUPPORTED
        }
        pub unsafe fn RegCloseKey(_: Hkey) -> i32 {
            0
        }
        pub unsafe fn SendMessageTimeoutW(
            _: isize,
            _: u32,
            _: usize,
            _: isize,
            _: u32,
            _: u32,
            _: *mut usize,
        ) -> isize {
            0
        }
        pub unsafe fn ExpandEnvironmentStringsW(_: *const u16, _: *mut u16, _: u32) -> u32 {
            0
        }
    }
    #[cfg(not(windows))]
    use stubs::*;

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(Some(0)).collect()
    }

    /// `s` with its `%VAR%`s expanded (as written when that fails).
    pub fn expand(s: &str) -> String {
        let src = wide(s);
        // SAFETY: a size query, no buffer.
        let size = unsafe { ExpandEnvironmentStringsW(src.as_ptr(), null_mut(), 0) };
        if size == 0 {
            return s.to_string();
        }
        let mut out = vec![0u16; size as usize];
        // SAFETY: `out` holds `size` units; the answer counts the NUL.
        let written = unsafe { ExpandEnvironmentStringsW(src.as_ptr(), out.as_mut_ptr(), size) };
        if written == 0 || written > size {
            return s.to_string();
        }
        out.truncate(written as usize - 1);
        String::from_utf16(&out).unwrap_or_else(|_| s.to_string())
    }

    struct Key(Hkey);

    impl Drop for Key {
        fn drop(&mut self) {
            // SAFETY: an open key, closed once.
            unsafe {
                RegCloseKey(self.0);
            }
        }
    }

    fn open(access: u32) -> Result<Key, ApiError> {
        let mut key: Hkey = null_mut();
        let sub = wide("Environment");
        // SAFETY: `sub` is NUL-terminated; `key` receives the handle.
        let status =
            unsafe { RegOpenKeyExW(HKEY_CURRENT_USER as Hkey, sub.as_ptr(), 0, access, &mut key) };
        match status {
            0 => Ok(Key(key)),
            e => Err(failed(format!("HKCU\\Environment not opened (error {e})"))),
        }
    }

    /// The user `PATH` as stored and its type (`REG_EXPAND_SZ` when there is none yet).
    pub fn user_path() -> Result<(String, u32), ApiError> {
        let key = open(KEY_QUERY_VALUE)?;
        let name = wide("Path");
        let (mut kind, mut size) = (0u32, 0u32);
        // SAFETY: a size query, no buffer.
        let status = unsafe {
            RegQueryValueExW(
                key.0,
                name.as_ptr(),
                null_mut(),
                &mut kind,
                null_mut(),
                &mut size,
            )
        };
        if status == ERROR_FILE_NOT_FOUND {
            return Ok((String::new(), REG_EXPAND_SZ));
        }
        if status != 0 {
            return Err(failed(format!("The user PATH not read (error {status})")));
        }
        if kind != REG_SZ && kind != REG_EXPAND_SZ {
            return Err(failed("The user PATH is not text"));
        }
        let mut data = vec![0u16; (size as usize).div_ceil(2)];
        let mut bytes = u32::try_from(data.len() * 2).map_err(failed)?;
        // SAFETY: `data` holds `bytes` bytes.
        let status = unsafe {
            RegQueryValueExW(
                key.0,
                name.as_ptr(),
                null_mut(),
                &mut kind,
                data.as_mut_ptr().cast(),
                &mut bytes,
            )
        };
        if status != 0 {
            return Err(failed(format!("The user PATH not read (error {status})")));
        }
        data.truncate(bytes as usize / 2);
        while data.last() == Some(&0) {
            data.pop();
        }
        String::from_utf16(&data)
            .map(|text| (text, kind))
            .map_err(|_| failed("The user PATH is not text"))
    }

    /// Writes the user `PATH` (its type kept) and tells running programs it changed, so a new
    /// terminal started from Explorer or the Start menu has it.
    pub fn set_user_path(value: &str, kind: u32) -> Result<(), ApiError> {
        let key = open(KEY_SET_VALUE)?;
        let name = wide("Path");
        let data = wide(value);
        let bytes = u32::try_from(data.len() * 2).map_err(failed)?;
        // SAFETY: `data` holds `bytes` bytes, NUL included.
        let status =
            unsafe { RegSetValueExW(key.0, name.as_ptr(), 0, kind, data.as_ptr().cast(), bytes) };
        if status != 0 {
            return Err(failed(format!(
                "The user PATH not written (error {status})"
            )));
        }
        let area = wide("Environment");
        let mut result = 0usize;
        // SAFETY: `area` is NUL-terminated and outlives the call (bounded by its timeout).
        unsafe {
            SendMessageTimeoutW(
                HWND_BROADCAST,
                WM_SETTINGCHANGE,
                0,
                area.as_ptr() as isize,
                SMTO_ABORTIFHUNG,
                5000,
                &mut result,
            );
        }
        Ok(())
    }
}

// --- HTTP ------------------------------------------------------------------------------------

/// `GET|POST|DELETE /api/system/cli-path`: only where `AppState::cli_path` holds (else an
/// unknown route), from a page of this machine (`remote::local_only`) on the app's own origin.
pub(crate) fn routes() -> Router<Shared> {
    Router::new()
        .route(
            "/api/system/cli-path",
            get(status).post(install).delete(remove),
        )
        .route_layer(middleware::from_fn(same_origin))
        .route_layer(middleware::from_fn(crate::remote::local_only))
}

/// The app's own page only (`Sec-Fetch-Site: same-origin`): a link from elsewhere or a client
/// that does not say finds no route.
pub(crate) async fn same_origin(request: Request, next: Next) -> Response {
    let ours = request
        .headers()
        .get("sec-fetch-site")
        .is_some_and(|v| v.as_bytes().eq_ignore_ascii_case(b"same-origin"));
    if !ours {
        return ApiError::not_found("Not found").into_response();
    }
    next.run(request).await
}

/// The desktop's `CliPath`, its work off the async runtime (Windows broadcasts and may wait).
async fn run(
    state: &Shared,
    work: fn(&CliPath) -> Result<Value, ApiError>,
) -> Result<Json<Value>, ApiError> {
    let cli = state
        .cli_path()
        .cloned()
        .ok_or_else(|| ApiError::not_found("Not found"))?;
    tokio::task::spawn_blocking(move || work(&cli))
        .await
        .map_err(failed)?
        .map(Json)
}

async fn status(State(state): State<Shared>) -> Result<Json<Value>, ApiError> {
    run(&state, CliPath::status).await
}

async fn install(State(state): State<Shared>) -> Result<Json<Value>, ApiError> {
    run(&state, |cli| {
        cli.install()?;
        cli.status()
    })
    .await
}

async fn remove(State(state): State<Shared>) -> Result<Json<Value>, ApiError> {
    run(&state, |cli| {
        cli.remove()?;
        cli.status()
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `%USERPROFILE%` is `C:\Users\me`; nothing else expands.
    fn expand(s: &str) -> String {
        s.replace("%USERPROFILE%", r"C:\Users\me")
    }

    #[test]
    fn the_windows_path_edit_appends_the_folder_once() {
        let folder = r"C:\Users\me\Downloads\fluffmind";
        let current = r"%USERPROFILE%\AppData\Local\Microsoft\WindowsApps;C:\tools";
        let added = with_folder(current, folder, &expand).unwrap();
        // Every entry kept as written (`%VAR%` unexpanded), the folder last.
        assert_eq!(added, format!("{current};{folder}"));
        assert_eq!(
            with_folder(&added, folder, &expand),
            None,
            "never a second entry"
        );
        // Any case, a trailing separator, quotes or a `%VAR%`: the same folder.
        for there in [
            r"c:\users\me\downloads\FLUFFMIND",
            r"C:\Users\me\Downloads\fluffmind\",
            r#""C:\Users\me\Downloads\fluffmind""#,
            r"%USERPROFILE%\Downloads\fluffmind",
        ] {
            let current = format!("C:\\a;{there};C:\\b");
            assert_eq!(with_folder(&current, folder, &expand), None, "{there}");
        }
        assert_eq!(with_folder("", folder, &expand).unwrap(), folder);
        assert_eq!(
            with_folder(r"C:\a;", folder, &expand).unwrap(),
            format!(r"C:\a;{folder}")
        );
        // A folder whose name only starts the same is another entry.
        assert!(with_folder(r"C:\Users\me\Downloads\fluffmind-old", folder, &expand).is_some());
    }

    #[test]
    fn the_windows_path_removal_takes_only_the_folder() {
        let folder = r"C:\Users\me\Downloads\fluffmind";
        let current = r"%USERPROFILE%\bin;%USERPROFILE%\Downloads\fluffmind;C:\tools;c:\users\me\downloads\fluffmind\";
        assert_eq!(
            without_folder(current, folder, &expand).unwrap(),
            r"%USERPROFILE%\bin;C:\tools"
        );
        assert_eq!(without_folder(r"C:\tools", folder, &expand), None);
    }

    #[test]
    fn a_temporary_place_is_refused() {
        let temp = Path::new("/tmp/t");
        for path in [
            "/private/var/folders/x/AppTranslocation/1/d/Fluffmind.app/Contents/MacOS/fluffmind",
            "/Volumes/Fluffmind/Fluffmind.app/Contents/MacOS/fluffmind",
            "/tmp/t/Temp1_fluffmind-win-x64.zip/fluffmind",
        ] {
            assert!(temporary(Path::new(path), temp), "{path}");
        }
        assert!(!temporary(
            Path::new("/Applications/Fluffmind.app/Contents/MacOS/fluffmind"),
            temp
        ));
        // A folder whose name only starts the same.
        assert!(!temporary(Path::new("/Volumes2/fluffmind"), temp));
    }

    #[test]
    fn the_shell_lines_quote_the_folder() {
        let lines = shell_lines(Path::new("/Users/Jo $x/.local/bin"));
        assert_eq!(
            lines,
            json!([
                { "shell": "bash, zsh", "line": "export PATH=\"/Users/Jo \\$x/.local/bin:$PATH\"" },
                { "shell": "fish", "line": "fish_add_path '/Users/Jo $x/.local/bin'" },
            ])
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_link_is_ours_stale_or_taken() {
        let root = tempfile::tempdir().unwrap();
        let binary = root.path().join("app/fluffmind");
        std::fs::create_dir_all(binary.parent().unwrap()).unwrap();
        std::fs::write(&binary, "bin").unwrap();
        let link = root.path().join("link");
        assert_eq!(link_state(&link, &binary), Link::Missing);
        symlink(&binary, &link).unwrap();
        assert_eq!(link_state(&link, &binary), Link::Ours);
        std::fs::remove_file(&link).unwrap();
        // A moved app: a dangling link to a binary named fluffmind.
        symlink(&root.path().join("gone/fluffmind"), &link).unwrap();
        assert_eq!(link_state(&link, &binary), Link::Stale);
        std::fs::remove_file(&link).unwrap();
        symlink(
            &root.path().join("gone/fluffmind-linux-x64.AppImage"),
            &link,
        )
        .unwrap();
        assert_eq!(link_state(&link, &binary), Link::Stale);
        std::fs::remove_file(&link).unwrap();
        // Another fluffmind that is there (Homebrew's, a dev build): someone's.
        let other = root.path().join("opt/homebrew/bin/fluffmind");
        std::fs::create_dir_all(other.parent().unwrap()).unwrap();
        std::fs::write(&other, "brew").unwrap();
        symlink(&other, &link).unwrap();
        assert_eq!(link_state(&link, &binary), Link::Taken);
        std::fs::remove_file(&link).unwrap();
        symlink(&root.path().join("other-tool"), &link).unwrap();
        assert_eq!(link_state(&link, &binary), Link::Taken);
        std::fs::remove_file(&link).unwrap();
        std::fs::write(&link, "a script").unwrap();
        assert_eq!(link_state(&link, &binary), Link::Taken);
        // The running binary is the file itself (the Linux desktop archive in ~/.local).
        assert_eq!(link_state(&binary, &binary), Link::Itself);
    }
}
