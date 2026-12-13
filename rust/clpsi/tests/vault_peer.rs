//! THE VAULT PROCESS ANSWERS clpsi ONLY, shown on the real process: this
//! test's own program is NOT clpsi, so it is "another program of the same
//! user that opens the socket itself".
//!
//! FAULTS CAUGHT: the peer's program not looked at in `serve` (the check
//! taken out of the accept loop, or made to say yes: this program is then
//! answered); every peer refused (clpsi itself is then refused too).
//! What it does NOT show: that a program which RUNS clpsi is stopped. It
//! is not; the lock is the bar.
//!
//! It needs `vault.wasm` beside the clpsi that cargo built, or named by
//! `CLPSI_VAULT_WASM` (rust/clpsi/dev-build.sh makes it).
use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

const CLPSI: &str = env!("CARGO_BIN_EXE_clpsi");

/// The process is ended, and the test's home taken away file by file (nothing is removed by a tree), whatever the test does.
struct Served(Child, PathBuf);
impl Drop for Served {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
        for name in ["vault.sock", "vault.pid", "vault.lock"] {
            let _ = std::fs::remove_file(self.1.join(name));
        }
        let _ = std::fs::remove_dir(self.1.join("keys"));
        let _ = std::fs::remove_dir(&self.1);
    }
}

fn clpsi(home: &Path) -> Command {
    let mut command = Command::new(CLPSI);
    command.env("CLPSI_HOME", home).stdin(Stdio::null());
    command
}

#[test]
fn the_vault_process_refuses_a_program_that_is_not_clpsi_and_answers_clpsi() {
    let beside = Path::new(CLPSI).with_file_name("vault.wasm");
    assert!(
        std::env::var_os("CLPSI_VAULT_WASM").is_some() || beside.exists(),
        "no vault.wasm beside {CLPSI}: build it (rust/clpsi/dev-build.sh) or set CLPSI_VAULT_WASM; this test runs the real vault process"
    );
    // (A short path: a socket's name is at most about a hundred bytes.)
    let home = PathBuf::from(format!("/tmp/clpsi-vp-{}", std::process::id()));
    std::fs::create_dir_all(&home).unwrap();
    let socket = home.join("vault.sock");
    let _served = Served(
        clpsi(&home)
            .args(["vault", "serve"])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap(),
        home.clone(),
    );
    let end = Instant::now() + Duration::from_secs(60);
    while UnixStream::connect(&socket).is_err() {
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
        .expect("the vault process said nothing to a program that is not clpsi");
    let mut answer = vec![0u8; u32::from_le_bytes(length) as usize];
    stream.read_exact(&mut answer).unwrap();
    let said = String::from_utf8_lossy(&answer);
    assert!(
        said.contains("the vault process answers clpsi only"),
        "another program was answered: {said}"
    );
    // And nothing more comes: the connection is closed.
    assert_eq!(
        stream.read(&mut [0u8; 1]).unwrap_or(0),
        0,
        "the connection of another program stays open"
    );

    // clpsi ITSELF is answered by the same process.
    let status = clpsi(&home).args(["vault", "status"]).output().unwrap();
    let told = String::from_utf8_lossy(&status.stdout).to_string()
        + &String::from_utf8_lossy(&status.stderr);
    assert!(
        status.status.success() && told.contains("the vault process runs"),
        "clpsi vault status: {told}"
    );
    assert!(
        !told.contains("answers clpsi only"),
        "clpsi itself was refused: {told}"
    );

    let _ = clpsi(&home).args(["vault", "stop"]).output();
}
