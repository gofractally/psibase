//! Replacing a file so that a reader (and a node that starts after a crash
//! or a power loss) finds the old contents or the new, never a part of
//! either: the new contents go to a temporary file in the same directory,
//! that file is flushed to the disk, and it is renamed over the old one.
//!
//! The C++ node writes its config file in place (`std::ofstream out(path)`,
//! `programs/psinode/main.cpp`): a stop between the truncation and the last
//! write leaves a short or empty file. This is the Rust node's only.

use std::io::Write;
use std::path::{Path, PathBuf};

/// The temporary file a replacement of `path` is written to. One per
/// process: the node rewrites its config file from one thread.
pub fn temporary_path(path: &Path) -> PathBuf {
    let mut name = std::ffi::OsString::from(".");
    name.push(path.file_name().unwrap_or_default());
    name.push(format!(".tmp.{}", std::process::id()));
    path.with_file_name(name)
}

/// Replaces `path` with `contents`.
///
/// * A symbolic link is followed: the file it names is replaced, the link
///   stays.
/// * The new file has the permissions of the old one (a config file may
///   hold keys and be readable by its owner only); a new file is made with
///   the process's defaults.
/// * On an error the old file is as it was and the temporary file is
///   removed.
pub fn replace_file(path: &Path, contents: &[u8]) -> std::io::Result<()> {
    replace_file_with(path, contents, |_| Ok(()))
}

/// [`replace_file`], with a step between the flush of the temporary file
/// and its rename. For tests: a step that fails is a node that stopped
/// there.
pub fn replace_file_with(
    path: &Path,
    contents: &[u8],
    before_rename: impl FnOnce(&Path) -> std::io::Result<()>,
) -> std::io::Result<()> {
    let target = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let temporary = temporary_path(&target);
    let result = (|| {
        let mut file = std::fs::File::create(&temporary)?;
        if let Ok(old) = std::fs::metadata(&target) {
            file.set_permissions(old.permissions())?;
        }
        file.write_all(contents)?;
        file.sync_all()?;
        drop(file);
        before_rename(&temporary)?;
        std::fs::rename(&temporary, &target)
    })();
    match result {
        Ok(()) => {
            // The rename itself is in the directory: flushed too, so that
            // the new name survives a power loss. A directory that cannot
            // be opened or flushed (some filesystems) does not undo the
            // replacement.
            if let Some(dir) = target.parent() {
                let dir = if dir.as_os_str().is_empty() {
                    Path::new(".")
                } else {
                    dir
                };
                if let Ok(dir) = std::fs::File::open(dir) {
                    let _ = dir.sync_all();
                }
            }
            Ok(())
        }
        Err(e) => {
            let _ = std::fs::remove_file(&temporary);
            Err(e)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "psinode-config-atomic-{name}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn names(dir: &Path) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }

    #[test]
    fn replaces_and_leaves_nothing_behind() {
        let dir = dir("replace");
        let path = dir.join("config");
        // A file that does not exist yet is made.
        replace_file(&path, b"a = 1\n").unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"a = 1\n");
        replace_file(&path, b"a = 2\nb = 3\n").unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"a = 2\nb = 3\n");
        assert_eq!(names(&dir), ["config"]);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// A node that stops after the new contents were written and before
    /// the rename: the config file is the old one, whole.
    #[test]
    fn a_failure_between_write_and_rename_leaves_the_old_file() {
        let dir = dir("failure");
        let path = dir.join("config");
        std::fs::write(&path, b"producer = old\n").unwrap();
        let mut seen = None;
        let error = replace_file_with(&path, b"producer = new\n", |temporary| {
            // The new contents are complete in the temporary file, beside
            // the old file, which nothing has touched.
            seen = Some((
                std::fs::read(temporary).unwrap(),
                std::fs::read(&path).unwrap(),
            ));
            assert_eq!(
                temporary.parent(),
                std::fs::canonicalize(&path).unwrap().parent()
            );
            Err(std::io::Error::other("stopped here"))
        })
        .unwrap_err();
        assert_eq!(error.to_string(), "stopped here");
        assert_eq!(
            seen,
            Some((b"producer = new\n".to_vec(), b"producer = old\n".to_vec()))
        );
        assert_eq!(std::fs::read(&path).unwrap(), b"producer = old\n");
        // (and the temporary file is not left for the next start to trip on)
        assert_eq!(names(&dir), ["config"]);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// A directory that cannot take the temporary file: an error, the old
    /// file as it was.
    #[test]
    fn a_temporary_file_that_cannot_be_made_is_an_error() {
        let dir = dir("unwritable");
        let path = dir.join("missing-directory").join("config");
        assert!(replace_file(&path, b"x").is_err());
        assert_eq!(names(&dir), Vec::<String>::new());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn keeps_the_permissions_and_follows_a_link() {
        use std::os::unix::fs::PermissionsExt;
        let dir = dir("mode");
        let real = dir.join("real-config");
        std::fs::write(&real, b"key = secret\n").unwrap();
        std::fs::set_permissions(&real, std::fs::Permissions::from_mode(0o600)).unwrap();
        let link = dir.join("config");
        std::os::unix::fs::symlink(&real, &link).unwrap();
        replace_file(&link, b"key = secret\nkey = another\n").unwrap();
        assert!(std::fs::symlink_metadata(&link)
            .unwrap()
            .file_type()
            .is_symlink());
        assert_eq!(
            std::fs::read(&real).unwrap(),
            b"key = secret\nkey = another\n"
        );
        assert_eq!(
            std::fs::metadata(&real).unwrap().permissions().mode() & 0o777,
            0o600
        );
        assert_eq!(names(&dir), ["config", "real-config"]);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
