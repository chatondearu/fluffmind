//! `age` encryption of a target (ADR-031 § 4, card sync-5): one X25519 identity per vault (O1a),
//! kept in `fluffmind.db` (`sync_key`) and answered once, when it is generated (Q5a). Remote names
//! stay clear with a `.age` suffix, contents are ciphertext (Q4a). `Sealed` wraps a target's
//! backend for the engine: the planner keeps comparing local plain hashes with opaque remote
//! tags, so it never knows.

use std::str::FromStr;
use std::sync::{Arc, Mutex};

use age::secrecy::ExposeSecret;
use age::x25519::Identity;
use zeroize::Zeroizing;

use super::{BackendError, BoxFuture, Caps, Put, RemoteEntry, SyncBackend, Tag};

/// The suffix of every remote file of an encrypted target.
pub const SUFFIX: &str = ".age";
/// A remote file that does not open (another key, corrupt): listed, never written to the vault.
pub const REFUSED: &str = "refused: it does not decrypt with this vault's key";

/// The largest `age` ciphertext of a `plain`-byte file to one X25519 recipient: a header well
/// under 1 KiB and a 16-byte tag per 64 KiB chunk. Size caps compare plaintext both ways, so a
/// listing's ciphertext size is checked against this.
pub fn sealed_size(plain: u64) -> u64 {
    plain + 1024 + 16 * (plain / 65536 + 1)
}

/// A new identity: `(secret, recipient)`, the secret as `AGE-SECRET-KEY-1…`.
// age 0.13 deprecates X25519 generation for its post-quantum hybrid; Q5a chose X25519.
#[allow(deprecated)]
pub fn generate() -> (Zeroizing<String>, String) {
    let identity = Identity::generate();
    let secret = Zeroizing::new(identity.to_string().expose_secret().to_string());
    (secret, identity.to_public().to_string())
}

/// A pasted identity, checked: `Some(recipient)` when it is an X25519 `age` identity.
pub fn recipient_of(secret: &str) -> Option<String> {
    Identity::from_str(secret.trim())
        .ok()
        .map(|identity| identity.to_public().to_string())
}

/// The remote files without `.age` that a `Sealed` listing left out.
pub type Plain = Arc<Mutex<Vec<String>>>;

/// The backend of an encrypted target: names gain `.age`, bodies are sealed on `put` and opened
/// on `get`. `list` answers the `.age` files by their clear names; any other file is kept out of
/// the run and noted in `plain` (O2a: never pulled, never touched).
pub struct Sealed {
    inner: Arc<dyn SyncBackend>,
    identity: Identity,
    plain: Plain,
}

impl Sealed {
    /// `None` when `secret` is not an identity (the stored one never fails to parse).
    pub fn new(inner: Arc<dyn SyncBackend>, secret: &str, plain: Plain) -> Option<Self> {
        Some(Self {
            inner,
            identity: Identity::from_str(secret).ok()?,
            plain,
        })
    }

    fn name(path: &str) -> String {
        format!("{path}{SUFFIX}")
    }

    fn seal(&self, body: &[u8]) -> Result<Vec<u8>, BackendError> {
        age::encrypt(&self.identity.to_public(), body)
            .map_err(|_| BackendError::Other("encryption failed".into()))
    }

    fn open(&self, body: &[u8]) -> Result<Vec<u8>, BackendError> {
        age::decrypt(&self.identity, body).map_err(|_| BackendError::Other(REFUSED.into()))
    }
}

impl SyncBackend for Sealed {
    fn caps(&self) -> Caps {
        self.inner.caps()
    }

    fn list(&self) -> BoxFuture<'_, Vec<RemoteEntry>> {
        Box::pin(async move {
            let mut plain = Vec::new();
            let mut sealed = Vec::new();
            for entry in self.inner.list().await? {
                match entry.path.strip_suffix(SUFFIX) {
                    Some(path) if !path.is_empty() && !path.ends_with('/') => {
                        sealed.push(RemoteEntry {
                            path: path.to_string(),
                            ..entry
                        })
                    }
                    _ => plain.push(entry.path),
                }
            }
            *self.plain.lock().unwrap() = plain;
            Ok(sealed)
        })
    }

    /// `cap` is on the plaintext: the ciphertext may be `sealed_size(cap)`.
    fn get<'a>(&'a self, path: &'a str, cap: u64) -> BoxFuture<'a, Vec<u8>> {
        Box::pin(async move {
            let body = self.inner.get(&Self::name(path), sealed_size(cap)).await?;
            let plain = self.open(&body)?;
            match plain.len() as u64 > cap {
                true => Err(BackendError::TooLarge),
                false => Ok(plain),
            }
        })
    }

    fn put<'a>(&'a self, path: &'a str, body: Vec<u8>, put: Put<'a>) -> BoxFuture<'a, Tag> {
        Box::pin(async move {
            let body = self.seal(&body)?;
            self.inner.put(&Self::name(path), body, put).await
        })
    }

    fn delete<'a>(&'a self, path: &'a str, if_match: Option<&'a Tag>) -> BoxFuture<'a, ()> {
        Box::pin(async move { self.inner.delete(&Self::name(path), if_match).await })
    }

    fn rename<'a>(&'a self, from: &'a str, to: &'a str) -> BoxFuture<'a, Tag> {
        Box::pin(async move { self.inner.rename(&Self::name(from), &Self::name(to)).await })
    }

    fn probe(&self) -> BoxFuture<'_, ()> {
        self.inner.probe()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_identity_round_trips_and_a_wrong_one_refuses() {
        let (secret, recipient) = generate();
        assert!(secret.starts_with("AGE-SECRET-KEY-1"));
        assert!(recipient.starts_with("age1"));
        assert_eq!(recipient_of(&secret).as_deref(), Some(recipient.as_str()));
        assert_eq!(recipient_of("AGE-SECRET-KEY-1nope"), None);
        let identity = Identity::from_str(&secret).unwrap();
        let sealed = age::encrypt(&identity.to_public(), b"hello").unwrap();
        assert_ne!(sealed, b"hello");
        assert_eq!(age::decrypt(&identity, &sealed).unwrap(), b"hello");
        let (other, _) = generate();
        let other = Identity::from_str(&other).unwrap();
        assert!(age::decrypt(&other, &sealed).is_err());
        assert!(age::decrypt(&identity, b"not age at all").is_err());
    }

    #[test]
    fn sealed_size_bounds_the_ciphertext() {
        let (secret, _) = generate();
        let recipient = Identity::from_str(&secret).unwrap().to_public();
        for n in [0, 1, 65_535, 65_536, 65_537, 3 * 65_536 + 7] {
            let sealed = age::encrypt(&recipient, &vec![7u8; n]).unwrap();
            assert!(sealed.len() as u64 <= sealed_size(n as u64), "{n}");
        }
    }
}
