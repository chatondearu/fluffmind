//! In-memory note index of one vault (PLAN-043 R2a, R2b), ported from
//! `apps/web/server/vault/{index,reader,folders}.ts` and the search of
//! `server/mcp/handlers.ts`: notes (id, title, frontmatter, raw links), explicit folders,
//! link resolution, backlinks, the graph, id/title search, and a file watcher.
//!
//! Freshness: the watcher and the core's own writes only mark paths as changed; the next
//! list or read re-parses them (a folder-level change rescans the whole vault).

use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::io::{self, ErrorKind};
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use notify::{EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use serde::Serialize;
use serde_json::Value;
use unicode_normalization::char::is_combining_mark;
use unicode_normalization::UnicodeNormalization;

use crate::parser::{parse_note, WikiLink};
use crate::vault::FOLDER_MARKER;

/// Same list as the Node walker and watcher.
const IGNORED_DIRS: [&str; 5] = [".git", "node_modules", ".obsidian", ".vscode", ".foam"];

/// `GET …/notes` item; the Node summary also has `filePath`, which the core keeps private.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct NoteSummary {
    pub id: String,
    pub title: String,
    pub frontmatter: Value,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ResolvedLink {
    pub target: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub alias: Option<String>,
    /// Note id, or `None` for a dead link.
    #[serde(rename = "resolvedId")]
    pub resolved_id: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct NoteDetail {
    #[serde(flatten)]
    pub summary: NoteSummary,
    /// Raw Markdown body (frontmatter stripped); HTML is rendered by the client.
    pub content: String,
}

#[derive(Debug, Serialize)]
pub struct NoteRead {
    pub note: NoteDetail,
    pub links: Vec<ResolvedLink>,
    /// Notes linking here, sorted by title; one entry per link, as Node lists them.
    pub backlinks: Vec<NoteSummary>,
}

/// `GET /api/graph` node; also a search hit (same `{ id, title }` shape).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct GraphNode {
    pub id: String,
    pub title: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct GraphEdge {
    pub source: String,
    pub target: String,
}

#[derive(Debug, Serialize)]
pub struct Graph {
    pub nodes: Vec<GraphNode>,
    pub edges: Vec<GraphEdge>,
}

struct Entry {
    summary: NoteSummary,
    links: Vec<WikiLink>,
}

#[derive(Default)]
struct State {
    /// `false` = rescan everything on the next access.
    built: bool,
    notes: BTreeMap<String, Entry>,
    folders: BTreeSet<String>,
    /// Note files changed since the last access.
    changed: HashSet<PathBuf>,
}

pub struct Index {
    /// Canonical vault root.
    root: PathBuf,
    /// Normalized (ADR-012); empty = the whole vault.
    content_roots: Vec<String>,
    state: Arc<Mutex<State>>,
    _watcher: Option<RecommendedWatcher>,
}

fn lock(state: &Mutex<State>) -> MutexGuard<'_, State> {
    state.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Vault-relative POSIX path, or `None` when it crosses an ignored directory.
fn relative_posix(root: &Path, path: &Path) -> Option<String> {
    let rel = path.strip_prefix(root).ok()?;
    let mut parts = Vec::new();
    for component in rel.components() {
        let Component::Normal(name) = component else {
            return None;
        };
        let name = name.to_string_lossy();
        if IGNORED_DIRS.contains(&name.as_ref()) {
            return None;
        }
        parts.push(name.into_owned());
    }
    Some(parts.join("/"))
}

pub(crate) fn in_content_roots(rel: &str, roots: &[String]) -> bool {
    roots.is_empty()
        || roots
            .iter()
            .any(|root| rel == root || rel.starts_with(&format!("{root}/")))
}

/// Approximates ICU `localeCompare` (root collation): accents and case are secondary,
/// then whitespace < punctuation < digits < letters.
pub fn collate(a: &str, b: &str) -> Ordering {
    fn key(s: &str) -> Vec<(u8, char)> {
        s.nfd()
            .filter(|c| !is_combining_mark(*c))
            .flat_map(char::to_lowercase)
            .map(|c| {
                let class = if c.is_whitespace() {
                    0
                } else if c.is_numeric() {
                    2
                } else if c.is_alphabetic() {
                    3
                } else {
                    1
                };
                (class, c)
            })
            .collect()
    }
    key(a)
        .cmp(&key(b))
        .then_with(|| a.to_lowercase().cmp(&b.to_lowercase()))
        .then_with(|| a.cmp(b))
}

/// Larger note files are skipped (the API refuses bodies over the same size).
const MAX_NOTE_BYTES: u64 = 16 * 1024 * 1024;

fn read_lossy(path: &Path) -> io::Result<String> {
    use std::io::Read;
    let mut bytes = Vec::new();
    std::fs::File::open(path)?
        .take(MAX_NOTE_BYTES + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_NOTE_BYTES {
        return Err(io::Error::other("note file is larger than 16 MB"));
    }
    // Node's `readFile(…, 'utf-8')` replaces invalid bytes too.
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

impl Index {
    pub fn open(root: PathBuf, content_roots: Vec<String>) -> Self {
        let state = Arc::new(Mutex::new(State::default()));
        let watcher = Self::watch(&root, state.clone())
            .map_err(|e| eprintln!("fluffmind: no file watcher on {}: {e}", root.display()))
            .ok();
        Self {
            root,
            content_roots,
            state,
            _watcher: watcher,
        }
    }

    fn watch(root: &Path, state: Arc<Mutex<State>>) -> notify::Result<RecommendedWatcher> {
        let watch_root = root.to_path_buf();
        let mut watcher =
            notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
                let mut state = lock(&state);
                let event = match event {
                    Ok(event) if !event.need_rescan() => event,
                    _ => {
                        state.built = false;
                        return;
                    }
                };
                if matches!(event.kind, EventKind::Access(_)) {
                    return;
                }
                for path in event.paths {
                    let Some(rel) = relative_posix(&watch_root, &path).filter(|r| !r.is_empty())
                    else {
                        continue;
                    };
                    let name = rel.rsplit('/').next().unwrap_or(&rel);
                    if name == FOLDER_MARKER {
                        state.built = false;
                    } else if name.ends_with(".md") {
                        state.changed.insert(path);
                    } else if (name.starts_with(".fluffmind-") && name.ends_with(".tmp"))
                        || path.is_file()
                    {
                        // The core's temp files and attachments are not notes.
                    } else {
                        // A folder (created, renamed, removed) or something already gone.
                        state.built = false;
                    }
                }
            })?;
        watcher.watch(root, RecursiveMode::Recursive)?;
        Ok(watcher)
    }

    /// The core wrote or removed this note file.
    pub fn note_changed(&self, path: &Path) {
        lock(&self.state).changed.insert(path.to_path_buf());
    }

    /// The core changed folders: rescan.
    pub fn tree_changed(&self) {
        lock(&self.state).built = false;
    }

    fn load(&self, path: &Path, id: &str) -> Option<Entry> {
        let parsed = read_lossy(path)
            .map_err(|e| e.to_string())
            .and_then(|raw| parse_note(&raw));
        match parsed {
            Ok(note) => Some(Entry {
                summary: NoteSummary {
                    id: id.to_string(),
                    title: note.title.unwrap_or_else(|| id.to_string()),
                    frontmatter: note.frontmatter,
                },
                links: note.links,
            }),
            Err(e) => {
                // One bad file must never take down the whole vault (apps/web AGENTS.md).
                eprintln!("fluffmind: skipping \"{id}\": {e}");
                None
            }
        }
    }

    fn walk(&self, dir: &Path, state: &mut State) -> io::Result<()> {
        for entry in std::fs::read_dir(dir)? {
            let entry = entry?;
            let path = entry.path();
            let Some(rel) = relative_posix(&self.root, &path) else {
                continue;
            };
            // Not following symlinks, like Node's `Dirent.isFile()` / `isDirectory()`.
            let kind = entry.file_type()?;
            if kind.is_dir() {
                if path.join(FOLDER_MARKER).exists() {
                    state.folders.insert(rel);
                }
                self.walk(&path, state)?;
            } else if kind.is_file() && rel.ends_with(".md") {
                let id = &rel[..rel.len() - 3];
                if let Some(entry) = self.load(&path, id) {
                    state.notes.insert(id.to_string(), entry);
                }
            }
        }
        Ok(())
    }

    fn rebuild(&self, state: &mut State) -> io::Result<()> {
        state.notes.clear();
        state.folders.clear();
        state.changed.clear();
        let dirs: Vec<PathBuf> = if self.content_roots.is_empty() {
            vec![self.root.clone()]
        } else {
            self.content_roots
                .iter()
                .map(|r| self.root.join(r))
                .collect()
        };
        for dir in dirs {
            match self.walk(&dir, state) {
                Err(e) if e.kind() == ErrorKind::NotFound => {}
                other => other?,
            }
        }
        state.built = true;
        Ok(())
    }

    /// Apply pending changes; called under the state lock before every answer.
    fn refresh(&self, state: &mut State) -> io::Result<()> {
        if !state.built {
            return self.rebuild(state);
        }
        for path in std::mem::take(&mut state.changed) {
            let Some(id) = relative_posix(&self.root, &path)
                .filter(|rel| in_content_roots(rel, &self.content_roots))
                .and_then(|rel| rel.strip_suffix(".md").map(str::to_string))
            else {
                continue;
            };
            match std::fs::symlink_metadata(&path) {
                Ok(meta) if meta.is_dir() => return self.rebuild(state),
                Ok(meta) if meta.is_file() => match self.load(&path, &id) {
                    Some(entry) => {
                        state.notes.insert(id, entry);
                    }
                    None => {
                        state.notes.remove(&id);
                    }
                },
                _ => {
                    state.notes.remove(&id);
                }
            }
        }
        Ok(())
    }

    /// Notes sorted by title and explicit folders, as `GET /api/notes` returns them.
    pub fn list(&self) -> io::Result<(Vec<NoteSummary>, Vec<String>)> {
        let mut state = lock(&self.state);
        self.refresh(&mut state)?;
        let mut notes: Vec<NoteSummary> = state.notes.values().map(|e| e.summary.clone()).collect();
        notes.sort_by(|a, b| collate(&a.title, &b.title));
        let mut folders: Vec<String> = state.folders.iter().cloned().collect();
        folders.sort_by(|a, b| collate(a, b));
        Ok((notes, folders))
    }

    /// One indexed note, re-read from disk like the Node reader; `None` when not indexed.
    pub fn read(&self, id: &str, path: &Path) -> io::Result<Option<NoteRead>> {
        let mut state = lock(&self.state);
        state.changed.insert(path.to_path_buf());
        self.refresh(&mut state)?;
        if !state.notes.contains_key(id) {
            return Ok(None);
        }
        let parsed = parse_note(&read_lossy(path)?).map_err(io::Error::other)?;
        let resolver = Resolver::new(&state.notes);
        let links = parsed
            .links
            .iter()
            .map(|link| ResolvedLink {
                target: link.target.clone(),
                alias: link.alias.clone(),
                resolved_id: resolver.resolve(&link.target).map(str::to_string),
            })
            .collect();
        // shortcut: resolves every link of the vault per read; cache the backlink map if
        // reads on large vaults get slow.
        let mut backlinks: Vec<NoteSummary> = state
            .notes
            .iter()
            .filter(|(source, _)| source.as_str() != id)
            .flat_map(|(_, entry)| {
                entry
                    .links
                    .iter()
                    .filter(|link| resolver.resolve(&link.target) == Some(id))
                    .map(|_| entry.summary.clone())
            })
            .collect();
        backlinks.sort_by(|a, b| collate(&a.title, &b.title));
        Ok(Some(NoteRead {
            note: NoteDetail {
                summary: NoteSummary {
                    id: id.to_string(),
                    title: parsed.title.unwrap_or_else(|| id.to_string()),
                    frontmatter: parsed.frontmatter,
                },
                content: parsed.content,
            },
            links,
            backlinks,
        }))
    }

    /// Every note and every resolved link (self-links and repeats included), as
    /// `getGraph` builds them.
    pub fn graph(&self) -> io::Result<Graph> {
        let mut state = lock(&self.state);
        self.refresh(&mut state)?;
        let resolver = Resolver::new(&state.notes);
        let nodes = state
            .notes
            .values()
            .map(|e| GraphNode {
                id: e.summary.id.clone(),
                title: e.summary.title.clone(),
            })
            .collect();
        let edges = state
            .notes
            .iter()
            .flat_map(|(source, entry)| {
                let resolver = &resolver;
                entry.links.iter().filter_map(move |link| {
                    resolver.resolve(&link.target).map(|target| GraphEdge {
                        source: source.clone(),
                        target: target.to_string(),
                    })
                })
            })
            .collect();
        Ok(Graph { nodes, edges })
    }

    /// Case-insensitive substring match on id and title, sorted by title, at most
    /// `limit` (clamped to 1–100) results: the MCP `search_notes` rules.
    pub fn search(&self, query: &str, limit: i64) -> io::Result<Vec<GraphNode>> {
        let needle = query.trim().to_lowercase();
        if needle.is_empty() {
            return Ok(Vec::new());
        }
        let mut state = lock(&self.state);
        self.refresh(&mut state)?;
        let mut hits: Vec<GraphNode> = state
            .notes
            .values()
            .map(|e| &e.summary)
            .filter(|n| {
                n.id.to_lowercase().contains(&needle) || n.title.to_lowercase().contains(&needle)
            })
            .map(|n| GraphNode {
                id: n.id.clone(),
                title: n.title.clone(),
            })
            .collect();
        hits.sort_by(|a, b| collate(&a.title, &b.title));
        hits.truncate(limit.clamp(1, 100) as usize);
        Ok(hits)
    }
}

/// Exact id first, else the one note with that basename (Foam/Obsidian short links).
struct Resolver<'a> {
    notes: &'a BTreeMap<String, Entry>,
    by_basename: HashMap<&'a str, Vec<&'a str>>,
}

impl<'a> Resolver<'a> {
    fn new(notes: &'a BTreeMap<String, Entry>) -> Self {
        let mut by_basename: HashMap<&str, Vec<&str>> = HashMap::new();
        for id in notes.keys() {
            let basename = id.rsplit('/').next().unwrap_or(id);
            by_basename.entry(basename).or_default().push(id);
        }
        Self { notes, by_basename }
    }

    fn resolve(&self, target: &str) -> Option<&'a str> {
        if let Some((id, _)) = self.notes.get_key_value(target) {
            return Some(id);
        }
        let basename = target.rsplit('/').next().unwrap_or(target);
        match self.by_basename.get(basename).map(Vec::as_slice) {
            Some([id]) => Some(id),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn collation_folds_case_and_accents() {
        let mut titles = vec![
            "b",
            "Cafeteria",
            "_draft",
            "Café notes",
            "10",
            "2",
            "a",
            "Zèbre",
            "élan",
        ];
        titles.sort_by(|a, b| collate(a, b));
        assert_eq!(
            titles,
            [
                "_draft",
                "10",
                "2",
                "a",
                "b",
                "Café notes",
                "Cafeteria",
                "élan",
                "Zèbre"
            ]
        );
    }

    #[test]
    fn oversized_note_files_are_not_read() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("big.md");
        std::fs::write(&path, vec![b'x'; MAX_NOTE_BYTES as usize + 1]).unwrap();
        assert!(read_lossy(&path).is_err());
        std::fs::write(&path, vec![b'x'; MAX_NOTE_BYTES as usize]).unwrap();
        assert_eq!(read_lossy(&path).unwrap().len(), MAX_NOTE_BYTES as usize);
    }

    #[test]
    fn content_roots_match_whole_segments() {
        let roots = vec!["notes".to_string()];
        assert!(in_content_roots("notes", &roots));
        assert!(in_content_roots("notes/a.md", &roots));
        assert!(!in_content_roots("notes-old/a.md", &roots));
        assert!(in_content_roots("anything", &[]));
    }

    #[test]
    fn ignored_dirs_and_outside_paths_have_no_relative_path() {
        let root = Path::new("/v");
        assert_eq!(
            relative_posix(root, Path::new("/v/a/b.md")).as_deref(),
            Some("a/b.md")
        );
        assert_eq!(relative_posix(root, Path::new("/v/a/.git/x.md")), None);
        assert_eq!(relative_posix(root, Path::new("/elsewhere/x.md")), None);
    }
}
