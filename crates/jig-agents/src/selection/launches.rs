//! Coordinate only the final ranking and reservation, after concurrent inspection.
use std::fs::TryLockError;
use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use super::state;
use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};

const LIFETIME_SECONDS: i64 = 300;

#[derive(Serialize, Deserialize)]
struct Launch {
    key: String,
    at: i64,
    id: String,
}

// Deduplicate homes with the same known login. Ignore timestamp jitter in
// repeated provider samples. A changed balance starts a new set of reservations.
pub(super) fn key(
    provider: &str,
    path: &Path,
    credential_mode: Option<&str>,
    details: &Value,
    now: i64,
) -> String {
    let mut hash = Sha256::new();
    hash.update(provider);
    if let Some(email) = details["account"]["email"]
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        hash.update(b"\0email\0");
        hash.update(email.to_lowercase());
    } else {
        hash.update(b"\0path\0");
        hash.update(path.as_os_str().as_encoded_bytes());
        if let Some(mode) = credential_mode {
            hash.update(b"\0mode\0");
            hash.update(mode);
        }
    }
    // A sorted multiset preserves duplicate anonymous scopes and ignores the
    // order in which the provider returned independent quota pools.
    let mut windows = Vec::new();
    for bucket in details["rate_limits"].as_array().into_iter().flatten() {
        let pool = bucket
            .get("reservation_scope")
            .unwrap_or(&bucket["id"])
            .to_string();
        for slot in ["primary", "secondary"] {
            let window = &bucket[slot];
            if let Some(used) = window["used_percent"].as_f64() {
                windows.push((
                    pool.clone(),
                    slot,
                    window["duration_minutes"].as_u64(),
                    used.to_bits(),
                    window["resets_at"].as_i64().is_some_and(|at| at <= now),
                ));
            }
        }
    }
    windows.sort_unstable();
    hash.update(b"\0windows-v2\0");
    hash.update(
        serde_json::to_vec(&windows).expect("quota identifiers and integer balances serialize"),
    );
    format!("{:x}", hash.finalize())
}

#[derive(Default)]
pub(super) struct Ledger {
    root: PathBuf,
    _lock: Option<File>,
    entries: Vec<Launch>,
}

impl Ledger {
    pub fn open(root: PathBuf, write: bool, cancelled: &dyn Fn() -> bool) -> Result<Self> {
        let lock = if write {
            fs::create_dir_all(&root)?;
            let file = state::open_lock(&root)?;
            let start = Instant::now();
            loop {
                match file.try_lock() {
                    Ok(()) => break,
                    Err(TryLockError::WouldBlock) => {
                        if cancelled() || start.elapsed() >= Duration::from_secs(3) {
                            bail!("Could not acquire the automatic launch lock");
                        }
                        std::thread::sleep(Duration::from_millis(10));
                    }
                    Err(TryLockError::Error(err)) => return Err(err.into()),
                }
            }
            Some(file)
        } else {
            // Atomic replacement gives previews a snapshot without creating files.
            None
        };
        let mut entries: Vec<Launch> = match state::read_optional(&root, "recent.json")? {
            Some(bytes) => {
                serde_json::from_slice(&bytes).context("Invalid recent launch record")?
            }
            None => Vec::new(),
        };
        let now = chrono::Utc::now().timestamp();
        entries.retain(|entry| (0..LIFETIME_SECONDS).contains(&now.saturating_sub(entry.at)));
        Ok(Self {
            root,
            _lock: lock,
            entries,
        })
    }

    pub fn count(&self, key: &str) -> usize {
        self.entries.iter().filter(|entry| entry.key == key).count()
    }

    fn save(&self) -> Result<()> {
        let file = tempfile::NamedTempFile::new_in(&self.root)?;
        serde_json::to_writer(&file, &self.entries)?;
        // Never publish a ledger that the next launch cannot read.
        ensure!(
            file.as_file().metadata()?.len() <= state::JSON_LIMIT,
            "auto-launch/recent.json would exceed the size limit"
        );
        file.persist(self.root.join("recent.json"))?;
        Ok(())
    }

    fn remove(&mut self, id: &str) -> Result<()> {
        let before = self.entries.len();
        self.entries.retain(|entry| entry.id != id);
        if self.entries.len() != before {
            self.save()
                .context("Could not save auto-launch/recent.json")?;
        }
        Ok(())
    }

    pub fn reserve(&mut self, key: String) -> Result<Option<Reservation>> {
        if self._lock.is_none() {
            return Ok(None);
        }
        let now = chrono::Utc::now();
        let id = format!("{}-{now}", std::process::id());
        self.entries.push(Launch {
            key,
            at: now.timestamp(),
            id: id.clone(),
        });
        self.save()?;
        Ok(Some(Reservation {
            root: self.root.clone(),
            id,
        }))
    }
}

/// Undo a failed preparation or handoff. A successful Unix exec replaces the
/// process without running destructors. Other platforms commit after spawning.
pub struct Reservation {
    root: PathBuf,
    id: String,
}

impl Reservation {
    pub fn commit(mut self) {
        self.id.clear();
    }

    /// Report rollback failures to the caller. Consume the pending ID before
    /// opening the ledger so Drop cannot repeat a failed lock wait.
    pub fn rollback(mut self) -> Result<()> {
        self.rollback_pending()
    }

    fn rollback_pending(&mut self) -> Result<()> {
        if self.id.is_empty() {
            return Ok(());
        }
        let id = std::mem::take(&mut self.id);
        let mut ledger = Ledger::open(self.root.clone(), true, &|| false)
            .context("Could not reopen automatic launch state")?;
        ledger.remove(&id)
    }
}

impl Drop for Reservation {
    fn drop(&mut self) {
        // Last resort for unwinding and signal redelivery.
        let _ = self.rollback_pending();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn reservations_track_identified_windows_independently_of_order() {
        let group =
            |id, used| json!({"id":id, "primary":{"used_percent":used,"duration_minutes":300}});
        let a = group("a", 10);
        let b = group("b", 20);
        let fingerprint = |rows| {
            key(
                "agy",
                Path::new("ExampleHome"),
                None,
                &json!({"rate_limits":rows}),
                0,
            )
        };
        let original = fingerprint(json!([a, b]));
        assert_eq!(original, fingerprint(json!([b, a])));
        assert_ne!(original, fingerprint(json!([a, group("other", 20)])));
        assert_ne!(
            original,
            fingerprint(json!([group("a", 20), group("b", 10)]))
        );
        assert_ne!(
            original,
            fingerprint(
                json!([a,{"id":"b","secondary":{"used_percent":20,"duration_minutes":10080}}])
            )
        );
    }

    #[test]
    fn explicit_rollback_removes_only_the_pending_launch() {
        let root = tempfile::tempdir().unwrap();
        let open = || Ledger::open(root.path().to_owned(), true, &|| false).unwrap();
        let pending = open().reserve("example".into()).unwrap().unwrap();
        open().reserve("example".into()).unwrap().unwrap().commit();
        pending.rollback().unwrap();
        assert_eq!(open().count("example"), 1);
    }

    #[test]
    fn rollback_propagates_failure_to_replace_the_ledger() {
        let root = tempfile::tempdir().unwrap();
        let mut ledger = Ledger::open(root.path().to_owned(), true, &|| false).unwrap();
        ledger.reserve("example".into()).unwrap().unwrap().commit();
        let id = ledger.entries[0].id.clone();
        let path = root.path().join("recent.json");
        fs::rename(&path, root.path().join("previous.json")).unwrap();
        fs::create_dir(&path).unwrap();
        let error = ledger.remove(&id).unwrap_err();
        assert!(
            error
                .to_string()
                .contains("Could not save auto-launch/recent.json")
        );
    }

    #[test]
    fn reservations_share_login_identity_and_expire_or_roll_back() {
        let details = json!({"account":{"email":"person@example.com"}});
        let key_for = |name| key("example", Path::new(name), None, &details, 0);
        let account = key_for("ExampleHome");
        assert_eq!(account, key_for("ExampleAlias"));
        let root = tempfile::tempdir().unwrap();
        let open = || Ledger::open(root.path().to_owned(), true, &|| false).unwrap();
        let reservation = open().reserve(account.clone()).unwrap().unwrap();
        assert_eq!(open().count(&account), 1);
        drop(reservation);
        assert_eq!(open().count(&account), 0);
        open().reserve(account.clone()).unwrap().unwrap().commit();
        {
            let mut ledger = open();
            ledger.entries[0].at -= LIFETIME_SECONDS;
            ledger.save().unwrap();
        }
        assert_eq!(open().count(&account), 0);
        let data = fs::read_to_string(root.path().join("recent.json")).unwrap();
        assert!(!data.contains("person@example.com"));
    }
}
