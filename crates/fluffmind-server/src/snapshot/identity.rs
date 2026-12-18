//! Who a snapshot commit or a version names (PRD-053 Q1, G2–G4): the profile field of table
//! `git_identity`, for the solo owner then the repository's `user.name` / `user.email`, else a
//! pseudonym made at first need. Never an account email. Users set the profile field at
//! `GET|PUT /api/account/git-identity` (Settings → Account).

use std::path::{Path, PathBuf};
use std::sync::Arc;

use axum::body::Bytes;
use axum::extract::rejection::BytesRejection;
use axum::extract::State;
use axum::http::StatusCode;
use axum::{Extension, Json};
use rusqlite::{params, OptionalExtension};
use serde_json::{json, Value};

use super::{run_git, Author, Snapshotter, GIT_TIMEOUT};
use crate::auth::Store;
use crate::server::{json_body, ApiError, Shared};
use crate::team::Member;

const MAX_NAME: usize = 100;
const MAX_EMAIL: usize = 254;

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

    /// Sets (`Some`) or clears `user`'s profile identity; the pseudonym stays.
    fn set_git_profile(
        &self,
        user: Option<i64>,
        identity: Option<&Identity>,
    ) -> rusqlite::Result<()> {
        self.git_pseudonym(user)?; // makes the row
        self.conn().execute(
            "UPDATE git_identity SET name = ?2, email = ?3 WHERE user_id IS ?1",
            params![user, identity.map(|i| &i.0), identity.map(|i| &i.1)],
        )?;
        Ok(())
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

/// What resolves an author of one vault to a name, apart from its snapshotter (the version
/// store's thread holds one).
#[derive(Clone)]
pub(crate) struct Identities {
    store: Option<Arc<Store>>,
    instance: Option<String>,
    /// Set for a vault with Git snapshots only.
    git: Option<PathBuf>,
    dir: PathBuf,
}

impl Identities {
    #[cfg(test)]
    pub(crate) fn none(dir: PathBuf) -> Self {
        Self {
            store: None,
            instance: None,
            git: None,
            dir,
        }
    }

    /// The committer of every commit, and the author of what nobody recorded (G3).
    async fn instance_identity(&self) -> Identity {
        let host = crate::remote::hostname(100).await.unwrap_or_default();
        let name = match clean(&host) {
            host if host.is_empty() => "FluffMind".to_string(),
            host => format!("FluffMind ({host})"),
        };
        let id = self.instance.as_deref().unwrap_or("local");
        (name, format!("{}@fluffmind.invalid", clean(id)))
    }

    /// The repository's own `user.name` / `user.email`, which the solo owner's commits carry
    /// without a profile identity; none when snapshots are off.
    async fn repository_identity(&self) -> Option<Identity> {
        let git = self.git.as_deref()?;
        let get = |key| async move {
            let args = ["config", "--local", "--get", key];
            run_git(git, Path::new(&self.dir), &args, None, GIT_TIMEOUT)
                .await
                .unwrap_or_default()
        };
        sanitized(&get("user.name").await, &get("user.email").await)
    }

    /// Resolved each time: a profile change applies at once.
    pub(crate) async fn identity_of(&self, author: Author) -> Identity {
        let user = match author {
            Author::Instance => return self.instance_identity().await,
            Author::Owner => None,
            Author::User(id) => Some(id),
        };
        if let Some(store) = &self.store {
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
            if let Some(found) = self.repository_identity().await {
                return found;
            }
        }
        match self.store.as_ref().map(|s| s.git_pseudonym(user)) {
            Some(Ok(found)) => found,
            Some(Err(e)) => {
                eprintln!("snapshot: no pseudonym: {e}");
                self.instance_identity().await
            }
            None => self.instance_identity().await,
        }
    }
}

impl Snapshotter {
    /// This vault's `Identities`.
    pub(crate) fn who(&self) -> Identities {
        Identities {
            store: self.identities.clone(),
            instance: self.instance.clone(),
            git: self.active_git().map(Path::to_path_buf),
            dir: self.dir.clone(),
        }
    }

    pub(super) async fn instance_identity(&self) -> Identity {
        self.who().instance_identity().await
    }

    async fn repository_identity(&self) -> Option<Identity> {
        self.who().repository_identity().await
    }

    pub(super) async fn identity_of(&self, author: Author) -> Identity {
        self.who().identity_of(author).await
    }
}

// --- HTTP -----------------------------------------------------------------------------------

/// The body of `PUT`: `None` when both are empty (back to the default), else what `git commit
/// --author` takes.
fn profile_input(name: &str, email: &str) -> Result<Option<Identity>, &'static str> {
    // Before trimming: a trailing newline is refused too.
    if [name, email]
        .iter()
        .any(|t| t.chars().any(|c| c.is_control() || matches!(c, '<' | '>')))
    {
        return Err("Name and email cannot hold control characters, \"<\" or \">\"");
    }
    let (name, email) = (name.trim(), email.trim());
    if name.is_empty() && email.is_empty() {
        return Ok(None);
    }
    if name.chars().count() > MAX_NAME || !name.chars().any(char::is_alphanumeric) {
        return Err("The name needs a letter or a digit, and at most 100 characters");
    }
    let address = email.split_once('@').is_some_and(|(local, domain)| {
        !local.is_empty() && !domain.is_empty() && !domain.contains('@')
    });
    if !address || email.len() > MAX_EMAIL || email.contains(char::is_whitespace) {
        return Err("The email must look like local@domain");
    }
    Ok(Some((name.to_string(), email.to_string())))
}

/// The caller's row: a team member's, else the solo owner's. The core's bearer is no account
/// in team mode.
fn account(state: &Shared, user: Option<i64>) -> Result<&Store, ApiError> {
    state
        .store()
        .filter(|_| user.is_some() || state.team.is_none())
        .ok_or_else(|| ApiError::not_found("No account"))
}

fn failed(e: rusqlite::Error) -> ApiError {
    ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string())
}

/// `{ name, email, pseudonym: { name, email }, repositories: [{ vault, name, email }] }`:
/// empty strings without a profile identity; `repositories` (solo owner only) are the vaults
/// whose repository identity is used then, instead of the pseudonym.
async fn identity_body(state: &Shared, user: Option<i64>) -> Result<Json<Value>, ApiError> {
    let store = account(state, user)?;
    let (name, email) = store.git_profile(user).map_err(failed)?.unwrap_or_default();
    let pseudonym = store.git_pseudonym(user).map_err(failed)?;
    let mut repositories = Vec::new();
    if user.is_none() {
        for (vault, snapshotter) in state.snapshotters() {
            if let Some((name, email)) = snapshotter.repository_identity().await {
                repositories.push(json!({ "vault": vault, "name": name, "email": email }));
            }
        }
    }
    Ok(Json(json!({
        "name": name,
        "email": email,
        "pseudonym": { "name": pseudonym.0, "email": pseudonym.1 },
        "repositories": repositories,
    })))
}

pub(crate) async fn get_identity(
    State(state): State<Shared>,
    member: Option<Extension<Member>>,
) -> Result<Json<Value>, ApiError> {
    identity_body(&state, member.map(|m| m.0.id)).await
}

/// `{ name, email }`, both empty to clear; answers as `GET`.
pub(crate) async fn put_identity(
    State(state): State<Shared>,
    member: Option<Extension<Member>>,
    body: Result<Bytes, BytesRejection>,
) -> Result<Json<Value>, ApiError> {
    let body = json_body(body)?;
    let (Some(name), Some(email)) = (body["name"].as_str(), body["email"].as_str()) else {
        return Err(ApiError::bad_request(
            "Body must include strings \"name\" and \"email\"",
        ));
    };
    let identity = profile_input(name, email).map_err(ApiError::bad_request)?;
    let user = member.map(|m| m.0.id);
    account(&state, user)?
        .set_git_profile(user, identity.as_ref())
        .map_err(failed)?;
    identity_body(&state, user).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_profile_identity_is_validated_as_typed() {
        assert_eq!(profile_input(" ", ""), Ok(None));
        assert_eq!(
            profile_input(" Ada L ", "1+ada@users.noreply.github.com "),
            Ok(Some((
                "Ada L".into(),
                "1+ada@users.noreply.github.com".into()
            )))
        );
        let long = "a".repeat(101);
        for (name, email) in [
            ("Ada", ""),
            ("", "a@b"),
            ("Ada\n", "a@b"),
            ("A <x>", "a@b"),
            ("...", "a@b"),
            (long.as_str(), "a@b"),
            ("Ada", "ab"),
            ("Ada", "@b"),
            ("Ada", "a@"),
            ("Ada", "a@b@c"),
            ("Ada", "a b@c"),
            ("Ada", "a@b>"),
        ] {
            assert!(profile_input(name, email).is_err(), "{name:?} {email:?}");
        }
    }

    #[tokio::test]
    async fn a_set_identity_authors_commits_and_clearing_restores_the_pseudonym() {
        let dir = tempfile::tempdir().unwrap();
        let store = std::sync::Arc::new(Store::open(dir.path()).unwrap());
        let s = Snapshotter::new(
            super::super::GitMode::Commit,
            None,
            false,
            dir.path().into(),
            std::time::Duration::from_secs(60),
            Default::default(),
        )
        .with_authors("notes", Some(store.clone()));
        let pseudonym = s.identity_of(Author::Owner).await;
        let set = ("Ada".to_string(), "ada@example.org".to_string());
        store.set_git_profile(None, Some(&set)).unwrap();
        assert_eq!(s.identity_of(Author::Owner).await, set);
        store.set_git_profile(None, None).unwrap();
        assert_eq!(s.identity_of(Author::Owner).await, pseudonym);
    }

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
