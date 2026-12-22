//! THE VAULT PROCESS ANSWERS clpsi ONLY, shown on the real process: this
//! test's own program is NOT clpsi, so it is "another program of the same
//! user that opens the socket itself".
//!
//! FAULTS CAUGHT: the peer's program not looked at in `serve` (the check
//! taken out of the accept loop, or made to say yes: this program is then
//! answered); every peer refused (clpsi itself is then refused too).
//! What it does NOT show: that a program which RUNS clpsi is stopped. It
//! is not; the lock is the bar. Nor what Linux says of an undumpable
//! peer: this test's program is dumpable, on every system.
//!
//! And that the vault process says each refusal, with its reason, in the
//! log a developer asked for (`CLPSI_LOG`).
//!
//! And THE SIGN-OUT WITH THE VAULT LOCKED, by `clpsi logout` and by
//! `clpsi logout --network <address>`, through that process: its socket, and its
//! module as it is shipped. (The other tests of the sign-out ask the
//! process's code in their own thread.)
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
        for name in [
            "vault.sock",
            "vault.pid",
            "vault.lock",
            "dev.log",
            "session.json",
        ] {
            let _ = std::fs::remove_file(self.1.join(name));
        }
        // (What the sign-outs left: each file by its own path, and then the folder it was in.)
        for folder in ["keys", "passphrases", "networks"] {
            for name in names_in(&self.1.join(folder)) {
                let _ = std::fs::remove_file(self.1.join(folder).join(name));
            }
            let _ = std::fs::remove_dir(self.1.join(folder));
        }
        let _ = std::fs::remove_dir(&self.1);
    }
}

/// The names of what is in a folder, in order. (None: nothing.)
fn names_in(folder: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(folder)
        .map(|entries| {
            entries
                .flatten()
                .map(|entry| entry.file_name().to_string_lossy().to_string())
                .collect()
        })
        .unwrap_or_default();
    names.sort();
    names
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
    let log = home.join("dev.log");
    let _served = Served(
        clpsi(&home)
            .args(["vault", "serve"])
            .env("CLPSI_LOG", &log)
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

    // AN OPERATION THE VAULT REFUSES, asked by clpsi itself: a first password, the lock, a wrong password.
    let typed = |words: &str| {
        let mut child = clpsi(&home)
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
    assert!(clpsi(&home)
        .args(["vault", "lock"])
        .output()
        .unwrap()
        .status
        .success());
    assert!(
        !typed("another password\n"),
        "a wrong password unlocked the vault"
    );

    // THE REFUSALS ARE IN THE LOG a developer asked for (`CLPSI_LOG`), each with its reason: the peer turned
    // away with both programs' paths, and the operation by name with what its asker was told.
    // FAULTS CAUGHT (planted, seen to fail here, taken out): the peer's refusal not logged; an operation's
    // refusal not logged.
    let logged = std::fs::read_to_string(&log).unwrap_or_default();
    let me = std::env::current_exe().unwrap();
    assert!(
        logged.lines().any(|line| line
            .starts_with("vault: a peer that is not this clpsi was turned away: its program is ")
            && line.contains(me.file_name().unwrap().to_str().unwrap())
            && line.contains("this vault's is ")),
        "the peer's refusal is not in the log, with why: {logged}"
    );
    assert!(
        logged.lines().any(|line| line == "vault: unlock_vault was refused: that is not the vault's password"),
        "an operation's refusal is not in the log: {logged}"
    );
    // What was answered is not there, and neither password is.
    assert!(
        logged.lines().count() == 2
            && !logged.contains("first password")
            && !logged.contains("another"),
        "more than the two refusals is in the log: {logged}"
    );

    // SIGNING OUT, THE VAULT STILL LOCKED. Two sessions of this home, the home's own (alice) and another
    // network's (bob), each with a key in the vault that clpsi kept a passphrase for (in a file: no test
    // reaches a system's store). Nobody is asked anything. The locked vault answers, each key goes out of
    // its list, and clpsi says where each file is; the session and what was kept are gone.
    // FAULTS CAUGHT (planted, seen to fail here, taken out): a sign-out, of either kind, not telling the
    // vault, ending as a failure, or not saying what it has to (the lock, the key's name, where the file
    // is, who was signed in); `forget` not among what a locked vault answers; a locked `forget` deleting
    // the file it put aside; the other network's session, the home's, or what was kept, left there.
    let private = |path: PathBuf, bytes: &[u8]| {
        use std::os::unix::fs::PermissionsExt;
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, bytes).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
    };
    for name in ["alice", "bob"] {
        // (A locked vault opens nothing: what is in a key's file does not matter here.)
        private(home.join(format!("keys/{name}.key")), b"a key's file");
        private(home.join(format!("passphrases/{name}")), b"kept");
    }
    private(
        home.join("session.json"),
        br#"{"api":"https://one.example","user":"alice","key":"alice"}"#,
    );
    private(
        home.join("networks/side.example.json"),
        br#"{"api":"https://side.example","user":"bob","key":"bob"}"#,
    );
    let sign_out = |network: Option<&str>| {
        let mut command = clpsi(&home);
        command.env("CLPSI_PASSPHRASE_STORE", "file").arg("logout");
        if let Some(network) = network {
            command.args(["--network", network]);
        }
        let out = command.output().unwrap();
        (
            out.status.success(),
            String::from_utf8_lossy(&out.stdout).to_string(),
            String::from_utf8_lossy(&out.stderr).to_string(),
        )
    };
    let aside = |name: &str, said: &str| {
        said.contains("the vault is locked")
            && said.contains(&format!("the key `{name}`"))
            && said.contains(&format!("keys/{name}.aside-"))
    };
    let keys = || names_in(&home.join("keys"));

    let (done, told, said) = sign_out(Some("side.example"));
    assert!(
        done && told.contains("signed out of side.example (was bob)") && aside("bob", &said),
        "clpsi logout --network side.example: {told}{said}"
    );
    assert!(
        matches!(&keys()[..], [alice, bob] if alice == "alice.key" && bob.starts_with("bob.aside-")),
        "{:?}",
        keys()
    );
    assert!(
        !home.join("networks/side.example.json").exists(),
        "the other network's session is still there"
    );
    assert!(
        !home.join("passphrases/bob").exists(),
        "what clpsi kept for bob's key is still there"
    );

    let (done, _, said) = sign_out(None);
    assert!(
        done && aside("alice", &said)
            && matches!(&keys()[..], [alice, bob] if alice.starts_with("alice.aside-") && bob.starts_with("bob.aside-")),
        "clpsi logout: {said} {:?}",
        keys()
    );
    let session = std::fs::read_to_string(home.join("session.json")).unwrap_or_default();
    assert!(
        !session.contains("alice"),
        "the home's own session is still alice's: {session}"
    );

    let _ = clpsi(&home).args(["vault", "stop"]).output();
}
