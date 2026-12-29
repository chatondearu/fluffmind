//! The Linux AppImage (ADR-027 § 5): where it runs from, and its menu entry. An AppImage is one
//! file the user keeps wherever they like, so the app offers to add itself to the menu: a
//! `.desktop` entry and an icon under the user's data folder, written only on a yes. A no is
//! remembered in the data dir and never asked again. The other builds have no such offer.

use std::path::{Path, PathBuf};

use axum::extract::State;
use axum::middleware;
use axum::routing::get;
use axum::{Json, Router};
use serde_json::{json, Value};

use crate::server::{ApiError, Shared};

/// The window's GApplication id (`window.rs`): the desktop matches it to `<id>.desktop`.
const APP_ID: &str = "io.github.chatondearu.fluffmind";
/// Marks the entries this code writes: it never replaces one without it (the desktop archive
/// installs a file of the same name).
const MARK: &str = "X-FluffMind-AppImage=true";

/// The AppImage's folder (mounted, or unpacked) this binary runs from, if any. `AppRun` and the
/// runtime set `APPDIR`, but children inherit it (a terminal opened from another AppImage), so
/// the running binary must be inside it.
pub fn folder() -> Option<PathBuf> {
    inside(
        std::env::var_os("APPDIR").map(PathBuf::from),
        &std::env::current_exe().ok()?,
    )
}

/// Compared canonical: `current_exe` is, `APPDIR` is not under a symlinked `TMPDIR`.
fn inside(dir: Option<PathBuf>, exe: &Path) -> Option<PathBuf> {
    let dir = dir.filter(|dir| dir.is_absolute())?;
    let dir = dir.canonicalize().unwrap_or(dir);
    exe.starts_with(&dir).then_some(dir)
}

/// Where the distributions keep the system's CA certificates: Debian and Arch, Fedora (the
/// second path where the first, its compatibility link, is gone), openSUSE.
const CA_BUNDLES: [&str; 4] = [
    "/etc/ssl/certs/ca-certificates.crt",
    "/etc/pki/tls/certs/ca-bundle.crt",
    "/etc/pki/ca-trust/extracted/pem/tls-ca-bundle.pem",
    "/etc/ssl/ca-bundle.pem",
];

/// The working folder of the window's processes. The bundled libraries look there for WebKit's
/// helpers and GIO's TLS module (`lib/…`) and for the CA certificates (`ca.pem`), by paths
/// written into them (`scripts/linux-packages.mjs`): links to the mounted AppImage and to this
/// system's bundle, in the user's runtime folder (else, or when it cannot be written, the data
/// dir), one folder per mount. Folders left by mounts that are gone are removed on the way.
pub fn work_dir(appdir: &Path, data_dir: &Path) -> std::io::Result<PathBuf> {
    let ca = CA_BUNDLES.iter().map(Path::new).find(|ca| ca.exists());
    let bases: Vec<PathBuf> = dirs::runtime_dir()
        .into_iter()
        .chain([data_dir.to_path_buf()])
        .collect();
    work_dir_in(&bases, appdir, ca)
}

fn work_dir_in(bases: &[PathBuf], appdir: &Path, ca: Option<&Path>) -> std::io::Result<PathBuf> {
    bases.iter().for_each(|base| sweep(base));
    let name = format!(
        "fluffmind-{}",
        appdir.file_name().unwrap_or_default().to_string_lossy()
    );
    let mut failed = std::io::Error::from(std::io::ErrorKind::NotFound);
    for base in bases {
        let dir = base.join(&name);
        match hold(&dir).and_then(|()| link_into(&dir, &appdir.join("usr/lib"), ca)) {
            Ok(()) => return Ok(dir),
            Err(e) => failed = e,
        }
    }
    Err(failed)
}

/// The file in a work folder each instance holds a shared lock on for as long as it runs: a
/// mount made in another namespace looks gone from here, its lock does not.
const LOCK: &str = "lock";

fn hold(dir: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    let lock = std::fs::File::create(dir.join(LOCK))?;
    // A file system without locks: no lock, and nothing there is ever swept.
    if lock.lock_shared().is_ok() {
        std::mem::forget(lock);
    }
    Ok(())
}

/// Removes the work folders nobody holds whose `lib` link leads nowhere or is missing: their
/// AppImage is gone. Without a lock file (2.0.0-rc.2), only a dead link tells.
fn sweep(base: &Path) {
    let Ok(entries) = std::fs::read_dir(base) else {
        return;
    };
    for entry in entries.flatten() {
        let dir = entry.path();
        let lib = dir.join("lib");
        let ours = entry
            .file_name()
            .to_string_lossy()
            .starts_with("fluffmind-")
            && entry.file_type().is_ok_and(|t| t.is_dir());
        if !ours || !matches!(lib.try_exists(), Ok(false)) {
            continue;
        }
        // Held until the folder is gone.
        let _held = match std::fs::File::open(dir.join(LOCK)) {
            Ok(lock) if lock.try_lock().is_ok() => Some(lock),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound && is_link(&lib) => None,
            _ => continue,
        };
        // Only what we make: a folder holding anything else stays.
        for link in [lib, dir.join("ca.pem")] {
            if is_link(&link) {
                let _ = std::fs::remove_file(link);
            }
        }
        let _ = std::fs::remove_file(dir.join(LOCK));
        let _ = std::fs::remove_dir(dir);
    }
}

fn is_link(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_symlink())
}

fn link_into(dir: &Path, lib: &Path, ca: Option<&Path>) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    for (name, target) in [("lib", Some(lib)), ("ca.pem", ca)] {
        let link = dir.join(name);
        match std::fs::remove_file(&link) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e),
            _ => {}
        }
        if let Some(target) = target {
            #[cfg(unix)]
            std::os::unix::fs::symlink(target, link)?;
            #[cfg(not(unix))]
            let _ = (target, link);
        }
    }
    Ok(())
}

/// The `.AppImage` file this process runs from (the runtime's `APPIMAGE`); none when unpacked.
pub fn file() -> Option<PathBuf> {
    folder()?;
    std::env::var_os("APPIMAGE")
        .map(PathBuf::from)
        .filter(|file| file.is_absolute())
}

#[derive(Clone, Debug)]
pub struct MenuEntry {
    /// The `.AppImage` file the entry starts.
    pub appimage: PathBuf,
    /// The icon to copy (inside the mounted AppImage).
    pub icon: PathBuf,
    /// The user's data folder (`~/.local/share`).
    pub data_home: PathBuf,
    /// Written on a no.
    pub declined: PathBuf,
}

impl MenuEntry {
    /// This run's: `None` unless it is an AppImage.
    pub fn here(data_dir: &Path) -> Option<Self> {
        let appdir = folder()?;
        Some(Self {
            appimage: file()?,
            icon: appdir.join("usr/share/icons/hicolor/512x512/apps/fluffmind.png"),
            data_home: dirs::data_dir()?,
            declined: data_dir.join("menu-entry-declined"),
        })
    }

    fn entry(&self) -> PathBuf {
        self.data_home
            .join("applications")
            .join(format!("{APP_ID}.desktop"))
    }

    /// `None` when the path cannot be written in a desktop entry.
    fn text(&self) -> Option<String> {
        let path = self
            .appimage
            .to_str()
            .filter(|p| !p.contains(['\n', '\r']))?;
        // Desktop Entry spec: inside a quoted argument `"`, `` ` ``, `$` and `\` take a
        // backslash, itself doubled by the string-value escape; `%` is `%%`.
        let mut exec = String::new();
        for c in path.chars() {
            match c {
                '"' | '`' | '$' => exec.extend(['\\', '\\', c]),
                '\\' => exec.push_str(r"\\\\"),
                '%' => exec.push_str("%%"),
                c => exec.push(c),
            }
        }
        // TryExec is a plain string: once the file is gone, the menu ignores the entry.
        let try_exec = path.replace('\\', r"\\");
        Some(format!(
            "[Desktop Entry]\nType=Application\nName=FluffMind\nGenericName=Notes\n\
             Comment=Your notes, as plain Markdown files\nExec=\"{exec}\"\nTryExec={try_exec}\n\
             Icon=fluffmind\n\
             StartupWMClass=fluffmind\nTerminal=false\nCategories=Office;Utility;\n{MARK}\n"
        ))
    }

    /// Ask when there is no entry and no earlier no, or when our entry starts another file
    /// (the AppImage was moved or replaced by a newer download). Someone else's entry: never.
    pub fn offer(&self) -> bool {
        let Some(wanted) = self.text() else {
            return false;
        };
        match std::fs::read_to_string(self.entry()) {
            Ok(there) => {
                there.lines().any(|l| l == MARK) && there != wanted && !self.declined.exists()
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => !self.declined.exists(),
            Err(_) => false,
        }
    }

    pub fn add(&self) -> std::io::Result<()> {
        if !self.offer() {
            return Ok(());
        }
        let Some(text) = self.text() else {
            return Ok(());
        };
        let icon = self
            .data_home
            .join("icons/hicolor/512x512/apps/fluffmind.png");
        for (path, data) in [
            (icon, std::fs::read(&self.icon)?),
            (self.entry(), text.into_bytes()),
        ] {
            if let Some(folder) = path.parent() {
                std::fs::create_dir_all(folder)?;
            }
            std::fs::write(path, data)?;
        }
        Ok(())
    }

    pub fn decline(&self) -> std::io::Result<()> {
        std::fs::write(&self.declined, "")
    }
}

/// `GET|POST|DELETE /api/system/menu-entry` → `{ offer }`: ask, yes, no. Only where
/// `AppState::menu_entry` holds (else an unknown route), from the app's own page on this
/// machine, like `/api/system/cli-path`.
pub(crate) fn routes() -> Router<Shared> {
    Router::new()
        .route(
            "/api/system/menu-entry",
            get(status).post(add).delete(decline),
        )
        .route_layer(middleware::from_fn(crate::cli_path::same_origin))
        .route_layer(middleware::from_fn(crate::remote::local_only))
}

fn run(
    state: &Shared,
    work: fn(&MenuEntry) -> std::io::Result<()>,
) -> Result<Json<Value>, ApiError> {
    let menu = state
        .menu_entry()
        .ok_or_else(|| ApiError::not_found("Not found"))?;
    work(menu).map_err(|e| {
        ApiError::new(
            axum::http::StatusCode::INTERNAL_SERVER_ERROR,
            &e.to_string(),
        )
    })?;
    Ok(Json(json!({ "offer": menu.offer() })))
}

async fn status(State(state): State<Shared>) -> Result<Json<Value>, ApiError> {
    run(&state, |_| Ok(()))
}

async fn add(State(state): State<Shared>) -> Result<Json<Value>, ApiError> {
    run(&state, MenuEntry::add)
}

async fn decline(State(state): State<Shared>) -> Result<Json<Value>, ApiError> {
    run(&state, MenuEntry::decline)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_menu_entry_is_offered_once_and_written_only_on_a_yes() {
        let root = tempfile::tempdir().unwrap();
        let icon = root.path().join("icon.png");
        std::fs::write(&icon, "png").unwrap();
        let mut menu = MenuEntry {
            appimage: "/home/ada/Apps/Fluff Mind $1 100%.AppImage".into(),
            icon,
            data_home: root.path().join("share"),
            declined: root.path().join("declined"),
        };
        assert!(menu.offer());
        assert!(!menu.data_home.exists(), "asking writes nothing");

        menu.decline().unwrap();
        assert!(!menu.offer(), "no prompt again after a no");
        menu.add().unwrap();
        assert!(!menu.data_home.exists(), "nothing written after a no");

        std::fs::remove_file(&menu.declined).unwrap();
        menu.add().unwrap();
        let text = std::fs::read_to_string(menu.entry()).unwrap();
        assert!(text.contains("\nExec=\"/home/ada/Apps/Fluff Mind \\\\$1 100%%.AppImage\"\n"));
        assert!(text.contains("\nTryExec=/home/ada/Apps/Fluff Mind $1 100%.AppImage\n"));
        assert!(menu
            .data_home
            .join("icons/hicolor/512x512/apps/fluffmind.png")
            .exists());
        assert!(!menu.offer(), "already in the menu");

        menu.appimage = "/home/ada/Apps/FluffMind-2.AppImage".into();
        assert!(menu.offer(), "a moved or newer AppImage asks again");

        // The desktop archive's entry, of the same name: never touched.
        std::fs::write(menu.entry(), "[Desktop Entry]\nExec=fluffmind\n").unwrap();
        assert!(!menu.offer());
        menu.add().unwrap();
        assert!(std::fs::read_to_string(menu.entry())
            .unwrap()
            .contains("Exec=fluffmind\n"));
    }

    #[test]
    fn an_appimage_is_one_whose_folder_holds_the_binary() {
        let dir = || Some("/tmp/.mount_x".into());
        assert!(inside(dir(), Path::new("/tmp/.mount_x/usr/bin/fluffmind")).is_some());
        // Inherited from another AppImage's terminal.
        assert!(inside(dir(), Path::new("/usr/bin/fluffmind")).is_none());
    }

    #[cfg(unix)]
    #[test]
    fn a_symlinked_appdir_counts_and_the_work_dir_links_into_it() {
        let root = tempfile::tempdir().unwrap();
        let base = root.path().canonicalize().unwrap();
        std::fs::create_dir_all(base.join("real/usr/lib")).unwrap();
        std::os::unix::fs::symlink(base.join("real"), base.join("tmp")).unwrap();
        assert_eq!(
            inside(Some(base.join("tmp")), &base.join("real/usr/bin/fluffmind")),
            Some(base.join("real"))
        );

        let dir = base.join("work");
        let ca = base.join("ca.crt");
        std::fs::write(&ca, "certs").unwrap();
        for _ in 0..2 {
            link_into(&dir, &base.join("real/usr/lib"), Some(&ca)).unwrap();
        }
        assert!(dir.join("lib").is_dir());
        assert_eq!(
            std::fs::read_to_string(dir.join("ca.pem")).unwrap(),
            "certs"
        );
    }

    #[cfg(unix)]
    #[test]
    fn the_work_dir_falls_back_and_only_dead_mounts_are_swept() {
        let root = tempfile::tempdir().unwrap();
        let base = root.path();
        let appdir = base.join(".mount_now");
        std::fs::create_dir_all(appdir.join("usr/lib")).unwrap();
        // A runtime folder that cannot hold anything, then the data dir.
        let runtime = base.join("runtime");
        std::fs::write(&runtime, "not a folder").unwrap();
        let data = base.join("data");

        let dead = data.join("fluffmind-.mount_gone");
        link_into(&dead, &base.join("gone/usr/lib"), None).unwrap();
        let running = data.join("fluffmind-.mount_other");
        link_into(&running, &appdir.join("usr/lib"), None).unwrap();
        let making = data.join("fluffmind-.mount_new");
        std::fs::create_dir_all(&making).unwrap();
        // Another namespace's: its mount is not seen here, its lock is.
        let elsewhere = data.join("fluffmind-.mount_elsewhere");
        link_into(&elsewhere, &base.join("unseen/usr/lib"), None).unwrap();
        let held = std::fs::File::create(elsewhere.join(LOCK)).unwrap();
        held.lock_shared().unwrap();
        // Stopped between the lock and the links.
        let partial = data.join("fluffmind-.mount_partial");
        std::fs::create_dir_all(&partial).unwrap();
        std::fs::write(partial.join(LOCK), "").unwrap();
        // Not our file: it stays, and so does its folder.
        let foreign = data.join("fluffmind-.mount_foreign");
        link_into(&foreign, &base.join("gone/usr/lib"), None).unwrap();
        std::fs::write(foreign.join("ca.pem"), "mine").unwrap();

        let dir = work_dir_in(&[runtime.clone(), data.clone()], &appdir, None).unwrap();
        assert_eq!(dir, data.join("fluffmind-.mount_now"));
        assert!(!dead.exists() && !partial.exists());
        assert!(running.exists() && making.exists());
        assert!(is_link(&elsewhere.join("lib")));
        assert!(foreign.join("ca.pem").exists());
        assert!(work_dir_in(&[runtime], &appdir, None).is_err());
    }

    #[test]
    fn the_tls_smoke_looks_for_the_same_ca_bundles() {
        let smoke = include_str!("../../../scripts/linux-tls-smoke.py");
        for path in CA_BUNDLES {
            assert!(smoke.contains(&format!("\"{path}\"")), "{path}");
        }
    }
}
