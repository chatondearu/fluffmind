//! The link rewrite of a move (ADR-028 § 2–4, card M1b), pure: the vault's notes and attachments
//! before the move, the move, and one note file in; that file's new text out, or why it is left
//! as it was. The vault reads and writes the files (`vault.rs`).
//!
//! A link keeps its target, and keeps the way it found it: per resolver (the index's, and the
//! SPA's `resolveWikilink` / `resolveAttachment` ported here, pinned by the fixture tables in
//! `apps/web/app/utils/fixtures/`), a link that resolved before the move must resolve after it to
//! the same item, the same way (an exact path stays an exact path); otherwise it is rewritten.
//! Only the target's bytes change: every other byte of the file is copied.

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::ops::Range;

use pulldown_cmark::{Event, LinkType, Parser as Markdown, Tag, TagEnd};
use serde_json::Value;

use crate::attachments::type_of_name;
use crate::index::Resolver;
use crate::parser::{
    body_start, extract_wikilinks, frontmatter_block, in_style, markdown_options, parse_note,
    plain_holds, scalar_pieces, wikilink_spans, yaml_strings, ParsedNote, Step, WikiLink,
};
use yaml_rust2::scanner::TScalarStyle;

/// What a move moves.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Note,
    Folder,
    /// One attachment on its own (ADR-029 § 3).
    File,
}

/// A note (ids without `.md`), a folder or an attachment (its path) moved, as the index names
/// them.
pub struct Move {
    pub from: String,
    pub to: String,
    pub kind: Kind,
}

impl Move {
    /// Where note `id` is after the move, when it moves.
    pub fn note(&self, id: &str) -> Option<String> {
        match self.kind {
            Kind::Note => (id == self.from).then(|| self.to.clone()),
            Kind::Folder => self.inside(id),
            Kind::File => None,
        }
    }

    /// Where an attachment is after the move, when it moves (alone or inside the folder).
    pub fn file(&self, path: &str) -> Option<String> {
        match self.kind {
            Kind::Note => None,
            Kind::Folder => self.inside(path),
            Kind::File => (path == self.from).then(|| self.to.clone()),
        }
    }

    /// Where a path inside the moved folder is after the move.
    fn inside(&self, path: &str) -> Option<String> {
        let rest = path.strip_prefix(&self.from)?.strip_prefix('/')?;
        Some(format!("{}/{rest}", self.to))
    }

    fn note_after(&self, id: &str) -> String {
        self.note(id).unwrap_or_else(|| id.to_string())
    }

    fn file_after(&self, path: &str) -> String {
        self.file(path).unwrap_or_else(|| path.to_string())
    }
}

/// A vault's notes `(id, title)` and attachment paths, as `GET /api/notes` and
/// `GET /api/attachments` give them.
pub struct Files {
    pub notes: Vec<(String, String)>,
    pub attachments: Vec<String>,
}

impl Files {
    /// The same vault once `mv` is done. `title`: the moved note's title after a rename, when it
    /// is its file name (no `title`, no first-line heading); other titles stay.
    pub fn after(&self, mv: &Move, title: Option<String>) -> Files {
        let notes = self
            .notes
            .iter()
            .map(|(id, old)| match mv.note(id) {
                Some(to) if mv.kind == Kind::Note => {
                    (to, title.clone().unwrap_or_else(|| old.clone()))
                }
                Some(to) => (to, old.clone()),
                None => (id.clone(), old.clone()),
            })
            .collect();
        let attachments = self.attachments.iter().map(|p| mv.file_after(p)).collect();
        Files { notes, attachments }
    }
}

/// How a link found its item: an exact path, a unique path suffix, a unique name (or title), a
/// path relative to the note holding it, or from the vault root.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Way {
    Exact,
    Suffix,
    Name,
    Relative,
    Root,
}

type Found = Option<(String, Way)>;

/// A case-insensitive path suffix: none, one note, or several (which stay unresolved).
enum SuffixHit {
    None,
    One(String),
    Many,
}

/// The text after its last `/`.
fn file_name(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

/// The folder of a note id (`""` at the root).
fn folder_of(id: &str) -> &str {
    id.rsplit_once('/').map_or("", |(folder, _)| folder)
}

/// `a/./b/../c` → `a/c`; `None` when `..` climbs above the vault root (`attachments.ts`).
fn normalize(path: &str) -> Option<String> {
    crate::index::normalize_note_path(path)
}

fn is_relative(target: &str) -> bool {
    target.starts_with("./") || target.starts_with("../")
}

fn strip_md(text: &str) -> &str {
    let cut = text.len().saturating_sub(3);
    match text.get(cut..) {
        Some(ext) if ext.eq_ignore_ascii_case(".md") => &text[..cut],
        _ => text,
    }
}

/// A wikilink's target as the oracle reads it (ADR-028 § 2): cut at the first `|` (an alias),
/// then the first `#` (a heading or a block reference), trimmed, a trailing `.md` removed.
fn oracle_target(target: &str) -> &str {
    let head = target.split('|').next().unwrap_or_default();
    let head = head.split('#').next().unwrap_or_default();
    strip_md(head.trim())
}

/// `decodeURIComponent`, or the text as is when it does not decode (a stray `%`).
fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            let hex = text
                .get(i + 1..i + 3)
                .filter(|h| h.bytes().all(|b| b.is_ascii_hexdigit()))
                .and_then(|h| u8::from_str_radix(h, 16).ok());
            match hex {
                Some(byte) => {
                    out.push(byte);
                    i += 3;
                    continue;
                }
                None => return text.to_string(),
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8(out).unwrap_or_else(|_| text.to_string())
}

/// A path segment as the app writes it in a Markdown link (`attachments.ts` `encodeLinkPath`):
/// `encodeURIComponent`, parentheses too.
pub(crate) fn encode_link_path(path: &str) -> String {
    let mut out = String::with_capacity(path.len());
    for c in path.chars() {
        if c == '/' || c.is_ascii_alphanumeric() || "-_.!~*'".contains(c) {
            out.push(c);
        } else {
            let mut buf = [0u8; 4];
            for byte in c.encode_utf8(&mut buf).bytes() {
                out.push_str(&format!("%{byte:02X}"));
            }
        }
    }
    out
}

/// The path from note `holder`'s folder to `target` (`attachments.ts` `relativeLink`).
fn relative_link(holder: &str, target: &str) -> String {
    let from: Vec<&str> = folder_of(holder)
        .split('/')
        .filter(|s| !s.is_empty())
        .collect();
    let to: Vec<&str> = target.split('/').collect();
    let mut common = 0;
    while common < from.len() && common + 1 < to.len() && from[common] == to[common] {
        common += 1;
    }
    let mut parts = vec![".."; from.len() - common];
    parts.extend(&to[common..]);
    parts.join("/")
}

/// A frontmatter path's new text (`new`, not encoded) written as `old` was: the segments it keeps
/// at its end stay as written, encoding included; the others are encoded only when `old` holds a
/// `%` (the encoded segments then still decode as one path).
fn keep_tail(old: &str, new: &str) -> String {
    let old: Vec<&str> = old.split('/').collect();
    let new: Vec<&str> = new.split('/').collect();
    let mut kept = 0;
    while kept < old.len().min(new.len())
        && percent_decode(old[old.len() - 1 - kept]) == new[new.len() - 1 - kept]
    {
        kept += 1;
    }
    let encoded = old.iter().any(|s| s.contains('%'));
    new[..new.len() - kept]
        .iter()
        .map(|s| match encoded {
            true => encode_link_path(s),
            false => s.to_string(),
        })
        .chain(old[old.len() - kept..].iter().map(|s| s.to_string()))
        .collect::<Vec<_>>()
        .join("/")
}

/// A Markdown destination the rewrite reads: relative (no scheme, not `/…` nor `#…`), its path
/// (before `?` or `#`) ending in `.md` or an attachment extension.
fn in_scope(url: &str) -> bool {
    let scheme = url.split_once(':').is_some_and(|(s, _)| {
        s.starts_with(|c: char| c.is_ascii_alphabetic())
            && s.chars()
                .all(|c| c.is_ascii_alphanumeric() || "+.-".contains(c))
    });
    if url.is_empty() || url.starts_with(['/', '#']) || scheme {
        return false;
    }
    let path = percent_decode(url.split(['?', '#']).next().unwrap_or_default().trim());
    path.ends_with(".md") || type_of_name(file_name(&path)).is_some()
}

/// One vault, before or after the move, as both resolvers see it.
struct World<'a> {
    index: Resolver<'a>,
    /// The SPA's rule: lower-case file names and titles → positions in `notes`.
    spa: HashMap<String, Vec<usize>>,
    files: HashSet<&'a str>,
    /// Lower-case attachment file names → paths.
    by_name: HashMap<String, Vec<&'a str>>,
}

impl<'a> World<'a> {
    fn new(files: &'a Files) -> Self {
        let mut spa: HashMap<String, Vec<usize>> = HashMap::new();
        for (i, (id, title)) in files.notes.iter().enumerate() {
            for key in [file_name(id).to_lowercase(), title.to_lowercase()] {
                let list = spa.entry(key).or_default();
                if list.last() != Some(&i) {
                    list.push(i);
                }
            }
        }
        let mut by_name: HashMap<String, Vec<&str>> = HashMap::new();
        for path in &files.attachments {
            by_name
                .entry(file_name(path).to_lowercase())
                .or_default()
                .push(path);
        }
        Self {
            index: Resolver::new(files.notes.iter().map(|(id, _)| id.as_str())),
            spa,
            files: files.attachments.iter().map(String::as_str).collect(),
            by_name,
        }
    }

    /// The index's rule (`index.rs`), from the linking note `from`.
    fn index(&self, from: &str, t: &str) -> Found {
        self.index.resolve_in(from, t).map(|(id, way)| {
            (
                id.to_string(),
                match way {
                    crate::index::ResolveWay::Exact => Way::Exact,
                    crate::index::ResolveWay::Relative => Way::Relative,
                    crate::index::ResolveWay::Suffix => Way::Suffix,
                    crate::index::ResolveWay::Name => Way::Name,
                },
            )
        })
    }

    /// One note whose path ends with `t` on a segment boundary, any case.
    fn spa_suffix(&self, t: &str, notes: &Files) -> SuffixHit {
        let lower = t.to_lowercase();
        let mut found = None;
        for (id, _) in &notes.notes {
            if crate::index::ends_with_segment(&id.to_lowercase(), &lower) {
                if found.is_some() {
                    return SuffixHit::Many;
                }
                found = Some(id.clone());
            }
        }
        match found {
            Some(id) => SuffixHit::One(id),
            None => SuffixHit::None,
        }
    }

    /// `./` or `../` from `from`'s folder. Exact id, else the one note with that path in any case.
    fn spa_relative(&self, from: &str, t: &str, notes: &Files) -> Found {
        let folder = folder_of(from);
        let joined = match folder.is_empty() {
            true => t.to_string(),
            false => format!("{folder}/{t}"),
        };
        let path = normalize(&joined)?;
        if self.index.has(&path) {
            return Some((path, Way::Relative));
        }
        let lower = path.to_lowercase();
        let mut found = None;
        for (id, _) in &notes.notes {
            if id.to_lowercase() == lower {
                if found.is_some() {
                    return None;
                }
                found = Some(id.clone());
            }
        }
        found.map(|id| (id, Way::Relative))
    }

    /// The notes `resolveWikilink` matches past the exact id, in list order.
    fn spa_matches(&self, t: &str) -> Vec<usize> {
        let mut hits = self.spa.get(&t.to_lowercase()).cloned().unwrap_or_default();
        hits.sort_unstable();
        hits.dedup();
        hits
    }

    /// Past an exact id: a relative path, else one path suffix (several stay unresolved), else a
    /// bare name or title. `names` is what a bare-name match does with several hits.
    fn spa_rest(
        &self,
        from: &str,
        t: &str,
        notes: &Files,
        names: impl Fn(&[usize]) -> Found,
    ) -> Found {
        if is_relative(t) {
            return self.spa_relative(from, t, notes);
        }
        if t.contains('/') {
            match self.spa_suffix(t, notes) {
                SuffixHit::One(id) => return Some((id, Way::Suffix)),
                SuffixHit::Many => return None,
                SuffixHit::None => {}
            }
        }
        names(&self.spa_matches(t))
    }

    /// The SPA's rule, its first of several taken as unresolved (ADR-028 § 2).
    fn spa(&self, from: &str, t: &str, notes: &Files) -> Found {
        let t = oracle_target(t);
        if t.is_empty() {
            return None;
        }
        if self.index.has(t) {
            return Some((t.to_string(), Way::Exact));
        }
        self.spa_rest(from, t, notes, |hits| match hits {
            [i] => Some((notes.notes[*i].0.clone(), Way::Name)),
            _ => None,
        })
    }

    /// `resolveWikilink`: the same rule, and the first of several bare names or titles.
    #[cfg(test)]
    fn shown(&self, from: &str, target: &str, notes: &Files) -> Option<String> {
        let t = oracle_target(target);
        if t.is_empty() {
            return None;
        }
        if self.index.has(t) {
            return Some(t.to_string());
        }
        self.spa_rest(from, t, notes, |hits| {
            hits.first().map(|i| (notes.notes[*i].0.clone(), Way::Name))
        })
        .map(|(id, _)| id)
    }

    /// The one attachment with that file name, any case.
    fn by_name(&self, name: &str) -> Found {
        match self.by_name.get(&name.to_lowercase()).map(Vec::as_slice) {
            Some([path]) => Some((path.to_string(), Way::Name)),
            _ => None,
        }
    }

    /// `resolveAttachment` (`attachments.ts`, ADR-026 § 2): a wikilink (`embed`) by exact path,
    /// else by name; a Markdown destination relative to note `holder`, else from the root, else
    /// by name.
    fn attachment(&self, holder: &str, target: &str, embed: bool) -> Found {
        if embed {
            let name = target.split('|').next().unwrap_or_default();
            let name = name.split('#').next().unwrap_or_default().trim();
            let exact = normalize(name)?;
            if self.files.contains(exact.as_str()) {
                return Some((exact, Way::Exact));
            }
            return self.by_name(file_name(name)).filter(|_| !name.is_empty());
        }
        let path = percent_decode(target.split(['?', '#']).next().unwrap_or_default().trim());
        let relative = normalize(&format!("{}/{path}", folder_of(holder)))?;
        if self.files.contains(relative.as_str()) {
            return Some((relative, Way::Relative));
        }
        match normalize(&path) {
            Some(root) if self.files.contains(root.as_str()) => Some((root, Way::Root)),
            _ => self.by_name(file_name(&path)).filter(|_| !path.is_empty()),
        }
    }

    /// A Markdown link to a note (ADR-028 § 2): relative to note `holder`, else from the root.
    fn note_link(&self, holder: &str, url: &str) -> Found {
        let path = percent_decode(url.split(['?', '#']).next().unwrap_or_default().trim());
        let id = |path: &str| {
            path.strip_suffix(".md")
                .filter(|id| self.index.has(id))
                .map(str::to_string)
        };
        let relative = normalize(&format!("{}/{path}", folder_of(holder)))?;
        if let Some(found) = id(&relative) {
            return Some((found, Way::Relative));
        }
        id(&normalize(&path)?).map(|found| (found, Way::Root))
    }
}

/// `<index.md>` → `index.md`. The parser unwraps an angle destination before `note_link`;
/// the source view still has the brackets.
#[cfg(test)]
fn unwrap_angle(url: &str) -> &str {
    let url = url.trim();
    match url.strip_prefix('<').and_then(|s| s.strip_suffix('>')) {
        Some(inner) if !inner.trim().is_empty() => inner.trim(),
        _ => url,
    }
}

/// What the SPA opens for a Markdown destination (`apps/web` `resolveMarkdownNote`).
/// A relative `.md` link only: the rewrite's `in_scope` gate, then `note_link`.
/// `None` when the click must leave the link alone (external, `/…`, `#…`, not a `.md` file).
#[cfg(test)]
fn markdown_note(world: &World, holder: &str, url: &str) -> Option<(String, Option<String>)> {
    let url = unwrap_angle(url);
    if !in_scope(url) {
        return None;
    }
    let path = percent_decode(url.split(['?', '#']).next().unwrap_or_default().trim());
    if !path.ends_with(".md") {
        return None;
    }
    // `..` above the vault root matches nothing: `note_link` does not fall through to the root.
    let id = match normalize(&format!("{}/{path}", folder_of(holder))) {
        None => None,
        Some(_) => world.note_link(holder, url).map(|(id, _)| id),
    };
    Some((path, id))
}

/// Whether a link that found `before` still finds the same item (`moved` there), the same way.
fn kept(before: &Found, after: Found, moved: impl Fn(&str) -> String) -> bool {
    match before {
        None => true,
        Some((item, way)) => after == Some((moved(item), *way)),
    }
}

/// What a link names after the move: a note id, or an attachment path.
#[derive(Debug, PartialEq)]
enum Item {
    Note(String),
    File(String),
}

impl Item {
    fn id(&self) -> &str {
        match self {
            Item::Note(id) | Item::File(id) => id,
        }
    }

    /// Its vault path, as a Markdown link names it.
    fn path(&self) -> String {
        match self {
            Item::Note(id) => format!("{id}.md"),
            Item::File(path) => path.clone(),
        }
    }
}

/// Characters a wikilink target cannot hold: `#` and `^` start a heading or a block reference,
/// `|` an alias, `[` `]` end the link (`attachments.ts` `attachmentLink`).
const NOT_IN_WIKILINKS: [char; 5] = ['#', '|', '[', ']', '^'];

/// What a move does to one note file.
#[derive(Debug, PartialEq)]
pub enum Plan {
    /// No link to rewrite.
    Same,
    /// Its new text, and how many links changed.
    Edited { text: String, links: usize },
    /// A link to rewrite, but the file is left as it was (ADR-028 § 4): why, as the answer's
    /// `links.skipped[].reason` names it.
    Skipped(&'static str),
}

/// A frontmatter link to rewrite: its bytes in the value, its new text.
type Change = (Range<usize>, String);

/// The value at `path` inside a frontmatter value.
fn at_path<'v>(value: &'v mut Value, path: &[Step]) -> Option<&'v mut Value> {
    path.iter().try_fold(value, |value, step| match step {
        Step::Key(key) => value.get_mut(key.as_str()),
        Step::Index(i) => value.get_mut(*i),
    })
}

/// The vault before and after one move.
pub struct Relink<'a> {
    mv: &'a Move,
    before: (World<'a>, &'a Files),
    after: (World<'a>, &'a Files),
}

impl<'a> Relink<'a> {
    pub fn new(mv: &'a Move, before: &'a Files, after: &'a Files) -> Self {
        Self {
            mv,
            before: (World::new(before), before),
            after: (World::new(after), after),
        }
    }

    fn note_after(&self, id: &str) -> String {
        self.mv.note_after(id)
    }

    /// A wikilink's new target (`t`: `oracle_target`) and the item it names after the move, when
    /// it must change (ADR-028 § 2–3). `holder` is the note that holds the link, before the move.
    fn wiki(&self, holder: &str, t: &str) -> Option<(String, Item)> {
        let ((b, bf), (a, af)) = (&self.before, &self.after);
        if type_of_name(file_name(t)).is_some() {
            let found = b.attachment("", t, true);
            let moved = |path: &str| self.mv.file_after(path);
            if kept(&found, a.attachment("", t, true), moved) {
                return None;
            }
            let item = moved(&found?.0);
            let name = file_name(&item);
            let by_name = a.attachment("", name, true).is_some_and(|(p, _)| p == item);
            let new = match t.contains('/') || !by_name {
                true => item.clone(),
                false => name.to_string(),
            };
            return Some((new, Item::File(item)));
        }
        let holder_after = self.note_after(holder);
        let (index, spa) = (b.index(holder, t), b.spa(holder, t, bf));
        let item = index.as_ref().or(spa.as_ref())?.0.clone();
        let moved = |id: &str| self.note_after(id);
        if kept(&index, a.index(&holder_after, t), moved)
            && kept(&spa, a.spa(&holder_after, t, af), moved)
        {
            return None;
        }
        let item = moved(&item);
        // A relative link stays relative to the note that holds it, from its folder after the move.
        if is_relative(t) {
            let mut new = relative_link(&holder_after, &item);
            if !new.starts_with("../") {
                new = format!("./{new}");
            }
            return Some((new, Item::Note(item)));
        }
        // A path (exact or a suffix that no longer names exactly one note), or a link only the
        // SPA found (a title, another case): the full path. A suffix that still does is `kept`.
        if t.contains('/') || index.is_none() {
            return Some((item.clone(), Item::Note(item)));
        }
        let base = file_name(&item);
        let finds = |found: Found| found.is_some_and(|(id, _)| id == item);
        let new = match finds(a.index(&holder_after, base)) && finds(a.spa(&holder_after, base, af))
        {
            true => base.to_string(),
            false => item.clone(),
        };
        Some((new, Item::Note(item)))
    }

    /// The item a Markdown destination (`url` as written, `holder` the note holding it before
    /// the move) names after the move, when the destination must change.
    fn dest(&self, holder: &str, url: &str) -> Option<Item> {
        let ((b, _), (a, _)) = (&self.before, &self.after);
        let after = self.note_after(holder);
        let path = percent_decode(url.split(['?', '#']).next().unwrap_or_default().trim());
        if path.ends_with(".md") {
            let found = b.note_link(holder, url);
            let moved = |id: &str| self.note_after(id);
            if kept(&found, a.note_link(&after, url), moved) {
                return None;
            }
            return Some(Item::Note(moved(&found?.0)));
        }
        let found = b.attachment(holder, url, false);
        let moved = |path: &str| self.mv.file_after(path);
        if kept(&found, a.attachment(&after, url, false), moved) {
            return None;
        }
        Some(Item::File(moved(&found?.0)))
    }

    /// Whether a rewritten wikilink target finds `item` after the move: both resolvers for a
    /// note, the attachment rule for a file. `holder` is the note that holds the link, after
    /// the move.
    fn wiki_finds(&self, holder: &str, t: &str, item: &Item) -> bool {
        let (a, af) = &self.after;
        match item {
            Item::Note(id) => {
                let finds = |found: Found| found.is_some_and(|(found, _)| found == *id);
                finds(a.index(holder, t)) && finds(a.spa(holder, t, af))
            }
            Item::File(path) => a
                .attachment("", t, true)
                .is_some_and(|(found, _)| found == *path),
        }
    }

    /// Whether a rewritten Markdown destination (`url`, in note `holder` after the move) finds
    /// `item` after the move.
    fn dest_finds(&self, holder: &str, url: &str, item: &Item) -> bool {
        let (a, _) = &self.after;
        let found = match item {
            Item::Note(_) => a.note_link(holder, url),
            Item::File(_) => a.attachment(holder, url, false),
        };
        found.is_some_and(|(found, _)| found == item.id())
    }

    /// The links of one frontmatter string the move changes (ADR-028 § 2–3): its wikilinks, else
    /// the value itself when it is a relative note or attachment path, kept a path (no encoding:
    /// YAML is not a URL). Each rewritten text must find its item again, else `refuse` hears why.
    fn value_changes(
        &self,
        value: &str,
        id: &str,
        refuse: &mut impl FnMut(&'static str),
    ) -> Vec<Change> {
        let mut out = Vec::new();
        let spans = wikilink_spans(value);
        for (start, target_end, _) in &spans {
            let inner = &value[start + 2..*target_end];
            let target = oracle_target(inner);
            let Some((new, item)) = (!target.is_empty())
                .then(|| self.wiki(id, target))
                .flatten()
                .filter(|(new, _)| new != target)
            else {
                continue;
            };
            let lead = inner.len() - inner.trim_start().len();
            let mut written = inner.to_string();
            written.replace_range(lead..lead + target.len(), &new);
            let at = start + 2 + lead;
            if new.contains(NOT_IN_WIKILINKS) {
                refuse("wikilink-chars");
            } else if oracle_target(&written) != new
                || !self.wiki_finds(&self.note_after(id), &new, &item)
            {
                refuse("lost-item");
            }
            out.push((at..at + target.len(), new));
        }
        let url = value.trim();
        let item = (spans.is_empty() && in_scope(url))
            .then(|| self.dest(id, url))
            .flatten();
        if let Some(item) = item {
            let holder = self.note_after(id);
            let mut new = relative_link(&holder, &item.path());
            if url.starts_with("./") && !new.starts_with("../") {
                new = format!("./{new}");
            }
            let end = url.find(['?', '#']).unwrap_or(url.len());
            let new = keep_tail(&url[..end], &new);
            let mut written = url.to_string();
            written.replace_range(..end, &new);
            if !self.dest_finds(&holder, &written, &item) {
                refuse("lost-item");
            }
            let at = value.len() - value.trim_start().len();
            out.push((at..at + end, new));
        }
        out
    }

    /// The frontmatter's link edits as bytes of `text` (ADR-028 § 3, card M1c): only the link
    /// text inside each string value changes, written in the value's own style; `expected` gets
    /// the new values. A value the style cannot hold, or not written on one line (a folded `>`
    /// block, a quoted value over several lines), is refused.
    fn frontmatter(
        &self,
        text: &str,
        id: &str,
        expected: &mut Value,
        edits: &mut Vec<(Range<usize>, String)>,
        refuse: &mut impl FnMut(&'static str),
    ) {
        let Some(block) = frontmatter_block(text) else {
            return;
        };
        let Some(strings) = yaml_strings(&text[block.clone()]) else {
            // Read by the note's parser, not by the YAML walk: never assumed link-free.
            if self.frontmatter_links(expected, id) {
                refuse("frontmatter-style");
            }
            return;
        };
        for s in strings {
            let changes = self.value_changes(&s.value, id, refuse);
            if changes.is_empty() {
                continue;
            }
            let mut value = s.value.clone();
            for (range, new) in changes.iter().rev() {
                value.replace_range(range.clone(), new);
            }
            let pieces = scalar_pieces(&text[block.clone()], &s)
                .filter(|_| s.style != TScalarStyle::Plain || plain_holds(&value, s.flow));
            let Some(pieces) = pieces else {
                refuse("frontmatter-style");
                continue;
            };
            let mut run = Run::default();
            for (piece, bytes) in pieces {
                run.push(
                    &piece,
                    bytes.start + block.start..bytes.end + block.start,
                    text,
                );
            }
            for (range, new) in changes {
                match (run.source(&range), in_style(&new, s.style)) {
                    (Some(bytes), Some(new)) => edits.push((bytes, new)),
                    _ => refuse("frontmatter-style"),
                }
            }
            match at_path(expected, &s.path) {
                Some(slot) => *slot = Value::String(value),
                None => refuse("read-back"),
            }
        }
    }

    /// Whether a frontmatter value (strings at any depth, never keys) holds a link the move
    /// would change: a wikilink, or a value that is a relative note or attachment path.
    fn frontmatter_links(&self, value: &Value, holder: &str) -> bool {
        match value {
            Value::String(text) => {
                let mut links: Vec<WikiLink> = Vec::new();
                extract_wikilinks(text, &mut links);
                let target = text.trim();
                links.iter().any(|l| {
                    !oracle_target(&l.target).is_empty()
                        && self.wiki(holder, oracle_target(&l.target)).is_some()
                }) || (in_scope(target) && self.dest(holder, target).is_some())
            }
            Value::Array(items) => items.iter().any(|v| self.frontmatter_links(v, holder)),
            Value::Object(map) => map.values().any(|v| self.frontmatter_links(v, holder)),
            _ => false,
        }
    }

    /// The new text of note `id` (its file's bytes `raw`), from before the move.
    pub fn plan(&self, id: &str, raw: &[u8]) -> Plan {
        let text = String::from_utf8_lossy(raw);
        let utf8 = matches!(text, Cow::Borrowed(_));
        let parsed = parse_note(&text);
        let base = body_start(&text);
        let scan = scan(&text[base..]);
        let holder = self.note_after(id);
        let mut edits: Vec<(Range<usize>, String)> = Vec::new();
        // Why a link to rewrite cannot be: the note is then left as it was.
        let mut refused: Option<&'static str> = None;
        let mut refuse = |why| {
            refused.get_or_insert(why);
        };
        let (mut wikis, mut urls) = (Vec::new(), Vec::new());
        for link in &scan.wikis {
            let mut inner = link.inner.clone();
            let new = (!link.target.is_empty())
                .then(|| self.wiki(id, &link.target))
                .flatten()
                .filter(|(new, _)| *new != link.target);
            if let Some((new, item)) = new {
                inner.replace_range(link.at.clone(), &new);
                // `#` `^` start a heading or a block reference, `|` an alias.
                if new.contains(NOT_IN_WIKILINKS) {
                    refuse("wikilink-chars");
                } else if oracle_target(&inner) != new || !self.wiki_finds(&holder, &new, &item) {
                    refuse("lost-item");
                }
                match &link.span {
                    Some(span) => edits.push((span.start + base..span.end + base, new)),
                    None => refuse("unread-link"),
                }
            }
            wikis.push(inner);
        }
        for dest in &scan.dests {
            let mut url = dest.url.clone();
            let found = in_scope(&dest.url)
                .then(|| self.dest(id, &dest.url))
                .flatten();
            if let Some(item) = found {
                let new = dest.written(&relative_link(&holder, &item.path()));
                let end = dest.url.find(['?', '#']).unwrap_or(dest.url.len());
                url.replace_range(..end, &new);
                if !self.dest_finds(&holder, &url, &item) {
                    refuse("lost-item");
                }
                match &dest.path {
                    Some(path) if text[path.start + base..path.end + base] != new => {
                        edits.push((path.start + base..path.end + base, new));
                    }
                    Some(_) => {}
                    None => refuse("unread-link"),
                }
            }
            urls.push(url);
        }
        let mut expected = Value::Null;
        if let Ok(note) = &parsed {
            expected = note.frontmatter.clone();
            self.frontmatter(&text, id, &mut expected, &mut edits, &mut refuse);
        }
        if edits.is_empty() && refused.is_none() {
            return Plan::Same;
        }
        if !utf8 {
            return Plan::Skipped("not-utf8");
        }
        let Ok(old) = &parsed else {
            return Plan::Skipped("bad-frontmatter");
        };
        if let Some(why) = refused {
            return Plan::Skipped(why);
        }
        edits.sort_by_key(|(range, _)| range.start);
        if edits.windows(2).any(|w| w[0].0.end > w[1].0.start) {
            return Plan::Skipped("overlap");
        }
        let mut new = String::with_capacity(text.len());
        let mut at = 0;
        for (range, replacement) in &edits {
            new.push_str(&text[at..range.start]);
            new.push_str(replacement);
            at = range.end;
        }
        new.push_str(&text[at..]);
        let renamed: Vec<(String, String)> = scan
            .wikis
            .iter()
            .zip(&wikis)
            .filter(|(link, inner)| link.inner != **inner)
            .map(|(link, inner)| (format!("[[{}", link.inner), format!("[[{inner}")))
            .collect();
        if !reads_back(old, &expected, &scan, &new, (&wikis, &urls), &renamed) {
            return Plan::Skipped("read-back");
        }
        Plan::Edited {
            text: new,
            links: edits.len(),
        }
    }
}

/// ADR-028 § 4: the rewritten file parses again, with the frontmatter `expected` (the old one
/// with only the planned strings changed), the same title (but for a rewritten link in it), and
/// the same links but for the planned targets.
fn reads_back(
    old: &ParsedNote,
    expected: &Value,
    scan: &Scan,
    new: &str,
    (wikis, urls): (&[String], &[String]),
    renamed: &[(String, String)],
) -> bool {
    let Ok(parsed) = parse_note(new) else {
        return false;
    };
    let title = match old.frontmatter.get("title") == expected.get("title") {
        true => old.title.as_ref().map(|title| {
            renamed
                .iter()
                .fold(title.clone(), |t, (from, to)| t.replace(from, to))
        }),
        false => expected["title"]
            .as_str()
            .map(|t| t.trim().to_string())
            .filter(|t| !t.is_empty()),
    };
    // The scan reads the links the parser reads, in its order: else nothing is checked.
    let same_scan = old.links.len() == scan.wikis.len()
        && old
            .links
            .iter()
            .zip(&scan.wikis)
            .all(|(l, w)| l.target == w.inner.trim());
    let rescan = self::scan(&new[body_start(new)..]);
    same_scan
        && parsed.frontmatter == *expected
        && parsed.title == title
        && parsed
            .links
            .iter()
            .map(|l| l.target.as_str())
            .eq(wikis.iter().map(|w| w.trim()))
        && parsed
            .links
            .iter()
            .map(|l| &l.alias)
            .eq(old.links.iter().map(|l| &l.alias))
        && rescan.dests.iter().map(|d| &d.url).eq(urls.iter())
}

// --- Scanning, with byte spans ---------------------------------------------------------------

/// A wikilink of a body text run, where the parser reads it (`parser.rs::scan_markdown`).
#[derive(Debug)]
struct Wiki {
    /// Between `[[` and `|` or `]]`, as the run holds it.
    inner: String,
    /// The oracle's target (`oracle_target`), at `at` in `inner`.
    target: String,
    at: Range<usize>,
    /// The target's bytes in the body, when the body holds them as is (no escape, no entity).
    span: Option<Range<usize>>,
}

/// A Markdown link or image destination, or a reference definition's.
#[derive(Debug)]
struct Dest {
    /// As the Markdown parser reads it (escapes resolved).
    url: String,
    /// `<…>` in the body.
    angle: bool,
    /// Written with a leading `./`.
    dot: bool,
    /// The bytes of its path (before `?` or `#`) in the body, when found there.
    path: Option<Range<usize>>,
}

impl Dest {
    fn new(url: &str, body: &str, raw: Option<(Range<usize>, bool)>) -> Self {
        let url_path = url.find(['?', '#']).unwrap_or(url.len());
        let path = raw.as_ref().and_then(|(raw, _)| {
            let text = &body[raw.clone()];
            let end = text.find(['?', '#']).unwrap_or(text.len());
            (unescape(&text[..end]) == url[..url_path]).then(|| raw.start..raw.start + end)
        });
        Self {
            url: url.to_string(),
            angle: raw.is_some_and(|(_, angle)| angle),
            dot: url.starts_with("./"),
            path,
        }
    }

    /// `path` (relative, not encoded) written as this destination was: `./` kept when it does
    /// not climb, inside `<…>` raw but for what the app would read as syntax (`%`, `?`, `#`, `<`,
    /// `>`, percent-encoded), else percent-encoded as the app writes links.
    fn written(&self, path: &str) -> String {
        let path = match self.dot && !path.starts_with("../") {
            true => format!("./{path}"),
            false => path.to_string(),
        };
        if !self.angle {
            return encode_link_path(&path);
        }
        let mut out = String::with_capacity(path.len());
        for c in path.chars() {
            match c {
                '%' | '?' | '#' | '<' | '>' => out.push_str(&format!("%{:02X}", c as u32)),
                c => out.push(c),
            }
        }
        out
    }
}

#[derive(Debug, Default)]
struct Scan {
    wikis: Vec<Wiki>,
    dests: Vec<Dest>,
}

/// Adjacent text events (one mdast text node) and where each sits in the body.
#[derive(Default)]
struct Run {
    text: String,
    /// `(offset in text, bytes in the body, the body holds the text as is)`.
    pieces: Vec<(usize, Range<usize>, bool)>,
}

impl Run {
    fn push(&mut self, text: &str, source: Range<usize>, body: &str) {
        let exact = body.get(source.clone()) == Some(text);
        self.pieces.push((self.text.len(), source, exact));
        self.text.push_str(text);
    }

    /// The body bytes of `range` of the run, when written there as is and in one piece.
    fn source(&self, range: &Range<usize>) -> Option<Range<usize>> {
        let mut out: Option<Range<usize>> = None;
        for (i, (at, source, exact)) in self.pieces.iter().enumerate() {
            let end = self.pieces.get(i + 1).map_or(self.text.len(), |p| p.0);
            if end <= range.start || *at >= range.end {
                continue;
            }
            if !exact {
                return None;
            }
            let from = source.start + range.start.max(*at) - at;
            let to = source.start + range.end.min(end) - at;
            out = match out {
                None => Some(from..to),
                Some(prev) if prev.end == from => Some(prev.start..to),
                Some(_) => return None,
            };
        }
        out
    }

    fn flush(&mut self, out: &mut Vec<Wiki>) {
        for (start, target_end, _) in wikilink_spans(&self.text) {
            let inner = &self.text[start + 2..target_end];
            let lead = inner.len() - inner.trim_start().len();
            let target = oracle_target(inner);
            if target.is_empty() {
                out.push(Wiki {
                    inner: inner.to_string(),
                    target: String::new(),
                    at: 0..0,
                    span: None,
                });
                continue;
            }
            let at = lead..lead + target.len();
            let run = start + 2 + at.start..start + 2 + at.end;
            out.push(Wiki {
                inner: inner.to_string(),
                target: target.to_string(),
                span: self.source(&run),
                at,
            });
        }
        self.text.clear();
        self.pieces.clear();
    }
}

/// Backslash escapes of ASCII punctuation resolved (what the Markdown parser does to a
/// destination; an entity is left, so its destination is not found in the body).
fn unescape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\\' {
            if let Some(&next) = chars.peek().filter(|n| n.is_ascii_punctuation()) {
                out.push(next);
                chars.next();
                continue;
            }
        }
        out.push(c);
    }
    out
}

/// A link destination starting at `at` in `body` (after `](` or a definition's `:`): its bytes
/// (inside `<…>` when `angle`).
fn destination(body: &str, at: usize) -> Option<(Range<usize>, bool)> {
    let bytes = body.as_bytes();
    let blank = |i: &mut usize| {
        while matches!(bytes.get(*i), Some(b' ' | b'\t')) {
            *i += 1;
        }
    };
    let mut i = at;
    blank(&mut i);
    if bytes.get(i) == Some(&b'\r') {
        i += 1;
    }
    if bytes.get(i) == Some(&b'\n') {
        i += 1;
        blank(&mut i);
    }
    if bytes.get(i) == Some(&b'<') {
        let mut j = i + 1;
        loop {
            match bytes.get(j)? {
                b'>' => return Some((i + 1..j, true)),
                b'\\' if bytes.get(j + 1).is_some_and(u8::is_ascii_punctuation) => j += 2,
                b'\n' | b'\r' | b'<' => return None,
                _ => j += 1,
            }
        }
    }
    let (mut j, mut depth) = (i, 0usize);
    while let Some(&c) = bytes.get(j) {
        match c {
            b'\\' if bytes.get(j + 1).is_some_and(u8::is_ascii_punctuation) => {
                j += 2;
                continue;
            }
            c if c <= b' ' || c == 0x7f => break,
            b'(' => depth += 1,
            b')' if depth == 0 => break,
            b')' => depth -= 1,
            _ => {}
        }
        j += 1;
    }
    (j > i).then_some((i..j, false))
}

/// A reference definition's destination, inside its span (`[label]: dest "title"`).
fn definition(body: &str, span: Range<usize>) -> Option<(Range<usize>, bool)> {
    let bytes = body.as_bytes();
    let mut i = span.start;
    while bytes.get(i) == Some(&b' ') {
        i += 1;
    }
    if bytes.get(i) != Some(&b'[') {
        return None;
    }
    i += 1;
    loop {
        match bytes.get(i)? {
            b'\\' => i += 2,
            b']' => break,
            _ => i += 1,
        }
    }
    if bytes.get(i + 1) != Some(&b':') || i + 2 > span.end {
        return None;
    }
    destination(body, i + 2).filter(|(range, _)| range.end <= span.end)
}

/// A link or image being read: its destination, where it starts, where its text ends so far.
struct Open {
    inline: bool,
    url: String,
    start: usize,
    image: bool,
    text_end: Option<usize>,
}

/// The wikilinks (where `parser.rs::scan_markdown` finds them) and the Markdown destinations
/// (inline links and images, reference definitions) of a note body, with their byte spans.
fn scan(body: &str) -> Scan {
    let mut events = Markdown::new_ext(body, markdown_options()).into_offset_iter();
    let (mut scan, mut run, mut open) = (Scan::default(), Run::default(), Vec::<Open>::new());
    let mut skip = 0usize;
    for (event, range) in events.by_ref() {
        let in_text = matches!(event, Event::Text(_) | Event::SoftBreak);
        if !in_text || skip > 0 {
            run.flush(&mut scan.wikis);
        }
        if let Event::End(TagEnd::Link | TagEnd::Image) = event {
            if let Some(link) = open.pop() {
                let text_end = link
                    .text_end
                    .unwrap_or(link.start + if link.image { 2 } else { 1 });
                if link.inline {
                    let raw = body
                        .get(text_end..)
                        .filter(|rest| rest.starts_with("]("))
                        .and_then(|_| destination(body, text_end + 2));
                    scan.dests.push(Dest::new(&link.url, body, raw));
                }
            }
        }
        if let Some(parent) = open.last_mut() {
            parent.text_end = Some(parent.text_end.map_or(range.end, |e| e.max(range.end)));
        }
        match &event {
            Event::Start(Tag::CodeBlock(_)) => skip += 1,
            Event::End(TagEnd::CodeBlock | TagEnd::Image) => skip -= 1,
            Event::Start(Tag::Image {
                link_type,
                dest_url,
                ..
            })
            | Event::Start(Tag::Link {
                link_type,
                dest_url,
                ..
            }) => {
                let image = matches!(event, Event::Start(Tag::Image { .. }));
                skip += usize::from(image);
                open.push(Open {
                    inline: *link_type == LinkType::Inline,
                    url: dest_url.to_string(),
                    start: range.start,
                    image,
                    text_end: None,
                });
            }
            Event::Text(text) if skip == 0 => run.push(text, range, body),
            Event::SoftBreak if skip == 0 => run.push("\n", range, body),
            _ => {}
        }
    }
    run.flush(&mut scan.wikis);
    let mut definitions: Vec<_> = events
        .reference_definitions()
        .iter()
        .map(|(_, d)| d)
        .collect();
    definitions.sort_by_key(|d| d.span.start);
    for def in definitions {
        let raw = definition(body, def.span.clone());
        scan.dests.push(Dest::new(&def.dest, body, raw));
    }
    scan
}

#[cfg(test)]
mod tests {
    use super::*;

    fn files(notes: &[(&str, &str)], attachments: &[&str]) -> Files {
        Files {
            notes: notes
                .iter()
                .map(|(id, title)| (id.to_string(), title.to_string()))
                .collect(),
            attachments: attachments.iter().map(|p| p.to_string()).collect(),
        }
    }

    fn mv(from: &str, to: &str, folder: bool) -> Move {
        Move {
            from: from.into(),
            to: to.into(),
            kind: if folder { Kind::Folder } else { Kind::Note },
        }
    }

    /// The text of note `id` once `mv` is done in the vault `before`.
    fn moved(before: &Files, mv: &Move, title: Option<&str>, id: &str, raw: &str) -> Plan {
        let after = before.after(mv, title.map(str::to_string));
        Relink::new(mv, before, &after).plan(id, raw.as_bytes())
    }

    fn edited(plan: Plan) -> String {
        match plan {
            Plan::Edited { text, .. } => text,
            other => panic!("not edited: {other:?}"),
        }
    }

    #[test]
    fn a_note_move_rewrites_path_links_and_keeps_the_rest() {
        let before = files(&[("old/n", "n"), ("a", "A")], &[]);
        let m = mv("old/n", "new/n", false);
        let raw = "---\ntitle: A\n---\n[[old/n]] [[old/n|alias]] [[old/n#H]] [[old/n#^id]] \
                   ![[old/n]] [[ old/n.md | x ]] [x](../old/n.md) [y](old/n.md#top \"T\")\n\n[r]: old/n.md\n";
        let expected = "---\ntitle: A\n---\n[[new/n]] [[new/n|alias]] [[new/n#H]] [[new/n#^id]] \
                        ![[new/n]] [[ new/n.md | x ]] [x](../old/n.md) [y](new/n.md#top \"T\")\n\n[r]: new/n.md\n";
        assert_eq!(edited(moved(&before, &m, None, "a", raw)), expected);
        // `../old/n.md` from the root climbs above it: it never resolved, so it stays.
        match moved(&before, &m, None, "a", raw) {
            Plan::Edited { links, .. } => assert_eq!(links, 8),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn the_exact_path_rule_bites_where_the_index_would_still_find_the_basename() {
        // After the move the index still finds `[[old/n]]` by its basename `n`: not enough.
        let before = files(&[("old/n", "n")], &[]);
        let m = mv("old/n", "new/n", false);
        let after = before.after(&m, None);
        assert_eq!(
            World::new(&after).index("", "old/n"),
            Some(("new/n".into(), Way::Name))
        );
        assert_eq!(
            edited(moved(&before, &m, None, "x", "[[old/n]]")),
            "[[new/n]]"
        );
    }

    #[test]
    fn a_suffix_stays_while_unique_and_a_relative_link_stays_relative() {
        let before = files(
            &[
                ("foam/product/vision", "Vision"),
                ("foam/vision", "V"),
                ("foam/product/note", "N"),
                ("x", "X"),
            ],
            &[],
        );
        // The ending still names exactly one note: left as written, embed and heading too.
        let m = mv("foam/product/vision", "archive/product/vision", false);
        assert_eq!(
            moved(
                &before,
                &m,
                None,
                "x",
                "[[product/vision]] ![[product/vision#H]]"
            ),
            Plan::Same
        );
        // The ending no longer matches: the full path. The alias stays.
        let m = mv("foam/product/vision", "archive/vision", false);
        assert_eq!(
            edited(moved(
                &before,
                &m,
                None,
                "x",
                "[[product/vision|Vision]] ![[product/vision]]"
            )),
            "[[archive/vision|Vision]] ![[archive/vision]]"
        );
        // A second note ending the same way: the link to the one that did not move becomes its path.
        let before = files(
            &[("a/product/vision", "V"), ("b/other", "O"), ("x", "X")],
            &[],
        );
        let m = mv("b/other", "b/product/vision", false);
        assert_eq!(
            edited(moved(&before, &m, None, "x", "[[product/vision]]\n")),
            "[[a/product/vision]]\n"
        );
        // Relative, recomputed from the linking note; `!` and the heading stay.
        let before = files(&[("foam/vision", "V"), ("foam/product/note", "N")], &[]);
        let m = mv("foam/vision", "archive/vision", false);
        assert_eq!(
            edited(moved(
                &before,
                &m,
                None,
                "foam/product/note",
                "[[../vision#H]] ![[../vision]]"
            )),
            "[[../../archive/vision#H]] ![[../../archive/vision]]"
        );
        // The note holding the link moves; the target does not. Still relative.
        let m = mv("foam/product/note", "deep/note", false);
        assert_eq!(
            edited(moved(
                &before,
                &m,
                None,
                "foam/product/note",
                "[[../vision]]"
            )),
            "[[../foam/vision]]"
        );
        // Both move together (the folder): the same relative text still resolves.
        let before = files(&[("foam/vision", "V"), ("foam/product/note", "N")], &[]);
        let m = mv("foam", "docs/foam", true);
        assert_eq!(
            moved(&before, &m, None, "foam/product/note", "[[../vision]]"),
            Plan::Same
        );
    }

    #[test]
    fn bare_names_stay_while_unique_and_become_paths_when_ambiguous() {
        let before = files(&[("old/n", "n"), ("x", "X")], &[]);
        let m = mv("old/n", "new/n", false);
        assert_eq!(moved(&before, &m, None, "x", "[[n]] [[N]]\n"), Plan::Same);
        // The moved note now shares its basename with `other/n`: both bare links become paths.
        let before = files(&[("a/n", "n"), ("b/m", "m"), ("x", "X")], &[]);
        let m = mv("a/n", "c/m", false);
        assert_eq!(
            edited(moved(&before, &m, Some("m"), "x", "[[n]] and [[m]]\n")),
            "[[c/m]] and [[b/m]]\n"
        );
    }

    #[test]
    fn a_rename_rewrites_bare_names_and_links_only_the_spa_found() {
        let before = files(&[("n", "n"), ("t", "Title Of Note"), ("x", "X")], &[]);
        let m = mv("n", "m", false);
        assert_eq!(edited(moved(&before, &m, Some("m"), "x", "[[n]]")), "[[m]]");
        // Found by the SPA only (another case): the full path.
        assert_eq!(edited(moved(&before, &m, Some("m"), "x", "[[N]]")), "[[m]]");
        // A title link keeps working while the title stays.
        let m = mv("t", "f/t", false);
        assert_eq!(
            moved(&before, &m, None, "x", "[[Title Of Note]]"),
            Plan::Same
        );
        // A note titled by its file name loses that title in a rename.
        let before = files(&[("my note", "my note"), ("x", "X")], &[]);
        let m = mv("my note", "renamed", false);
        assert_eq!(
            edited(moved(&before, &m, Some("renamed"), "x", "[[My Note]]")),
            "[[renamed]]"
        );
    }

    #[test]
    fn the_spa_first_of_several_is_left_alone() {
        let before = files(&[("a/n", "Same"), ("b/m", "Same"), ("x", "X")], &[]);
        let m = mv("a/n", "c/n", false);
        assert_eq!(moved(&before, &m, None, "x", "[[same]]"), Plan::Same);
    }

    #[test]
    fn a_folder_move_rewrites_links_to_its_notes_and_files_and_inside_it() {
        let before = files(
            &[("p/a", "a"), ("p/sub/b", "b"), ("x", "X")],
            &["p/img.png", "p/doc one.pdf", "other.png"],
        );
        let m = mv("p", "q/p2", true);
        let raw = "[[p/a]] ![[p/img.png]] ![](p/img.png) [d](<p/doc one.pdf>) \
                   [e](p/doc%20one.pdf?x=1#page=2) [f](./p/sub/b.md) [[img.png]]\n";
        let expected = "[[q/p2/a]] ![[q/p2/img.png]] ![](q/p2/img.png) [d](<q/p2/doc one.pdf>) \
                        [e](q/p2/doc%20one.pdf?x=1#page=2) [f](./q/p2/sub/b.md) [[img.png]]\n";
        assert_eq!(edited(moved(&before, &m, None, "x", raw)), expected);
        // Inside the folder, relative links between its notes still hold; one leaving it is
        // rewritten from the note's new folder.
        let inner = "[up](../x.md) [b](sub/b.md) ![i](img.png) ![o](../other.png)\n";
        assert_eq!(
            edited(moved(&before, &m, None, "p/a", inner)),
            "[up](../../x.md) [b](sub/b.md) ![i](img.png) ![o](../../other.png)\n"
        );
    }

    #[test]
    fn a_file_move_rewrites_the_links_to_that_file_only() {
        let before = files(
            &[("projects/plan", "plan"), ("x", "X")],
            &["projects/attachments/a.png", "other/b.png"],
        );
        let file = |from: &str, to: &str| Move {
            from: from.into(),
            to: to.into(),
            kind: Kind::File,
        };
        let m = file("projects/attachments/a.png", "archive/attachments/a.png");
        assert_eq!(m.note("projects/attachments/a"), None);
        let raw = "---\ncover: attachments/a.png\n---\n![](attachments/a.png) [[a.png]] \
                   ![[projects/attachments/a.png]] [[b.png]]\n";
        assert_eq!(
            edited(moved(&before, &m, None, "projects/plan", raw)),
            "---\ncover: ../archive/attachments/a.png\n---\n![](../archive/attachments/a.png) \
             [[a.png]] ![[archive/attachments/a.png]] [[b.png]]\n"
        );
        // A rename onto a name another file has: both bare names become paths.
        let m = file("projects/attachments/a.png", "projects/attachments/b.png");
        assert_eq!(
            edited(moved(&before, &m, None, "x", "[[a.png]] [[b.png]]\n")),
            "[[projects/attachments/b.png]] [[other/b.png]]\n"
        );
    }

    #[test]
    fn links_in_code_and_unresolved_links_are_left() {
        let before = files(&[("old/n", "n"), ("x", "X")], &[]);
        let m = mv("old/n", "new/n", false);
        let raw = "`[[old/n]]`\n\n```\n[[old/n]]\n```\n\n[[gone/z]] [w](https://e.x/old/n.md)\n";
        assert_eq!(moved(&before, &m, None, "x", raw), Plan::Same);
    }

    #[test]
    fn crlf_bom_escapes_and_callouts_keep_every_other_byte() {
        let before = files(&[("old/n", "n"), ("x", "X")], &[]);
        let m = mv("old/n", "new/n", false);
        let raw =
            "\u{feff}# T\r\n\r\n> [!note] [[old/n]]\r\n> \\[[old/n]] see [a\\]b](old/n.md)\r\n";
        let text = edited(moved(&before, &m, None, "x", raw));
        assert_eq!(
            text,
            "\u{feff}# T\r\n\r\n> [!note] [[new/n]]\r\n> \\[[new/n]] see [a\\]b](new/n.md)\r\n"
        );
    }

    #[test]
    fn notes_that_cannot_be_rewritten_are_skipped() {
        let before = files(&[("old/n", "n"), ("x", "X")], &[]);
        let m = mv("old/n", "new/n", false);
        let skipped = |raw: &[u8]| {
            let after = before.after(&m, None);
            match Relink::new(&m, &before, &after).plan("x", raw) {
                Plan::Skipped(why) => why,
                other => panic!("{other:?}"),
            }
        };
        assert_eq!(skipped(b"[[old/n]] \xff"), "not-utf8");
        assert_eq!(skipped(b"---\na: [\n---\n[[old/n]]"), "bad-frontmatter");
        assert_eq!(
            skipped(b"---\nup: >\n  [[old/n]]\n---\nBody"),
            "frontmatter-style"
        );
        // An entity in the link: the parser reads it, the bytes do not say it.
        assert_eq!(skipped(b"[[old&#47;n]]"), "unread-link");
        // Nothing to rewrite: no reason to skip.
        let after = before.after(&m, None);
        let relink = Relink::new(&m, &before, &after);
        assert_eq!(relink.plan("x", b"\xff plain"), Plan::Same);
        assert_eq!(relink.plan("x", b"---\na: [\n---\nplain"), Plan::Same);
    }

    #[test]
    fn a_new_path_a_wikilink_cannot_hold_is_skipped_and_markdown_links_encode_it() {
        let before = files(&[("old/n", "n"), ("x", "X")], &[]);
        let m = mv("old/n", "C# notes/n", false);
        // `[[C# notes/n#H]]` would read as a link to `C`: never written.
        assert!(matches!(
            moved(&before, &m, None, "x", "[[old/n#H]] [x](old/n.md)\n"),
            Plan::Skipped("wikilink-chars")
        ));
        assert_eq!(
            edited(moved(
                &before,
                &m,
                None,
                "x",
                "[x](old/n.md) [y](<old/n.md>)\n"
            )),
            "[x](C%23%20notes/n.md) [y](<C%23 notes/n.md>)\n"
        );
        // A folder whose new name holds `#`: embeds skipped, angle destinations encoded.
        let before = files(&[("x", "X")], &["p/a b.pdf", "p/i.png"]);
        let m = mv("p", "q#1", true);
        assert!(matches!(
            moved(&before, &m, None, "x", "![[p/i.png]]\n"),
            Plan::Skipped(_)
        ));
        assert_eq!(
            edited(moved(
                &before,
                &m,
                None,
                "x",
                "[d](<p/a b.pdf>) ![i](p/i.png)\n"
            )),
            "[d](<q%231/a b.pdf>) ![i](q%231/i.png)\n"
        );
    }

    #[test]
    fn a_rewritten_link_that_would_find_another_item_is_skipped() {
        // Renamed `x.md`: `[[x.md]]` reads as `x` (its `.md` dropped), which is not the note.
        let before = files(&[("n", "n"), ("y", "Y")], &[]);
        let m = mv("n", "x.md", false);
        assert!(matches!(
            moved(&before, &m, Some("x.md"), "y", "[[n]]\n"),
            Plan::Skipped("lost-item")
        ));
    }

    #[test]
    fn frontmatter_values_are_patched_in_their_own_style() {
        let before = files(&[("old/n", "n"), ("x", "X")], &["old/a.png"]);
        let m = mv("old", "new", true);
        for (raw, expected) in [
            (
                "---\nup: \"[[old/n]]\"\n---\n",
                "---\nup: \"[[new/n]]\"\n---\n",
            ),
            (
                "---\nup: \"\\u00e9 [[old/n]]\"\n---\n",
                "---\nup: \"\\u00e9 [[new/n]]\"\n---\n",
            ),
            (
                "---\r\nup: '[[old/n]]'\r\nc: old/a.png\r\n---\r\n",
                "---\r\nup: '[[new/n]]'\r\nc: new/a.png\r\n---\r\n",
            ),
            (
                "---json\n{\"up\": \"[[old/n]]\"}\n---\n",
                "---json\n{\"up\": \"[[new/n]]\"}\n---\n",
            ),
        ] {
            assert_eq!(edited(moved(&before, &m, None, "x", raw)), expected);
        }
        // An anchored value another key repeats: patching it would change both.
        let raw = "---\na: &x \"[[old/n]]\"\nb: *x\n---\n";
        assert_eq!(
            moved(&before, &m, None, "x", raw),
            Plan::Skipped("read-back")
        );
        // A path keeps its own encoding: only the moved prefix changes.
        let before = files(&[("x", "X")], &["old/a b.png", "my old/c d.png", "e.png"]);
        let raw = "---\nc: old/a%20b.png\nd: old/a b.png\n---\n";
        assert_eq!(
            edited(moved(&before, &m, None, "x", raw)),
            "---\nc: new/a%20b.png\nd: new/a b.png\n---\n"
        );
        let m2 = mv("my old", "new dir", true);
        let raw = "---\nc: my%20old/c%20d.png\nd: ./my old/c d.png\n---\n";
        assert_eq!(
            edited(moved(&before, &m2, None, "x", raw)),
            "---\nc: new%20dir/c%20d.png\nd: ./new dir/c d.png\n---\n"
        );
        // Moving the note holding the path: the tail kept, `../` prefixed.
        let m3 = mv("x", "sub/x", false);
        let raw = "---\nc: old/a%20b.png\n---\n";
        assert_eq!(
            edited(moved(&before, &m3, None, "x", raw)),
            "---\nc: ../old/a%20b.png\n---\n"
        );
        let before = files(&[("old/n", "n"), ("x", "X")], &["old/a.png"]);
        // A folded block with no link to rewrite is no reason to skip.
        let raw = "---\na: >\n  [[n]]\nb: \"[[old/n]]\"\n---\n";
        assert_eq!(
            edited(moved(&before, &m, None, "x", raw)),
            "---\na: >\n  [[n]]\nb: \"[[new/n]]\"\n---\n"
        );
    }

    #[test]
    fn a_heading_title_holding_a_rewritten_link_reads_back() {
        let before = files(&[("old/n", "n"), ("x", "[[old/n]]")], &[]);
        let m = mv("old/n", "new/n", false);
        assert_eq!(
            edited(moved(&before, &m, None, "x", "# [[old/n]]\n")),
            "# [[new/n]]\n"
        );
    }

    #[test]
    fn markdown_links_read_where_the_parser_puts_them() {
        let scan = scan("[a *b*](x.md) ![](y.png \"t\") [c](<z w.md>)\n\n[r]:\n  q.md\n");
        let urls: Vec<_> = scan
            .dests
            .iter()
            .map(|d| (d.url.as_str(), d.path.is_some(), d.angle))
            .collect();
        assert_eq!(
            urls,
            [
                ("x.md", true, false),
                ("y.png", true, false),
                ("z w.md", true, true),
                ("q.md", true, false)
            ]
        );
    }

    /// `apps/web/app/utils/fixtures/wikilink-resolution.json`: the index's and the SPA's answers
    /// (`shell.test.ts` runs the SPA's on the same table).
    #[test]
    fn wikilinks_resolve_as_the_shared_table_says() {
        let table: Value = serde_json::from_str(include_str!(
            "../../../apps/web/app/utils/fixtures/wikilink-resolution.json"
        ))
        .unwrap();
        let notes: Vec<(String, String)> = table["notes"]
            .as_array()
            .unwrap()
            .iter()
            .map(|n| {
                (
                    n["id"].as_str().unwrap().into(),
                    n["title"].as_str().unwrap().into(),
                )
            })
            .collect();
        let vault = Files {
            notes,
            attachments: Vec::new(),
        };
        let world = World::new(&vault);
        for case in table["cases"].as_array().unwrap() {
            let target = case["target"].as_str().unwrap();
            let from = case.get("from").and_then(|v| v.as_str()).unwrap_or("");
            let index = world.index.resolve(from, target);
            // `resolveWikilink` (`shell.ts`): the first of several bare names or titles.
            let spa = world.shown(from, target, &vault);
            assert_eq!(index, case["index"].as_str(), "index: {}", case["case"]);
            assert_eq!(
                spa.as_deref(),
                case["spa"].as_str(),
                "spa: {}",
                case["case"]
            );
        }
    }

    /// `apps/web/app/utils/fixtures/attachment-resolution.json` (`attachments.test.ts` runs
    /// `resolveAttachment` on it).
    #[test]
    fn attachments_resolve_as_the_shared_table_says() {
        let table: Value = serde_json::from_str(include_str!(
            "../../../apps/web/app/utils/fixtures/attachment-resolution.json"
        ))
        .unwrap();
        let vault = Files {
            notes: Vec::new(),
            attachments: table["attachments"]
                .as_array()
                .unwrap()
                .iter()
                .map(|p| p.as_str().unwrap().to_string())
                .collect(),
        };
        let world = World::new(&vault);
        for case in table["cases"].as_array().unwrap() {
            let found = world.attachment(
                case["note"].as_str().unwrap(),
                case["target"].as_str().unwrap(),
                case["embed"].as_bool().unwrap(),
            );
            assert_eq!(
                found.map(|(path, _)| path).as_deref(),
                case["path"].as_str(),
                "{}",
                case["case"]
            );
        }
    }

    /// `apps/web/app/utils/fixtures/markdown-note-links.json` (`markdown-note.test.ts` runs
    /// `resolveMarkdownNote` on it): the destination the SPA click opens.
    #[test]
    fn markdown_note_links_resolve_as_the_shared_table_says() {
        let table: Value = serde_json::from_str(include_str!(
            "../../../apps/web/app/utils/fixtures/markdown-note-links.json"
        ))
        .unwrap();
        let vault = Files {
            notes: table["notes"]
                .as_array()
                .unwrap()
                .iter()
                .map(|id| (id.as_str().unwrap().to_string(), String::new()))
                .collect(),
            attachments: Vec::new(),
        };
        let world = World::new(&vault);
        for case in table["cases"].as_array().unwrap() {
            let found = markdown_note(
                &world,
                case["from"].as_str().unwrap(),
                case["url"].as_str().unwrap(),
            );
            let name = case["case"].as_str().unwrap();
            match case.get("id") {
                None => assert!(found.is_none(), "{name}"),
                Some(id) => {
                    let (path, found_id) = found.unwrap_or_else(|| panic!("{name}"));
                    assert_eq!(path, case["path"].as_str().unwrap(), "{name}");
                    assert_eq!(found_id.as_deref(), id.as_str(), "{name}");
                }
            }
        }
    }

    /// `apps/web/app/utils/fixtures/link-encoding.json` (`attachments.test.ts` runs
    /// `encodeLinkPath` on it).
    #[test]
    fn link_paths_encode_as_the_shared_table_says() {
        let table: Vec<Value> = serde_json::from_str(include_str!(
            "../../../apps/web/app/utils/fixtures/link-encoding.json"
        ))
        .unwrap();
        for case in table {
            let path = case["path"].as_str().unwrap();
            assert_eq!(
                encode_link_path(path),
                case["encoded"].as_str().unwrap(),
                "{path}"
            );
            assert_eq!(percent_decode(case["encoded"].as_str().unwrap()), path);
        }
    }
}
