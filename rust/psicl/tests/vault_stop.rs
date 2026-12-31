//! `psicl vault stop` SAYS WHAT HAPPENED, shown on the program itself:
//! where the vault process refuses the stop, the command fails (status 1)
//! and says that the process still runs, with its pid; it prints nothing
//! on standard output and never says "locked".
//!
//! A vault process is PLAYED on the home's socket: it takes the stop and
//! turns it away as the real one turns away a peer that is not its own
//! program. (The real refusal, from a real process to a psicl at another
//! path, needs a second program file: that is a run by hand.)
//!
//! FAULT CAUGHT: the command printing a line and ending with status 0
//! whatever the stop came to.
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

/// The test's home, taken away file by file whatever the test does.
struct Home(PathBuf);
impl Drop for Home {
    fn drop(&mut self) {
        for name in ["vault.sock", "vault.pid"] {
            let _ = std::fs::remove_file(self.0.join(name));
        }
        let _ = std::fs::remove_dir(&self.0);
    }
}

#[test]
fn psicl_vault_stop_fails_in_words_where_the_vault_process_refuses_the_stop() {
    // (A short path: a socket's name is at most about a hundred bytes.)
    let home = Home(PathBuf::from(format!(
        "/tmp/psicl-vst-{}",
        std::process::id()
    )));
    std::fs::create_dir_all(&home.0).unwrap();
    std::fs::write(home.0.join("vault.pid"), "4242").unwrap();
    let listener = UnixListener::bind(home.0.join("vault.sock")).unwrap();
    std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        // The stop is taken off the socket (its length, then that many
        // bytes) and refused, and the connection is over.
        let mut length = [0u8; 4];
        let _ = stream.read_exact(&mut length);
        let mut stop = vec![0u8; u32::from_le_bytes(length) as usize];
        let _ = stream.read_exact(&mut stop);
        let refusal = psio::to_pssz(&Answer {
            error: Some("the vault process answers psicl only: the program that asked is not this process's program file".to_string()),
            // (The stop's answer is taken whatever its version.)
            version: Some(2),
            ..Answer::default()
        });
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
    // (What it says, whole: psicl's own words for the sentence the process wrote, and what ends such a process.)
    assert_eq!(
        (
            stopped.status.code(),
            String::from_utf8_lossy(&stopped.stdout).as_ref(),
            String::from_utf8_lossy(&stopped.stderr).as_ref(),
        ),
        (
            Some(1),
            "",
            "psicl: the vault process did not end: it still runs (pid 4242), and its keys are as they were. It refused the stop: a vault process answers only the psicl program file that started it, and this psicl is another file (another build, or a psicl that an update put into another folder). End it with the psicl that started it (`vault stop`), or end the process 4242 itself. The keys' files stay\n"
        )
    );
}
