//! The mounts (`src/mount.rs`, `psinode/MOUNTS.md`).
//!
//! `shared_cases`: the list both nodes are tested against,
//! `libraries/psibase/native/tests/mount-cases.json` (the C++ node reads it
//! in `MountTests.cpp`). The other tests are what the list cannot say:
//! special files, the size limit, files that change, and a directory that
//! is changed while it is read.

use psinode_native::mount::{Mounts, Refused, MAX_FILE_SIZE};
use std::fs;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Arc;

/// A directory of its own under the system's temporary directory, removed
/// when the test ends. Canonical: absolute links the tests write name the
/// path a mount resolves to (`/tmp` is itself a link on macOS).
struct TempDirectory {
    path: PathBuf,
}

impl TempDirectory {
    fn new() -> TempDirectory {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let root = fs::canonicalize(std::env::temp_dir()).unwrap();
        let path = root.join(format!(
            "psinode-mount-test-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&path).unwrap();
        TempDirectory { path }
    }
    fn write(&self, name: &str, content: &[u8]) {
        let path = self.path.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    }
    fn dir(&self, name: &str) {
        fs::create_dir_all(self.path.join(name)).unwrap();
    }
    fn link(&self, name: &str, target: impl AsRef<Path>) {
        let path = self.path.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        symlink(target, path).unwrap();
    }
    fn bytes(&self, name: &str) -> Vec<u8> {
        if name.is_empty() {
            return self.path.as_os_str().as_bytes().to_vec();
        }
        self.path.join(name).as_os_str().as_bytes().to_vec()
    }
    /// The whole directory mounted at `at`.
    fn mounted(&self, host: &str, at: &str) -> Mounts {
        let mut mounts = Mounts::new();
        mounts.mount(&self.bytes(host), at.as_bytes()).unwrap();
        mounts
    }
}

impl Drop for TempDirectory {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn fifo(path: &Path) {
    let name = std::ffi::CString::new(path.as_os_str().as_bytes()).unwrap();
    // SAFETY: a NUL-terminated path.
    assert_eq!(
        unsafe { libc::mkfifo(name.as_ptr(), 0o600) },
        0,
        "mkfifo {}",
        path.display()
    );
}

#[test]
fn shared_cases() {
    let file = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../libraries/psibase/native/tests/mount-cases.json");
    let text = fs::read_to_string(&file).unwrap_or_else(|e| panic!("{}: {e}", file.display()));
    let document: serde_json::Value = serde_json::from_str(&text).unwrap();
    let cases = document["cases"].as_array().unwrap();
    let mut failures = Vec::new();
    let mut stricter = 0;
    for case in cases {
        let name = case["name"].as_str().unwrap();
        let dir = TempDirectory::new();
        let root = dir.path.to_str().unwrap().to_string();
        for (path, content) in case["files"].as_object().unwrap() {
            dir.write(path, content.as_str().unwrap().as_bytes());
        }
        for path in case
            .get("dirs")
            .and_then(|d| d.as_array())
            .into_iter()
            .flatten()
        {
            dir.dir(path.as_str().unwrap());
        }
        for link in case
            .get("links")
            .and_then(|d| d.as_array())
            .into_iter()
            .flatten()
        {
            dir.link(
                link["at"].as_str().unwrap(),
                link["to"].as_str().unwrap().replace("$ROOT", &root),
            );
        }
        let mut mounts = Mounts::new();
        for mount in case["mounts"].as_array().unwrap() {
            mounts
                .mount(
                    &dir.bytes(mount["host"].as_str().unwrap()),
                    mount["at"].as_str().unwrap().as_bytes(),
                )
                .unwrap_or_else(|e| panic!("{name}: {e}"));
        }
        let open = case["open"].as_str().unwrap().replace("$ROOT", &root);
        let got = mounts.read(open.as_bytes());
        let expected = case["rust"].as_str();
        if case["rust"] != case["cpp"] {
            // The only difference there may be: this node refuses.
            assert!(
                case["rust"].is_null(),
                "{name}: the Rust node may only be stricter"
            );
            assert!(
                case.get("note").is_some(),
                "{name}: a difference has to say why"
            );
            stricter += 1;
        }
        let same = match (&got, expected) {
            (Ok(content), Some(expected)) => content == expected.as_bytes(),
            (Err(_), None) => true,
            _ => false,
        };
        if !same {
            failures.push(format!(
                "{name}: open {open:?}: expected {expected:?}, got {:?}",
                got.map(|c| String::from_utf8_lossy(&c).into_owned())
            ));
        }
    }
    assert!(
        failures.is_empty(),
        "{} of {} cases:\n{}",
        failures.len(),
        cases.len(),
        failures.join("\n")
    );
    // The list is not read as empty, and the differences are the known ones.
    assert!(cases.len() >= 77, "{} cases", cases.len());
    assert_eq!(
        stricter, 11,
        "cases where this node refuses what the C++ reads"
    );
}

#[test]
fn why_a_path_is_refused() {
    let dir = TempDirectory::new();
    dir.write("secret", b"s");
    dir.write("one/two", b"2");
    dir.dir("one/sub");
    dir.link("one/out", "../secret");
    dir.link("one/out-absolute", dir.path.join("secret"));
    dir.link("one/out-dir", "..");
    dir.link("one/loop", "loop");
    dir.link("one/gone", "nothing");
    let mounts = dir.mounted("one", "/m");
    let refused = |path: &str| mounts.read(path.as_bytes()).unwrap_err();
    assert_eq!(mounts.read(b"/m/two").unwrap(), b"2");
    assert_eq!(refused("m/two"), Refused::BadPath);
    assert_eq!(refused(""), Refused::BadPath);
    assert_eq!(refused("/"), Refused::BadPath);
    assert_eq!(refused("/m/two\0"), Refused::BadPath);
    assert_eq!(refused("/m/../m/two"), Refused::ParentInPath);
    assert_eq!(refused("/m/sub/.."), Refused::ParentInPath);
    assert_eq!(refused("/../m/two"), Refused::ParentInPath);
    assert_eq!(refused("/m/nothing"), Refused::NotFound);
    assert_eq!(refused("/m/nothing/two"), Refused::NotFound);
    assert_eq!(refused("/other/two"), Refused::NotFound);
    assert_eq!(refused("/m/two/x"), Refused::NotDirectory);
    assert_eq!(refused("/m/out"), Refused::LeavesMount);
    assert_eq!(refused("/m/out-absolute"), Refused::LeavesMount);
    assert_eq!(refused("/m/out-dir/secret"), Refused::LeavesMount);
    assert_eq!(refused("/m/loop"), Refused::TooManyLinks);
    assert_eq!(refused("/m/loop/two"), Refused::TooManyLinks);
    assert_eq!(refused("/m/gone"), Refused::NotFound);
    assert_eq!(refused("/m/sub"), Refused::NotRegular);
    assert_eq!(refused("/m"), Refused::NotRegular);
    // The host's own path is no way in: the mount is at /m.
    let host = format!("{}/one/two", dir.path.display());
    assert_eq!(refused(&host), Refused::NotFound);
}

#[test]
fn mount_arguments() {
    let dir = TempDirectory::new();
    dir.write("one", b"1");
    let host = dir.bytes("");
    let mut mounts = Mounts::new();
    assert!(mounts.is_empty());
    assert_eq!(
        mounts.mount(&host, b"relative").unwrap_err(),
        "Mounted paths must be rooted"
    );
    assert_eq!(
        mounts.mount(&host, b"").unwrap_err(),
        "Mounted paths must be rooted"
    );
    assert_eq!(
        mounts.mount(&host, b"/a/../b").unwrap_err(),
        "Mounted path must not contain . or .."
    );
    assert_eq!(
        mounts.mount(&host, b"/a/./b").unwrap_err(),
        "Mounted path must not contain . or .."
    );
    assert_eq!(mounts.mount(&host, b"/a\0b").unwrap_err(), "Invalid path");
    assert!(mounts.mount(&dir.bytes("missing"), b"/a").is_err());
    // A refused mount leaves nothing readable.
    assert_eq!(mounts.read(b"/a/one").unwrap_err(), Refused::NotFound);
    assert_eq!(mounts.read(b"/a/b/one").unwrap_err(), Refused::NotFound);
    // The mount path is the host path when none is given (psinode's
    // `--mount hostpath`): the file is read by the path it has on the host.
    mounts.mount(&host, &host).unwrap();
    assert!(!mounts.is_empty());
    let mut path = host.clone();
    path.extend_from_slice(b"/one");
    assert_eq!(mounts.read(&path).unwrap(), b"1");
    // A host path given through a link is mounted where the link leads.
    dir.dir("real");
    dir.write("real/two", b"2");
    dir.link("alias", "real");
    mounts.mount(&dir.bytes("alias"), b"/alias").unwrap();
    assert_eq!(mounts.read(b"/alias/two").unwrap(), b"2");
    // Mounted again, the same mount path names the new host path.
    dir.write("other/two", b"other");
    mounts.mount(&dir.bytes("other"), b"/alias").unwrap();
    assert_eq!(mounts.read(b"/alias/two").unwrap(), b"other");
}

#[test]
fn special_files_are_not_read_and_not_waited_for() {
    let dir = TempDirectory::new();
    dir.write("one/two", b"2");
    // Nobody ever writes to these FIFOs: a plain open of one would wait
    // for ever, and so would this test.
    fifo(&dir.path.join("one/fifo"));
    fifo(&dir.path.join("one/fifo-dir"));
    dir.link("one/to-fifo", "fifo");
    let listener = std::os::unix::net::UnixListener::bind(dir.path.join("one/socket")).unwrap();
    let mounts = dir.mounted("one", "/m");
    assert_eq!(mounts.read(b"/m/fifo").unwrap_err(), Refused::NotRegular);
    assert_eq!(mounts.read(b"/m/to-fifo").unwrap_err(), Refused::NotRegular);
    assert_eq!(
        mounts.read(b"/m/fifo-dir/two").unwrap_err(),
        Refused::NotDirectory
    );
    assert_eq!(mounts.read(b"/m/socket").unwrap_err(), Refused::NotRegular);
    drop(listener);
    // A device, through a mount of /dev itself: opened, seen not to be a
    // regular file, not read.
    let mut dev = Mounts::new();
    dev.mount(b"/dev", b"/dev").unwrap();
    assert_eq!(dev.read(b"/dev/null").unwrap_err(), Refused::NotRegular);
    assert_eq!(dev.read(b"/dev/zero").unwrap_err(), Refused::NotRegular);
    // A FIFO mounted as a file
    let mut mounted = Mounts::new();
    mounted.mount(&dir.bytes("one/fifo"), b"/f").unwrap();
    assert_eq!(mounted.read(b"/f").unwrap_err(), Refused::NotRegular);
}

#[test]
fn size_limit() {
    let dir = TempDirectory::new();
    dir.write("empty", b"");
    dir.write("at-limit", &[7u8; 1000]);
    dir.write("over-limit", &[7u8; 1001]);
    let mounts = dir.mounted("", "/");
    assert_eq!(mounts.read_limited(b"/empty", 1000).unwrap(), b"");
    assert_eq!(
        mounts.read_limited(b"/at-limit", 1000).unwrap(),
        vec![7u8; 1000]
    );
    assert_eq!(
        mounts.read_limited(b"/over-limit", 1000).unwrap_err(),
        Refused::TooLarge
    );
    assert_eq!(
        mounts.read_limited(b"/at-limit", 0).unwrap_err(),
        Refused::TooLarge
    );
    assert_eq!(mounts.read_limited(b"/empty", 0).unwrap(), b"");
    // The limit of readFile, with a sparse file one byte over it: nothing
    // of it is read into memory.
    let big = fs::File::create(dir.path.join("big")).unwrap();
    big.set_len(MAX_FILE_SIZE + 1).unwrap();
    assert_eq!(mounts.read(b"/big").unwrap_err(), Refused::TooLarge);
    big.set_len(MAX_FILE_SIZE).unwrap();
    assert_eq!(mounts.read(b"/big").unwrap().len() as u64, MAX_FILE_SIZE);
}

#[test]
fn a_file_that_changes_is_read_as_it_is_now() {
    let dir = TempDirectory::new();
    dir.write("file", b"first");
    let mounts = dir.mounted("", "/");
    assert_eq!(mounts.read(b"/file").unwrap(), b"first");
    // Rewritten in place: nothing is cached.
    dir.write("file", b"second, and longer");
    assert_eq!(mounts.read(b"/file").unwrap(), b"second, and longer");
    dir.write("file", b"3");
    assert_eq!(mounts.read(b"/file").unwrap(), b"3");
    // Replaced by a rename, as an installer does
    dir.write("file.new", b"renamed");
    fs::rename(dir.path.join("file.new"), dir.path.join("file")).unwrap();
    assert_eq!(mounts.read(b"/file").unwrap(), b"renamed");
    fs::remove_file(dir.path.join("file")).unwrap();
    assert_eq!(mounts.read(b"/file").unwrap_err(), Refused::NotFound);
    dir.write("file", b"back");
    assert_eq!(mounts.read(b"/file").unwrap(), b"back");
    // The mounted directory itself removed and made again (a reinstalled
    // package directory): the mount is by path, and finds the new one.
    dir.write("packages/a", b"old");
    let packages = dir.mounted("packages", "/p");
    assert_eq!(packages.read(b"/p/a").unwrap(), b"old");
    fs::remove_dir_all(dir.path.join("packages")).unwrap();
    assert_eq!(packages.read(b"/p/a").unwrap_err(), Refused::NotFound);
    dir.write("packages/a", b"new");
    assert_eq!(packages.read(b"/p/a").unwrap(), b"new");
    // and replaced by a link to somewhere else: not followed out
    dir.write("elsewhere/a", b"elsewhere");
    fs::remove_dir_all(dir.path.join("packages")).unwrap();
    dir.link("packages", "elsewhere");
    assert_eq!(packages.read(b"/p/a").unwrap_err(), Refused::NotFound);
}

#[test]
fn a_file_that_grows_while_it_is_read() {
    // A file's length when it was opened is not what is trusted: with a
    // limit below what the file has by the time it is read, it is refused
    // whole, never cut.
    let dir = TempDirectory::new();
    dir.write("log", &[1u8; 4096]);
    let mounts = dir.mounted("", "/");
    let file = mounts.open(b"/log").unwrap();
    assert_eq!(file.metadata().unwrap().len(), 4096);
    drop(file);
    let stop = Arc::new(AtomicBool::new(false));
    let writer = std::thread::spawn({
        let stop = stop.clone();
        let path = dir.path.join("log");
        move || {
            use std::io::Write;
            let mut file = fs::OpenOptions::new().append(true).open(path).unwrap();
            let mut written = 4096u64;
            while !stop.load(Ordering::Relaxed) && written < 64 << 20 {
                file.write_all(&[1u8; 4096]).unwrap();
                written += 4096;
            }
        }
    });
    for _ in 0..200 {
        match mounts.read_limited(b"/log", 1 << 20) {
            // Whole 4096-byte writes of the same byte: whatever length was
            // read, it is within the limit and nothing else is in it.
            Ok(content) => {
                assert!(content.len() as u64 <= 1 << 20);
                assert!(content.iter().all(|b| *b == 1));
            }
            Err(refused) => assert_eq!(refused, Refused::TooLarge),
        }
    }
    stop.store(true, Ordering::Relaxed);
    writer.join().unwrap();
}

/// Someone who can write in a mounted directory swaps an entry between a
/// harmless file and a link out of the mount, as fast as it can, while the
/// node reads it. A reader that checks a path and then opens it by name
/// would sooner or later open the link it had just seen as a file. This
/// one never returns the file outside: what it opens is opened without
/// following a link, and a link is only ever text it resolves itself.
#[test]
fn an_entry_swapped_for_a_link_while_it_is_read() {
    let dir = TempDirectory::new();
    dir.write("secret", b"SECRET");
    dir.write("out/file", b"SECRET");
    dir.write("one/inside", b"inside");
    dir.write("one/real/file", b"inside");
    // The four things the entry is by turns, each put in place by a rename
    // (atomic: the entry is never missing).
    let mounts = dir.mounted("one", "/m");
    let stop = Arc::new(AtomicBool::new(false));
    let swaps = Arc::new(AtomicU32::new(0));
    let swapper = std::thread::spawn({
        let (stop, swaps, root) = (stop.clone(), swaps.clone(), dir.path.clone());
        move || {
            let one = root.join("one");
            let mut turn = 0u32;
            while !stop.load(Ordering::Relaxed) {
                // `entry`: a file inside, or a link to the secret outside
                let next = one.join("entry.next");
                if turn % 2 == 0 {
                    symlink(
                        if turn % 4 == 0 {
                            "../secret".into()
                        } else {
                            root.join("secret")
                        },
                        &next,
                    )
                    .unwrap();
                } else {
                    fs::write(&next, b"inside").unwrap();
                }
                fs::rename(&next, one.join("entry")).unwrap();
                // `dir`: a directory inside, or a link to a directory
                // outside that has a file of the same name. A directory
                // cannot be renamed over a link, so the two are moved
                // apart and together.
                if turn % 2 == 0 {
                    let _ = fs::rename(one.join("dir"), one.join("real"));
                    symlink("../out", one.join("dir.next")).unwrap();
                    fs::rename(one.join("dir.next"), one.join("dir")).unwrap();
                } else {
                    let _ = fs::remove_file(one.join("dir"));
                    let _ = fs::rename(one.join("real"), one.join("dir"));
                }
                turn += 1;
                swaps.fetch_add(1, Ordering::Relaxed);
            }
        }
    });
    let (mut read, mut refused) = (0u32, 0u32);
    let start = std::time::Instant::now();
    while start.elapsed() < std::time::Duration::from_secs(3) || swaps.load(Ordering::Relaxed) < 200
    {
        for path in [&b"/m/entry"[..], b"/m/dir/file"] {
            match mounts.read(path) {
                Ok(content) => {
                    assert_eq!(content, b"inside", "read through a link out of the mount");
                    read += 1;
                }
                Err(_) => refused += 1,
            }
        }
        assert!(
            start.elapsed() < std::time::Duration::from_secs(120),
            "the swapper does not run"
        );
    }
    stop.store(true, Ordering::Relaxed);
    swapper.join().unwrap();
    // Both happened: the test saw the entry in both of its states.
    assert!(read > 0 && refused > 0, "read {read}, refused {refused}");
}

/// The table of the process, which `readFile` reads from. One test in this
/// binary installs: the others use tables of their own.
#[test]
fn the_installed_table() {
    use psinode_native::mount;
    let dir = TempDirectory::new();
    dir.write("one", b"1");
    assert!(mount::installed().is_none());
    mount::install(dir.mounted("", "/"));
    let readers: Vec<_> = (0..4)
        .map(|_| std::thread::spawn(|| mount::installed().unwrap().read(b"/one").unwrap()))
        .collect();
    for reader in readers {
        assert_eq!(reader.join().unwrap(), b"1");
    }
}
