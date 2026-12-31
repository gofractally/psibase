//! THE VAULT PROCESS RUNS ONLY THE VAULT'S MODULE OF ITS OWN psicl, shown
//! on the program itself. `psicl vault serve` reads the module that
//! `PSICL_VAULT_WASM` names; here that is a small one this test makes
//! (`memory`, `alloc`, `call`, and `form`, which answers a number), so
//! that the number is the test's to choose and no built `vault.wasm` is
//! needed.
//!
//! A module that says this psicl's number (`psibase_vault::FORM`) is run,
//! and the process gives that number for itself. A module that says
//! another number, and one with no `form`, is refused as it is loaded: the
//! process ends in words that name both numbers (or "none") and what to
//! do, the home's socket is never bound, and a psicl that needs the vault
//! is told the same words.
//!
//! A psicl that started the process and gave up waiting for its socket
//! looks at the module itself. Where the module is right it tries the
//! socket ONCE more, and where nothing answers still it says what it
//! knows and what to do next. Shown with the module given through two
//! named pipes, one that the process reads and one that the asking
//! psicl's look reads: whoever reads a pipe waits there until this test
//! writes, so the test says which of the two goes on first.
//!
//! ONE ORDER IS BY TIME, and it is psicl's own: the asking psicl tries
//! the socket for five seconds before its look. Within them the process
//! it started must be waiting at its pipe, and this test must have
//! turned the module's name to the other pipe. Where the process needs
//! longer to reach its read (a machine under load), the look reads at
//! the process's pipe. A test here is then red at one of its deadlines,
//! and the words of that red name whoever the test was waiting for
//! there, not this: such a red says that this order was lost, and
//! nothing of psicl. Neither test passes that way.
//!
//! FAULTS CAUGHT (planted, seen to fail here, then removed): the number not
//! looked at; a module with no `form` counted as this psicl's; the number
//! held to another figure than the constant; the words without the number
//! the module says; the module loaded after the socket is bound; the
//! words not carried to the psicl that started the process; the process
//! giving a number of its own; the socket not tried again after the look;
//! the last words asking after a module that was found; the last words
//! saying that the process did not start, and naming no next step; a
//! folder that is already there taken for a test's home.
use psio::{PsszPack, PsszUnpack};
use std::fs::{File, OpenOptions};
use std::io::{Read, Write};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::OpenOptionsExt;
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::process::{Child, Command, ExitStatus, Output, Stdio};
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

/// The smallest module the vault process loads: `memory`, `alloc`, `call`,
/// and `form` if a number is given, which answers it. (`call` answers no
/// bytes: nothing here asks the module anything.)
fn module(form: Option<u32>) -> Vec<u8> {
    fn leb(mut value: usize) -> Vec<u8> {
        let mut out = Vec::new();
        loop {
            let byte = (value & 0x7f) as u8;
            value >>= 7;
            if value == 0 {
                out.push(byte);
                return out;
            }
            out.push(byte | 0x80);
        }
    }
    // `i32.const`, its number as the instruction writes it (signed).
    fn i32_const(value: u32) -> Vec<u8> {
        let mut value = i64::from(value as i32);
        let mut out = vec![0x41];
        loop {
            let byte = (value & 0x7f) as u8;
            value >>= 7;
            if (value == 0 && byte & 0x40 == 0) || (value == -1 && byte & 0x40 != 0) {
                out.push(byte);
                return out;
            }
            out.push(byte | 0x80);
        }
    }
    fn section(id: u8, items: &[Vec<u8>]) -> Vec<u8> {
        let content = [leb(items.len()), items.concat()].concat();
        [vec![id], leb(content.len()), content].concat()
    }
    fn export(name: &str, kind: u8, index: u8) -> Vec<u8> {
        [leb(name.len()), name.as_bytes().to_vec(), vec![kind, index]].concat()
    }
    // No locals, the code, `end`.
    fn body(code: Vec<u8>) -> Vec<u8> {
        [leb(code.len() + 2), vec![0x00], code, vec![0x0b]].concat()
    }
    let mut functions = vec![vec![0], vec![1]];
    let mut exports = vec![
        export("memory", 2, 0),
        export("alloc", 0, 0),
        export("call", 0, 1),
    ];
    // `alloc` answers 0; `call` answers 0, which is no bytes at 0.
    let mut code = vec![body(vec![0x41, 0x00]), body(vec![0x42, 0x00])];
    if let Some(form) = form {
        functions.push(vec![2]);
        exports.push(export("form", 0, 2));
        code.push(body(i32_const(form)));
    }
    [
        b"\0asm\x01\0\0\0".to_vec(),
        // (i32) -> i32, (i32, i32) -> i64, () -> i32
        section(
            1,
            &[
                vec![0x60, 1, 0x7f, 1, 0x7f],
                vec![0x60, 2, 0x7f, 0x7f, 1, 0x7e],
                vec![0x60, 0, 1, 0x7f],
            ],
        ),
        section(3, &functions),
        // One memory, of one page.
        section(5, &[vec![0x00, 1]]),
        section(7, &exports),
        section(10, &code),
    ]
    .concat()
}

/// The pipe the vault process reads its module from, and the one the
/// asking psicl's look reads it from ([`Run::piped`]).
const PROCESS: &str = "process.pipe";
const ASKER: &str = "asker.pipe";

/// One home of this test, with the module in it. Whatever the test does,
/// the home's vault process is told to stop (one that a psicl started is
/// in a session of its own, and no child of this test), this test's own
/// children are ended, whoever waits at a pipe of the home is let go, and
/// the home is removed file by file.
struct Run {
    home: PathBuf,
    served: Option<Child>,
    asking: Option<Child>,
}

impl Run {
    fn new(tag: &str, form: Option<u32>) -> Run {
        let run = Run::empty(tag);
        std::fs::write(run.home.join("module.wasm"), module(form)).unwrap();
        run
    }

    fn empty(tag: &str) -> Run {
        // (A short path: a socket's name is at most about a hundred bytes.)
        let home = PathBuf::from(format!("/tmp/psicl-vm-{tag}-{}", std::process::id()));
        // THE HOME IS OF THIS TEST'S MAKING, OR THERE IS NO RUN. A folder that is already there is not: it
        // is refused in words, and no `Run` is made of it, so nothing in it is removed when the test ends.
        match std::fs::create_dir(&home) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => panic!(
                "{} is already there: a folder this test did not make is not its home, and is left as it is",
                home.display()
            ),
            Err(error) => panic!("{}: {error}", home.display()),
        }
        Run {
            home,
            served: None,
            asking: None,
        }
    }

    /// A home whose module comes through named pipes: the module's name
    /// leads to the pipe [`PROCESS`], and after [`Run::leads_to_the_askers_pipe`]
    /// to the pipe [`ASKER`]. A psicl that reads the module waits in its
    /// `open` of the pipe until this test opens the other end
    /// ([`Run::writer`]), and then for what the test writes: the bytes
    /// are the module's once that end is closed.
    fn piped(tag: &str) -> Run {
        let run = Run::empty(tag);
        for pipe in [PROCESS, ASKER] {
            let name = std::ffi::CString::new(run.home.join(pipe).as_os_str().as_bytes()).unwrap();
            // (`mkfifo` is given a path that ends in a zero byte and keeps nothing of it.)
            let made = unsafe { libc::mkfifo(name.as_ptr(), 0o600) };
            assert_eq!(made, 0, "{pipe}: {}", std::io::Error::last_os_error());
        }
        std::os::unix::fs::symlink(PROCESS, run.home.join("module.wasm")).unwrap();
        run
    }

    /// From here on the module's name leads to the asker's pipe. (One
    /// rename: the name leads to one of the two pipes at every moment.)
    fn leads_to_the_askers_pipe(&self) {
        std::os::unix::fs::symlink(ASKER, self.home.join("next.wasm")).unwrap();
        std::fs::rename(self.home.join("next.wasm"), self.home.join("module.wasm")).unwrap();
    }

    /// The writing end of `pipe`, once `who` waits to read the module
    /// there. (Opened without waiting: the system refuses that while
    /// nobody reads the pipe, and it is asked again.)
    fn writer(&mut self, pipe: &str, who: &str) -> File {
        let end = Instant::now() + Duration::from_secs(60);
        loop {
            match OpenOptions::new()
                .write(true)
                .custom_flags(libc::O_NONBLOCK)
                .open(self.home.join(pipe))
            {
                Ok(writer) => return writer,
                Err(error) if error.raw_os_error() == Some(libc::ENXIO) => {}
                Err(error) => panic!("{pipe}: {error}"),
            }
            if let Some(status) = self.asking.as_mut().unwrap().try_wait().unwrap() {
                panic!("the asking psicl ended ({status}) before {who} read the module");
            }
            assert!(Instant::now() < end, "{who} did not read the module");
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    /// `psicl vault unlock --password-stdin`, as a child of this test: a
    /// psicl that needs the vault, and starts its process. (The password
    /// is given on standard input, so that nothing is asked at a terminal
    /// whatever comes of it.)
    fn ask(&mut self) {
        let mut asking = self
            .psicl()
            .args(["vault", "unlock", "--password-stdin"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        asking
            .stdin
            .take()
            .unwrap()
            .write_all(b"a password of this test\n")
            .unwrap();
        self.asking = Some(asking);
    }

    /// How the asking psicl ended, with what it wrote.
    fn asked(&mut self) -> Output {
        let end = Instant::now() + Duration::from_secs(120);
        while self.asking.as_mut().unwrap().try_wait().unwrap().is_none() {
            assert!(Instant::now() < end, "the asking psicl did not end");
            std::thread::sleep(Duration::from_millis(20));
        }
        self.asking.take().unwrap().wait_with_output().unwrap()
    }

    fn psicl(&self) -> Command {
        let mut command = Command::new(PSICL);
        command
            .env("PSICL_HOME", &self.home)
            .env("PSICL_VAULT_WASM", self.home.join("module.wasm"))
            .stdin(Stdio::null());
        command
    }

    fn has(&self, name: &str) -> bool {
        self.home.join(name).exists()
    }

    /// `psicl vault serve`, as a child of this test.
    fn serve(&mut self) {
        let served = self
            .psicl()
            .args(["vault", "serve"])
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        self.served = Some(served);
    }

    /// How the child ended, if it has, with what it said.
    fn ended(&mut self) -> Option<(ExitStatus, String)> {
        let served = self.served.as_mut().unwrap();
        let status = served.try_wait().unwrap()?;
        let mut said = String::new();
        if let Some(mut stderr) = served.stderr.take() {
            stderr.read_to_string(&mut said).unwrap();
        }
        Some((status, said))
    }
}

impl Drop for Run {
    fn drop(&mut self) {
        if let Some(asking) = &mut self.asking {
            let _ = asking.kill();
            let _ = asking.wait();
        }
        // NOBODY IS LEFT WAITING AT A PIPE OF THIS HOME: the module's name leads to none from here on, and
        // whoever waits to read at one is let go by a writing end that is opened and closed at once (no
        // module comes of that: a vault process that reads nothing ends). Where nobody reads, the system
        // refuses the opening, which is all the same here.
        for name in ["module.wasm", "next.wasm"] {
            let _ = std::fs::remove_file(self.home.join(name));
        }
        for pipe in [PROCESS, ASKER] {
            let _ = OpenOptions::new()
                .write(true)
                .custom_flags(libc::O_NONBLOCK)
                .open(self.home.join(pipe));
        }
        let _ = self.psicl().args(["vault", "stop"]).output();
        if let Some(served) = &mut self.served {
            let _ = served.kill();
            let _ = served.wait();
        }
        // (`vault.process.lock`: a vault process makes it in its home as it starts, and never removes it.)
        for name in [
            "vault.sock",
            "vault.pid",
            "vault.lock",
            "vault.process.lock",
            PROCESS,
            ASKER,
        ] {
            let _ = std::fs::remove_file(self.home.join(name));
        }
        let _ = std::fs::remove_dir(self.home.join("keys"));
        let _ = std::fs::remove_dir(&self.home);
    }
}

/// A FOLDER THAT IS ALREADY THERE IS NOT OF A TEST'S MAKING: no run is
/// made in it, in words that name it, and it is left as it is. (The
/// folder here is this test's own: made a line before, and removed by
/// this test.)
/// FAULT CAUGHT: a folder that is already there taken for the home (it
/// is then emptied of the names a run removes, and removed, when the
/// test ends).
#[test]
fn a_home_that_is_already_there_is_refused_in_words_and_left_as_it_is() {
    let home = PathBuf::from(format!("/tmp/psicl-vm-there-{}", std::process::id()));
    std::fs::create_dir(&home).unwrap();
    let refused = std::panic::catch_unwind(|| drop(Run::empty("there")));
    let said = refused
        .err()
        .and_then(|why| why.downcast_ref::<String>().cloned());
    let left = home.is_dir();
    let _ = std::fs::remove_dir(&home);
    assert_eq!(
        (said, left),
        (
            Some(format!(
                "{} is already there: a folder this test did not make is not its home, and is left as it is",
                home.display()
            )),
            true
        )
    );
}

#[test]
fn a_module_that_says_this_psicls_number_is_run_and_the_process_gives_that_number() {
    let mut run = Run::new("own", Some(psibase_vault::FORM));
    run.serve();
    // (The wait is by the process's `vault.pid`, which it writes once its socket is bound: this program
    // connects exactly once, below.)
    let end = Instant::now() + Duration::from_secs(60);
    while !run.has("vault.pid") {
        if let Some((status, said)) = run.ended() {
            panic!("the vault process ended as it started ({status}): {said}");
        }
        assert!(
            Instant::now() < end,
            "the vault process did not open its socket"
        );
        std::thread::sleep(Duration::from_millis(20));
    }

    // THE PROCESS GIVES THE MODULE'S NUMBER FOR ITSELF. Every answer of the process carries its number, the
    // one to a program that is not psicl too: this test's program is such a one, and asks one frame.
    let mut stream = UnixStream::connect(run.home.join("vault.sock")).unwrap();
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
        .expect("the vault process said nothing");
    let mut frame = vec![0u8; u32::from_le_bytes(length) as usize];
    stream.read_exact(&mut frame).unwrap();
    let answer: Answer = psio::from_pssz(&frame).unwrap();
    // (The NUMBER alone is held here. What that answer says in words is held where the refusal itself is
    // shown: tests/vault_peer.rs.)
    assert_eq!(answer.version, Some(psibase_vault::FORM));
}

/// A module that says `said` (in words: `says`) is refused as it is loaded.
fn refused(tag: &str, said: Option<u32>, says: &str) {
    let mut run = Run::new(tag, said);
    let words = format!(
        "{} is not this psicl's vault.wasm (it says {says}, this psicl is built for {}) and is not run: build the vault's module from the sources this psicl is built from (rust/psicl/dev-build.sh makes both), or name the right file in PSICL_VAULT_WASM",
        run.home.join("module.wasm").display(),
        psibase_vault::FORM
    );

    // THE PROCESS ITSELF ENDS AS IT LOADS THE MODULE, and says why.
    run.serve();
    let end = Instant::now() + Duration::from_secs(60);
    let (status, told) = loop {
        if let Some(ended) = run.ended() {
            break ended;
        }
        assert!(
            !run.has("vault.pid"),
            "the vault process runs a module that says {says}"
        );
        assert!(
            Instant::now() < end,
            "the vault process neither ended nor opened its socket"
        );
        std::thread::sleep(Duration::from_millis(20));
    };
    assert_eq!(
        (status.code(), told.as_str()),
        (Some(1), format!("psicl: {words}\n").as_str())
    );
    // NOTHING WAS BOUND: the module is refused before the home's socket is there, so nothing was asked of
    // the process, and nothing was sealed or opened by that module.
    assert_eq!(
        (run.has("vault.sock"), run.has("vault.pid")),
        (false, false),
        "the home's socket was bound"
    );

    // A psicl THAT NEEDS THE VAULT starts the process, which ends as above with nobody to tell (nothing of
    // a terminal is its output): the psicl that started it says the words. (The password is given on
    // standard input, so that nothing is asked at a terminal whatever comes of it.)
    let mut asking = run
        .psicl()
        .args(["vault", "unlock", "--password-stdin"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    asking
        .stdin
        .take()
        .unwrap()
        .write_all(b"a password of this test\n")
        .unwrap();
    let asked = asking.wait_with_output().unwrap();
    assert_eq!(
        (
            asked.status.code(),
            String::from_utf8_lossy(&asked.stdout).as_ref(),
            String::from_utf8_lossy(&asked.stderr).as_ref(),
        ),
        (
            Some(1),
            "",
            format!("psicl: the vault process did not start: {words}\n").as_str()
        )
    );
}

#[test]
fn a_module_that_says_another_number_is_refused_as_it_is_loaded_in_words_that_name_both() {
    let other = psibase_vault::FORM + 1;
    refused("other", Some(other), &other.to_string());
}

#[test]
fn a_module_that_says_no_number_is_refused_as_it_is_loaded_in_words_that_say_so() {
    refused("none", None, "none");
}

/// This psicl's module, written to a pipe's writing end, which is then
/// closed: whoever reads there has the whole module and goes on.
fn given(mut writer: File) {
    writer
        .write_all(&module(Some(psibase_vault::FORM)))
        .unwrap();
}

/// THE SOCKET IS TRIED ONCE MORE AFTER THE LOOK. A vault process that is
/// slow to load its module opens its socket after the psicl that started
/// it gave up waiting. That psicl then looks at the module itself, and by
/// the time it has found the module right the process may be there.
///
/// Here the process is held at its read of the module until the asking
/// psicl has begun its own look, comes up while that look is held, and
/// the look is then let go. The one connect after it reaches the process,
/// and the asking psicl goes on with what it was asked: a first password,
/// by which the process makes the home's lock.
#[test]
fn a_process_that_came_up_during_the_look_is_reached_by_the_one_try_after_it() {
    let mut run = Run::piped("late");
    run.ask();
    // The process the asking psicl started waits at its pipe. From here on the module's name leads to the
    // other pipe, where the asking psicl's look waits once it has given up on the socket.
    let process = run.writer(PROCESS, "the vault process");
    run.leads_to_the_askers_pipe();
    let look = run.writer(ASKER, "the asking psicl");
    // THE LOOK IS HELD, AND THE PROCESS COMES UP: it is given its module, and writes its `vault.pid` once its
    // socket is bound.
    given(process);
    let end = Instant::now() + Duration::from_secs(60);
    while !run.has("vault.pid") {
        assert!(
            Instant::now() < end,
            "the vault process did not open its socket"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
    // THE LOOK IS LET GO: it finds the module right, and the socket is tried once more.
    given(look);
    let asked = run.asked();
    assert_eq!(
        (asked.status.code(), run.has("vault.lock")),
        (Some(0), true),
        "{}",
        String::from_utf8_lossy(&asked.stderr)
    );
}

/// WHERE NOTHING ANSWERS AFTER THAT TRY EITHER, psicl says what it knows:
/// it started the vault process and waited for its socket, nothing
/// answers there, and the module (the file it has just read, by its name)
/// is its own. It does not say that the process did not start, which it
/// does not know, and asks nothing about the module. AND THE NEXT STEP:
/// asked again, a process that was only slow is reached; `psicl vault
/// serve` in a terminal says why it ends.
///
/// Here the process is held at its read of the module to the end, and the
/// asking psicl's look is given this psicl's module.
#[test]
fn a_process_that_never_came_up_is_said_without_asking_after_the_module_that_was_found() {
    let mut run = Run::piped("never");
    run.ask();
    // (Held to the end of this test: the process reads on, and never has a module.)
    let _process = run.writer(PROCESS, "the vault process");
    run.leads_to_the_askers_pipe();
    given(run.writer(ASKER, "the asking psicl"));
    let asked = run.asked();
    assert_eq!(
        (
            asked.status.code(),
            String::from_utf8_lossy(&asked.stdout).as_ref(),
            String::from_utf8_lossy(&asked.stderr).as_ref(),
        ),
        (
            Some(1),
            "",
            format!(
                "psicl: nothing answers at {}: this psicl started the vault process and waited for its socket, and the vault's module ({}) is this psicl's. Do this again: a vault process that was only slow is reached then. Where nothing answers again, `psicl vault serve` in a terminal says why it ends\n",
                run.home.join("vault.sock").display(),
                run.home.join("module.wasm").display()
            )
            .as_str()
        )
    );
}
