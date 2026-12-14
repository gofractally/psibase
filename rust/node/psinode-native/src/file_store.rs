//! `FileStore.{hpp,cpp}` (plan T29, the part `psitest` needs): plain files
//! of node-local services, beside the node's database. They are node
//! state, not chain state: a service reaches them only in subjective
//! execution (`fileAppend`, `fileCommit`, `fileRemove`, `fileSize`,
//! `fileRead`).
//!
//! A service writes a file under a pending name, in as many appends as it
//! likes, and then commits it under its final name (a rename, after the
//! bytes are on disk). Names are lower-case letters and digits, at most 128
//! of them; a file is at
//! `<root>/<service>/files|pending/<first two characters>/<name>`.
//!
//! Every `SystemContext` has the store of its database's directory,
//! `<db>/files`, as the C++ has (`SystemContext.cpp`), with the same
//! layout, so that a database can be moved between the two nodes with its
//! files. `psitest` gives each chain a directory of its own. (The host
//! files a node lets services read are another thing: `mount.rs`.)

use psibase::AccountNumber;
use std::io::Write;
use std::os::unix::fs::{FileExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

pub struct FileStore {
    root: PathBuf,
}

impl FileStore {
    pub fn new(root: impl Into<PathBuf>) -> FileStore {
        FileStore { root: root.into() }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// C++ `validName`
    pub fn valid_name(name: &[u8]) -> bool {
        !name.is_empty()
            && name.len() <= 128
            && name
                .iter()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
    }

    fn path(&self, service: AccountNumber, name: &[u8], pending: bool) -> PathBuf {
        // (A valid name is ASCII.)
        let name = String::from_utf8_lossy(name);
        // Two characters of fan-out keep directories small.
        let shard = &name[..name.len().min(2)];
        self.root
            .join(service.to_string())
            .join(if pending { "pending" } else { "files" })
            .join(shard)
            .join(&*name)
    }

    /// Appends to the pending file `name`. Returns its size afterwards.
    pub fn append(&self, service: AccountNumber, name: &[u8], data: &[u8]) -> Option<u64> {
        if !Self::valid_name(name) {
            return None;
        }
        let file = self.path(service, name, true);
        std::fs::create_dir_all(file.parent()?).ok()?;
        let mut f = std::fs::OpenOptions::new()
            .append(true)
            .create(true)
            .mode(0o644)
            .open(&file)
            .ok()?;
        f.write_all(data).ok()?;
        Some(f.metadata().ok()?.len())
    }

    /// The pending file becomes the file `final_name`. If that file is
    /// already there the pending one is dropped.
    pub fn commit(&self, service: AccountNumber, pending: &[u8], final_name: &[u8]) -> bool {
        if !Self::valid_name(pending) || !Self::valid_name(final_name) {
            return false;
        }
        let from = self.path(service, pending, true);
        let to = self.path(service, final_name, false);
        {
            // What was written has to be on disk before the name says it
            // is there.
            let Ok(f) = std::fs::File::open(&from) else {
                return false;
            };
            if f.sync_all().is_err() {
                return false;
            }
        }
        if to.exists() {
            let _ = std::fs::remove_file(&from);
            return true;
        }
        let Some(parent) = to.parent() else {
            return false;
        };
        if std::fs::create_dir_all(parent).is_err() {
            return false;
        }
        std::fs::rename(&from, &to).is_ok()
    }

    pub fn remove(&self, service: AccountNumber, name: &[u8], pending: bool) -> bool {
        if !Self::valid_name(name) {
            return false;
        }
        let path = self.path(service, name, pending);
        // (std::filesystem::remove: a file, or an empty directory.)
        match std::fs::symlink_metadata(&path) {
            Ok(meta) if meta.is_dir() => std::fs::remove_dir(&path).is_ok(),
            Ok(_) => std::fs::remove_file(&path).is_ok(),
            Err(_) => false,
        }
    }

    pub fn size(&self, service: AccountNumber, name: &[u8], pending: bool) -> Option<u64> {
        if !Self::valid_name(name) {
            return None;
        }
        let meta = std::fs::metadata(self.path(service, name, pending)).ok()?;
        meta.is_file().then_some(meta.len())
    }

    /// The committed file `name`, open for reading (C++ `open`): a node
    /// sends a reply's body from it. A file that is removed while it is
    /// being sent is sent to its end.
    pub fn open(&self, service: AccountNumber, name: &[u8]) -> Option<std::fs::File> {
        if !Self::valid_name(name) {
            return None;
        }
        let file = std::fs::File::open(self.path(service, name, false)).ok()?;
        file.metadata().ok()?.is_file().then_some(file)
    }

    /// Where the committed file `name` is and how long it is now, if it is
    /// there: for a reply whose body is parts of many files, each opened
    /// when its turn comes.
    pub fn located(&self, service: AccountNumber, name: &[u8]) -> Option<(PathBuf, u64)> {
        if !Self::valid_name(name) {
            return None;
        }
        let path = self.path(service, name, false);
        let meta = std::fs::metadata(&path).ok()?;
        meta.is_file().then(|| (path, meta.len()))
    }

    /// At most `length` bytes of the file `name` from `offset`.
    pub fn read(
        &self,
        service: AccountNumber,
        name: &[u8],
        offset: u64,
        length: usize,
    ) -> Option<Vec<u8>> {
        if !Self::valid_name(name) {
            return None;
        }
        let f = std::fs::File::open(self.path(service, name, false)).ok()?;
        let total = f.metadata().ok()?.len();
        let offset = offset.min(total);
        let length = (length as u64).min(total - offset) as usize;
        let mut result = vec![0u8; length];
        let mut done = 0;
        while done < length {
            match f.read_at(&mut result[done..], offset + done as u64) {
                Ok(0) => break,
                Ok(n) => done += n,
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(_) => return None,
            }
        }
        result.truncate(done);
        Some(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_is_appended_committed_read_and_removed() {
        let root =
            std::env::temp_dir().join(format!("psinode-rs-filestore-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let store = FileStore::new(&root);
        let service: AccountNumber = "x-ipfs".parse().unwrap();
        assert!(!FileStore::valid_name(b""));
        assert!(!FileStore::valid_name(b"Upper"));
        assert!(!FileStore::valid_name(b"a/b"));
        assert!(!FileStore::valid_name(&[b'a'; 129]));
        assert!(FileStore::valid_name(&[b'a'; 128]));
        assert_eq!(store.append(service, b"../x", b"no"), None);
        assert_eq!(store.append(service, b"up1", b"hello "), Some(6));
        assert_eq!(store.append(service, b"up1", b"world"), Some(11));
        assert_eq!(store.size(service, b"up1", true), Some(11));
        assert_eq!(store.size(service, b"up1", false), None);
        assert_eq!(store.read(service, b"abc", 0, 100), None);
        assert!(store.commit(service, b"up1", b"abc"));
        assert!(root.join("x-ipfs/files/ab/abc").is_file());
        assert_eq!(store.size(service, b"up1", true), None);
        assert_eq!(store.read(service, b"abc", 0, 100).unwrap(), b"hello world");
        assert_eq!(store.read(service, b"abc", 6, 3).unwrap(), b"wor");
        // Open for a reply: the committed file only, by a valid name only
        assert_eq!(
            store
                .open(service, b"abc")
                .unwrap()
                .metadata()
                .unwrap()
                .len(),
            11
        );
        assert!(store.open(service, b"up1").is_none());
        assert!(store.open(service, b"../abc").is_none());
        assert_eq!(store.read(service, b"abc", 100, 3).unwrap(), b"");
        // A second commit to a name that is there drops the pending file.
        assert_eq!(store.append(service, b"up2", b"other"), Some(5));
        assert!(store.commit(service, b"up2", b"abc"));
        assert_eq!(store.size(service, b"up2", true), None);
        assert_eq!(store.read(service, b"abc", 0, 100).unwrap(), b"hello world");
        assert!(!store.commit(service, b"up3", b"abc"));
        assert!(store.remove(service, b"abc", false));
        assert!(!store.remove(service, b"abc", false));
        let _ = std::fs::remove_dir_all(&root);
    }
}
