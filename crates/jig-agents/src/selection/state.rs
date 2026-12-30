//! Automatic selection runs under signal supervision. Reject special files
//! before reading, even if a path changes between discovery and open.
use std::fs::{File, OpenOptions};
use std::io::{self, Read};
use std::path::Path;

use anyhow::{Context, Result, ensure};

pub(super) const JSON_LIMIT: u64 = 4 * 1024 * 1024;

fn open_regular(path: &Path, options: &mut OpenOptions) -> io::Result<File> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NONBLOCK | libc::O_NOCTTY);
    }
    let file = options.open(path)?;
    if !file.metadata()?.is_file() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "expected a regular file",
        ));
    }
    Ok(file)
}

pub(super) fn open_lock(root: &Path) -> Result<File> {
    open_regular(
        &root.join("lock"),
        File::options().create(true).append(true),
    )
    .context("Could not open auto-launch/lock")
}

pub(super) fn read_optional(root: &Path, name: &str) -> Result<Option<Vec<u8>>> {
    let file = match open_regular(&root.join(name), File::options().read(true)) {
        Ok(file) => file,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => {
            return Err(error).with_context(|| format!("Could not open auto-launch/{name}"));
        }
    };
    let mut bytes = Vec::new();
    file.take(JSON_LIMIT + 1)
        .read_to_end(&mut bytes)
        .with_context(|| format!("Could not read auto-launch/{name}"))?;
    ensure!(
        bytes.len() as u64 <= JSON_LIMIT,
        "auto-launch/{name} exceeds the {JSON_LIMIT}-byte limit"
    );
    Ok(Some(bytes))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::selection::{launches::Ledger, ranking};

    #[test]
    fn both_json_files_are_bounded_even_when_the_extra_bytes_are_whitespace() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        for (name, value) in [("weights.json", "{}"), ("recent.json", "[]")] {
            let path = root.join(name);
            let mut bytes = value.as_bytes().to_vec();
            bytes.resize(JSON_LIMIT as usize, b' ');
            std::fs::write(&path, &bytes).unwrap();
            assert_eq!(
                read_optional(root, name).unwrap().unwrap().len(),
                bytes.len()
            );
            bytes.push(b' ');
            std::fs::write(&path, &bytes).unwrap();
        }
        assert!(ranking::weights(root, "example").is_err());
        for write in [false, true] {
            assert!(Ledger::open(root.to_owned(), write, &|| false).is_err());
        }
    }
}
