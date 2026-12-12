//! What this program keeps of the network's files: a directory of blocks
//! named by content id (`<data>/light/blocks/<two characters>/<id>`).
//!
//! It is a cache of public bytes, not a record of what is true: nothing
//! read from it is believed. [`crate::content`] hashes every block again
//! when it reads it, so a file damaged on disk is refused like one
//! damaged on the way. A write is to a temporary name, then a rename.

use std::path::{Path, PathBuf};

pub struct Store {
    dir: PathBuf,
}

/// The name of a block: a content id, and for what a folder or a file's
/// list of chunks is kept as, an ending.
fn is_block_name(name: &str) -> bool {
    name.len() >= 59 && name.len() <= 80 && name.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'.')
}

impl Store {
    pub fn open(dir: &Path) -> std::io::Result<Store> {
        std::fs::create_dir_all(dir)?;
        Ok(Store { dir: dir.to_path_buf() })
    }

    fn path(&self, name: &str) -> Option<PathBuf> {
        // (The last characters of an id are of its hash; the first are the same for every id.)
        is_block_name(name).then(|| self.dir.join(&name[57..59]).join(name))
    }

    pub fn get(&self, name: &str) -> Option<Vec<u8>> {
        std::fs::read(self.path(name)?).ok()
    }

    pub fn has(&self, name: &str) -> bool {
        self.path(name).is_some_and(|path| path.is_file())
    }

    /// Keeps `bytes` under `name`. A failure to keep is not a failure to
    /// serve: the caller has the bytes.
    pub fn put(&self, name: &str, bytes: &[u8]) {
        let Some(path) = self.path(name) else { return };
        let Some(parent) = path.parent() else { return };
        if std::fs::create_dir_all(parent).is_err() {
            return;
        }
        let temporary = parent.join(format!(".{name}.{}", std::process::id()));
        if std::fs::write(&temporary, bytes).is_ok() && std::fs::rename(&temporary, &path).is_err() {
            let _ = std::fs::remove_file(&temporary);
        }
    }

    pub fn remove(&self, name: &str) {
        if let Some(path) = self.path(name) {
            let _ = std::fs::remove_file(path);
        }
    }
}
