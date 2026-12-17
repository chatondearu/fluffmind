//! Who a snapshot commit names (PRD-053 Q1, G2–G4): the profile field of table `git_identity`,
//! for the solo owner then the repository's `user.name` / `user.email`, else a pseudonym made at
//! first need. Never an account email.

use std::path::Path;

use rusqlite::{params, OptionalExtension};

use super::{Author, Snapshotter};
use crate::auth::Store;

const ADJECTIVES: [&str; 32] = [
    "Quiet", "Bright", "Gentle", "Brave", "Calm", "Clever", "Curious", "Eager", "Fair", "Fleet",
    "Glad", "Humble", "Jolly", "Keen", "Kind", "Lively", "Lucky", "Merry", "Mild", "Nimble",
    "Patient", "Plucky", "Proud", "Quick", "Shy", "Silver", "Sunny", "Swift", "Tidy", "Warm",
    "Wise", "Witty",
];
const ANIMALS: [&str; 32] = [
    "Otter", "Badger", "Beaver", "Bison", "Crane", "Deer", "Dolphin", "Falcon", "Ferret", "Finch",
    "Fox", "Gecko", "Hare", "Hedgehog", "Heron", "Ibex", "Koala", "Lark", "Lynx", "Marmot", "Mole",
    "Newt", "Owl", "Panda", "Puffin", "Raven", "Robin", "Seal", "Stoat", "Swan", "Vole", "Wren",
];
const PSEUDONYM_DOMAIN: &str = "users.noreply.fluffmind.invalid";

/// `(name, email)`.
pub(super) type Identity = (String, String);

/// A name or email as `git commit --author` takes it: no control character, no `<` `>`.
fn clean(text: &str) -> String {
    text.chars()
        .filter(|c| !c.is_control() && !matches!(c, '<' | '>'))
        .collect::<String>()
        .trim()
        .to_string()
}

/// `None` when nothing Git accepts is left (it refuses a name of punctuation alone).
fn sanitized(name: &str, email: &str) -> Option<Identity> {
    let (name, email) = (clean(name), clean(email));
    let usable = name.chars().any(char::is_alphanumeric) && !email.is_empty();
    usable.then_some((name, email))
}

impl Store {
    /// The identity `user` (`None`: the solo owner) set in their profile.
    fn git_profile(&self, user: Option<i64>) -> rusqlite::Result<Option<Identity>> {
        let row: Option<(Option<String>, Option<String>)> = self
            .conn()
            .query_row(
                "SELECT name, email FROM git_identity WHERE user_id IS ?1",
                [user],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?;
        Ok(match row {
            Some((Some(name), Some(email))) => Some((name, email)),
            _ => None,
        })
    }

    /// `user`'s pseudonym and noreply email, made and stored at first need.
    fn git_pseudonym(&self, user: Option<i64>) -> rusqlite::Result<Identity> {
        let conn = self.conn();
        let read = || {
            conn.query_row(
                "SELECT pseudonym, pseudonym_email FROM git_identity WHERE user_id IS ?1",
                [user],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()
        };
        if let Some(found) = read()? {
            return Ok(found);
        }
        let (a, b, n): (i64, i64, i64) = conn.query_row(
            "SELECT abs(random() % 32), abs(random() % 32), 1000 + abs(random() % 9000)",
            [],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )?;
        let name = format!("{} {} {n}", ADJECTIVES[a as usize], ANIMALS[b as usize]);
        let email = format!(
            "{}@{PSEUDONYM_DOMAIN}",
            name.to_lowercase().replace(' ', "-")
        );
        // `OR IGNORE`: another process on this database may have made one meanwhile.
        conn.execute(
            "INSERT OR IGNORE INTO git_identity (user_id, pseudonym, pseudonym_email) VALUES (?1, ?2, ?3)",
            params![user, name, email],
        )?;
        read().map(|found| found.unwrap_or((name, email)))
    }
}

impl Snapshotter {
    /// The committer of every commit, and the author of what nobody recorded (G3).
    pub(super) async fn instance_identity(&self) -> Identity {
        let host = crate::remote::hostname(100).await.unwrap_or_default();
        let name = match clean(&host) {
            host if host.is_empty() => "FluffMind".to_string(),
            host => format!("FluffMind ({host})"),
        };
        let id = self.instance.as_deref().unwrap_or("local");
        (name, format!("{}@fluffmind.invalid", clean(id)))
    }

    /// Resolved for each commit group: a profile change applies at once.
    pub(super) async fn identity_of(&self, git: &Path, author: Author) -> Identity {
        let user = match author {
            Author::Instance => return self.instance_identity().await,
            Author::Owner => None,
            Author::User(id) => Some(id),
        };
        if let Some(store) = &self.identities {
            match store.git_profile(user) {
                Ok(Some((name, email))) => {
                    if let Some(found) = sanitized(&name, &email) {
                        return found;
                    }
                }
                Ok(None) => {}
                Err(e) => eprintln!("snapshot: git identity not read: {e}"),
            }
        }
        if user.is_none() {
            let get = |key| async move {
                self.git(git, &["config", "--local", "--get", key])
                    .await
                    .unwrap_or_default()
            };
            if let Some(found) = sanitized(&get("user.name").await, &get("user.email").await) {
                return found;
            }
        }
        match self.identities.as_ref().map(|s| s.git_pseudonym(user)) {
            Some(Ok(found)) => found,
            Some(Err(e)) => {
                eprintln!("snapshot: no pseudonym: {e}");
                self.instance_identity().await
            }
            None => self.instance_identity().await,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pseudonym_is_made_once_and_the_profile_is_sanitized() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path()).unwrap();
        let first = store.git_pseudonym(None).unwrap();
        let words: Vec<&str> = first.0.split(' ').collect();
        assert_eq!(words.len(), 3, "{first:?}");
        assert_eq!(words[2].len(), 4, "{first:?}");
        assert!(first.1.ends_with("@users.noreply.fluffmind.invalid"));
        assert!(!first.1.contains(' '));
        drop(store);
        let again = Store::open(dir.path()).unwrap();
        assert_eq!(again.git_pseudonym(None).unwrap(), first);
        assert_eq!(again.git_profile(None).unwrap(), None);
        assert_eq!(
            sanitized("A\n <b>", "a@b>\n"),
            Some(("A b".into(), "a@b".into()))
        );
        assert_eq!(sanitized("...", "a@b"), None);
    }
}
