//! Note parsing (PLAN-043 R2a), ported from `apps/web/server/vault/{parser,wikilinks,index}.ts`:
//! gray-matter frontmatter (js-yaml 3 scalar rules, except that a plain timestamp stays as
//! written: PRD-049 D15, `scripts/parity/README.md` difference 6), the note title,
//! `[[wikilinks]]`. `scripts/parity/` diffs the result against the Node server.

use std::collections::HashMap;
use std::ops::Range;

use pulldown_cmark::{Event, Options, Parser as Markdown, Tag, TagEnd};
use serde::Serialize;
use serde_json::{Map, Number, Value};
use yaml_rust2::parser::{Event as YamlEvent, Parser as YamlParser, Tag as YamlTag};
use yaml_rust2::scanner::TScalarStyle;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct WikiLink {
    pub target: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub alias: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ParsedNote {
    /// Usually an object; js-yaml lets a block be a list or a scalar, and Node keeps it.
    pub frontmatter: Value,
    /// Markdown body, frontmatter stripped.
    pub content: String,
    /// The frontmatter `title`, else a `# ` heading on the first non-blank line, trimmed;
    /// `None` when neither names the note (`title_or_file_name` adds the file name).
    pub title: Option<String>,
    pub links: Vec<WikiLink>,
    /// `#tags` of the body (PRD-044 decision 9), without `#`, in reading order, no repeat.
    pub tags: Vec<String>,
}

/// Parse one note file. An error means "skip this note", as the Node index does.
pub fn parse_note(raw: &str) -> Result<ParsedNote, String> {
    let (frontmatter, content, frontmatter_title) = split_frontmatter(raw)?;
    let (heading, links, tags) = scan_markdown(&content);
    // A first line that is a `# ` heading is the first heading: its text, with the whole
    // note as context (a footnote reference resolves).
    let title = frontmatter_title.or(heading.filter(|_| opens_with_h1(&content)));
    Ok(ParsedNote {
        frontmatter,
        content,
        title,
        links,
        tags,
    })
}

/// A note's displayed title (owner decision 2026-12-08): the parsed title, else the file
/// name without `.md`. `apps/web/app/utils/note-title.ts` mirrors the rule.
pub fn title_or_file_name(title: Option<String>, id: &str) -> String {
    title.unwrap_or_else(|| id.rsplit('/').next().unwrap_or(id).to_string())
}

/// A `title` that is a non-empty scalar, trimmed, as written in the YAML (`text`: a date
/// stays `2024-01-02`); a list, a map or null names nothing.
fn frontmatter_title(data: &Value, text: Option<String>) -> Option<String> {
    let text = match data.get("title")? {
        Value::String(s) => text.unwrap_or_else(|| s.clone()),
        v @ (Value::Number(_) | Value::Bool(_)) => text.unwrap_or_else(|| v.to_string()),
        _ => return None,
    };
    Some(text.trim().to_string()).filter(|t| !t.is_empty())
}

/// The first non-blank line is a level-1 ATX heading. Exactly `# `: a `##` heading, `#tag`,
/// a setext heading or a heading further down does not name the note.
fn opens_with_h1(content: &str) -> bool {
    content
        .lines()
        .find(|l| !l.trim().is_empty())
        .is_some_and(|l| l.starts_with("# "))
}

/// A frontmatter block's place in a file: the block text (after the `---` line's language,
/// before the closing `\n---`) and where the body starts, as byte ranges of the whole file.
struct Fence {
    language: String,
    block: Range<usize>,
    body: usize,
    closed: bool,
}

/// gray-matter 4 with default options: `---` fence (after a byte order mark), optional
/// language after it, closing `\n---`, one line ending dropped after it.
fn fence(raw: &str) -> Option<Fence> {
    let start = if raw.starts_with('\u{feff}') { 3 } else { 0 };
    let rest = raw[start..].strip_prefix("---")?;
    if rest.starts_with('-') {
        return None;
    }
    // gray-matter slices up to the first line ending; with none it drops the last char.
    let line_end = rest
        .find('\n')
        .map(|i| if rest[..i].ends_with('\r') { i - 1 } else { i });
    let language = match line_end {
        Some(i) => &rest[..i],
        None => &rest[..rest.char_indices().last().map_or(0, |(i, _)| i)],
    };
    let (language_name, skip) = if language.trim().is_empty() {
        ("yaml".to_string(), 0)
    } else {
        (language.trim().to_lowercase(), language.len())
    };
    let base = start + 3 + skip;
    Some(match raw[base..].find("\n---") {
        Some(i) => {
            let after = &raw[base + i + 4..];
            let after = after.strip_prefix('\r').unwrap_or(after);
            let after = after.strip_prefix('\n').unwrap_or(after);
            Fence {
                language: language_name,
                block: base..base + i,
                body: raw.len() - after.len(),
                closed: true,
            }
        }
        None => Fence {
            language: language_name,
            block: base..raw.len(),
            body: raw.len(),
            closed: false,
        },
    })
}

/// Where the Markdown body starts in a note file: after the frontmatter block, else after a
/// byte order mark.
pub(crate) fn body_start(raw: &str) -> usize {
    match fence(raw) {
        Some(fence) => fence.body,
        None if raw.starts_with('\u{feff}') => 3,
        None => 0,
    }
}

/// A note's frontmatter block (`fence`), as bytes of the file.
pub(crate) fn frontmatter_block(raw: &str) -> Option<Range<usize>> {
    fence(raw).map(|fence| fence.block)
}

/// A note's closed frontmatter as written, fences included, up to where the body starts (the
/// byte order mark left out); `""` without one. Markdown mode shows it (PRD-049 D17).
pub fn frontmatter_text(raw: &str) -> &str {
    match fence(raw) {
        Some(fence) if fence.closed => {
            let start = if raw.starts_with('\u{feff}') { 3 } else { 0 };
            &raw[start..fence.body]
        }
        _ => "",
    }
}

/// gray-matter's split (`fence`). Also the frontmatter title: an unclosed block has none
/// (gray-matter still reads it as frontmatter).
fn split_frontmatter(raw: &str) -> Result<(Value, String, Option<String>), String> {
    let empty = || Value::Object(Map::new());
    let Some(fence) = fence(raw) else {
        let raw = raw.strip_prefix('\u{feff}').unwrap_or(raw);
        return Ok((empty(), raw.to_string(), None));
    };
    let (block, content, closed) = (&raw[fence.block], &raw[fence.body..], fence.closed);
    let (data, title_text) = match fence.language.as_str() {
        "yaml" | "yml" => yaml_load(block)?,
        "json" => (
            serde_json::from_str(block).map_err(|e| e.to_string())?,
            None,
        ),
        // gray-matter `eval`s `---js` blocks: never run note content here.
        other => return Err(format!("unsupported frontmatter language \"{other}\"")),
    };
    // gray-matter turns a null/empty block into `{}`.
    let data = if data.is_null() { empty() } else { data };
    let title = closed
        .then(|| frontmatter_title(&data, title_text))
        .flatten();
    Ok((data, content.to_string(), title))
}

// --- YAML (js-yaml 3 DEFAULT_SAFE_SCHEMA as gray-matter uses it) -----------------------

/// Nesting cap: deeper frontmatter is refused (Node fails with a RangeError and skips it).
const MAX_DEPTH: usize = 128;
/// Node cap, aliases counted expanded: an alias bomb (billion laughs) is refused.
const MAX_NODES: usize = 100_000;

/// Size of a built value: (nodes, height).
type Shape = (usize, usize);

struct Frame {
    anchor: usize,
    value: Value,
    /// Pending mapping key.
    key: Option<String>,
    nodes: usize,
    child_height: usize,
}

/// Builds JSON from parser events, iteratively and within `MAX_DEPTH` / `MAX_NODES`. Unlike
/// a loaded tree, events keep the scalar style, so a quoted `"12"` stays a string while a
/// plain one becomes a number.
#[derive(Default)]
struct JsonBuilder {
    stack: Vec<Frame>,
    anchors: HashMap<usize, (Value, Shape)>,
    nodes: usize,
    documents: usize,
    root: Option<Value>,
    /// Source text of the top-level `title` scalar.
    title_text: Option<String>,
}

impl JsonBuilder {
    fn count(&mut self, nodes: usize) -> Result<(), String> {
        self.nodes += nodes;
        if self.nodes > MAX_NODES {
            return Err(format!("frontmatter has more than {MAX_NODES} nodes"));
        }
        Ok(())
    }

    fn push_value(&mut self, value: Value, anchor: usize, shape: Shape) -> Result<(), String> {
        if anchor > 0 {
            // The stored copy costs memory too: charge it before cloning.
            self.count(shape.0)?;
            self.anchors.insert(anchor, (value.clone(), shape));
        }
        let Some(frame) = self.stack.last_mut() else {
            self.root = Some(value);
            return Ok(());
        };
        frame.nodes += shape.0;
        frame.child_height = frame.child_height.max(shape.1);
        match &mut frame.value {
            Value::Array(items) => items.push(value),
            Value::Object(map) => match frame.key.take() {
                None => {
                    frame.key = Some(key_string(value).ok_or("unsupported complex mapping key")?)
                }
                Some(k) => {
                    if map.insert(k.clone(), value).is_some() {
                        return Err(format!("duplicated mapping key \"{k}\""));
                    }
                }
            },
            _ => unreachable!("only collections are pushed on the stack"),
        }
        Ok(())
    }

    fn open(&mut self, anchor: usize, value: Value) -> Result<(), String> {
        if self.stack.len() >= MAX_DEPTH {
            return Err(format!("frontmatter nests deeper than {MAX_DEPTH} levels"));
        }
        self.count(1)?;
        self.stack.push(Frame {
            anchor,
            value,
            key: None,
            nodes: 1,
            child_height: 0,
        });
        Ok(())
    }

    fn on_event(&mut self, event: YamlEvent) -> Result<(), String> {
        match event {
            YamlEvent::DocumentStart => self.documents += 1,
            YamlEvent::Scalar(text, style, anchor, tag) => {
                self.count(1)?;
                if let [frame] = self.stack.as_slice() {
                    if frame.value.is_object() && frame.key.as_deref() == Some("title") {
                        self.title_text = Some(text.clone());
                    }
                }
                let value = resolve_scalar(text, style, tag.as_ref())?;
                self.push_value(value, anchor, (1, 0))?;
            }
            YamlEvent::SequenceStart(anchor, _) => self.open(anchor, Value::Array(Vec::new()))?,
            YamlEvent::MappingStart(anchor, _) => self.open(anchor, Value::Object(Map::new()))?,
            YamlEvent::SequenceEnd | YamlEvent::MappingEnd => {
                if let Some(frame) = self.stack.pop() {
                    let shape = (frame.nodes, frame.child_height + 1);
                    self.push_value(frame.value, frame.anchor, shape)?;
                }
            }
            YamlEvent::Alias(id) => {
                let shape = self.anchors.get(&id).map_or((1, 0), |(_, shape)| *shape);
                // Checked before the copy: an expanded alias counts in full.
                if self.stack.len() + shape.1 > MAX_DEPTH {
                    return Err(format!("frontmatter nests deeper than {MAX_DEPTH} levels"));
                }
                self.count(shape.0)?;
                let value = self
                    .anchors
                    .get(&id)
                    .map_or(Value::Null, |(value, _)| value.clone());
                self.push_value(value, 0, shape)?;
            }
            _ => {}
        }
        Ok(())
    }
}

/// A mapping key as js-yaml names it: a scalar's JSON text (`null`, `true`, `1000`).
fn key_string(value: Value) -> Option<String> {
    match value {
        Value::String(k) => Some(k),
        Value::Null => Some("null".into()),
        Value::Bool(b) => Some(b.to_string()),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

fn yaml_to_json(text: &str) -> Result<Value, String> {
    yaml_load(text).map(|(value, _)| value)
}

/// The value and the source text of its top-level `title` scalar.
fn yaml_load(text: &str) -> Result<(Value, Option<String>), String> {
    let mut builder = JsonBuilder::default();
    // `Parser::load` recurses per nesting level (a deep block can overflow the stack):
    // pull events one by one instead.
    let mut parser = YamlParser::new_from_str(text);
    loop {
        let (event, _) = parser.next_token().map_err(|e| e.to_string())?;
        if event == YamlEvent::StreamEnd {
            break;
        }
        builder.on_event(event)?;
    }
    if builder.documents > 1 {
        return Err("expected a single document".into());
    }
    Ok((builder.root.unwrap_or(Value::Null), builder.title_text))
}

fn resolve_scalar(
    text: String,
    style: TScalarStyle,
    tag: Option<&YamlTag>,
) -> Result<Value, String> {
    if let Some(tag) = tag {
        if tag.handle != "tag:yaml.org,2002:" {
            return Err(format!("unknown tag !{}", tag.suffix));
        }
        if tag.suffix == "str" {
            return Ok(Value::String(text));
        }
    } else if style != TScalarStyle::Plain {
        return Ok(Value::String(text));
    }
    Ok(resolve_plain(text))
}

/// js-yaml 3 implicit types, first match wins: null, bool, int, float. A timestamp stays its
/// source text (PRD-049 D15), where js-yaml 3 gives a `Date`'s ISO string.
fn resolve_plain(text: String) -> Value {
    match text.as_str() {
        "" | "~" | "null" | "Null" | "NULL" => return Value::Null,
        "true" | "True" | "TRUE" => return Value::Bool(true),
        "false" | "False" | "FALSE" => return Value::Bool(false),
        _ => {}
    }
    if let Some(n) = yaml_int(&text).or_else(|| yaml_float(&text)) {
        return number(n);
    }
    Value::String(text)
}

/// JSON number as `JSON.stringify` would write it (NaN and infinities become null).
fn number(n: f64) -> Value {
    if n.fract() == 0.0 && n.abs() < 9_007_199_254_740_992.0 {
        return Value::Number(Number::from(n as i64));
    }
    Number::from_f64(n).map_or(Value::Null, Value::Number)
}

fn split_sign(text: &str) -> (f64, &str) {
    match text.as_bytes().first() {
        Some(b'-') => (-1.0, &text[1..]),
        Some(b'+') => (1.0, &text[1..]),
        _ => (1.0, text),
    }
}

/// Digits (underscores allowed, not last) all in `radix`.
fn radix_digits(digits: &str, radix: u32) -> Option<f64> {
    if digits.is_empty() || digits.ends_with('_') {
        return None;
    }
    let mut value = 0.0;
    let mut any = false;
    for c in digits.chars().filter(|&c| c != '_') {
        value = value * f64::from(radix) + f64::from(c.to_digit(radix)?);
        any = true;
    }
    any.then_some(value)
}

/// Base 60, summed from the last part up as js-yaml does (same float rounding).
fn sexagesimal(parts: &str, parse: impl Fn(&str) -> Option<f64>) -> Option<f64> {
    let (mut value, mut base) = (0.0, 1.0);
    for part in parts.rsplit(':') {
        value += parse(part)? * base;
        base *= 60.0;
    }
    Some(value)
}

/// `0`, `0b…`, `0x…`, `0…` (octal), decimal, or base 60 (`1:30`).
fn yaml_int(text: &str) -> Option<f64> {
    let (sign, body) = split_sign(text);
    if body == "0" {
        return Some(0.0);
    }
    if let Some(rest) = body.strip_prefix('0') {
        let value = if let Some(bin) = rest.strip_prefix('b') {
            radix_digits(bin, 2)
        } else if let Some(hex) = rest.strip_prefix('x') {
            radix_digits(hex, 16)
        } else {
            radix_digits(rest, 8)
        };
        return value.map(|v| sign * v);
    }
    if body.starts_with('_') {
        return None;
    }
    let (head, tail) = body.split_once(':').unwrap_or((body, ""));
    let head_value = radix_digits(head, 10)?;
    if tail.is_empty() {
        return (!body.ends_with(':')).then_some(sign * head_value);
    }
    // Every base-60 part is `[0-5]?[0-9]`.
    let base60 = tail.split(':').all(|p| {
        let b = p.as_bytes();
        match b {
            [d] => d.is_ascii_digit(),
            [h, d] => (b'0'..=b'5').contains(h) && d.is_ascii_digit(),
            _ => false,
        }
    });
    base60
        .then(|| sexagesimal(body, |p| radix_digits(p, 10)))
        .flatten()
        .map(|v| sign * v)
}

fn is_digits(s: &str, allow_underscore: bool) -> bool {
    s.bytes()
        .all(|b| b.is_ascii_digit() || (allow_underscore && b == b'_'))
}

/// js-yaml 3 `YAML_FLOAT_PATTERN`.
fn yaml_float(text: &str) -> Option<f64> {
    if text.ends_with('_') {
        return None;
    }
    let (sign, body) = split_sign(text);
    let unsigned = body.len() == text.len();
    match body {
        ".inf" | ".Inf" | ".INF" => return Some(sign * f64::INFINITY),
        ".nan" | ".NaN" | ".NAN" if unsigned => return Some(f64::NAN),
        _ => {}
    }
    let clean = |s: &str| s.replace('_', "");
    if body.contains(':') {
        // `[0-9][0-9_]*(:[0-5]?[0-9])+\.[0-9_]*`
        let (int_part, frac) = body.rsplit_once('.')?;
        let mut parts = int_part.split(':');
        let first = parts.next()?;
        let ok = first.as_bytes().first().is_some_and(u8::is_ascii_digit)
            && is_digits(first, true)
            && parts.all(|p| matches!(p.as_bytes(), [d] | [b'0'..=b'5', d] if d.is_ascii_digit()))
            && is_digits(frac, true);
        if !ok {
            return None;
        }
        return sexagesimal(&clean(body), |p| p.parse().ok()).map(|v| sign * v);
    }
    let (mantissa, exponent) = match body.find(['e', 'E']) {
        Some(i) => (&body[..i], Some(&body[i + 1..])),
        None => (body, None),
    };
    if let Some(exp) = exponent {
        let digits = exp.strip_prefix(['-', '+']).unwrap_or(exp);
        if digits.is_empty() || !is_digits(digits, false) {
            return None;
        }
    }
    let (int_part, frac) = match mantissa.split_once('.') {
        Some((i, f)) => (i, Some(f)),
        None => (mantissa, None),
    };
    let ok = if int_part.is_empty() {
        // `\.[0-9_]+`, unsigned only
        unsigned && frac.is_some_and(|f| !f.is_empty() && is_digits(f, true))
    } else {
        (int_part == "0" || (!int_part.starts_with(['0', '_']) && is_digits(int_part, true)))
            && frac.is_none_or(|f| is_digits(f, true))
    };
    if !ok {
        return None;
    }
    let cleaned = clean(mantissa);
    let cleaned = if cleaned.starts_with('.') {
        format!("0{cleaned}")
    } else {
        cleaned
    };
    let cleaned = cleaned.strip_suffix('.').unwrap_or(&cleaned).to_string();
    let value: f64 = match exponent {
        Some(exp) => format!("{cleaned}e{exp}").parse().ok()?,
        None => cleaned.parse().ok()?,
    };
    Some(sign * value)
}

// --- Markdown ---------------------------------------------------------------------------

/// Markdown with the GFM extensions remark-gfm enables (autolink literals aside).
pub(crate) fn markdown_options() -> Options {
    Options::ENABLE_TABLES
        | Options::ENABLE_STRIKETHROUGH
        | Options::ENABLE_TASKLISTS
        | Options::ENABLE_FOOTNOTES
}

/// First heading text (mdast `toString`: text, code, inline HTML, image alt), the
/// wikilinks found in text runs (an mdast `text` node = adjacent text + soft breaks), and
/// the body `#tags` of those runs outside headings and link text (`extract_tags`).
fn scan_markdown(content: &str) -> (Option<String>, Vec<WikiLink>, Vec<String>) {
    let mut title: Option<String> = None;
    let mut heading: Option<String> = None;
    let mut links = Vec::new();
    let mut tags = Vec::new();
    let mut run = String::new();
    // Code blocks and image alts are not mdast text nodes.
    let mut skip_depth = 0usize;
    // A heading or a link's text holds no tag (card ui-redesign-inline-tags, D1.1).
    let mut no_tags_depth = 0usize;

    for event in Markdown::new_ext(content, markdown_options()) {
        let in_text = matches!(event, Event::Text(_) | Event::SoftBreak);
        if !in_text || skip_depth > 0 {
            extract_wikilinks(&run, &mut links);
            if no_tags_depth == 0 {
                extract_tags(&run, &mut tags);
            }
            run.clear();
        }
        match &event {
            Event::Start(Tag::Heading { .. }) if title.is_none() && heading.is_none() => {
                heading = Some(String::new());
            }
            Event::End(TagEnd::Heading(_)) => {
                if let Some(text) = heading.take() {
                    title = Some(text);
                }
            }
            Event::Start(Tag::CodeBlock(_) | Tag::Image { .. }) => skip_depth += 1,
            Event::End(TagEnd::CodeBlock | TagEnd::Image) => skip_depth -= 1,
            _ => {}
        }
        match &event {
            Event::Start(Tag::Heading { .. } | Tag::Link { .. }) => no_tags_depth += 1,
            Event::End(TagEnd::Heading(_) | TagEnd::Link) => no_tags_depth -= 1,
            _ => {}
        }
        if let Some(text) = heading.as_mut() {
            match &event {
                Event::Text(t) | Event::Code(t) | Event::InlineHtml(t) | Event::Html(t) => {
                    text.push_str(t)
                }
                Event::SoftBreak => text.push('\n'),
                _ => {}
            }
        }
        if skip_depth == 0 {
            match &event {
                Event::Text(t) => run.push_str(t),
                Event::SoftBreak => run.push('\n'),
                _ => {}
            }
        }
    }
    extract_wikilinks(&run, &mut links);
    extract_tags(&run, &mut tags);
    let title = title
        .map(|t| t.trim().to_string())
        .filter(|t| !t.is_empty());
    (title, links, tags)
}

/// The editor chips' rule (`packages/editor-blocks/src/inline-dom.ts` `TAG_RE`,
/// `/(^|\p{White_Space})#([\p{Alphabetic}\p{N}_/-]+)/gu`) over one text run, outside its
/// wikilinks; new tags only. Shared cases: `apps/web/app/utils/fixtures/inline-tags.json`.
fn extract_tags(text: &str, out: &mut Vec<String>) {
    let tag_char = |c: char| c.is_alphabetic() || c.is_numeric() || matches!(c, '_' | '/' | '-');
    let wikilinks: Vec<(usize, usize)> = wikilink_spans(text)
        .into_iter()
        .map(|(start, target_end, alias_end)| (start, alias_end.unwrap_or(target_end) + 2))
        .collect();
    let mut prev: Option<char> = None;
    for (i, c) in text.char_indices() {
        let starts = prev.is_none_or(char::is_whitespace);
        prev = Some(c);
        if c != '#' || !starts || wikilinks.iter().any(|&(s, e)| (s..e).contains(&i)) {
            continue;
        }
        let rest = &text[i + 1..];
        let tag = &rest[..rest.find(|c| !tag_char(c)).unwrap_or(rest.len())];
        if !tag.is_empty() && !out.iter().any(|t| t == tag) {
            out.push(tag.to_string());
        }
    }
}

/// `/\[\[([^[\]|]+)(?:\|([^[\]]+))?\]\]/g` over one text run.
pub(crate) fn extract_wikilinks(text: &str, out: &mut Vec<WikiLink>) {
    for (start, target_end, alias_end) in wikilink_spans(text) {
        out.push(WikiLink {
            target: text[start + 2..target_end].trim().to_string(),
            alias: alias_end.map(|a| text[target_end + 1..a].trim().to_string()),
        });
    }
}

/// Each wikilink of a text run (the regex above): its `[[` offset, where its target ends (at
/// `|` or `]]`), and where its alias ends.
pub(crate) fn wikilink_spans(text: &str) -> Vec<(usize, usize, Option<usize>)> {
    let mut out = Vec::new();
    let bytes = text.as_bytes();
    let take = |from: usize, stop: &[u8]| {
        bytes[from..]
            .iter()
            .position(|b| stop.contains(b))
            .map_or(bytes.len(), |n| from + n)
    };
    let mut i = 0;
    while let Some(found) = text[i..].find("[[") {
        let start = i + found;
        let target_end = take(start + 2, b"[]|");
        let mut matched = None;
        if target_end > start + 2 {
            if bytes.get(target_end) == Some(&b'|') {
                let alias_end = take(target_end + 1, b"[]");
                if alias_end > target_end + 1 && text[alias_end..].starts_with("]]") {
                    matched = Some((target_end, Some(alias_end), alias_end + 2));
                }
            } else if text[target_end..].starts_with("]]") {
                matched = Some((target_end, None, target_end + 2));
            }
        }
        match matched {
            Some((target_end, alias_end, end)) => {
                out.push((start, target_end, alias_end));
                i = end;
            }
            None => i = start + 1,
        }
    }
    out
}

// --- Writing (PLAN-043 R4a) ---------------------------------------------------------------

/// `serializeNoteFile` of `apps/web/server/vault/parser.ts` (gray-matter `stringify`): the
/// body as is without frontmatter, else a YAML block and the body with a final line ending.
/// Block style like js-yaml; a scalar that would not read back as the same value is
/// JSON-quoted (valid YAML; js-yaml single-quotes it).
pub fn serialize_note_file(content: &str, frontmatter: &Map<String, Value>) -> String {
    if frontmatter.is_empty() {
        return content.to_string();
    }
    let yaml = yaml_node(&Value::Object(frontmatter.clone()), 0);
    let newline = if content.ends_with('\n') { "" } else { "\n" };
    format!("---\n{}\n---\n{content}{newline}", &yaml[1..])
}

/// A save to an existing note (`raw`) that keeps its frontmatter block as written: as is when
/// `frontmatter` is what the block reads as (`None`: keep it), else with only the lines of the
/// top-level keys that changed rewritten (a removed key's lines go, a new key goes after the
/// last one); comments, quoting, `1e3` or dates of the other keys stay. The body is written
/// as given. `Err(None)`: no block to keep (none, or every property removed); `Err(Some(why))`:
/// a block that cannot be kept, which the caller writes anew (`serialize_note_file`).
pub fn patch_note_file(
    raw: &str,
    content: &str,
    frontmatter: Option<&Map<String, Value>>,
) -> Result<String, Option<&'static str>> {
    let fence = fence(raw).ok_or(None)?;
    if !fence.closed {
        return Err(Some("its frontmatter block is not closed"));
    }
    let Ok(Value::Object(old)) = parse_note(raw).map(|note| note.frontmatter) else {
        return Err(Some("its frontmatter is not a mapping that parses"));
    };
    let target = frontmatter.unwrap_or(&old);
    let block = &raw[fence.block.clone()];
    let block = if *target == old {
        block.to_string()
    } else if target.is_empty() {
        return Err(None);
    } else if matches!(fence.language.as_str(), "yaml" | "yml") {
        patch_yaml_block(block, &old, target).map_err(Some)?
    } else {
        return Err(Some("a changed JSON frontmatter is written anew"));
    };
    Ok(format!(
        "{}{block}{}{content}",
        &raw[..fence.block.start],
        &raw[fence.block.end..fence.body]
    ))
}

/// The block with the lines of the changed keys rewritten, if it reads back as `target`.
fn patch_yaml_block(
    block: &str,
    old: &Map<String, Value>,
    target: &Map<String, Value>,
) -> Result<String, &'static str> {
    let not_patchable = "its frontmatter is not a block mapping with its keys at column 0";
    let keys = top_level_keys(block).ok_or(not_patchable)?;
    if keys.len() != old.len() || keys.iter().any(|(key, ..)| !old.contains_key(key)) {
        return Err(not_patchable);
    }
    // Untouched lines keep their `\r`; written ones get it in a CRLF block.
    let lines: Vec<&str> = block.split('\n').collect();
    let cr = if block.contains("\r\n") { "\r" } else { "" };
    // A changed key keeps its list's style and its trailing comment (card
    // note-frontmatter-patch-style); a new key has neither.
    let render = |key: &str, value: &Value, seq: Option<&Seq>, comment: &str| -> Vec<String> {
        let node = match (value, seq) {
            (Value::Array(items), Some(Seq::Flow))
                if items
                    .iter()
                    .all(|item| !item.is_array() && !item.is_object()) =>
            {
                let items: Vec<String> = items.iter().map(flow_scalar).collect();
                format!(" [{}]", items.join(", "))
            }
            (Value::Array(_), Some(Seq::Block(indent))) => yaml_node(value, *indent),
            _ => yaml_node(value, 2),
        };
        format!("{}:{node}", yaml_scalar(key, true))
            .split('\n')
            .enumerate()
            .map(|(i, line)| match i {
                0 => format!("{line}{comment}{cr}"),
                _ => format!("{line}{cr}"),
            })
            .collect()
    };
    let mut out: Vec<String> = Vec::new();
    let mut next = 0;
    for (i, (key, start, seq)) in keys.iter().enumerate() {
        // A key's lines run to the next key, less the blank and comment lines (indented or
        // not) before it: an edit of the key keeps them.
        let mut end = keys.get(i + 1).map_or(lines.len(), |(_, line, _)| *line);
        while end > start + 1 && {
            let line = lines[end - 1].trim();
            line.is_empty() || line.starts_with('#')
        } {
            end -= 1;
        }
        out.extend(lines[next..*start].iter().map(|line| line.to_string()));
        match target.get(key) {
            None => {}
            Some(value) if old.get(key) == Some(value) => {
                out.extend(lines[*start..end].iter().map(|line| line.to_string()))
            }
            Some(value) => {
                let comment = trailing_comment(&lines[*start..end]).unwrap_or_default();
                out.extend(render(key, value, seq.as_ref(), comment))
            }
        }
        next = end;
    }
    if keys.is_empty() {
        out.extend(lines.iter().map(|line| line.to_string()));
        next = lines.len();
    }
    for (key, value) in target.iter().filter(|(key, _)| !old.contains_key(*key)) {
        out.extend(render(key, value, None, ""));
    }
    out.extend(lines[next..].iter().map(|line| line.to_string()));
    let patched = out.join("\n");
    if yaml_to_json(&patched).ok() != Some(Value::Object(target.clone())) {
        return Err("the patched frontmatter would not read back (an anchor or an alias?)");
    }
    Ok(patched)
}

/// How a key's list value is written: `[a, b]`, or one `-` per line at this column.
#[derive(Debug, PartialEq)]
enum Seq {
    Flow,
    Block(usize),
}

/// The `# …` after the first line of a key's `lines` (with the spaces before it, without a
/// `\r`): the first `#` after a space whose removal leaves the value as it reads. Each candidate
/// is a re-parse under the vault lock, so a long key or one with many ` #` keeps no comment.
fn trailing_comment<'a>(lines: &[&'a str]) -> Option<&'a str> {
    const MAX_BYTES: usize = 16 * 1024;
    const MAX_TRIES: usize = 8;
    if lines.iter().map(|line| line.len() + 1).sum::<usize>() > MAX_BYTES {
        return None;
    }
    let first = lines.first()?.trim_end_matches('\r');
    let rest = lines[1..].join("\n");
    let whole = yaml_to_json(&lines.join("\n")).ok()?;
    first
        .match_indices('#')
        .map(|(at, _)| at)
        .filter(|at| first[..*at].ends_with([' ', '\t']))
        .take(MAX_TRIES)
        .find(|at| yaml_to_json(&format!("{}\n{rest}", &first[..*at])).ok() == Some(whole.clone()))
        .map(|at| &first[first[..at].trim_end().len()..])
}

/// A scalar inside `[…]`: plain when it reads back there as the same value, else JSON text.
fn flow_scalar(item: &Value) -> String {
    let Value::String(text) = item else {
        return item.to_string();
    };
    let expected = Value::Object(Map::from_iter([(
        "k".into(),
        Value::from(vec![text.clone()]),
    )]));
    if yaml_scalar(text, false) == *text && yaml_to_json(&format!("k: [{text}]")) == Ok(expected) {
        text.clone()
    } else {
        item.to_string()
    }
}

/// The top-level keys of a block mapping, the line each starts on (0-based in `block`) and
/// the style of its value when a list; `None` for anything else (a list, a flow mapping, a
/// complex key) or a key not at column 0.
fn top_level_keys(block: &str) -> Option<Vec<(String, usize, Option<Seq>)>> {
    let lines: Vec<&str> = block.split('\n').collect();
    let mut parser = YamlParser::new_from_str(block);
    let mut keys = Vec::new();
    let (mut depth, mut is_key) = (0usize, true);
    loop {
        let (event, mark) = parser.next_token().ok()?;
        match event {
            YamlEvent::StreamEnd => return Some(keys),
            YamlEvent::MappingStart(..) if depth == 0 => depth = 1,
            YamlEvent::MappingStart(..) | YamlEvent::SequenceStart(..) => {
                if depth == 0 || (depth == 1 && is_key) {
                    return None;
                }
                if depth == 1 && matches!(event, YamlEvent::SequenceStart(..)) {
                    // A block list's mark is on its first `-` line, not always at the dash.
                    let line = lines.get(mark.line().checked_sub(1)?)?;
                    let dash = line.len() - line.trim_start_matches(' ').len();
                    keys.last_mut()?.2 = match line.chars().nth(mark.col()) {
                        Some('[') => Some(Seq::Flow),
                        _ if line[dash..].starts_with('-') => Some(Seq::Block(dash)),
                        _ => None,
                    };
                }
                depth += 1;
            }
            YamlEvent::MappingEnd | YamlEvent::SequenceEnd => {
                depth = depth.checked_sub(1)?;
                is_key |= depth == 1;
            }
            YamlEvent::Scalar(text, style, _, tag) if depth == 1 => {
                if is_key {
                    if mark.col() != 0 {
                        return None;
                    }
                    let key = key_string(resolve_scalar(text, style, tag.as_ref()).ok()?)?;
                    keys.push((key, mark.line().checked_sub(1)?, None));
                }
                is_key = !is_key;
            }
            YamlEvent::Alias(_) if depth == 1 => {
                if is_key {
                    return None;
                }
                is_key = true;
            }
            YamlEvent::Scalar(..) | YamlEvent::Alias(_) if depth == 0 => return None,
            _ => {}
        }
    }
}

/// `value` after `key:` or `-`: a scalar on the same line, or a block on the next lines
/// at `indent`.
fn yaml_node(value: &Value, indent: usize) -> String {
    let pad = " ".repeat(indent);
    match value {
        Value::Array(items) if !items.is_empty() => items
            .iter()
            .map(|item| {
                let node = yaml_node(item, indent + 2);
                // A nested block starts on the dash's line: `- a: 1`, `- - x`.
                match node.strip_prefix(&format!("\n{pad}  ")) {
                    Some(rest) => format!("\n{pad}- {rest}"),
                    None => format!("\n{pad}-{node}"),
                }
            })
            .collect(),
        Value::Object(map) if !map.is_empty() => map
            .iter()
            .map(|(key, v)| {
                format!(
                    "\n{pad}{}:{}",
                    yaml_scalar(key, true),
                    yaml_node(v, indent + 2)
                )
            })
            .collect(),
        Value::Array(_) => " []".into(),
        Value::Object(_) => " {}".into(),
        Value::String(s) => format!(" {}", yaml_scalar(s, false)),
        // null, booleans and numbers: the JSON text is the YAML text.
        other => format!(" {other}"),
    }
}

/// Plain when it reads back (as a key or a value) as the same string, else JSON-quoted.
fn yaml_scalar(text: &str, key: bool) -> String {
    let (probe, name, value) = if key {
        (format!("{text}: 0"), text, Value::from(0))
    } else {
        (format!("k: {text}"), "k", Value::from(text))
    };
    let expected = Value::Object(Map::from_iter([(name.to_string(), value)]));
    if !text.is_empty() && !text.contains(['\n', '\r']) && yaml_to_json(&probe) == Ok(expected) {
        text.to_string()
    } else {
        Value::String(text.to_string()).to_string()
    }
}

// --- Frontmatter values in place (ADR-028 § 3, card M1c) ---------------------------------------

/// One step to a value inside the frontmatter: a mapping key or a list index.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Step {
    Key(String),
    Index(usize),
}

/// A string value of a frontmatter block (never a key), as written.
#[derive(Debug)]
pub(crate) struct YamlString {
    pub path: Vec<Step>,
    pub value: String,
    pub style: TScalarStyle,
    /// Its first byte in the block: the opening quote, a block scalar's first content line.
    pub at: usize,
    /// Inside a flow collection (`[…]`, `{…}`).
    pub flow: bool,
}

struct Level {
    /// A mapping's pending key (`None`: the next scalar is a key), or a list's next index.
    key: Option<Option<String>>,
    index: usize,
    flow: bool,
}

impl Level {
    /// Where the next value of this collection goes.
    fn step(&self) -> Step {
        match &self.key {
            Some(key) => Step::Key(key.clone().unwrap_or_default()),
            None => Step::Index(self.index),
        }
    }

    fn done(&mut self) {
        match &mut self.key {
            Some(key) => *key = None,
            None => self.index += 1,
        }
    }

    fn wants_key(&self) -> bool {
        matches!(self.key, Some(None))
    }
}

/// Every string value of a frontmatter block, in document order, with where it is written;
/// `None` when the block does not parse.
pub(crate) fn yaml_strings(block: &str) -> Option<Vec<YamlString>> {
    let starts: Vec<usize> = std::iter::once(0)
        .chain(block.match_indices('\n').map(|(i, _)| i + 1))
        .collect();
    // A mark is a line (from 1) and a column in characters.
    let byte = |line: usize, col: usize| -> Option<usize> {
        let start = *starts.get(line.checked_sub(1)?)?;
        let line = &block[start..];
        let col = line.char_indices().nth(col).map_or(line.len(), |(i, _)| i);
        Some(start + col)
    };
    let mut parser = YamlParser::new_from_str(block);
    let (mut levels, mut path, mut out) = (Vec::<Level>::new(), Vec::new(), Vec::new());
    loop {
        let (event, mark) = parser.next_token().ok()?;
        let at = || byte(mark.line(), mark.col());
        match event {
            YamlEvent::StreamEnd => return Some(out),
            YamlEvent::Scalar(text, style, _, tag) => {
                let value = resolve_scalar(text, style, tag.as_ref()).ok()?;
                match levels.last_mut() {
                    Some(level) if level.wants_key() => {
                        level.key = Some(Some(key_string(value).unwrap_or_default()));
                        continue;
                    }
                    _ => {}
                }
                if let Value::String(value) = value {
                    let mut path = path.clone();
                    path.extend(levels.last().map(Level::step));
                    out.push(YamlString {
                        path,
                        value,
                        style,
                        at: at()?,
                        flow: levels.last().is_some_and(|l| l.flow),
                    });
                }
                levels.last_mut().map(Level::done);
            }
            YamlEvent::Alias(_) => match levels.last_mut() {
                Some(level) if level.wants_key() => level.key = Some(Some(String::new())),
                level => _ = level.map(Level::done),
            },
            YamlEvent::MappingStart(..) | YamlEvent::SequenceStart(..) => {
                if let Some(parent) = levels.last() {
                    path.push(parent.step());
                }
                let flow = levels.last().is_some_and(|l| l.flow)
                    || at().is_some_and(|at| block[at..].starts_with(['[', '{']));
                let map = matches!(event, YamlEvent::MappingStart(..));
                levels.push(Level {
                    key: map.then_some(None),
                    index: 0,
                    flow,
                });
            }
            YamlEvent::MappingEnd | YamlEvent::SequenceEnd => {
                levels.pop();
                if let Some(parent) = levels.last_mut() {
                    path.pop();
                    parent.done();
                }
            }
            _ => {}
        }
    }
}

/// The text of a string value as written in its block, in pieces: each decoded piece with the
/// bytes it comes from (a newline of a block scalar: none). `None` when it is not written on one
/// line (a quoted or plain value folded over lines), is a folded block (`>`), or does not read
/// back as `value`.
pub(crate) fn scalar_pieces(block: &str, s: &YamlString) -> Option<Vec<(String, Range<usize>)>> {
    let mut pieces: Vec<(String, Range<usize>)> = Vec::new();
    let rest = &block[s.at..];
    match s.style {
        TScalarStyle::Plain => {
            rest.starts_with(&s.value)
                .then(|| pieces.push((s.value.clone(), s.at..s.at + s.value.len())))?;
        }
        TScalarStyle::SingleQuoted | TScalarStyle::DoubleQuoted => {
            let quote = rest.chars().next()?;
            let mut chars = rest.char_indices().skip(1).peekable();
            loop {
                let (i, c) = chars.next()?;
                let from = s.at + i;
                let (text, len) = match c {
                    '\n' | '\r' => return None,
                    '\'' if quote == '\'' && chars.peek().is_some_and(|(_, n)| *n == '\'') => {
                        chars.next();
                        ("'".to_string(), 2)
                    }
                    c if c == quote => break,
                    '\\' if quote == '"' => {
                        let (_, e) = chars.next()?;
                        let hex = match e {
                            'x' => 2,
                            'u' => 4,
                            'U' => 8,
                            _ => 0,
                        };
                        let decoded = match hex {
                            0 => yaml_escape(e)?.to_string(),
                            n => {
                                let digits: String = (0..n)
                                    .filter_map(|_| chars.next())
                                    .map(|(_, d)| d)
                                    .collect();
                                char::from_u32(u32::from_str_radix(&digits, 16).ok()?)?.to_string()
                            }
                        };
                        (decoded, 2 + hex)
                    }
                    c => (c.to_string(), c.len_utf8()),
                };
                pieces.push((text, from..from + len));
            }
        }
        TScalarStyle::Literal => {
            // The mark is the first content line at the block's indentation; leading blank
            // lines are in the value already.
            let line_start = block[..s.at].rfind('\n').map_or(0, |i| i + 1);
            let indent = s.at - line_start;
            let lead = s.value.len() - s.value.trim_start_matches('\n').len();
            let mut lines = Vec::new();
            let mut next = line_start;
            for line in block[line_start..].split('\n') {
                lines.push(next);
                next += line.len() + 1;
            }
            for (k, text) in s.value.split('\n').enumerate() {
                if k > 0 {
                    pieces.push(("\n".into(), 0..0));
                }
                if k < lead || text.is_empty() {
                    continue;
                }
                let start = lines.get(k - lead)? + indent;
                block
                    .get(start..start + text.len())
                    .filter(|t| *t == text)?;
                pieces.push((text.to_string(), start..start + text.len()));
            }
        }
        _ => return None,
    }
    (pieces.iter().map(|(t, _)| t.as_str()).collect::<String>() == s.value).then_some(pieces)
}

/// A double-quoted scalar's one-character escape (`\n`, `\"`, …).
fn yaml_escape(c: char) -> Option<char> {
    Some(match c {
        '0' => '\0',
        'a' => '\x07',
        'b' => '\x08',
        't' | '\t' => '\t',
        'n' => '\n',
        'v' => '\x0b',
        'f' => '\x0c',
        'r' => '\r',
        'e' => '\x1b',
        'N' => '\u{85}',
        '_' => '\u{a0}',
        'L' => '\u{2028}',
        'P' => '\u{2029}',
        ' ' | '"' | '/' | '\\' => c,
        _ => return None,
    })
}

/// `text` as written inside a scalar of `style` (between its quotes, on a block's line); `None`
/// when that style cannot hold it as is (a control character, a folded block).
pub(crate) fn in_style(text: &str, style: TScalarStyle) -> Option<String> {
    if text.contains(char::is_control) {
        return None;
    }
    match style {
        TScalarStyle::Plain | TScalarStyle::Literal => Some(text.to_string()),
        TScalarStyle::SingleQuoted => Some(text.replace('\'', "''")),
        TScalarStyle::DoubleQuoted => Some(text.replace('\\', "\\\\").replace('"', "\\\"")),
        _ => None,
    }
}

/// Whether `text` written as a plain scalar reads back as that string (no `: `, ` #`, leading
/// indicator; no `,` `[` `]` `{` `}` inside a flow collection).
pub(crate) fn plain_holds(text: &str, flow: bool) -> bool {
    yaml_scalar(text, false) == text && !(flow && text.contains([',', '[', ']', '{', '}']))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn serialized_frontmatter_reads_back_the_same() {
        assert_eq!(serialize_note_file("Body", &Map::new()), "Body");
        let fm = json!({
            "title": "Home",
            "tags": ["a", "b c"],
            "empty": [],
            "nested": { "x": 1, "list": [{ "k": "v", "n": null }, ["deep"]] },
            "quoted": ["true", "12", "2024-01-01", "a: b", "a #b", " pad", "- x", "[x]", "'q'", "*a", "x\ny", ""],
            "true": false,
            "num": 1.5,
        });
        let raw = serialize_note_file("# Home\n", fm.as_object().unwrap());
        assert!(
            raw.starts_with("---\ntitle: Home\ntags:\n  - a\n  - b c\nempty: []\n"),
            "{raw}"
        );
        assert!(
            raw.contains("\n  list:\n    - k: v\n      n: null\n    - - deep\n"),
            "{raw}"
        );
        assert!(raw.ends_with("\n---\n# Home\n"), "{raw}");
        let note = parse_note(&raw).unwrap();
        assert_eq!(note.frontmatter, fm);
        assert_eq!(note.content, "# Home\n");
        // gray-matter adds the final line ending after a frontmatter block.
        assert_eq!(
            serialize_note_file("x", fm.as_object().unwrap())
                .chars()
                .last(),
            Some('\n')
        );
    }

    fn fm(raw: &str) -> Value {
        parse_note(raw).unwrap().frontmatter
    }

    #[test]
    fn frontmatter_follows_gray_matter() {
        let note = parse_note("\u{feff}---\ntitle: Home\n---\n\nBody").unwrap();
        assert_eq!(note.frontmatter, json!({ "title": "Home" }));
        assert_eq!(note.content, "\nBody");
        assert_eq!(parse_note("---\nx: 1\n---").unwrap().content, "");
        assert_eq!(parse_note("---\r\nx: 1\r\n---\r\nB").unwrap().content, "B");
        assert_eq!(fm("----\nx: 1\n---\n"), json!({}));
        assert_eq!(fm("no fence"), json!({}));
        assert_eq!(fm("---\n# only a comment\n---\nz"), json!({}));
        assert_eq!(fm("---\n~\n---\nz"), json!({}));
        assert_eq!(fm("---\n- a\n- b\n---\nz"), json!(["a", "b"]));
        assert_eq!(fm("---json\n{\"a\": 1}\n---\n"), json!({ "a": 1 }));
        assert!(parse_note("---js\n({ a: 1 })\n---\n").is_err());
        assert!(parse_note("---\na: 1\na: 2\n---\n").is_err());
        assert!(parse_note("---\na: [\n---\n").is_err());
        assert!(parse_note("---\na: !custom x\n---\n").is_err());
    }

    /// A recursion bug aborts the whole process on a small stack instead of failing a test.
    fn on_small_stack<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> T {
        std::thread::Builder::new()
            .stack_size(256 * 1024)
            .spawn(f)
            .unwrap()
            .join()
            .unwrap()
    }

    #[test]
    fn deep_frontmatter_is_refused_without_overflowing() {
        on_small_stack(|| {
            let block = format!("---\n{}1\n---\n# T", "- ".repeat(5000));
            assert!(parse_note(&block).unwrap_err().contains("deeper than 128"));
            let flow = format!("---\nx: {}{}\n---\n", "[".repeat(5000), "]".repeat(5000));
            assert!(parse_note(&flow).is_err());
            let fine = format!("---\n{}1\n---\n", "- ".repeat(100));
            assert!(parse_note(&fine).is_ok());
            let deep_quote = format!("{}deep [[link]]\n", "> ".repeat(5000));
            assert!(parse_note(&deep_quote).is_ok());
        });
    }

    #[test]
    fn alias_bombs_are_refused() {
        // Billion laughs: 10 levels of 10 aliases expand to 10^10 scalars.
        let mut yaml = String::from("---\na0: &a0 [x, x, x, x, x, x, x, x, x, x]\n");
        for i in 1..10 {
            let refs = vec![format!("*a{}", i - 1); 10].join(", ");
            yaml.push_str(&format!("a{i}: &a{i} [{refs}]\n"));
        }
        yaml.push_str("---\n");
        let started = std::time::Instant::now();
        let error = on_small_stack(move || parse_note(&yaml).unwrap_err());
        assert!(error.contains("more than 100000 nodes"), "{error}");
        assert!(started.elapsed() < std::time::Duration::from_secs(2));
        // Nested anchors copy their subtree once per level: 120 levels around ~99k scalars.
        let opens: String = (0..120).map(|i| format!("&n{i} [")).collect();
        let nested = format!(
            "---\na: {opens}{}x{}\n---\n",
            "x, ".repeat(99_000),
            "]".repeat(120)
        );
        let started = std::time::Instant::now();
        let error = on_small_stack(move || parse_note(&nested).unwrap_err());
        assert!(error.contains("more than 100000 nodes"), "{error}");
        assert!(started.elapsed() < std::time::Duration::from_secs(2));
        // Aliases deeper than the cap once expanded are refused too.
        let mut deep = format!("---\nd: &d {}1{}\n", "[".repeat(100), "]".repeat(100));
        deep.push_str(&format!(
            "e: {}*d{}\n---\n",
            "[".repeat(100),
            "]".repeat(100)
        ));
        assert!(parse_note(&deep).unwrap_err().contains("deeper than 128"));
    }

    #[test]
    fn frontmatter_keeps_key_order() {
        let keys: Vec<_> = fm("---\nz: 1\na: 2\nm: 3\n---\n")
            .as_object()
            .unwrap()
            .keys()
            .cloned()
            .collect();
        assert_eq!(keys, ["z", "a", "m"]);
    }

    #[test]
    fn scalars_follow_js_yaml_3() {
        // Values checked against gray-matter 4.0.3 / js-yaml 3.15 in Node.
        let data = fm(concat!(
            "---\n",
            "a: 0755\nb: 012\nc: 1:30\nd: 2024-01-02\ne: 2024-01-02 10:11:12\n",
            "f: \"2024-01-02\"\ng: 1_000\nh: .5\ni: yes\nj: 0x1F\nk: +12\nl: 1e3\n",
            "m: 1.0\nn: 2024-1-2 3:04:05.6 +02\no: .inf\np: 0o17\nq: 08\nr: 190:20:30.15\n",
            "s: ~\nt: True\nu: !!str 12\nv: 'x'\nw: -0\nx: 2024-02-30\ny: 1.5e-3\n",
            "anchor: &k [1, two]\nalias: *k\nempty:\n",
            "---\n"
        ));
        assert_eq!(
            data,
            json!({
                // Timestamps (d, e, n, x) keep their text (PRD-049 D15), unlike js-yaml 3.
                "a": 493, "b": 10, "c": 90, "d": "2024-01-02",
                "e": "2024-01-02 10:11:12", "f": "2024-01-02", "g": 1000, "h": 0.5,
                "i": "yes", "j": 31, "k": 12, "l": 1000, "m": 1,
                "n": "2024-1-2 3:04:05.6 +02", "o": null, "p": "0o17", "q": "08",
                "r": 685_230.15, "s": null, "t": true, "u": "12", "v": "x", "w": 0,
                "x": "2024-02-30", "y": 0.0015,
                "anchor": [1, "two"], "alias": [1, "two"], "empty": null
            })
        );
    }

    #[test]
    fn timestamps_read_as_written() {
        let raw = concat!(
            "---\n",
            "date: 2026-12-12\nat: 2026-12-12 10:00\niso: 2026-12-12T10:00:00Z\n",
            "quoted: \"2026-12-12\"\nnested:\n  due: 2026-01-02 03:04:05\n",
            "list: [2026-12-12, 2026-12-13t01:02:03.5 -01:00]\nstatus: draft\n",
            "---\n"
        );
        assert_eq!(
            fm(raw),
            json!({
                "date": "2026-12-12", "at": "2026-12-12 10:00", "iso": "2026-12-12T10:00:00Z",
                "quoted": "2026-12-12", "nested": { "due": "2026-01-02 03:04:05" },
                "list": ["2026-12-12", "2026-12-13t01:02:03.5 -01:00"], "status": "draft"
            })
        );
        // Editing another key keeps the date lines as written; a new date is written plain.
        let mut data = fm(raw);
        data["status"] = json!("final");
        data["added"] = json!("2026-12-14");
        assert_eq!(
            patched(raw, &data, "").unwrap(),
            raw.replace("draft\n---", "final\nadded: 2026-12-14\n---")
        );
    }

    #[test]
    fn an_explicit_timestamp_tag_reads_as_a_plain_string() {
        assert_eq!(
            fm("---\na: !!timestamp 2026-12-12\nb: !!timestamp '2026-12-12 10:00:00'\n---\n"),
            json!({ "a": "2026-12-12", "b": "2026-12-12 10:00:00" })
        );
    }

    #[test]
    fn title_follows_the_shared_case_table() {
        // The SPA's `note-title.test.ts` runs the same table.
        let cases: Vec<Value> = serde_json::from_str(include_str!(
            "../../../apps/web/app/utils/fixtures/note-titles.json"
        ))
        .unwrap();
        for case in cases {
            let parsed = parse_note(case["file"].as_str().unwrap()).unwrap();
            assert_eq!(
                title_or_file_name(parsed.title, "folder/name"),
                case["title"].as_str().unwrap(),
                "{}",
                case["case"]
            );
        }
    }

    #[test]
    fn title_corners_of_the_binary() {
        let title = |md: &str| parse_note(md).unwrap().title;
        // As written, even where the JSON value differs (a float).
        assert_eq!(title("---\ntitle: 1.0\n---\n"), Some("1.0".into()));
        assert_eq!(
            title("---\ntitle: 2024-01-02 10:11:12\n---\n"),
            Some("2024-01-02 10:11:12".into())
        );
        assert_eq!(title("---json\n{\"title\": 7}\n---\n"), Some("7".into()));
        // Only a top-level key: a nested `title` names nothing.
        assert_eq!(title("---\nmeta:\n  title: x\n---\n"), None);
        assert_eq!(title("```\n# not a heading\n```\n"), None);
        assert_eq!(title("> # Quoted\n"), None);
        assert_eq!(title("# A <b>x</b>\n"), Some("A <b>x</b>".into()));
        assert_eq!(
            title("# Foot[^1] note\n\n[^1]: Text.\n"),
            Some("Foot note".into())
        );
        assert_eq!(title_or_file_name(None, "top"), "top");
    }

    #[test]
    fn wikilinks_match_the_node_regex() {
        let links = |md: &str| parse_note(md).unwrap().links;
        let link = |target: &str, alias: Option<&str>| WikiLink {
            target: target.into(),
            alias: alias.map(Into::into),
        };
        assert_eq!(
            links("See [[a/b]] and [[ c | Alias|x ]], [[]], [[d|]], [[e]\n[[f\n|g]]"),
            vec![
                link("a/b", None),
                link("c", Some("Alias|x")),
                link("f", Some("g"))
            ]
        );
        assert_eq!(links("`[[code]]` ![[[img]]](x.png) [[*em*]]"), vec![]);
        assert_eq!(
            links("```\n[[fenced]]\n```\n- [[item]]\n\n| [[cell]] |\n|-|\n"),
            vec![link("item", None), link("cell", None)]
        );
        assert_eq!(
            links("[[a]][[b|B]]"),
            vec![link("a", None), link("b", Some("B"))]
        );
    }

    #[test]
    fn body_tags_match_the_shared_table() {
        let table: Value = serde_json::from_str(include_str!(
            "../../../apps/web/app/utils/fixtures/inline-tags.json"
        ))
        .unwrap();
        for case in table.as_array().unwrap() {
            let tags = parse_note(case["markdown"].as_str().unwrap()).unwrap().tags;
            assert_eq!(serde_json::json!(tags), case["tags"], "{}", case["name"]);
        }
    }

    #[test]
    fn body_tags_follow_the_editor_chip_rule() {
        let tags = |md: &str| parse_note(md).unwrap().tags;
        assert_eq!(
            tags("#home first\n\nThen #ui and #team, #ui again, #UI kept."),
            vec!["home", "ui", "team", "UI"]
        );
        // Code, headings, URLs and link text hold no tag.
        assert_eq!(tags("```\n#fenced\n```\n\n`#inline`"), Vec::<String>::new());
        assert_eq!(
            tags("# Title #h1\n\n## Part #h2\nbody"),
            Vec::<String>::new()
        );
        assert_eq!(
            tags("See https://x.org/a#y and x#y, [text #link](n.md), <https://a.b/#c>"),
            Vec::<String>::new()
        );
        assert_eq!(
            tags("[[note #frag]] [[n|alias #x]] then #after"),
            vec!["after"]
        );
        assert_eq!(tags("![alt #img](x.png)"), Vec::<String>::new());
        // Nested, digits, Unicode, and where the name ends.
        assert_eq!(
            tags("#a/b #2024 #café #日本 #x_y-z. #end! # #"),
            vec!["a/b", "2024", "café", "日本", "x_y-z", "end"]
        );
        assert_eq!(
            tags("- item #list\n> quote #quote\n\n| #cell |\n|-|\n"),
            vec!["list", "quote", "cell"]
        );
        assert_eq!(tags("a#b *em* #c"), vec!["c"]);
        // Frontmatter tags are not the body's.
        assert_eq!(tags("---\ntags: [fm]\n---\n#body"), vec!["body"]);
    }

    /// Frontmatter written the ways a save used to rewrite (`foam/board/lossless-blocks-save.md`).
    const WRITTEN: &str = "---\n# The note's properties\ntitle: 1e3 # a number\ndate: 2024-01-02\n\
        hex: 0x1F\nquoted: 'single'\ndouble: \"a: b\"\nmulti: |\n  line one\n  line two\n\
        folded: >-\n  a\n  b\ntags: [a, b]   # flow\n\n# Nested below\nnested:\n  # inner\n  k: v\n\
        ---\nBody\n";

    fn patched(raw: &str, frontmatter: &Value, body: &str) -> Result<String, Option<&'static str>> {
        patch_note_file(raw, body, Some(frontmatter.as_object().unwrap()))
    }

    #[test]
    fn a_save_keeps_the_frontmatter_as_written() {
        let crlf = WRITTEN.replace('\n', "\r\n");
        let bom = format!("\u{feff}{WRITTEN}");
        let files = [
            WRITTEN,
            &crlf,
            &bom,
            "---yaml\ntitle: x # c\n---\nBody",
            "---json\n{ \"a\": 1 }\n---\n\nBody\n",
            "---\n---\nBody\n",
            "---\n# only a comment\n---\nBody\n",
            "---\na: &x 1\nb: *x\n---\n",
        ];
        for raw in files {
            let note = parse_note(raw).unwrap();
            assert_eq!(
                patched(raw, &note.frontmatter, &note.content).as_deref(),
                Ok(raw)
            );
            assert_eq!(
                patch_note_file(raw, &note.content, None).as_deref(),
                Ok(raw)
            );
            // A body edit changes the body only.
            let head = &raw[..raw.len() - note.content.len()];
            assert_eq!(
                patched(raw, &note.frontmatter, "New\n"),
                Ok(format!("{head}New\n"))
            );
        }
        // No block: nothing to keep. An unclosed one, a list: written anew, with the reason.
        assert_eq!(patch_note_file("Body\n", "Body\n", None), Err(None));
        assert!(matches!(
            patch_note_file("---\na: 1\n", "", None),
            Err(Some(_))
        ));
        assert!(matches!(
            patch_note_file("---\n- a\n---\nB", "B", None),
            Err(Some(_))
        ));
    }

    #[test]
    fn a_changed_key_keeps_its_comment_and_list_style() {
        let edit = |raw: &str, fm: Value| patched(raw, &fm, "").unwrap();
        // The trailing comment stays, its spacing too; a `#` in a value is no comment.
        assert_eq!(
            edit(
                "---\nstatus: draft  # review Friday\n---\n",
                json!({ "status": "final" })
            ),
            "---\nstatus: final  # review Friday\n---\n"
        );
        assert_eq!(
            edit(
                "---\nq: \"a # b\" # c\nn: x#y\n---\n",
                json!({ "q": "z", "n": "w" })
            ),
            "---\nq: z # c\nn: w\n---\n"
        );
        // A flow list stays flow, quoting what plain would misread there.
        assert_eq!(
            edit(
                "---\ntags: [a, b]\n---\n",
                json!({ "tags": ["a", "b, c", 1, true] })
            ),
            "---\ntags: [a, \"b, c\", 1, true]\n---\n"
        );
        // A block list stays block, at its own indentation, with its key's comment.
        assert_eq!(
            edit("---\ntags: # t\n- a\n---\n", json!({ "tags": ["a", "b"] })),
            "---\ntags: # t\n- a\n- b\n---\n"
        );
        assert_eq!(
            edit(
                "---\ntags:\n    - a\n---\n",
                json!({ "tags": ["a", { "k": 1 }] })
            ),
            "---\ntags:\n    - a\n    - k: 1\n---\n"
        );
        // A flow list given nested items, or a list becoming a scalar: written as before.
        assert_eq!(
            edit("---\ntags: [a]\n---\n", json!({ "tags": [["x"]] })),
            "---\ntags:\n  - - x\n---\n"
        );
        assert_eq!(
            edit("---\ntags: [a] # c\n---\n", json!({ "tags": "a" })),
            "---\ntags: a # c\n---\n"
        );
        // CRLF: the comment goes before the `\r`.
        assert_eq!(
            edit("---\r\na: 1 # c\r\n---\r\n", json!({ "a": 2 })),
            "---\r\na: 2 # c\r\n---\r\n"
        );
        // Many ` #` in a value: the search is bounded, the patch still lands (no comment kept).
        for value in [" #".repeat(500_000), " #".repeat(4_000)] {
            let raw = format!("---\nq: \"{value}\" # c\n---\n");
            let started = std::time::Instant::now();
            assert_eq!(edit(&raw, json!({ "q": "z" })), "---\nq: z\n---\n");
            assert!(started.elapsed() < std::time::Duration::from_secs(2));
        }
    }

    #[test]
    fn a_property_edit_rewrites_only_its_lines() {
        let mut fm = parse_note(WRITTEN).unwrap().frontmatter;
        fm["tags"] = json!(["a", "b", "c"]);
        let tags = "tags: [a, b, c]   # flow\n";
        let expected = WRITTEN.replace("tags: [a, b]   # flow\n", tags);
        assert_eq!(patched(WRITTEN, &fm, "Body\n"), Ok(expected.clone()));
        let crlf = WRITTEN.replace('\n', "\r\n");
        assert_eq!(
            patched(&crlf, &fm, "Body\r\n"),
            Ok(expected.replace('\n', "\r\n"))
        );

        // An edited nested key keeps the comments after it, indented or not.
        let raw = "---\nnested:\n  k: v\n  # about nested\n\n# next\nother: 1\n---\n";
        assert_eq!(
            patched(raw, &json!({ "nested": { "k": "w" }, "other": 1 }), "").as_deref(),
            Ok("---\nnested:\n  k: w\n  # about nested\n\n# next\nother: 1\n---\n")
        );

        // Removed in place (its comment line stays), added after the last key.
        let map = fm.as_object_mut().unwrap();
        map.shift_remove("hex");
        map.shift_remove("nested");
        map.insert("status".into(), json!("done"));
        let expected = expected
            .replace("hex: 0x1F\n", "")
            .replace("nested:\n  # inner\n  k: v\n", "status: done\n");
        assert_eq!(patched(WRITTEN, &fm, "Body\n"), Ok(expected));

        // A key added to a block with no key goes after its comments.
        let raw = "---\n# only a comment\n---\nBody\n";
        assert_eq!(
            patched(raw, &json!({ "a": 1 }), "Body\n").as_deref(),
            Ok("---\n# only a comment\na: 1\n---\nBody\n")
        );
        // Removing every key drops the block, as before.
        assert_eq!(patched(WRITTEN, &json!({}), "Body\n"), Err(None));
        // A patch that would not read back (an alias to a changed anchor) is refused, and why.
        let raw = "---\na: &x 1\nb: *x\n---\n";
        let why = patched(raw, &json!({ "a": 2, "b": 1 }), "")
            .unwrap_err()
            .unwrap();
        assert!(why.contains("alias"), "{why}");
        // A flow mapping is not patched.
        assert!(matches!(
            patched("---\n{a: 1}\n---\n", &json!({ "a": 2 }), ""),
            Err(Some(_))
        ));
    }

    /// Each string value (never a key) with its path, and its text in the block, per style.
    fn written(block: &str) -> Vec<(Vec<Step>, Option<String>)> {
        yaml_strings(block)
            .unwrap()
            .iter()
            .map(|s| {
                let pieces = scalar_pieces(block, s)
                    .map(|p| p.iter().map(|(_, bytes)| &block[bytes.clone()]).collect());
                (s.path.clone(), pieces)
            })
            .collect()
    }

    #[test]
    fn string_values_are_found_where_they_are_written() {
        use Step::{Index as I, Key as K};
        let k = |key: &str| K(key.to_string());
        let block = "\n# c\nk: plain é [[x]]  # c\n\"q\": \"a \\\"b\\\" \\u00e9 [[x]]\"\n\
                     s: 'it''s'\nl:\n  - [a, 'b', {c: d}]\n  - |\n\n    one\n    two\nn: 1\nf: >\n  x\n";
        assert_eq!(
            written(block),
            [
                (vec![k("k")], Some("plain é [[x]]".to_string())),
                (vec![k("q")], Some("a \\\"b\\\" \\u00e9 [[x]]".to_string())),
                (vec![k("s")], Some("it''s".to_string())),
                (vec![k("l"), I(0), I(0)], Some("a".to_string())),
                (vec![k("l"), I(0), I(1)], Some("b".to_string())),
                (vec![k("l"), I(0), I(2), k("c")], Some("d".to_string())),
                (vec![k("l"), I(1)], Some("onetwo".to_string())),
                (vec![k("f")], None),
            ]
        );
        let strings = yaml_strings(block).unwrap();
        assert!(strings[3].flow && !strings[0].flow);
        // Over several lines: not located.
        assert_eq!(written("a: \"x\n  y\"\nb: x\n  y\n")[0].1, None);
        assert_eq!(written("a: \"x\n  y\"\nb: x\n  y\n")[1].1, None);
    }
}
