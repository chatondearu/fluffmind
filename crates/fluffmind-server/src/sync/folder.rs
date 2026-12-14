//! The `folder` test backend (PRD-050 § Backend abstraction): a target over a local folder, so
//! the engine runs without a network. Registered only by `server::Config::test_module` (tests),
//! never in `sync::BACKENDS` nor `modules::BUILTIN`.
//!
//! Its tag is a hash of the file's bytes. Dot files at the folder's root steer it in tests:
//! `.password` (the `password` the target must give, else 401), `.forbidden` (403), `.fail-list`
//! (the listing fails half-way), `.no-rename` (`rename` is unsupported), `.extra-list` (more
//! listing lines, `path` each: paths a real server could send), `.race` (another device creates
//! each listed path just before our create-only upload), `.fold-case` (names compare
//! case-insensitively, as on macOS or IIS WebDAV), and every build appends `<url>\t<password>` to
//! `.builds` (what the backend was given).

use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use super::{
    BackendError, BackendResult, BackendSpec, BoxFuture, Caps, Put, RemoteEntry, Settings,
    SyncBackend, Tag,
};
use crate::modules::{Field, FieldType, ModuleSpec, Scope};

pub static MODULE: ModuleSpec = ModuleSpec {
    id: "folder",
    scope: Scope::Vault,
    network: false,
    schema: &[
        Field {
            name: "folder",
            kind: FieldType::String,
            required: true,
            default: None,
            options: &[],
            label: "modules.folder.folder",
            help: None,
            location: true,
        },
        Field {
            name: "url",
            kind: FieldType::Url,
            required: false,
            default: None,
            options: &[],
            label: "modules.folder.url",
            help: None,
            location: true,
        },
        Field {
            name: "password",
            kind: FieldType::Secret,
            required: false,
            default: None,
            options: &[],
            label: "modules.folder.password",
            help: None,
            location: false,
        },
    ],
    i18n_prefix: "modules.folder",
};

pub static BACKEND: BackendSpec = BackendSpec {
    module: &MODULE,
    build,
};

struct Folder {
    root: PathBuf,
    password: Option<String>,
}

fn build(settings: &Settings) -> Result<Box<dyn SyncBackend>, String> {
    let root = PathBuf::from(settings.value("folder").unwrap_or_default());
    if !root.is_absolute() {
        return Err("folder must be an absolute path".into());
    }
    let password = settings.secret("password").map(str::to_string);
    if let Ok(mut log) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(root.join(".builds"))
    {
        let _ = writeln!(
            log,
            "{}\t{}",
            settings.value("url").unwrap_or_default(),
            password.as_deref().unwrap_or_default()
        );
    }
    Ok(Box::new(Folder { root, password }))
}

fn other(e: impl std::fmt::Display) -> BackendError {
    BackendError::Other(e.to_string())
}

fn tag_of(bytes: &[u8]) -> Tag {
    Tag(super::hash(bytes)[..16].to_string())
}

impl Folder {
    fn signed_in(&self) -> BackendResult<()> {
        if self.root.join(".forbidden").exists() {
            return Err(BackendError::Forbidden("403 Forbidden".into()));
        }
        match std::fs::read_to_string(self.root.join(".password")) {
            Ok(want) if Some(want.trim()) != self.password.as_deref() => {
                Err(BackendError::SignedOut("401 Unauthorized".into()))
            }
            _ => Ok(()),
        }
    }

    fn path(&self, rel: &str) -> PathBuf {
        self.root.join(rel)
    }

    fn current(&self, rel: &str) -> BackendResult<Option<Tag>> {
        match std::fs::read(self.path(rel)) {
            Ok(bytes) => Ok(Some(tag_of(&bytes))),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(other(e)),
        }
    }

    fn check(&self, rel: &str, if_match: Option<&Tag>) -> BackendResult<()> {
        match if_match {
            Some(want) if self.current(rel)?.as_ref() != Some(want) => {
                Err(BackendError::Precondition)
            }
            _ => Ok(()),
        }
    }

    /// `.race`: another device creates each listed path just before our create-only upload.
    fn race(&self, rel: &str) {
        let listed = std::fs::read_to_string(self.root.join(".race")).unwrap_or_default();
        if listed.lines().any(|l| l == rel) {
            let _ = std::fs::write(self.path(rel), "from another device\n");
        }
    }

    /// `.fold-case`: the folder acts case-insensitive (a file named as `target` in another case
    /// is the same file).
    fn case_twin(&self, target: &Path) -> bool {
        if !self.root.join(".fold-case").exists() {
            return false;
        }
        let (Some(dir), Some(name)) = (target.parent(), target.file_name()) else {
            return false;
        };
        let name = name.to_string_lossy().to_lowercase();
        std::fs::read_dir(dir)
            .into_iter()
            .flatten()
            .flatten()
            .any(|e| e.file_name().to_string_lossy().to_lowercase() == name)
    }

    fn walk(&self) -> BackendResult<Vec<RemoteEntry>> {
        let fail = self.root.join(".fail-list").exists();
        let (mut entries, mut stack) = (Vec::new(), vec![self.root.clone()]);
        while let Some(dir) = stack.pop() {
            if fail && !entries.is_empty() {
                return Err(other("listing cut short"));
            }
            for entry in std::fs::read_dir(&dir).map_err(other)? {
                let entry = entry.map_err(other)?;
                let kind = entry.file_type().map_err(other)?;
                let rel = relative(&self.root, &entry.path());
                // The steering files at the root are not the target's files.
                let steering = dir == self.root && rel.starts_with('.');
                if kind.is_dir() && !steering {
                    stack.push(entry.path());
                } else if kind.is_file() && !steering {
                    let bytes = std::fs::read(entry.path()).map_err(other)?;
                    entries.push(RemoteEntry {
                        path: rel,
                        size: bytes.len() as u64,
                        tag: tag_of(&bytes),
                    });
                }
            }
        }
        if let Ok(extra) = std::fs::read_to_string(self.root.join(".extra-list")) {
            for path in extra.lines().filter(|l| !l.is_empty()) {
                entries.push(RemoteEntry {
                    path: path.to_string(),
                    size: 1,
                    tag: Tag("extra".into()),
                });
            }
        }
        Ok(entries)
    }
}

fn relative(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join("/")
}

impl SyncBackend for Folder {
    fn caps(&self) -> Caps {
        Caps { rename: true }
    }

    fn list(&self) -> BoxFuture<'_, Vec<RemoteEntry>> {
        Box::pin(async move {
            self.signed_in()?;
            self.walk()
        })
    }

    fn get<'a>(&'a self, path: &'a str, cap: u64) -> BoxFuture<'a, Vec<u8>> {
        Box::pin(async move {
            self.signed_in()?;
            match std::fs::read(self.path(path)) {
                Ok(bytes) if bytes.len() as u64 > cap => Err(BackendError::TooLarge),
                Ok(bytes) => Ok(bytes),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Err(BackendError::NotFound),
                Err(e) => Err(other(e)),
            }
        })
    }

    fn put<'a>(&'a self, path: &'a str, body: Vec<u8>, put: Put<'a>) -> BoxFuture<'a, Tag> {
        Box::pin(async move {
            self.signed_in()?;
            let target = self.path(path);
            if let Some(parent) = target.parent() {
                std::fs::create_dir_all(parent).map_err(other)?;
            }
            match put {
                Put::Over(tag) => {
                    self.check(path, Some(tag))?;
                    std::fs::write(&target, &body).map_err(other)?;
                }
                Put::Create => {
                    self.race(path);
                    if self.case_twin(&target) {
                        return Err(BackendError::Precondition);
                    }
                    let mut file = match std::fs::OpenOptions::new()
                        .write(true)
                        .create_new(true)
                        .open(&target)
                    {
                        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                            return Err(BackendError::Precondition)
                        }
                        file => file.map_err(other)?,
                    };
                    file.write_all(&body).map_err(other)?;
                }
            }
            Ok(tag_of(&body))
        })
    }

    fn delete<'a>(&'a self, path: &'a str, if_match: Option<&'a Tag>) -> BoxFuture<'a, ()> {
        Box::pin(async move {
            self.signed_in()?;
            self.check(path, if_match)?;
            match std::fs::remove_file(self.path(path)) {
                Ok(()) => Ok(()),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Err(BackendError::NotFound),
                Err(e) => Err(other(e)),
            }
        })
    }

    fn rename<'a>(&'a self, from: &'a str, to: &'a str) -> BoxFuture<'a, Tag> {
        Box::pin(async move {
            self.signed_in()?;
            if self.root.join(".no-rename").exists() {
                return Err(BackendError::Unsupported);
            }
            let target = self.path(to);
            if let Some(parent) = target.parent() {
                std::fs::create_dir_all(parent).map_err(other)?;
            }
            match crate::fsio::rename_noreplace(&self.path(from), &target, &AtomicBool::new(false))
            {
                Ok(()) => {}
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                    return Err(BackendError::Exists)
                }
                Err(e) => return Err(other(e)),
            }
            self.current(to)?.ok_or(BackendError::NotFound)
        })
    }

    fn probe(&self) -> BoxFuture<'_, ()> {
        Box::pin(async move {
            if !self.root.is_dir() {
                return Err(other(format!("{} is not a folder", self.root.display())));
            }
            self.signed_in()
        })
    }
}
