//! WHAT psicl PRINTS OF A VAULT PROCESS'S TEXT, shown on the program
//! itself. A PUBLIC KEY (`psicl key public`, `generate`, `import`) is
//! printed as the process gave it; where psicl does not print such text
//! as it came, the command fails (status 1), prints nothing on standard
//! output, and says in psicl's own words what the process gave: text of
//! more than a thousand characters, or text with a character psicl does
//! not print.
//!
//! A vault process is PLAYED on the socket of a home the test made: it
//! answers the status that every key command asks first (a password is
//! set, the vault is unlocked), and then the command's one request with
//! a text.
//!
//! FAULTS CAUGHT: the text printed whatever it is; a line feed among what
//! psicl does not print; `psicl key import` saying that the key's public
//! key follows before it is known whether it is printed.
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

/// What the vault process says of its lock, as it packs it.
#[derive(Default, PsszPack, PsszUnpack)]
struct Status {
    password_set: bool,
    locked: bool,
    idle: u64,
    left: u64,
    wrong: u32,
    wait: u64,
    taken_locked: u32,
    taken: Vec<Taken>,
    dropped: Vec<String>,
}
#[derive(Default, PsszPack, PsszUnpack)]
struct Taken {
    account: String,
    when: u64,
}

/// The file of a key that `psicl key import` reads, in the test's home.
const KEY_FILE: &str = "a-key.pem";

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
        for name in ["vault.sock", KEY_FILE] {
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
    let dir = PathBuf::from(format!("/tmp/psicl-vpr-there-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    std::fs::write(dir.join(KEY_FILE), "as it is").unwrap();
    let refused = std::panic::catch_unwind(|| drop(Home::made(dir.clone())));
    let said = refused
        .err()
        .and_then(|why| why.downcast_ref::<String>().cloned());
    let left = std::fs::read_to_string(dir.join(KEY_FILE)).ok();
    let _ = std::fs::remove_file(dir.join(KEY_FILE));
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

/// What `psicl key <words>` comes to (its status, what it prints, what it
/// says) in a home of this test's making (`tag` is in its name; the
/// command runs in it, and [`KEY_FILE`] is a file there) where a PLAYED
/// process answers two requests: the status, and then the command's own
/// with `text`.
fn key_command(tag: &str, words: &[&str], text: &str) -> (Option<i32>, String, String) {
    // (A short path: a socket's name is at most about a hundred bytes.)
    let home = Home::made(PathBuf::from(format!(
        "/tmp/psicl-vpr-{tag}-{}",
        std::process::id()
    )));
    std::fs::write(home.0.join(KEY_FILE), "a key's text").unwrap();
    let listener = UnixListener::bind(home.0.join("vault.sock")).unwrap();
    let answers = [
        Answer {
            bytes: psio::to_pssz(&Status {
                password_set: true,
                ..Status::default()
            }),
            ..Answer::default()
        },
        Answer {
            text: text.to_string(),
            ..Answer::default()
        },
    ];
    let (ended, command_ended) = std::sync::mpsc::channel::<()>();
    std::thread::spawn(move || {
        for answer in answers {
            let (mut stream, _) = listener.accept().unwrap();
            // A request is read off the socket (its length, then that
            // many bytes) and answered, and the connection is over.
            let mut length = [0u8; 4];
            let _ = stream.read_exact(&mut length);
            let mut request = vec![0u8; u32::from_le_bytes(length) as usize];
            let _ = stream.read_exact(&mut request);
            let answer = psio::to_pssz(&Answer {
                version: Some(psibase_vault::FORM),
                ..answer
            });
            let _ = stream
                .write_all(&(answer.len() as u32).to_le_bytes())
                .and_then(|_| stream.write_all(&answer));
        }
        // THE SOCKET STAYS THE PLAYED PROCESS'S until the command has
        // ended: where nothing listens at a home's socket, a psicl that
        // asks starts that home's vault process.
        let _ = command_ended.recv();
        drop(listener);
    });
    let ran = Command::new(PSICL)
        .arg("key")
        .args(words)
        .current_dir(&home.0)
        .env_clear()
        .env("PSICL_HOME", &home.0)
        .env("PSICL_PASSPHRASE_STORE", "file")
        .env("PSICL_PASSPHRASE", "a passphrase")
        .stdin(Stdio::null())
        .output()
        .unwrap();
    drop(ended);
    (
        ran.status.code(),
        String::from_utf8_lossy(&ran.stdout).into_owned(),
        String::from_utf8_lossy(&ran.stderr).into_owned(),
    )
}

/// THE THREE COMMANDS THAT PRINT A PUBLIC KEY, each with three texts a
/// played process gives: PEM text of three lines, printed as it came
/// (`psicl key import` says before it that the key is in the vault); a
/// thousand and one characters; and a line that ends with a carriage
/// return and a line feed. Of the last two each command fails with status
/// 1, prints nothing, and says its own sentence, whole. (The figures are
/// written out here: a thousand is the most.)
#[test]
fn psicl_prints_a_public_key_as_the_vault_process_gave_it_or_says_what_it_gave() {
    let pem = "-----BEGIN PUBLIC KEY-----\nMADE+UP/TEXT=\n-----END PUBLIC KEY-----\n";
    let long = format!("a line\n{}\n", "k".repeat(993));
    let returned = "a line\r\n";
    assert_eq!(
        [
            key_command("pub", &["public", "alice"], pem),
            key_command("pub-long", &["public", "alice"], &long),
            key_command("pub-cr", &["public", "alice"], returned),
            key_command("made", &["generate", "alice"], pem),
            key_command("made-long", &["generate", "alice"], &long),
            key_command("made-cr", &["generate", "alice"], returned),
            key_command("in", &["import", KEY_FILE, "--name=alice"], pem),
            key_command("in-long", &["import", KEY_FILE, "--name=alice"], &long),
            key_command("in-cr", &["import", KEY_FILE, "--name=alice"], returned),
        ],
        [
            (Some(0), pem.to_string(), String::new()),
            (
                Some(1),
                String::new(),
                "psicl: the vault process gave, for the public key of the key `alice`, text of more than 1000 characters: psicl prints nothing of it\n".to_string()
            ),
            (
                Some(1),
                String::new(),
                "psicl: the vault process gave, for the public key of the key `alice`, text with a character that psicl does not print (a control character other than a line feed, a separator of lines or of paragraphs, or a character that turns the direction of text): psicl prints nothing of it\n".to_string()
            ),
            (Some(0), pem.to_string(), String::new()),
            (
                Some(1),
                String::new(),
                "psicl: the vault process answered that the key `alice` is made, and gave for its public key text of more than 1000 characters: psicl prints nothing of it\n".to_string()
            ),
            (
                Some(1),
                String::new(),
                "psicl: the vault process answered that the key `alice` is made, and gave for its public key text with a character that psicl does not print (a control character other than a line feed, a separator of lines or of paragraphs, or a character that turns the direction of text): psicl prints nothing of it\n".to_string()
            ),
            (
                Some(0),
                pem.to_string(),
                "the key `alice` is in the vault; its public key:\n".to_string()
            ),
            (
                Some(1),
                String::new(),
                "psicl: the vault process answered that the key `alice` is taken in, and gave for its public key text of more than 1000 characters: psicl prints nothing of it\n".to_string()
            ),
            (
                Some(1),
                String::new(),
                "psicl: the vault process answered that the key `alice` is taken in, and gave for its public key text with a character that psicl does not print (a control character other than a line feed, a separator of lines or of paragraphs, or a character that turns the direction of text): psicl prints nothing of it\n".to_string()
            ),
        ]
    );
}
