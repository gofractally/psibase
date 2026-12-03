//! The passphrase clpsi makes itself, and where it rests.
//!
//! A key that arrives from the browser ([`crate::signin`]) is kept in the
//! vault under a passphrase, as every key is. Nobody is asked to think of
//! one: clpsi makes it (32 bytes of the system's randomness, base64url),
//! never shows it, and puts it where the next clpsi of this user finds it
//! without asking:
//!
//! 1. the operating system's credential store, where there is one this
//!    program can use without a new dependency: on macOS the user's
//!    Keychain (a generic password; service [`SERVICE`], account
//!    `<the home's path>#<the key's name>`, so that two homes do not
//!    collide). The vault's keys are a home's, not a network's (one key
//!    per name in `keys/`), so the network is not part of the name;
//! 2. else a file, `<home>/passphrases/<the key's name>`: 0600 in a
//!    directory that is 0700, the user's own and not a link; made with
//!    `O_EXCL`. With the file the passphrase adds nothing to the file's
//!    permissions: whoever can read the user's files can read the key's
//!    file and the passphrase beside it. The sign-in screen says so.
//!
//! `$CLPSI_PASSPHRASE_STORE=file` chooses the file whatever the system
//! has: for tests (which must never write into a developer's Keychain)
//! and for a machine where the Keychain is not wanted.
//!
//! A passphrase the user typed or gave in `$CLPSI_PASSPHRASE` is never
//! put here: only one that clpsi made. Only the process that sits at the
//! terminal reads and writes the store ([`Kept::Own`]); a broker process
//! is lent what its terminal has, in the terminal's hello, for as long as
//! that connection lasts ([`Kept::Lent`]), and the vault process sees a
//! passphrase only in a request, as it sees a typed one.

use anyhow::{anyhow, bail, Context, Result};
use std::io::{Read, Write};
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt, PermissionsExt};
use std::path::PathBuf;
use std::sync::Arc;

/// The service the Keychain's items are under.
pub const SERVICE: &str = "clpsi vault";

/// The one line the sign-in screen says where the passphrase rests in a file.
pub const FILE_NOTICE: &str =
    "This terminal keeps the key's passphrase in a file only you can read: anyone who can read your files can use this account from this machine.";

/// A new passphrase: 32 bytes of the system's randomness, as base64url.
pub fn fresh() -> Result<String> {
    Ok(crate::handoff::b64(&crate::handoff::random(32)?))
}

/// A key's name, as the vault takes it: nothing that is a path.
fn checked(name: &str) -> Result<&str> {
    if name.is_empty() || !name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_') {
        bail!("a key's name is letters, digits, - and _: {name}");
    }
    Ok(name)
}

extern "C" {
    #[link_name = "getuid"]
    fn libc_getuid() -> u32;
}

/// A place a passphrase rests in, by the key's name.
pub trait Store: Send + Sync {
    fn put(&self, name: &str, secret: &str) -> Result<()>;
    fn get(&self, name: &str) -> Result<Option<String>>;
    /// True: there was one.
    fn remove(&self, name: &str) -> Result<bool>;
}

/// The file: `<dir>/<name>`, where `dir` is `<home>/passphrases`.
pub struct FileStore {
    pub dir: PathBuf,
}

impl FileStore {
    /// The directory, looked at itself (never through a link): a
    /// directory, this user's, nobody else's to enter. `make`: made where
    /// there is none. `false`: there is none.
    fn directory(&self, make: bool) -> Result<bool> {
        let me = unsafe { libc_getuid() };
        let seen = match std::fs::symlink_metadata(&self.dir) {
            Ok(seen) => seen,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                if !make {
                    return Ok(false);
                }
                if let Some(home) = self.dir.parent() {
                    std::fs::create_dir_all(home)?;
                }
                std::fs::DirBuilder::new().mode(0o700).create(&self.dir).with_context(|| format!("making {}", self.dir.display()))?;
                std::fs::symlink_metadata(&self.dir)?
            }
            Err(error) => return Err(error).with_context(|| format!("looking at {}", self.dir.display())),
        };
        if seen.file_type().is_symlink() || !seen.is_dir() {
            bail!("{} is a link, or not a directory: no passphrase is kept or read there", self.dir.display());
        }
        if seen.uid() != me {
            bail!("{} is somebody else's: no passphrase is kept or read there", self.dir.display());
        }
        if seen.permissions().mode() & 0o077 != 0 {
            // The user's own directory, itself: made theirs alone.
            std::fs::set_permissions(&self.dir, std::fs::Permissions::from_mode(0o700))?;
        }
        Ok(true)
    }
}

impl Store for FileStore {
    fn put(&self, name: &str, secret: &str) -> Result<()> {
        let name = checked(name)?;
        self.directory(true)?;
        // Written beside, in a file that did not exist (`O_EXCL`: a file
        // or a link under that name is not written through), and put in
        // place whole.
        let beside = self.dir.join(format!(".{name}.{}.new", std::process::id()));
        let _ = std::fs::remove_file(&beside);
        let written = (|| -> Result<()> {
            let mut file = std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&beside)?;
            file.write_all(secret.as_bytes())?;
            file.sync_all()?;
            Ok(())
        })();
        if let Err(error) = written.and_then(|_| Ok(std::fs::rename(&beside, self.dir.join(name))?)) {
            let _ = std::fs::remove_file(&beside);
            return Err(error).with_context(|| format!("writing in {}", self.dir.display()));
        }
        Ok(())
    }

    fn get(&self, name: &str) -> Result<Option<String>> {
        let name = checked(name)?;
        if !self.directory(false)? {
            return Ok(None);
        }
        let path = self.dir.join(name);
        let seen = match std::fs::symlink_metadata(&path) {
            Ok(seen) => seen,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(error.into()),
        };
        if !seen.file_type().is_file() || seen.uid() != unsafe { libc_getuid() } || seen.permissions().mode() & 0o077 != 0 {
            bail!("{} is not a file of this user's alone (a link, somebody else's, or readable by others): not read", path.display());
        }
        let mut file = std::fs::File::open(&path)?;
        // What was opened is what was looked at.
        let opened = file.metadata()?;
        if (opened.dev(), opened.ino()) != (seen.dev(), seen.ino()) {
            bail!("{} changed while it was read: not read", path.display());
        }
        let mut text = String::new();
        file.read_to_string(&mut text)?;
        Ok(Some(text).filter(|text| !text.is_empty()))
    }

    fn remove(&self, name: &str) -> Result<bool> {
        let name = checked(name)?;
        if !self.directory(false)? {
            return Ok(false);
        }
        match std::fs::remove_file(self.dir.join(name)) {
            Ok(()) => Ok(true),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
            Err(error) => Err(error.into()),
        }
    }
}

#[cfg(target_os = "macos")]
pub mod keychain {
    //! The user's Keychain (the login keychain: the one a program that is
    //! not signed with a developer's identity can use).
    use super::{checked, Store};
    use anyhow::{anyhow, Result};
    use security_framework::os::macos::keychain::SecKeychain;
    use security_framework::passwords::{delete_generic_password, get_generic_password, set_generic_password};
    use std::ffi::c_void;

    const NOT_FOUND: i32 = -25300;

    pub struct Keychain {
        pub service: String,
        /// The home's path: part of an item's account.
        pub home: String,
    }

    impl Keychain {
        fn account(&self, name: &str) -> Result<String> {
            Ok(format!("{}#{}", self.home, checked(name)?))
        }
    }

    /// The system's refusal, without anything of the item.
    fn refused(what: &str, error: security_framework::base::Error) -> anyhow::Error {
        anyhow!("the Keychain did not {what} (its code: {})", error.code())
    }

    impl Store for Keychain {
        /// Never with a question of the system's: a Keychain that would
        /// have to ask (it is locked, or the item is another program's)
        /// refuses instead, and the file is the place.
        fn put(&self, name: &str, secret: &str) -> Result<()> {
            let account = self.account(name)?;
            let _quiet = SecKeychain::disable_user_interaction().map_err(|e| refused("take the passphrase", e))?;
            set_generic_password(&self.service, &account, secret.as_bytes()).map_err(|e| refused("take the passphrase", e))
        }

        /// The system may ask the user here (an item made by another
        /// build of clpsi: "clpsi wants to use your confidential
        /// information…"): that question is the Keychain's protection.
        fn get(&self, name: &str) -> Result<Option<String>> {
            match get_generic_password(&self.service, &self.account(name)?) {
                Ok(bytes) => Ok(String::from_utf8(bytes).ok().filter(|text| !text.is_empty())),
                Err(error) if error.code() == NOT_FOUND => Ok(None),
                Err(error) => Err(refused("give the passphrase", error)),
            }
        }

        /// The system may ask the user here too (an item made by another
        /// build of clpsi is not removed unasked).
        fn remove(&self, name: &str) -> Result<bool> {
            let account = self.account(name)?;
            match delete_generic_password(&self.service, &account) {
                Ok(()) => Ok(true),
                Err(error) if error.code() == NOT_FOUND => Ok(false),
                Err(error) => Err(refused("remove the passphrase", error)),
            }
        }
    }

    #[link(name = "Security", kind = "framework")]
    extern "C" {
        fn SecKeychainCopyDefault(keychain: *mut *const c_void) -> i32;
        fn SecKeychainGetStatus(keychain: *const c_void, status: *mut u32) -> i32;
    }
    #[link(name = "CoreFoundation", kind = "framework")]
    extern "C" {
        fn CFRelease(object: *const c_void);
    }

    /// Whether the user's default keychain is there, unlocked and
    /// writable: asked of the system, which shows nothing for it. (On a
    /// remote shell the login keychain is usually locked: then the file
    /// is the place, and the sign-in screen says so.)
    pub fn usable() -> bool {
        const UNLOCKED: u32 = 1;
        const WRITABLE: u32 = 4;
        unsafe {
            let mut keychain: *const c_void = std::ptr::null();
            if SecKeychainCopyDefault(&mut keychain) != 0 || keychain.is_null() {
                return false;
            }
            let mut status = 0u32;
            let asked = SecKeychainGetStatus(keychain, &mut status);
            CFRelease(keychain);
            asked == 0 && status & UNLOCKED != 0 && status & WRITABLE != 0
        }
    }
}

/// Where a passphrase was put.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    /// The operating system's credential store.
    System,
    File,
}

/// This user's kept passphrases on a home: the system's store where it
/// can be used, and the file.
pub struct Keep {
    system: Option<Box<dyn Store>>,
    file: FileStore,
}

impl Keep {
    /// The store of a home, as this process finds it. Nothing is read or
    /// written by finding it.
    pub fn locate(home: &crate::config::Home) -> Keep {
        let file = FileStore { dir: home.path("passphrases") };
        let wanted = std::env::var("CLPSI_PASSPHRASE_STORE").unwrap_or_default();
        // (Anything but the system's store by name is the file: a word
        // this clpsi does not know never reaches a Keychain.)
        if !wanted.is_empty() && wanted != "keychain" {
            return Keep { system: None, file };
        }
        Keep { system: system_store(home), file }
    }

    /// For tests: a given store (or none) before the file in `dir`.
    #[cfg(test)]
    pub fn with(system: Option<Box<dyn Store>>, dir: PathBuf) -> Keep {
        Keep { system, file: FileStore { dir } }
    }

    /// Whether a passphrase made now would rest in the file.
    pub fn in_file(&self) -> bool {
        self.system.is_none()
    }

    /// Keeps `secret` for the key `name`. The system's store first; where
    /// it refuses, the file (and the caller says so: [`Place::File`]).
    pub fn keep(&self, name: &str, secret: &str) -> Result<Place> {
        checked(name)?;
        if let Some(system) = &self.system {
            match system.put(name, secret) {
                Ok(()) => {
                    // One place: what a file held for this key is stale.
                    let _ = self.file.remove(name);
                    return Ok(Place::System);
                }
                // (What the system still holds for this key, if it does,
                // is stale and another build's: it is not read while the
                // file is there, and goes when the key is signed out.)
                Err(error) => crate::dev_log(&format!("the passphrase of the key `{name}`: {error:#}; it is kept in a file instead")),
            }
        }
        self.file.put(name, secret)?;
        Ok(Place::File)
    }

    /// What is kept for the key `name`: none or one. The file's where
    /// there is one (it is there only where the system's store has none,
    /// or refused and may hold an older one: the file's is the newer);
    /// else the system's. A store that cannot be read is said in the
    /// developer's log, without anything of what it holds.
    pub fn kept(&self, name: &str) -> Vec<String> {
        let read = |what: &str, got: Result<Option<String>>| match got {
            Ok(found) => found,
            Err(error) => {
                crate::dev_log(&format!("the kept passphrase of the key `{name}` ({what}): {error:#}"));
                None
            }
        };
        let found = read("the file", self.file.get(name)).or_else(|| self.system.as_ref().and_then(|system| read("the system's store", system.get(name))));
        found.into_iter().collect()
    }

    /// Removes what is kept for the key `name`, everywhere. True: there
    /// was something. An error: a store did not let go of what it holds
    /// (the rest was removed all the same).
    pub fn forget(&self, name: &str) -> Result<bool> {
        let mut any = false;
        let mut refused = None;
        let mut took = |removed: Result<bool>| match removed {
            Ok(was) => any |= was,
            Err(error) => refused = Some(error),
        };
        took(self.file.remove(name));
        if let Some(system) = &self.system {
            took(system.remove(name));
        }
        match refused {
            Some(error) => Err(error),
            None => Ok(any),
        }
    }
}

#[cfg(target_os = "macos")]
fn system_store(home: &crate::config::Home) -> Option<Box<dyn Store>> {
    if !keychain::usable() {
        return None;
    }
    // The home as the system names it, so that two ways to write one
    // path are one home.
    let home = std::fs::canonicalize(&home.0).unwrap_or_else(|_| home.0.clone());
    Some(Box::new(keychain::Keychain { service: SERVICE.to_string(), home: home.to_string_lossy().to_string() }))
}

/// Linux has a Secret Service and a kernel keyring. The first needs
/// D-Bus (crates this workspace does not have); the second does not last
/// past a restart, and a passphrase nobody knows must. So: the file.
#[cfg(not(target_os = "macos"))]
fn system_store(_home: &crate::config::Home) -> Option<Box<dyn Store>> {
    None
}

/// What a terminal lends the broker process it is attached to, in its
/// hello: held in that process's memory while the connection lasts,
/// never written there.
#[derive(Clone, Default)]
pub struct Lent {
    /// The kept passphrases of the vault's keys: (the key's name, the passphrase).
    pub stored: Vec<(String, String)>,
    /// A new passphrase, for a key that arrives from the browser during
    /// this connection. The terminal keeps it when it is told that a key
    /// was put under it.
    pub fresh: Option<String>,
    /// Whether the terminal would keep it in a file.
    pub in_file: bool,
}

/// What a process that runs a session knows of kept passphrases.
#[derive(Clone, Default)]
pub enum Kept {
    /// Nothing: a script's process, or a broker process with no terminal.
    #[default]
    Nothing,
    /// This process sits at the terminal: it reads and writes the store.
    Own(Arc<Keep>),
    /// A broker process: what the attached terminal lent it.
    Lent(Lent),
}

/// Who wrote a passphrase that a key was put under.
pub enum Wrote {
    Here(Place),
    /// Nobody yet: the terminal does, when this process tells it.
    Terminal,
}

impl Kept {
    /// The kept passphrases of the key `name`, to try in this order.
    pub fn of(&self, name: &str) -> Vec<String> {
        match self {
            Kept::Nothing => Vec::new(),
            Kept::Own(keep) => keep.kept(name),
            Kept::Lent(lent) => lent.stored.iter().filter(|(key, _)| key == name).map(|(_, secret)| secret.clone()).collect(),
        }
    }

    /// A passphrase for a key that is about to arrive, and whether it
    /// will rest in a file. None: this process can keep nothing.
    pub fn fresh(&self) -> Result<Option<(String, bool)>> {
        Ok(match self {
            Kept::Nothing => None,
            Kept::Own(keep) => Some((fresh()?, keep.in_file())),
            Kept::Lent(lent) => lent.fresh.clone().map(|fresh| (fresh, lent.in_file)),
        })
    }

    /// Keeps the passphrase a key is about to be put under.
    pub fn keep(&self, name: &str, secret: &str) -> Result<Wrote> {
        match self {
            Kept::Nothing => Err(anyhow!("this process keeps no passphrase")),
            Kept::Own(keep) => keep.keep(name, secret).map(Wrote::Here),
            Kept::Lent(_) => Ok(Wrote::Terminal),
        }
    }

    /// Removes what this process itself keeps for the key `name`.
    pub fn forget(&self, name: &str) -> bool {
        match self {
            Kept::Own(keep) => match keep.forget(name) {
                Ok(was) => was,
                Err(error) => {
                    crate::dev_log(&format!("removing the kept passphrase of the key `{name}`: {error:#}"));
                    false
                }
            },
            _ => false,
        }
    }
}

/// Unlocks the key `name` with a kept passphrase, trying each. True: it
/// is unlocked.
pub fn unlock_with(vault: &crate::vaultd::VaultClient, name: &str, kept: &[String]) -> bool {
    kept.iter().any(|secret| vault.unlock(name, secret).is_ok())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;
    use std::sync::Mutex;

    /// A store that is nobody's Keychain: a map, which can be told to refuse.
    #[derive(Default)]
    struct Fake {
        items: Arc<Mutex<HashMap<String, String>>>,
        refuses: bool,
    }

    impl Store for Fake {
        fn put(&self, name: &str, secret: &str) -> Result<()> {
            if self.refuses {
                bail!("refused");
            }
            self.items.lock().unwrap().insert(name.to_string(), secret.to_string());
            Ok(())
        }
        fn get(&self, name: &str) -> Result<Option<String>> {
            Ok(self.items.lock().unwrap().get(name).cloned())
        }
        fn remove(&self, name: &str) -> Result<bool> {
            Ok(self.items.lock().unwrap().remove(name).is_some())
        }
    }

    /// A directory of this test's own, moved away when the test is done.
    struct Scratch(PathBuf);

    impl Scratch {
        fn new(tag: &str) -> Scratch {
            let dir = std::env::temp_dir().join(format!("clpsi-keep-{tag}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            Scratch(dir)
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn mode(path: &std::path::Path) -> u32 {
        std::fs::symlink_metadata(path).unwrap().permissions().mode() & 0o777
    }

    #[test]
    fn a_fresh_passphrase_is_32_random_bytes_and_never_the_same_twice() {
        let (one, two) = (fresh().unwrap(), fresh().unwrap());
        assert_eq!(crate::handoff::unb64(&one).unwrap().len(), 32);
        assert_ne!(one, two);
        assert!(one.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_'), "base64url: nothing a shell or a path reads");
    }

    #[test]
    fn the_systems_store_keeps_loads_and_removes_and_nothing_is_written_beside_it() {
        let scratch = Scratch::new("system");
        let items = Arc::new(Mutex::new(HashMap::new()));
        let keep = Keep::with(Some(Box::new(Fake { items: items.clone(), refuses: false })), scratch.0.join("passphrases"));
        assert!(!keep.in_file());
        assert!(keep.kept("alice").is_empty());
        assert_eq!(keep.keep("alice", "one").unwrap(), Place::System);
        assert_eq!(keep.kept("alice"), vec!["one".to_string()]);
        assert!(!scratch.0.join("passphrases").exists(), "no file where the system's store took it");
        // Another key's is another item; keeping again replaces.
        assert!(keep.kept("bob").is_empty());
        keep.keep("alice", "two").unwrap();
        assert_eq!(keep.kept("alice"), vec!["two".to_string()]);
        assert!(keep.forget("alice").unwrap());
        assert!(keep.kept("alice").is_empty() && items.lock().unwrap().is_empty());
        assert!(!keep.forget("alice").unwrap(), "nothing was there the second time");
    }

    #[test]
    fn the_file_is_0600_in_a_0700_directory_and_is_replaced_whole() {
        let scratch = Scratch::new("file");
        let dir = scratch.0.join("passphrases");
        let keep = Keep::with(None, dir.clone());
        assert!(keep.in_file());
        assert!(keep.kept("alice").is_empty() && !dir.exists(), "reading makes nothing");
        assert_eq!(keep.keep("alice", "one").unwrap(), Place::File);
        assert_eq!((mode(&dir), mode(&dir.join("alice"))), (0o700, 0o600));
        assert_eq!(keep.kept("alice"), vec!["one".to_string()]);
        keep.keep("alice", "two").unwrap();
        assert_eq!(keep.kept("alice"), vec!["two".to_string()]);
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1, "nothing is left beside it");
        assert!(keep.forget("alice").unwrap() && !dir.join("alice").exists() && keep.kept("alice").is_empty());
        // A directory others can enter is made the user's alone before it is used.
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o755)).unwrap();
        keep.keep("alice", "three").unwrap();
        assert_eq!(mode(&dir), 0o700);
    }

    #[test]
    fn a_name_that_is_a_path_is_refused() {
        let scratch = Scratch::new("name");
        let keep = Keep::with(None, scratch.0.join("passphrases"));
        for name in ["", "../alice", "a/b", ".", "a b"] {
            assert!(keep.keep(name, "x").is_err(), "{name:?}");
            assert!(keep.kept(name).is_empty());
        }
        assert!(!scratch.0.join("alice").exists());
    }

    #[test]
    fn a_linked_directory_is_refused_and_nothing_is_written_or_read_through_it() {
        let scratch = Scratch::new("link");
        let elsewhere = scratch.0.join("elsewhere");
        std::fs::create_dir_all(&elsewhere).unwrap();
        std::fs::set_permissions(&elsewhere, std::fs::Permissions::from_mode(0o700)).unwrap();
        std::fs::write(elsewhere.join("alice"), "planted").unwrap();
        std::fs::set_permissions(elsewhere.join("alice"), std::fs::Permissions::from_mode(0o600)).unwrap();
        let dir = scratch.0.join("passphrases");
        std::os::unix::fs::symlink(&elsewhere, &dir).unwrap();
        let keep = Keep::with(None, dir.clone());
        let refused = keep.keep("bob", "secret").unwrap_err();
        assert!(format!("{refused:#}").contains("is a link"), "{refused:#}");
        assert!(!elsewhere.join("bob").exists(), "nothing was written through the link");
        assert!(keep.kept("alice").is_empty(), "and nothing is read through it");
        assert!(keep.forget("alice").is_err() && elsewhere.join("alice").exists(), "or removed through it");
    }

    #[test]
    fn a_link_or_a_file_others_can_read_where_the_passphrase_should_be_is_not_read_and_not_written_through() {
        let scratch = Scratch::new("planted");
        let dir = scratch.0.join("passphrases");
        let store = FileStore { dir: dir.clone() };
        store.put("alice", "one").unwrap();
        // Readable by others: not taken for the user's own.
        std::fs::set_permissions(dir.join("alice"), std::fs::Permissions::from_mode(0o644)).unwrap();
        assert!(store.get("alice").is_err());
        // A link under the name: not read; and a put replaces the LINK, not what it leads to.
        let target = scratch.0.join("target");
        std::fs::write(&target, "elsewhere").unwrap();
        std::fs::set_permissions(&target, std::fs::Permissions::from_mode(0o600)).unwrap();
        std::fs::remove_file(dir.join("alice")).unwrap();
        std::os::unix::fs::symlink(&target, dir.join("alice")).unwrap();
        assert!(store.get("alice").is_err());
        store.put("alice", "two").unwrap();
        assert_eq!(std::fs::read_to_string(&target).unwrap(), "elsewhere");
        assert_eq!(store.get("alice").unwrap().as_deref(), Some("two"));
        // The file beside is made with O_EXCL: a link planted under ITS name is removed, not written through.
        let beside = dir.join(format!(".alice.{}.new", std::process::id()));
        std::os::unix::fs::symlink(&target, &beside).unwrap();
        store.put("alice", "three").unwrap();
        assert_eq!(std::fs::read_to_string(&target).unwrap(), "elsewhere");
        assert_eq!(store.get("alice").unwrap().as_deref(), Some("three"));
    }

    #[test]
    fn where_the_systems_store_refuses_the_file_is_the_place_and_the_caller_is_told() {
        let scratch = Scratch::new("refuses");
        let items = Arc::new(Mutex::new(HashMap::from([("alice".to_string(), "older".to_string())])));
        let dir = scratch.0.join("passphrases");
        let keep = Keep::with(Some(Box::new(Fake { items: items.clone(), refuses: true })), dir.clone());
        assert_eq!(keep.keep("alice", "newer").unwrap(), Place::File);
        assert_eq!(mode(&dir.join("alice")), 0o600);
        // Both hold one now: the file's, the newer, is the one; the system's is not even read.
        assert_eq!(items.lock().unwrap().get("alice").map(String::as_str), Some("older"));
        assert_eq!(keep.kept("alice"), vec!["newer".to_string()]);
        assert!(keep.forget("alice").unwrap());
        assert!(keep.kept("alice").is_empty() && items.lock().unwrap().is_empty());
    }

    #[test]
    fn a_broker_process_is_lent_what_its_terminal_has_and_writes_nothing() {
        let lent = Kept::Lent(Lent { stored: vec![("alice".to_string(), "kept".to_string())], fresh: Some("new".to_string()), in_file: true });
        assert_eq!(lent.of("alice"), vec!["kept".to_string()]);
        assert!(lent.of("bob").is_empty());
        assert_eq!(lent.fresh().unwrap(), Some(("new".to_string(), true)));
        assert!(matches!(lent.keep("bob", "new").unwrap(), Wrote::Terminal));
        assert!(!lent.forget("alice"));
        // A process with nothing: no passphrase to put a key under, so none is put.
        let nothing = Kept::Nothing;
        assert!(nothing.of("alice").is_empty() && nothing.fresh().unwrap().is_none() && nothing.keep("alice", "x").is_err());
        // The terminal's own process: a new one each time, kept where its store says.
        let scratch = Scratch::new("own");
        let own = Kept::Own(Arc::new(Keep::with(None, scratch.0.join("passphrases"))));
        let (fresh, in_file) = own.fresh().unwrap().unwrap();
        assert!(in_file && fresh != own.fresh().unwrap().unwrap().0);
        assert!(matches!(own.keep("alice", &fresh).unwrap(), Wrote::Here(Place::File)));
        assert_eq!(own.of("alice"), vec![fresh]);
        assert!(own.forget("alice") && own.of("alice").is_empty());
    }

    /// BY HAND ONLY (`--ignored`), against the real Keychain, under a
    /// throwaway service: never part of a test run. `$CLPSI_KEYCHAIN_PROBE`
    /// is `<service>:<step>`; the service must begin `clpsi-throwaway-`.
    /// Steps: `put`, `get` (the system may ask), `quiet-get` (it may
    /// not: a refusal is printed), `remove`, `cycle`.
    #[cfg(target_os = "macos")]
    #[test]
    #[ignore]
    fn keychain_by_hand() {
        let probe = std::env::var("CLPSI_KEYCHAIN_PROBE").expect("CLPSI_KEYCHAIN_PROBE=<service>:<step>");
        let (service, step) = probe.split_once(':').unwrap();
        assert!(service.starts_with("clpsi-throwaway-"), "a throwaway service only");
        let store = keychain::Keychain { service: service.to_string(), home: "/nowhere/clpsi-throwaway-home".to_string() };
        println!("usable: {}", keychain::usable());
        match step {
            "put" => println!("put: {:?}", store.put("probe", "not-a-secret-a-probe").map_err(|e| format!("{e:#}"))),
            "get" => println!("get: {:?}", store.get("probe").map(|got| got.map(|text| text.len())).map_err(|e| format!("{e:#}"))),
            "quiet-get" => {
                let _quiet = security_framework::os::macos::keychain::SecKeychain::disable_user_interaction().unwrap();
                println!("quiet-get: {:?}", store.get("probe").map(|got| got.map(|text| text.len())).map_err(|e| format!("{e:#}")));
            }
            "remove" => println!("remove: {:?}", store.remove("probe").map_err(|e| format!("{e:#}"))),
            // The whole of `Keep` over the real Keychain: kept there (no
            // file made), read back, removed.
            "cycle" => {
                let scratch = Scratch::new("keychain");
                let keep = Keep::with(Some(Box::new(store)), scratch.0.join("passphrases"));
                let secret = fresh().unwrap();
                println!("keep: {:?}", keep.keep("probe", &secret).map_err(|e| format!("{e:#}")));
                println!("no file: {}", !scratch.0.join("passphrases").exists());
                println!("kept is what was made: {}", keep.kept("probe") == vec![secret]);
                println!("forget: {:?}", keep.forget("probe").map_err(|e| format!("{e:#}")));
                println!("kept after: {}", keep.kept("probe").len());
            }
            other => panic!("no step {other}"),
        }
    }
}
