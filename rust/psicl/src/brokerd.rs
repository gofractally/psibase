//! The terminal's host as a process of its own: `psicl broker serve`, and
//! a terminal's side of the channel to it.
//!
//! ```text
//!   psicl (a terminal) ── unix socket ── psicl broker serve
//!   keys, pointer presses, its size      the broker, every plugin instance, the views,
//!   in; composed frames out; no wasm     the event socket, the vault's client
//! ```
//!
//! One per (home, chain, user): the user's lock
//! `<home>/<chain>/<user>/broker.lock` settles who it is, and it listens on
//! `<home>/broker/<digest of chain and user>.sock` (see [`socket_path`] for
//! why not beside the lock; the directory 0700, the socket 0600, and the
//! peer's uid checked before anything is read from a connection). It is
//! started by the first psicl that finds none and ends when its last
//! terminal has gone, after a grace (`$PSICL_BROKER_GRACE_MS`, 3000), so
//! that a psicl right after another finds it warm.
//!
//! The records are pssz, each behind a 4-byte length: a kind and that
//! kind's own record. The first from a terminal is `hello`. A terminal
//! sends only input (`key`, `mouse`, `resize`, `bye`): never an envelope,
//! and who sent a record is the connection it came on, never a field.
//! A connection that is no terminal's sends one record and is over:
//! `stop`, `status`, or `session` (the home's session file was written,
//! says its writer; the record carries nothing).
//!
//! STAGE 2b (this file as it is): the process hosts EVERY terminal of its
//! user at once. There is one driver (one broker, one instance of each
//! plugin, one event socket, one vault client) and, per attached
//! terminal, a `tui::App` (what is in front, its sign-in screen, its
//! notice) and that terminal's own part of the driver
//! ([`crate::driver::Terminal`]: its screen, its questions, its `--yes`,
//! passphrase and `--at-least-block`). A terminal's VIEWS are run by this
//! process outside the broker ([`crate::views`]: a set per terminal). The
//! loop steps the driver ONCE and then lets each terminal act.
//!
//! Whose a question, a passphrase prompt or a presented view is: the
//! terminal whose view made the request that led to it, and nobody
//! else's (`Driver::whose`). What no terminal's view asked for is
//! declined; it is never put before whoever happens to be attached.
//!
//! Nobody is told `busy` any more. (An older broker process says it; a
//! terminal that hears it runs in its own process, as before.)

use crate::driver::renewal::KeyTrial;
use crate::driver::{Driver, Unattended};
use crate::screen::{Cell, Grid};
use crate::tui::{App, Outcome};
use anyhow::{anyhow, bail, Context, Result};
use psibase_client_plugin::term::Key;
use psio::{PsszPack, PsszUnpack};
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::unix::{OwnedReadHalf, OwnedWriteHalf};
use tokio::net::UnixStream;
use tokio::sync::mpsc;

/// The protocol's version. It changes only for what an older reader
/// cannot ignore; otherwise the protocol grows by new kinds of record and
/// trailing optional members.
pub const VERSION: u32 = 1;

pub mod kind {
    // A terminal's.
    pub const HELLO: &str = "hello";
    pub const KEY: &str = "key";
    pub const MOUSE: &str = "mouse";
    pub const RESIZE: &str = "resize";
    pub const BYE: &str = "bye";
    /// The answer to `want`: what this terminal keeps for that key ([`super::Loan`]).
    pub const LEND: &str = "lend";
    /// Instead of a hello: the process ends (`psicl broker stop`).
    pub const STOP: &str = "stop";
    /// Instead of a hello: whether a process answers (`psicl broker status`).
    pub const STATUS: &str = "status";
    /// Instead of a hello: THE HOME'S SESSION FILE WAS WRITTEN, says
    /// whoever wrote it (`psicl login`, `logout`, a terminal's own process
    /// after a sign-in or a sign-out: [`super::session_written`]). IT
    /// CARRIES NOTHING, and a body it came with is not read. The process
    /// reads the file itself and tells its terminals what it finds there;
    /// the sender is answered nothing, and causes nothing else.
    pub const SESSION: &str = "session";
    // The broker process's.
    pub const FRAME: &str = "frame";
    pub const NOTICE: &str = "notice";
    pub const ENDED: &str = "ended";
    /// The user chose another account of the vault on the sign-in screen
    /// and its key is locked: the terminal is asked for what it keeps for
    /// THAT key (the body: the key's name). It answers with `lend`.
    pub const WANT: &str = "want";
    /// A locked vault took a key in under the new passphrase this terminal
    /// lent in its hello (the body: the key's name and nothing else; no
    /// passphrase travels). The terminal keeps that passphrase for that
    /// key. It answers nothing and nothing waits for it: a terminal that
    /// does not know the kind passes over it, as over any it does not know.
    pub const KEEP: &str = "keep";
}

/// How a terminal's time at the broker process ended (`Ended.outcome`).
pub mod ended {
    /// The user left.
    pub const QUIT: &str = "quit";
    /// The user asked to be somebody else (`account`; none: nobody).
    pub const SWITCH: &str = "switch";
    /// The home's session was changed by another process (`why`).
    pub const FOLLOW: &str = "follow";
    /// Not taken, in words (`why`): another version, other settings while
    /// terminals are attached.
    pub const REFUSED: &str = "refused";
    /// Not taken: a terminal is attached already (stage 1 hosts one).
    pub const BUSY: &str = "busy";
    /// Not taken: this process was started with other settings and has no
    /// terminal; it ends now, and the newcomer starts one with its own.
    pub const RESTART: &str = "restart";
    /// The session could not be started, or the process was stopped (`why`).
    pub const FAILED: &str = "failed";
}

#[derive(Debug, Clone, Default, PsszPack, PsszUnpack)]
struct Record {
    kind: String,
    body: Vec<u8>,
}

/// One thing a broker process was started with, by name: the node, an
/// app's `--dev` directory, a `PSICL_*` variable, the home's session.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack)]
pub struct Setting {
    pub name: String,
    pub value: String,
}

/// What a terminal keeps for ONE key ([`crate::keep`]), lent to the
/// broker process: in the hello for the key the session signs with, in a
/// `lend` record for a key the process asked for. NEVER `Debug`: it
/// carries passphrases (`crate::keep::never_debug` refuses to compile one).
#[derive(Clone, Default, PsszPack, PsszUnpack)]
pub struct Loan {
    /// The key's name in the vault.
    pub name: String,
    /// What is kept for it: none, or one.
    pub passphrases: Vec<String>,
}

/// The first record of a terminal. NEVER `Debug`: `passphrase`, `stored`
/// and `fresh` are passphrases (`crate::keep::never_debug` refuses to
/// compile a `derive(Debug)` here), and no hello is ever formatted into a log.
#[derive(Clone, Default, PsszPack, PsszUnpack)]
pub struct Hello {
    pub version: u32,
    pub cols: u16,
    pub rows: u16,
    /// The app to open at once; none: the home screen.
    pub app: Option<String>,
    /// `--yes`: this terminal's transactions are approved without the question.
    pub yes: bool,
    /// Nobody is at this screen (a script): no browser is opened for it.
    pub headless: bool,
    /// `--at-least-block`.
    pub at_least: u32,
    /// What this terminal would start a broker process with.
    pub settings: Vec<Setting>,
    /// `$PSICL_PASSPHRASE` of the terminal's process, for the questions of
    /// THIS connection only: held in memory while the connection lasts,
    /// never written, never logged. Sent only over a channel that is the
    /// user's alone ([`channel_is_private`]); otherwise none, and the key
    /// counts as locked for this terminal.
    pub passphrase: Option<String>,
    /// What the terminal's process keeps of passphrases psicl made
    /// ([`crate::keep`]), LENT for this connection and handled exactly as
    /// `passphrase` is: sent only over a channel that is the user's
    /// alone, held in memory while the connection lasts, never written
    /// by this process, never logged.
    ///
    /// `stored`: what is kept for ONE key, the key this session signs
    /// with (the home's signed-in key), and for no other. A broker
    /// process acts for one account; the kept passphrase of any other key
    /// of the vault stays in the terminal's process, and crosses only
    /// when the user chooses that account on the sign-in screen here and
    /// this process asks for it by name (`want`, answered by `lend`).
    /// `fresh`: a new one, for a key that arrives from the browser during
    /// this connection; the terminal keeps it when it is told that a key
    /// was put under it: with the end of the session where the node took
    /// the sign-in ([`Ended::kept`]), and at once where a locked vault
    /// took the key in and no session ends for it (`keep`).
    /// `fresh_in_file`: it would rest in a file (the sign-in screen says
    /// so).
    pub stored: Option<Loan>,
    pub fresh: Option<String>,
    pub fresh_in_file: Option<bool>,
    /// The directory the terminal's process was started in: where its
    /// chooser of files opens ([`crate::files`]). A trailing optional.
    pub cwd: Option<String>,
}

impl Hello {
    /// What this hello lends of kept passphrases.
    fn lent(&self) -> crate::keep::Kept {
        if self.stored.is_none() && self.fresh.is_none() {
            return crate::keep::Kept::Nothing;
        }
        crate::keep::Kept::Lent(crate::keep::Lent {
            stored: self
                .stored
                .iter()
                .flat_map(|loan| {
                    loan.passphrases
                        .iter()
                        .map(|secret| (loan.name.clone(), secret.clone()))
                })
                .collect(),
            fresh: self.fresh.clone(),
            in_file: self.fresh_in_file.unwrap_or(false),
        })
    }

    /// The hello with what a terminal lends ([`crate::keep::lend`]): what
    /// it keeps for the session's key `key`, and the new passphrase.
    pub fn lending(mut self, key: Option<&str>, lent: crate::keep::Lent) -> Hello {
        self.stored = key.map(|key| Loan {
            name: key.to_string(),
            passphrases: lent
                .stored
                .into_iter()
                .filter(|(name, _)| name == key)
                .map(|(_, secret)| secret)
                .collect(),
        });
        self.fresh = lent.fresh;
        self.fresh_in_file = Some(lent.in_file);
        self
    }

    /// The hello as it goes over a channel that is NOT the user's alone:
    /// without anything that is a passphrase.
    fn without_passphrases(mut self) -> Hello {
        self.passphrase = None;
        self.stored = None;
        self.fresh = None;
        self.fresh_in_file = None;
        self
    }

    fn has_passphrases(&self) -> bool {
        self.passphrase.is_some() || self.stored.is_some() || self.fresh.is_some()
    }
}

#[derive(Debug, Clone, Default, PsszPack, PsszUnpack)]
struct MouseIn {
    kind: String,
    x: u16,
    y: u16,
}

#[derive(Debug, Clone, Default, PsszPack, PsszUnpack)]
struct Size {
    cols: u16,
    rows: u16,
}

/// The whole screen, composed. `cells`: 14 bytes a cell (the character,
/// foreground, background as u32, the style as u16; little-endian).
#[derive(Debug, Clone, Default, PsszPack, PsszUnpack)]
struct FrameOut {
    cols: u16,
    rows: u16,
    cells: Vec<u8>,
    cursor: bool,
    cursor_x: u16,
    cursor_y: u16,
    /// How many of this terminal's input records were handled before this
    /// frame was composed: a script waits for the frame that answers its
    /// last key, so what it writes is never the screen before the key.
    input: u64,
}

#[derive(Debug, Clone, Default, PsszPack, PsszUnpack)]
struct Ended {
    outcome: String,
    why: String,
    account: Option<String>,
    /// The app to open in the session that follows a sign-in.
    then: Option<String>,
    /// The account's key was put in the vault under the passphrase this
    /// terminal lent (`Hello::fresh`): the terminal keeps it now.
    kept: Option<bool>,
}

fn frame_of(grid: &Grid, input: u64) -> FrameOut {
    let mut cells = Vec::with_capacity(grid.cells.len() * 14);
    for cell in &grid.cells {
        cells.extend_from_slice(&(cell.ch as u32).to_le_bytes());
        cells.extend_from_slice(&cell.fg.to_le_bytes());
        cells.extend_from_slice(&cell.bg.to_le_bytes());
        cells.extend_from_slice(&cell.style.to_le_bytes());
    }
    let (cursor_x, cursor_y) = grid.cursor.unwrap_or_default();
    FrameOut {
        cols: grid.cols,
        rows: grid.rows,
        cells,
        cursor: grid.cursor.is_some(),
        cursor_x,
        cursor_y,
        input,
    }
}

fn grid_of(frame: &FrameOut) -> Option<Grid> {
    if frame.cells.len() != frame.cols as usize * frame.rows as usize * 14 {
        return None;
    }
    let word = |bytes: &[u8]| u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
    let cells = frame
        .cells
        .chunks_exact(14)
        .map(|c| Cell {
            ch: char::from_u32(word(&c[0..4])).unwrap_or(' '),
            fg: word(&c[4..8]),
            bg: word(&c[8..12]),
            style: u16::from_le_bytes([c[12], c[13]]),
        })
        .collect();
    Some(Grid {
        cols: frame.cols,
        rows: frame.rows,
        cells,
        cursor: frame.cursor.then_some((frame.cursor_x, frame.cursor_y)),
    })
}

fn packed<T: psio::pssz::PsszPack<psio::Pssz>>(kind: &str, body: &T) -> Vec<u8> {
    let record = psio::to_pssz(&Record {
        kind: kind.to_string(),
        body: psio::to_pssz(body),
    });
    let mut bytes = (record.len() as u32).to_le_bytes().to_vec();
    bytes.extend_from_slice(&record);
    bytes
}

fn bare(kind: &str) -> Vec<u8> {
    let record = psio::to_pssz(&Record {
        kind: kind.to_string(),
        body: Vec::new(),
    });
    let mut bytes = (record.len() as u32).to_le_bytes().to_vec();
    bytes.extend_from_slice(&record);
    bytes
}

async fn read_record(stream: &mut OwnedReadHalf) -> Result<Record> {
    let mut len = [0u8; 4];
    stream.read_exact(&mut len).await?;
    let len = u32::from_le_bytes(len) as usize;
    if len > 8 << 20 {
        bail!("a record too large");
    }
    let mut bytes = vec![0u8; len];
    stream.read_exact(&mut bytes).await?;
    psio::from_pssz::<Record>(&bytes).map_err(|e| anyhow!("not a record: {e}"))
}

extern "C" {
    #[link_name = "getuid"]
    fn libc_getuid() -> u32;
    #[link_name = "setsid"]
    fn libc_setsid() -> i32;
    #[link_name = "dup2"]
    fn libc_dup2(from: i32, to: i32) -> i32;
}

/// Makes a broker process that is about to be started a process of no
/// terminal: a session of its own (`setsid`), so that it has no
/// controlling terminal and is in nobody's process group. The terminal
/// that starts it is only the first to need it: a hang-up of that
/// terminal's tty, or its Ctrl-C, is not the broker process's to hear.
/// Its input is nothing; its error stream (and its output, once it has
/// said `ready`) is its log, [`log_path`].
pub fn detached(command: &mut std::process::Command, dir: &Path) -> Result<()> {
    use std::os::unix::fs::OpenOptionsExt;
    let log = log_path(dir);
    std::fs::create_dir_all(socket_dir(&log))?;
    std::fs::set_permissions(socket_dir(&log), std::fs::Permissions::from_mode(0o700))?;
    let log = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .mode(0o600)
        .open(&log)
        .with_context(|| format!("opening {}", log.display()))?;
    command.stdin(std::process::Stdio::null()).stderr(log);
    own_session(command);
    Ok(())
}

/// A process that is about to be started gets a session of its own
/// (`setsid`): no controlling terminal, nobody's process group. What a
/// terminal starts this way does not hear that terminal's hang-up or its
/// Ctrl-C. For the broker process and the vault process.
pub fn own_session(command: &mut std::process::Command) {
    use std::os::unix::process::CommandExt;
    // (Between fork and exec, in the child: `setsid` is one system call.)
    unsafe {
        command.pre_exec(|| match libc_setsid() {
            -1 => Err(std::io::Error::last_os_error()),
            _ => Ok(()),
        });
    }
}

/// The log of the broker process whose user's directory is `dir`: beside
/// its socket. What the process itself says when it fails (a panic's
/// words); never a passphrase or a token. (`$PSICL_LOG` is the
/// developer's log, of every psicl, and is something else.)
pub fn log_path(dir: &Path) -> PathBuf {
    socket_path(dir).with_extension("log")
}

fn my_uid() -> u32 {
    unsafe { libc_getuid() }
}

/// Whether a connection is taken: its peer is the user this process runs as.
pub fn peer_allowed(peer_uid: Option<u32>, my_uid: u32) -> bool {
    peer_uid == Some(my_uid)
}

/// Whether the channel is the user's alone: the directory is a directory
/// (itself: not a link to one), theirs, and nobody else can enter it; and
/// the socket in it is theirs and owner-only (itself, not a link). A
/// passphrase is sent over nothing else. Neither is looked at through a
/// link (`symlink_metadata`): a link where the directory should be is
/// somebody's way to another place, and is not private whatever it leads to.
pub fn channel_is_private(dir: &Path, socket: &Path, uid: u32) -> bool {
    let own = |path: &Path, others: u32, directory: bool| {
        std::fs::symlink_metadata(path).map_or(false, |m| {
            !m.file_type().is_symlink()
                && m.is_dir() == directory
                && m.uid() == uid
                && m.permissions().mode() & others == 0
        })
    };
    own(dir, 0o077, true) && own(socket, 0o177, false)
}

/// The directory a broker process is about to make its socket in, looked
/// at itself (not through a link) BEFORE the socket is bound: a directory,
/// this user's, nobody else's to enter. Otherwise the process does not serve.
fn socket_dir_is_ours(dir: &Path, uid: u32) -> bool {
    std::fs::symlink_metadata(dir).map_or(false, |m| {
        m.is_dir()
            && !m.file_type().is_symlink()
            && m.uid() == uid
            && m.permissions().mode() & 0o077 == 0
    })
}

/// The first setting two lists differ in, by name.
pub fn differing(mine: &[Setting], theirs: &[Setting]) -> Option<String> {
    let value = |list: &[Setting], name: &str| {
        list.iter()
            .find(|s| s.name == name)
            .map(|s| s.value.clone())
    };
    let mut names: Vec<&String> = mine.iter().chain(theirs).map(|s| &s.name).collect();
    names.sort();
    names.dedup();
    names
        .into_iter()
        .find(|name| value(mine, name) != value(theirs, name))
        .cloned()
}

/// The socket of the broker process whose user's directory is `dir`
/// (`<home>/<chain>/<user>`): `<home>/broker/<16 hex digits>.sock`, the
/// digits a digest of the chain and the user. NOT beside the lock: a
/// socket's path has a small bound (104 bytes on macOS, 108 on Linux), and
/// a home's path, a chain id of 64 digits and a name do not fit in it.
/// `<home>/broker` is the user's alone (0700) and holds nothing else.
pub fn socket_path(dir: &Path) -> PathBuf {
    use sha2::{Digest, Sha256};
    let name = |path: Option<&Path>| {
        path.and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default()
    };
    let (user, chain) = (name(Some(dir)), name(dir.parent()));
    let digest: String = Sha256::digest(format!("{chain}/{user}").as_bytes())
        .iter()
        .take(8)
        .map(|b| format!("{b:02x}"))
        .collect();
    let home = dir.parent().and_then(|chain| chain.parent()).unwrap_or(dir);
    home.join("broker").join(format!("{digest}.sock"))
}

/// The directory a socket is in.
fn socket_dir(socket: &Path) -> &Path {
    socket.parent().unwrap_or(socket)
}

fn lock_path(dir: &Path) -> PathBuf {
    dir.join("broker.lock")
}

// ---------------------------------------------------------------------
// The broker process

enum In {
    Record(Record),
    Gone,
}

/// A terminal that is attached: its session (`App`, which is lent the
/// process's one driver for each thing it does), and the way back to its
/// process.
struct Seat {
    app: App,
    out: mpsc::UnboundedSender<Vec<u8>>,
    /// The task that writes to the terminal what `out` is sent. It ends
    /// when `out` is let go of and all of it is written (or cannot be).
    written: tokio::task::JoinHandle<()>,
    shown: Option<Grid>,
    /// Input records handled, and how many the last frame sent answered.
    input: u64,
    answered: Option<u64>,
}

fn serve_connection(
    connection: u64,
    mut read: OwnedReadHalf,
    mut write: OwnedWriteHalf,
    inbox: mpsc::UnboundedSender<(u64, In)>,
) -> (mpsc::UnboundedSender<Vec<u8>>, tokio::task::JoinHandle<()>) {
    let (out, mut outbox) = mpsc::unbounded_channel::<Vec<u8>>();
    let written = tokio::spawn(async move {
        while let Some(bytes) = outbox.recv().await {
            if write.write_all(&bytes).await.is_err() {
                break;
            }
        }
        let _ = write.shutdown().await;
    });
    tokio::spawn(async move {
        loop {
            match read_record(&mut read).await {
                Ok(record) => {
                    if inbox.send((connection, In::Record(record))).is_err() {
                        break;
                    }
                }
                Err(_) => {
                    let _ = inbox.send((connection, In::Gone));
                    break;
                }
            }
        }
    });
    (out, written)
}

/// How long a broker process that is about to end waits, at most, until
/// what it told its terminals last is written to them
/// ([`last_words_written`]).
const LAST_WORD_WAIT: Duration = Duration::from_secs(1);

/// WHAT A TERMINAL WAS TOLD LAST IS WRITTEN BEFORE THE PROCESS ENDS: the
/// tasks of a process that has ended write nothing more. Each terminal's
/// sender is let go of here. Its writer then writes what was sent,
/// closes its half of the connection and ends, and THAT END IS WAITED
/// FOR: not a time in which it was probably written. With a limit for
/// all of them together ([`LAST_WORD_WAIT`]): a terminal that does not
/// read does not keep the process. `true`: all of it was written, or
/// could not be (the terminal is gone).
async fn last_words_written(
    to: Vec<(mpsc::UnboundedSender<Vec<u8>>, tokio::task::JoinHandle<()>)>,
) -> bool {
    let writers: Vec<_> = to
        .into_iter()
        .map(|(out, written)| {
            drop(out);
            written
        })
        .collect();
    let all = async {
        for writer in writers {
            let _ = writer.await;
        }
    };
    tokio::time::timeout(LAST_WORD_WAIT, all).await.is_ok()
}

/// `psicl broker serve`: the broker process of `driver`'s user. `dir` is
/// the user's directory on this home; `settings` what this process was
/// started with; `network` the node's root host, for the frame.
pub async fn serve(
    driver: Driver,
    dir: PathBuf,
    settings: Vec<Setting>,
    network: String,
) -> Result<()> {
    if driver.user.is_empty() {
        bail!("a broker process is a user's: nobody is signed in on this home");
    }
    // A terminal's views are this process's to run, never the broker's.
    let mut driver = driver;
    driver.run_views_outside();
    std::fs::create_dir_all(&dir)?;
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700))?;
    // The user's lock: one broker process, whoever else was started too.
    let mut lock = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(lock_path(&dir))?;
    if lock.try_lock().is_err() {
        return Ok(());
    }
    {
        use std::io::Write;
        let _ = lock.set_len(0);
        let _ = writeln!(lock, "{}", std::process::id());
    }
    let path = socket_path(&dir);
    // The socket's directory: made, or found and then it must be a
    // directory of this user's own (a link there, or somebody else's
    // directory, is refused: nothing is made owner-only THROUGH a link).
    if std::fs::symlink_metadata(socket_dir(&path)).is_err() {
        std::fs::create_dir_all(socket_dir(&path))?;
    }
    if std::fs::symlink_metadata(socket_dir(&path)).map_or(true, |m| {
        m.file_type().is_symlink() || !m.is_dir() || m.uid() != my_uid()
    }) {
        bail!("{} is not a directory of this user's own (a link, or somebody else's): no broker process listens there", socket_dir(&path).display());
    }
    std::fs::set_permissions(socket_dir(&path), std::fs::Permissions::from_mode(0o700))?;
    if !socket_dir_is_ours(socket_dir(&path), my_uid()) {
        bail!(
            "{} could not be made this user's alone",
            socket_dir(&path).display()
        );
    }
    let _ = std::fs::remove_file(&path);
    let listener = tokio::net::UnixListener::bind(&path)
        .with_context(|| format!("binding {}", path.display()))?;
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600))?;
    let grace = Duration::from_millis(
        std::env::var("PSICL_BROKER_GRACE_MS")
            .ok()
            .and_then(|ms| ms.parse().ok())
            .unwrap_or(3_000),
    );
    crate::dev_log(&format!(
        "the broker process of {} runs (pid {})",
        driver.user,
        std::process::id()
    ));
    // For whoever started this and listens: the socket is bound. (One
    // line; nothing else is ever written there.)
    {
        use std::io::Write;
        let mut out = std::io::stdout();
        let _ = writeln!(out, "ready");
        let _ = out.flush();
    }
    // Whoever listened has heard and may be gone before this process is:
    // what would be written there from now on goes where the error stream
    // goes (the process's log, when a terminal started it), not into a
    // pipe nobody reads.
    unsafe {
        libc_dup2(2, 1);
    }
    serve_on(driver, listener, settings, network, grace).await;
    let _ = std::fs::remove_file(&path);
    crate::dev_log("the broker process ended");
    drop(lock);
    Ok(())
}

/// THE LOOP OF A BROKER PROCESS, on its socket once that is bound: until
/// its last terminal has gone and the grace is over, or it is told to
/// stop. (Apart from [`serve`], so that a test runs it on a socket of its
/// own, in the test's process.)
async fn serve_on(
    mut driver: Driver,
    listener: tokio::net::UnixListener,
    settings: Vec<Setting>,
    network: String,
    grace: Duration,
) {
    let me = my_uid();
    let (inbox, mut records) = mpsc::unbounded_channel::<(u64, In)>();
    // The terminals that are attached, by their connection's number (which
    // is also their number in the driver: `Driver::attach`).
    let mut seats: std::collections::BTreeMap<u64, Seat> = std::collections::BTreeMap::new();
    let mut alone_since = Instant::now();
    let mut connections = 0u64;
    // A terminal of this process ended the home's session (it signed in
    // as another, or out, or followed such a change): the process was
    // that session's, and ends with its last terminal, with no grace.
    let mut session_over = false;
    // THERE IS A REASON TO LOOK AT THE HOME'S SESSION FILE, and it was
    // not read since: its writer said that it was written
    // (`kind::SESSION`), or the person at a terminal did something. It is
    // read at the next turn with a terminal attached ([`session_said`]):
    // with none, nobody is to be told what it says.
    let mut session_written = false;
    // A TERMINAL'S SESSION ENDED IN THE PASS BEFORE, and the terminal was
    // taken out where the frames are made, after every terminal's turn:
    // what its leaving brought for the terminals that stay (its views
    // ended, its questions were refused, what was queued for it ended
    // for every terminal, and one burst was carried) lies for them, and
    // that burst left nothing for the driver's next step to carry. The
    // next step has no time to wait, and every terminal that stays has
    // its turn. ONE SUCH STEP: the mark is cleared where those turns
    // begin.
    let mut ended = false;

    enum Event {
        Tick,
        Accepted(UnixStream),
        From(u64, In),
    }
    'serve: loop {
        // HOW LONG THE DRIVER'S STEP MAY LAST when nothing comes. With a
        // terminal attached: as long as nothing comes (the step ends by
        // itself at the times somebody set); and NO TIME on either of
        // two words of a terminal's. A PRESENTATION IS QUEUED FOR ONE
        // OF THEM, whoever queued it (`tui::App::presentation_queued`):
        // its turn below takes that one, every other terminal has its
        // turn with it, and a record that is already there (a key) is
        // taken between two such turns as between any two. That holds
        // one queued by a burst no terminal's turn carried: the step's
        // own, where the step was given up for a connection or a record
        // and the pass after it had no terminal's turn in it. A BURST
        // ONE OF THEM CARRIED SINCE ITS LAST TURN BEGAN CARRIED
        // SOMETHING (`tui::App::carried`): what it brought can lie for
        // a terminal whose turn was before that one's, and after the
        // step every terminal has its turn. ONE SUCH STEP: each turn
        // says both anew, and after turns that carried nothing and left
        // nothing queued the step waits again. AND NO TIME after a pass
        // in which a terminal's session ended (`ended`). With none:
        // until the grace is over, which ends this process. The loop
        // has NO CLOCK OF ITS OWN: while nothing happens it does not
        // turn.
        let due = seats
            .values()
            .any(|seat| seat.app.presentation_queued(&driver) || seat.app.carried());
        let due = due || ended;
        let limit = match seats.is_empty() {
            false if due => Duration::ZERO,
            false => crate::driver::NO_LIMIT,
            true => {
                let left = grace.saturating_sub(alone_since.elapsed());
                if left.is_zero() || session_over {
                    break 'serve;
                }
                left
            }
        };
        // The driver is stepped ONCE, whoever is attached; then each
        // terminal acts on what came up for it (below).
        let event = tokio::select! {
            _ = driver.step(limit) => Event::Tick,
            accepted = listener.accept() => match accepted { Ok((stream, _)) => Event::Accepted(stream), Err(_) => Event::Tick },
            Some((connection, record)) = records.recv() => Event::From(connection, record),
        };
        match event {
            Event::Tick => {}
            Event::Accepted(stream) => 'accepted: {
                // Who is at the other end, before anything is read from it.
                let peer = stream.peer_cred().ok().map(|peer| peer.uid());
                if !peer_allowed(peer, me) {
                    match peer {
                        Some(uid) => crate::dev_log(&format!("the broker process: a connection of another user (uid {uid}) was refused")),
                        None => crate::dev_log("the broker process: a connection whose peer could not be told was not taken"),
                    }
                    continue 'serve;
                }
                let (mut read, mut write) = stream.into_split();
                let first =
                    tokio::time::timeout(Duration::from_secs(5), read_record(&mut read)).await;
                let Ok(Ok(first)) = first else {
                    continue 'serve;
                };
                let refuse = |outcome: &str, why: String| {
                    packed(
                        kind::ENDED,
                        &Ended {
                            outcome: outcome.to_string(),
                            why,
                            ..Ended::default()
                        },
                    )
                };
                if first.kind == kind::STATUS {
                    let _ = write.write_all(&bare(kind::STATUS)).await;
                    continue 'serve;
                }
                // THE HOME'S SESSION FILE WAS WRITTEN, says its writer. The
                // record is taken for that word alone: nothing of it is
                // read (`first.body`), nothing is answered, and the
                // connection is over. The file is read below, in this turn.
                if first.kind == kind::SESSION {
                    session_written = true;
                    break 'accepted;
                }
                if first.kind == kind::STOP {
                    for seat in seats.values() {
                        let _ = seat.out.send(refuse(
                            ended::FAILED,
                            "the broker process was stopped (`psicl broker stop`)".to_string(),
                        ));
                    }
                    // (What they were told is written before this
                    // process ends, and whoever stopped it is told last.)
                    let told = std::mem::take(&mut seats)
                        .into_values()
                        .map(|seat| (seat.out, seat.written))
                        .collect();
                    last_words_written(told).await;
                    let _ = write.write_all(&bare(kind::ENDED)).await;
                    break 'serve;
                }
                let hello = match (first.kind.as_str(), psio::from_pssz::<Hello>(&first.body)) {
                    (kind::HELLO, Ok(hello)) => hello,
                    _ => {
                        let _ = write
                            .write_all(&refuse(
                                ended::REFUSED,
                                "the first record of a terminal is its hello".to_string(),
                            ))
                            .await;
                        continue 'serve;
                    }
                };
                if hello.version != VERSION {
                    let why = format!("the broker process speaks version {VERSION} of the terminal protocol, this psicl version {}: end it (`psicl broker stop`) or use --private", hello.version);
                    let _ = write.write_all(&refuse(ended::REFUSED, why)).await;
                    continue 'serve;
                }
                if let Some(name) = differing(&settings, &hello.settings) {
                    if !seats.is_empty() {
                        let why = format!("the broker process of this user runs with another `{name}`, and a terminal is attached to it: leave that terminal, or use --private");
                        let _ = write.write_all(&refuse(ended::REFUSED, why)).await;
                        continue 'serve;
                    }
                    // Nobody is attached: this process ends, and the
                    // newcomer starts one with its own settings.
                    crate::dev_log(&format!(
                        "the broker process ends: a terminal came with another `{name}`"
                    ));
                    let _ = write.write_all(&refuse(ended::RESTART, name)).await;
                    break 'serve;
                }
                connections += 1;
                let number = connections;
                let (mut app, ended) = terminal_of(&mut driver, number, &hello, &network);
                match app.first(&mut driver, hello.app.as_deref()) {
                    Ok(()) => {
                        app.list_ended(ended);
                        crate::dev_log(&format!(
                            "the broker process: terminal {number} attached ({} now)",
                            seats.len() + 1
                        ));
                        let (out, written) = serve_connection(number, read, write, inbox.clone());
                        seats.insert(
                            number,
                            Seat {
                                app,
                                out,
                                written,
                                shown: None,
                                input: 0,
                                answered: None,
                            },
                        );
                    }
                    Err(error) => {
                        // The app this terminal asked for does not open:
                        // the terminal is told why, in words, and has gone.
                        // The process, its plugins and its other terminals
                        // stay (alone, the grace counts from here).
                        crate::dev_log(&format!(
                            "the broker process: a terminal's first app did not open: {error:#}"
                        ));
                        let _ = write
                            .write_all(&refuse(ended::FAILED, format!("{error:#}")))
                            .await;
                        app.leave(&mut driver);
                        if seats.is_empty() {
                            alone_since = Instant::now();
                        }
                    }
                }
            }
            Event::From(connection, record) => {
                // THE PERSON AT A TERMINAL DID SOMETHING (a key, a press of
                // the pointer): the home's session file is read before
                // that goes anywhere, as in a psicl with a broker of its
                // own. A writer's word comes at once where it comes; one
                // that did not come (its writer was gone before this
                // process took the connection, or wrote while this process
                // started) is made up for here. Never on a clock.
                if matches!(&record, In::Record(record) if record.kind == kind::KEY || record.kind == kind::MOUSE)
                {
                    session_written = true;
                    session_said(&mut driver, &mut seats, &mut session_written);
                }
                // Who sent a record is the connection it came on.
                let Some(current) = seats.get_mut(&connection) else {
                    continue;
                };
                let mut gone = false;
                match record {
                    In::Gone => gone = true,
                    In::Record(record) => {
                        match record.kind.as_str() {
                            kind::KEY => {
                                if let Ok(key) = psio::from_pssz::<Key>(&record.body) {
                                    current.app.key(&mut driver, key);
                                }
                            }
                            kind::MOUSE => {
                                if let Ok(mouse) = psio::from_pssz::<MouseIn>(&record.body) {
                                    current
                                        .app
                                        .mouse(&mut driver, &mouse.kind, mouse.x, mouse.y);
                                }
                            }
                            kind::RESIZE => {
                                if let Ok(size) = psio::from_pssz::<Size>(&record.body) {
                                    current.app.resize(&mut driver, (size.cols, size.rows));
                                }
                            }
                            // What the terminal keeps for the key this
                            // process asked for: tried on that key at
                            // once, and dropped (it is held nowhere).
                            kind::LEND => {
                                if let Ok(loan) = psio::from_pssz::<Loan>(&record.body) {
                                    current.app.lent(&driver, &loan.name, &loan.passphrases);
                                }
                            }
                            kind::BYE => gone = true,
                            // A kind this process does not know: nothing.
                            _ => {}
                        }
                        current.input += 1;
                    }
                }
                if gone {
                    let seat = seats.remove(&connection).unwrap();
                    seat.app.leave(&mut driver);
                    crate::dev_log(&format!(
                        "the broker process: terminal {connection} left ({} now)",
                        seats.len()
                    ));
                    if seats.is_empty() {
                        alone_since = Instant::now();
                    }
                }
            }
        }
        // (The home's session, where its writer said that it was written;
        // and what a transaction found when it reached the key.)
        session_said(&mut driver, &mut seats, &mut session_written);
        // Each terminal acts on what came up for it: one's key may have
        // changed what another shows (a plugin's event goes to every
        // terminal's view of the app). (And what the end of a terminal's
        // session brought in the pass before: these are the turns for it.)
        ended = false;
        for number in seats.keys().copied().collect::<Vec<_>>() {
            if let Some(seat) = seats.get_mut(&number) {
                seat.app.after(&mut driver).await;
            }
        }
        // What each terminal is shown, or how its time here ended.
        for number in seats.keys().copied().collect::<Vec<_>>() {
            let Some(current) = seats.get_mut(&number) else {
                continue;
            };
            // Its person chose another account of the vault, and its key
            // is locked: THIS terminal is asked for what it keeps for that
            // key (its answer goes to its own sign-in screen: `lend`).
            if let Some(name) = current.app.wants_key(&mut driver) {
                let _ = current.out.send(packed(kind::WANT, &name));
            }
            // A locked vault took a key in under the new passphrase THIS
            // terminal lent, and the key stays there: the terminal is told
            // now, in the turn of the take-in, and keeps that passphrase
            // for the key. (No session ends for such a key, so the word
            // at a session's end, `Ended.kept`, would never come.)
            if let Some(name) = current.app.keeps_key() {
                let _ = current.out.send(packed(kind::KEEP, &name));
            }
            if current.app.over(&driver) {
                let mut seat = seats.remove(&number).unwrap();
                let terminal = driver.terminal(number);
                let outcome = match (terminal.followed.take(), terminal.switch.take()) {
                    (Some(why), _) => Ended {
                        outcome: ended::FOLLOW.to_string(),
                        why,
                        ..Ended::default()
                    },
                    (None, Some(account)) => {
                        // What THIS terminal's sign-in screen came to.
                        let signed = seat.app.signed.take().unwrap_or_default();
                        Ended {
                            outcome: ended::SWITCH.to_string(),
                            account,
                            then: signed.then,
                            kept: signed.lent_used.then_some(true),
                            ..Ended::default()
                        }
                    }
                    (None, None) => Ended {
                        outcome: ended::QUIT.to_string(),
                        ..Ended::default()
                    },
                };
                let _ = seat.out.send(packed(
                    kind::FRAME,
                    &frame_of(&seat.app.grid(&driver), seat.input),
                ));
                let _ = seat.out.send(packed(kind::ENDED, &outcome));
                if outcome.outcome != ended::QUIT {
                    // The home's session is another now, or is about to
                    // be: this process was its. The terminals that are
                    // still attached are told by the home (the notice
                    // above, when that terminal's own process has written
                    // the home's session and said so: `kind::SESSION`) and
                    // leave when their person says; the process ends with
                    // the last of them.
                    session_over = true;
                }
                seat.app.leave(&mut driver);
                ended = true;
                // THIS PROCESS ENDS NOW, at the next turn and with no
                // grace: its session is over and no terminal is attached
                // any more. What this terminal was told is written first.
                if session_over && seats.is_empty() {
                    last_words_written(vec![(seat.out, seat.written)]).await;
                }
                crate::dev_log(&format!(
                    "the broker process: terminal {number} ended ({}; {} now)",
                    outcome.outcome,
                    seats.len()
                ));
                if seats.is_empty() {
                    alone_since = Instant::now();
                }
                continue;
            }
            let grid = current.app.grid(&driver);
            if current.shown.as_ref() != Some(&grid) || current.answered != Some(current.input) {
                let _ = current
                    .out
                    .send(packed(kind::FRAME, &frame_of(&grid, current.input)));
                current.shown = Some(grid);
                current.answered = Some(current.input);
            }
        }
    }
}

/// ANOTHER PROCESS CHANGED THE HOME'S SESSION: every terminal of this
/// process says so on its whole screen (the driver says it once), and
/// each goes on when its person does. THE FILE IS READ HERE WHEN THERE IS
/// A REASON TO (`written`: its writer said that it was written, or the
/// person at a terminal did something), and on no clock. What a
/// transaction found when it reached the key is said here too. With no
/// terminal attached nothing is read: the reason stays for the next that
/// attaches.
fn session_said(
    driver: &mut Driver,
    seats: &mut std::collections::BTreeMap<u64, Seat>,
    written: &mut bool,
) {
    if seats.is_empty() {
        return;
    }
    if std::mem::take(written) {
        driver.look_at_session();
    }
    if let Some((what, how)) = driver.session_moved() {
        for seat in seats.values_mut() {
            seat.app.moved(what.clone(), how.clone());
        }
    }
}

/// How long a writer of the home's session file waits, at most, until the
/// home's broker processes are told ([`session_written`]).
const SESSION_TOLD_WAIT: Duration = Duration::from_secs(1);

/// THE HOME'S SESSION FILE WAS WRITTEN, by this process, just now: every
/// broker process of the home is told so over its socket, with a first
/// record that carries nothing (`kind::SESSION`). Each reads the file
/// itself and tells its terminals what changed, at once: no process reads
/// the file on a clock to find out.
///
/// NO BROKER PROCESS RUNS: nobody is to be told, and nothing more is done.
/// (A terminal whose session runs in its own process has no socket: it
/// reads the file at its person's next key, and before it signs.)
///
/// No answer comes. What is waited for is that each process ENDS THE
/// CONNECTION, which is its word that it took the record
/// ([`tell_session_written`]). The telling is on a thread of its own and
/// is waited for a bounded time ([`SESSION_TOLD_WAIT`]): a process that
/// takes no connection does not hold whoever signs out. Its terminals
/// then learn of the change when their person next presses a key, or a
/// transaction reaches the key: the process looks at the file then.
pub fn session_written(home: &crate::config::Home) {
    let sockets: Vec<PathBuf> = std::fs::read_dir(home.path("broker"))
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "sock"))
        .collect();
    if sockets.is_empty() {
        return;
    }
    let (done, told) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        for socket in &sockets {
            tell_session_written(socket);
        }
        let _ = done.send(());
    });
    let _ = told.recv_timeout(SESSION_TOLD_WAIT);
}

/// One broker process is told, on its socket. `true`: it took the record.
///
/// THE CONNECTION IS HELD UNTIL THE PROCESS ENDS IT. A broker process asks
/// who is at the other end before it reads anything from a connection,
/// and of a peer that is gone already that cannot be asked on every
/// system (macOS: no): the record of a writer that wrote and left would
/// be dropped unread.
fn tell_session_written(socket: &Path) -> bool {
    use std::io::{Read, Write};
    let Ok(mut stream) = std::os::unix::net::UnixStream::connect(socket) else {
        return false;
    };
    let _ = stream.set_read_timeout(Some(SESSION_TOLD_WAIT));
    stream.write_all(&bare(kind::SESSION)).is_ok() && matches!(stream.read(&mut [0u8; 1]), Ok(0))
}

/// A terminal attaches as the driver's terminal `number`: what its hello
/// says is ITS OWN, kept with its number and used for nothing of
/// another's. What its person gave beforehand (`--yes`, the passphrase,
/// `--at-least-block`) and what it lent of the passphrases psicl keeps are
/// that terminal's in the driver; its word on a browser (`headless`) is
/// its session's, and goes from there to its sign-in screen. Nothing of a
/// terminal is a variable of this process, which all its terminals share.
///
/// With the session, the sentence its home screen's list ended with, where
/// it ended before its last candidate ([`App::list_ended`]).
fn terminal_of(
    driver: &mut Driver,
    number: u64,
    hello: &Hello,
    network: &str,
) -> (App, Option<String>) {
    driver.attach(
        number,
        hello.yes.then_some(Unattended { approve: true }),
        hello.passphrase.clone(),
        hello.lent(),
        hello.at_least,
    );
    let (available, ended, trial) = match &hello.app {
        Some(_) => (Vec::new(), None, KeyTrial::Due),
        None => {
            let candidates = driver.apps.candidates();
            driver.with_a_view(candidates)
        }
    };
    driver.terminal(number).cwd = hello.cwd.as_ref().map(std::path::PathBuf::from);
    let mut app = App::new(
        driver,
        number,
        hello.app.is_some(),
        available,
        trial,
        network,
        (hello.cols, hello.rows),
    );
    app.headless = Some(hello.headless);
    (app, ended)
}

/// `psicl broker stop`. True if a process was there to be told.
pub async fn stop(dir: &Path) -> bool {
    let Ok(stream) = UnixStream::connect(socket_path(dir)).await else {
        return false;
    };
    let (mut read, mut write) = stream.into_split();
    if write.write_all(&bare(kind::STOP)).await.is_err() {
        return false;
    }
    let _ = tokio::time::timeout(Duration::from_secs(5), read_record(&mut read)).await;
    true
}

pub async fn is_running(dir: &Path) -> bool {
    let Ok(stream) = UnixStream::connect(socket_path(dir)).await else {
        return false;
    };
    let (mut read, mut write) = stream.into_split();
    if write.write_all(&bare(kind::STATUS)).await.is_err() {
        return false;
    }
    matches!(
        tokio::time::timeout(Duration::from_secs(5), read_record(&mut read)).await,
        Ok(Ok(_))
    )
}

// ---------------------------------------------------------------------
// A terminal's side

/// A terminal attached to the broker process: what it was last shown, and
/// the way to say what the user does.
pub struct Remote {
    out: mpsc::UnboundedSender<Vec<u8>>,
    records: mpsc::UnboundedReceiver<In>,
    grid: Grid,
    sent: u64,
    answered: u64,
    outcome: Option<Outcome>,
    /// The broker process ended under this terminal: since when its notice
    /// is shown.
    lost: Option<Instant>,
    /// The channel was the user's alone when the hello went over it:
    /// only then is a passphrase ever sent on it.
    private: bool,
    /// What this terminal keeps for a key, by the key's name: asked when
    /// the broker process wants one ([`Remote::lends`]). None: this
    /// terminal lends nothing (a passphrase was given beforehand).
    lender: Option<Lender>,
    /// Keeps, for the key named, the new passphrase this terminal lent in
    /// its hello: called when the broker process says that a key was put
    /// under it and stays ([`Remote::keeps`]). None: this terminal lent
    /// none.
    keeper: Option<Keeper>,
}

/// What a terminal keeps for a key, by the key's name.
pub type Lender = Box<dyn Fn(&str) -> Vec<String> + Send>;

/// Keeps the new passphrase a terminal lent, for the key of that name.
pub type Keeper = Box<dyn Fn(&str) -> Result<()> + Send>;

/// What came of trying to attach.
pub enum Attach {
    Attached(Remote),
    /// No broker process can take this terminal now (another holds the
    /// user's lock without one, or one terminal is attached already): it
    /// runs a broker of its own.
    Private,
}

/// Attaches to the user's broker process, starting one (`start`) where
/// none runs. `hello.passphrase` is sent only if the channel is the
/// user's alone.
pub async fn attach(
    dir: &Path,
    hello: Hello,
    start: &dyn Fn() -> Result<std::process::Child>,
) -> Result<Attach> {
    let path = socket_path(dir);
    for _ in 0..3 {
        let stream = match UnixStream::connect(&path).await {
            Ok(stream) => stream,
            Err(_) => {
                // None answers. If the user's lock is held all the same, a
                // broker process is in the moment between its lock and its
                // socket (starting or ending), or a psicl with a broker of
                // its own has it (`--private`). Which, the lock says: this
                // waits FOR THE LOCK, a bounded time (`LOCK_WAIT`), and a
                // lock that is not let go of is a private psicl's.
                if lock_is_held(dir) && !lock_let_go(dir).await {
                    match UnixStream::connect(&path).await {
                        Ok(stream) => stream,
                        Err(_) => return Ok(Attach::Private),
                    }
                } else {
                    // Started, and waited for by listening to it: the
                    // process writes one line when its socket is bound, or
                    // ends without one (another has the lock). Nothing is
                    // tried again on a timer; the wait is bounded (`START_WAIT`).
                    let mut child = start()?;
                    let said = child.stdout.take();
                    let (told, ready) = tokio::sync::oneshot::channel();
                    std::thread::spawn(move || {
                        use std::io::BufRead;
                        let mut line = String::new();
                        said.map(|out| std::io::BufReader::new(out).read_line(&mut line));
                        let _ = told.send(line);
                        // It is this process's child while both live: when
                        // it ends first, it is not left for dead.
                        let _ = child.wait();
                    });
                    if tokio::time::timeout(START_WAIT, ready).await.is_err() {
                        bail!("the broker process did not start within {} s (`--private` runs without one)", START_WAIT.as_secs());
                    }
                    match UnixStream::connect(&path).await {
                        Ok(stream) => stream,
                        // It ended without a socket: another took the lock
                        // at the same moment, or holds it for itself. Once more.
                        Err(_) => continue,
                    }
                }
            }
        };
        let mut hello = hello.clone();
        // Who listens there: this user, or nothing of this terminal's is said.
        let peer = stream.peer_cred().ok().map(|peer| peer.uid());
        if !peer_allowed(peer, my_uid()) {
            bail!("what listens on {} is not a process of this user's: not attached to (`--private` runs without one)", path.display());
        }
        let private = channel_is_private(socket_dir(&path), &path, my_uid());
        if hello.has_passphrases() && !private {
            crate::dev_log("the channel to the broker process is not the user's alone: the passphrase is not sent, and the key counts as locked here");
            hello = hello.without_passphrases();
        }
        let (mut read, mut write) = stream.into_split();
        write
            .write_all(&packed(kind::HELLO, &hello))
            .await
            .context("the broker process")?;
        let first = tokio::time::timeout(Duration::from_secs(60), read_record(&mut read))
            .await
            .map_err(|_| anyhow!("the broker process does not answer"))?;
        let Ok(first) = first else {
            // It ended as this terminal came (its grace was over): once
            // more, when it has let go of the lock.
            lock_let_go(dir).await;
            continue;
        };
        match first.kind.as_str() {
            kind::FRAME => {
                let frame = psio::from_pssz::<FrameOut>(&first.body)
                    .map_err(|e| anyhow!("the broker process's frame: {e}"))?;
                let grid = grid_of(&frame)
                    .ok_or_else(|| anyhow!("the broker process's frame is not a screen"))?;
                let (inbox, records) = mpsc::unbounded_channel();
                let (out, mut outbox) = mpsc::unbounded_channel::<Vec<u8>>();
                tokio::spawn(async move {
                    while let Some(bytes) = outbox.recv().await {
                        if write.write_all(&bytes).await.is_err() {
                            break;
                        }
                    }
                });
                tokio::spawn(async move {
                    loop {
                        match read_record(&mut read).await {
                            Ok(record) => {
                                if inbox.send(In::Record(record)).is_err() {
                                    break;
                                }
                            }
                            Err(_) => {
                                let _ = inbox.send(In::Gone);
                                break;
                            }
                        }
                    }
                });
                return Ok(Attach::Attached(Remote {
                    out,
                    records,
                    grid,
                    sent: 0,
                    answered: frame.input,
                    outcome: None,
                    lost: None,
                    private,
                    lender: None,
                    keeper: None,
                }));
            }
            kind::ENDED => {
                let ended = psio::from_pssz::<Ended>(&first.body).unwrap_or_default();
                match ended.outcome.as_str() {
                    ended::BUSY => return Ok(Attach::Private),
                    ended::RESTART => {
                        // It ends: its end of this connection closes, and
                        // its lock is let go of. Then one is started anew.
                        let _ = tokio::time::timeout(LOCK_WAIT, read_record(&mut read)).await;
                        lock_let_go(dir).await;
                        continue;
                    }
                    _ => bail!(
                        "{}",
                        if ended.why.is_empty() {
                            "the broker process did not take this terminal".to_string()
                        } else {
                            ended.why
                        }
                    ),
                }
            }
            other => bail!("the broker process answered a hello with `{other}`"),
        }
    }
    bail!("the broker process could not be attached to (it ended each time); `--private` runs without one")
}

/// How long a terminal waits for a broker process it started to say that
/// its socket is bound (it has asked the node which network this is and
/// made its engine by then), and how long for a lock to be let go of by a
/// process that is starting or ending.
const START_WAIT: Duration = Duration::from_secs(30);
const LOCK_WAIT: Duration = Duration::from_secs(2);

/// Waits for the user's lock to be let go of, at most `LOCK_WAIT`: taken
/// (the wait is the system's, not a timer's) and let go of at once. False:
/// its holder keeps it.
async fn lock_let_go(dir: &Path) -> bool {
    let Ok(file) = std::fs::OpenOptions::new().write(true).open(lock_path(dir)) else {
        return true;
    };
    // (On a thread of its own, which the wait does not outlive this
    // process for: a holder that keeps the lock keeps that thread waiting.)
    let (told, taken) = tokio::sync::oneshot::channel();
    std::thread::spawn(move || {
        let _ = told.send(file.lock().is_ok());
    });
    matches!(tokio::time::timeout(LOCK_WAIT, taken).await, Ok(Ok(true)))
}

/// Whether somebody holds the user's lock now.
fn lock_is_held(dir: &Path) -> bool {
    match std::fs::OpenOptions::new().write(true).open(lock_path(dir)) {
        Ok(file) => file.try_lock().is_err(),
        Err(_) => false,
    }
}

impl Remote {
    fn send(&mut self, bytes: Vec<u8>) {
        if self.out.send(bytes).is_ok() {
            self.sent += 1;
        }
    }

    /// This terminal lends what it keeps for a key when the broker
    /// process asks for it by name (`want`): `lender` reads the
    /// terminal's own store. One key at a time, only the key asked for,
    /// and only over a channel that is the user's alone.
    pub fn lends(&mut self, lender: Lender) {
        self.lender = Some(lender);
    }

    /// This terminal keeps the new passphrase it lent when the broker
    /// process says that a locked vault took a key in under it (`keep`):
    /// `keeper` writes the terminal's own store, for the key named. Only
    /// over a channel that is the user's alone (over any other, no
    /// passphrase was lent).
    pub fn keeps(&mut self, keeper: Keeper) {
        self.keeper = Some(keeper);
    }

    pub fn key(&mut self, key: Key) {
        if let Some(since) = self.lost {
            // The notice stands until Enter (and not a key already on its way).
            if key.code == "Enter" && since.elapsed() >= Duration::from_millis(700) {
                self.outcome = Some(Outcome::Lost(LOST.to_string()));
            }
            return;
        }
        self.send(packed(kind::KEY, &key));
    }

    pub fn mouse(&mut self, kind: &str, x: u16, y: u16) {
        if self.lost.is_none() {
            self.send(packed(
                kind::MOUSE,
                &MouseIn {
                    kind: kind.to_string(),
                    x,
                    y,
                },
            ));
        }
    }

    pub fn resize(&mut self, (cols, rows): (u16, u16)) {
        if self.lost.is_none() {
            self.send(packed(kind::RESIZE, &Size { cols, rows }));
        }
    }

    /// The user leaves: the broker process is told, and goes on without
    /// this terminal.
    pub fn bye(&mut self) {
        let _ = self.out.send(bare(kind::BYE));
    }

    pub fn grid(&self) -> Grid {
        match self.lost {
            Some(_) => crate::screen::host_notice(
                self.grid.cols,
                self.grid.rows,
                &[
                    format!("psicl: {LOST}."),
                    String::new(),
                    "Press Enter to start it again.".to_string(),
                    "What was open here (a question, a half-typed command) is gone; what your apps keep is on this device and on the network.".to_string(),
                ],
            ),
            None => self.grid.clone(),
        }
    }

    /// How this terminal's time at the broker process ended, once it has.
    pub fn outcome(&mut self) -> Option<Outcome> {
        self.outcome.take()
    }

    /// Whether the broker process ended under this terminal.
    pub fn is_lost(&self) -> bool {
        self.lost.is_some()
    }

    fn take(&mut self, record: In) {
        match record {
            In::Gone => {
                if self.outcome.is_none() && self.lost.is_none() {
                    self.lost = Some(Instant::now());
                }
            }
            In::Record(record) => {
                match record.kind.as_str() {
                    kind::FRAME => {
                        if let Some((frame, grid)) = psio::from_pssz::<FrameOut>(&record.body)
                            .ok()
                            .and_then(|frame| grid_of(&frame).map(|grid| (frame, grid)))
                        {
                            self.grid = grid;
                            self.answered = self.answered.max(frame.input);
                        }
                    }
                    kind::NOTICE => {
                        if let Ok(text) = psio::from_pssz::<String>(&record.body) {
                            eprintln!("psicl: {text}");
                        }
                    }
                    // The broker process asks for what this terminal keeps for
                    // ONE key (the user chose that account on the sign-in
                    // screen there). Answered always, so that it does not
                    // wait: with what is kept for that key where this terminal
                    // lends and the channel is the user's alone; else with
                    // nothing, and the user is asked for the passphrase.
                    kind::WANT => {
                        if let Ok(name) = psio::from_pssz::<String>(&record.body) {
                            let passphrases = match (&self.lender, self.private) {
                                (Some(lender), true) => lender(&name),
                                _ => Vec::new(),
                            };
                            crate::dev_log(&format!("the broker process asked for what is kept for the key `{name}`: {}", if passphrases.is_empty() { "nothing is lent" } else { "lent" }));
                            self.send(packed(kind::LEND, &Loan { name, passphrases }));
                        }
                    }
                    // The broker process says that a locked vault took a key
                    // in under the new passphrase this terminal lent: it is
                    // kept for that key NOW, in place of what was kept for
                    // it (the key's file is under this one). Only where this
                    // terminal lent one and the channel is the user's alone.
                    // A store that could not be written is said when the
                    // session is over: never silent.
                    kind::KEEP => {
                        if let Ok(name) = psio::from_pssz::<String>(&record.body) {
                            if let (Some(keeper), true) = (&self.keeper, self.private) {
                                match keeper(&name) {
                                    Ok(()) => crate::dev_log(&format!("the broker process put the key `{name}` under the passphrase this terminal lent: it is kept now")),
                                    Err(error) => crate::signin::set_unkept(&name, format!("{error:#}")),
                                }
                            }
                        }
                    }
                    kind::ENDED => {
                        let ended = psio::from_pssz::<Ended>(&record.body).unwrap_or_default();
                        self.outcome = Some(match ended.outcome.as_str() {
                            ended::QUIT => Outcome::Quit,
                            ended::SWITCH => {
                                if let Some(then) = ended.then {
                                    crate::signin::set_then(then);
                                }
                                if ended.kept == Some(true) {
                                    crate::signin::set_lent_used();
                                }
                                Outcome::Switch(ended.account)
                            }
                            ended::FOLLOW => Outcome::Follow(ended.why),
                            _ => Outcome::Lost(if ended.why.is_empty() {
                                LOST.to_string()
                            } else {
                                ended.why
                            }),
                        });
                    }
                    // A kind this psicl does not know: nothing.
                    _ => {}
                }
            }
        }
    }

    /// Waits for the next record of the broker process, at most `limit`.
    /// `false`: the time passed.
    pub async fn step(&mut self, limit: Duration) -> bool {
        match tokio::time::timeout(limit, self.records.recv()).await {
            Ok(Some(record)) => {
                self.take(record);
                while let Ok(record) = self.records.try_recv() {
                    self.take(record);
                }
                true
            }
            Ok(None) => {
                // (The reader ended and said so already.)
                tokio::time::sleep(limit).await;
                false
            }
            Err(_) => false,
        }
    }

    /// Waits until the broker process has answered everything this
    /// terminal sent (a frame composed after its last record), at most
    /// `limit`.
    pub async fn answered(&mut self, limit: Duration) {
        let end = Instant::now() + limit;
        while self.answered < self.sent && self.outcome.is_none() && self.lost.is_none() {
            let now = Instant::now();
            if now >= end {
                break;
            }
            self.step(end - now).await;
        }
    }
}

/// What a terminal says when its broker process is gone.
const LOST: &str = "the broker process of this session ended";

#[cfg(test)]
mod tests {
    use super::*;

    fn setting(name: &str, value: &str) -> Setting {
        Setting {
            name: name.to_string(),
            value: value.to_string(),
        }
    }

    #[test]
    fn a_connection_is_taken_only_from_the_user_the_process_runs_as() {
        assert!(peer_allowed(Some(501), 501));
        assert!(!peer_allowed(Some(502), 501), "another user");
        assert!(
            !peer_allowed(Some(0), 501),
            "not root either: the sender is the user or nobody"
        );
        assert!(
            !peer_allowed(None, 501),
            "a peer that cannot be told is not taken"
        );
    }

    #[test]
    fn a_passphrase_is_sent_only_where_the_directory_and_the_socket_are_the_users_alone() {
        let home = std::env::temp_dir().join(format!(
            "cb{}t{}",
            std::process::id(),
            crate::driver::now_ms() % 100_000
        ));
        let socket = socket_path(&home.join("00aa").join("alice"));
        let dir = socket_dir(&socket).to_path_buf();
        assert_eq!(dir, home.join("broker"));
        assert!(
            socket.file_name().is_some_and(|name| name.len() == 21)
                && socket_path(&home.join("00aa").join("bob")) != socket
        );
        std::fs::create_dir_all(&dir).unwrap();
        let _listener = std::os::unix::net::UnixListener::bind(&socket).unwrap();
        let mode = |path: &Path, mode: u32| {
            std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap()
        };
        let me = my_uid();
        mode(&dir, 0o700);
        mode(&socket, 0o600);
        assert!(channel_is_private(&dir, &socket, me));
        // A directory somebody else can enter, or a socket somebody else
        // can open: the key counts as locked for the terminal.
        mode(&dir, 0o750);
        assert!(
            !channel_is_private(&dir, &socket, me),
            "the group can enter the directory"
        );
        mode(&dir, 0o701);
        assert!(
            !channel_is_private(&dir, &socket, me),
            "anybody can pass through the directory"
        );
        mode(&dir, 0o700);
        mode(&socket, 0o660);
        assert!(
            !channel_is_private(&dir, &socket, me),
            "the group can open the socket"
        );
        mode(&socket, 0o600);
        // Somebody else's: not this user's channel.
        assert!(!channel_is_private(&dir, &socket, me + 1));
        // A link where the directory should be is not private, though what
        // it leads to is the user's own, 0700, with the socket in it.
        let link = home.join("link");
        std::os::unix::fs::symlink(&dir, &link).unwrap();
        assert!(
            channel_is_private(&dir, &socket, me)
                && link.join(socket.file_name().unwrap()).exists()
        );
        assert!(
            !channel_is_private(&link, &link.join(socket.file_name().unwrap()), me),
            "a symlinked directory"
        );
        assert!(!socket_dir_is_ours(&link, me) && socket_dir_is_ours(&dir, me));
        // Nor a link where the socket should be.
        let alias = dir.join("alias.sock");
        std::os::unix::fs::symlink(&socket, &alias).unwrap();
        assert!(!channel_is_private(&dir, &alias, me), "a symlinked socket");
        let _ = std::fs::remove_file(&alias);
        let _ = std::fs::remove_file(&link);
        // No socket: nothing to send over.
        assert!(!channel_is_private(&dir, &dir.join("none.sock"), me));
        drop(_listener);
        let _ = std::fs::remove_file(&socket);
        let _ = std::fs::remove_dir(&dir);
        let _ = std::fs::remove_dir(&home);
    }

    /// What a terminal writes on the socket, read at the other end as bytes.
    fn hello_on_the_socket(dir: &Path, hello: Hello) -> Vec<u8> {
        use std::io::{Read, Write};
        std::fs::create_dir_all(dir).unwrap();
        let listener = std::os::unix::net::UnixListener::bind(socket_path(dir)).unwrap();
        std::fs::set_permissions(socket_path(dir), std::fs::Permissions::from_mode(0o600)).unwrap();
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut len = [0u8; 4];
            stream.read_exact(&mut len).unwrap();
            let mut bytes = vec![0u8; u32::from_le_bytes(len) as usize];
            stream.read_exact(&mut bytes).unwrap();
            // Not taken, in words: the terminal's side ends there.
            let refusal = packed(
                kind::ENDED,
                &Ended {
                    outcome: ended::REFUSED.to_string(),
                    why: "a test".to_string(),
                    ..Ended::default()
                },
            );
            stream.write_all(&refusal).unwrap();
            bytes
        });
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let start = || -> Result<std::process::Child> { bail!("a process is there already") };
        let refused = runtime.block_on(attach(dir, hello, &start));
        assert!(refused.is_err_and(|error| format!("{error:#}") == "a test"));
        let bytes = server.join().unwrap();
        let _ = std::fs::remove_file(socket_path(dir));
        bytes
    }

    fn has(bytes: &[u8], text: &str) -> bool {
        bytes
            .windows(text.len())
            .any(|window| window == text.as_bytes())
    }

    /// What a terminal says of ITSELF to its user's broker process (its
    /// hello) holds NOTHING OF THE SESSION'S TOKEN: its settings, made as a
    /// terminal makes them (`crate::settings`), say which sign-in the
    /// session is (the account, the key, the network, the number of the
    /// person's sign-in), not the token and no digest of it (a digest
    /// would change at every quiet renewal, and the terminal that came
    /// next would not be taken). THE FAULT: the token, or a digest of it,
    /// among the settings.
    #[test]
    fn on_the_socket_nothing_of_the_token_is_sent_and_the_passphrase_goes_only_over_the_users_own_channel(
    ) {
        use clap::Parser;
        let home = std::env::temp_dir().join(format!(
            "cb{}h{}",
            std::process::id(),
            crate::driver::now_ms() % 100_000
        ));
        let dir = home.join("00aa").join("alice");
        let sockets = home.join("broker");
        std::fs::create_dir_all(&sockets).unwrap();
        let mode = |mode: u32| {
            std::fs::set_permissions(&sockets, std::fs::Permissions::from_mode(mode)).unwrap()
        };
        let token = "eyJ0b2tlbiI6InRoZS1zZXNzaW9uLXRva2VuIn0.c2VjcmV0";
        // (What the settings named the token by before: the first eight bytes of its SHA-256, in hex.)
        let digest: String = {
            use sha2::{Digest, Sha256};
            Sha256::digest(token.as_bytes())
                .iter()
                .take(8)
                .map(|b| format!("{b:02x}"))
                .collect()
        };
        // alice's session on this home, by her sign-in 4, with that token: its settings as a terminal makes them.
        let options = crate::Cli::try_parse_from(["psicl", "whoami"])
            .unwrap_or_else(|e| panic!("{e}"))
            .node;
        let api = "https://localhost:1".to_string();
        let context = crate::Context_ {
            home: crate::config::Home(home.clone()),
            session: crate::config::Session {
                api: Some(api.clone()),
                chain: Some("00aa".to_string()),
                user: Some("alice".to_string()),
                token: Some(token.to_string()),
                key: Some("alice".to_string()),
                sign_in: Some(4),
                ..Default::default()
            },
            args: crate::apps::NodeArgs {
                api,
                proxy: None,
                ca: None,
                local: false,
                token: crate::node::Held::of(Some(token.to_string())),
            },
            dev: std::collections::HashMap::new(),
            at_least: 0,
            floor_file: None,
        };
        let hello = Hello {
            version: VERSION,
            cols: 80,
            rows: 24,
            settings: crate::settings(&options, &context),
            passphrase: Some("correct horse battery".to_string()),
            // What the terminal keeps of passphrases psicl made: lent the same way.
            stored: Some(Loan {
                name: "alice".to_string(),
                passphrases: vec!["kept-for-alices-key".to_string()],
            }),
            fresh: Some("made-for-a-key-to-come".to_string()),
            fresh_in_file: Some(true),
            ..Hello::default()
        };
        // What the broker process makes of it: its terminal's, for the connection.
        let lent = hello.lent();
        assert_eq!(lent.of("alice"), vec!["kept-for-alices-key".to_string()]);
        assert_eq!(
            lent.fresh().unwrap(),
            Some(("made-for-a-key-to-come".to_string(), true))
        );
        assert!(matches!(
            Hello::default().lent(),
            crate::keep::Kept::Nothing
        ));
        // The user's own channel (0700, 0600): the passphrase is in the
        // hello, and which sign-in the session is; of the token nothing,
        // not a digest of it either.
        mode(0o700);
        let bytes = hello_on_the_socket(&dir, hello.clone());
        assert_eq!(
            (
                has(&bytes, "alice") && has(&bytes, "sign-in 4"),
                has(&bytes, token) || has(&bytes, &token[..12]),
                has(&bytes, &digest)
            ),
            (true, false, false),
            "which sign-in it is; the token; a digest of the token"
        );
        assert!(
            has(&bytes, "correct horse battery")
                && has(&bytes, "kept-for-alices-key")
                && has(&bytes, "made-for-a-key-to-come")
        );
        // A directory the group can enter: the same hello WITHOUT the
        // passphrase (the key counts as locked for this terminal).
        mode(0o750);
        let bytes = hello_on_the_socket(&dir, hello.clone());
        assert!(
            has(&bytes, "alice") && !has(&bytes, "correct horse battery"),
            "no passphrase over a channel others can reach"
        );
        assert!(
            !has(&bytes, "kept-for-alices-key") && !has(&bytes, "made-for-a-key-to-come"),
            "nor one that psicl made and keeps"
        );
        assert!(!has(&bytes, token));
        mode(0o700);
        for made in [&dir, &home.join("00aa"), &sockets, &home] {
            let _ = std::fs::remove_dir(made);
        }
    }

    /// A home of the test's own whose terminal keeps a passphrase for
    /// each of three keys (in files: never a Keychain), and its channel.
    struct Three {
        home: PathBuf,
        dir: PathBuf,
        sockets: PathBuf,
        keep: std::sync::Arc<crate::keep::Keep>,
    }

    const KEPT: [(&str, &str); 3] = [
        ("alice", "kept-for-alices-key"),
        ("bob", "kept-for-bobs-key"),
        ("carol", "kept-for-carols-key"),
    ];

    impl Three {
        fn new(tag: &str) -> Three {
            let home = std::env::temp_dir().join(format!(
                "cb{}{tag}{}",
                std::process::id(),
                crate::driver::now_ms() % 100_000
            ));
            let sockets = home.join("broker");
            std::fs::create_dir_all(&sockets).unwrap();
            let keep = crate::keep::Keep::with(None, home.join("passphrases"));
            for (name, secret) in KEPT {
                keep.keep(name, secret).unwrap();
            }
            let three = Three {
                dir: home.join("00aa").join("alice"),
                sockets,
                keep: std::sync::Arc::new(keep),
                home,
            };
            three.mode(0o700);
            three
        }

        fn mode(&self, mode: u32) {
            std::fs::set_permissions(&self.sockets, std::fs::Permissions::from_mode(mode)).unwrap();
        }

        /// The hello of a terminal whose session signs with `key`.
        fn hello(&self, key: Option<&str>) -> Hello {
            Hello {
                version: VERSION,
                cols: 80,
                rows: 24,
                ..Hello::default()
            }
            .lending(key, crate::keep::lend(&self.keep, key))
        }

        fn lender(&self) -> Lender {
            let keep = self.keep.clone();
            Box::new(move |name| keep.kept(name))
        }

        /// The terminal's keeper of the new passphrase `lent` in its
        /// hello: its own store, written for the key named.
        fn keeper(&self, lent: &str) -> Keeper {
            let (keep, lent) = (self.keep.clone(), lent.to_string());
            Box::new(move |name| keep.keep(name, &lent).map(|_| ()))
        }
    }

    impl Drop for Three {
        fn drop(&mut self) {
            self.mode(0o700);
            // (File by file: the test's own, and nothing by a tree.)
            for (name, _) in KEPT {
                let _ = std::fs::remove_file(self.home.join("passphrases").join(name));
            }
            for made in [
                self.home.join("passphrases"),
                self.dir.clone(),
                self.home.join("00aa"),
                self.sockets.clone(),
                self.home.clone(),
            ] {
                let _ = std::fs::remove_dir(made);
            }
        }
    }

    #[test]
    fn the_hello_lends_the_passphrase_of_the_sessions_key_and_of_no_other_key_of_the_vault() {
        let three = Three::new("o");
        // The session signs with alice's key: hers is on the socket, and
        // the new one; bob's and carol's, which the terminal keeps too, are not.
        let hello = three.hello(Some("alice"));
        let fresh = hello.fresh.clone().unwrap();
        let bytes = hello_on_the_socket(&three.dir, hello);
        assert!(has(&bytes, "kept-for-alices-key") && has(&bytes, &fresh));
        assert!(
            !has(&bytes, "kept-for-bobs-key") && !has(&bytes, "kept-for-carols-key"),
            "no other key's passphrase is lent"
        );
        assert!(
            !has(&bytes, "bob") && !has(&bytes, "carol"),
            "nor is another key named"
        );
        // Bob's session: bob's.
        let bytes = hello_on_the_socket(&three.dir, three.hello(Some("bob")));
        assert!(
            has(&bytes, "kept-for-bobs-key")
                && !has(&bytes, "kept-for-alices-key")
                && !has(&bytes, "kept-for-carols-key")
        );
        // A session with no key: none of the three.
        let bytes = hello_on_the_socket(&three.dir, three.hello(None));
        assert!(KEPT.iter().all(|(_, secret)| !has(&bytes, secret)));
        // What the broker process makes of alice's hello: her key's, and it asks its terminal for another's.
        let lent = three.hello(Some("alice")).lent();
        assert_eq!(lent.of("alice"), vec!["kept-for-alices-key".to_string()]);
        assert!(lent.of("bob").is_empty() && lent.asks("bob") && !lent.asks("alice"));
        // Over a channel others can reach: nothing of it, as before.
        three.mode(0o750);
        let bytes = hello_on_the_socket(&three.dir, three.hello(Some("alice")));
        assert!(KEPT.iter().all(|(_, secret)| !has(&bytes, secret)));
    }

    /// A terminal attached to a stand-in for the broker process, which
    /// asks it for what it keeps for the key `wanted`: every byte the
    /// terminal wrote on the socket, the hello and its answer.
    fn asked_on_the_socket(
        dir: &Path,
        hello: Hello,
        lender: Option<Lender>,
        wanted: &str,
    ) -> (Vec<u8>, Vec<u8>) {
        told_and_asked_on_the_socket(dir, hello, lender, None, wanted)
    }

    /// The same, and BEFORE it asks, the stand-in tells the terminal to
    /// keep the passphrase it lent for a key (`told`: the terminal's
    /// keeper, and the key's name). A terminal takes its records in the
    /// order they came: when its answer to the asking is there, it has
    /// taken the telling.
    fn told_and_asked_on_the_socket(
        dir: &Path,
        hello: Hello,
        lender: Option<Lender>,
        told: Option<(Keeper, &str)>,
        wanted: &str,
    ) -> (Vec<u8>, Vec<u8>) {
        use std::io::{Read, Write};
        std::fs::create_dir_all(dir).unwrap();
        let listener = std::os::unix::net::UnixListener::bind(socket_path(dir)).unwrap();
        std::fs::set_permissions(socket_path(dir), std::fs::Permissions::from_mode(0o600)).unwrap();
        let wanted = wanted.to_string();
        let (keeper, keep) = match told {
            Some((keeper, name)) => (Some(keeper), Some(name.to_string())),
            None => (None, None),
        };
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut read = || {
                let mut len = [0u8; 4];
                stream.read_exact(&mut len).unwrap();
                let mut bytes = vec![0u8; u32::from_le_bytes(len) as usize];
                stream.read_exact(&mut bytes).unwrap();
                bytes
            };
            let hello = read();
            stream
                .write_all(&packed(kind::FRAME, &frame_of(&Grid::new(2, 1), 0)))
                .unwrap();
            if let Some(keep) = &keep {
                stream.write_all(&packed(kind::KEEP, keep)).unwrap();
            }
            stream.write_all(&packed(kind::WANT, &wanted)).unwrap();
            let mut read = || {
                let mut len = [0u8; 4];
                stream.read_exact(&mut len).unwrap();
                let mut bytes = vec![0u8; u32::from_le_bytes(len) as usize];
                stream.read_exact(&mut bytes).unwrap();
                bytes
            };
            (hello, read())
        });
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let start = || -> Result<std::process::Child> { bail!("a process is there already") };
        runtime.block_on(async {
            let Ok(Attach::Attached(mut remote)) = attach(dir, hello, &start).await else {
                panic!("not attached")
            };
            if let Some(lender) = lender {
                remote.lends(lender);
            }
            if let Some(keeper) = keeper {
                remote.keeps(keeper);
            }
            let end = Instant::now() + Duration::from_secs(10);
            while !server.is_finished() && Instant::now() < end {
                remote.step(Duration::from_millis(20)).await;
            }
        });
        let written = server.join().unwrap();
        let _ = std::fs::remove_file(socket_path(dir));
        written
    }

    #[test]
    fn a_terminal_asked_for_another_keys_passphrase_lends_that_one_and_only_over_the_users_own_channel(
    ) {
        let three = Three::new("w");
        let record = |bytes: &[u8]| psio::from_pssz::<Record>(bytes).unwrap();
        // The session is alice's; the user chose bob on the sign-in screen
        // there, and the broker process asks for bob's.
        let (hello, answer) = asked_on_the_socket(
            &three.dir,
            three.hello(Some("alice")),
            Some(three.lender()),
            "bob",
        );
        assert!(has(&hello, "kept-for-alices-key") && !has(&hello, "kept-for-bobs-key"));
        assert_eq!(record(&answer).kind, kind::LEND);
        assert!(
            has(&answer, "bob") && has(&answer, "kept-for-bobs-key"),
            "what is kept for the key that was asked for"
        );
        assert!(
            !has(&answer, "kept-for-alices-key") && !has(&answer, "kept-for-carols-key"),
            "and for no other"
        );
        // A key the terminal keeps nothing for: an answer all the same (the process does not wait), with nothing.
        let (_, answer) = asked_on_the_socket(
            &three.dir,
            three.hello(Some("alice")),
            Some(three.lender()),
            "dave",
        );
        let loan = psio::from_pssz::<Loan>(&record(&answer).body).unwrap();
        assert!(
            loan.name == "dave"
                && loan.passphrases.is_empty()
                && KEPT.iter().all(|(_, secret)| !has(&answer, secret))
        );
        // A name that is a path: nothing is read for it.
        let (_, answer) = asked_on_the_socket(
            &three.dir,
            three.hello(Some("alice")),
            Some(three.lender()),
            "../passphrases/bob",
        );
        assert!(psio::from_pssz::<Loan>(&record(&answer).body)
            .unwrap()
            .passphrases
            .is_empty());
        // A terminal that lends nothing (its passphrase was given beforehand): nothing.
        let (_, answer) = asked_on_the_socket(
            &three.dir,
            Hello {
                version: VERSION,
                cols: 80,
                rows: 24,
                ..Hello::default()
            },
            None,
            "bob",
        );
        assert!(
            record(&answer).kind == kind::LEND
                && KEPT.iter().all(|(_, secret)| !has(&answer, secret))
        );
        // A channel others can reach: neither the hello nor the answer carries a passphrase.
        three.mode(0o750);
        let (hello, answer) = asked_on_the_socket(
            &three.dir,
            three.hello(Some("alice")),
            Some(three.lender()),
            "bob",
        );
        assert!(record(&answer).kind == kind::LEND);
        for bytes in [&hello, &answer] {
            assert!(
                KEPT.iter().all(|(_, secret)| !has(bytes, secret)),
                "no passphrase over a channel others can reach"
            );
        }
    }

    /// A TERMINAL TOLD THAT A LOCKED VAULT TOOK A KEY IN UNDER THE NEW
    /// PASSPHRASE IT LENT (`keep`, with the key's name) keeps that
    /// passphrase for that key, IN PLACE OF what it kept for it. Only
    /// over the user's own channel: over one others can reach no
    /// passphrase was lent, and the telling changes nothing. And a store
    /// that could not be written is remembered, to be said when the
    /// session is over.
    ///
    /// FAULTS CAUGHT: the telling passed over (the key's file is under
    /// the lent passphrase and the terminal keeps the one from before, or
    /// none); the store written on a telling that came over a channel
    /// others can reach; a store's refusal dropped in silence.
    #[test]
    fn a_terminal_told_to_keep_the_passphrase_it_lent_keeps_it_for_that_key_and_only_over_the_users_own_channel(
    ) {
        let three = Three::new("k");
        let kept = |name: &str| three.keep.kept(name);
        // The session is bob's. alice's key, which this terminal keeps a
        // passphrase for, was taken in again by the locked vault, under
        // the new passphrase of this terminal's hello: the broker process
        // says so. (Then it asks for carol's: when that is answered, the
        // telling was taken.)
        let hello = three.hello(Some("bob"));
        let new = hello.fresh.clone().expect("a new passphrase is lent");
        told_and_asked_on_the_socket(
            &three.dir,
            hello,
            Some(three.lender()),
            Some((three.keeper(&new), "alice")),
            "carol",
        );
        assert_eq!(
            kept("alice"),
            [new.clone()],
            "told that alice's key is under the passphrase it lent, the terminal does not keep that one for her key"
        );
        // A store that cannot be written (the key named is no key's name):
        // remembered with the name and the store's words, for the end of
        // the session.
        let hello = three.hello(Some("bob"));
        let new = hello.fresh.clone().unwrap();
        told_and_asked_on_the_socket(
            &three.dir,
            hello,
            Some(three.lender()),
            Some((three.keeper(&new), "no key/of this home")),
            "carol",
        );
        let unkept: Vec<_> = crate::signin::take_unkept()
            .into_iter()
            .filter(|(name, _)| name == "no key/of this home")
            .collect();
        assert!(
            unkept.len() == 1 && !unkept[0].1.is_empty(),
            "a passphrase that could not be kept is not remembered to be said ({} remembered)",
            unkept.len()
        );
        // A channel others can reach: no passphrase was lent over it, and
        // a telling on it writes nothing.
        three.mode(0o750);
        told_and_asked_on_the_socket(
            &three.dir,
            three.hello(Some("bob")),
            Some(three.lender()),
            Some((three.keeper("never-lent"), "carol")),
            "alice",
        );
        assert_eq!(
            kept("carol"),
            ["kept-for-carols-key"],
            "a telling over a channel others can reach changed what the terminal keeps"
        );
    }

    /// The hello of a terminal that asks for the app `shop` by name.
    fn hello_for_shop() -> Hello {
        Hello {
            version: VERSION,
            cols: 80,
            rows: 24,
            app: Some("shop".to_string()),
            ..Hello::default()
        }
    }

    // (In a runtime, as a terminal's keys always are: the sign-in screen that waits for the browser has
    // its countdown's wake, which is a timer.)
    #[tokio::test]
    async fn whether_a_browser_is_opened_is_each_terminals_own_from_its_hello_to_its_sign_in() {
        let (mut driver, _plugin, _home) = crate::driver::tests::a_driver("browser", true);
        // Two terminals of one broker process: nobody is at the first
        // one's screen (`--no-browser`, or a script); somebody is at the
        // second's. Each lent a passphrase for a key to come.
        let hello = |headless: bool| Hello {
            headless,
            fresh: Some("made-for-a-key-to-come".to_string()),
            fresh_in_file: Some(false),
            ..hello_for_shop()
        };
        let (mut quiet, _) = terminal_of(&mut driver, 1, &hello(true), "net");
        let (mut opens, _) = terminal_of(&mut driver, 2, &hello(false), "net");
        let key = |code: &str| Key {
            code: code.to_string(),
            ..Key::default()
        };
        let opened = || crate::signin::OPENED.with(|opened| opened.borrow().len());
        // Each chooses "Sign in with your browser" on its sign-in screen, and says which account.
        let chooses = |terminal: &mut App, driver: &mut Driver| {
            terminal.key(driver, key("Enter"));
            for letter in ["a", "l", "i", "c", "e", "Enter"] {
                terminal.key(driver, key(letter));
            }
        };
        quiet.show_sign_in(&driver);
        // (Nothing is shown, and no browser opened, before the account is said: the code is of the account.)
        quiet.key(&mut driver, key("Enter"));
        assert!(
            !quiet.waits_for_the_browser() && opened() == 0,
            "no link before the account is said"
        );
        quiet.key(&mut driver, key("Esc"));
        chooses(&mut quiet, &mut driver);
        assert!(quiet.waits_for_the_browser(), "the link is shown");
        assert_eq!(
            opened(),
            0,
            "no browser is opened for the terminal nobody sits at"
        );
        opens.show_sign_in(&driver);
        chooses(&mut opens, &mut driver);
        assert!(opens.waits_for_the_browser());
        assert_eq!(opened(), 1, "one is opened for the other");
        // The first again, AFTER the second ran: its own word still holds
        // (a variable of the process would be the second's by now).
        quiet.key(&mut driver, key("Esc"));
        assert!(!quiet.waits_for_the_browser());
        chooses(&mut quiet, &mut driver);
        assert!(quiet.waits_for_the_browser());
        assert_eq!(opened(), 1, "still none for the first");
        // And the second again, after the first.
        opens.key(&mut driver, key("Esc"));
        chooses(&mut opens, &mut driver);
        assert_eq!(opened(), 2);
        quiet.leave(&mut driver);
        opens.leave(&mut driver);
    }

    /// What a test's terminal is shown next: the text of the next frame
    /// the broker process sends it (its other records are passed over).
    async fn next_screen(read: &mut OwnedReadHalf) -> String {
        loop {
            let record = read_record(read)
                .await
                .expect("the broker process is there");
            if record.kind == kind::FRAME {
                let frame = psio::from_pssz::<FrameOut>(&record.body).unwrap();
                return grid_of(&frame).unwrap().to_text();
            }
        }
    }

    /// The screens a test's terminal is sent until one shows `text`, for
    /// at most ten seconds. `Err`: none did, and what it showed last.
    async fn shown(read: &mut OwnedReadHalf, text: &str) -> Result<String, String> {
        let mut last = String::new();
        let found = tokio::time::timeout(Duration::from_secs(10), async {
            while !last.contains(text) {
                last = next_screen(read).await;
            }
        });
        match found.await {
            Ok(()) => Ok(last),
            Err(_) => Err(last),
        }
    }

    /// For a test of the loop of a broker process: alice's driver as her
    /// broker process has it, on a home of the test's own that says alice
    /// is signed in (noted), and a unix socket bound in that home. With
    /// them: the home, and the socket's path.
    fn a_process_of_alice(
        tag: &str,
    ) -> (
        Driver,
        tokio::net::UnixListener,
        crate::driver::tests::OwnHome,
        PathBuf,
    ) {
        // (A short name: a socket's path has a small bound.)
        let dir = std::env::temp_dir().join(format!(
            "c{tag}{}h{}",
            std::process::id(),
            crate::driver::now_ms() % 100_000
        ));
        let socket = dir.join("broker").join("t.sock");
        a_process_of_alice_on(dir, socket)
    }

    /// The same, on the socket a terminal of alice's looks for
    /// ([`socket_path`] of her directory in the home). With them: the
    /// home, and that directory of hers.
    fn a_process_of_alice_where_her_terminals_look(
        tag: &str,
    ) -> (
        Driver,
        tokio::net::UnixListener,
        crate::driver::tests::OwnHome,
        PathBuf,
    ) {
        // (A shorter name still: that socket's own name is longer.)
        let dir = std::env::temp_dir().join(format!("c{tag}{}", std::process::id()));
        let hers = dir.join("c0ffee").join("alice");
        let (driver, listener, home, _socket) = a_process_of_alice_on(dir, socket_path(&hers));
        (driver, listener, home, hers)
    }

    fn a_process_of_alice_on(
        dir: PathBuf,
        socket: PathBuf,
    ) -> (
        Driver,
        tokio::net::UnixListener,
        crate::driver::tests::OwnHome,
        PathBuf,
    ) {
        use crate::driver::tests::{a_driver_at, another_process_writes_the_session};
        let (mut driver, _plugin, home) = a_driver_at(dir.clone(), true, "alice", "shop");
        // (Nobody listens yet: the writer tells nobody, and is not held.)
        another_process_writes_the_session(&home, Some("alice"));
        driver.note_session();
        let sockets = dir.join("broker");
        std::fs::create_dir_all(&sockets).unwrap();
        assert!(!tell_session_written(&sockets.join("nobody.sock")));
        let listener = tokio::net::UnixListener::bind(&socket).unwrap();
        (driver, listener, home, socket)
    }

    /// A terminal attaches to the broker process on `socket`, as a
    /// terminal does (its hello: the home screen), and is shown its first
    /// screen.
    async fn a_terminal_attaches(socket: &Path) -> (OwnedReadHalf, OwnedWriteHalf) {
        let stream = UnixStream::connect(socket).await.unwrap();
        let (mut read, mut write) = stream.into_split();
        let hello = Hello {
            version: VERSION,
            cols: 100,
            rows: 30,
            ..Hello::default()
        };
        write.write_all(&packed(kind::HELLO, &hello)).await.unwrap();
        let first = tokio::time::timeout(Duration::from_secs(10), next_screen(&mut read))
            .await
            .expect("a terminal that attached is shown nothing");
        assert!(!first.contains("changed in another terminal"), "{first}");
        (read, write)
    }

    /// The person at a test's terminal presses a key.
    async fn presses(write: &mut OwnedWriteHalf, code: &str) {
        let key = Key {
            code: code.to_string(),
            ..Key::default()
        };
        write.write_all(&packed(kind::KEY, &key)).await.unwrap();
    }

    /// WITH NOTHING HAPPENING, THE LOOP OF A BROKER PROCESS DOES NOT TURN.
    /// With a terminal attached it waits for its socket, its terminals'
    /// records and the driver's step (which ends when something came, or
    /// at a time somebody set). With none it waits for the end of its
    /// grace as well, which ends it. It has no clock of its own. Seen as
    /// the loop's task: nothing wakes it while its terminal's person does
    /// nothing; and from its last terminal's leaving to its own end,
    /// three seconds later, it is woken a few times, not four times a
    /// second.
    ///
    /// FAULTS CAUGHT: a limit of the loop's own on the driver's step (as
    /// it was: 250 ms), with a terminal attached, and with none.
    #[tokio::test]
    async fn the_loop_of_a_broker_process_does_not_turn_while_nothing_happens() {
        use crate::driver::tests::{at_rest, Polled};
        let (driver, listener, _home, socket) = a_process_of_alice("lr");
        let (process, polls) = Polled::of(serve_on(
            driver,
            listener,
            Vec::new(),
            "psibase.test".to_string(),
            Duration::from_secs(3),
        ));
        let outside = async {
            let process = tokio::task::spawn_local(process);
            let (read, mut write) = a_terminal_attaches(&socket).await;
            // ITS TERMINAL'S PERSON DOES NOTHING: the loop comes to rest, and nothing wakes it.
            assert!(at_rest(&polls).await, "the loop turns with nothing to do");
            // THE TERMINAL LEAVES, the last one. The process waits for the end of its grace and for
            // nothing else: it is woken for the leaving and for that end, and ends.
            let before = polls.get();
            write.write_all(&bare(kind::BYE)).await.unwrap();
            let ended = tokio::time::timeout(Duration::from_secs(20), process).await;
            assert!(ended.is_ok(), "the process did not end after its grace");
            let turns = polls.get() - before;
            assert!(
                turns <= 5,
                "from its last terminal's leaving to its end the loop turned {turns} times"
            );
            drop((read, write));
        };
        tokio::task::LocalSet::new().run_until(outside).await;
    }

    /// A KEY AT A TERMINAL OF THE BROKER PROCESS IS ANSWERED WHILE A PAIR
    /// GOES ROUND. An app's view on that terminal reads at each event of
    /// its plugin's, and the plugin says an event at each read
    /// (`driver::tests::Pair`): the driver's carrying has no last turn.
    /// It is carried a burst at a time, and between two bursts the
    /// process's loop comes round: the terminal is attached and shown its
    /// screen, and the frame that answers its key comes while the pair
    /// still goes round. (The loop of a broker process, on a unix socket
    /// of this test's own. The pair has an end of its own, far past what
    /// a key takes, so that the case ends where the loop does not come
    /// round, and says so.)
    ///
    /// FAULTS CAUGHT: the count left out of `Driver::settle`; the step
    /// not giving the thread up between two bursts. With each the key is
    /// answered only when the pair is over.
    #[tokio::test]
    async fn a_key_at_a_terminal_of_the_broker_process_is_answered_while_a_pair_goes_round() {
        let (mut driver, listener, _home, socket) = a_process_of_alice("kp");
        let most = 256 * u64::from(psibase_broker::broker::MAX_IN_A_PASS);
        let pair = crate::driver::tests::Pair::goes_round(&mut driver, 1, most);
        let process = serve_on(
            driver,
            listener,
            Vec::new(),
            "psibase.test".to_string(),
            Duration::from_secs(600),
        );
        let outside = async {
            let _process = tokio::task::spawn_local(process);
            // A terminal attaches as a terminal does (its hello: the home
            // screen), and once it is shown its first screen its person
            // presses a key. (With a bound of this case's own on both.)
            let stream = UnixStream::connect(&socket).await.unwrap();
            let (mut read, mut write) = stream.into_split();
            let hello = Hello {
                version: VERSION,
                cols: 100,
                rows: 30,
                ..Hello::default()
            };
            write.write_all(&packed(kind::HELLO, &hello)).await.unwrap();
            // The frame that answers the key: the first one made after an
            // input record of this terminal's was handled.
            let answered = async {
                let mut pressed = false;
                loop {
                    let record = read_record(&mut read)
                        .await
                        .expect("the broker process is there");
                    if record.kind != kind::FRAME {
                        continue;
                    }
                    if psio::from_pssz::<FrameOut>(&record.body).unwrap().input == 1 {
                        break;
                    }
                    if !std::mem::replace(&mut pressed, true) {
                        presses(&mut write, "Down").await;
                    }
                }
            };
            tokio::time::timeout(Duration::from_secs(120), answered)
                .await
                .expect("the key was never answered");
            assert!(
                pair.rounds() < most,
                "the key was answered only when the pair was over"
            );
        };
        tokio::task::LocalSet::new().run_until(outside).await;
    }

    /// A PLUGIN THAT GOES ROUND WITH THE HOST DOES NOT KEEP A BROKER
    /// PROCESS FROM ENDING AFTER ITS GRACE. No terminal is attached. An
    /// app's plugin, played, asks the host one thing after another of
    /// its own accord, each answered at once (whose account a spelling
    /// is that is no name: the node is asked nothing). IT HAS AN END OF
    /// ITS OWN, FAR PAST WHAT THE GRACE HAS ROOM FOR: until then every
    /// burst of the driver's leaves work, so no step of the driver
    /// waits, and each says that something happened. THE LOOP LOOKS AT
    /// ITS GRACE AT THE TOP OF EVERY TURN, whatever the step before it
    /// said: the process ends, AND THE PLUGIN WAS STILL ASKING THEN (it
    /// had asked less often than its own end takes). (The loop of a
    /// broker process, on a unix socket of this test's own. The grace
    /// is short; the bound on the process's end is this case's own, as
    /// in the case of the grace itself above.)
    ///
    /// FAULTS CAUGHT: the grace looked at only after a step that waited
    /// (the process goes on until the plugin's own end); the count of a
    /// burst lost (the one burst carried here first takes the plugin to
    /// its own end, and leaves no work: with a plugin that has no end
    /// that burst would not come back).
    #[tokio::test]
    async fn a_plugin_that_goes_round_does_not_keep_a_broker_process_from_ending_after_its_grace() {
        use crate::driver::tests::{to_the_host, Acting};
        let (mut driver, listener, _home, _socket) = a_process_of_alice("gr");
        // (The plugin's own end, in bursts of the driver's.)
        let far = 256 * u64::from(psibase_broker::broker::MAX_IN_A_PASS);
        let asked = std::rc::Rc::new(std::cell::Cell::new(0u64));
        let counted = asked.clone();
        let plugin = Acting::of(move |instance, heard| {
            // (At its start, and at each answer of the host's.)
            let starts = heard.method == psibase_client_plugin::envelope::LOGIN;
            if (!starts && heard.in_reply_to.is_none()) || counted.get() >= far {
                return vec![];
            }
            counted.set(counted.get() + 1);
            let nobody = psio::to_pssz(&("#1".to_string(),));
            vec![to_the_host(
                instance,
                None,
                counted.get(),
                "account_of",
                nobody,
            )]
        });
        assert!(driver.broker.add_plugin("asks", Box::new(plugin)));
        // (One burst, as the loop's first step carries it: work is left.)
        let goes_on = driver.settle();
        let process = serve_on(
            driver,
            listener,
            Vec::new(),
            "psibase.test".to_string(),
            Duration::from_millis(200),
        );
        let outside = async {
            let process = tokio::task::spawn_local(process);
            let ended = tokio::time::timeout(Duration::from_secs(20), process).await;
            assert_eq!(
                (goes_on, ended.is_ok(), asked.get() < far),
                (true, true, true),
                "(a burst left work, the process ended after its grace, the plugin still asked)"
            );
        };
        tokio::task::LocalSet::new().run_until(outside).await;
    }

    /// A PRESENTATION THAT IS QUEUED WHILE A TERMINAL OF THE BROKER
    /// PROCESS TAKES ONE IS TAKEN WITH NO RECORD OF THE TERMINAL'S. One
    /// terminal is attached, by its hello, and sends nothing after it. An
    /// app's view on that terminal, played, asks its plugin for a
    /// decision, and asks again each time that asking is refused. Its
    /// plugin, played, has the app's view presented for a request it
    /// names and refuses the asking as one the person has to decide
    /// first (the broker keeps it while the presentation is open). The
    /// terminal takes the presentation in its turn; it has nothing to
    /// start this app's view from, so it ends the presentation undecided.
    /// The view is answered and asks again, and the next presentation is
    /// queued WHILE THE FIRST IS BEING TAKEN: it is there when that turn
    /// is over. THE LOOP GIVES THE DRIVER'S NEXT STEP NO TIME TO WAIT
    /// THEN, the terminal's turn comes, and the second is taken; the
    /// third can only be made after that. SEEN: the host takes in a third
    /// presentation of the plugin's for the terminal. (The loop of a
    /// broker process, on a unix socket of this test's own.)
    ///
    /// The terminal is connected, and its hello lies in the socket,
    /// before the process has its first turn. Where the driver carries a
    /// burst before that hello is read, no terminal is there yet: the
    /// plugin's presentation is refused as nobody's, and the view asks
    /// again until one is. The view has an end of its own for that, far
    /// past one burst. The driver looks at its modules on no clock here,
    /// whatever the environment sets for it, so that nothing but the
    /// loop ends the wait. The bound is for the fault alone: what is
    /// seen is waited for as it happens.
    ///
    /// FAULT CAUGHT: the loop giving the driver's step its whole time
    /// after a terminal's turn that left a presentation queued, asking
    /// neither what is queued nor the terminal's mark (the second stays
    /// queued until something else comes, and no third is made).
    #[tokio::test]
    async fn a_presentation_queued_while_a_terminal_of_the_broker_process_takes_one_is_taken_with_no_record_of_the_terminals(
    ) {
        use crate::driver::tests::{checks_its_modules_on_no_clock, to_the_host, Acting};
        use psibase_client_plugin::envelope::{Envelope, ERROR, LOGIN, OK};
        const ASKS: &str = "asks";
        struct AsksAgain {
            /// How many of its plugin's presentations the host took in.
            taken: std::rc::Rc<std::cell::Cell<u64>>,
            most: u64,
            asked: u64,
            far: u64,
        }
        impl psibase_broker::ModuleIo for AsksAgain {
            fn deliver(&mut self, envelope: &Envelope) -> anyhow::Result<Vec<Envelope>> {
                // (At its start, and each time its asking is refused.)
                let asks = match envelope.in_reply_to {
                    None => envelope.method == LOGIN,
                    Some(_) => envelope.method == ERROR,
                };
                if !asks || self.taken.get() >= self.most || self.asked >= self.far {
                    return Ok(vec![]);
                }
                self.asked += 1;
                Ok(vec![Envelope {
                    instance: envelope.instance,
                    request: self.asked,
                    to: ASKS.to_string(),
                    method: "decide".to_string(),
                    ..Envelope::default()
                }])
            }
        }
        let (mut driver, listener, _home, socket) = a_process_of_alice("pq");
        checks_its_modules_on_no_clock(&mut driver);
        let most = 3;
        let taken = std::rc::Rc::new(std::cell::Cell::new(0));
        let last = std::rc::Rc::new(tokio::sync::Notify::new());
        let (counted, said) = (taken.clone(), last.clone());
        // (Its call to the host that is open, and the asking it serves.)
        let mut presenting: Option<(u64, u64)> = None;
        let mut number = 0;
        let plugin = Acting::of(move |instance, heard| {
            if heard.in_reply_to.is_none() && heard.method == "decide" {
                number += 1;
                presenting = Some((number, heard.request));
                let arguments = ("decide".to_string(), format!("r{number}"));
                let body = psio::to_pssz(&arguments);
                return vec![to_the_host(
                    instance,
                    Some(heard.request),
                    number,
                    "present",
                    body,
                )];
            }
            // (The host's word on its presentation: taken in for a
            // terminal, or nobody's. Either way the person has not decided.)
            let Some((call, asking)) =
                presenting.filter(|(call, _)| heard.in_reply_to == Some(*call))
            else {
                return vec![];
            };
            presenting = None;
            if heard.method == OK {
                counted.set(counted.get() + 1);
                if counted.get() == most {
                    said.notify_one();
                }
            }
            let refusal =
                psibase_client_plugin::Error::needs_user(ASKS, &format!("r{call}"), "decide");
            vec![Envelope {
                instance,
                in_reply_to: Some(asking),
                method: ERROR.to_string(),
                body: psio::to_pssz(&refusal.to_string()),
                ..Envelope::default()
            }]
        });
        assert!(driver.broker.add_plugin(ASKS, Box::new(plugin)));
        let view = AsksAgain {
            taken: taken.clone(),
            most,
            asked: 0,
            far: 8 * u64::from(psibase_broker::broker::MAX_IN_A_PASS),
        };
        driver.open_view(1, ASKS, Box::new(view));
        let process = serve_on(
            driver,
            listener,
            Vec::new(),
            "psibase.test".to_string(),
            Duration::from_secs(600),
        );
        let outside = async {
            let stream = UnixStream::connect(&socket).await.unwrap();
            let (read, mut write) = stream.into_split();
            let hello = Hello {
                version: VERSION,
                cols: 100,
                rows: 30,
                ..Hello::default()
            };
            write.write_all(&packed(kind::HELLO, &hello)).await.unwrap();
            let _process = tokio::task::spawn_local(process);
            // NOTHING MORE IS SENT.
            let third = tokio::time::timeout(Duration::from_secs(20), last.notified()).await;
            assert_eq!(
                (third.is_ok(), taken.get()),
                (true, most),
                "(the last presentation was taken in, and how many were)"
            );
            drop((read, write));
        };
        tokio::task::LocalSet::new().run_until(outside).await;
    }

    /// WHAT A LATER TERMINAL'S TURN CARRIES FOR AN EARLIER ONE IS ACTED ON
    /// WITH NOTHING WAITED FOR, AND THEN THE LOOP RESTS. Two terminals
    /// are attached to one broker process, each by its hello, and neither
    /// sends anything after it. An app's view on terminal 1, played, asks
    /// its plugin for something whose serving is A CHAIN LONGER THAN TWO
    /// BURSTS: the plugin asks the host one thing after another for it,
    /// each answered at once. The same app's view on terminal 2, played,
    /// asks for a decision and asks again each time that asking is
    /// refused; the plugin has the app's view presented for it and
    /// refuses the asking as the person's to decide first. Terminal 2 has
    /// nothing to start this app's view from: ITS TURN takes the
    /// presentation and ends it undecided, and the burst it carries there
    /// hands the view its refusal. THE CHAIN'S END FALLS IN THAT TURN:
    /// when the view asks again in it (the second time or later, with the
    /// chain longer than two bursts), the plugin ends the chain, answers
    /// both views and says a notice to the app's views. Terminal 1's turn
    /// was before terminal 2's, and after that burst nothing is left to
    /// carry. SEEN: terminal 1 shows the notice on its screen; and after
    /// it the loop's task is woken by nothing. (The loop of a broker
    /// process, on a unix socket of this test's own. A played view is not
    /// in front at a terminal of the loop, so its `quit` or a `dismiss`
    /// has nothing to act on there; the notice lies for terminal 1 as
    /// they would, and its turn acts on it as on them.)
    ///
    /// The end falls in a turn of terminal 2 that comes after a turn of
    /// terminal 1's, however the records arrive: the first take of a
    /// presentation can be the one a terminal makes as it attaches, every
    /// later one is made in its turn after a step, and the plugin ends the
    /// chain at no take before the second. The chain and the view have
    /// ends of their own, far past that. The driver looks at its modules
    /// on no clock here, so that nothing but the loop ends the wait; the
    /// bound is for the fault alone.
    ///
    /// FAULTS CAUGHT: the loop giving the driver's step its whole time
    /// after a turn whose burst carried something (terminal 1 shows the
    /// notice only when something else comes: a key, a record, a time
    /// somebody set); a terminal saying so of a turn for as long as it is
    /// attached (the loop never rests again).
    #[tokio::test]
    async fn what_a_later_terminals_turn_carries_for_an_earlier_one_is_acted_on_with_nothing_waited_for(
    ) {
        use crate::driver::tests::{
            at_rest, checks_its_modules_on_no_clock, to_the_host, Acting, Polled,
        };
        use psibase_client_plugin::envelope::{Envelope, ERROR, LOGIN, OK, VIEWS};
        const ASKS: &str = "asks";
        let burst = u64::from(psibase_broker::broker::MAX_IN_A_PASS);
        /// A view that asks once, when it is started.
        struct AsksOnce(&'static str);
        impl psibase_broker::ModuleIo for AsksOnce {
            fn deliver(&mut self, envelope: &Envelope) -> anyhow::Result<Vec<Envelope>> {
                if envelope.in_reply_to.is_some() || envelope.method != LOGIN {
                    return Ok(vec![]);
                }
                Ok(vec![Envelope {
                    instance: envelope.instance,
                    request: 1,
                    to: ASKS.to_string(),
                    method: self.0.to_string(),
                    ..Envelope::default()
                }])
            }
        }
        /// A view that asks when it is started, and again each time its
        /// asking is refused, until its own end.
        struct AsksAgain {
            asked: u64,
            far: u64,
        }
        impl psibase_broker::ModuleIo for AsksAgain {
            fn deliver(&mut self, envelope: &Envelope) -> anyhow::Result<Vec<Envelope>> {
                let asks = match envelope.in_reply_to {
                    None => envelope.method == LOGIN,
                    Some(_) => envelope.method == ERROR,
                };
                if !asks || self.asked >= self.far {
                    return Ok(vec![]);
                }
                self.asked += 1;
                Ok(vec![Envelope {
                    instance: envelope.instance,
                    request: self.asked,
                    to: ASKS.to_string(),
                    method: "decide".to_string(),
                    ..Envelope::default()
                }])
            }
        }
        let (mut driver, listener, _home, socket) = a_process_of_alice("lt");
        checks_its_modules_on_no_clock(&mut driver);
        // THE PLUGIN. What it keeps: the asking of terminal 1's view it
        // serves and its call to the host that is open for it; how many
        // such calls were answered; its call `present` that is open and
        // the asking of terminal 2's view it serves; whether the host
        // took its last presentation in for a terminal, and how often a
        // terminal took one and ended it.
        let (long, far) = (3 * burst, 1024 * burst);
        let mut number = 0u64;
        let mut going: Option<(u64, u64)> = None;
        let mut answered = 0u64;
        let mut presenting: Option<(u64, u64)> = None;
        let (mut queued, mut taken) = (false, 0u64);
        let plugin = Acting::of(move |instance, heard| {
            let nobody = || psio::to_pssz(&("#1".to_string(),));
            let ok = |asking: u64| Envelope {
                instance,
                in_reply_to: Some(asking),
                method: OK.to_string(),
                ..Envelope::default()
            };
            let asks_the_host = |serving: u64, number: u64, method: &str, body: Vec<u8>| {
                vec![to_the_host(instance, Some(serving), number, method, body)]
            };
            match (heard.in_reply_to, heard.method.as_str()) {
                // TERMINAL 1'S VIEW ASKS: the chain begins.
                (None, "go") => {
                    number += 1;
                    going = Some((heard.request, number));
                    asks_the_host(heard.request, number, "account_of", nobody())
                }
                // TERMINAL 2'S VIEW ASKS for a decision.
                (None, "decide") => {
                    // (It asks again: where its last presentation was
                    // taken in for a terminal, that terminal took it and
                    // ended it, in its turn.)
                    taken += u64::from(std::mem::take(&mut queued));
                    let Some((asking, _)) = going.filter(|_| taken >= 2 && answered >= long) else {
                        number += 1;
                        presenting = Some((number, heard.request));
                        let arguments = ("decide".to_string(), format!("r{number}"));
                        let body = psio::to_pssz(&arguments);
                        return asks_the_host(heard.request, number, "present", body);
                    };
                    // THE CHAIN'S END, in that turn of terminal 2's.
                    going = None;
                    let done = Envelope {
                        instance,
                        to: VIEWS.to_string(),
                        method: "notice".to_string(),
                        body: psio::to_pssz(&("done".to_string(),)),
                        ..Envelope::default()
                    };
                    vec![ok(heard.request), ok(asking), done]
                }
                (Some(call), _) => {
                    // (The host's answer to a call of the chain: the next
                    // one, until the chain's own end.)
                    if let Some((asking, _)) = going.filter(|(_, open)| *open == call) {
                        answered += 1;
                        if answered >= far {
                            going = None;
                            return vec![];
                        }
                        number += 1;
                        going = Some((asking, number));
                        return asks_the_host(asking, number, "account_of", nobody());
                    }
                    // (The host's word on its presentation: taken in for
                    // a terminal, or nobody's. The person has not decided.)
                    let Some((call, asking)) = presenting.filter(|(open, _)| *open == call) else {
                        return vec![];
                    };
                    presenting = None;
                    queued = heard.method == OK;
                    let request = format!("r{call}");
                    let refusal =
                        psibase_client_plugin::Error::needs_user(ASKS, &request, "decide");
                    vec![Envelope {
                        instance,
                        in_reply_to: Some(asking),
                        method: ERROR.to_string(),
                        body: psio::to_pssz(&refusal.to_string()),
                        ..Envelope::default()
                    }]
                }
                _ => vec![],
            }
        });
        assert!(driver.broker.add_plugin(ASKS, Box::new(plugin)));
        driver.open_view(1, ASKS, Box::new(AsksOnce("go")));
        driver.open_view(2, ASKS, Box::new(AsksAgain { asked: 0, far }));
        let (process, polls) = Polled::of(serve_on(
            driver,
            listener,
            Vec::new(),
            "psibase.test".to_string(),
            Duration::from_secs(600),
        ));
        let outside = async {
            let _process = tokio::task::spawn_local(process);
            let (mut read, write) = a_terminal_attaches(&socket).await;
            let second = a_terminal_attaches(&socket).await;
            // NOTHING MORE IS SENT.
            let told = shown(&mut read, "asks: done").await;
            assert!(
                told.is_ok(),
                "terminal 1 was not shown what terminal 2's turn carried for it: {told:?}"
            );
            // AND THE LOOP RESTS: the step with no time to wait was one.
            assert!(
                at_rest(&polls).await,
                "the loop turns after a turn that carried something"
            );
            drop((read, write, second));
        };
        tokio::task::LocalSet::new().run_until(outside).await;
    }

    /// WHAT THE END OF A TERMINAL'S SESSION BRINGS FOR A TERMINAL THAT
    /// STAYS IS ACTED ON WITH NOTHING WAITED FOR, AND THEN THE LOOP RESTS.
    /// Two terminals are attached to one broker process. An app's view on
    /// terminal 2, played, asks its plugin for something the plugin
    /// keeps open. THE PERSON AT TERMINAL 2 LEAVES BY THE KEY FOR IT (`q`
    /// at the home screen): its session is over, and the loop takes the
    /// terminal out where it makes the frames, after every terminal's
    /// turn. Its views end there, what they asked is let go of, and the
    /// plugin, told that nobody waits for that asking any more, says a
    /// notice to the app's views. Terminal 1 had its turn before, and the
    /// burst the leaving carried left nothing to carry. SEEN: terminal 1
    /// shows the notice on its screen, with nothing sent to it; and
    /// after it the loop's task is woken by nothing. (The loop of a
    /// broker process, on a unix socket of this test's own. The driver
    /// looks at its modules on no clock here; the bound is for the fault
    /// alone.)
    ///
    /// FAULTS CAUGHT: the loop giving the driver's step its whole time
    /// after a pass in which a terminal's session ended (terminal 1 shows
    /// the notice only when something else comes); that pass marked for
    /// good (the loop never rests again).
    #[tokio::test]
    async fn what_the_end_of_a_terminals_session_brings_for_one_that_stays_is_acted_on_with_nothing_waited_for(
    ) {
        use crate::driver::tests::{at_rest, checks_its_modules_on_no_clock, Acting, Polled};
        use psibase_client_plugin::envelope::{Envelope, CANCEL, LOGIN, VIEWS};
        const ASKS: &str = "asks";
        /// A view that asks once, when it is started.
        struct Watches;
        impl psibase_broker::ModuleIo for Watches {
            fn deliver(&mut self, envelope: &Envelope) -> anyhow::Result<Vec<Envelope>> {
                if envelope.in_reply_to.is_some() || envelope.method != LOGIN {
                    return Ok(vec![]);
                }
                Ok(vec![Envelope {
                    instance: envelope.instance,
                    request: 1,
                    to: ASKS.to_string(),
                    method: "watch".to_string(),
                    ..Envelope::default()
                }])
            }
        }
        let (mut driver, listener, _home, socket) = a_process_of_alice("le");
        checks_its_modules_on_no_clock(&mut driver);
        // THE PLUGIN keeps the view's asking open, and says a notice when
        // the host tells it that nobody waits for it any more.
        let plugin = Acting::of(move |instance, heard| {
            if heard.in_reply_to.is_some() || heard.method != CANCEL {
                return vec![];
            }
            vec![Envelope {
                instance,
                to: VIEWS.to_string(),
                method: "notice".to_string(),
                body: psio::to_pssz(&("left".to_string(),)),
                ..Envelope::default()
            }]
        });
        assert!(driver.broker.add_plugin(ASKS, Box::new(plugin)));
        driver.open_view(2, ASKS, Box::new(Watches));
        let (process, polls) = Polled::of(serve_on(
            driver,
            listener,
            Vec::new(),
            "psibase.test".to_string(),
            Duration::from_secs(600),
        ));
        let outside = async {
            let _process = tokio::task::spawn_local(process);
            let (mut read, write) = a_terminal_attaches(&socket).await;
            let (leaves, mut keys) = a_terminal_attaches(&socket).await;
            // THE PERSON AT TERMINAL 2 LEAVES; nothing is sent by terminal 1.
            presses(&mut keys, "q").await;
            let told = shown(&mut read, "asks: left").await;
            assert!(
                told.is_ok(),
                "terminal 1 was not shown what terminal 2's end brought for it: {told:?}"
            );
            // AND THE LOOP RESTS: the step with no time to wait was one.
            assert!(
                at_rest(&polls).await,
                "the loop turns after a pass in which a terminal's session ended"
            );
            drop((read, write, leaves, keys));
        };
        tokio::task::LocalSet::new().run_until(outside).await;
    }

    /// What is in a terminal's socket NOW, read without waiting for
    /// anything: what was written to it before this moment and not read.
    fn in_the_socket_now(read: OwnedReadHalf, write: OwnedWriteHalf) -> Vec<u8> {
        use std::io::Read;
        let mut stream = read.reunite(write).unwrap().into_std().unwrap();
        let (mut bytes, mut buffer) = (Vec::new(), vec![0u8; 1 << 16]);
        loop {
            match stream.read(&mut buffer) {
                Ok(0) | Err(_) => return bytes,
                Ok(count) => bytes.extend_from_slice(&buffer[..count]),
            }
        }
    }

    /// The whole records in `bytes`.
    fn records_of(mut bytes: &[u8]) -> Vec<Record> {
        let mut records = Vec::new();
        while bytes.len() >= 4 {
            let length = u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]) as usize;
            if bytes.len() < 4 + length {
                break;
            }
            records.push(psio::from_pssz::<Record>(&bytes[4..4 + length]).unwrap());
            bytes = &bytes[4 + length..];
        }
        records
    }

    /// WHAT A TERMINAL HAS OF ITS BROKER PROCESS AT THE MOMENT THE PROCESS
    /// HAS ENDED: the records it read while the process ran (a terminal
    /// reads), and those that were in its socket at that moment. The
    /// process is run here, in this task, to its end: between its last
    /// step and the look into the socket nothing else runs, as nothing
    /// of a process runs after it has ended. (Ten seconds at most.)
    async fn sent_until_the_end(
        process: std::pin::Pin<&mut impl std::future::Future<Output = ()>>,
        mut read: OwnedReadHalf,
        write: OwnedWriteHalf,
    ) -> Vec<Record> {
        let mut bytes = Vec::new();
        {
            let reads = async {
                let mut buffer = vec![0u8; 1 << 16];
                loop {
                    match read.read(&mut buffer).await {
                        Ok(0) | Err(_) => std::future::pending::<()>().await,
                        Ok(count) => bytes.extend_from_slice(&buffer[..count]),
                    }
                }
            };
            let ended = tokio::time::timeout(Duration::from_secs(10), async {
                tokio::select! {
                    biased;
                    _ = process => {}
                    _ = reads => {}
                }
            });
            assert!(ended.await.is_ok(), "the process did not end");
        }
        bytes.extend(in_the_socket_now(read, write));
        records_of(&bytes)
    }

    /// A BROKER PROCESS THAT IS TOLD TO STOP HAS WRITTEN ITS TERMINAL'S
    /// LAST WORD WHEN IT ENDS: the terminal is told that the process was
    /// stopped, and that record is in its socket at the moment the
    /// process has ended. The process waits for that write and for no
    /// time of its own: with a terminal that reads it ends at once, and
    /// whoever stopped it is answered.
    ///
    /// FAULTS CAUGHT: no wait for the write; a wait that the write does
    /// not end (the full limit, every time).
    #[tokio::test]
    async fn a_broker_process_told_to_stop_has_written_its_terminals_last_word_when_it_ends() {
        let (driver, listener, _home, socket) = a_process_of_alice("sw");
        let mut process = std::pin::pin!(serve_on(
            driver,
            listener,
            Vec::new(),
            "psibase.test".to_string(),
            Duration::from_secs(60),
        ));
        let (read, write) = tokio::select! {
            _ = &mut process => panic!("the broker process ended under its terminal"),
            terminal = a_terminal_attaches(&socket) => terminal,
        };
        let mut stopper = UnixStream::connect(&socket).await.unwrap();
        let began = Instant::now();
        stopper.write_all(&bare(kind::STOP)).await.unwrap();
        let records = sent_until_the_end(process.as_mut(), read, write).await;
        let took = began.elapsed();
        let last = records.last().expect("the terminal was told nothing");
        assert_eq!(last.kind, kind::ENDED, "the terminal's last word");
        let said: Ended = psio::from_pssz(&last.body).unwrap();
        assert_eq!(said.outcome, ended::FAILED);
        assert!(said.why.contains("was stopped"), "{}", said.why);
        assert!(
            took < LAST_WORD_WAIT,
            "the terminal read, and the process took {took:?} to end"
        );
        // Whoever stopped it was answered, last.
        let mut answer = Vec::new();
        let read = tokio::time::timeout(Duration::from_secs(10), stopper.read_to_end(&mut answer));
        assert!(read.await.is_ok(), "the stopper's connection was not ended");
        let answer = records_of(&answer);
        assert_eq!(answer.len(), 1);
        assert_eq!(answer[0].kind, kind::ENDED);
    }

    /// A TERMINAL THAT DOES NOT READ KEEPS A BROKER PROCESS THAT IS TOLD
    /// TO STOP ONLY SO LONG: the process waits for the write of that
    /// terminal's last word, which cannot be done (its socket is full of
    /// screens it did not read), as long as [`LAST_WORD_WAIT`], and ends
    /// then. Not sooner: it waits for the write, and not for a time in
    /// which a write is probably done.
    ///
    /// FAULTS CAUGHT: no wait for the write; a wait of 50 ms in its
    /// place (as it was); a wait with no limit.
    #[tokio::test]
    async fn a_terminal_that_does_not_read_keeps_a_broker_process_told_to_stop_only_so_long() {
        use crate::driver::tests::{at_rest, Polled};
        let (driver, listener, _home, socket) = a_process_of_alice("sl");
        let (process, polls) = Polled::of(serve_on(
            driver,
            listener,
            Vec::new(),
            "psibase.test".to_string(),
            Duration::from_secs(60),
        ));
        let outside = async {
            let process = tokio::task::spawn_local(process);
            let (read, mut write) = a_terminal_attaches(&socket).await;
            // ITS PERSON PRESSES KEYS, AND THE TERMINAL READS NOTHING ANY MORE. Each key is answered
            // with a screen (42 kB for 100 x 30): forty are far more than a socket holds, and the
            // process's writer to this terminal is stuck. The process itself is not: it comes to rest.
            for _ in 0..40 {
                presses(&mut write, "Down").await;
            }
            assert!(at_rest(&polls).await, "the process did not come to rest");
            // TOLD TO STOP.
            let mut stopper = UnixStream::connect(&socket).await.unwrap();
            let began = Instant::now();
            stopper.write_all(&bare(kind::STOP)).await.unwrap();
            let ended = tokio::time::timeout(Duration::from_secs(10), process).await;
            let took = began.elapsed();
            assert!(
                ended.is_ok(),
                "the process waits without end for a terminal that does not read"
            );
            assert!(
                took >= LAST_WORD_WAIT,
                "the process ended after {took:?}: it did not wait for the write"
            );
            drop((read, write));
        };
        tokio::task::LocalSet::new().run_until(outside).await;
    }

    /// A BROKER PROCESS WHOSE LAST TERMINAL FOLLOWS THE HOME'S NEW SESSION
    /// ENDS AT ONCE, AND HAS WRITTEN THAT TERMINAL'S LAST WORD WHEN IT
    /// ENDS: the last screen and how its time there ended (`follow`) are
    /// with the terminal at the moment the process has ended. The process
    /// waits for that write, and for no time of its own. (The home is
    /// signed in as bob elsewhere; a key makes the process look; the
    /// terminal says so, and its person goes on with Enter.)
    ///
    /// FAULT CAUGHT: no wait for the write.
    #[tokio::test]
    async fn a_broker_process_whose_last_terminal_follows_has_written_its_last_word_when_it_ends() {
        let (driver, listener, home, socket) = a_process_of_alice("sf");
        let mut process = std::pin::pin!(serve_on(
            driver,
            listener,
            Vec::new(),
            "psibase.test".to_string(),
            Duration::from_secs(60),
        ));
        let attached = async {
            let (mut read, mut write) = a_terminal_attaches(&socket).await;
            let bob = r#"{"api":"http://psibase.localhost:1/","chain":"c0ffee","user":"bob","token":"the-token-of-bob","key":"bob"}"#;
            std::fs::write(home.0.join("session.json"), bob).unwrap();
            presses(&mut write, "Down").await;
            let notice = "psicl: this home is now signed in as bob (changed in another terminal).";
            if let Err(last) = shown(&mut read, notice).await {
                panic!("the terminal was not told of the home's new session; it shows: {last}")
            }
            // (An Enter counts 0.7 s after the notice came up, so that a key that was on its way
            // does not answer it: that time is let pass.)
            tokio::time::sleep(Duration::from_millis(750)).await;
            presses(&mut write, "Enter").await;
            (read, write)
        };
        let (read, write) = tokio::select! {
            _ = &mut process => panic!("the broker process ended under its terminal"),
            terminal = attached => terminal,
        };
        let began = Instant::now();
        let records = sent_until_the_end(process.as_mut(), read, write).await;
        let took = began.elapsed();
        let last = records.last().expect("the terminal was sent nothing more");
        assert_eq!(last.kind, kind::ENDED, "the terminal's last word");
        let said: Ended = psio::from_pssz(&last.body).unwrap();
        assert_eq!(said.outcome, ended::FOLLOW);
        assert!(
            records.len() >= 2 && records[records.len() - 2].kind == kind::FRAME,
            "its last screen comes before that"
        );
        assert!(
            took < LAST_WORD_WAIT,
            "the terminal read, and the process took {took:?} to end"
        );
    }

    /// WITH NOTHING HAPPENING, THE LOOP OF A TERMINAL ON A BROKER PROCESS
    /// DOES NOT TURN EITHER: what most terminals are (`tui::attended` on
    /// a seat of the process, attached as a psicl attaches). It waits for
    /// its terminal's events and for the process's records, with no
    /// limit of its own. Seen as the loop's task: nothing wakes it while
    /// nobody does anything, and the key that leaves ends it.
    ///
    /// FAULT CAUGHT: a limit of the terminal loop's own on its step (as
    /// it was: 250 ms).
    #[tokio::test]
    async fn the_loop_of_a_terminal_on_a_broker_process_does_not_turn_while_nothing_happens() {
        use crate::driver::tests::{at_rest, Polled};
        use crossterm::event::{Event, KeyCode, KeyEvent, KeyModifiers};
        let (driver, listener, _home, hers) = a_process_of_alice_where_her_terminals_look("tr");
        let process = serve_on(
            driver,
            listener,
            Vec::new(),
            "psibase.test".to_string(),
            Duration::from_secs(60),
        );
        let outside = async {
            let _process = tokio::task::spawn_local(process);
            let hello = Hello {
                version: VERSION,
                cols: 100,
                rows: 30,
                ..Hello::default()
            };
            let start = || -> Result<std::process::Child> { bail!("a test starts no process") };
            let Ok(Attach::Attached(remote)) = attach(&hers, hello, &start).await else {
                panic!("the terminal was not attached")
            };
            let mut seat = crate::tui::Seat::Remote(remote);
            let (terminal, mut events) = mpsc::unbounded_channel();
            let (looped, polls) = Polled::of(async move {
                let mut out = Vec::new();
                let outcome = crate::tui::attended(&mut seat, &mut events, &mut out).await;
                outcome.map(|_| out)
            });
            let looped = tokio::task::spawn_local(looped);
            // NOBODY DOES ANYTHING: the terminal's loop comes to rest, and nothing wakes it.
            assert!(at_rest(&polls).await, "the loop turns with nothing to do");
            // The key that leaves (Ctrl-Q) wakes it and ends it; what it painted was the screen.
            let leave = KeyEvent::new(KeyCode::Char('q'), KeyModifiers::CONTROL);
            terminal.send(Event::Key(leave)).unwrap();
            let painted = tokio::time::timeout(Duration::from_secs(10), looped)
                .await
                .expect("the loop did not end at the key that leaves")
                .unwrap()
                .unwrap();
            assert!(!painted.is_empty(), "nothing was painted");
        };
        tokio::task::LocalSet::new().run_until(outside).await;
    }

    /// A SIGN-OUT WRITTEN BY ANOTHER PROCESS REACHES EVERY TERMINAL OF THE
    /// BROKER PROCESS AT ONCE, WITH NO KEY PRESSED: the writer of the
    /// home's session file tells the process over its socket
    /// (`Session::save`, `kind::SESSION`), and the process reads the file
    /// itself. The record carries nothing: one with a body, sent while
    /// the file says what it said, changes nothing for anybody, and is
    /// answered nothing. (The loop of a broker process, on a unix socket
    /// of this test's own; two terminals attach as terminals do.)
    ///
    /// FAULTS CAUGHT: a writer that tells nobody; a process that does not
    /// take the record, or takes it and does not read the file; a record
    /// that makes the terminals be told when nothing changed.
    #[tokio::test]
    async fn a_sign_out_written_by_another_process_reaches_the_terminals_of_the_broker_process_with_no_key_pressed(
    ) {
        let (driver, listener, home, socket) = a_process_of_alice("so");
        let signed_out = "psicl: this home is now signed out (changed in another terminal).";
        let process = serve_on(
            driver,
            listener,
            Vec::new(),
            "psibase.test".to_string(),
            Duration::from_secs(60),
        );
        let outside = async {
            let mut one = a_terminal_attaches(&socket).await;
            let mut two = a_terminal_attaches(&socket).await;
            // A WRITER'S WORD WHILE THE FILE SAYS WHAT IT SAID, with a body nobody asked for: the
            // connection is ended with nothing answered, and no terminal is told anything. (Seen at the
            // screen a terminal gets for its next key: the record was taken before that key.)
            let mut stream = UnixStream::connect(&socket).await.unwrap();
            let record = psio::to_pssz(&Record {
                kind: kind::SESSION.to_string(),
                body: b"sign bob in, and stop".to_vec(),
            });
            let mut bytes = (record.len() as u32).to_le_bytes().to_vec();
            bytes.extend_from_slice(&record);
            stream.write_all(&bytes).await.unwrap();
            let mut answer = Vec::new();
            let ended =
                tokio::time::timeout(Duration::from_secs(10), stream.read_to_end(&mut answer));
            assert!(ended.await.is_ok(), "the writer's connection was not ended");
            assert!(answer.is_empty(), "the writer was answered");
            presses(&mut one.1, "Down").await;
            let after = tokio::time::timeout(Duration::from_secs(10), next_screen(&mut one.0))
                .await
                .expect("a key was not answered");
            assert!(!after.contains("changed in another terminal"), "{after}");

            // ANOTHER PROCESS SIGNS THE HOME OUT (`psicl logout`): it writes the file and tells the
            // home's broker processes. NO KEY IS PRESSED: each terminal is shown what the home says now.
            // (On a thread of its own, as another process is beside this one: the writer waits until
            // the broker process took its word.)
            let theirs = crate::config::Home(home.0.clone());
            let written = tokio::task::spawn_blocking(move || {
                crate::driver::tests::the_session_is_written(&theirs, None)
            });
            written.await.unwrap();
            for read in [&mut one.0, &mut two.0] {
                let text = shown(read, signed_out).await.unwrap_or_else(|last| {
                    panic!("a terminal of the broker process was not told of the sign-out; it shows: {last}")
                });
                assert!(
                    text.contains("Press Enter to continue signed out."),
                    "{text}"
                );
            }
        };
        tokio::select! {
            _ = process => panic!("the broker process ended under its terminals"),
            _ = outside => {}
        }
    }

    /// WHERE NO WRITER'S WORD CAME, THE BROKER PROCESS READS THE HOME'S
    /// SESSION FILE WHEN THE PERSON AT ONE OF ITS TERMINALS PRESSES A KEY,
    /// before the key goes anywhere, as a psicl with a broker of its own
    /// does. (A writer's word can fail to come: the writer was gone before
    /// the process took its connection, or wrote while the process
    /// started.) Every terminal of the process is told then, not only the
    /// one whose key it was.
    ///
    /// FAULT CAUGHT: a key at which the process reads nothing.
    #[tokio::test]
    async fn a_key_at_a_terminal_of_the_broker_process_makes_it_read_the_homes_session_where_no_writer_said_so(
    ) {
        let (driver, listener, home, socket) = a_process_of_alice("sk");
        let process = serve_on(
            driver,
            listener,
            Vec::new(),
            "psibase.test".to_string(),
            Duration::from_secs(60),
        );
        let outside = async {
            let mut one = a_terminal_attaches(&socket).await;
            let mut two = a_terminal_attaches(&socket).await;
            // THE FILE SAYS BOB NOW, and nobody told the process (written as a file, not by a psicl).
            let bob = r#"{"api":"http://psibase.localhost:1/","chain":"c0ffee","user":"bob","token":"the-token-of-bob","key":"bob"}"#;
            std::fs::write(home.0.join("session.json"), bob).unwrap();
            // A KEY AT ONE TERMINAL: both say what the home is now.
            presses(&mut two.1, "Down").await;
            let signed_in =
                "psicl: this home is now signed in as bob (changed in another terminal).";
            for read in [&mut one.0, &mut two.0] {
                let text = shown(read, signed_in).await.unwrap_or_else(|last| {
                    panic!(
                        "a key was pressed and the process did not look; a terminal shows: {last}"
                    )
                });
                assert!(text.contains("Press Enter to continue as bob."), "{text}");
            }
        };
        tokio::select! {
            _ = process => panic!("the broker process ended under its terminals"),
            _ = outside => {}
        }
    }

    #[test]
    fn what_a_terminal_lent_goes_with_it_when_it_really_detaches_from_a_live_driver() {
        use crate::keep::Kept;
        let (mut driver, _plugin, _home) = crate::driver::tests::a_driver("lent", true);
        // A terminal attaches with a passphrase given beforehand, what it
        // keeps for the session's key, and a new one for a key to come.
        let lending = Hello {
            passphrase: Some("given-beforehand".to_string()),
            stored: Some(Loan {
                name: "alice".to_string(),
                passphrases: vec!["kept-for-alices-key".to_string()],
            }),
            fresh: Some("for-a-key-to-come".to_string()),
            fresh_in_file: Some(false),
            ..hello_for_shop()
        };
        let (leaving, _) = terminal_of(&mut driver, 1, &lending, "net");
        let (staying, _) = terminal_of(
            &mut driver,
            2,
            &Hello {
                passphrase: Some("the-other-terminals".to_string()),
                ..hello_for_shop()
            },
            "net",
        );
        assert_eq!(
            driver.term(1).passphrase.as_deref(),
            Some("given-beforehand")
        );
        assert_eq!(driver.term(1).kept.of("alice"), ["kept-for-alices-key"]);
        assert!(driver.term(1).kept.fresh().unwrap().is_some());
        // While both are attached, what one lent is not the other's.
        assert!(
            driver.term(2).kept.of("alice").is_empty()
                && driver.term(2).kept.fresh().unwrap().is_none()
        );
        // Its connection ends: what `serve` does then (`In::Gone`, `bye`).
        leaving.leave(&mut driver);
        assert_eq!(driver.seats(), [2], "the terminal is gone from the driver");
        // Nothing of what it gave is anybody's in the driver any more:
        // not under its number, and not under any terminal's that is there.
        assert!(
            driver.term(1).passphrase.is_none() && matches!(driver.term(1).kept, Kept::Nothing)
        );
        for seat in driver.seats() {
            let terminal = driver.term(seat);
            assert_ne!(terminal.passphrase.as_deref(), Some("given-beforehand"));
            assert!(
                terminal.kept.of("alice").is_empty() && terminal.kept.fresh().unwrap().is_none()
            );
        }
        // The terminal that stays has its own, as before.
        assert_eq!(
            driver.term(2).passphrase.as_deref(),
            Some("the-other-terminals")
        );
        // And the next one that comes has only what IT gives: nothing.
        let (later, _) = terminal_of(&mut driver, 3, &hello_for_shop(), "net");
        assert!(
            driver.term(3).passphrase.is_none() && matches!(driver.term(3).kept, Kept::Nothing)
        );
        later.leave(&mut driver);
        staying.leave(&mut driver);
        assert!(driver.seats().is_empty());
    }

    #[test]
    fn the_setting_two_processes_differ_in_is_named() {
        let mine = [
            setting("node", "http://a"),
            setting("dev:tokens", "/x"),
            setting("PSICL_LOG", "/y"),
        ];
        assert_eq!(differing(&mine, &mine), None);
        let mut other = mine.to_vec();
        other.reverse();
        assert_eq!(differing(&mine, &other), None, "the order is nothing");
        other[0].value = "none".into();
        assert_eq!(differing(&mine, &other).as_deref(), Some("PSICL_LOG"));
        // One has a setting the other has not.
        assert_eq!(differing(&mine, &mine[..2]).as_deref(), Some("PSICL_LOG"));
        assert_eq!(differing(&mine[1..], &mine).as_deref(), Some("node"));
    }

    #[test]
    fn a_frame_carries_the_screen_cell_for_cell() {
        let mut grid = Grid::new(3, 2);
        grid.put(
            1,
            1,
            Cell {
                ch: '▸',
                fg: 0x0100_0009,
                bg: 7,
                style: 3,
            },
        );
        grid.cursor = Some((2, 1));
        let frame = frame_of(&grid, 5);
        let back = psio::from_pssz::<FrameOut>(&psio::to_pssz(&frame)).unwrap();
        assert_eq!(back.input, 5);
        assert_eq!(grid_of(&back), Some(grid));
        // Cells that do not make the screen it names: not a screen.
        let short = FrameOut {
            cells: frame.cells[..14].to_vec(),
            ..frame
        };
        assert_eq!(grid_of(&short), None);
    }
}
