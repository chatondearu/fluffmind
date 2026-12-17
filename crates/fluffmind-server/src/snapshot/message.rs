//! The message of a snapshot commit (PRD-053 A2, F3): a subject from verbs and paths, the full
//! list when the subject was cut, then trailers. Pure: no Git, no LLM.

/// What a commit does to one path, or one move.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Item {
    Create(String),
    Update(String),
    Delete(String),
    Move(String, String),
}

impl Item {
    fn path(&self) -> &str {
        match self {
            Self::Create(p) | Self::Update(p) | Self::Delete(p) | Self::Move(p, _) => p,
        }
    }

    fn verb(&self) -> &'static str {
        match self {
            Self::Create(_) => "create",
            Self::Update(_) => "update",
            Self::Delete(_) => "delete",
            Self::Move(..) => "move",
        }
    }
}

/// Paths named in the subject, and its longest.
const NAMED: usize = 3;
const SUBJECT: usize = 72;

/// No control character: a file name must not add lines (a forged trailer).
fn clean(text: &str) -> String {
    text.chars().filter(|c| !c.is_control()).collect()
}

/// The object of one item; `short` keeps only the end of each path (`…/name`).
fn object(item: &Item, short: bool) -> String {
    let cut = |path: &str| {
        let path = clean(path);
        match path.rsplit_once('/') {
            Some((_, name)) if short => format!("…/{name}"),
            _ => path,
        }
    };
    match item {
        Item::Move(from, to) => format!("{} → {}", cut(from), cut(to)),
        item => cut(item.path()),
    }
}

/// `Update a.md, b.md, create c.md`: a verb is said once for the items that share it in a row.
fn phrase(items: &[Item], short: bool) -> String {
    let mut out = String::new();
    let mut verb = "";
    for item in items {
        if !out.is_empty() {
            out.push_str(", ");
        }
        if item.verb() != verb {
            verb = item.verb();
            out.push_str(verb);
            out.push(' ');
        }
        out.push_str(&object(item, short));
    }
    let mut chars = out.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => out,
    }
}

/// The subject, and whether a path was left out or shortened.
fn subject(items: &[Item]) -> (String, bool) {
    let fits = |text: &str| text.chars().count() <= SUBJECT;
    for named in (1..=items.len().min(NAMED)).rev() {
        let left = items.len() - named;
        let more = match left {
            0 => String::new(),
            n => format!(" and {n} more"),
        };
        let text = format!("{}{more}", phrase(&items[..named], false));
        if fits(&text) {
            return (text, left > 0);
        }
    }
    let more = match items.len().saturating_sub(1) {
        0 => String::new(),
        n => format!(" and {n} more"),
    };
    let text = format!("{}{more}", phrase(&items[..items.len().min(1)], true));
    if fits(&text) {
        return (text, true);
    }
    let cut: String = text.chars().take(SUBJECT - 1).collect();
    (format!("{cut}…"), true)
}

/// `vias` and `coauthors` (`Name <email>`) sorted and without duplicates by their caller's sets.
pub(super) fn message(
    mut items: Vec<Item>,
    vault: &str,
    vias: &[String],
    coauthors: &[String],
) -> String {
    items.sort_by(|a, b| a.path().cmp(b.path()));
    let (mut out, cut) = subject(&items);
    out.push('\n');
    if cut {
        out.push('\n');
        for item in &items {
            out.push_str(&phrase(std::slice::from_ref(item), false));
            out.push('\n');
        }
    }
    out.push('\n');
    out.push_str(&format!("Fluffmind-Vault: {}\n", clean(vault)));
    for via in vias {
        out.push_str(&format!("Fluffmind-Via: {}\n", clean(via)));
    }
    for author in coauthors {
        out.push_str(&format!("Co-authored-by: {}\n", clean(author)));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn create(p: &str) -> Item {
        Item::Create(p.into())
    }
    fn update(p: &str) -> Item {
        Item::Update(p.into())
    }

    #[test]
    fn subjects() {
        for (items, expected) in [
            (vec![update("a.md")], "Update a.md"),
            (
                vec![create("c.md"), update("b.md"), update("a.md")],
                "Update a.md, b.md, create c.md",
            ),
            (vec![Item::Delete("x.md".into())], "Delete x.md"),
            (
                vec![Item::Move("docs/a".into(), "archive/a".into())],
                "Move docs/a → archive/a",
            ),
            (
                ["a", "b", "c", "d", "e"].map(update).to_vec(),
                "Update a, b, c and 2 more",
            ),
        ] {
            assert_eq!(
                subject(&{
                    let mut items = items;
                    items.sort_by(|a, b| a.path().cmp(b.path()));
                    items
                })
                .0,
                expected
            );
        }
    }

    #[test]
    fn a_long_subject_is_cut_between_paths_and_the_body_lists_all() {
        let long = |n: u8| update(&format!("projects/fluffmind/decisions/note-{n}.md"));
        let text = message(vec![long(1), long(2)], "notes", &["web".into()], &[]);
        assert_eq!(
            text,
            "Update projects/fluffmind/decisions/note-1.md and 1 more\n\n\
             Update projects/fluffmind/decisions/note-1.md\n\
             Update projects/fluffmind/decisions/note-2.md\n\n\
             Fluffmind-Vault: notes\nFluffmind-Via: web\n"
        );
        let huge = update(&format!("{}/{}.md", "d".repeat(80), "n".repeat(100)));
        let (short, cut) = subject(&[huge]);
        assert!(cut && short.chars().count() == SUBJECT, "{short}");
        assert!(short.starts_with("Update …/nnn"), "{short}");
    }

    #[test]
    fn trailers_hold_one_line_each() {
        let text = message(
            vec![update("a\nFluffmind-Via: forged.md")],
            "notes",
            &["agent a\nb".into()],
            &["Bob <b@x>".into()],
        );
        assert_eq!(
            text,
            "Update aFluffmind-Via: forged.md\n\nFluffmind-Vault: notes\n\
             Fluffmind-Via: agent ab\nCo-authored-by: Bob <b@x>\n"
        );
    }
}
