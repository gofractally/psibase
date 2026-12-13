//! `Mount.{hpp,cpp}`: the host files a node lets its node-local services
//! read (`--mount hostpath[:mountpath]`, the native function `readFile`).
//! The contract, and where this is stricter than the C++, is in
//! `psinode/MOUNTS.md`.
//!
//! The resolution is the C++ one, state for state (`PartialPath`): the
//! mounts form a tree of virtual directories; a path is walked one
//! component at a time, each opened relative to the descriptor of the
//! directory before it and never through a symbolic link; a link is read
//! and resolved here, against the mounts, not by the kernel. `..` is
//! answered from the descriptors already held, never asked of the kernel.
//! So what is opened is always what was checked: there is no window
//! between a check of a path and its use.
//!
//! Stricter than the C++, on purpose:
//!
//! * a path a service gives with a `..` component is refused (the C++
//!   stops it at the root);
//! * the last component is resolved like every other one: a symbolic link
//!   there is followed only to a file inside a mount (the C++ lets the
//!   kernel follow it anywhere on the host);
//! * only a regular file is read: not a directory, a FIFO, a socket or a
//!   device, and none of them is waited for (`O_NONBLOCK`);
//! * a file larger than [`MAX_FILE_SIZE`] is refused (the C++: 4 GiB);
//! * the file is read to its end, so one that changed length while it was
//!   read is returned as it is now, or refused if it outgrew the limit
//!   (the C++ reads the length it saw first, and fails on a shorter file).
//!
//! The table is the process's ([`install`], [`installed`]): a node has
//! one set of mounts, the same for every thread that runs services. It is
//! not in `SystemContext` because that would have every maker of a system
//! context pass it on.

use std::collections::BTreeMap;
use std::ffi::{CString, OsString};
use std::fs::File;
use std::io::Read;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd, RawFd};
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::sync::{Arc, RwLock};

/// The largest file `readFile` returns. Not in the C++ (anything below
/// 4 GiB). The largest package of a build is a few MiB; the result is
/// copied into the service's memory, which is smaller than this.
pub const MAX_FILE_SIZE: u64 = 64 << 20;

/// How many symbolic links one path may go through (C++ `remainingSymlinks`).
const MAX_SYMLINKS: usize = 64;

/// Why a path was not read. A service sees none of this: `readFile`
/// answers -1 for every one of them, as in the C++.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refused {
    /// Not rooted, a NUL in it, or nothing after the root
    BadPath,
    /// A `..` component in the path the service gave
    ParentInPath,
    /// No such file under the mounts
    NotFound,
    /// A component that has to be a directory is something else
    NotDirectory,
    /// A symbolic link that leads out of the mounts
    LeavesMount,
    /// More than 64 symbolic links
    TooManyLinks,
    /// A directory, a FIFO, a socket, a device
    NotRegular,
    /// Larger than [`MAX_FILE_SIZE`]
    TooLarge,
    /// The file is there and could not be opened or read
    Io(i32),
}

impl std::fmt::Display for Refused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Refused::BadPath => f.write_str("not a rooted path"),
            Refused::ParentInPath => f.write_str("'..' in the path"),
            Refused::NotFound => f.write_str("no such file under the mounts"),
            Refused::NotDirectory => f.write_str("not a directory"),
            Refused::LeavesMount => f.write_str("a symbolic link leaves the mounts"),
            Refused::TooManyLinks => f.write_str("too many symbolic links"),
            Refused::NotRegular => f.write_str("not a regular file"),
            Refused::TooLarge => f.write_str("larger than the limit"),
            Refused::Io(errno) => write!(f, "{}", std::io::Error::from_raw_os_error(*errno)),
        }
    }
}

/// C++ `Mount::Dir`: a node of the tree of mount paths.
#[derive(Debug, Default)]
struct Dir {
    name: Vec<u8>,
    /// Canonical; set if `is_mountpoint`
    host_path: Vec<u8>,
    parent: usize,
    is_mountpoint: bool,
    children: BTreeMap<Vec<u8>, usize>,
}

/// C++ `Mount`.
#[derive(Debug)]
pub struct Mounts {
    /// `dirs[0]` is the root, its own parent
    dirs: Vec<Dir>,
    /// By the length of the host path, longest first
    mountpoints: Vec<usize>,
}

impl Default for Mounts {
    fn default() -> Self {
        Mounts::new()
    }
}

// A directory, to walk from it (C++ `O_PATH | O_DIRECTORY`; Darwin has no
// O_PATH). O_DIRECTORY: nothing but a directory is opened, so nothing is
// waited for. Whether an entry is a link is not asked of a descriptor (the
// C++ opens the link itself: `PSIBASE_OPEN_LINK_ITSELF`, which on Darwin
// really opens whatever the entry is, and waits if it is a FIFO): the
// entry is opened as a directory without following a link, and when that
// fails its value as a link is read. A link's value is only ever text that
// is resolved here, so nothing depends on the entry staying what it was.
#[cfg(any(target_os = "linux", target_os = "android"))]
const DIR: i32 = libc::O_PATH | libc::O_DIRECTORY | libc::O_CLOEXEC;
#[cfg(not(any(target_os = "linux", target_os = "android")))]
const DIR: i32 = libc::O_RDONLY | libc::O_DIRECTORY | libc::O_CLOEXEC;
/// The file to read: never through a link, never waiting for the other
/// end of a FIFO, never becoming the terminal of the node.
const FILE: i32 =
    libc::O_RDONLY | libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_NOCTTY | libc::O_CLOEXEC;

fn errno() -> i32 {
    std::io::Error::last_os_error()
        .raw_os_error()
        .unwrap_or(libc::EIO)
}

fn c_string(bytes: &[u8]) -> Option<CString> {
    CString::new(bytes).ok()
}

fn open_path(path: &[u8], flags: i32) -> Result<OwnedFd, i32> {
    let path = c_string(path).ok_or(libc::EINVAL)?;
    // SAFETY: a NUL-terminated path; the result is checked.
    let fd = unsafe { libc::open(path.as_ptr(), flags) };
    if fd < 0 {
        Err(errno())
    } else {
        // SAFETY: a descriptor this call opened and nothing else owns.
        Ok(unsafe { OwnedFd::from_raw_fd(fd) })
    }
}

fn open_at(dir: RawFd, name: &[u8], flags: i32) -> Result<OwnedFd, i32> {
    let name = c_string(name).ok_or(libc::EINVAL)?;
    // SAFETY: a valid directory descriptor and a NUL-terminated name.
    let fd = unsafe { libc::openat(dir, name.as_ptr(), flags) };
    if fd < 0 {
        Err(errno())
    } else {
        // SAFETY: as in `open_path`.
        Ok(unsafe { OwnedFd::from_raw_fd(fd) })
    }
}

fn file_type(fd: RawFd) -> Option<libc::mode_t> {
    // SAFETY: fstat fills the structure or fails.
    let mut stat: libc::stat = unsafe { std::mem::zeroed() };
    if unsafe { libc::fstat(fd, &mut stat) } != 0 {
        return None;
    }
    Some(stat.st_mode & libc::S_IFMT)
}

/// The value of the link `name` in `dir`. `Err`: the errno; EINVAL says the
/// entry is there and is no link.
fn read_link_at(dir: RawFd, name: &[u8]) -> Result<Vec<u8>, i32> {
    let name = c_string(name).ok_or(libc::EINVAL)?;
    let mut value = vec![0u8; 256];
    loop {
        // SAFETY: the buffer is as long as said.
        let size =
            unsafe { libc::readlinkat(dir, name.as_ptr(), value.as_mut_ptr().cast(), value.len()) };
        if size < 0 {
            return Err(errno());
        }
        if (size as usize) < value.len() {
            value.truncate(size as usize);
            return Ok(value);
        }
        if value.len() >= 1 << 16 {
            return Err(libc::ENAMETOOLONG);
        }
        let longer = value.len() * 2;
        value.resize(longer, 0);
    }
}

/// The components of a path, without the empty ones.
fn components(path: &[u8]) -> impl DoubleEndedIterator<Item = &[u8]> {
    path.split(|c| *c == b'/').filter(|item| !item.is_empty())
}

/// C++ `PartialPath`: where the walk of one path is.
struct Walk<'a> {
    mounts: &'a Mounts,
    /// The node of the mount tree the walk is at or below
    mount: usize,
    dirs_below_mount: usize,
    /// The descriptors from the root mount to the last directory; empty if
    /// `mount` is not below a mount point. `None`: a directory that does
    /// not exist on the host (it may still lead to a mount point).
    path: Vec<Option<OwnedFd>>,
    /// The components still to resolve, the next one last
    stack: Vec<Vec<u8>>,
    /// The components of `stack` below this index were in the path; the
    /// ones from it on came out of a symbolic link.
    symlink_end: usize,
    remaining_symlinks: usize,
}

impl<'a> Walk<'a> {
    fn dir(&self, index: usize) -> &'a Dir {
        &self.mounts.dirs[index]
    }

    fn push(&mut self, path: &[u8]) {
        let before = self.stack.len();
        self.stack
            .extend(components(path).map(|item| item.to_vec()));
        self.stack[before..].reverse();
    }

    /// The directory a mount point is. By its path, each time (the C++
    /// too): a directory that was removed and made again is found. The
    /// path was canonical when it was mounted, so its last component was
    /// no link then, and is not followed if it is one now (the C++
    /// follows it).
    fn open_mount(&self, mount: usize) -> Option<OwnedFd> {
        open_path(&self.dir(mount).host_path, DIR | libc::O_NOFOLLOW).ok()
    }

    /// The link part of C++ `addDir(Fd&&)`: the link's value takes the
    /// place of its name. `counted`: the name was counted as a directory
    /// below the mount before it was found to be a link.
    fn follow(&mut self, mut value: Vec<u8>, counted: bool) -> Result<(), Refused> {
        if self.remaining_symlinks == 0 {
            return Err(Refused::TooManyLinks);
        }
        self.remaining_symlinks -= 1;
        if value.last() != Some(&b'/') {
            value.push(b'/');
        }
        if value.first() == Some(&b'/') {
            // An absolute link: it has to name something under the host
            // path of a mount. The longest such host path decides.
            let found = self.mounts.mountpoints.iter().copied().find(|&index| {
                let host = &self.dir(index).host_path;
                value.starts_with(host) && (host.last() == Some(&b'/') || value[host.len()] == b'/')
            });
            let Some(found) = found else {
                return Err(Refused::LeavesMount);
            };
            self.mount = found;
            self.dirs_below_mount = 0;
            self.path.clear();
            self.path.push(self.open_mount(found));
            value.drain(..self.dir(found).host_path.len());
        } else if counted && self.dirs_below_mount != 0 {
            self.dirs_below_mount -= 1;
        }
        self.symlink_end = self.symlink_end.min(self.stack.len());
        self.push(&value);
        Ok(())
    }

    /// C++ `openat(prev, item, PSIBASE_OPEN_LINK_ITSELF)` and
    /// `addDir(Fd&&)`: the entry `item` of the last directory is a
    /// directory to enter, a link to follow, nothing (it may still lead to
    /// a mount point), or something a path cannot go through.
    fn enter(&mut self, directory: RawFd, item: &[u8]) -> Result<(), Refused> {
        let failed = match open_at(directory, item, DIR | libc::O_NOFOLLOW) {
            Ok(entry) => {
                self.path.push(Some(entry));
                return Ok(());
            }
            Err(errno) => errno,
        };
        match read_link_at(directory, item) {
            Ok(value) => self.follow(value, true),
            // There, and neither a directory nor a link
            Err(libc::EINVAL) if failed == libc::ENOTDIR => Err(Refused::NotDirectory),
            Err(_) => {
                self.path.push(None);
                Ok(())
            }
        }
    }

    /// C++ `requireDir`: the directory `name` of `parent`, `None` if there
    /// is no such entry, an error if it is anything but a directory.
    fn require_dir(parent: &Option<OwnedFd>, name: &[u8]) -> Result<Option<OwnedFd>, Refused> {
        let Some(parent) = parent else {
            return Ok(None);
        };
        match open_at(parent.as_raw_fd(), name, DIR | libc::O_NOFOLLOW) {
            Ok(fd) => Ok(Some(fd)),
            Err(libc::ENOENT) | Err(libc::EINVAL) => Ok(None),
            Err(_) => Err(Refused::NotDirectory),
        }
    }

    /// Whether the walk is inside the value of a symbolic link.
    fn in_symlink(&self) -> bool {
        self.symlink_end <= self.stack.len()
    }

    /// C++ `addDir(std::string)`: one component that is not the last.
    fn add_dir(&mut self, item: &[u8]) -> Result<(), Refused> {
        if item == b"." {
            return Ok(());
        }
        if item == b".." {
            // Stricter than the C++: only a link's value may say `..`.
            if !self.in_symlink() {
                return Err(Refused::ParentInPath);
            }
            self.path.pop();
            if self.path.is_empty() && self.dir(self.mount).is_mountpoint {
                // "This can only happen after reading an absolute symlink
                // that points into a sub-mount": the descriptors of the
                // directories above it are opened now.
                let mut base = self.mount;
                let mut below = Vec::new();
                loop {
                    below.push(base);
                    base = self.dir(base).parent;
                    if self.dir(base).is_mountpoint || self.dir(base).parent == base {
                        break;
                    }
                }
                if self.dir(base).is_mountpoint {
                    self.path.push(self.open_mount(base));
                    for index in below.into_iter().rev() {
                        let next =
                            Self::require_dir(self.path.last().unwrap(), &self.dir(index).name)?;
                        self.path.push(next);
                    }
                    self.path.pop();
                }
            }
            if self.dirs_below_mount == 0 {
                // "symlinks cannot leave a mount point"
                if self.dir(self.mount).is_mountpoint {
                    return Err(Refused::LeavesMount);
                }
                self.mount = self.dir(self.mount).parent;
            } else {
                self.dirs_below_mount -= 1;
            }
            return Ok(());
        }
        if self.dirs_below_mount == 0 {
            match self.dir(self.mount).children.get(item) {
                Some(child) => self.mount = *child,
                None => self.dirs_below_mount += 1,
            }
        } else {
            self.dirs_below_mount += 1;
        }
        if self.dirs_below_mount == 0 && self.dir(self.mount).is_mountpoint {
            // Entered a mount point. Whatever the mount above has under
            // this name must not be something else than a directory.
            if let Some(above) = self.path.last() {
                Self::require_dir(above, item)?;
            }
            self.path.push(self.open_mount(self.mount));
        } else if let Some(previous) = self.path.last() {
            // Following the host's directories
            match previous.as_ref().map(|previous| previous.as_raw_fd()) {
                None => self.path.push(None),
                Some(previous) => self.enter(previous, item)?,
            }
        }
        if self.dirs_below_mount != 0 && !matches!(self.path.last(), Some(Some(_))) {
            return Err(Refused::NotFound);
        }
        Ok(())
    }

    /// The last component: C++ `get`, except that a link is not left to
    /// the kernel. `Ok(None)`: it was a link, and its value is on the
    /// stack now.
    fn last(&mut self, item: &[u8]) -> Result<Option<OwnedFd>, Refused> {
        if item == b"." || item == b".." {
            // A directory, whichever it is
            return Err(if item == b".." && !self.in_symlink() {
                Refused::ParentInPath
            } else {
                Refused::NotRegular
            });
        }
        if self.dirs_below_mount == 0 {
            if let Some(&child) = self.dir(self.mount).children.get(item) {
                if self.dir(child).is_mountpoint {
                    return self.mounted_file(child).map(Some);
                }
            }
        }
        let Some(Some(directory)) = self.path.last() else {
            return Err(Refused::NotFound);
        };
        let directory = directory.as_raw_fd();
        match open_at(directory, item, FILE) {
            Ok(file) => Ok(Some(file)),
            // What O_NOFOLLOW says of a link (EMLINK: FreeBSD's word)
            Err(libc::ELOOP) | Err(libc::EMLINK) => match read_link_at(directory, item) {
                Ok(value) => {
                    self.follow(value, false)?;
                    Ok(None)
                }
                // It was a link a moment ago and is not now: whoever is
                // changing the directory gets no answer.
                Err(_) => Err(Refused::NotFound),
            },
            Err(libc::ENOENT)
            | Err(libc::ENOTDIR)
            | Err(libc::EINVAL)
            | Err(libc::ENAMETOOLONG) => Err(Refused::NotFound),
            // A FIFO nobody writes to, a socket (ENXIO, EOPNOTSUPP)
            Err(libc::ENXIO) | Err(libc::EOPNOTSUPP) => Err(Refused::NotRegular),
            Err(errno) => Err(Refused::Io(errno)),
        }
    }

    /// A mount point as the file to read (a file may be mounted).
    fn mounted_file(&self, mount: usize) -> Result<OwnedFd, Refused> {
        open_path(&self.dir(mount).host_path, FILE).map_err(|errno| match errno {
            libc::ENOENT | libc::ENOTDIR => Refused::NotFound,
            // The host path was canonical when it was mounted; it is a
            // link now. Not followed.
            libc::ELOOP | libc::EMLINK => Refused::LeavesMount,
            libc::ENXIO | libc::EOPNOTSUPP => Refused::NotRegular,
            errno => Refused::Io(errno),
        })
    }
}

impl Mounts {
    pub fn new() -> Mounts {
        Mounts {
            dirs: vec![Dir::default()],
            mountpoints: Vec::new(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.mountpoints.is_empty()
    }

    /// C++ `Mount::mount`. The host path has to exist: it is made
    /// canonical now, and is what absolute links are compared with. The
    /// mount path is rooted and has no `.` or `..`.
    pub fn mount(&mut self, host_path: &[u8], mount_path: &[u8]) -> Result<(), String> {
        if mount_path.first() != Some(&b'/') {
            return Err("Mounted paths must be rooted".to_string());
        }
        if host_path.contains(&0) || mount_path.contains(&0) {
            return Err("Invalid path".to_string());
        }
        let host = std::fs::canonicalize(std::ffi::OsStr::from_bytes(host_path))
            .map_err(|e| format!("{}: {e}", String::from_utf8_lossy(host_path)))?;
        let host = OsString::from(host).into_vec();
        let mut current = 0;
        for item in components(mount_path) {
            if item == b"." || item == b".." {
                return Err("Mounted path must not contain . or ..".to_string());
            }
            current = match self.dirs[current].children.get(item) {
                Some(child) => *child,
                None => {
                    let child = self.dirs.len();
                    self.dirs.push(Dir {
                        name: item.to_vec(),
                        parent: current,
                        ..Dir::default()
                    });
                    self.dirs[current].children.insert(item.to_vec(), child);
                    child
                }
            };
        }
        // Mounted again: the newer host path replaces the older one, as in
        // the C++, and the node is in the list once.
        self.mountpoints.retain(|&index| index != current);
        let at = self
            .mountpoints
            .partition_point(|&index| self.dirs[index].host_path.len() > host.len());
        self.mountpoints.insert(at, current);
        self.dirs[current].is_mountpoint = true;
        self.dirs[current].host_path = host;
        Ok(())
    }

    /// C++ `Mount::open`, with the rules of this module: the regular file
    /// `path` names, opened for reading.
    pub fn open(&self, path: &[u8]) -> Result<File, Refused> {
        if path.first() != Some(&b'/') || path.contains(&0) {
            return Err(Refused::BadPath);
        }
        let mut walk = Walk {
            mounts: self,
            mount: 0,
            dirs_below_mount: 0,
            path: Vec::new(),
            stack: Vec::new(),
            symlink_end: usize::MAX,
            remaining_symlinks: MAX_SYMLINKS,
        };
        if self.dirs[0].is_mountpoint {
            walk.path.push(walk.open_mount(0));
        }
        walk.push(path);
        if walk.stack.is_empty() {
            return Err(Refused::BadPath);
        }
        let file = loop {
            let Some(item) = walk.stack.pop() else {
                // A link whose value is the host path of a mount, and
                // nothing more
                break walk.mounted_file(walk.mount)?;
            };
            if walk.stack.is_empty() {
                if let Some(file) = walk.last(&item)? {
                    break file;
                }
            } else {
                walk.add_dir(&item)?;
            }
        };
        // What was opened is what is checked: nothing is decided by name.
        match file_type(file.as_raw_fd()) {
            Some(kind) if kind == libc::S_IFREG => Ok(File::from(file)),
            Some(_) => Err(Refused::NotRegular),
            None => Err(Refused::Io(errno())),
        }
    }

    /// What `readFile` returns: the whole file, at most `limit` bytes.
    pub fn read_limited(&self, path: &[u8], limit: u64) -> Result<Vec<u8>, Refused> {
        let file = self.open(path)?;
        let size = file
            .metadata()
            .map_err(|e| Refused::Io(e.raw_os_error().unwrap_or(libc::EIO)))?
            .len();
        if size > limit {
            return Err(Refused::TooLarge);
        }
        // To the end, not to the length seen above: the file may be
        // written to meanwhile. One byte more than the limit is asked for,
        // so a file that outgrew it is noticed and not cut.
        let mut content = Vec::with_capacity(size as usize);
        file.take(limit + 1)
            .read_to_end(&mut content)
            .map_err(|e| Refused::Io(e.raw_os_error().unwrap_or(libc::EIO)))?;
        if content.len() as u64 > limit {
            return Err(Refused::TooLarge);
        }
        Ok(content)
    }

    /// [`Mounts::read_limited`] with [`MAX_FILE_SIZE`].
    pub fn read(&self, path: &[u8]) -> Result<Vec<u8>, Refused> {
        self.read_limited(path, MAX_FILE_SIZE)
    }
}

static INSTALLED: RwLock<Option<Arc<Mounts>>> = RwLock::new(None);

/// Sets the mounts of this process: what `readFile` reads from, on every
/// thread. The node calls it once, before it runs a service.
pub fn install(mounts: Mounts) {
    *INSTALLED.write().unwrap_or_else(|e| e.into_inner()) = Some(Arc::new(mounts));
}

/// The mounts of this process. `None`: none were installed (a tool), and
/// `readFile` finds no file.
pub fn installed() -> Option<Arc<Mounts>> {
    INSTALLED.read().unwrap_or_else(|e| e.into_inner()).clone()
}
