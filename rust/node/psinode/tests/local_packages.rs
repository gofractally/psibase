//! The node-local packages are the build's at every start
//! (`psinode_http::init::initialize_database`): a database made by one
//! build and started on another gets the other's packages, over what is
//! there, before the node serves; what the services keep stays. A build
//! older than the database is refused unless the node is told to go back,
//! and a package that cannot be installed leaves the database as it was
//! and the node not serving.
//!
//! What tells the node that a package is another one is the IPFS handle
//! of its file (`psibase::package_handle`), not its version: a build makes
//! its packages at one version while their contents change.
//!
//! The packages are the build's (`$PSINODE_CPP_BUILD/share/psibase/
//! packages`), copied; "another build" is the copy with another `XAdmin`.
//! Without them the test prints SKIPPED, and under `PSINODE_REQUIRE=1` it
//! fails.

#[path = "common/spawn.rs"]
mod spawn;

use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

const LOGGER: &str = "[logger.stderr]\ntype   = console\nfilter = Severity >= info\nformat = [{Severity}]: {Message}\n";
const GO_BACK: &str = "PSINODE_RS_LOCAL_PACKAGES_GO_BACK";

/// `XAdmin.psi` with this version and with every member passed through
/// `edit` (`None`: the member is left out).
fn x_admin(
    original: &[u8],
    version: &str,
    edit: impl Fn(&str, Vec<u8>) -> Option<Vec<u8>>,
) -> Vec<u8> {
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(original)).unwrap();
    let mut out = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let options = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    for i in 0..archive.len() {
        let mut member = archive.by_index(i).unwrap();
        let name = member.name().unwrap().to_string();
        if member.is_dir() {
            out.add_directory(name, options).unwrap();
            continue;
        }
        let mut bytes = Vec::new();
        member.read_to_end(&mut bytes).unwrap();
        if name == "meta.json" {
            let mut meta: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
            meta["version"] = version.into();
            bytes = serde_json::to_vec(&meta).unwrap();
        }
        if let Some(bytes) = edit(&name, bytes) {
            out.start_file(name, options).unwrap();
            out.write_all(&bytes).unwrap();
        }
    }
    out.finish().unwrap().into_inner()
}

/// The text of the IPFS handle of a package file.
fn handle(file: &[u8]) -> String {
    psibase::package_handle(file).to_string()
}

/// Makes `file` the build's `XAdmin` of this version (the index says so
/// too); `None`: the index names it and the file is not there.
fn put_x_admin(packages: &Path, version: &str, file: Option<&[u8]>) {
    let path = packages.join("XAdmin.psi");
    match file {
        Some(file) => std::fs::write(&path, file).unwrap(),
        None => std::fs::remove_file(&path).unwrap(),
    }
    let index = packages.join("index.json");
    let mut list: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&index).unwrap()).unwrap();
    for entry in list.as_array_mut().unwrap() {
        if entry["name"] == "XAdmin" {
            entry["version"] = version.into();
            if let Some(file) = file {
                let sha256: String = psibase::sha256(file)
                    .iter()
                    .map(|b| format!("{b:02X}"))
                    .collect();
                entry["sha256"] = sha256.into();
                entry["ipfs"] = handle(file).into();
            }
        }
    }
    std::fs::write(&index, serde_json::to_vec(&list).unwrap()).unwrap();
}

struct Running {
    child: Child,
    lines: std::sync::mpsc::Receiver<String>,
    log: String,
}

/// Starts the node on the database `db`, a test node on its UNIX socket.
fn start(dir: &Path, binary: &Path, env: &[(&str, &str)]) -> Running {
    let mut command = Command::new(binary);
    command
        .current_dir(dir)
        .arg("db")
        .args(["--host", "psibase.localhost", "-l", "db/sock"])
        .arg("--insecure-test-mode")
        .env_remove("PSINODE_RS_PRINT_CONFIG")
        // (the installation is the one this test made, whatever the
        // environment of the run names)
        .env_remove("PSINODE_RS_PREFIX")
        .env_remove("PSIBASE_ADMIN_ENROLL_PASSWORD")
        .env_remove(GO_BACK)
        .envs(env.iter().copied())
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    let mut child = spawn::spawn(&mut command);
    let stderr = child.stderr.take().unwrap();
    let (tx, lines) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        for line in BufReader::new(stderr).lines().map_while(Result::ok) {
            if tx.send(line).is_err() {
                break;
            }
        }
    });
    Running {
        child,
        lines,
        log: String::new(),
    }
}

impl Running {
    /// Reads the log until the node listens (`true`) or has ended.
    fn listening(&mut self) -> bool {
        let deadline = Instant::now() + Duration::from_secs(300);
        loop {
            match self
                .lines
                .recv_timeout(deadline.saturating_duration_since(Instant::now()))
            {
                Ok(line) => {
                    let found = line.contains("Listening on ");
                    self.log.push_str(&line);
                    self.log.push('\n');
                    if found {
                        return true;
                    }
                }
                Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => return false,
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                    let _ = self.child.kill();
                    panic!("the node neither listened nor ended:\n{}", self.log);
                }
            }
        }
    }

    /// The node's exit status and its whole log. A node that still runs is
    /// asked to stop (SIGTERM, by its PID).
    fn end(mut self, stop: bool) -> (Option<i32>, String) {
        if stop {
            let _ = Command::new("kill")
                .arg("-TERM")
                .arg(self.child.id().to_string())
                .status();
        }
        let started = Instant::now();
        let code = loop {
            if let Some(status) = self.child.try_wait().unwrap() {
                break status.code();
            }
            if started.elapsed() > Duration::from_secs(120) {
                let _ = self.child.kill();
                let _ = self.child.wait();
                break None;
            }
            std::thread::sleep(Duration::from_millis(10));
        };
        while let Ok(line) = self.lines.recv_timeout(Duration::from_secs(5)) {
            self.log.push_str(&line);
            self.log.push('\n');
        }
        (code, self.log)
    }
}

/// One request to `service` over the node's socket: the status code and
/// the body.
fn request(sock: &Path, service: &str, method: &str, target: &str, body: &str) -> (u16, String) {
    let mut stream = std::os::unix::net::UnixStream::connect(sock).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(30)))
        .unwrap();
    write!(
        stream,
        "{method} {target} HTTP/1.1\r\nHost: {service}.psibase.localhost\r\nContent-Type: text/plain\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
    .unwrap();
    let mut answer = String::new();
    let _ = stream.read_to_string(&mut answer);
    let status = answer
        .strip_prefix("HTTP/1.1 ")
        .and_then(|rest| rest.get(..3))
        .and_then(|code| code.parse().ok())
        .unwrap_or_else(|| panic!("not an HTTP answer: {answer:?}"));
    let body = answer
        .split_once("\r\n\r\n")
        .map(|(_, body)| body.to_string())
        .unwrap_or_default();
    (status, body)
}

/// What a start of the node shows: the page, the file only the first
/// build has, the admin endpoint, the vault's key, the kept note, and how
/// many packages the start loaded.
#[derive(Debug, PartialEq)]
struct Seen {
    page: (u16, String),
    favicon: u16,
    status: u16,
    key: (u16, String),
    note: (u16, String),
    loaded: usize,
}

/// Starts the node, looks, stops it. `Err`: the node did not serve (its
/// exit status and log).
fn look(
    dir: &Path,
    binary: &Path,
    env: &[(&str, &str)],
) -> Result<(Seen, String), (Option<i32>, String)> {
    let mut node = start(dir, binary, env);
    if !node.listening() {
        return Err(node.end(false));
    }
    let sock = dir.join("db/sock");
    let page = request(&sock, "x-admin", "GET", "/index.html", "");
    let favicon = request(&sock, "x-admin", "GET", "/favicon.svg", "").0;
    let status = request(&sock, "x-admin", "GET", "/native/admin/status", "").0;
    let key = request(&sock, "x-admin", "GET", "/native/admin/keys", "");
    let note = request(&sock, "x-sites", "GET", "/note.txt", "");
    let (code, log) = node.end(true);
    assert_eq!(code, Some(0), "{log}");
    let loaded = log.lines().filter(|l| l.contains("]: Loading ")).count();
    Ok((
        Seen {
            page,
            favicon,
            status,
            key,
            note,
            loaded,
        },
        log,
    ))
}

/// A directory with an installation of its own: the build's packages,
/// copied, and the node's binary. `None`: the build has no packages
/// (SKIPPED is printed; under `PSINODE_REQUIRE=1` the test fails).
struct Installation {
    _keep: tempfile::TempDir,
    dir: PathBuf,
    binary: PathBuf,
    build: PathBuf,
}

fn installation() -> Option<Installation> {
    let packages = std::env::var_os("PSINODE_CPP_BUILD")
        .map(|b| PathBuf::from(b).join("share/psibase/packages"))
        .filter(|p| p.join("index.json").exists());
    let Some(packages) = packages else {
        let what = "local-packages: no share/psibase/packages/index.json; PSINODE_CPP_BUILD must name the build directory";
        if std::env::var_os("PSINODE_REQUIRE").is_some_and(|v| v == "1") {
            panic!("PSINODE_REQUIRE=1: {what}");
        }
        eprintln!("SKIPPED: {what}");
        return None;
    };
    let keep = tempfile::Builder::new()
        .prefix("psinode-rs-lp")
        .tempdir_in("/tmp")
        .unwrap();
    let dir = std::fs::canonicalize(keep.path()).unwrap();
    let prefix = dir.join("prefix");
    let build = prefix.join("share/psibase/packages");
    std::fs::create_dir_all(prefix.join("bin")).unwrap();
    std::fs::create_dir_all(&build).unwrap();
    std::fs::write(prefix.join("share/psibase/config.in"), LOGGER).unwrap();
    for entry in std::fs::read_dir(&packages).unwrap() {
        let entry = entry.unwrap();
        if entry.file_type().unwrap().is_file() || entry.path().is_file() {
            std::fs::copy(entry.path(), build.join(entry.file_name())).unwrap();
        }
    }
    let binary = prefix.join("bin/psinode-rs");
    std::fs::copy(env!("CARGO_BIN_EXE_psinode-rs"), &binary).unwrap();
    Some(Installation {
        _keep: keep,
        dir,
        binary,
        build,
    })
}

#[test]
fn a_start_brings_the_node_local_packages_to_the_build() {
    let Some(Installation {
        _keep,
        dir,
        binary,
        build,
    }) = installation()
    else {
        return;
    };

    // Build A (version 1.0.0 of XAdmin, whatever the build's is): the
    // database is made by it. A note is kept in x-sites, and the vault
    // has made its key.
    let original = std::fs::read(build.join("XAdmin.psi")).unwrap();
    let a = x_admin(&original, "1.0.0", |name, bytes| {
        Some(if name == "data/x-admin/index.html" {
            b"<!doctype html><title>build A</title>".to_vec()
        } else {
            bytes
        })
    });
    put_x_admin(&build, "1.0.0", Some(&a));
    let mut node = start(&dir, &binary, &[]);
    assert!(node.listening(), "{}", node.log);
    let sock = dir.join("db/sock");
    let put = request(&sock, "x-sites", "PUT", "/note.txt", "kept");
    let (code, log) = node.end(true);
    assert_eq!((put.0, code), (200, Some(0)), "{log}");
    let (first, log) = look(&dir, &binary, &[]).unwrap();
    assert_eq!(
        first.page,
        (200, "<!doctype html><title>build A</title>".into()),
        "{log}"
    );
    assert_eq!((first.favicon, first.status), (200, 200), "{log}");
    assert_eq!(first.key.0, 200, "{log}");
    assert!(first.key.1.contains("rawData"), "{:?}\n{log}", first.key);
    assert_eq!(first.note, (200, "kept".into()), "{log}");
    // A start on the build the database has loads nothing
    assert_eq!(first.loaded, 0, "{log}");

    // Build B: another page, one file fewer, another service code (a
    // custom section more). The start installs it, and only it; the page
    // is B's, the file B does not have is gone, x-admin's native
    // endpoints answer, and the key and the note are the ones there were.
    let b = x_admin(&original, "1.0.1", |name, mut bytes| match name {
        "data/x-admin/index.html" => Some(b"<!doctype html><title>build B</title>".to_vec()),
        "data/x-admin/favicon.svg" => None,
        "service/x-admin.wasm" => {
            bytes.extend_from_slice(&[0, 3, 1, b'b', b'B']);
            Some(bytes)
        }
        _ => Some(bytes),
    });
    put_x_admin(&build, "1.0.1", Some(&b));
    let (second, log) = look(&dir, &binary, &[]).unwrap();
    let on_b = Seen {
        page: (200, "<!doctype html><title>build B</title>".into()),
        favicon: 404,
        status: 200,
        key: first.key.clone(),
        note: first.note.clone(),
        loaded: 1,
    };
    assert_eq!(second, on_b, "{log}");
    assert!(
        log.contains(&format!(
            "The node-local package XAdmin is brought to this build: version 1.0.0 was installed (file {}), 1.0.1 is the build's (file {})",
            handle(&a),
            handle(&b)
        )),
        "{log}"
    );
    let on_b = Seen { loaded: 0, ..on_b };
    let (again, log) = look(&dir, &binary, &[]).unwrap();
    assert_eq!(again, on_b, "{log}");
    // (A start on the file that is installed installs nothing.)
    assert!(!log.contains("is brought to this build"), "{log}");

    // THE FAULT THIS HOLDS OFF: a node that tells a package by its
    // version keeps the old one when the build's file changed and its
    // version did not, which is what every build of a version does.
    // Build B again with one page changed, AT THE VERSION INSTALLED: the
    // start installs it (the record's handle is not the file's), the
    // page is the new one, and the next start installs nothing.
    let b2 = x_admin(&original, "1.0.1", |name, mut bytes| match name {
        "data/x-admin/index.html" => {
            Some(b"<!doctype html><title>build B, changed</title>".to_vec())
        }
        "data/x-admin/favicon.svg" => None,
        "service/x-admin.wasm" => {
            bytes.extend_from_slice(&[0, 3, 1, b'b', b'B']);
            Some(bytes)
        }
        _ => Some(bytes),
    });
    assert_ne!(handle(&b), handle(&b2));
    put_x_admin(&build, "1.0.1", Some(&b2));
    let (changed, log) = look(&dir, &binary, &[]).unwrap();
    assert_eq!(
        changed.page,
        (200, "<!doctype html><title>build B, changed</title>".into()),
        "{log}"
    );
    assert!(
        log.contains(&format!(
            "The node-local package XAdmin is brought to this build: version 1.0.1 was installed (file {}), 1.0.1 is the build's (file {})",
            handle(&b),
            handle(&b2)
        )),
        "{log}"
    );
    assert_eq!(log.matches("is brought to this build").count(), 1, "{log}");
    assert_eq!(
        (changed.favicon, changed.status, &changed.key, &changed.note),
        (404, 200, &first.key, &first.note),
        "{log}"
    );
    let (unchanged, log) = look(&dir, &binary, &[]).unwrap();
    assert_eq!(unchanged.page, changed.page, "{log}");
    assert_eq!(unchanged.loaded, 0, "{log}");
    assert!(!log.contains("is brought to this build"), "{log}");
    // And back to B's first file, at that version still.
    put_x_admin(&build, "1.0.1", Some(&b));
    let (restored, log) = look(&dir, &binary, &[]).unwrap();
    assert_eq!(restored.page, on_b.page, "{log}");
    assert!(log.contains("is brought to this build"), "{log}");
    let (again, log) = look(&dir, &binary, &[]).unwrap();
    assert_eq!(again, on_b, "{log}");

    // A build whose package cannot be installed (its service is not a
    // module; the files before it in the section were written): the node
    // says so and does not serve, and the database is as it was. So is
    // one whose package is not there at all.
    let broken = x_admin(&original, "1.0.2", |name, bytes| match name {
        "data/x-admin/index.html" => Some(b"<!doctype html><title>broken</title>".to_vec()),
        "service/x-admin.wasm" => Some(b"not a module".to_vec()),
        _ => Some(bytes),
    });
    for file in [Some(&broken[..]), None] {
        put_x_admin(&build, "1.0.2", file);
        let (code, log) = look(&dir, &binary, &[]).unwrap_err();
        assert_eq!(code, Some(1), "{log}");
        assert!(!log.contains("Listening on"), "{log}");
        if file.is_none() {
            assert!(log.lines().last().unwrap().contains("XAdmin.psi"), "{log}");
        }
    }
    put_x_admin(&build, "1.0.1", Some(&b));
    let (after, log) = look(&dir, &binary, &[]).unwrap();
    assert_eq!(after, on_b, "{log}");

    // Build A again is older than the database: refused, with the way
    // back named; told to go back, the node installs A's package.
    put_x_admin(&build, "1.0.0", Some(&a));
    let (code, log) = look(&dir, &binary, &[]).unwrap_err();
    assert_eq!(code, Some(1), "{log}");
    let last = log.lines().last().unwrap();
    assert!(
        last.contains("this build is older than the database: its node-local packages are XAdmin 1.0.0 (the database has 1.0.1).")
            && last.contains(GO_BACK),
        "{log}"
    );
    let (back, log) = look(&dir, &binary, &[(GO_BACK, "1")]).unwrap();
    assert_eq!(back, Seen { loaded: 1, ..first }, "{log}");
}

/// One node-local package as the builds before the handle recorded it:
/// the sha256 of the file (32 bytes) where the handle (36 bytes) now is.
#[derive(psio::PsszPack, psio::PsszUnpack)]
struct EarlierPackage {
    name: String,
    version: String,
    sha256: [u8; 32],
    files: Vec<(psibase::AccountNumber, String)>,
}

/// The node's record as those builds wrote it, at the key (28, 0).
#[derive(psio::PsszPack, psio::PsszUnpack)]
struct EarlierRow {
    packages: Vec<EarlierPackage>,
}

/// Where the earlier builds kept the record: native table 28, index 0,
/// and nothing after.
fn earlier_key() -> Vec<u8> {
    psio::to_key(&(28u16, 0u8))
}

/// The node's own records in the stopped node's database, read (and,
/// with `edit`, written in one section) as the node does it. Returns the
/// rows at the earlier builds' key and at this build's.
fn records(
    db: &Path,
    edit: impl FnOnce(&psinode_native::db::Database),
) -> (Option<Vec<u8>>, Option<Vec<u8>>) {
    use psibase::DbId;
    use psinode_native::db::{Database, SharedDatabase};
    let config = psinode_storage::DatabaseConfig::with_sizes(1 << 30);
    let shared = SharedDatabase::open(db, &config, psinode_storage::OpenMode::Resize).unwrap();
    let writer = shared.create_writer();
    let database = Database::new(shared.clone(), shared.get_head());
    let session = database.start_write(writer).unwrap();
    database.checkout_subjective().unwrap();
    edit(&database);
    let rows = (
        database
            .kv_get_raw(DbId::NativeSubjective, &earlier_key())
            .unwrap(),
        database
            .kv_get_raw(
                DbId::NativeSubjective,
                &psio::to_key(&psibase::local_build_key()),
            )
            .unwrap(),
    );
    assert!(database.commit_subjective().unwrap());
    drop(session);
    rows
}

/// THE FAULT THIS HOLDS OFF: a database whose record of the node-local
/// packages was written by a build from before the handle (a sha256 where
/// the handle is). This build cannot read that record, and without it
/// cannot tell which files the installed packages put on their hosts; if
/// it installed its packages over them all the same, the files only the
/// old ones had would stay with no owner. So the start is refused, in
/// words, and nothing is written.
#[test]
fn a_database_with_an_earlier_builds_record_is_refused() {
    use psibase::DbId;
    let Some(Installation {
        _keep,
        dir,
        binary,
        build,
    }) = installation()
    else {
        return;
    };
    // The database is made by this build, with its own page.
    let original = std::fs::read(build.join("XAdmin.psi")).unwrap();
    let a = x_admin(&original, "1.0.0", |name, bytes| {
        Some(if name == "data/x-admin/index.html" {
            b"<!doctype html><title>build A</title>".to_vec()
        } else {
            bytes
        })
    });
    put_x_admin(&build, "1.0.0", Some(&a));
    let (first, log) = look(&dir, &binary, &[]).unwrap();
    assert_eq!(
        first.page,
        (200, "<!doctype html><title>build A</title>".into()),
        "{log}"
    );

    // Its record is put back as an earlier build kept it: the same
    // packages and files, a sha256 for each handle, at the earlier key;
    // nothing at this build's key.
    let db = dir.join("db");
    let (none, own) = records(&db, |_| {});
    assert_eq!(none, None);
    let own = own.expect("the node's record of its local packages");
    let row: psibase::LocalBuildRow = psio::from_pssz(&own).unwrap();
    assert!(row.packages.iter().any(|p| p.name == "XAdmin"));
    let earlier = psio::to_pssz(&EarlierRow {
        packages: row
            .packages
            .iter()
            .map(|p| EarlierPackage {
                name: p.name.clone(),
                version: p.version.clone(),
                sha256: p.handle[4..].try_into().unwrap(),
                files: p.files.clone(),
            })
            .collect(),
    });
    let planted = records(&db, |database| {
        database
            .kv_remove_raw(
                DbId::NativeSubjective,
                &psio::to_key(&psibase::local_build_key()),
            )
            .unwrap();
        database
            .kv_put_raw(DbId::NativeSubjective, &earlier_key(), &earlier)
            .unwrap();
    });
    assert_eq!(planted, (Some(earlier.clone()), None));
    assert_eq!(records(&db, |_| {}), (Some(earlier.clone()), None));

    // The build's XAdmin is another file now (so a start that installed
    // would show): the start is refused in words, twice the same, the
    // node does not listen, and the records are as they were.
    let b = x_admin(&original, "1.0.0", |name, bytes| {
        Some(if name == "data/x-admin/index.html" {
            b"<!doctype html><title>build B</title>".to_vec()
        } else {
            bytes
        })
    });
    put_x_admin(&build, "1.0.0", Some(&b));
    for _ in 0..2 {
        let (code, log) = look(&dir, &binary, &[]).unwrap_err();
        assert_eq!(code, Some(1), "{log}");
        assert!(!log.contains("Listening on"), "{log}");
        assert!(!log.contains("is brought to this build"), "{log}");
        assert!(!log.contains("]: Loading "), "{log}");
        assert!(
            log.lines().last().unwrap().contains(
                "the record of this node's local packages was written by an earlier build and cannot be read by this one: start this build on a new database"
            ),
            "{log}"
        );
        assert_eq!(records(&db, |_| {}), (Some(earlier.clone()), None), "{log}");
    }

    // Nothing was installed either: with the record as this build wrote
    // it and the build's first file, the node serves the first page and
    // loads nothing.
    put_x_admin(&build, "1.0.0", Some(&a));
    records(&db, |database| {
        database
            .kv_remove_raw(DbId::NativeSubjective, &earlier_key())
            .unwrap();
        database
            .kv_put_raw(
                DbId::NativeSubjective,
                &psio::to_key(&psibase::local_build_key()),
                &own,
            )
            .unwrap();
    });
    let (after, log) = look(&dir, &binary, &[]).unwrap();
    assert_eq!(after, Seen { loaded: 0, ..first }, "{log}");
    assert!(!log.contains("is installed from this build"), "{log}");
}
