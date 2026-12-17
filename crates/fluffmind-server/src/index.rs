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

use crate::attachments::{is_attachment, type_of_name};
use crate::pages::is_page;
use crate::parser::{frontmatter_text, parse_note, title_or_file_name, WikiLink};
use crate::relink::Files;
use crate::vault::{content_hash, FOLDER_MARKER};

/// Same list as the Node walker and watcher.
pub(crate) const IGNORED_DIRS: [&str; 5] =
    [".git", "node_modules", ".obsidian", ".vscode", ".foam"];

/// `GET …/notes` item; the Node summary also has `filePath`, which the core keeps private.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct NoteSummary {
    pub id: String,
    pub title: String,
    pub frontmatter: Value,
}

/// Notes with their body tags, sorted by title, and explicit folders (`Index::list_tagged`).
pub type TaggedList = (Vec<(NoteSummary, Vec<String>)>, Vec<String>);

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
    /// sha256 of the file read: the UI's first save names it (`expectedContentHash`). Only
    /// the UI route answers it (`api.rs`); the core's read keeps Node's shape.
    #[serde(skip)]
    pub content_hash: String,
    /// The frontmatter as written (`parser::frontmatter_text`), UI route only like the hash.
    #[serde(skip)]
    pub frontmatter_text: String,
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

/// `GET /api/search` hit (PRD-044 UI-4): `snippet` is set when only the body matched.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SearchHit {
    pub id: String,
    pub title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub snippet: Option<String>,
}

struct Entry {
    summary: NoteSummary,
    links: Vec<WikiLink>,
    /// Body `#tags` (`ParsedNote::tags`): the UI list only, never the core's.
    tags: Vec<String>,
    // shortcut: the body is kept twice (as written, and lowercased for the palette search);
    // move to an on-disk full-text index if large vaults use too much memory.
    body: String,
    body_lower: String,
}

#[derive(Default)]
struct State {
    /// `false` = rescan everything on the next access.
    built: bool,
    notes: BTreeMap<String, Entry>,
    /// Note files that did not load (a refused frontmatter, unreadable): a move lists those
    /// holding a link it would rewrite as skipped (ADR-028 § 4).
    failed: BTreeSet<String>,
    folders: BTreeSet<String>,
    /// Allowed-type files (ADR-026 § 3) by vault path, with their size.
    attachments: BTreeMap<String, u64>,
    /// HTML pages (ADR-033) by vault path, with their size. Neither notes nor attachments.
    pages: BTreeMap<String, u64>,
    /// Note, attachment and page files changed since the last access.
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

/// The folder holding `path` resolves to itself: no symlinked folder on the way (`path`
/// starts at the canonical vault root).
pub(crate) fn real_parent(path: &Path) -> bool {
    path.parent()
        .is_some_and(|parent| parent.canonicalize().is_ok_and(|real| real == parent))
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
pub(crate) const MAX_NOTE_BYTES: u64 = 16 * 1024 * 1024;

pub(crate) fn read_lossy(path: &Path) -> io::Result<String> {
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
                    } else if name.ends_with(".md") || type_of_name(name).is_some() || is_page(name)
                    {
                        state.changed.insert(path);
                    } else if (name.starts_with(".fluffmind-") && name.ends_with(".tmp"))
                        || path.is_file()
                    {
                        // The core's temp files and other files are not indexed.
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
                    title: title_or_file_name(note.title, id),
                    frontmatter: note.frontmatter,
                },
                links: note.links,
                tags: note.tags,
                body_lower: note.content.to_lowercase(),
                body: note.content,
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
                match self.load(&path, id) {
                    Some(entry) => {
                        state.notes.insert(id.to_string(), entry);
                    }
                    None => {
                        state.failed.insert(id.to_string());
                    }
                }
            } else if kind.is_file() && is_attachment(&rel) {
                // Gone since `read_dir` listed it: skip it, as a note that fails to load.
                if let Ok(meta) = entry.metadata() {
                    state.attachments.insert(rel, meta.len());
                }
            } else if kind.is_file() && is_page(&rel) {
                if let Ok(meta) = entry.metadata() {
                    state.pages.insert(rel, meta.len());
                }
            }
        }
        Ok(())
    }

    fn rebuild(&self, state: &mut State) -> io::Result<()> {
        state.notes.clear();
        state.failed.clear();
        state.folders.clear();
        state.attachments.clear();
        state.pages.clear();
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
            let Some(rel) = relative_posix(&self.root, &path)
                .filter(|rel| in_content_roots(rel, &self.content_roots))
            else {
                continue;
            };
            let Some(id) = rel.strip_suffix(".md").map(str::to_string) else {
                let files = if is_attachment(&rel) {
                    Some(&mut state.attachments)
                } else if is_page(&rel) {
                    Some(&mut state.pages)
                } else {
                    None
                };
                if let Some(files) = files {
                    match std::fs::symlink_metadata(&path) {
                        Ok(meta) if meta.is_dir() => return self.rebuild(state),
                        // The walk never enters a symlinked folder: neither does a change.
                        Ok(meta) if meta.is_file() && real_parent(&path) => {
                            files.insert(rel, meta.len());
                        }
                        _ => {
                            files.remove(&rel);
                        }
                    }
                }
                continue;
            };
            state.failed.remove(&id);
            match std::fs::symlink_metadata(&path) {
                Ok(meta) if meta.is_dir() => return self.rebuild(state),
                Ok(meta) if meta.is_file() => match self.load(&path, &id) {
                    Some(entry) => {
                        state.notes.insert(id, entry);
                    }
                    None => {
                        state.notes.remove(&id);
                        state.failed.insert(id);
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
        let (notes, folders) = self.list_tagged()?;
        Ok((notes.into_iter().map(|(n, _)| n).collect(), folders))
    }

    /// `list` with each note's body tags (the UI's `GET /api/notes`, PRD-044 decision 9).
    pub fn list_tagged(&self) -> io::Result<TaggedList> {
        let mut state = lock(&self.state);
        self.refresh(&mut state)?;
        let mut notes: Vec<(NoteSummary, Vec<String>)> = state
            .notes
            .values()
            .map(|e| (e.summary.clone(), e.tags.clone()))
            .collect();
        notes.sort_by(|a, b| collate(&a.0.title, &b.0.title));
        let mut folders: Vec<String> = state.folders.iter().cloned().collect();
        folders.sort_by(|a, b| collate(a, b));
        Ok((notes, folders))
    }

    /// Every attachment `(path, size)`, sorted by path.
    pub fn attachments(&self) -> io::Result<Vec<(String, u64)>> {
        let mut state = lock(&self.state);
        self.refresh(&mut state)?;
        Ok(state
            .attachments
            .iter()
            .map(|(path, size)| (path.clone(), *size))
            .collect())
    }

    /// Every HTML page `(path, size)`, sorted by path.
    pub fn pages(&self) -> io::Result<Vec<(String, u64)>> {
        let mut state = lock(&self.state);
        self.refresh(&mut state)?;
        Ok(state
            .pages
            .iter()
            .map(|(path, size)| (path.clone(), *size))
            .collect())
    }

    /// Whether `rel` is an indexed HTML page (kept by the watcher, as attachments are).
    pub fn has_page(&self, rel: &str) -> io::Result<bool> {
        let mut state = lock(&self.state);
        self.refresh(&mut state)?;
        Ok(state.pages.contains_key(rel))
    }

    /// What a move's link rewrite reads (ADR-028 § 5): the notes `(id, title)` in list order and
    /// the attachment paths, and the note files that did not load.
    pub fn relink_inputs(&self) -> io::Result<(Files, Vec<String>)> {
        let (notes, _) = self.list()?;
        let state = lock(&self.state);
        let files = Files {
            notes: notes.into_iter().map(|n| (n.id, n.title)).collect(),
            attachments: state.attachments.keys().cloned().collect(),
        };
        Ok((files, state.failed.iter().cloned().collect()))
    }

    /// Whether `rel` is an indexed attachment. Not re-read from disk like a note: a request
    /// path in another case (macOS) would add a second entry; the watcher keeps the set.
    pub fn has_attachment(&self, rel: &str) -> io::Result<bool> {
        let mut state = lock(&self.state);
        self.refresh(&mut state)?;
        Ok(state.attachments.contains_key(rel))
    }

    /// One indexed note, re-read from disk like the Node reader; `None` when not indexed.
    pub fn read(&self, id: &str, path: &Path) -> io::Result<Option<NoteRead>> {
        let mut state = lock(&self.state);
        state.changed.insert(path.to_path_buf());
        self.refresh(&mut state)?;
        if !state.notes.contains_key(id) {
            return Ok(None);
        }
        let raw = read_lossy(path)?;
        let parsed = parse_note(&raw).map_err(io::Error::other)?;
        let resolver = Resolver::new(state.notes.keys().map(String::as_str));
        let links = parsed
            .links
            .iter()
            .map(|link| ResolvedLink {
                target: link.target.clone(),
                alias: link.alias.clone(),
                resolved_id: resolver.resolve(id, &link.target).map(str::to_string),
            })
            .collect();
        // shortcut: resolves every link of the vault per read; cache the backlink map if
        // reads on large vaults get slow.
        let mut backlinks: Vec<NoteSummary> = state
            .notes
            .iter()
            .filter(|(source, _)| source.as_str() != id)
            .flat_map(|(source, entry)| {
                entry
                    .links
                    .iter()
                    .filter(|link| resolver.resolve(source, &link.target) == Some(id))
                    .map(|_| entry.summary.clone())
            })
            .collect();
        backlinks.sort_by(|a, b| collate(&a.title, &b.title));
        Ok(Some(NoteRead {
            note: NoteDetail {
                summary: NoteSummary {
                    id: id.to_string(),
                    title: title_or_file_name(parsed.title, id),
                    frontmatter: parsed.frontmatter,
                },
                content: parsed.content,
            },
            links,
            backlinks,
            content_hash: content_hash(&raw),
            frontmatter_text: frontmatter_text(&raw).to_string(),
        }))
    }

    /// Every note and every resolved link (self-links and repeats included), as
    /// `getGraph` builds them.
    pub fn graph(&self) -> io::Result<Graph> {
        let mut state = lock(&self.state);
        self.refresh(&mut state)?;
        let resolver = Resolver::new(state.notes.keys().map(String::as_str));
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
                    resolver
                        .resolve(source, &link.target)
                        .map(|target| GraphEdge {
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

    /// The command palette's search: case-insensitive substring of the title, id or body.
    /// Title/id hits come first, then body-only hits with a snippet around the first match;
    /// each group sorted by title, at most `limit` (clamped to 1–100).
    pub fn find(&self, query: &str, limit: i64) -> io::Result<Vec<SearchHit>> {
        let needle = query.trim().to_lowercase();
        if needle.is_empty() {
            return Ok(Vec::new());
        }
        let mut state = lock(&self.state);
        self.refresh(&mut state)?;
        let mut hits: Vec<(bool, &Entry)> = state
            .notes
            .values()
            .filter_map(|e| {
                let n = &e.summary;
                if n.id.to_lowercase().contains(&needle) || n.title.to_lowercase().contains(&needle)
                {
                    Some((false, e))
                } else if e.body_lower.contains(&needle) {
                    Some((true, e))
                } else {
                    None
                }
            })
            .collect();
        hits.sort_by(|(a_body, a), (b_body, b)| {
            a_body
                .cmp(b_body)
                .then_with(|| collate(&a.summary.title, &b.summary.title))
        });
        hits.truncate(limit.clamp(1, 100) as usize);
        Ok(hits
            .into_iter()
            .map(|(in_body, e)| SearchHit {
                id: e.summary.id.clone(),
                title: e.summary.title.clone(),
                snippet: in_body.then(|| snippet(&e.body, &needle)).flatten(),
            })
            .collect())
    }
}

/// Byte range in `hay` of the first case-insensitive match of `needle` (already lowercase).
/// Walks the text as written, so the range is valid even when lowercasing changes lengths.
fn find_ci(hay: &str, needle: &str) -> Option<(usize, usize)> {
    for (start, _) in hay.char_indices() {
        let mut lowered = String::new();
        for (offset, c) in hay[start..].char_indices() {
            lowered.extend(c.to_lowercase());
            if lowered.len() >= needle.len() {
                if lowered == needle {
                    return Some((start, start + offset + c.len_utf8()));
                }
                break;
            }
            if !needle.starts_with(&lowered) {
                break;
            }
        }
    }
    None
}

/// About 30 characters before the match and 50 after, on one line, `…` where cut.
fn snippet(body: &str, needle: &str) -> Option<String> {
    let (start, end) = find_ci(body, needle)?;
    let from = body[..start]
        .char_indices()
        .rev()
        .nth(29)
        .map_or(0, |(i, _)| i);
    let to = body[end..]
        .char_indices()
        .nth(50)
        .map_or(body.len(), |(i, _)| end + i);
    let text = body[from..to]
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    let before = if from > 0 { "…" } else { "" };
    let after = if to < body.len() { "…" } else { "" };
    Some(format!("{before}{text}{after}"))
}

/// Exact id, then a `./` or `../` path from the linking note, then one path suffix, else the
/// one note with that basename (card wikilink-path-forms). The link rewrite (`relink.rs`) asks
/// the same rule. The SPA also folds case and matches titles (`resolveWikilink`).
pub(crate) struct Resolver<'a> {
    ids: HashSet<&'a str>,
    by_basename: HashMap<&'a str, Vec<&'a str>>,
}

/// How [`Resolver::resolve_in`] found the note.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ResolveWay {
    Exact,
    Relative,
    Suffix,
    Name,
}

/// `a/./b/../c` → `a/c`. `None` when `..` climbs above the vault root (`relink.rs` uses this).
pub(crate) fn normalize_note_path(path: &str) -> Option<String> {
    let mut out: Vec<&str> = Vec::new();
    for segment in path.split('/') {
        match segment {
            "" | "." => {}
            ".." => {
                out.pop()?;
            }
            other => out.push(other),
        }
    }
    Some(out.join("/"))
}

/// `id` ends with `target` on a `/` boundary (`product/vision` matches `foam/product/vision`,
/// not `foam/myproduct/vision` or `product/visionary`).
pub(crate) fn ends_with_segment(id: &str, target: &str) -> bool {
    match id.len().checked_sub(target.len().saturating_add(1)) {
        Some(at) if id.as_bytes().get(at) == Some(&b'/') => id.ends_with(target),
        _ => false,
    }
}

fn is_relative_target(target: &str) -> bool {
    target.starts_with("./") || target.starts_with("../")
}

impl<'a> Resolver<'a> {
    pub(crate) fn new(ids: impl IntoIterator<Item = &'a str>) -> Self {
        let (mut set, mut by_basename) = (HashSet::new(), HashMap::<&str, Vec<&str>>::new());
        for id in ids {
            let basename = id.rsplit('/').next().unwrap_or(id);
            by_basename.entry(basename).or_default().push(id);
            set.insert(id);
        }
        Self {
            ids: set,
            by_basename,
        }
    }

    pub(crate) fn has(&self, id: &str) -> bool {
        self.ids.contains(id)
    }

    /// The target the index matches: cut at the first `|` (an alias), then the first `#`
    /// (`[[n#Heading]]`, `[[n#^block]]` name `n`), trimmed. A trailing `.md` stays; the SPA drops it.
    pub(crate) fn link_target(target: &str) -> &str {
        target
            .split('|')
            .next()
            .unwrap_or_default()
            .split('#')
            .next()
            .unwrap_or_default()
            .trim()
    }

    /// A wikilink target → note id, from the linking note `from` (its folder; `""` at the root).
    /// Order: exact id, then a `./` or `../` path (unresolved above the vault root, and not by a
    /// later rule), then the one note whose path ends with the target on a segment boundary,
    /// then the one note with that basename. Several suffix matches stay unresolved.
    pub(crate) fn resolve(&self, from: &str, target: &str) -> Option<&'a str> {
        self.resolve_in(from, target).map(|(id, _)| id)
    }

    pub(crate) fn resolve_in(&self, from: &str, target: &str) -> Option<(&'a str, ResolveWay)> {
        let target = Self::link_target(target);
        if target.is_empty() {
            return None;
        }
        if let Some(id) = self.ids.get(target) {
            return Some((*id, ResolveWay::Exact));
        }
        if is_relative_target(target) {
            return self
                .relative(from, target)
                .map(|id| (id, ResolveWay::Relative));
        }
        if target.contains('/') {
            let mut hit: Option<&str> = None;
            for id in &self.ids {
                if ends_with_segment(id, target) {
                    if hit.is_some() {
                        return None;
                    }
                    hit = Some(*id);
                }
            }
            if let Some(id) = hit {
                return Some((id, ResolveWay::Suffix));
            }
        }
        let basename = target.rsplit('/').next().unwrap_or(target);
        match self.by_basename.get(basename).map(Vec::as_slice) {
            Some([id]) => Some((*id, ResolveWay::Name)),
            _ => None,
        }
    }

    /// `./` and `../` from the linking note's folder. `None` above the vault root or when no
    /// note has that exact id.
    fn relative(&self, from: &str, target: &str) -> Option<&'a str> {
        let folder = from.rsplit_once('/').map_or("", |(folder, _)| folder);
        let joined = match folder.is_empty() {
            true => target.to_string(),
            false => format!("{folder}/{target}"),
        };
        let path = normalize_note_path(&joined)?;
        self.ids.get(path.as_str()).copied()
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

    #[test]
    fn find_matches_titles_first_then_bodies_with_a_snippet() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir(root.join("guides")).unwrap();
        std::fs::write(
            root.join("guides/onboarding.md"),
            "# Onboarding\n\nFirst week.\nPair with a teammate on your first PR.\n",
        )
        .unwrap();
        std::fs::write(root.join("pairing.md"), "# Pairing rules\n\nShort.\n").unwrap();
        std::fs::write(root.join("other.md"), "# Other\n\nNothing here.\n").unwrap();
        let index = Index::open(root.canonicalize().unwrap(), Vec::new());

        let hits = index.find("PAIR", 20).unwrap();
        let found: Vec<_> = hits.iter().map(|h| h.id.as_str()).collect();
        assert_eq!(found, ["pairing", "guides/onboarding"]);
        assert_eq!(hits[0].snippet, None, "a title hit needs no snippet");
        assert_eq!(
            hits[1].snippet.as_deref(),
            Some("# Onboarding First week. Pair with a teammate on your first PR.")
        );
        assert_eq!(
            index.find("guides/", 20).unwrap()[0].id,
            "guides/onboarding"
        );
        assert!(index.find("   ", 20).unwrap().is_empty());
        assert_eq!(index.find("e", 1).unwrap().len(), 1);
    }

    /// PRD-044 UI-4: palette results under 100 ms on a 5 000-note vault. A measurement, not a
    /// gate: `cargo test --release -p fluffmind-server -- --ignored --nocapture search_latency`.
    #[test]
    #[ignore]
    fn search_latency_on_5000_notes() {
        let dir = tempfile::tempdir().unwrap();
        let body = "Some words about the project, its people and its process. ".repeat(40);
        for i in 0..5000 {
            let folder = dir.path().join(format!("f{}", i % 50));
            std::fs::create_dir_all(&folder).unwrap();
            let text = format!(
                "---\ntags: [t{}]\n---\n# Note {i}\n\n{body}[[n{}]]\n",
                i % 30,
                i + 1
            );
            std::fs::write(folder.join(format!("n{i}.md")), text).unwrap();
        }
        let index = Index::open(dir.path().canonicalize().unwrap(), Vec::new());
        index.list().unwrap();
        for query in ["note 4999", "process", "zzz-nothing"] {
            let start = std::time::Instant::now();
            let hits = index.find(query, 20).unwrap();
            eprintln!(
                "find({query:?}): {} hits in {:?}",
                hits.len(),
                start.elapsed()
            );
            assert!(start.elapsed() < std::time::Duration::from_millis(100));
        }
    }

    #[test]
    fn snippets_cut_on_characters_and_survive_case_folding() {
        // `İ` lowercases to two characters: the match range is still the text as written.
        assert_eq!(
            find_ci("xİstanbul", &"İstanbul".to_lowercase()),
            Some((1, 10))
        );
        assert_eq!(find_ci("Café", "fé"), Some((2, 5)));
        assert_eq!(find_ci("abc", "abd"), None);
        let body = format!("{}needle{}", "é".repeat(40), "ü".repeat(60));
        let s = snippet(&body, "needle").unwrap();
        assert!(s.starts_with('…') && s.ends_with('…'), "{s}");
        assert_eq!(s.chars().count(), 1 + 30 + 6 + 50 + 1);
    }
}
