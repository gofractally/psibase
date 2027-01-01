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
//! And that the process holds its home's lock (`vault.process.lock`) while
//! it runs: one vault process a home.
//!
//! A REAL psicl THAT IS ANOTHER PROGRAM FILE is turned away by the same
//! process: a copy of the built psicl, which a test here makes in the
//! home it made. Its `vault status` and its `vault stop` fail in psicl's
//! words for that reason, whole; the process runs on, and the psicl that
//! started it ends it.
//!
//! AND A PEER THAT IS TURNED AWAY HAD NOTHING OF ITS REQUEST DONE: this
//! program asks for a home's first password as a psicl does, is turned
//! away, and the home has no password.
//!
//! AND `psicl vault status` SAYS THE PROCESS'S NUMBER AS A NUMBER, OR
//! NONE: of the home's `vault.pid` it prints the number that the text is,
//! and nothing of the text.
//!
//! AND WHERE NOTHING ANSWERS AT A HOME'S SOCKET, psicl LOOKS AT THE HOME'S
//! LOCK. Held: `vault stop`, `vault lock`, `vault status` and `vault
//! reset` say so, and none says that no process runs or that the vault is
//! locked. Free: they say what they say of a home with no vault process,
//! and the look leaves no file. NOT TO BE LOOKED AT (the lock's file
//! cannot be opened): the four say that in one sentence, with the failure
//! as the system gave it, and none says that no process runs or that the
//! vault is locked. Where the process answers, what psicl says does not
//! follow the lock. And straight after a `vault stop` that said the
//! process ended, the commands that follow say that no vault process runs.
//!
//! It needs `vault.wasm` beside the psicl that cargo built, or named by
//! `PSICL_VAULT_WASM` (rust/psicl/dev-build.sh makes it).
use psio::{PsszPack, PsszUnpack};
use std::io::{Read, Write};
use std::os::unix::fs::MetadataExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::time::{Duration, Instant};

const PSICL: &str = env!("CARGO_BIN_EXE_psicl");

/// The name of the copy of the built psicl that a test makes in its home:
/// a psicl that is another program file than the one that serves.
const COPY: &str = "psicl-copy";

/// The vault process's answer, as it packs it.
#[derive(Debug, Default, PartialEq, PsszPack, PsszUnpack)]
struct Answer {
    error: Option<String>,
    text: String,
    bytes: Vec<u8>,
    names: Vec<String>,
    flag: bool,
    version: Option<u32>,
}

/// A psicl's request to its vault process, as psicl packs it.
#[derive(Default, PsszPack)]
struct Ask {
    op: String,
    name: String,
    passphrase: String,
    text: String,
    bytes: Vec<u8>,
    roots: String,
    password: String,
}

/// WHAT A VAULT PROCESS ANSWERS A PEER WHOSE PROGRAM IS ANOTHER FILE THAN
/// ITS OWN, every member of it: the one sentence of that reason, its own
/// number, and nothing else (no text, no bytes, no names: no path and no
/// pid, which the log has).
fn turned_away() -> Answer {
    Answer {
        error: Some(
            "the vault process answers psicl only: the program that asked is not this process's program file"
                .to_string(),
        ),
        version: Some(psibase_vault::FORM),
        ..Answer::default()
    }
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
        // (`vault.process.lock`: a vault process makes it in its home as it starts, and never removes it.
        // [`COPY`]: the second program file that one test makes there.)
        for name in [
            "vault.sock",
            "vault.pid",
            "vault.lock",
            "vault.process.lock",
            "dev.log",
            COPY,
        ] {
            let _ = std::fs::remove_file(self.0.join(name));
        }
        // (One test puts a folder at the lock's name.)
        let _ = std::fs::remove_dir(self.0.join("vault.process.lock"));
        let _ = std::fs::remove_dir(self.0.join("keys"));
        let _ = std::fs::remove_dir(&self.0);
    }
}

/// A home's vault process, and the home: the process is ended whatever the
/// test does, and only then is the home taken away (the home is this
/// one's field, so its end comes after this one's).
struct Served {
    process: Child,
    home: Home,
}
impl Served {
    /// THE REAL VAULT PROCESS OF `home`, started by the built psicl and
    /// waited for. `log`: the file it is to say its refusals in.
    ///
    /// THE WAIT IS BY THE PROCESS'S `vault.pid` FILE, which it writes once
    /// its socket is bound, listening and the user's alone; NOT by trying
    /// whether the socket answers. A probe that connects is itself a peer
    /// that is not psicl: Linux still says whose program it was after it
    /// closed, and the vault turns it away by name, a refusal more in the
    /// log than a test here draws.
    fn started(home: Home, log: Option<&Path>) -> Served {
        let beside = Path::new(PSICL).with_file_name("vault.wasm");
        assert!(
            std::env::var_os("PSICL_VAULT_WASM").is_some() || beside.exists(),
            "no vault.wasm beside {PSICL}: build it (rust/psicl/dev-build.sh) or set PSICL_VAULT_WASM; this test runs the real vault process"
        );
        let mut serve = psicl(&home.0);
        serve
            .args(["vault", "serve"])
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        if let Some(log) = log {
            serve.env("PSICL_LOG", log);
        }
        let served = Served {
            process: serve.spawn().unwrap(),
            home,
        };
        let end = Instant::now() + Duration::from_secs(60);
        while !served.home.0.join("vault.pid").exists() {
            assert!(
                Instant::now() < end,
                "the vault process did not open its socket"
            );
            std::thread::sleep(Duration::from_millis(50));
        }
        served
    }

    /// How the process ended, once it has. (Asked again until it has, up
    /// to a last moment: a process that was told to stop ends after its
    /// answer.)
    fn ended(&mut self) -> ExitStatus {
        let end = Instant::now() + Duration::from_secs(60);
        loop {
            if let Some(status) = self.process.try_wait().unwrap() {
                return status;
            }
            assert!(Instant::now() < end, "the vault process did not end");
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    /// A `psicl vault serve` OF `home` THAT IS TO END BY ITSELF (another
    /// holds the home, or answers there): started by the built psicl and
    /// not waited for here. What it prints and what it says are kept, to
    /// be read once it has ended ([`Served::output`]).
    fn to_end_by_itself(home: Home) -> Served {
        let process = psicl(&home.0)
            .args(["vault", "serve"])
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        Served { process, home }
    }

    /// How that process ended, with what it printed and what it said.
    /// THE WAIT HAS [`Served::ended`]'s LAST MOMENT: a process that serves
    /// where it had to end is a failure after it, and is ended with the
    /// test as every process here is; it is not waited for without end.
    fn output(&mut self) -> std::process::Output {
        let status = self.ended();
        let (mut stdout, mut stderr) = (Vec::new(), Vec::new());
        if let Some(mut printed) = self.process.stdout.take() {
            printed.read_to_end(&mut stdout).unwrap();
        }
        if let Some(mut said) = self.process.stderr.take() {
            said.read_to_end(&mut stderr).unwrap();
        }
        std::process::Output {
            status,
            stdout,
            stderr,
        }
    }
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

/// A psicl, the program file at `program`, for the home `home`. IT TAKES
/// NOTHING OF THE ENVIRONMENT THIS TEST RUNS IN but the name of the
/// vault's module: its home is the test's, a passphrase is kept in no
/// Keychain, and a log that whoever runs the tests asked for (`PSICL_LOG`)
/// is written by no command of a test.
fn psicl_at(program: &Path, home: &Path) -> Command {
    let mut command = Command::new(program);
    command
        .env_clear()
        .env("PSICL_HOME", home)
        .env("PSICL_PASSPHRASE_STORE", "file")
        .stdin(Stdio::null());
    if let Some(module) = std::env::var_os("PSICL_VAULT_WASM") {
        command.env("PSICL_VAULT_WASM", module);
    }
    command
}

/// The psicl that cargo built.
fn psicl(home: &Path) -> Command {
    psicl_at(Path::new(PSICL), home)
}

/// WHAT A psicl OF THESE TESTS IS GIVEN OF AN ENVIRONMENT, by name: its
/// home, where a passphrase is kept, and the module's name where whoever
/// runs the tests gave one. (The system's `env` stands at the program's
/// place: it prints the environment it is given, and runs nothing. Of
/// what it prints, the names that are psicl's and the count of lines are
/// compared, so a failure shows no value of the environment the tests run
/// in.)
/// FAULT CAUGHT: the environment not cleared (each command of a test then
/// takes the `PSICL_LOG` of whoever runs the tests, and writes there).
#[test]
fn a_psicl_of_these_tests_is_given_its_home_and_nothing_else_of_the_runners_environment() {
    let given = psicl_at(
        Path::new("/usr/bin/env"),
        Path::new("/tmp/psicl-vp-no-home"),
    )
    .output()
    .unwrap();
    let given = String::from_utf8_lossy(&given.stdout);
    let mut psicls: Vec<&str> = given
        .lines()
        .filter_map(|line| line.split_once('='))
        .map(|(name, _)| name)
        .filter(|name| name.starts_with("PSICL_"))
        .collect();
    psicls.sort();
    let mut expected = vec!["PSICL_HOME", "PSICL_PASSPHRASE_STORE"];
    if std::env::var_os("PSICL_VAULT_WASM").is_some() {
        expected.push("PSICL_VAULT_WASM");
    }
    assert_eq!(
        (psicls, given.lines().count()),
        (expected.clone(), expected.len())
    );
}

/// THIS PROGRAM, which is no psicl, asks the vault process at `socket`:
/// one connection, one frame (its length, then `asked`). What it is
/// answered, and whether nothing more came after that answer.
fn asked_by_this_program(socket: &Path, asked: &[u8]) -> (Answer, bool) {
    let mut stream = UnixStream::connect(socket).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(20)))
        .unwrap();
    let _ = stream
        .write_all(&(asked.len() as u32).to_le_bytes())
        .and_then(|_| stream.write_all(asked));
    let mut length = [0u8; 4];
    stream
        .read_exact(&mut length)
        .expect("the vault process said nothing to a program that is not psicl");
    let mut answer = vec![0u8; u32::from_le_bytes(length) as usize];
    stream.read_exact(&mut answer).unwrap();
    let answer = psio::from_pssz(&answer).expect("what the vault process wrote is an answer");
    (answer, stream.read(&mut [0u8; 1]).unwrap_or(0) == 0)
}

/// How a psicl ended: its status, what it printed, what it said.
fn ended(psicl: &std::process::Output) -> (Option<i32>, String, String) {
    (
        psicl.status.code(),
        String::from_utf8_lossy(&psicl.stdout).into_owned(),
        String::from_utf8_lossy(&psicl.stderr).into_owned(),
    )
}

/// What a vault process says that is not given its home's lock, whole.
const NOT_GIVEN: &str = "psicl: the home's lock (`vault.process.lock`) is held by something else, so this vault process ends. It may be a vault process of this home that runs, is starting or is ending, or a psicl looking at the lock this moment. Run the command again; if it ends the same way, `psicl vault status` says what answers at the home's socket\n";

/// A VAULT PROCESS THAT IS NOT GIVEN ITS HOME'S LOCK SAYS SO AND ENDS, here
/// where the holder does not answer at the socket. This test holds the
/// lock itself (it stands for whatever holds it), and a plain file is at
/// the socket's path, which answers no connect. The process that is
/// started ends with status 0, says the one line on its standard error
/// and touches nothing: the file at the socket's path is as it was, and
/// no `vault.pid` is written. (It needs no module: it ends before it
/// loads one.)
/// FAULTS CAUGHT: the line left out (a person who runs `psicl vault serve`
/// in a terminal, as psicl's last words say to, is told nothing); the
/// line in the words it had before these; the file at the socket's path
/// removed though another holds the home; the lock not honoured (the
/// process then serves: a failure after the wait's last moment, and the
/// process is ended with the test).
#[test]
fn a_vault_process_that_is_not_given_its_homes_lock_says_so_and_ends() {
    let made = Home::made(PathBuf::from(format!(
        "/tmp/psicl-vp-held-{}",
        std::process::id()
    )));
    let home = made.0.clone();
    let lock = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(home.join("vault.process.lock"))
        .unwrap();
    lock.try_lock().unwrap();
    std::fs::write(home.join("vault.sock"), "as it is").unwrap();
    let mut second = Served::to_end_by_itself(made);
    assert_eq!(
        (
            ended(&second.output()),
            std::fs::read_to_string(home.join("vault.sock")).ok(),
            home.join("vault.pid").exists()
        ),
        (
            (Some(0), String::new(), NOT_GIVEN.to_string()),
            Some("as it is".to_string()),
            false
        )
    );
}

/// AND WHERE NO PROCESS HOLDS THE LOCK AND ONE ANSWERS AT THE SOCKET (a
/// vault process of a psicl made before there was a lock), the process
/// that is started ends with status 0 AND NO WORDS: the line above is not
/// true of that home, and something answers there. This test listens at
/// the socket's path itself and holds no lock.
/// FAULTS CAUGHT: the line said of a home whose lock nobody holds; the
/// look left out (the process then removes this test's socket and serves:
/// a failure after the wait's last moment, and the process is ended with
/// the test).
#[test]
fn a_vault_process_that_finds_another_answering_with_no_lock_ends_with_no_words() {
    let made = Home::made(PathBuf::from(format!(
        "/tmp/psicl-vp-answers-{}",
        std::process::id()
    )));
    let home = made.0.clone();
    let _answers = UnixListener::bind(home.join("vault.sock")).unwrap();
    let mut second = Served::to_end_by_itself(made);
    assert_eq!(
        (ended(&second.output()), home.join("vault.sock").exists()),
        ((Some(0), String::new(), String::new()), true)
    );
}

/// How `psicl vault <command>` ends in `home`, for each of `commands` in
/// their order: its status, what it printed, what it said.
fn vault_commands<const N: usize>(
    home: &Path,
    commands: [&str; N],
) -> [(Option<i32>, String, String); N] {
    commands.map(|command| ended(&psicl(home).args(["vault", command]).output().unwrap()))
}

/// WHERE NOTHING ANSWERS AT THE HOME'S SOCKET AND THE HOME'S LOCK IS HELD,
/// psicl SAYS SO, and says nothing of a home that has no vault process.
/// This test holds the lock itself (it stands for whatever holds it), and
/// a plain file is at the socket's path, which answers no connect. Each
/// command compared whole:
///
/// - `vault stop`: status 1, nothing was told to stop;
/// - `vault lock`: status 1, nothing was told to lock, with what that can
///   mean; "the vault is locked" is not printed;
/// - `vault status`: status 0, on standard output;
/// - `vault reset`: status 1, the stop's words after its own, and nothing
///   is dropped: the `vault.lock` this test wrote is as it was.
///
/// No process is named in any of them, and the file at the socket's path
/// is as it was.
/// FAULT CAUGHT: the home's lock not looked at where nothing answers (the
/// four say what they say of a home with no vault process, and the reset
/// drops the password's file).
#[test]
fn where_the_homes_lock_is_held_and_nothing_answers_psicl_says_so() {
    let made = Home::made(PathBuf::from(format!(
        "/tmp/psicl-vp-unreached-{}",
        std::process::id()
    )));
    let home = &made.0;
    let lock = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(home.join("vault.process.lock"))
        .unwrap();
    lock.try_lock().unwrap();
    for name in ["vault.sock", "vault.lock"] {
        std::fs::write(home.join(name), "as it is").unwrap();
    }
    let as_it_is = |name: &str| std::fs::read_to_string(home.join(name)).ok();
    assert_eq!(
        (
            vault_commands(home, ["stop", "lock", "status", "reset"]),
            as_it_is("vault.sock"),
            as_it_is("vault.lock")
        ),
        (
            [
                (
                    Some(1),
                    String::new(),
                    "psicl: nothing was told to stop: nothing answers at the home's socket, and the home's lock (`vault.process.lock`) is held. Whatever holds it may be a vault process that is starting or ending, one that runs without its socket, or another program. While it is held no new vault process of this psicl can serve the home. Do this again in a moment; where it says the same, end the process that holds that file\n".to_string()
                ),
                (
                    Some(1),
                    String::new(),
                    "psicl: nothing was told to lock: nothing answers at the home's socket, and the home's lock (`vault.process.lock`) is held. Whatever holds it may be a vault process that is starting or ending, one that runs without its socket, or another program. While it is held no new vault process of this psicl can serve the home. A vault process that holds it may still hold a key open. Do this again in a moment; where it says the same, end the process that holds that file\n".to_string()
                ),
                (
                    Some(0),
                    "no vault process answers at the home's socket, and the home's lock (`vault.process.lock`) is held. Whatever holds it may be a vault process that is starting or ending, one that runs without its socket, or another program. While it is held no new vault process of this psicl can serve the home. Ask again in a moment; where it says the same, end the process that holds that file\n".to_string(),
                    String::new()
                ),
                (
                    Some(1),
                    String::new(),
                    "psicl: nothing was dropped, and the vault's password is as it was: nothing was told to stop: nothing answers at the home's socket, and the home's lock (`vault.process.lock`) is held. Whatever holds it may be a vault process that is starting or ending, one that runs without its socket, or another program. While it is held no new vault process of this psicl can serve the home. Do this again in a moment; where it says the same, end the process that holds that file\n".to_string()
                ),
            ],
            Some("as it is".to_string()),
            Some("as it is".to_string())
        )
    );
}

/// AND WHERE THE HOME'S LOCK IS FREE AND NOTHING ANSWERS, psicl says what
/// it says of a home with no vault process: `vault stop` and `vault
/// status` that none runs, `vault lock` that the vault is locked. Twice:
///
/// - in a home that has no lock's file (no vault process ever started
///   there), AND THE LOOK MAKES NONE: the file is not there afterwards;
/// - with the lock's file there and nobody holding it, and a plain file
///   at the socket's path: what a vault process that was ended leaves.
///
/// FAULTS CAUGHT: the lock's file made by the look; the file's presence
/// taken for the lock (a home whose vault process was ended is said to be
/// held, and its `vault stop` and `vault lock` fail).
#[test]
fn where_the_homes_lock_is_free_and_nothing_answers_psicl_says_no_vault_process_runs() {
    let made = Home::made(PathBuf::from(format!(
        "/tmp/psicl-vp-free-{}",
        std::process::id()
    )));
    let home = &made.0;
    let the_three = ["stop", "lock", "status"];
    let with_no_file = vault_commands(home, the_three);
    let made_by_the_look = home.join("vault.process.lock").exists();
    for name in ["vault.process.lock", "vault.sock"] {
        std::fs::write(home.join(name), "").unwrap();
    }
    let with_the_file_free = vault_commands(home, the_three);
    let no_process = [
        (
            Some(0),
            "no vault process runs\n".to_string(),
            String::new(),
        ),
        (Some(0), "the vault is locked\n".to_string(), String::new()),
        (
            Some(0),
            "no vault process runs (one starts locked when a key is needed)\n".to_string(),
            String::new(),
        ),
    ];
    assert_eq!(
        (with_no_file, made_by_the_look, with_the_file_free),
        (no_process.clone(), false, no_process)
    );
}

/// AND WHERE NOTHING ANSWERS AND THE HOME'S LOCK CANNOT BE LOOKED AT,
/// psicl SAYS THAT, IN ONE SENTENCE, and says of no process that it is not
/// there and of no key that it is locked. A FOLDER stands at the lock's
/// name: the open of the lock's file fails there whoever runs the test,
/// and nobody's rights are changed to play it. (A vault process that
/// starts in such a home goes on with no lock, so one may live there.) A
/// plain file is at the socket's path, which answers no connect. Each
/// command compared whole:
///
/// - `vault stop`: status 1, the sentence;
/// - `vault lock`: status 1, the sentence; "the vault is locked" is not
///   printed;
/// - `vault status`: status 0, the sentence on standard output;
/// - `vault reset`: status 1, the sentence after its own words, and
///   nothing is dropped: the `vault.lock` this test wrote is as it was.
///
/// The file at the socket's path is as it was.
/// FAULTS CAUGHT: a lock that could not be looked at taken for one that
/// is not held (the four say what they say of a home with no vault
/// process, and the reset drops the password's file); `vault lock`
/// printing that the vault is locked there; `vault status` failing there;
/// a reset that drops the password's file there.
#[test]
fn where_the_homes_lock_cannot_be_looked_at_and_nothing_answers_psicl_says_it_is_not_known() {
    let made = Home::made(PathBuf::from(format!(
        "/tmp/psicl-vp-unlooked-{}",
        std::process::id()
    )));
    let home = &made.0;
    std::fs::create_dir(home.join("vault.process.lock")).unwrap();
    for name in ["vault.sock", "vault.lock"] {
        std::fs::write(home.join(name), "as it is").unwrap();
    }
    let as_it_is = |name: &str| std::fs::read_to_string(home.join(name)).ok();
    let not_known = "the home's lock (`vault.process.lock`) could not be looked at (\"Is a directory (os error 21)\"), so whether a vault process holds a key open is not known\n";
    assert_eq!(
        (
            vault_commands(home, ["stop", "lock", "status", "reset"]),
            as_it_is("vault.sock"),
            as_it_is("vault.lock")
        ),
        (
            [
                (Some(1), String::new(), format!("psicl: {not_known}")),
                (Some(1), String::new(), format!("psicl: {not_known}")),
                (Some(0), not_known.to_string(), String::new()),
                (
                    Some(1),
                    String::new(),
                    format!("psicl: nothing was dropped, and the vault's password is as it was: {not_known}")
                ),
            ],
            Some("as it is".to_string()),
            Some("as it is".to_string())
        )
    );
}

/// AND WHERE THE VAULT PROCESS ANSWERS, WHAT psicl SAYS DOES NOT FOLLOW
/// ITS HOME'S LOCK. The real process holds the lock as long as it serves,
/// and answers: `vault lock`, `vault status` and `vault stop` say of it
/// what they say of a process that answers, whole.
/// FAULT CAUGHT: the lock asked whether or not the connect was taken (a
/// home whose vault process runs is said to be held, and the process is
/// told nothing).
#[test]
fn where_the_vault_process_answers_what_psicl_says_does_not_follow_its_homes_lock() {
    let made = Home::made(PathBuf::from(format!(
        "/tmp/psicl-vp-reached-{}",
        std::process::id()
    )));
    let home = made.0.clone();
    let served = Served::started(made, None);
    let pid = served.process.id();
    assert_eq!(
        vault_commands(&home, ["lock", "status", "stop"]),
        [
            (Some(0), "the vault is locked\n".to_string(), String::new()),
            (
                Some(0),
                format!("the vault process runs (pid {pid})\n{}", with_no_password()),
                String::new()
            ),
            (
                Some(0),
                "the vault process ended: its keys are locked\n".to_string(),
                String::new()
            ),
        ]
    );
}

/// AND STRAIGHT AFTER A STOP OF WHICH psicl SAID THAT THE PROCESS ENDED,
/// THE COMMANDS THAT FOLLOW FIND NO VAULT PROCESS. `vault stop` of the
/// real process and, with nothing between, `vault status`, `vault lock`
/// and a second `vault stop`, each compared whole: none of them says that
/// the home's lock is held. The process lets the lock go before it
/// answers the stop.
///
/// THIS IS THE ROAD A PERSON WALKS, AND THE ORDER ALONE DOES NOT FAIL IT
/// FOR CERTAIN: a process that answers first and lets the lock go an
/// instant later is mostly gone by the time the next psicl looks. The
/// order itself is held by a unit test of the process's own code
/// (`src/vaultd.rs`), with a lock whose letting go that test holds back.
/// FAULT CAUGHT: the stop answered first and the lock let go a while
/// after it (`vault status` says that the lock is held, and `vault lock`
/// and the second `vault stop` fail with the same).
#[test]
fn straight_after_a_vault_stop_that_ended_the_process_psicl_finds_no_vault_process() {
    let made = Home::made(PathBuf::from(format!(
        "/tmp/psicl-vp-stopped-{}",
        std::process::id()
    )));
    let home = made.0.clone();
    let _served = Served::started(made, None);
    assert_eq!(
        vault_commands(&home, ["stop", "status", "lock", "stop"]),
        [
            (
                Some(0),
                "the vault process ended: its keys are locked\n".to_string(),
                String::new()
            ),
            (
                Some(0),
                "no vault process runs (one starts locked when a key is needed)\n".to_string(),
                String::new()
            ),
            (Some(0), "the vault is locked\n".to_string(), String::new()),
            (
                Some(0),
                "no vault process runs\n".to_string(),
                String::new()
            ),
        ]
    );
}

/// A PEER THAT IS TURNED AWAY HAD NOTHING OF ITS REQUEST DONE. This
/// program, which is no psicl, writes the real vault process what a psicl
/// writes to set a home's first password: a request that changes the home
/// where it is done (anybody may set a first password). It is turned
/// away, and the home has no password: psicl's own `vault status` says so,
/// whole, and no `vault.lock` is in the home.
/// (On Linux `vault status` adds its line that the vault does not verify
/// which program asks; it is expected there. That branch is not run on
/// macOS.)
/// FAULT CAUGHT: `serve` doing what a peer asks before it turns the peer
/// away.
#[test]
fn a_peer_that_is_turned_away_had_nothing_of_its_request_done() {
    let made = Home::made(PathBuf::from(format!(
        "/tmp/psicl-vp-asked-{}",
        std::process::id()
    )));
    let home = made.0.clone();
    let served = Served::started(made, None);
    let first_password = psio::to_pssz(&Ask {
        op: "set_password".into(),
        text: "a password of this test".into(),
        ..Ask::default()
    });
    let answered = asked_by_this_program(&home.join("vault.sock"), &first_password);
    let status = psicl(&home).args(["vault", "status"]).output().unwrap();
    assert_eq!(
        (answered, ended(&status), home.join("vault.lock").exists()),
        (
            (turned_away(), true),
            (
                Some(0),
                format!(
                    "the vault process runs (pid {})\n{}",
                    served.process.id(),
                    with_no_password()
                ),
                String::new()
            ),
            false
        )
    );
}

/// What `psicl vault status` prints after its first line of a vault that
/// has no password. (On Linux it adds its line that the vault does not
/// verify which program asks. That branch is not run on macOS.)
fn with_no_password() -> String {
    let on_linux = if cfg!(target_os = "linux") {
        "on Linux the vault does not verify which program asks it: any program you run as this user can ask. What protects the keys is the lock\n"
    } else {
        ""
    };
    format!(
        "the vault has no password yet: `psicl vault unlock`, in a terminal, sets one\n{on_linux}"
    )
}

/// `psicl vault status` SAYS THE VAULT PROCESS'S NUMBER AS A NUMBER, OR
/// SAYS NONE. Of what the home's `vault.pid` holds it prints the number
/// that the text is, and no pid where the text is none. The real process
/// answers all the while. With the file as the process wrote it, the line
/// has its number. Then this test writes the file over with what is no
/// number (letters, an escape character, a line feed, a second line), and
/// then takes the file away: both times the first line is "the vault
/// process runs", and standard output, compared whole, holds nothing of
/// what was written.
/// FAULT CAUGHT: the file's text printed as it stands, its ends trimmed.
#[test]
fn psicl_vault_status_prints_the_pid_as_a_number_or_none() {
    let made = Home::made(PathBuf::from(format!(
        "/tmp/psicl-vp-pid-{}",
        std::process::id()
    )));
    let home = made.0.clone();
    let served = Served::started(made, None);
    let status = || ended(&psicl(&home).args(["vault", "status"]).output().unwrap());
    let as_the_process_wrote_it = status();
    std::fs::write(
        home.join("vault.pid"),
        "no number\u{1b}[2J\nand a second line\n",
    )
    .unwrap();
    let written_over = status();
    std::fs::remove_file(home.join("vault.pid")).unwrap();
    let with_no_file = status();
    let rest = with_no_password();
    let no_pid = (
        Some(0),
        format!("the vault process runs\n{rest}"),
        String::new(),
    );
    assert_eq!(
        [as_the_process_wrote_it, written_over, with_no_file],
        [
            (
                Some(0),
                format!(
                    "the vault process runs (pid {})\n{rest}",
                    served.process.id()
                ),
                String::new()
            ),
            no_pid.clone(),
            no_pid,
        ]
    );
}

/// A REAL VAULT PROCESS TURNS AWAY A REAL psicl THAT IS ANOTHER PROGRAM
/// FILE. The second program file is a copy of the built psicl, made by
/// this test in the home it made ([`COPY`]; the home's end removes it by
/// that name). The built psicl serves. Then:
///
/// - the copy's `vault status` is turned away: status 1, and psicl's
///   words for a vault process that answers only the program file that
///   started it, whole, with what ends that process;
/// - the copy's `vault stop` fails in words, whole: the process turned
///   it away before it read the stop, and runs on;
/// - the built psicl's `vault stop` ends the process, which it could not
///   if the copy's stop had: the process ends with status 0, its socket
///   and its `vault.pid` are gone, and the file of its lock stays.
///
/// FAULTS CAUGHT: `serve` answering a peer whatever its program (the
/// copy's status is answered); a stop taken from another program file
/// (the process is gone before its own psicl stops it); `vault.pid` left
/// by a process that ended.
#[test]
fn a_psicl_that_is_another_program_file_is_turned_away_by_the_real_vault_process() {
    let made = Home::made(PathBuf::from(format!(
        "/tmp/psicl-vp-copy-{}",
        std::process::id()
    )));
    let home = made.0.clone();
    let copy = home.join(COPY);
    std::fs::copy(PSICL, &copy).unwrap();
    let mut served = Served::started(made, None);
    let pid = served.process.id();

    let status = psicl_at(&copy, &home)
        .args(["vault", "status"])
        .output()
        .unwrap();
    assert_eq!(
        ended(&status),
        (
            Some(1),
            format!("the vault process runs (pid {pid})\n"),
            format!("psicl: the vault process turned this psicl away: a vault process answers only the psicl program file that started it, and this psicl is another file (another build, or a psicl that an update put into another folder). End it with the psicl that started it (that file's `psicl vault stop`), or end the process {pid} directly, and do this again. The keys' files stay; the key roots it held come again with the next sign-in through the browser\n")
        )
    );

    let stop = psicl_at(&copy, &home)
        .args(["vault", "stop"])
        .output()
        .unwrap();
    assert_eq!(
        ended(&stop),
        (
            Some(1),
            String::new(),
            format!("psicl: the vault process did not end: it still runs (the process {pid}), and its keys are as they were. It turned this psicl away before it read the stop: a vault process answers only the psicl program file that started it, and this psicl is another file (another build, or a psicl that an update put into another folder). End it with the psicl that started it (that file's `psicl vault stop`), or end the process {pid} directly. The keys' files stay\n")
        )
    );

    // (That it "ended" is said only of a process that took the stop: one that was gone says "no vault process runs".)
    let stop = psicl(&home).args(["vault", "stop"]).output().unwrap();
    assert_eq!(
        ended(&stop),
        (
            Some(0),
            "the vault process ended: its keys are locked\n".to_string(),
            String::new()
        )
    );
    assert_eq!(
        (
            served.ended().code(),
            home.join("vault.sock").exists(),
            home.join("vault.pid").exists(),
            home.join("vault.process.lock").exists()
        ),
        (Some(0), false, false, true)
    );
}

#[test]
fn the_vault_process_refuses_a_program_that_is_not_psicl_and_answers_psicl() {
    // (A short path: a socket's name is at most about a hundred bytes.)
    let made = Home::made(PathBuf::from(format!(
        "/tmp/psicl-vp-{}",
        std::process::id()
    )));
    let home = made.0.clone();
    let socket = home.join("vault.sock");
    let log = home.join("dev.log");
    // (The process is waited for by its `vault.pid`, not by a connection: this program connects EXACTLY ONCE.)
    let _served = Served::started(made, Some(&log));

    // ONE VAULT PROCESS A HOME: the process holds its home's lock (`vault.process.lock`) as long as
    // it serves, so this program, which asks for that lock without waiting, is not given it.
    // FAULT CAUGHT (planted, seen to fail here, taken out): the lock given back once the start is over.
    let lock = std::fs::OpenOptions::new()
        .write(true)
        .open(home.join("vault.process.lock"))
        .expect("the vault process made no lock file in its home");
    assert!(
        matches!(lock.try_lock(), Err(std::fs::TryLockError::WouldBlock)),
        "the vault process that runs does not hold its home's lock"
    );
    drop(lock);

    // A SECOND `psicl vault serve` OF THIS HOME, while the first runs and answers: it is not given the lock,
    // says the one line, ends with status 0 and touches nothing: the socket's file and `vault.pid` are the
    // first's still. (It ends before it looks at the socket, so it is no peer of the first.)
    let the_firsts = |home: &Path| {
        (
            std::fs::metadata(home.join("vault.sock"))
                .map(|socket| socket.ino())
                .ok(),
            std::fs::read_to_string(home.join("vault.pid")).ok(),
        )
    };
    let before = the_firsts(&home);
    let second = psicl(&home).args(["vault", "serve"]).output().unwrap();
    assert_eq!(
        (ended(&second), the_firsts(&home), before.0.is_some()),
        (
            (Some(0), String::new(), NOT_GIVEN.to_string()),
            before,
            true
        )
    );

    // THIS PROGRAM asks: one frame (its length, then what a request would be). It is told off, and nothing else.
    // WHICH OF ITS REASONS IS SAID, in the one sentence a vault process has for a program that is another
    // file than its own, AND EVERY OTHER MEMBER OF THE ANSWER IS EMPTY ([`turned_away`]): no path and no pid
    // (the log has those, below). And nothing more comes after it.
    // FAULTS CAUGHT (planted, seen to fail here, taken out): the peer's path put into the answer's text; the
    // answer's number left out; the answer written twice.
    assert_eq!(
        asked_by_this_program(&socket, b"status"),
        (turned_away(), true),
        "another program was answered, or told something else"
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
