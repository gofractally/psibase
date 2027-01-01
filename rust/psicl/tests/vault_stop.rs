//! `psicl vault stop` SAYS WHAT HAPPENED, shown on the program itself:
//! where the vault process answers the stop with a refusal, the command
//! fails (status 1) and says that the process still runs, and which
//! process the home names; it prints nothing on standard output and never
//! says "locked".
//!
//! A vault process is PLAYED on the home's socket: it takes the stop off
//! the socket and answers the sentence with which the real one turns away
//! a peer that is not its own program; in a second test it refuses in
//! words psicl does not know.
//! (The real refusal, from a real process to a psicl at another path, is
//! shown in tests/vault_peer.rs: a copy of the built psicl is the second
//! program file there.)
//!
//! FAULTS CAUGHT: the command printing a line and ending with status 0
//! whatever the stop came to; a process that turns psicl away said to
//! have refused the stop; no way on said of a refusal psicl does not
//! know.
use psio::{PsszPack, PsszUnpack};
use std::io::{Read, Write};
use std::os::unix::net::UnixListener;
use std::path::PathBuf;
use std::process::{Command, Stdio};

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
/// it did: its two files by their names, then the folder. One that is
/// already there is not of the test's making: it is refused in words and
/// left as it is, and there is no home whose end would remove from it.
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
        for name in ["vault.sock", "vault.pid"] {
            let _ = std::fs::remove_file(self.0.join(name));
        }
        let _ = std::fs::remove_dir(&self.0);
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
    let dir = PathBuf::from(format!("/tmp/psicl-vst-there-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    std::fs::write(dir.join("vault.pid"), "as it is").unwrap();
    let refused = std::panic::catch_unwind(|| drop(Home::made(dir.clone())));
    let said = refused
        .err()
        .and_then(|why| why.downcast_ref::<String>().cloned());
    let left = std::fs::read_to_string(dir.join("vault.pid")).ok();
    let _ = std::fs::remove_file(dir.join("vault.pid"));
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

/// What `psicl vault stop` comes to (its status, what it prints, what it
/// says) in a home of this test's making (`tag` is in its name) where a
/// PLAYED process has written the pid 4242, takes the stop off the home's
/// socket and refuses it in `words`.
fn stop_refused_in(tag: &str, words: &str) -> (Option<i32>, String, String) {
    // (A short path: a socket's name is at most about a hundred bytes.)
    let home = Home::made(PathBuf::from(format!(
        "/tmp/psicl-vst-{tag}-{}",
        std::process::id()
    )));
    std::fs::write(home.0.join("vault.pid"), "4242").unwrap();
    let listener = UnixListener::bind(home.0.join("vault.sock")).unwrap();
    let refusal = psio::to_pssz(&Answer {
        error: Some(words.to_string()),
        // (The stop's answer is taken whatever its version.)
        version: Some(2),
        ..Answer::default()
    });
    std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        // The stop is taken off the socket (its length, then that many
        // bytes) and refused, and the connection is over.
        let mut length = [0u8; 4];
        let _ = stream.read_exact(&mut length);
        let mut stop = vec![0u8; u32::from_le_bytes(length) as usize];
        let _ = stream.read_exact(&mut stop);
        let _ = stream
            .write_all(&(refusal.len() as u32).to_le_bytes())
            .and_then(|_| stream.write_all(&refusal));
    });
    let stopped = Command::new(PSICL)
        .args(["vault", "stop"])
        .env_clear()
        .env("PSICL_HOME", &home.0)
        .stdin(Stdio::null())
        .output()
        .unwrap();
    (
        stopped.status.code(),
        String::from_utf8_lossy(&stopped.stdout).into_owned(),
        String::from_utf8_lossy(&stopped.stderr).into_owned(),
    )
}

#[test]
fn psicl_vault_stop_fails_in_words_where_the_vault_process_refuses_the_stop() {
    // (What it says, whole: psicl's own words for the sentence the process wrote, and what ends such a process.)
    assert_eq!(
        stop_refused_in(
            "known",
            "the vault process answers psicl only: the program that asked is not this process's program file"
        ),
        (
            Some(1),
            String::new(),
            "psicl: the vault process did not end: it still runs (the process 4242), and its keys are as they were. It turned this psicl away before it read the stop: a vault process answers only the psicl program file that started it, and this psicl is another file (another build, or a psicl that an update put into another folder). End it with the psicl that started it (that file's `psicl vault stop`), or end the process 4242 directly. The keys' files stay\n".to_string()
        )
    );
}

/// A REFUSAL psicl DOES NOT KNOW is printed as the process's own words, in
/// quotes, with no cause of psicl's and the one way on that holds of
/// every refusal: to end it directly. The played process takes the stop
/// off the socket first, so the stop was written: it "refused the stop".
/// FAULT CAUGHT: no way on said of a refusal psicl does not know.
#[test]
fn psicl_vault_stop_names_the_way_on_of_a_refusal_it_does_not_know() {
    assert_eq!(
        stop_refused_in("unknown", "THE PROCESS'S WORDS"),
        (
            Some(1),
            String::new(),
            "psicl: the vault process did not end: it still runs (the process 4242), and its keys are as they were. It refused the stop (\"THE PROCESS'S WORDS\"). End the process 4242 directly. The keys' files stay\n".to_string()
        )
    );
}
