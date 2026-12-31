//! WHAT psicl PRINTS OF A VAULT PROCESS'S TEXT, shown on the program
//! itself. A PUBLIC KEY (`psicl key public`, `generate`, `import`) is
//! printed as the process gave it; where psicl does not print such text
//! as it came, the command fails (status 1), prints nothing on standard
//! output, and says in psicl's own words what the process gave: text of
//! more than a thousand characters, or text with a character psicl does
//! not print.
//!
//! THE NAMES OF A LIST (`psicl key list`: the keys; `psicl vault status`
//! and an unlock: the accounts for which keys were taken in while the
//! vault was locked, and those whose key roots were dropped) are listed
//! up to the first thousand, and a line of psicl's own after them says
//! how many more the process named.
//!
//! A vault process is PLAYED on the socket of a home the test made: it
//! answers each connection of the command in turn (for a key command the
//! status that is asked first: a password is set, the vault is unlocked;
//! then the command's one request).
//!
//! FAULTS CAUGHT: the text printed whatever it is; a line feed among what
//! psicl does not print; `psicl key import` saying that the key's public
//! key follows before it is known whether it is printed; a list printed
//! whole; the line for what is not listed left out.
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
/// it did: its three files by their names, then the folder. One that is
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
        for name in ["vault.sock", "vault.pid", KEY_FILE] {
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

/// A status as a vault process answers it.
fn status(status: Status) -> Answer {
    Answer {
        bytes: psio::to_pssz(&status),
        ..Answer::default()
    }
}

/// What `psicl <words>` comes to (its status, what it prints, what it
/// says), with `typed` as its standard input, in a home of this test's
/// making (`tag` is in its name; the command runs in it; [`KEY_FILE`] is
/// a file there, and its `vault.pid` holds 4242) where a PLAYED process
/// answers one connection for each of `answers`, in their order. The
/// command's clock is UTC.
fn psicl_against(
    tag: &str,
    words: &[&str],
    typed: &str,
    answers: Vec<Answer>,
) -> (Option<i32>, String, String) {
    // (A short path: a socket's name is at most about a hundred bytes.)
    let home = Home::made(PathBuf::from(format!(
        "/tmp/psicl-vpr-{tag}-{}",
        std::process::id()
    )));
    std::fs::write(home.0.join(KEY_FILE), "a key's text").unwrap();
    std::fs::write(home.0.join("vault.pid"), "4242").unwrap();
    let listener = UnixListener::bind(home.0.join("vault.sock")).unwrap();
    let (ended, command_ended) = std::sync::mpsc::channel::<()>();
    std::thread::spawn(move || {
        for answer in answers {
            let (mut stream, _) = listener.accept().unwrap();
            // What is asked is read off the socket (its length, then that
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
    let mut command = Command::new(PSICL)
        .args(words)
        .current_dir(&home.0)
        .env_clear()
        .env("PSICL_HOME", &home.0)
        .env("PSICL_PASSPHRASE_STORE", "file")
        .env("PSICL_PASSPHRASE", "a passphrase")
        .env("TZ", "UTC")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let _ = command.stdin.take().unwrap().write_all(typed.as_bytes());
    let ran = command.wait_with_output().unwrap();
    drop(ended);
    (
        ran.status.code(),
        String::from_utf8_lossy(&ran.stdout).into_owned(),
        String::from_utf8_lossy(&ran.stderr).into_owned(),
    )
}

/// What `psicl key <words>` comes to against a played process that
/// answers the status (a password is set, the vault is unlocked) and then
/// the command's own request with `answer`.
fn key_command(tag: &str, words: &[&str], answer: Answer) -> (Option<i32>, String, String) {
    psicl_against(
        tag,
        &[&["key"][..], words].concat(),
        "",
        vec![
            status(Status {
                password_set: true,
                ..Status::default()
            }),
            answer,
        ],
    )
}

/// A public key's text as a vault process answers it.
fn text(text: &str) -> Answer {
    Answer {
        text: text.to_string(),
        ..Answer::default()
    }
}

/// Made-up names of a list, `many` of them, in their order.
fn names(many: usize) -> Vec<String> {
    (0..many).map(|at| format!("name-{at:04}")).collect()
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
            key_command("pub", &["public", "alice"], text(pem)),
            key_command("pub-long", &["public", "alice"], text(&long)),
            key_command("pub-cr", &["public", "alice"], text(returned)),
            key_command("made", &["generate", "alice"], text(pem)),
            key_command("made-long", &["generate", "alice"], text(&long)),
            key_command("made-cr", &["generate", "alice"], text(returned)),
            key_command("in", &["import", KEY_FILE, "--name=alice"], text(pem)),
            key_command(
                "in-long",
                &["import", KEY_FILE, "--name=alice"],
                text(&long)
            ),
            key_command(
                "in-cr",
                &["import", KEY_FILE, "--name=alice"],
                text(returned)
            ),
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

/// What stands after the count in psicl's line for the names of a list
/// that are not listed. (The figure is written out here: a thousand is
/// the most psicl lists.)
const THE_FIRST: &str = "(psicl lists the first 1000 that the vault process names)";

/// What psicl says where a vault is unlocked.
const WHILE_UNLOCKED: &str =
    "While unlocked, other programs you run can ask this vault to open sealed data.";

/// `psicl key list` LISTS THE FIRST THOUSAND KEYS a played process names,
/// one on a line of standard output: of a thousand every one, and nothing
/// else; of 1023 the first thousand, and on standard error psicl's line
/// that 23 are not listed.
#[test]
fn psicl_key_list_lists_the_first_thousand_keys_and_says_how_many_more_there_are() {
    let listed = |tag: &str, many: usize| {
        key_command(
            tag,
            &["list"],
            Answer {
                names: names(many),
                ..Answer::default()
            },
        )
    };
    let first: String = names(1000).iter().map(|key| format!("{key}\n")).collect();
    assert_eq!(
        [listed("list", 1000), listed("list-more", 1023)],
        [
            (Some(0), first.clone(), String::new()),
            (
                Some(0),
                first,
                format!("psicl: keys not listed: 23 {THE_FIRST}\n")
            ),
        ]
    );
}

/// A status as a played process answers it once the vault is unlocked:
/// keys were taken in for 1023 accounts while it was locked (each at the
/// first second of 1970), and the key roots of 1023 were dropped.
fn many_accounts() -> Status {
    Status {
        password_set: true,
        taken: names(1023)
            .into_iter()
            .map(|account| Taken { account, when: 0 })
            .collect(),
        dropped: names(1023),
        ..Status::default()
    }
}

/// `psicl vault status` LISTS THE FIRST THOUSAND ACCOUNTS OF EACH LIST a
/// played process names in its status, on standard output, and after
/// each list psicl's line that 23 are not listed. (The played process
/// answers two connections: the one that asks whether a process runs, on
/// which nothing is asked, and the status.)
#[test]
fn psicl_vault_status_lists_the_first_thousand_accounts_of_each_list() {
    let ran = psicl_against(
        "status",
        &["vault", "status"],
        "",
        vec![Answer::default(), status(many_accounts())],
    );
    let mut printed = format!("the vault process runs (pid 4242)\nunlocked: locks in 0 s with nothing asked (idle time 0 s). {WHILE_UNLOCKED}\n");
    for account in names(1000) {
        printed += &format!("taken in while locked: {account}\n");
    }
    printed += &format!("taken in while locked, not listed: 23 {THE_FIRST}\n");
    for account in names(1000) {
        printed +=
            &format!("key roots dropped at the last unlock (they did not open): {account}\n");
    }
    printed += &format!("key roots dropped at the last unlock, not listed: 23 {THE_FIRST}\n");
    if cfg!(target_os = "linux") {
        printed += "on Linux the vault does not verify which program asks it: any program you run as this user can ask. What protects the keys is the lock\n";
    }
    assert_eq!(ran, (Some(0), printed, String::new()));
}

/// AN UNLOCK SAYS THE FIRST THOUSAND ACCOUNTS OF EACH LIST of the status
/// a played process answers it, on standard error, and after each list
/// psicl's line that 23 are not listed. (`psicl vault unlock
/// --password-stdin`, the password a made-up line: the played process is
/// asked its status, which says locked, and then the unlock.)
#[test]
fn an_unlock_says_the_first_thousand_accounts_of_each_list() {
    let ran = psicl_against(
        "unlock",
        &["vault", "unlock", "--password-stdin"],
        "a made-up password\n",
        vec![
            status(Status {
                password_set: true,
                locked: true,
                ..Status::default()
            }),
            status(many_accounts()),
        ],
    );
    let mut said = String::new();
    for account in names(1000) {
        said += &format!("psicl: the key roots this vault held for the account {account} could not be opened and were dropped. Its signing key is kept. Sign in to it again through the browser (`psicl login`) to have its sealed data readable here.\n");
    }
    said += &format!("psicl: accounts whose key roots were dropped, not listed: 23 {THE_FIRST}\n");
    for account in names(1000) {
        said += &format!("psicl: while the vault was locked, keys were taken in for the account {account} (1970-01-01 00:00). If that was not you, `psicl logout` it and replace that account's key.\n");
    }
    said += &format!("psicl: accounts for which keys were taken in while the vault was locked, not listed: 23 {THE_FIRST}\n");
    said += &format!("{WHILE_UNLOCKED}\n");
    assert_eq!(ran, (Some(0), String::new(), said));
}
