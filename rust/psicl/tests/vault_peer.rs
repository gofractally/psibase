//! THE VAULT PROCESS ANSWERS psicl ONLY, shown on the real process: this
//! test's own program is NOT psicl, so it is "another program of the same
//! user that opens the socket itself".
//!
//! It is told WHICH OF THE PROCESS'S REASONS turned it away (its program
//! is another file than the process's own), in that reason's one sentence.
//!
//! FAULTS CAUGHT: the peer's program not looked at in `serve` (the check
//! taken out of the accept loop, or made to say yes: this program is then
//! answered); every peer refused (psicl itself is then refused too); the
//! peer told the standing words with no reason.
//! What it does NOT show: that a program which RUNS psicl is stopped. It
//! is not; the lock is the bar. Nor what Linux says of an undumpable
//! peer: this test's program is dumpable, on every system.
//!
//! And that the vault process says each refusal, with its reason, in the
//! log a developer asked for (`PSICL_LOG`).
//!
//! It needs `vault.wasm` beside the psicl that cargo built, or named by
//! `PSICL_VAULT_WASM` (rust/psicl/dev-build.sh makes it).
use psio::{PsszPack, PsszUnpack};
use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

const PSICL: &str = env!("CARGO_BIN_EXE_psicl");

/// The vault process's answer, as it packs it.
#[derive(Default, PsszPack, PsszUnpack)]
struct Answer {
    error: Option<String>,
    text: String,
    bytes: Vec<u8>,
    names: Vec<String>,
    flag: bool,
    version: Option<u32>,
}

/// A home of a test's own making, taken away when the test ends, whatever
/// it did: its files by their names, then its two folders (nothing is
/// removed by a tree). One that is already there is not of the test's
/// making: it is refused in words and left as it is, and there is no home
/// whose end would remove from it.
struct Home(PathBuf);
impl Home {
    fn made(dir: PathBuf) -> Home {
        match std::fs::create_dir(&dir) {
            Ok(()) => Home(dir),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => panic!(
                "{} is already there: a folder this test did not make is not its home, and is left as it is",
                dir.display()
            ),
            Err(error) => panic!("{}: {error}", dir.display()),
        }
    }
}
impl Drop for Home {
    fn drop(&mut self) {
        for name in ["vault.sock", "vault.pid", "vault.lock", "dev.log"] {
            let _ = std::fs::remove_file(self.0.join(name));
        }
        let _ = std::fs::remove_dir(self.0.join("keys"));
        let _ = std::fs::remove_dir(&self.0);
    }
}

/// A home's vault process, and the home: the process is ended whatever the
/// test does, and only then is the home taken away (the home is this
/// one's field, so its end comes after this one's).
struct Served {
    process: Child,
    _home: Home,
}
impl Drop for Served {
    fn drop(&mut self) {
        let _ = self.process.kill();
        let _ = self.process.wait();
    }
}

/// A FOLDER THAT IS ALREADY THERE IS NOT A TEST'S HOME ([`Home::made`]):
/// it is refused in words that name it, and left with what is in it.
/// (The folder here is this test's own: made a line before, and removed
/// by this test, its one file by name. The file has a name that a home's
/// end removes.)
/// FAULT CAUGHT: a folder that is already there taken for the test's home
/// (what the home removes when it ends is then removed there).
#[test]
fn a_home_that_is_already_there_is_refused_in_words_and_left_as_it_is() {
    let dir = PathBuf::from(format!("/tmp/psicl-vp-there-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    std::fs::write(dir.join("dev.log"), "as it is").unwrap();
    let refused = std::panic::catch_unwind(|| drop(Home::made(dir.clone())));
    let said = refused
        .err()
        .and_then(|why| why.downcast_ref::<String>().cloned());
    let left = std::fs::read_to_string(dir.join("dev.log")).ok();
    let _ = std::fs::remove_file(dir.join("dev.log"));
    let _ = std::fs::remove_dir(&dir);
    assert_eq!(
        (said, left.as_deref()),
        (
            Some(format!(
                "{} is already there: a folder this test did not make is not its home, and is left as it is",
                dir.display()
            )),
            Some("as it is")
        )
    );
}

fn psicl(home: &Path) -> Command {
    let mut command = Command::new(PSICL);
    command.env("PSICL_HOME", home).stdin(Stdio::null());
    command
}

#[test]
fn the_vault_process_refuses_a_program_that_is_not_psicl_and_answers_psicl() {
    let beside = Path::new(PSICL).with_file_name("vault.wasm");
    assert!(
        std::env::var_os("PSICL_VAULT_WASM").is_some() || beside.exists(),
        "no vault.wasm beside {PSICL}: build it (rust/psicl/dev-build.sh) or set PSICL_VAULT_WASM; this test runs the real vault process"
    );
    // (A short path: a socket's name is at most about a hundred bytes.)
    let made = Home::made(PathBuf::from(format!(
        "/tmp/psicl-vp-{}",
        std::process::id()
    )));
    let home = made.0.clone();
    let socket = home.join("vault.sock");
    let log = home.join("dev.log");
    let _served = Served {
        process: psicl(&home)
            .args(["vault", "serve"])
            .env("PSICL_LOG", &log)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap(),
        _home: made,
    };
    // THE WAIT IS BY THE PROCESS'S `vault.pid` FILE, which it writes once its socket is bound, listening and the
    // user's alone; NOT by trying whether the socket answers. A probe that connects is itself a peer that is
    // not psicl: Linux still says whose program it was after it closed, and the vault turns it away by name,
    // a refusal more in the log than this test draws below. This program connects EXACTLY ONCE.
    let end = Instant::now() + Duration::from_secs(60);
    while !home.join("vault.pid").exists() {
        assert!(
            Instant::now() < end,
            "the vault process did not open its socket"
        );
        std::thread::sleep(Duration::from_millis(50));
    }

    // THIS PROGRAM asks: one frame (its length, then what a request would be). It is told off, and nothing else.
    let mut stream = UnixStream::connect(&socket).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(20)))
        .unwrap();
    let asked = b"status";
    let _ = stream
        .write_all(&(asked.len() as u32).to_le_bytes())
        .and_then(|_| stream.write_all(asked));
    let mut length = [0u8; 4];
    stream
        .read_exact(&mut length)
        .expect("the vault process said nothing to a program that is not psicl");
    let mut answer = vec![0u8; u32::from_le_bytes(length) as usize];
    stream.read_exact(&mut answer).unwrap();
    // WHICH OF ITS REASONS IS SAID, in the one sentence a vault process has for a program that is another
    // file than its own: the standing words, the reason, and nothing more (no path, no pid: the log has
    // those, below).
    let answer: Answer =
        psio::from_pssz(&answer).expect("what the vault process wrote is an answer");
    assert_eq!(
        answer.error.as_deref(),
        Some("the vault process answers psicl only: the program that asked is not this process's program file"),
        "another program was answered, or told something else"
    );
    // And nothing more comes: the connection is closed.
    assert_eq!(
        stream.read(&mut [0u8; 1]).unwrap_or(0),
        0,
        "the connection of another program stays open"
    );

    // psicl ITSELF is answered by the same process.
    let status = psicl(&home).args(["vault", "status"]).output().unwrap();
    let told = String::from_utf8_lossy(&status.stdout).to_string()
        + &String::from_utf8_lossy(&status.stderr);
    assert!(
        status.status.success() && told.contains("the vault process runs"),
        "psicl vault status: {told}"
    );
    assert!(
        !told.contains("answers psicl only"),
        "psicl itself was refused: {told}"
    );

    // AN OPERATION THE VAULT REFUSES, asked by psicl itself: a first password, the lock, a wrong password.
    let typed = |words: &str| {
        let mut child = psicl(&home)
            .args(["vault", "unlock", "--password-stdin"])
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(words.as_bytes())
            .unwrap();
        child.wait().unwrap().success()
    };
    assert!(
        typed("the first password\n"),
        "a first password was not set"
    );
    assert!(psicl(&home)
        .args(["vault", "lock"])
        .output()
        .unwrap()
        .status
        .success());
    assert!(
        !typed("another password\n"),
        "a wrong password unlocked the vault"
    );

    // THE REFUSALS ARE IN THE LOG a developer asked for (`PSICL_LOG`), each with its reason: the peer turned
    // away with both programs' paths, and the operation by name with what its asker was told.
    // FAULTS CAUGHT (planted, seen to fail here, taken out): the peer's refusal not logged; an operation's
    // refusal not logged.
    let logged = std::fs::read_to_string(&log).unwrap_or_default();
    let me = std::env::current_exe().unwrap();
    assert!(
        logged.lines().any(|line| line
            .starts_with("vault: a peer that is not this psicl was turned away: its program is ")
            && line.contains(me.file_name().unwrap().to_str().unwrap())
            && line.contains("this vault's is ")),
        "the peer's refusal is not in the log, with why: {logged}"
    );
    assert!(
        logged.lines().any(|line| line == "vault: unlock_vault was refused: that is not the vault's password"),
        "an operation's refusal is not in the log: {logged}"
    );
    // THIS PROGRAM CONNECTED ONCE AND WAS TURNED AWAY ONCE: the vault looks at a connection's peer one time.
    // FAULT CAUGHT (planted, seen to fail here, taken out): a second connection of this program's, kept open
    // until the vault had looked at it. (NOT shown on macOS: the probe by connecting, which this test made
    // before. A peer gone before the vault looks at it is no refusal there; on Linux it is one.)
    let turned_away = logged
        .lines()
        .filter(|line| line.starts_with("vault: a peer that is not this psicl was turned away"))
        .count();
    assert_eq!(
        turned_away, 1,
        "this program connected once, and each connection is turned away once: {logged}"
    );
    // What was answered is not there, and neither password is.
    assert!(
        logged.lines().count() == 2
            && !logged.contains("first password")
            && !logged.contains("another"),
        "more than the two refusals is in the log: {logged}"
    );

    let _ = psicl(&home).args(["vault", "stop"]).output();
}
