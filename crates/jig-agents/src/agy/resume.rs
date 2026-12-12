use std::collections::HashSet;
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;

use anyhow::{Context, Result, bail};
use cap_fs_ext::MetadataExt;

use super::home::{APP_DIR, Home, LoginId, discover, display, missing};

pub fn normalize_session_id(session: &str) -> Result<String> {
    crate::session_id::normalize(session, "Antigravity")
}

pub(super) fn lookup(
    session: &str,
    cancelled: &(dyn Fn() -> bool + Sync),
    progress: &mut dyn FnMut(usize, usize),
) -> Result<Home> {
    let id = normalize_session_id(session)?;
    let homes = discover(cancelled)?;
    let absent = homes.lookup_absences();
    let mut complete = absent.is_some();
    let mut warnings = homes.warning_messages();
    let mut routes = homes.into_routes();
    let total = routes.len();
    let mut observations = Vec::with_capacity(total);
    progress(0, total);
    for (i, home) in routes.iter().enumerate() {
        anyhow::ensure!(!cancelled(), "Antigravity session lookup was cancelled");
        match conversation_files(home, &id) {
            Ok(files) => observations.push((home.clone(), files)),
            Err(error) => {
                complete = false;
                warnings.push(format!("{error:#}"));
            }
        }
        progress(i + 1, total);
    }
    let matches = matching_routes(
        observations
            .iter()
            .map(|(home, files)| (home.login_id(), *files)),
    );
    // When coverage is complete, the observations and routes have the same indices.
    // Recheck the route that will be handed to agy last.
    if complete && let [owner] = matches.as_slice() {
        observations.swap(*owner, total - 1);
    }
    let session = ResolvedSession {
        id,
        observations,
        absent: absent.unwrap_or_default(),
    };
    // A definitive miss and a unique match rely on the same coverage.
    if complete
        && matches.len() <= 1
        && let Err(error) = session.verify(cancelled)
    {
        warnings.push(format!("{error:#}"));
        complete = false;
    }
    anyhow::ensure!(!cancelled(), "Antigravity session lookup was cancelled");
    let reason = match matches.as_slice() {
        [index] if complete => {
            let mut owner = routes.swap_remove(*index);
            owner.resolved_session = Some(Arc::new(session));
            return Ok(owner);
        }
        [_, _, ..] => "was found in multiple homes",
        _ if !complete => "could not be resolved because lookup coverage was incomplete",
        _ => "was not found",
    };
    let checked = routes
        .iter()
        .map(|home| display(home.path()))
        .collect::<Vec<_>>()
        .join(", ");
    let id = session.id;
    warnings.insert(0, format!(
        "Antigravity conversation {id} {reason}; checked homes: {checked}. Pass --home HOME to choose explicitly."
    ));
    bail!("{}", warnings.join("\n"))
}

type FileId = (u64, u64);
type ConversationFiles = [Option<FileId>; 2];

// A single login can expose distinct stores through different mount routes.
// Only deduplicate matches, never the observations used to verify coverage.
fn matching_routes(routes: impl Iterator<Item = (LoginId, ConversationFiles)>) -> Vec<usize> {
    let mut seen = HashSet::new();
    routes
        .enumerate()
        .filter_map(|(index, (login, files))| {
            (files.iter().any(Option::is_some) && seen.insert((login, files))).then_some(index)
        })
        .collect()
}

pub(super) struct ResolvedSession {
    id: String,
    observations: Vec<(Home, ConversationFiles)>,
    absent: Vec<PathBuf>,
}

impl ResolvedSession {
    pub(super) fn verify(&self, cancelled: &(dyn Fn() -> bool + Sync)) -> Result<()> {
        for path in &self.absent {
            anyhow::ensure!(!cancelled(), "Antigravity session lookup was cancelled");
            let absent = match fs::metadata(path) {
                Ok(meta) => !meta.is_dir(),
                Err(error) => missing(&error),
            };
            anyhow::ensure!(
                absent,
                "Could not confirm absence of Antigravity home {}. Run resume again or pass --home HOME to choose explicitly.",
                display(path)
            );
        }
        for (home, files) in &self.observations {
            anyhow::ensure!(!cancelled(), "Antigravity session lookup was cancelled");
            home.validate_lookup()?;
            anyhow::ensure!(
                conversation_files(home, &self.id)? == *files,
                "Antigravity conversation {} changed in {}. Run resume again or pass --home HOME to choose explicitly.",
                self.id,
                display(home.path())
            );
        }
        Ok(())
    }
}

fn conversation_files(home: &Home, id: &str) -> Result<ConversationFiles> {
    let directory = home.target.join(APP_DIR).join("conversations");
    let inspect = |extension: &str| {
        let name = format!("{id}.{extension}");
        let file = directory.join(&name);
        #[cfg(unix)]
        let metadata = fs::metadata(&file);
        #[cfg(not(unix))]
        let metadata = cap_std::fs::Dir::open_ambient_dir(&directory, cap_std::ambient_authority())
            .and_then(|dir| dir.metadata(&name));
        match metadata {
            Ok(meta) if meta.is_file() => Ok(Some((meta.dev(), meta.ino()))),
            Ok(_) => Ok(None),
            Err(e) if missing(&e) => Ok(None),
            Err(e) => Err(e).with_context(|| format!("Could not inspect {}", display(&file))),
        }
    };
    Ok([inspect("db")?, inspect("pb")?])
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use crate::test_env::{EnvVarGuard, lock_env};
    use std::os::unix::fs::symlink;

    #[test]
    fn simultaneous_stores_require_the_same_login_and_the_same_conversation_files() {
        let login = LoginId::File(1, 2);
        let db = Some((1, 3));
        let pb = Some((1, 4));
        let other = Some((1, 5));
        let owners = |first, second| matching_routes([(login, first), (login, second)].into_iter());
        assert_eq!(owners([None, None], [db, pb]), [1]);
        assert_eq!(owners([db, pb], [db, pb]), [0]);
        assert_eq!(owners([db, pb], [other, pb]), [0, 1]);
        assert_eq!(owners([db, pb], [db, other]), [0, 1]);
        assert_eq!(owners([db, None], [None, pb]), [0, 1]);
        assert_eq!(
            matching_routes([(LoginId::Native, [db, pb]), (login, [db, pb])].into_iter()),
            [0, 1]
        );
    }

    #[test]
    fn a_missing_target_that_returns_during_lookup_invalidates_a_miss() {
        const ID: &str = "2f4c6e8a-1b3d-4f5a-8c7e-9d0b1a2c3e4f";
        let _env = lock_env();
        let root = tempfile::tempdir().unwrap();
        let _home = EnvVarGuard::set("HOME", root.path());
        let target = root.path().join("offline");
        let link = root.path().join(".gemini-work");
        symlink(&target, &link).unwrap();
        let error = lookup(ID, &|| false, &mut |done, total| {
            if done == total {
                let store = target.join(APP_DIR).join("conversations");
                fs::create_dir_all(&store).unwrap();
                fs::write(store.join(format!("{ID}.db")), b"fixture").unwrap();
            }
        })
        .err()
        .unwrap()
        .to_string();
        assert!(error.contains("coverage was incomplete"), "{error}");
        assert_eq!(lookup(ID, &|| false, &mut |_, _| {}).unwrap().path(), link);
    }

    #[test]
    fn aliases_count_once_but_each_route_remains_part_of_the_lookup() {
        const ID: &str = "2f4c6e8a-1b3d-4f5a-8c7e-9d0b1a2c3e4f";
        let _env = lock_env();
        let root = tempfile::tempdir().unwrap();
        let _home = EnvVarGuard::set("HOME", root.path());
        let original = root.path().join(".gemini-a");
        let alias = root.path().join(".gemini-b");
        let other = root.path().join("other");
        for dir in [&original, &other] {
            let store = dir.join(APP_DIR).join("conversations");
            fs::create_dir_all(&store).unwrap();
            fs::write(store.join(format!("{ID}.db")), b"fixture").unwrap();
        }
        symlink(&original, &alias).unwrap();
        let home = lookup(ID, &|| false, &mut |_, _| {}).unwrap();
        assert_eq!(home.path(), original);
        let session = home.resolved_session.unwrap();
        session.verify(&|| false).unwrap();
        fs::remove_file(&alias).unwrap();
        symlink(&other, &alias).unwrap();
        assert!(session.verify(&|| false).is_err());
        let error = lookup(ID, &|| false, &mut |_, _| {}).err().unwrap();
        assert!(error.to_string().contains("multiple homes"));
    }

    #[test]
    fn a_replaced_conversation_store_invalidates_an_unchanged_root_and_filename() {
        const ID: &str = "2f4c6e8a-1b3d-4f5a-8c7e-9d0b1a2c3e4f";
        let _env = lock_env();
        let root = tempfile::tempdir().unwrap();
        let _home = EnvVarGuard::set("HOME", root.path());
        let store = root
            .path()
            .join(".gemini")
            .join(APP_DIR)
            .join("conversations");
        let create = || {
            fs::create_dir_all(&store).unwrap();
            fs::write(store.join(format!("{ID}.db")), b"fixture").unwrap();
        };
        create();
        let home = lookup(ID, &|| false, &mut |_, _| {}).unwrap();
        fs::rename(&store, root.path().join("original")).unwrap();
        create();
        let error = home
            .resolved_session
            .unwrap()
            .verify(&|| false)
            .unwrap_err();
        assert!(error.to_string().contains(ID));
    }

    #[test]
    fn a_conversation_moved_between_stable_homes_invalidates_the_lookup() {
        const ID: &str = "2f4c6e8a-1b3d-4f5a-8c7e-9d0b1a2c3e4f";
        let _env = lock_env();
        let root = tempfile::tempdir().unwrap();
        let _home = EnvVarGuard::set("HOME", root.path());
        let native = root.path().join(".gemini");
        let work = root.path().join(".gemini-work");
        for home in [&native, &work] {
            fs::create_dir_all(home.join(APP_DIR).join("conversations")).unwrap();
        }
        for extension in ["db", "pb"] {
            let file = std::path::Path::new(APP_DIR)
                .join("conversations")
                .join(format!("{ID}.{extension}"));
            fs::write(work.join(&file), b"example").unwrap();
            let error = lookup(ID, &|| false, &mut |done, total| {
                if done == total {
                    fs::rename(work.join(&file), native.join(&file)).unwrap();
                }
            })
            .err()
            .unwrap()
            .to_string();
            assert!(
                error.contains("coverage was incomplete") && error.contains("--home"),
                "{error}"
            );
            assert_eq!(
                lookup(ID, &|| false, &mut |_, _| {}).unwrap().path(),
                native
            );
            fs::remove_file(native.join(file)).unwrap();
        }
    }

    #[test]
    fn a_negative_home_that_changes_after_its_probe_invalidates_uniqueness() {
        const ID: &str = "2f4c6e8a-1b3d-4f5a-8c7e-9d0b1a2c3e4f";
        let _env = lock_env();
        for absent_native in [false, true] {
            let root = tempfile::tempdir().unwrap();
            let _home = EnvVarGuard::set("HOME", root.path());
            let file = std::path::Path::new(APP_DIR)
                .join("conversations")
                .join(format!("{ID}.pb"));
            let winner = root.path().join(".gemini-winner");
            let replacement = root.path().join("replacement");
            for base in [&winner, &replacement] {
                let path = base.join(&file);
                fs::create_dir_all(path.parent().unwrap()).unwrap();
                fs::write(path, b"example").unwrap();
            }
            let route = if absent_native {
                root.path().join(".gemini")
            } else {
                let route = root.path().join(".gemini-other");
                fs::create_dir(root.path().join("original")).unwrap();
                symlink(root.path().join("original"), &route).unwrap();
                route
            };
            let error = lookup(ID, &|| false, &mut |done, total| {
                if done == total {
                    if absent_native {
                        fs::rename(&replacement, &route).unwrap();
                    } else {
                        fs::remove_file(&route).unwrap();
                        symlink(&replacement, &route).unwrap();
                    }
                }
            })
            .err()
            .unwrap()
            .to_string();
            assert!(
                error.contains("coverage was incomplete") && error.contains("--home"),
                "{error}"
            );
            assert!(error.contains("home changed since selection"), "{error}");
            let retry = lookup(ID, &|| false, &mut |_, _| {}).err().unwrap();
            assert!(retry.to_string().contains("multiple homes"));
        }
    }
}
