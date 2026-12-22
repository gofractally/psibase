//! The terminal's host as a process of its own: `clpsi broker serve`, and
//! a terminal's side of the channel to it.
//!
//! ```text
//!   clpsi (a terminal) ── unix socket ── clpsi broker serve
//!   keys, pointer presses, its size      the broker, every plugin instance, the views,
//!   in; composed frames out; no wasm     the event socket, the vault's client
//! ```
//!
//! One per (home, chain, user): the user's lock
//! `<home>/<chain>/<user>/broker.lock` settles who it is, and it listens on
//! `<home>/broker/<digest of chain and user>.sock` (see [`socket_path`] for
//! why not beside the lock; the directory 0700, the socket 0600, and the
//! peer's uid checked before anything is read from a connection). It is
//! started by the first clpsi that finds none and ends when its last
//! terminal has gone, after a grace (`$CLPSI_BROKER_GRACE_MS`, 3000), so
//! that a clpsi right after another finds it warm.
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
    /// Instead of a hello: the process ends (`clpsi broker stop`).
    pub const STOP: &str = "stop";
    /// Instead of a hello: whether a process answers (`clpsi broker status`).
    pub const STATUS: &str = "status";
    /// Instead of a hello: THE HOME'S SESSION FILE WAS WRITTEN, says
    /// whoever wrote it (`clpsi login`, `logout`, a terminal's own process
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
/// app's `--dev` directory, a `CLPSI_*` variable, the home's session.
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
    /// `$CLPSI_PASSPHRASE` of the terminal's process, for the questions of
    /// THIS connection only: held in memory while the connection lasts,
    /// never written, never logged. Sent only over a channel that is the
    /// user's alone ([`channel_is_private`]); otherwise none, and the key
    /// counts as locked for this terminal.
    pub passphrase: Option<String>,
    /// What the terminal's process keeps of passphrases clpsi made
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
    /// was put under it ([`Ended::kept`]). `fresh_in_file`: it would rest
    /// in a file (the sign-in screen says so).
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
    /// Why a choice of the settings was not written, where it came to its
    /// end while this terminal was leaving
    /// ([`crate::tui::App::last_words`]): the terminal says it on its plain
    /// screen. A trailing optional.
    said: Option<String>,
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
/// words); never a passphrase or a token. (`$CLPSI_LOG` is the
/// developer's log, of every clpsi, and is something else.)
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

/// `clpsi broker serve`: the broker process of `driver`'s user. `dir` is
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
        std::env::var("CLPSI_BROKER_GRACE_MS")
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

    enum Event {
        Tick,
        Accepted(UnixStream),
        From(u64, In),
    }
    'serve: loop {
        // HOW LONG THE DRIVER'S STEP MAY LAST when nothing comes. With a
        // terminal attached: as long as nothing comes (the step ends by
        // itself at the times somebody set). With none: until the grace
        // is over, which ends this process. The loop has NO CLOCK OF ITS
        // OWN: while nothing happens it does not turn.
        let limit = match seats.is_empty() {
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
                            "the broker process was stopped (`clpsi broker stop`)".to_string(),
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
                    let why = format!("the broker process speaks version {VERSION} of the terminal protocol, this clpsi version {}: end it (`clpsi broker stop`) or use --private", hello.version);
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
                let mut app = terminal_of(&mut driver, number, &hello, &network);
                match app.first(&mut driver, hello.app.as_deref()) {
                    Ok(()) => {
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
                // that goes anywhere, as in a clpsi with a broker of its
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
                // Whether this terminal leaves: by its person's own word (`bye`: true), or
                // because it is gone (false).
                let mut leaves = None;
                match record {
                    In::Gone => leaves = Some(false),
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
                            kind::BYE => leaves = Some(true),
                            // A kind this process does not know: nothing.
                            _ => {}
                        }
                        current.input += 1;
                    }
                }
                // THE TERMINAL LEAVES, and this process goes on without it. EXCEPT WHERE A
                // CHOICE OF ITS SETTINGS IS ON ITS WAY: then its session stays, with nobody at
                // it, until that is at its end ([`App::leaves`]: a wait that has an end), and
                // is ended below as a session that is over is. A terminal that is still there
                // is told how it ended; its person's word said again ends it now.
                if leaves.is_some_and(|said| current.app.leaves(&mut driver, said)) {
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
        // terminal's view of the app).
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
                // (A choice of the settings that was not written while it left.)
                let outcome = Ended {
                    said: seat.app.last_words(),
                    ..outcome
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
/// `--at-least-block`) and what it lent of the passphrases clpsi keeps are
/// that terminal's in the driver; its word on a browser (`headless`) is
/// its session's, and goes from there to its sign-in screen. Nothing of a
/// terminal is a variable of this process, which all its terminals share.
fn terminal_of(driver: &mut Driver, number: u64, hello: &Hello, network: &str) -> App {
    driver.attach(
        number,
        hello.yes.then_some(Unattended { approve: true }),
        hello.passphrase.clone(),
        hello.lent(),
        hello.at_least,
    );
    let available: Vec<String> = match &hello.app {
        Some(_) => Vec::new(),
        None => driver
            .apps
            .candidates()
            .into_iter()
            .filter(|app| driver.apps.has_view(app))
            .collect(),
    };
    driver.terminal(number).cwd = hello.cwd.as_ref().map(std::path::PathBuf::from);
    let mut app = App::new(
        driver,
        number,
        hello.app.is_some(),
        available,
        network,
        (hello.cols, hello.rows),
    );
    app.headless = Some(hello.headless);
    app
}

/// `clpsi broker stop`. True if a process was there to be told.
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
    /// The user left, and the broker process was told ([`Remote::leaving`]).
    left: bool,
    /// Why a choice of the settings was not written, where it came to its
    /// end while this terminal was leaving ([`Ended::said`]).
    last_words: Option<String>,
}

/// What a terminal keeps for a key, by the key's name.
pub type Lender = Box<dyn Fn(&str) -> Vec<String> + Send>;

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
                // socket (starting or ending), or a clpsi with a broker of
                // its own has it (`--private`). Which, the lock says: this
                // waits FOR THE LOCK, a bounded time (`LOCK_WAIT`), and a
                // lock that is not let go of is a private clpsi's.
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
                    left: false,
                    last_words: None,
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

/// The session's token as a broker process's settings name it: a digest,
/// never the token.
pub fn token_digest(token: &str) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(token.as_bytes())
        .iter()
        .take(8)
        .map(|b| format!("{b:02x}"))
        .collect()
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

    /// THE USER LEAVES (Ctrl-C). The broker process is told (`bye`), and
    /// ends this terminal's time there: at once, or, WHERE A CHOICE OF THE
    /// SETTINGS IS ON ITS WAY, when that is at its end (the frames it sends
    /// meanwhile say so). None: that end is awaited ([`Remote::outcome`]:
    /// the process says how it ended, or lets go of the connection). SAID
    /// AGAIN, or where the process is gone: the terminal leaves now.
    pub fn leaving(&mut self) -> Option<Outcome> {
        let again = std::mem::replace(&mut self.left, true);
        let _ = self.out.send(bare(kind::BYE));
        (again || self.lost.is_some()).then_some(Outcome::Quit)
    }

    /// Why a choice of the settings was not written, where it came to its
    /// end while this terminal was leaving: once.
    pub fn last_words(&mut self) -> Option<String> {
        self.last_words.take()
    }

    pub fn grid(&self) -> Grid {
        match self.lost {
            Some(_) => crate::screen::host_notice(
                self.grid.cols,
                self.grid.rows,
                &[
                    format!("clpsi: {LOST}."),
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
                    match self.left {
                        // (The process's answer to this terminal's own `bye`.)
                        true => self.outcome = Some(Outcome::Quit),
                        false => self.lost = Some(Instant::now()),
                    }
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
                            eprintln!("clpsi: {text}");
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
                    kind::ENDED => {
                        let mut ended = psio::from_pssz::<Ended>(&record.body).unwrap_or_default();
                        self.last_words = ended.said.take();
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
                    // A kind this clpsi does not know: nothing.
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

    #[test]
    fn on_the_socket_the_token_is_a_digest_and_the_passphrase_goes_only_over_the_users_own_channel()
    {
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
        let hello = Hello {
            version: VERSION,
            cols: 80,
            rows: 24,
            settings: vec![
                setting("sign-in (the session's token)", &token_digest(token)),
                setting("signed-in user", "alice"),
            ],
            passphrase: Some("correct horse battery".to_string()),
            // What the terminal keeps of passphrases clpsi made: lent the same way.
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
        // hello; the token is not, only its digest.
        mode(0o700);
        let bytes = hello_on_the_socket(&dir, hello.clone());
        assert!(has(&bytes, "alice") && has(&bytes, &token_digest(token)));
        assert!(
            !has(&bytes, token) && !has(&bytes, &token[..12]),
            "the token itself is never sent"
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
            "nor one that clpsi made and keeps"
        );
        assert!(!has(&bytes, token));
        mode(0o700);
        for made in [&dir, &home.join("00aa"), &sockets, &home] {
            let _ = std::fs::remove_dir(made);
        }
        assert_ne!(token_digest(token), token_digest("another"));
        assert_eq!(token_digest(token).len(), 16);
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
        use std::io::{Read, Write};
        std::fs::create_dir_all(dir).unwrap();
        let listener = std::os::unix::net::UnixListener::bind(socket_path(dir)).unwrap();
        std::fs::set_permissions(socket_path(dir), std::fs::Permissions::from_mode(0o600)).unwrap();
        let wanted = wanted.to_string();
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
        let mut quiet = terminal_of(&mut driver, 1, &hello(true), "net");
        let mut opens = terminal_of(&mut driver, 2, &hello(false), "net");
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
        use crate::driver::tests::a_driver_at;
        let (driver, _plugin, home) = a_driver_at(dir.clone(), true, "alice", "shop");
        let (driver, listener) = as_her_process_has_it(driver, &home, &socket);
        (driver, listener, home, socket)
    }

    /// A driver on the home `home` as alice's broker process has it: the
    /// home says alice is signed in (noted), and `socket` is bound in it.
    fn as_her_process_has_it(
        mut driver: Driver,
        home: &crate::driver::tests::OwnHome,
        socket: &Path,
    ) -> (Driver, tokio::net::UnixListener) {
        use crate::driver::tests::another_process_writes_the_session;
        // (Nobody listens yet: the writer tells nobody, and is not held.)
        another_process_writes_the_session(home, Some("alice"));
        driver.note_session();
        let sockets = home.0.join("broker");
        std::fs::create_dir_all(&sockets).unwrap();
        assert!(!tell_session_written(&sockets.join("nobody.sock")));
        let listener = tokio::net::UnixListener::bind(socket).unwrap();
        (driver, listener)
    }

    /// For a test of a choice of the settings in the loop of a broker
    /// process: alice's process as [`a_process_of_alice`] has it, with
    /// Home's plugin played, keeping Dark, and her vault. With them: what
    /// is hers (to ask what is kept, and to make Home wait or refuse), the
    /// home, and her directory in it, where her terminals look for the
    /// socket ([`socket_path`]).
    fn a_process_of_alice_with_her_settings(
        tag: &str,
    ) -> (
        Driver,
        tokio::net::UnixListener,
        crate::settings::tests::Hers,
        crate::driver::tests::OwnHome,
        PathBuf,
    ) {
        use crate::settings::tests::{alices_process_at, DARK};
        // (A short name: a socket's path has a small bound.)
        let dir = std::env::temp_dir().join(format!("c{tag}{}", std::process::id()));
        let her_directory = dir.join("c0ffee").join("alice");
        let (driver, hers, home) = alices_process_at(dir).hers();
        hers.keeps(DARK);
        let (driver, listener) = as_her_process_has_it(driver, &home, &socket_path(&her_directory));
        (driver, listener, hers, home, her_directory)
    }

    /// HOW THE BROKER PROCESS ENDED A TEST'S TERMINAL: what it said (its
    /// frames are passed over). None: it let go of the connection and
    /// said nothing. (Ten seconds at most.)
    async fn ended_of(read: &mut OwnedReadHalf) -> Option<Ended> {
        let told = tokio::time::timeout(Duration::from_secs(10), async {
            loop {
                match read_record(read).await {
                    Ok(record) if record.kind == kind::ENDED => {
                        return Some(psio::from_pssz::<Ended>(&record.body).unwrap())
                    }
                    Ok(_) => {}
                    Err(_) => return None,
                }
            }
        });
        told.await
            .expect("the terminal was neither told how it ended nor let go")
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
            let notice = "clpsi: this home is now signed in as bob (changed in another terminal).";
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
    /// a seat of the process, attached as a clpsi attaches). It waits for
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
        let signed_out = "clpsi: this home is now signed out (changed in another terminal).";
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

            // ANOTHER PROCESS SIGNS THE HOME OUT (`clpsi logout`): it writes the file and tells the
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
    /// before the key goes anywhere, as a clpsi with a broker of its own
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
            // THE FILE SAYS BOB NOW, and nobody told the process (written as a file, not by a clpsi).
            let bob = r#"{"api":"http://psibase.localhost:1/","chain":"c0ffee","user":"bob","token":"the-token-of-bob","key":"bob"}"#;
            std::fs::write(home.0.join("session.json"), bob).unwrap();
            // A KEY AT ONE TERMINAL: both say what the home is now.
            presses(&mut two.1, "Down").await;
            let signed_in =
                "clpsi: this home is now signed in as bob (changed in another terminal).";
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

    /// The person at a test's terminal of alice's process chooses Light on
    /// the settings screen, where Dark is kept, while Home takes its time
    /// from the choice on: the screen says that the choice is on its way.
    /// Whether it was all shown: what is kept, then the choice on its way.
    async fn chooses_light_while_home_takes_its_time(
        read: &mut OwnedReadHalf,
        write: &mut OwnedWriteHalf,
        hers: &crate::settings::tests::Hers,
    ) -> bool {
        presses(write, "t").await;
        let kept = shown(read, "appearance: Dark").await.is_ok();
        presses(write, "3").await;
        hers.home.takes_its_time();
        presses(write, "Enter").await;
        kept && shown(read, "appearance: Dark, changing to Light")
            .await
            .is_ok()
    }

    /// A TERMINAL THAT LEAVES ITS BROKER PROCESS WITH A CHOICE OF THE
    /// SETTINGS ON ITS WAY (its person's word: `bye`) IS NOT LET GO UNTIL
    /// THE CHOICE IS AT ITS END. Meanwhile its screen says what is waited
    /// for. Then it is told that its session ended as its person said, and
    /// WHERE THE CHOICE WAS NOT WRITTEN, WHY, in the sentence the settings
    /// screen would have shown: the terminal says it on its plain screen.
    /// A choice that was written has nothing said of it. THE WORD SAID
    /// AGAIN ends the terminal's time there at once: nothing is said, and
    /// the choice is not carried on for somebody who would not wait. A
    /// TERMINAL THAT IS GONE AFTER ITS WORD has not said it again: its
    /// choice is carried to its end.
    /// (Home answers when another terminal's screen asks it something: no
    /// test holds the driver of a process's loop. That the process has
    /// seen a terminal gone: it answered a key of the other terminal that
    /// was pressed afterwards.)
    #[tokio::test]
    async fn a_terminal_that_says_bye_with_a_choice_on_its_way_is_kept_until_the_choice_is_at_its_end(
    ) {
        use crate::settings::tests::{vector, DARK, LIGHT, NO_FOLDER_SAID};
        /// What comes after the terminal's word.
        #[derive(Clone, Copy, PartialEq)]
        enum Then {
            Written,
            Refused,
            SaidAgain,
            Gone,
        }
        let mut ends = Vec::new();
        for (tag, then) in [
            ("bw", Then::Written),
            ("br", Then::Refused),
            ("ba", Then::SaidAgain),
            ("bd", Then::Gone),
        ] {
            let (driver, listener, hers, _home, her_directory) =
                a_process_of_alice_with_her_settings(tag);
            let socket = socket_path(&her_directory);
            let process = serve_on(
                driver,
                listener,
                Vec::new(),
                "psibase.test".to_string(),
                Duration::from_secs(60),
            );
            let outside = async {
                let mut other = a_terminal_attaches(&socket).await;
                let (mut read, mut write) = a_terminal_attaches(&socket).await;
                let mut shown_all =
                    chooses_light_while_home_takes_its_time(&mut read, &mut write, &hers).await;
                hers.home
                    .refuses_a_write((then == Then::Refused).then_some(NO_FOLDER_SAID));
                // ITS PERSON LEAVES: the terminal is kept, and shown what is waited for.
                write.write_all(&bare(kind::BYE)).await.unwrap();
                shown_all &= shown(&mut read, "clpsi leaves when it is written.")
                    .await
                    .is_ok();
                // What comes before Home answers anything, and what the terminal is told then.
                let mut terminal = Some((read, write));
                let mut told = None;
                match (then, terminal.as_mut()) {
                    (Then::SaidAgain, Some((read, write))) => {
                        write.write_all(&bare(kind::BYE)).await.unwrap();
                        told = ended_of(read).await;
                    }
                    (Then::Gone, _) => {
                        terminal = None;
                        presses(&mut other.1, "Down").await;
                        let answered = next_screen(&mut other.0);
                        shown_all &= tokio::time::timeout(Duration::from_secs(10), answered)
                            .await
                            .is_ok();
                    }
                    _ => {}
                }
                // HOME ANSWERS, at the other terminal's next request (its screen shows what is
                // kept: Home has answered).
                hers.home.waits_no_more();
                presses(&mut other.1, "t").await;
                shown_all &= shown(&mut other.0, "kept in your Files").await.is_ok();
                if let (Then::Written | Then::Refused, Some((read, _))) = (then, terminal.as_mut())
                {
                    told = ended_of(read).await;
                }
                (
                    shown_all,
                    told.map(|ended| (ended.outcome, ended.said)),
                    hers.kept(),
                )
            };
            ends.push(tokio::select! {
                _ = process => panic!("the broker process ended under its terminals"),
                end = outside => end,
            });
        }
        let quit = ended::QUIT.to_string();
        let refused = "not changed: Home has no folder in your Files to keep it in. Allow Home its folder again in Files, under Apps, then choose again";
        assert_eq!(
            ends,
            vec![
                (true, Some((quit.clone(), None)), Ok(vector(LIGHT))),
                (
                    true,
                    Some((quit, Some(refused.to_string()))),
                    Ok(vector(DARK))
                ),
                (true, None, Ok(vector(DARK))),
                (true, None, Ok(vector(LIGHT))),
            ]
        );
    }

    /// THE CHOICE OF A TERMINAL THAT IS GONE IS CARRIED TO ITS END BY THE
    /// BROKER PROCESS: its connection ended with no word while the write
    /// was on its way, and what it chose is written all the same, as
    /// another terminal of the process sees on its own settings screen.
    /// (That the process has seen the terminal gone: it answered a key of
    /// the other terminal that was pressed afterwards.)
    #[tokio::test]
    async fn the_choice_of_a_terminal_that_is_gone_is_carried_to_its_end_by_the_broker_process() {
        use crate::settings::tests::{vector, LIGHT};
        let (driver, listener, hers, _home, her_directory) =
            a_process_of_alice_with_her_settings("bg");
        let socket = socket_path(&her_directory);
        let process = serve_on(
            driver,
            listener,
            Vec::new(),
            "psibase.test".to_string(),
            Duration::from_secs(60),
        );
        let outside = async {
            let mut other = a_terminal_attaches(&socket).await;
            let (mut read, mut write) = a_terminal_attaches(&socket).await;
            let chosen =
                chooses_light_while_home_takes_its_time(&mut read, &mut write, &hers).await;
            // THE TERMINAL IS GONE. The other one's screen asks Home what is kept, and waits too.
            drop((read, write));
            presses(&mut other.1, "t").await;
            let reading = shown(&mut other.0, "appearance: reading what is kept")
                .await
                .is_ok();
            // HOME ANSWERS, at the other terminal's next request. (The screen is asked for twice:
            // what it read the first time may have been read before the choice was written.)
            hers.home.waits_no_more();
            for _ in 0..2 {
                presses(&mut other.1, "Esc").await;
                presses(&mut other.1, "t").await;
            }
            let written = shown(&mut other.0, "appearance: Light").await.is_ok();
            (chosen, reading, written, hers.kept())
        };
        let end = tokio::select! {
            _ = process => panic!("the broker process ended under its terminals"),
            end = outside => end,
        };
        assert_eq!(end, (true, true, true, Ok(vector(LIGHT))));
    }

    /// What the loop of a test's terminal painted, seen from outside it.
    #[derive(Clone, Default)]
    struct Painted(std::rc::Rc<std::cell::RefCell<Vec<u8>>>);

    impl std::io::Write for Painted {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            self.0.borrow_mut().extend_from_slice(bytes);
            Ok(bytes.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    impl Painted {
        /// Whether `text` was painted, at the latest ten seconds from now.
        async fn shows(&self, text: &str) -> bool {
            let painted = async {
                while !String::from_utf8_lossy(&self.0.borrow()).contains(text) {
                    tokio::task::yield_now().await;
                }
            };
            tokio::time::timeout(Duration::from_secs(10), painted)
                .await
                .is_ok()
        }
    }

    /// A terminal's hello as a test's terminal says it.
    fn a_hello() -> Hello {
        Hello {
            version: VERSION,
            cols: 100,
            rows: 30,
            ..Hello::default()
        }
    }

    /// The key that leaves clpsi (Ctrl-C), as the terminal gives it.
    fn the_key_that_leaves() -> crossterm::event::Event {
        use crossterm::event::{Event, KeyCode, KeyEvent, KeyModifiers};
        Event::Key(KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL))
    }

    /// THE TERMINAL'S OWN SIDE, with its session in a broker process: THE
    /// KEY THAT LEAVES, WITH A CHOICE ON ITS WAY, does not end its loop.
    /// The process is told, the screen says what is waited for, and the
    /// loop goes on until the process says how the session ended. A CHOICE
    /// THAT WAS NOT WRITTEN IS SAID ON THE PLAIN TERMINAL, in the sentence
    /// the process sent with the end, once. A TERMINAL THAT IS ITSELF GONE
    /// (its events are at an end) waits the same way, for the same end.
    /// THE KEY AGAIN ends the loop now, and nothing is said. (The terminal
    /// as clpsi has it: attached as a terminal attaches, its loop the loop
    /// of an attended terminal.)
    #[tokio::test]
    async fn the_key_that_leaves_a_terminal_of_a_broker_process_waits_for_the_choice_and_a_bad_end_is_said_on_the_plain_terminal(
    ) {
        use crate::settings::tests::NO_FOLDER_SAID;
        use crossterm::event::{Event, KeyCode, KeyEvent, KeyModifiers};
        /// How the terminal is left.
        #[derive(Clone, Copy, PartialEq)]
        enum Left {
            ByTheKey,
            Gone,
            ByTheKeyTwice,
        }
        let mut ends = Vec::new();
        for (tag, left) in [
            ("bt", Left::ByTheKey),
            ("bu", Left::Gone),
            ("bv", Left::ByTheKeyTwice),
        ] {
            let (driver, listener, hers, _home, her_directory) =
                a_process_of_alice_with_her_settings(tag);
            let process = serve_on(
                driver,
                listener,
                Vec::new(),
                "psibase.test".to_string(),
                Duration::from_secs(60),
            );
            let outside = async {
                let _process = tokio::task::spawn_local(process);
                let mut other = a_terminal_attaches(&socket_path(&her_directory)).await;
                let start = || -> Result<std::process::Child> { bail!("a test starts no process") };
                let Ok(Attach::Attached(remote)) = attach(&her_directory, a_hello(), &start).await
                else {
                    panic!("the terminal was not attached")
                };
                let mut seat = crate::tui::Seat::Remote(remote);
                let (terminal, mut events) = mpsc::unbounded_channel();
                let painted = Painted::default();
                let mut out = painted.clone();
                let looped = tokio::task::spawn_local(async move {
                    let outcome = crate::tui::attended(&mut seat, &mut events, &mut out).await;
                    // (The screen is put back: what is said now stays on the plain terminal.)
                    let mut plain = Vec::new();
                    crate::tui::said_at_the_end(&mut seat, &mut plain);
                    crate::tui::said_at_the_end(&mut seat, &mut plain);
                    (outcome, String::from_utf8(plain).unwrap())
                });
                let key = |code: KeyCode| {
                    let key = Event::Key(KeyEvent::new(code, KeyModifiers::NONE));
                    terminal.send(key).unwrap()
                };
                // Light is chosen where Dark is kept; Home takes its time, and will refuse the write.
                key(KeyCode::Char('t'));
                let mut shown_all = painted.shows("appearance: Dark").await;
                key(KeyCode::Char('3'));
                hers.home.takes_its_time();
                hers.home.refuses_a_write(Some(NO_FOLDER_SAID));
                key(KeyCode::Enter);
                shown_all &= painted.shows("appearance: Dark, changing to Light").await;
                // THE TERMINAL IS LEFT, and its loop goes on.
                let mut terminal = Some(terminal);
                match left {
                    // (Gone: nothing more is painted. That the process was told: it answered a
                    // key of the other terminal that was pressed after the loop had its turn.)
                    Left::Gone => {
                        terminal = None;
                        tokio::task::yield_now().await;
                        presses(&mut other.1, "Down").await;
                        let answered = next_screen(&mut other.0);
                        shown_all &= tokio::time::timeout(Duration::from_secs(10), answered)
                            .await
                            .is_ok();
                    }
                    _ => {
                        terminal
                            .as_ref()
                            .unwrap()
                            .send(the_key_that_leaves())
                            .unwrap();
                        shown_all &= painted.shows("clpsi leaves when it is written.").await;
                    }
                }
                let waited = !looped.is_finished();
                match (left, &terminal) {
                    // THE KEY AGAIN: the loop ends now.
                    (Left::ByTheKeyTwice, Some(terminal)) => {
                        terminal.send(the_key_that_leaves()).unwrap()
                    }
                    // HOME ANSWERS (it refuses), at the other terminal's next request: the loop
                    // ends as the person said, and the plain terminal is told why.
                    _ => {
                        hers.home.waits_no_more();
                        presses(&mut other.1, "t").await;
                    }
                }
                let ended = tokio::time::timeout(Duration::from_secs(10), looped)
                    .await
                    .expect("the loop of the terminal did not end")
                    .unwrap();
                (
                    shown_all,
                    waited,
                    matches!(ended.0, Ok(Outcome::Quit)),
                    ended.1,
                )
            };
            ends.push(tokio::task::LocalSet::new().run_until(outside).await);
        }
        let said = "clpsi: settings: not changed: Home has no folder in your Files to keep it in. Allow Home its folder again in Files, under Apps, then choose again\n";
        assert_eq!(
            ends,
            vec![
                (true, true, true, said.to_string()),
                (true, true, true, said.to_string()),
                (true, true, true, String::new()),
            ]
        );
    }

    /// THE KEY THAT LEAVES IS NEVER HELD BY A BROKER PROCESS THAT DOES NOT
    /// ANSWER: the terminal tells the process and waits for its answer (the
    /// process may have a choice of the settings to carry to its end), and
    /// THE KEY AGAIN ends the terminal's loop now, whatever the process
    /// does. WHERE THE PROCESS IS GONE the first key ends it: nobody is
    /// there to wait for. (A process that does not answer: one that is not
    /// run any more after the terminal attached, its sockets open.)
    #[tokio::test]
    async fn the_key_again_leaves_a_terminal_whose_broker_process_does_not_answer_and_the_key_leaves_one_whose_process_is_gone(
    ) {
        let mut ends = Vec::new();
        for (tag, gone) in [("bn", false), ("bl", true)] {
            let (driver, listener, _home, her_directory) =
                a_process_of_alice_where_her_terminals_look(tag);
            let mut process = Some(Box::pin(serve_on(
                driver,
                listener,
                Vec::new(),
                "psibase.test".to_string(),
                Duration::from_secs(60),
            )));
            let outside = async {
                let start = || -> Result<std::process::Child> { bail!("a test starts no process") };
                let attached = tokio::select! {
                    _ = process.as_mut().unwrap() => panic!("the broker process ended under its terminal"),
                    attached = attach(&her_directory, a_hello(), &start) => attached,
                };
                let Ok(Attach::Attached(remote)) = attached else {
                    panic!("the terminal was not attached")
                };
                let mut seat = crate::tui::Seat::Remote(remote);
                let (terminal, mut events) = mpsc::unbounded_channel();
                let painted = Painted::default();
                let mut out = painted.clone();
                let looped = tokio::task::spawn_local(async move {
                    crate::tui::attended(&mut seat, &mut events, &mut out).await
                });
                // THE PROCESS IS GONE (the terminal says so), or runs no more from here on.
                let mut said_gone = false;
                if gone {
                    drop(process.take());
                    said_gone = painted.shows("Press Enter to start it again.").await;
                }
                // THE KEY THAT LEAVES, and the loop's turn at it.
                terminal.send(the_key_that_leaves()).unwrap();
                tokio::task::yield_now().await;
                let waits = !looped.is_finished();
                // THE KEY AGAIN (to a loop that has ended, it is nobody's).
                let _ = terminal.send(the_key_that_leaves());
                let ended = tokio::time::timeout(Duration::from_secs(10), looped).await;
                (said_gone, waits, matches!(ended, Ok(Ok(Ok(Outcome::Quit)))))
            };
            ends.push(tokio::task::LocalSet::new().run_until(outside).await);
        }
        assert_eq!(ends, vec![(false, true, true), (true, false, true)]);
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
        let leaving = terminal_of(&mut driver, 1, &lending, "net");
        let staying = terminal_of(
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
        let later = terminal_of(&mut driver, 3, &hello_for_shop(), "net");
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
            setting("CLPSI_FUEL_APP", "vserver"),
        ];
        assert_eq!(differing(&mine, &mine), None);
        let mut other = mine.to_vec();
        other.reverse();
        assert_eq!(differing(&mine, &other), None, "the order is nothing");
        other[0].value = "none".into();
        assert_eq!(differing(&mine, &other).as_deref(), Some("CLPSI_FUEL_APP"));
        // One has a setting the other has not.
        assert_eq!(
            differing(&mine, &mine[..2]).as_deref(),
            Some("CLPSI_FUEL_APP")
        );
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
