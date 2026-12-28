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

fn inside(dir: Option<PathBuf>, exe: &Path) -> Option<PathBuf> {
    dir.filter(|dir| dir.is_absolute() && exe.starts_with(dir))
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
        Some(format!(
            "[Desktop Entry]\nType=Application\nName=FluffMind\nGenericName=Notes\n\
             Comment=Your notes, as plain Markdown files\nExec=\"{exec}\"\nIcon=fluffmind\n\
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
}
