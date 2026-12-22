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
//!    Keychain (a generic password; service `clpsi vault`, account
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
//! is lent, for as long as that connection lasts ([`Kept::Lent`]), the
//! passphrase of the ONE key its session signs with (in the terminal's
//! hello) and that of another key only when the user chooses that account
//! there and the process asks its terminal for it ([`lend`]); and the
//! vault process sees a passphrase only in a request, as it sees a typed one.
//!
//! IN MEMORY: no type that holds a passphrase ([`Lent`], [`Kept`],
//! [`Keep`], and those named at the end of this file) is `Debug`, and
//! none is ever formatted into the developer's log: [`never_debug`] makes
//! a `derive(Debug)` on one of them a compile error.

use anyhow::{anyhow, bail, Context, Result};
use std::io::{Read, Write};
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt, PermissionsExt};
use std::path::PathBuf;
use std::sync::Arc;

/// The service the Keychain's items are under.
#[cfg(target_os = "macos")]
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
    if name.is_empty()
        || !name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    {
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
    /// Where this store is, in the user's words ("the Keychain").
    fn place(&self) -> String;
    /// What the user does to remove the item for `name` without clpsi:
    /// one sentence, said when [`Store::remove`] refused.
    fn by_hand(&self, name: &str) -> String;
}

/// Makes it a compile error for a type to be `Debug`: for every type
/// that holds a passphrase, so that none can be formatted into a log, a
/// panic's words or an error. (Two blanket impls of one trait: for a type
/// that is `Debug` both apply, and the compiler cannot choose.)
macro_rules! never_debug {
    ($($holder:ty),+ $(,)?) => {$(
        const _: fn() = || {
            trait NeverDebug<Which> {
                fn checked() {}
            }
            impl<T: ?Sized> NeverDebug<()> for T {}
            #[allow(dead_code)]
            struct ItIsDebug;
            impl<T: ?Sized + std::fmt::Debug> NeverDebug<ItIsDebug> for T {}
            let _ = <$holder as NeverDebug<_>>::checked;
        };
    )+};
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
                std::fs::DirBuilder::new()
                    .mode(0o700)
                    .create(&self.dir)
                    .with_context(|| format!("making {}", self.dir.display()))?;
                std::fs::symlink_metadata(&self.dir)?
            }
            Err(error) => {
                return Err(error).with_context(|| format!("looking at {}", self.dir.display()))
            }
        };
        if seen.file_type().is_symlink() || !seen.is_dir() {
            bail!(
                "{} is a link, or not a directory: no passphrase is kept or read there",
                self.dir.display()
            );
        }
        if seen.uid() != me {
            bail!(
                "{} is somebody else's: no passphrase is kept or read there",
                self.dir.display()
            );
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
            let mut file = std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(0o600)
                .open(&beside)?;
            file.write_all(secret.as_bytes())?;
            file.sync_all()?;
            Ok(())
        })();
        if let Err(error) = written.and_then(|_| Ok(std::fs::rename(&beside, self.dir.join(name))?))
        {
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
        if !seen.file_type().is_file()
            || seen.uid() != unsafe { libc_getuid() }
            || seen.permissions().mode() & 0o077 != 0
        {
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

    fn place(&self) -> String {
        format!("the directory {}", self.dir.display())
    }

    fn by_hand(&self, name: &str) -> String {
        format!("delete the file {} by hand", self.dir.join(name).display())
    }
}

#[cfg(target_os = "macos")]
pub mod keychain {
    //! The user's Keychain (the login keychain: the one a program that is
    //! not signed with a developer's identity can use).
    use super::{checked, Store};
    use anyhow::{anyhow, Result};
    use security_framework::os::macos::keychain::SecKeychain;
    use security_framework::passwords::{
        delete_generic_password, get_generic_password, set_generic_password,
    };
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
            let _quiet = SecKeychain::disable_user_interaction()
                .map_err(|e| refused("take the passphrase", e))?;
            set_generic_password(&self.service, &account, secret.as_bytes())
                .map_err(|e| refused("take the passphrase", e))
        }

        /// The system may ask the user here (an item made by another
        /// build of clpsi: "clpsi wants to use your confidential
        /// information…"): that question is the Keychain's protection.
        fn get(&self, name: &str) -> Result<Option<String>> {
            match get_generic_password(&self.service, &self.account(name)?) {
                Ok(bytes) => Ok(String::from_utf8(bytes)
                    .ok()
                    .filter(|text| !text.is_empty())),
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

        fn place(&self) -> String {
            "the Keychain".to_string()
        }

        fn by_hand(&self, name: &str) -> String {
            let account = self.account(name).unwrap_or_else(|_| name.to_string());
            format!("remove '{}' there by hand (Keychain Access, the login keychain: the item named '{}' whose account is '{account}')", self.service, self.service)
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
/// can be used, and the file. (It gives passphrases out: NEVER `Debug`.)
pub struct Keep {
    system: Option<Box<dyn Store>>,
    file: FileStore,
}

impl Keep {
    /// The store of a home, as this process finds it. Nothing is read or
    /// written by finding it.
    pub fn locate(home: &crate::config::Home) -> Keep {
        let file = FileStore {
            dir: home.path("passphrases"),
        };
        let wanted = std::env::var("CLPSI_PASSPHRASE_STORE").unwrap_or_default();
        // (Anything but the system's store by name is the file: a word
        // this clpsi does not know never reaches a Keychain.)
        if !wanted.is_empty() && wanted != "keychain" {
            return Keep { system: None, file };
        }
        Keep {
            system: system_store(home),
            file,
        }
    }

    /// For tests: a given store (or none) before the file in `dir`.
    #[cfg(test)]
    pub fn with(system: Option<Box<dyn Store>>, dir: PathBuf) -> Keep {
        Keep {
            system,
            file: FileStore { dir },
        }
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
                Err(error) => crate::dev_log(&format!(
                    "the passphrase of the key `{name}`: {error:#}; it is kept in a file instead"
                )),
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
                crate::dev_log(&format!(
                    "the kept passphrase of the key `{name}` ({what}): {error:#}"
                ));
                None
            }
        };
        let found = read("the file", self.file.get(name)).or_else(|| {
            self.system
                .as_ref()
                .and_then(|system| read("the system's store", system.get(name)))
        });
        found.into_iter().collect()
    }

    /// Removes what is kept for the key `name`, everywhere. True: there
    /// was something. An error: a store did not let go of what it holds
    /// (the rest was removed all the same): which, why, and what the user
    /// does about it by hand.
    pub fn forget(&self, name: &str) -> std::result::Result<bool, StillKept> {
        let mut any = false;
        let mut refused = None;
        let mut took = |store: &dyn Store| match store.remove(name) {
            Ok(was) => any |= was,
            Err(error) => {
                refused = Some(StillKept {
                    place: store.place(),
                    by_hand: store.by_hand(name),
                    why: format!("{error:#}"),
                })
            }
        };
        took(&self.file);
        if let Some(system) = &self.system {
            took(system.as_ref());
        }
        match refused {
            Some(still) => Err(still),
            None => Ok(any),
        }
    }

    /// Whether NOTHING is kept for the key `name` any more, as far as
    /// every store says itself: a store that cannot be read is not taken
    /// for an empty one.
    pub fn gone(&self, name: &str) -> bool {
        matches!(self.file.get(name), Ok(None))
            && self
                .system
                .as_ref()
                .map_or(true, |system| matches!(system.get(name), Ok(None)))
    }
}

/// A store did not let go of the passphrase it keeps for a key. Nothing
/// of the passphrase is in it: the place, the store's refusal, and what
/// the user does by hand.
#[derive(Debug)]
pub struct StillKept {
    pub place: String,
    pub by_hand: String,
    pub why: String,
}

impl std::fmt::Display for StillKept {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "it could not be removed from {} ({}): {}",
            self.place, self.why, self.by_hand
        )
    }
}

impl std::error::Error for StillKept {}

/// The vault's side of an account, as signing out needs it (the vault
/// process's client; a test's own).
pub trait Keys {
    /// Whether `secret` opens the key `name`. None: the vault does not say,
    /// because it is LOCKED and opens nothing. Nothing is unlocked by
    /// asking.
    fn opens(&self, name: &str, secret: &str) -> Option<bool>;
    /// THE VAULT FORGETS THE ACCOUNT `name`, locked or not: its key roots
    /// and its unlocked signing key. With `aside` its key is taken out of
    /// the vault's list too: the file is renamed, and where it is now is
    /// answered (none: the vault has no such file).
    fn forget(&self, name: &str, aside: bool) -> Result<Option<PathBuf>>;
    /// Deletes the file a key was put aside as.
    fn discard(&self, name: &str, aside: &std::path::Path) -> Result<()>;
}

/// The account whose key is `name` is signed out of this home. THE VAULT
/// FORGETS IT FIRST, ALWAYS, whether it is locked or not and whatever is
/// kept ([`Keys::forget`]): the account's key roots and its unlocked
/// signing key, so that nothing signs for it and nothing is opened for it
/// until it signs in again.
/// Nobody is asked for anything. Then what clpsi kept for the key is
/// removed, and:
///
/// - the key it opened is put aside (it is no account of this vault any
///   more), and once the passphrase is CONFIRMED gone from every store
///   ([`Keep::gone`]) the file it was put aside as is DELETED: nobody
///   ever knew that passphrase, so nothing can open that file again;
/// - where a store did not let go of the passphrase, the key's file is
///   kept, put aside, and the user is told both: what to remove by hand
///   and where the file is;
/// - A LOCKED VAULT opens nothing, so whether what was kept opens the key
///   is not asked of it: the key is put aside all the same, its file is
///   KEPT, and the user is told where it is;
/// - a key that what was kept does NOT open (it is under a passphrase
///   somebody typed), or for which nothing is kept, stays in the vault:
///   that file is the person's own. (The roots are the vault's, and went.)
///
/// What is returned is said to the USER (not only written in the
/// developer's log): each a sentence of what remains on this machine.
/// Nothing: nothing of the key or its passphrase remains.
pub fn sign_out(keep: &Keep, keys: &dyn Keys, name: &str) -> Vec<String> {
    let kept = keep.kept(name);
    let read = !kept.is_empty();
    // Whether what is kept opens the key: yes, no, or (none) not said by a locked vault.
    let opened = kept.iter().try_fold(false, |opened, secret| {
        Some(opened || keys.opens(name, secret)?)
    });
    drop(kept);
    let mut said = Vec::new();
    let forget = |aside: bool, said: &mut Vec<String>| match keys.forget(name, aside) {
        Ok(aside) => aside,
        Err(error) => {
            // (Said once: where the kept passphrase went unread the vault is asked a second time.)
            let line = format!("the vault did not forget `{name}` ({error:#}): what it holds of the account goes when the vault process ends (`clpsi vault stop`), and the account's key may still be in this terminal's vault (`clpsi key list`)");
            if !said.contains(&line) {
                said.push(line);
            }
            None
        }
    };
    // The vault first: from here on nothing signs for the account and nothing of its roots is answered. Its key
    // goes out of the vault's list with them where what is kept opens it, and where a locked vault did not say.
    let aside = forget(opened != Some(false), &mut said);
    match keep.forget(name) {
        // A store held something it did not give out (the Keychain, for
        // an item of another build's), and let it be removed: whether it
        // opened the key cannot be told any more. The key is put aside,
        // as it was before this; its file is NOT deleted.
        Ok(true) if !read => {
            if let Some(aside) = forget(true, &mut said) {
                said.push(format!(
                    "what clpsi kept for the key `{name}` was removed without having been read (its store did not give it out), so whether it opened the key was not checked: the key's file is kept, put aside as {}. If you never put this key under a passphrase of your own, nothing opens that file and it can be deleted",
                    aside.display()
                ));
            }
        }
        Ok(_) => {
            // (None: the key stays, it is not one that what was kept opens; or the vault did not forget, which is said.)
            let Some(aside) = aside else { return said };
            if !keep.gone(name) {
                said.push(format!(
                    "the passphrase clpsi kept for the key `{name}` could not be confirmed removed: the key's file is kept, put aside as {}; delete it once the passphrase is gone",
                    aside.display()
                ));
            } else if opened.is_none() {
                said.push(format!(
                    "the vault is locked, so whether the passphrase clpsi kept for the key `{name}` opened it was not asked: the key's file is kept, put aside as {}. If you never put this key under a passphrase of your own, nothing opens that file and it can be deleted",
                    aside.display()
                ));
            } else if let Err(error) = keys.discard(name, &aside) {
                said.push(format!("the passphrase of the key `{name}` is removed, so nothing opens its file any more, but the file could not be deleted ({error:#}): delete {} by hand", aside.display()));
            }
        }
        Err(still) => {
            let mut line = format!("the passphrase clpsi kept for the key `{name}` could not be removed from {} ({}): {}.", still.place, still.why, still.by_hand);
            match (&aside, opened) {
                (Some(aside), Some(true)) => line.push_str(&format!(
                    " Until then it still opens the key's file, which is kept, put aside as {}: delete that file too once the passphrase is gone.",
                    aside.display()
                )),
                (Some(aside), _) => line.push_str(&format!(
                    " The vault is locked, so whether it opens the key's file was not asked: that file is kept, put aside as {}.",
                    aside.display()
                )),
                (None, Some(false)) => line.push_str(" The key in the vault is not one it opens, and stays."),
                (None, _) => {}
            }
            said.push(line);
        }
    }
    said
}

/// A SESSION IS SIGNED OUT OF THIS HOME, the home's own or another
/// network's: every name the vault can hold something of it under is
/// signed out ([`sign_out`]). That is its key's name and its account's:
/// the account's key roots are held under the account's name, and a
/// sign-in through the browser makes a key of that name. `places`: the
/// sessions of this home ([`crate::networks::signed_in`]). ANOTHER one
/// that is in the vault under a name signed out here is said: the vault
/// forgot it too, and it signs and opens nothing until it signs in again.
pub fn sign_out_session(
    keep: &Keep,
    keys: &dyn Keys,
    session: &crate::config::Session,
    places: &[crate::networks::Place],
) -> Vec<String> {
    let own = session.api.as_deref().map(crate::networks::address_of);
    let mut names: Vec<&str> = Vec::new();
    for name in [session.key.as_deref(), session.user.as_deref()]
        .into_iter()
        .flatten()
    {
        // (An account's name that can be no key's: the vault holds nothing under it.)
        if crate::vaultd::key_name(name).is_ok() && !names.contains(&name) {
            names.push(name);
        }
    }
    let mut said = Vec::new();
    for name in names {
        said.extend(sign_out(keep, keys, name));
        for place in places {
            let named = |other: &Option<String>| other.as_deref() == Some(name);
            if Some(&place.address) != own.as_ref()
                && (named(&place.session.key) || named(&place.session.user))
            {
                said.push(format!("the session on {} is in this terminal's vault under the name `{name}` too: the vault forgot it with this one, and it signs and opens nothing until it signs in again", place.address));
            }
        }
    }
    said
}

/// SIGNING OUT OF ANOTHER NETWORK (`clpsi logout --network <address>`): the session
/// beside the home's own for `address` is removed, and the vault forgets
/// its account as at every sign-out ([`sign_out_session`]). The session
/// that was there, and what is said to the user; none: nobody was signed
/// in on that network.
pub fn sign_out_side(
    home: &crate::config::Home,
    address: &str,
    keep: &Keep,
    keys: &dyn Keys,
) -> Option<(crate::config::Session, Vec<String>)> {
    let session = crate::networks::remove_side(home, address)?;
    let said = sign_out_session(keep, keys, &session, &crate::networks::signed_in(home));
    Some((session, said))
}

#[cfg(target_os = "macos")]
fn system_store(home: &crate::config::Home) -> Option<Box<dyn Store>> {
    if !keychain::usable() {
        return None;
    }
    // The home as the system names it, so that two ways to write one
    // path are one home.
    let home = std::fs::canonicalize(&home.0).unwrap_or_else(|_| home.0.clone());
    Some(Box::new(keychain::Keychain {
        service: SERVICE.to_string(),
        home: home.to_string_lossy().to_string(),
    }))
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
/// never written there. NEVER `Debug` (it holds passphrases; see
/// [`never_debug`] below), and never formatted into a log.
#[derive(Clone, Default)]
pub struct Lent {
    /// The kept passphrase of ONE key, the one the session signs with:
    /// (the key's name, the passphrase). No other key's is here: the
    /// broker process asks its terminal for another's when the user
    /// chooses that account ([`Kept::asks`]).
    pub stored: Vec<(String, String)>,
    /// A new passphrase, for a key that arrives from the browser during
    /// this connection. The terminal keeps it when it is told that a key
    /// was put under it.
    pub fresh: Option<String>,
    /// Whether the terminal would keep it in a file.
    pub in_file: bool,
}

/// What a terminal lends for a session whose key is `key`: what is kept
/// for THAT key and no other, and a new passphrase for a key to come.
/// (`key` none: a session with no key; only the new one.)
pub fn lend(keep: &Keep, key: Option<&str>) -> Lent {
    Lent {
        stored: key
            .into_iter()
            .flat_map(|key| {
                keep.kept(key)
                    .into_iter()
                    .map(move |secret| (key.to_string(), secret))
            })
            .collect(),
        fresh: fresh().ok(),
        in_file: keep.in_file(),
    }
}

/// What a process that runs a session knows of kept passphrases. NEVER
/// `Debug` (see [`Lent`]).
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
            Kept::Lent(lent) => lent
                .stored
                .iter()
                .filter(|(key, _)| key == name)
                .map(|(_, secret)| secret.clone())
                .collect(),
        }
    }

    /// Whether the terminal is to be asked for what it keeps for the key
    /// `name`: this is a broker process, it was lent something (so the
    /// channel to its terminal is the user's alone), and nothing for
    /// this key (it is not the one the session signs with).
    pub fn asks(&self, name: &str) -> bool {
        matches!(self, Kept::Lent(lent) if !lent.stored.iter().any(|(key, _)| key == name))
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
                    crate::dev_log(&format!(
                        "removing the kept passphrase of the key `{name}`: {error:#}"
                    ));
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

// Every type of this crate that holds a passphrase clpsi made (or one
// that was given): none may be `Debug`. A `derive(Debug)` on any of them
// does not compile.
never_debug!(
    Lent,
    Kept,
    Keep,
    crate::brokerd::Hello,
    crate::brokerd::Loan,
    crate::signin::SignIn,
    crate::driver::Driver,
    crate::vaultd::Ask,
);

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
        /// It does not let go of what it holds (as the Keychain does not
        /// of another build's item).
        holds_on: bool,
    }

    impl Store for Fake {
        fn put(&self, name: &str, secret: &str) -> Result<()> {
            if self.refuses {
                bail!("refused");
            }
            self.items
                .lock()
                .unwrap()
                .insert(name.to_string(), secret.to_string());
            Ok(())
        }
        fn get(&self, name: &str) -> Result<Option<String>> {
            Ok(self.items.lock().unwrap().get(name).cloned())
        }
        fn remove(&self, name: &str) -> Result<bool> {
            if self.holds_on {
                bail!("its code: -25244");
            }
            Ok(self.items.lock().unwrap().remove(name).is_some())
        }
        fn place(&self) -> String {
            "the Keychain".to_string()
        }
        fn by_hand(&self, name: &str) -> String {
            format!("remove 'clpsi vault' there by hand (the item whose account is '/home#{name}')")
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
        std::fs::symlink_metadata(path)
            .unwrap()
            .permissions()
            .mode()
            & 0o777
    }

    #[test]
    fn a_fresh_passphrase_is_32_random_bytes_and_never_the_same_twice() {
        let (one, two) = (fresh().unwrap(), fresh().unwrap());
        assert_eq!(crate::handoff::unb64(&one).unwrap().len(), 32);
        assert_ne!(one, two);
        assert!(
            one.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_'),
            "base64url: nothing a shell or a path reads"
        );
    }

    #[test]
    fn the_systems_store_keeps_loads_and_removes_and_nothing_is_written_beside_it() {
        let scratch = Scratch::new("system");
        let items = Arc::new(Mutex::new(HashMap::new()));
        let keep = Keep::with(
            Some(Box::new(Fake {
                items: items.clone(),
                refuses: false,
                holds_on: false,
            })),
            scratch.0.join("passphrases"),
        );
        assert!(!keep.in_file());
        assert!(keep.kept("alice").is_empty());
        assert_eq!(keep.keep("alice", "one").unwrap(), Place::System);
        assert_eq!(keep.kept("alice"), vec!["one".to_string()]);
        assert!(
            !scratch.0.join("passphrases").exists(),
            "no file where the system's store took it"
        );
        // Another key's is another item; keeping again replaces.
        assert!(keep.kept("bob").is_empty());
        keep.keep("alice", "two").unwrap();
        assert_eq!(keep.kept("alice"), vec!["two".to_string()]);
        assert!(keep.forget("alice").unwrap());
        assert!(keep.kept("alice").is_empty() && items.lock().unwrap().is_empty());
        assert!(
            !keep.forget("alice").unwrap(),
            "nothing was there the second time"
        );
    }

    #[test]
    fn the_file_is_0600_in_a_0700_directory_and_is_replaced_whole() {
        let scratch = Scratch::new("file");
        let dir = scratch.0.join("passphrases");
        let keep = Keep::with(None, dir.clone());
        assert!(keep.in_file());
        assert!(
            keep.kept("alice").is_empty() && !dir.exists(),
            "reading makes nothing"
        );
        assert_eq!(keep.keep("alice", "one").unwrap(), Place::File);
        assert_eq!((mode(&dir), mode(&dir.join("alice"))), (0o700, 0o600));
        assert_eq!(keep.kept("alice"), vec!["one".to_string()]);
        keep.keep("alice", "two").unwrap();
        assert_eq!(keep.kept("alice"), vec!["two".to_string()]);
        assert_eq!(
            std::fs::read_dir(&dir).unwrap().count(),
            1,
            "nothing is left beside it"
        );
        assert!(
            keep.forget("alice").unwrap()
                && !dir.join("alice").exists()
                && keep.kept("alice").is_empty()
        );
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
        std::fs::set_permissions(
            elsewhere.join("alice"),
            std::fs::Permissions::from_mode(0o600),
        )
        .unwrap();
        let dir = scratch.0.join("passphrases");
        std::os::unix::fs::symlink(&elsewhere, &dir).unwrap();
        let keep = Keep::with(None, dir.clone());
        let refused = keep.keep("bob", "secret").unwrap_err();
        assert!(format!("{refused:#}").contains("is a link"), "{refused:#}");
        assert!(
            !elsewhere.join("bob").exists(),
            "nothing was written through the link"
        );
        assert!(
            keep.kept("alice").is_empty(),
            "and nothing is read through it"
        );
        assert!(
            keep.forget("alice").is_err() && elsewhere.join("alice").exists(),
            "or removed through it"
        );
    }

    #[test]
    fn a_link_or_a_file_others_can_read_where_the_passphrase_should_be_is_not_read_and_not_written_through(
    ) {
        let scratch = Scratch::new("planted");
        let dir = scratch.0.join("passphrases");
        let store = FileStore { dir: dir.clone() };
        store.put("alice", "one").unwrap();
        // Readable by others: not taken for the user's own.
        std::fs::set_permissions(dir.join("alice"), std::fs::Permissions::from_mode(0o644))
            .unwrap();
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
        let items = Arc::new(Mutex::new(HashMap::from([(
            "alice".to_string(),
            "older".to_string(),
        )])));
        let dir = scratch.0.join("passphrases");
        let keep = Keep::with(
            Some(Box::new(Fake {
                items: items.clone(),
                refuses: true,
                holds_on: false,
            })),
            dir.clone(),
        );
        assert_eq!(keep.keep("alice", "newer").unwrap(), Place::File);
        assert_eq!(mode(&dir.join("alice")), 0o600);
        // Both hold one now: the file's, the newer, is the one; the system's is not even read.
        assert_eq!(
            items.lock().unwrap().get("alice").map(String::as_str),
            Some("older")
        );
        assert_eq!(keep.kept("alice"), vec!["newer".to_string()]);
        assert!(keep.forget("alice").unwrap());
        assert!(keep.kept("alice").is_empty() && items.lock().unwrap().is_empty());
    }

    #[test]
    fn a_broker_process_is_lent_what_its_terminal_has_and_writes_nothing() {
        let lent = Kept::Lent(Lent {
            stored: vec![("alice".to_string(), "kept".to_string())],
            fresh: Some("new".to_string()),
            in_file: true,
        });
        assert_eq!(lent.of("alice"), vec!["kept".to_string()]);
        assert!(lent.of("bob").is_empty());
        assert_eq!(lent.fresh().unwrap(), Some(("new".to_string(), true)));
        assert!(matches!(lent.keep("bob", "new").unwrap(), Wrote::Terminal));
        assert!(!lent.forget("alice"));
        // A process with nothing: no passphrase to put a key under, so none is put.
        let nothing = Kept::Nothing;
        assert!(
            nothing.of("alice").is_empty()
                && nothing.fresh().unwrap().is_none()
                && nothing.keep("alice", "x").is_err()
        );
        // The terminal's own process: a new one each time, kept where its store says.
        let scratch = Scratch::new("own");
        let own = Kept::Own(Arc::new(Keep::with(None, scratch.0.join("passphrases"))));
        let (fresh, in_file) = own.fresh().unwrap().unwrap();
        assert!(in_file && fresh != own.fresh().unwrap().unwrap().0);
        assert!(matches!(
            own.keep("alice", &fresh).unwrap(),
            Wrote::Here(Place::File)
        ));
        assert_eq!(own.of("alice"), vec![fresh]);
        assert!(own.forget("alice") && own.of("alice").is_empty());
    }

    /// A vault's key files in a directory of the test's own: renamed and
    /// deleted by the vault process's own code ([`crate::vaultd::set_aside`],
    /// [`crate::vaultd::discard_aside`]); `opens_with` is the passphrase
    /// the keys are "under".
    struct Files {
        home: crate::config::Home,
        opens_with: String,
        /// A locked vault: it does not say whether a passphrase opens a key.
        locked: bool,
        /// A vault that cannot be told anything, and why.
        deaf: Option<&'static str>,
        /// What the vault was told to forget, in order: the account, and whether its key's file too.
        forgot: std::cell::RefCell<Vec<(String, bool)>>,
    }

    impl Files {
        fn new(scratch: &Scratch, names: &[&str], opens_with: &str) -> Files {
            std::fs::create_dir_all(scratch.0.join("keys")).unwrap();
            for name in names {
                std::fs::write(scratch.0.join(format!("keys/{name}.key")), "sealed").unwrap();
            }
            Files {
                home: crate::config::Home(scratch.0.clone()),
                opens_with: opens_with.to_string(),
                locked: false,
                deaf: None,
                forgot: Default::default(),
            }
        }

        fn forgot(&self) -> Vec<(String, bool)> {
            self.forgot.take()
        }

        /// The files in `keys/`, sorted.
        fn list(&self) -> Vec<String> {
            let mut names: Vec<String> = std::fs::read_dir(self.home.path("keys"))
                .unwrap()
                .map(|entry| entry.unwrap().file_name().to_string_lossy().to_string())
                .collect();
            names.sort();
            names
        }
    }

    impl Keys for Files {
        fn opens(&self, name: &str, secret: &str) -> Option<bool> {
            (!self.locked).then(|| {
                self.home.path(format!("keys/{name}.key")).exists() && secret == self.opens_with
            })
        }
        fn forget(&self, name: &str, aside: bool) -> Result<Option<PathBuf>> {
            if let Some(why) = self.deaf {
                bail!("{why}");
            }
            self.forgot.borrow_mut().push((name.to_string(), aside));
            if !aside || !self.home.path(format!("keys/{name}.key")).exists() {
                return Ok(None);
            }
            Ok(Some(
                self.home
                    .path("keys")
                    .join(crate::vaultd::set_aside(&self.home, name)?),
            ))
        }
        fn discard(&self, name: &str, aside: &std::path::Path) -> Result<()> {
            crate::vaultd::discard_aside(
                &self.home,
                name,
                &aside.file_name().unwrap_or_default().to_string_lossy(),
            )
        }
    }

    #[test]
    fn signing_out_deletes_the_key_once_its_passphrase_is_confirmed_gone_and_no_other_file() {
        let scratch = Scratch::new("signout");
        let items = Arc::new(Mutex::new(HashMap::new()));
        let keep = Keep::with(
            Some(Box::new(Fake {
                items: items.clone(),
                refuses: false,
                holds_on: false,
            })),
            scratch.0.join("passphrases"),
        );
        let files = Files::new(&scratch, &["alice", "bob"], "made-for-alice");
        keep.keep("alice", "made-for-alice").unwrap();
        keep.keep("bob", "made-for-bob").unwrap();
        // An older key of alice's, put aside before (a replaced key): not this sign-out's to delete.
        std::fs::write(scratch.0.join("keys/alice.aside-1"), "an older one").unwrap();
        let said = sign_out(&keep, &files, "alice");
        assert!(
            said.is_empty(),
            "nothing remains, so nothing is said: {said:?}"
        );
        assert!(keep.kept("alice").is_empty() && keep.gone("alice"));
        // Alice's key is DELETED (not put aside); bob's key, what is kept for him, and the older file: untouched.
        assert_eq!(
            files.list(),
            vec!["alice.aside-1".to_string(), "bob.key".to_string()]
        );
        assert_eq!(keep.kept("bob"), vec!["made-for-bob".to_string()]);
        // The same with the file as the store.
        let keep = Keep::with(None, scratch.0.join("passphrases"));
        keep.keep("bob", "made-for-alice").unwrap();
        assert!(sign_out(&keep, &files, "bob").is_empty());
        assert_eq!(files.list(), vec!["alice.aside-1".to_string()]);
        assert!(!scratch.0.join("passphrases/bob").exists());
    }

    #[test]
    fn where_the_store_does_not_let_go_signing_out_says_so_to_the_user_and_keeps_the_key_put_aside()
    {
        let scratch = Scratch::new("holds-on");
        let items = Arc::new(Mutex::new(HashMap::from([(
            "alice".to_string(),
            "made-for-alice".to_string(),
        )])));
        let keep = Keep::with(
            Some(Box::new(Fake {
                items: items.clone(),
                refuses: false,
                holds_on: true,
            })),
            scratch.0.join("passphrases"),
        );
        let files = Files::new(&scratch, &["alice"], "made-for-alice");
        let said = sign_out(&keep, &files, "alice");
        // Said to the user, in words: what was not removed, from where, what to do by hand, and where the key's file is.
        assert_eq!(said.len(), 1, "{said:?}");
        let aside = files.list();
        assert!(
            aside.len() == 1 && aside[0].starts_with("alice.aside-"),
            "the key is no longer the vault's, and its file is KEPT: {aside:?}"
        );
        for part in [
            "the passphrase clpsi kept for the key `alice` could not be removed from the Keychain",
            "remove 'clpsi vault' there by hand",
            "its code: -25244",
            "it still opens the key's file, which is kept, put aside as",
            aside[0].as_str(),
        ] {
            assert!(said[0].contains(part), "{part}: {}", said[0]);
        }
        assert!(
            !said[0].contains("made-for-alice"),
            "nothing of the passphrase is in what is said"
        );
        assert_eq!(items.lock().unwrap().len(), 1, "it is still kept");
        // The refusal as `Keep::forget` gives it (what `clpsi key passphrase` says): the same words.
        let still = keep.forget("alice").unwrap_err();
        assert!(
            still
                .to_string()
                .contains("could not be removed from the Keychain")
                && still.to_string().contains("by hand"),
            "{still}"
        );
    }

    #[test]
    fn signing_out_leaves_a_key_that_is_under_a_passphrase_somebody_typed() {
        let scratch = Scratch::new("typed");
        let keep = Keep::with(None, scratch.0.join("passphrases"));
        let files = Files::new(&scratch, &["alice", "bob"], "typed-by-the-user");
        // Nothing is kept for alice: her key stays, nothing is said.
        assert!(sign_out(&keep, &files, "alice").is_empty());
        // Something stale is kept for bob (a key of that name from before): it goes; the key it does not open stays.
        keep.keep("bob", "of-a-key-from-before").unwrap();
        assert!(sign_out(&keep, &files, "bob").is_empty());
        assert!(keep.gone("bob"));
        assert_eq!(
            files.list(),
            vec!["alice.key".to_string(), "bob.key".to_string()]
        );
        // THE VAULT WAS TOLD TO FORGET BOTH ACCOUNTS all the same (their key roots, their unlocked signing
        // keys): each once, and neither with its file.
        assert_eq!(
            files.forgot(),
            vec![("alice".to_string(), false), ("bob".to_string(), false)]
        );
    }

    /// SIGNING OUT WITH THE VAULT LOCKED. The vault does not say whether what clpsi kept opens the key, and is
    /// told to forget the account all the same: with its key's file where something is kept for the key (the
    /// file is put aside and KEPT, and the user is told where it is), without it where nothing is kept (a key
    /// under a passphrase somebody typed stays, and nothing is said).
    #[test]
    fn with_the_vault_locked_the_account_is_forgotten_and_the_key_is_put_aside_kept_and_said() {
        let scratch = Scratch::new("locked");
        let keep = Keep::with(None, scratch.0.join("passphrases"));
        let files = Files {
            locked: true,
            ..Files::new(&scratch, &["alice", "bob"], "made-for-alice")
        };
        keep.keep("alice", "made-for-alice").unwrap();
        let said = sign_out(&keep, &files, "alice");
        let list = files.list();
        assert_eq!(
            (
                list.len(),
                list[0].starts_with("alice.aside-"),
                &list[1][..]
            ),
            (2, true, "bob.key"),
            "alice's key is out of the vault's list and its file is kept: {list:?}"
        );
        assert_eq!(said.len(), 1, "{said:?}");
        for part in [
            "the vault is locked",
            "whether the passphrase clpsi kept for the key `alice` opened it was not asked",
            "the key's file is kept, put aside as",
            list[0].as_str(),
        ] {
            assert!(said[0].contains(part), "{part}: {}", said[0]);
        }
        assert!(keep.gone("alice"), "what was kept for the key is removed");
        assert_eq!(files.forgot(), vec![("alice".to_string(), true)]);
        // Nothing is kept for bob: his key stays where it is, nothing is said, and the vault forgets him too.
        assert!(sign_out(&keep, &files, "bob").is_empty());
        assert_eq!(files.list(), list);
        assert_eq!(files.forgot(), vec![("bob".to_string(), false)]);
    }

    #[test]
    fn with_the_vault_locked_and_a_store_that_does_not_let_go_both_are_said_in_one_sentence() {
        let scratch = Scratch::new("locked-holds-on");
        let items = Arc::new(Mutex::new(HashMap::from([(
            "alice".to_string(),
            "made-for-alice".to_string(),
        )])));
        let keep = Keep::with(
            Some(Box::new(Fake {
                items,
                refuses: false,
                holds_on: true,
            })),
            scratch.0.join("passphrases"),
        );
        let files = Files {
            locked: true,
            ..Files::new(&scratch, &["alice"], "made-for-alice")
        };
        let said = sign_out(&keep, &files, "alice");
        let aside = files.list();
        assert_eq!(said.len(), 1, "{said:?}");
        for part in [
            "the passphrase clpsi kept for the key `alice` could not be removed from the Keychain",
            "The vault is locked, so whether it opens the key's file was not asked: that file is kept, put aside as",
            aside[0].as_str(),
        ] {
            assert!(said[0].contains(part), "{part}: {}", said[0]);
        }
    }

    fn place(address: &str, user: &str, key: &str) -> crate::networks::Place {
        crate::networks::Place {
            address: address.to_string(),
            session: crate::config::Session {
                api: Some(format!("https://{address}")),
                user: Some(user.to_string()),
                key: Some(key.to_string()),
                ..Default::default()
            },
            home: false,
        }
    }

    /// A SESSION'S SIGN-OUT is of every name the vault can hold something of it under: its key's and its
    /// account's, each once; an account's name that can be no key's is not asked of the vault. Another
    /// session of the home that is in the vault under such a name is said, with its network; the session
    /// itself and a session under other names are not.
    #[test]
    fn a_session_is_signed_out_under_its_keys_name_and_its_accounts_and_who_else_went_is_said() {
        let scratch = Scratch::new("session");
        let keep = Keep::with(None, scratch.0.join("passphrases"));
        let files = Files::new(&scratch, &["mine", "alice", "bob"], "typed");
        let places = [
            place("one.example", "alice", "mine"),
            place("two.example", "alice", "other"),
            place("three.example", "carol", "mine"),
            place("four.example", "bob", "bob"),
        ];
        let said = sign_out_session(&keep, &files, &places[0].session, &places);
        assert_eq!(
            files.forgot(),
            vec![("mine".to_string(), false), ("alice".to_string(), false)]
        );
        assert_eq!(said.len(), 2, "{said:?}");
        assert!(
            said[0].contains("the session on three.example is in this terminal's vault under the name `mine` too")
                && said[1].contains("the session on two.example is in this terminal's vault under the name `alice` too"),
            "{said:?}"
        );
        // One name for both: once. An account whose name is no key's name: its key's alone.
        for user in ["bob", "#lahl5g6q6hxia"] {
            let session = place("five.example", user, "bob").session;
            let said = sign_out_session(&keep, &files, &session, &[]);
            assert!(said.is_empty(), "{user}: {said:?}");
            assert_eq!(files.forgot(), vec![("bob".to_string(), false)], "{user}");
        }
    }

    /// A VAULT THAT CANNOT BE TOLD (its process is of another version, or does not start):
    /// the sign-out says so in words, with the vault's own reason and what ends what it holds, and what
    /// was kept for the key is removed all the same.
    #[test]
    fn where_the_vault_does_not_forget_signing_out_says_so_and_why() {
        let scratch = Scratch::new("deaf");
        let keep = Keep::with(None, scratch.0.join("passphrases"));
        let files = Files {
            deaf: Some("the vault process that runs is of another version of clpsi"),
            ..Files::new(&scratch, &["alice"], "made-for-alice")
        };
        keep.keep("alice", "made-for-alice").unwrap();
        let said = sign_out(&keep, &files, "alice");
        assert_eq!(said.len(), 1, "{said:?}");
        for part in [
            "the vault did not forget `alice`",
            "(the vault process that runs is of another version of clpsi)",
            "`clpsi vault stop`",
        ] {
            assert!(said[0].contains(part), "{part}: {}", said[0]);
        }
        assert!(keep.gone("alice"));
        // Asked a second time (what was kept went unread, so the key is asked aside): said once, and the
        // key's file is where it was.
        let keep = Keep::with(
            Some(Box::new(Mute(Mutex::new(true)))),
            scratch.0.join("passphrases"),
        );
        let said = sign_out(&keep, &files, "alice");
        assert_eq!(
            (said.len(), files.list()),
            (1, vec!["alice.key".to_string()]),
            "{said:?}"
        );
    }

    /// A store that holds an item it does not give out, and lets it be removed.
    struct Mute(Mutex<bool>);

    impl Store for Mute {
        fn put(&self, _: &str, _: &str) -> Result<()> {
            bail!("refused")
        }
        fn get(&self, _: &str) -> Result<Option<String>> {
            match *self.0.lock().unwrap() {
                true => bail!("its code: -25293"),
                false => Ok(None),
            }
        }
        fn remove(&self, _: &str) -> Result<bool> {
            Ok(std::mem::take(&mut *self.0.lock().unwrap()))
        }
        fn place(&self) -> String {
            "the Keychain".to_string()
        }
        fn by_hand(&self, _: &str) -> String {
            String::new()
        }
    }

    #[test]
    fn what_was_removed_unread_deletes_no_key_the_key_is_put_aside_and_the_user_is_told() {
        let scratch = Scratch::new("mute");
        let keep = Keep::with(
            Some(Box::new(Mute(Mutex::new(true)))),
            scratch.0.join("passphrases"),
        );
        let files = Files::new(&scratch, &["alice"], "unknown");
        assert!(
            !keep.gone("alice"),
            "a store that cannot be read is not taken for an empty one"
        );
        let said = sign_out(&keep, &files, "alice");
        let aside = files.list();
        assert!(
            aside.len() == 1 && aside[0].starts_with("alice.aside-"),
            "{aside:?}"
        );
        assert!(
            said.len() == 1
                && said[0].contains("removed without having been read")
                && said[0].contains(&aside[0]),
            "{said:?}"
        );
    }

    #[test]
    fn a_terminal_lends_what_it_keeps_for_the_sessions_key_and_for_no_other() {
        let scratch = Scratch::new("lend");
        let keep = Keep::with(None, scratch.0.join("passphrases"));
        for (name, secret) in [
            ("alice", "kept-for-alice"),
            ("bob", "kept-for-bob"),
            ("carol", "kept-for-carol"),
        ] {
            keep.keep(name, secret).unwrap();
        }
        let lent = lend(&keep, Some("bob"));
        assert_eq!(
            lent.stored,
            vec![("bob".to_string(), "kept-for-bob".to_string())]
        );
        assert!(lent.in_file && lent.fresh.as_ref().is_some_and(|fresh| fresh.len() == 43));
        let kept = Kept::Lent(lent);
        assert!(kept.of("alice").is_empty() && kept.of("carol").is_empty());
        // The broker process asks its terminal for another key's; not for the one it was lent, and not where it was lent nothing.
        assert!(kept.asks("alice") && !kept.asks("bob"));
        assert!(
            !Kept::Nothing.asks("alice")
                && !Kept::Own(Arc::new(Keep::with(None, scratch.0.join("passphrases"))))
                    .asks("alice")
        );
        // A session with no key: only the new passphrase.
        assert!(lend(&keep, None).stored.is_empty());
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
        let probe =
            std::env::var("CLPSI_KEYCHAIN_PROBE").expect("CLPSI_KEYCHAIN_PROBE=<service>:<step>");
        let (service, step) = probe.split_once(':').unwrap();
        assert!(
            service.starts_with("clpsi-throwaway-"),
            "a throwaway service only"
        );
        let store = keychain::Keychain {
            service: service.to_string(),
            home: "/nowhere/clpsi-throwaway-home".to_string(),
        };
        println!("usable: {}", keychain::usable());
        match step {
            "put" => println!(
                "put: {:?}",
                store
                    .put("probe", "not-a-secret-a-probe")
                    .map_err(|e| format!("{e:#}"))
            ),
            "get" => println!(
                "get: {:?}",
                store
                    .get("probe")
                    .map(|got| got.map(|text| text.len()))
                    .map_err(|e| format!("{e:#}"))
            ),
            "quiet-get" => {
                let _quiet =
                    security_framework::os::macos::keychain::SecKeychain::disable_user_interaction(
                    )
                    .unwrap();
                println!(
                    "quiet-get: {:?}",
                    store
                        .get("probe")
                        .map(|got| got.map(|text| text.len()))
                        .map_err(|e| format!("{e:#}"))
                );
            }
            "remove" => println!(
                "remove: {:?}",
                store.remove("probe").map_err(|e| format!("{e:#}"))
            ),
            // The whole of `Keep` over the real Keychain: kept there (no
            // file made), read back, removed.
            "cycle" => {
                let scratch = Scratch::new("keychain");
                let keep = Keep::with(Some(Box::new(store)), scratch.0.join("passphrases"));
                let secret = fresh().unwrap();
                println!(
                    "keep: {:?}",
                    keep.keep("probe", &secret).map_err(|e| format!("{e:#}"))
                );
                println!("no file: {}", !scratch.0.join("passphrases").exists());
                println!(
                    "kept is what was made: {}",
                    keep.kept("probe") == vec![secret]
                );
                println!(
                    "forget: {:?}",
                    keep.forget("probe").map_err(|e| format!("{e:#}"))
                );
                println!("kept after: {}", keep.kept("probe").len());
            }
            other => panic!("no step {other}"),
        }
    }
}
