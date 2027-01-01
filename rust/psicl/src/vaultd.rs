//! The vault as its own security domain: `vault.wasm` in a process of its
//! own, and psicl's side of the channel to it.
//!
//! ```text
//!   psicl ── unix socket (~/.psicl/vault.sock, 0600, same user only) ── psicl vault serve
//!   the host; asks only what the                                        wasmtime running vault.wasm,
//!   broker decided (a digest to sign)                                   which has no imports at all
//! ```
//!
//! The vault process is started when a key is first needed and stays, like
//! an agent, until it is told to stop. IT STARTS LOCKED, and locks again
//! when nothing was asked of it for the idle time (`lock.rs`;
//! `APP-KEYS-DESIGN.md`, section 3A): locked, it answers nothing of a key
//! and holds nothing usable, and the person's vault password, typed at a
//! terminal, unlocks it. While it is unlocked a key is unlocked once,
//! with its passphrase, and signs for every psicl of the user. Passphrase
//! and password go from the user to this channel and nowhere else: typed
//! into psicl's own question (never a view's); no plugin and no view is on
//! the way, and the vault's password is in no file and no variable.
//!
//! The process owns the key files (`~/.psicl/keys/<name>.key`) and the
//! randomness; the module in it owns the private keys once they
//! are unlocked, and gives out signatures. If the process ends, the keys
//! are locked: the next one is started locked and the passphrase is asked
//! for again.
//!
//! THE ACCOUNT'S KEY ROOTS (`psibase_vault::roots`), which a sign-in
//! through the browser hands over, are in the MEMORY of this process and
//! nowhere else: no file, no passphrase, no keychain entry holds them or
//! anything made from them. LOCKED, the process holds them only as a box
//! sealed to the lock's public key; unlocked, the module holds them too.
//! When the process ends they are gone, and the account's key in an app
//! is answered again only after the next sign-in through the browser.

use crate::config::{write_private, Home};
use crate::lock::{self, LockFile};
use anyhow::{anyhow, bail, Context, Result};
use psibase_vault::{method, Reply, Request};
use psio::{PsszPack, PsszUnpack};
use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::time::{Duration, Instant};

/// What psicl asks the vault process. The process adds what the module
/// needs of the world (the key's file, randomness) and stores what comes
/// back. NEVER `Debug`: it carries a passphrase (`crate::keep::never_debug`).
#[derive(Clone, Default, PsszPack, PsszUnpack)]
pub(crate) struct Ask {
    /// One of [`OPS`]: `names`, `generate`, `import`, `export`, `public`, `unlock`,
    /// `unlocked`, `spki`, `sign`, `stop`; `rewrap` (`passphrase`: the
    /// one the key is under, `text`: the one to put it under); `opens`
    /// (whether `passphrase` opens the key: a flag, nothing is unlocked);
    /// `put_aside` (answers the file's new name) and `discard` (`text`:
    /// that name; the file is deleted). The account's key roots:
    /// `has_roots` (a flag), `app_decap`
    /// and `app_sign` (`bytes`: a packed `psibase_vault::roots::Use`;
    /// answers a packed `Vec<Vec<u8>>`), `app_pub` (the same `Use` with
    /// no items; answers a public key), `sealed_run` (`bytes`: a packed
    /// `crate::sealed_run::Asked`; answers a packed `Said`: sealed
    /// records and a module's result, or why not). `put_aside` forgets them (they
    /// are made again from the passkey at the next sign-in through the
    /// browser).
    ///
    /// THE LOCK. Answered while locked: `status` (a packed [`Status`]),
    /// `unlock_vault` (`passphrase`: the vault's password), `set_password`
    /// (`passphrase`: the one now, `text`: the new one; while none is set,
    /// by anybody; else only unlocked), `stop`, and `take_in`: THE
    /// SIGN-IN'S HAND-OFF (`name`: the account, `text`: its signing key,
    /// `passphrase`: what to keep that key's file under, `roots`:
    /// `psibase_vault::roots::Handed`, JSON; answers the signing key's
    /// public key, and `flag`: whether the vault is unlocked, so the keys
    /// usable). Only unlocked: `lock_now`, `set_idle` (`text`: seconds),
    /// and every operation above.
    ///
    /// `export` IS ASKED THE VAULT'S PASSWORD EVERY TIME (`password`),
    /// unlocked or not: the password is what stands between a keyboard
    /// somebody walked away from and a key in clear. A wrong one is a wrong
    /// try like any other (counted, and the next waits).
    ///
    /// (A member can be added after these without changing what they
    /// mean: a caller's token would be one. None is there.)
    op: String,
    name: String,
    passphrase: String,
    text: String,
    bytes: Vec<u8>,
    roots: String,
    /// The vault's password, where an operation asks it of an UNLOCKED
    /// vault: `export`.
    password: String,
}

/// What the vault process says of its lock. LOCKED, IT NAMES NO ACCOUNT:
/// flags and numbers only (`taken` is empty; `taken_locked` counts).
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack)]
pub struct Status {
    pub password_set: bool,
    pub locked: bool,
    /// Seconds with nothing asked after which it locks; and how many are left (0 while locked).
    pub idle: u64,
    pub left: u64,
    /// Wrong tries at the password since the last unlock; and the seconds before the next try is taken.
    pub wrong: u32,
    pub wait: u64,
    /// How many accounts were taken in while it was locked, since the last unlock.
    pub taken_locked: u32,
    /// Which, and when (seconds since 1970): told ONLY while unlocked, and at the unlock.
    pub taken: Vec<Taken>,
    /// The accounts whose key roots the last unlock COULD NOT OPEN OR USE and dropped (the unlock went on without
    /// them: one such box does not keep the vault locked). Told while unlocked, until the next lock. Their
    /// signing keys' files stay; the roots come again with a sign-in through the browser.
    pub dropped: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack)]
pub struct Taken {
    pub account: String,
    pub when: u64,
}

#[derive(Debug, Clone, Default, PsszPack, PsszUnpack)]
struct Answer {
    error: Option<String>,
    text: String,
    bytes: Vec<u8>,
    names: Vec<String>,
    flag: bool,
    /// [`VERSION`], in every answer of the process (a refusal too). A
    /// process of a psicl from before this member answers without it,
    /// which reads as none. (Optional, and last: so that the answer of a
    /// process from before this member is still read, and refused in words.)
    version: Option<u32>,
}

/// EVERY OPERATION OF THE VAULT PROCESS, each once. [`Server::handle`]
/// answers no name that is not in this table, and the test of what an
/// answer may carry (`no_answer_of_the_vault_process_carries_...`) asks
/// every name in it and fails for a name it has no request for: an
/// operation cannot be added without being added here, and cannot be
/// added here without being searched.
pub(crate) const OPS: &[&str] = &[
    "names",
    "generate",
    "import",
    "put_aside",
    "discard",
    "take_in",
    "has_roots",
    "app_decap",
    "app_sign",
    "app_pub",
    "app_seal",
    "app_open",
    "sealed_run",
    "opens",
    "rewrap",
    "unlock",
    "export",
    "public",
    "unlocked",
    "spki",
    "sign",
    "stop",
    "status",
    "unlock_vault",
    "set_password",
    "lock_now",
    "set_idle",
];

/// THE OPERATIONS A LOCKED VAULT ANSWERS: these and no other. (`take_in`
/// by its own rule; `set_password` only while none is set; `lock_now` is
/// nothing to a locked vault.)
pub(crate) const WHILE_LOCKED: &[&str] = &[
    "status",
    "unlock_vault",
    "set_password",
    "take_in",
    "lock_now",
    "stop",
];

fn socket_path(home: &Home) -> PathBuf {
    home.path("vault.sock")
}

fn write_frame(stream: &mut impl Write, bytes: &[u8]) -> std::io::Result<()> {
    stream.write_all(&(bytes.len() as u32).to_le_bytes())?;
    stream.write_all(bytes)?;
    stream.flush()
}

/// Safety: a frame of more bytes is refused before it is read. It holds
/// a sealed module, or a library, of the most bytes one is, with one
/// call's records and arguments beside it ([`crate::sealed_run::Asked`]).
const MAX_FRAME: usize = psibase_vault::sealed_run::MAX_MODULE
    + psibase_client_plugin::host::MAX_SEALED_INPUT
    + (1 << 20);

fn read_frame(stream: &mut impl Read) -> std::io::Result<Vec<u8>> {
    let mut len = [0u8; 4];
    stream.read_exact(&mut len)?;
    let len = u32::from_le_bytes(len) as usize;
    if len > MAX_FRAME {
        return Err(std::io::Error::other("a frame too large"));
    }
    let mut bytes = vec![0u8; len];
    stream.read_exact(&mut bytes)?;
    Ok(bytes)
}

// ---------------------------------------------------------------------
// The vault process

/// `vault.wasm`: `$PSICL_VAULT_WASM`, or beside the psicl binary.
fn module_path() -> Result<PathBuf> {
    if let Some(path) = std::env::var_os("PSICL_VAULT_WASM") {
        return Ok(PathBuf::from(path));
    }
    let beside = std::env::current_exe()?.with_file_name("vault.wasm");
    if beside.exists() {
        return Ok(beside);
    }
    bail!("no vault.wasm beside psicl ({}): rust/psicl/dev-build.sh makes it; or set PSICL_VAULT_WASM", beside.display())
}

/// The module, instantiated: one packed request in, one packed reply out.
struct Wasm {
    store: wasmtime::Store<()>,
    memory: wasmtime::Memory,
    alloc: wasmtime::TypedFunc<u32, u32>,
    call: wasmtime::TypedFunc<(u32, u32), u64>,
}

/// What the vault process asks: `vault.wasm` in its own domain. (A test of
/// what the process writes runs the same code, `psibase_vault::Vault`, as
/// it is, with no module file.)
enum Module {
    Wasm(Wasm),
    #[cfg(test)]
    Native(Box<psibase_vault::Vault>),
}

impl Module {
    fn ask(&mut self, request: &Request) -> Result<Reply> {
        match self {
            Module::Wasm(wasm) => wasm.ask(request),
            #[cfg(test)]
            Module::Native(vault) => Ok(vault.handle(request)),
        }
    }
}

/// What psicl says of a vault module that is not its own: both numbers,
/// and what to do. "Is not run" in these words: nothing is asked of it,
/// its `alloc` and `call` are not run. WHAT DOES RUN OF A MODULE BEFORE IT
/// IS REFUSED ([`Wasm::of`]): its start function, if it has one, as it is
/// instantiated, and `form`, by which it says its number. A module has no
/// import (one that has is refused before it is instantiated), so that
/// code can only compute. NOTHING BOUNDS HOW LONG IT COMPUTES: the engine
/// is made with no fuel and no epoch (`crate::wasm::config`), and the
/// store it runs in is given neither.
fn other_module(path: &std::path::Path, said: Option<u32>) -> String {
    let said = said.map_or("none".to_string(), |form| form.to_string());
    format!(
        "{} is not this psicl's vault.wasm (it says {said}, this psicl is built for {}) and is not run: build the vault's module from the sources this psicl is built from (rust/psicl/dev-build.sh makes both), or name the right file in PSICL_VAULT_WASM",
        path.display(),
        psibase_vault::FORM
    )
}

impl Wasm {
    fn load() -> Result<Wasm> {
        Wasm::found().map(|(wasm, _)| wasm)
    }

    /// The module as the process loads it, and the file it was read from
    /// ([`module_path`]).
    fn found() -> Result<(Wasm, PathBuf)> {
        let path = module_path()?;
        let bytes = std::fs::read(&path).with_context(|| format!("reading {}", path.display()))?;
        Ok((Wasm::of(&bytes, &path)?, path))
    }

    /// The module of these bytes, instantiated. (`path`: the file they are
    /// of, for the words of a refusal.)
    fn of(bytes: &[u8], path: &std::path::Path) -> Result<Wasm> {
        let engine = wasmtime::Engine::new(&crate::wasm::config())?;
        let module =
            wasmtime::Module::new(&engine, bytes).context("vault.wasm is not a wasm module")?;
        // Its own domain: it is given nothing. A vault that imports
        // anything is not run.
        if let Some(import) = module.imports().next() {
            bail!(
                "vault.wasm imports {}.{}: a vault has no imports",
                import.module(),
                import.name()
            );
        }
        let mut store = wasmtime::Store::new(&engine, ());
        let instance = wasmtime::Instance::new(&mut store, &module, &[])?;
        // ONLY THIS psicl's MODULE IS RUN. The module says which vault it
        // is (its export `form`: `psibase_vault::FORM`), and psicl is
        // linked with the same constant. A module that says another
        // number, or has no such export, is refused here, before anything
        // is asked of it: what an operation answers is the module's
        // bytes, and the number the process answers with them
        // ([`VERSION`]) is that constant.
        let said = match instance.get_typed_func::<(), u32>(&mut store, "form") {
            Ok(form) => Some(form.call(&mut store, ())?),
            Err(_) => None,
        };
        if said != Some(psibase_vault::FORM) {
            bail!("{}", other_module(path, said));
        }
        Ok(Wasm {
            memory: instance
                .get_memory(&mut store, "memory")
                .ok_or_else(|| anyhow!("vault.wasm exports no memory"))?,
            alloc: instance.get_typed_func(&mut store, "alloc")?,
            call: instance.get_typed_func(&mut store, "call")?,
            store,
        })
    }

    fn ask(&mut self, request: &Request) -> Result<Reply> {
        let packed = psio::to_pssz(request);
        let ptr = self.alloc.call(&mut self.store, packed.len() as u32)?;
        self.memory.write(&mut self.store, ptr as usize, &packed)?;
        let out = self
            .call
            .call(&mut self.store, (ptr, packed.len() as u32))?;
        let (ptr, len) = ((out >> 32) as usize, (out & 0xffff_ffff) as usize);
        let data = self
            .memory
            .data(&self.store)
            .get(ptr..ptr + len)
            .ok_or_else(|| anyhow!("vault.wasm answered out of its memory"))?;
        psio::from_pssz::<Reply>(data)
            .map_err(|e| anyhow!("vault.wasm answered what is not a reply: {e}"))
    }
}

/// WHAT THE VAULT PROCESS AND psicl SAY TO EACH OTHER, numbered: raised
/// whenever an operation's meaning changes (2: `export` is asked the
/// vault's password every time; 3: `sealed_run`, and a frame that holds
/// a module; 4: what `app_seal` answers and `app_open` is handed is one
/// packed record, `psibase_vault::sealing::VaultEnvelope`). The process
/// outlives the program that started it, so after psicl is replaced an
/// older process may still run, with the older rules. psicl uses
/// nothing that such a process answers: every answer carries the number,
/// and an answer of another number is refused IN WORDS that say what to
/// do ([`taken`]). The number comes in the answer and nowhere
/// else, so the request is written before it is known: a process of
/// another number that answers psicl has the request, and has done what
/// it does with it, when psicl refuses its answer. (One that turned this
/// psicl away as another program read nothing of it: [`other_version`]
/// tells the two apart.) A `stop` ends a process that answers psicl,
/// whatever its number: the number of its answer is not looked at
/// (`told_to_stop`).
///
/// THE NUMBER IS THE VAULT'S OWN, `psibase_vault::FORM`, written there
/// and not here: what an operation answers is made by the vault's
/// module, a file, and the process runs a module only if it says this
/// number ([`Wasm::of`]). So the number in an answer is the number of
/// the module that made the bytes beside it.
pub(crate) const VERSION: u32 = psibase_vault::FORM;

const ANSWER_WAIT: Duration = Duration::from_secs(30);

fn unanswered(error: std::io::Error) -> anyhow::Error {
    use std::io::ErrorKind::{TimedOut, WouldBlock};
    if matches!(error.kind(), WouldBlock | TimedOut) {
        anyhow!(
            "host: the vault process did not answer within {} seconds. It still runs, and its keys are as they were; whether the request was done is not known",
            ANSWER_WAIT.as_secs()
        )
    } else {
        anyhow!("host: the vault process closed the connection without an answer: `psicl vault status` says whether one runs")
    }
}

/// THE STANDING WORDS OF A TURNING AWAY: what `serve` answers a peer whose
/// program is not its own, before it reads anything of it, BEGINS with
/// them, and its reason follows ([`TurnedAway::told`]).
///
/// THEY ARE READ ACROSS VERSIONS, AND HAVE TO STAY AS THEY ARE. A psicl
/// that looks at how a refusal begins ([`turning_away`]), whatever its
/// number, tells by it a process that read nothing of its request from
/// one that refused what was asked. A process that words them otherwise
/// is taken, by every such psicl made before it, to have read the
/// request. (A psicl that does not look at how a refusal begins tells the
/// two apart by nothing.)
const ANSWERS_PSICL_ONLY: &str = "the vault process answers psicl only";

/// AN ENUM, AND THE LIST OF ALL THAT IT HOLDS (`ALL`), WRITTEN FROM THE
/// SAME NAMES: what is in the one is in the other, in the order it is
/// written in. (A list kept by hand beside its enum lets a name be added
/// to the enum alone; whatever goes over the list then never meets it.)
macro_rules! with_the_list_of_all {
    ($(#[$of:meta])* enum $name:ident { $($(#[$said:meta])* $each:ident,)+ }) => {
        $(#[$of])*
        enum $name {
            $($(#[$said])* $each,)+
        }

        impl $name {
            const ALL: [$name; [$($name::$each,)+].len()] = [$($name::$each,)+];
        }
    };
}

with_the_list_of_all! {
    /// WHY `serve` TURNS A PEER AWAY ([`peer_verdict`]), and the sentence the
    /// peer is told for each. A FIXED SET: each sentence begins with the
    /// standing words ([`ANSWERS_PSICL_ONLY`]) and names no path and no pid
    /// (the log has those: [`NotAnswered`]). psicl knows each of them WHOLE
    /// ([`turning_away`]) and says the cause in words of its own: it goes
    /// over `TurnedAway::ALL`, which holds every reason that is written
    /// here.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    enum TurnedAway {
        /// The peer's program is another file than this process's own.
        AnotherFile,
        /// The system did not say which program the peer is.
        PeerNotSaid,
        /// This process could not say its own program.
        SelfNotSaid,
    }
}

impl TurnedAway {
    /// What the peer is told.
    fn told(self) -> &'static str {
        match self {
            TurnedAway::AnotherFile => "the vault process answers psicl only: the program that asked is not this process's program file",
            TurnedAway::PeerNotSaid => "the vault process answers psicl only: the system did not say which program asked",
            TurnedAway::SelfNotSaid => "the vault process answers psicl only: this process could not say which program it is itself",
        }
    }
}

/// A VAULT PROCESS'S TURNING THIS psicl AWAY, as psicl reads it off the
/// refusal: which sentence it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Turning<'a> {
    /// A sentence psicl knows WHOLE.
    Known(Known),
    /// It begins with the standing words and is none of those: the
    /// process's own words.
    InWords(&'a str),
}

/// A TURNING AWAY psicl KNOWS WHOLE: of these it says the cause in its
/// own words ([`Known::turned`]) and a way that ends the process
/// ([`Known::ends`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Known {
    /// The standing words alone: a process that names no reason (one made
    /// before a reason was said).
    Unsaid,
    /// A sentence of this psicl's own set.
    For(TurnedAway),
}

/// Whether a vault process's refusal is ITS TURNING THIS psicl AWAY as
/// another program, and which sentence of it: it BEGINS with the standing
/// words. THE ONE PLACE that decides it, for a process of psicl's own
/// number ([`taken`]), for one of another ([`other_version`]) and for a
/// stop ([`Stopped::said`]).
///
/// A SENTENCE IS KNOWN ONLY WHOLE. What begins as one and goes on
/// otherwise is the process's words, and psicl prints it as that.
fn turning_away(refusal: &str) -> Option<Turning<'_>> {
    if refusal == ANSWERS_PSICL_ONLY {
        return Some(Turning::Known(Known::Unsaid));
    }
    let known = TurnedAway::ALL
        .into_iter()
        .find(|reason| reason.told() == refusal);
    match known {
        Some(reason) => Some(Turning::Known(Known::For(reason))),
        None => refusal
            .starts_with(ANSWERS_PSICL_ONLY)
            .then_some(Turning::InWords(refusal)),
    }
}

/// The most characters of another process's words that psicl prints.
const MOST_SHOWN: usize = 1000;

/// WHAT psicl PRINTS AS A BLANK of another process's words: a control
/// character, and what ends a line or turns the direction of text without
/// being one: the separators of lines and of paragraphs (U+2028, U+2029),
/// the three marks of a direction (U+200E, U+200F, U+061C), the embeddings
/// and overrides (U+202A to U+202E) and the isolates (U+2066 to U+2069).
/// A terminal that honours one of them shows words on another line, or
/// in another order, than they were written in.
fn printed_as_a_blank(c: char) -> bool {
    c.is_control()
        || matches!(
            c,
            '\u{2028}'
                | '\u{2029}'
                | '\u{200e}'
                | '\u{200f}'
                | '\u{061c}'
                | '\u{202a}'..='\u{202e}'
                | '\u{2066}'..='\u{2069}'
        )
}

/// ANOTHER PROCESS'S WORDS, AS psicl PRINTS THEM: at most [`MOST_SHOWN`]
/// characters, and a blank for each control character and for each
/// character that ends a line or turns the direction of text
/// ([`printed_as_a_blank`]). Whoever answers at the home's socket
/// wrote those words, and psicl prints them on a terminal. WHERE IT IS
/// DONE: for a refusal, where an answer comes off a socket
/// ([`Answer::off_the_socket`]); for the names of the keys, the accounts
/// a status names and the name of a file put aside, where the client
/// hands them on ([`VaultClient::names`], [`VaultClient::status_of`],
/// [`VaultClient::put_aside`]).
///
/// WHERE THERE WERE MORE, THE BEGINNING AND THE END ARE KEPT: the first
/// half of the most, `…` for what was cut, and from the end what is left
/// of the most. A refusal is the chain of an error (`serve`): its first
/// words say what was refused, and its last are the cause.
fn shown(words: &str) -> String {
    shown_keeping(words, |_| false)
}

/// ANOTHER PROCESS'S TEXT OF MORE THAN ONE LINE, AS psicl PRINTS IT: by
/// [`shown`]'s rule, with the end of a line (`\n`) kept as it is. A
/// public key is such text (PEM), and psicl prints the one a vault
/// process gives only where this rule changes nothing in it
/// ([`PublicText::printed`]).
fn shown_in_lines(text: &str) -> String {
    shown_keeping(text, |c| c == '\n')
}

/// [`shown`]'s rule, with the characters `kept` names printed as they are.
fn shown_keeping(words: &str, kept: impl Fn(char) -> bool) -> String {
    let blanked = |c: char| {
        if printed_as_a_blank(c) && !kept(c) {
            ' '
        } else {
            c
        }
    };
    let all = words.chars().count();
    if all <= MOST_SHOWN {
        return words.chars().map(blanked).collect();
    }
    let first = MOST_SHOWN / 2;
    let last = MOST_SHOWN - first - 1;
    words
        .chars()
        .take(first)
        .chain(std::iter::once('…'))
        .chain(words.chars().skip(all - last))
        .map(blanked)
        .collect()
}

/// The most names of ONE LIST that psicl lists of what a vault process
/// names: the keys of a vault, and the accounts of a status. What it
/// bounds is the lines that whatever answers at the home's socket has
/// psicl write on a terminal: an answer of the most bytes
/// ([`MAX_FRAME`]) holds several hundred thousand short names. IT STANDS
/// FAR ABOVE THE KEYS OF A HOME, which are one for each account a person
/// signed in as at that terminal: over it, no command of psicl's lists
/// the rest.
pub const MOST_LISTED: usize = 1000;

/// THE NAMES OF ONE LIST THAT psicl LISTS: the first [`MOST_LISTED`], in
/// the order the process named them; and, where there are more, psicl's
/// own line for those that are not listed, which says how many. `of`:
/// which list, as that line begins. THE ONE PLACE WHERE A LIST IS CUT:
/// whoever prints the names a vault process answers asks here, and says
/// the line after the names. Whoever looks a name up has every name:
/// what the client hands on is not cut ([`VaultClient::names`],
/// [`VaultClient::status_of`]).
pub fn listed<'a, T>(names: &'a [T], of: &str) -> (&'a [T], Option<String>) {
    let first = names.len().min(MOST_LISTED);
    let more = names.len() - first;
    (
        &names[..first],
        (more > 0).then(|| {
            format!("{of} not listed: {more} (psicl lists the first {MOST_LISTED} that the vault process names)")
        }),
    )
}

impl Answer {
    /// AN ANSWER AS IT COMES OFF A SOCKET. Its refusal is another
    /// process's words, and psicl prints a refusal: it is kept as psicl
    /// prints it ([`shown`]), HERE AND NOWHERE ELSE, whatever number the
    /// answer carries. (Of an answer of another number TO A REQUEST
    /// nothing else is printed, and nothing is used: [`taken`]. A stop
    /// looks at no number: a plain answer of any number is its end,
    /// [`told_to_stop`]. Of an answer psicl uses, the `names`, the
    /// accounts a status names, and of the `text` the name of a file put
    /// aside, are kept so where the client hands them on. A public key
    /// is printed as it came or not at all:
    /// [`PublicText`]. A key that is given out is handed on as it came:
    /// [`VaultClient::export`].)
    fn off_the_socket(frame: &[u8]) -> std::result::Result<Answer, String> {
        let answer = psio::from_pssz::<Answer>(frame).map_err(|error| error.to_string())?;
        Ok(Answer {
            error: answer.error.as_deref().map(shown),
            ..answer
        })
    }
}

/// ANOTHER PROCESS'S WORDS INSIDE psicl's OWN QUOTES: `'` stands for each
/// `"` in them. ONE FIXED REPLACEMENT, made where the quotes are written:
/// psicl's quotes then open and close once, and what stands after them is
/// psicl's own.
fn quoted(words: &str) -> String {
    format!("\"{}\"", words.replace('"', "'"))
}

/// The rule every turning away comes from, said with each cause: after
/// "a", or after "A" where it begins a sentence.
const ONLY_ITS_OWN_FILE: &str = "vault process answers only the psicl program file that started it";

/// The home's vault process, as a sentence names it. `pid`: what the
/// home's `vault.pid` names, where it can be read.
fn the_process(pid: Option<u32>) -> String {
    match pid {
        Some(pid) => format!("the process {pid}"),
        None => "that process".to_string(),
    }
}

/// The way that ends a vault process whatever it answers: to end it
/// directly, as a process. NO COMMAND WITH THE NUMBER IN IT IS NAMED: the
/// number is what a file of the home holds (`vault.pid`), and a line a
/// person can paste ends whichever process has that number by then.
fn end_it_directly(pid: Option<u32>) -> String {
    format!("End {} directly", the_process(pid))
}

impl Known {
    /// THAT IT TURNED THIS psicl AWAY, AND WHY, IN psicl's OWN WORDS: what
    /// follows "the vault process" or "it", with the cause that is so.
    /// `before`: what the process did not come to, where the sentence
    /// says that (of a stop: " before it read the stop"); else empty.
    /// Where no reason was said, the rule follows in a sentence of its
    /// own.
    fn turned(self, before: &str) -> String {
        let away = format!("turned this psicl away{before}");
        match self {
            Known::Unsaid => {
                let and = if before.is_empty() { " and" } else { ", and" };
                format!("{away}{and} did not say why. A {ONLY_ITS_OWN_FILE}: it turns away another build, and a psicl that an update put into another folder")
            }
            Known::For(TurnedAway::AnotherFile) => format!("{away}: a {ONLY_ITS_OWN_FILE}, and this psicl is another file (another build, or a psicl that an update put into another folder)"),
            Known::For(TurnedAway::PeerNotSaid) => format!("{away}: a {ONLY_ITS_OWN_FILE}, and the operating system did not tell it which program this psicl is"),
            Known::For(TurnedAway::SelfNotSaid) => format!("{away}: a {ONLY_ITS_OWN_FILE}, and it could not find out which file its own program is"),
        }
    }

    /// WHAT ENDS SUCH A PROCESS. The psicl that started it is answered by
    /// it where the reason is which FILE this psicl is, and may be where
    /// none was said: that file's `psicl vault stop` ends it. Where the
    /// system told the process too little, the one sure way is to end it
    /// directly ([`end_it_directly`]).
    fn ends(self, pid: Option<u32>) -> String {
        match self {
            Known::Unsaid | Known::For(TurnedAway::AnotherFile) => format!(
                "End it with the psicl that started it (that file's `psicl vault stop`), or end {} directly",
                the_process(pid)
            ),
            Known::For(TurnedAway::PeerNotSaid | TurnedAway::SelfNotSaid) => {
                end_it_directly(pid)
            }
        }
    }

    /// WHAT THE PROCESS THAT IS STARTED IN ITS PLACE HAS TO DO AGAIN,
    /// where the reason is what this process could not learn of a
    /// program: the next one is the same program, and has to learn the
    /// same. None where the reason is which FILE this psicl is (or may
    /// be: none was said): the next process is this psicl's own file
    /// then, and can answer it.
    fn the_next_has_to(self) -> Option<&'static str> {
        match self {
            Known::Unsaid | Known::For(TurnedAway::AnotherFile) => None,
            Known::For(TurnedAway::PeerNotSaid) => Some("ask the operating system the same"),
            Known::For(TurnedAway::SelfNotSaid) => Some("find out the same"),
        }
    }
}

/// What is so of the keys once a vault process is ended: said wherever a
/// request's failure tells the person to end one.
const KEYS_STAY: &str = "The keys' files stay; the key roots it held come again with the next sign-in through the browser";

/// What psicl says of a vault process OF ITS OWN NUMBER THAT TURNED IT
/// AWAY: that it did, and why ([`Known::turned`]).
///
/// - WHAT ENDS IT, AND "DO THIS AGAIN", ONLY WHERE DOING IT AGAIN CAN
///   HELP: where the reason is which file this psicl is, or none was
///   said.
/// - WHERE THE PROCESS COULD NOT LEARN OF A PROGRAM WHAT IT HAS TO
///   ([`Known::the_next_has_to`]): that it read nothing of what was
///   asked and that its keys are as they were (`serve` turns a peer away
///   before it reads a frame), and that ending it may not help. The
///   next process has to learn the same; what it is told then, psicl
///   does not know.
/// - OF WORDS psicl DOES NOT KNOW, only that they are such, and the
///   words: what a process that writes them read, psicl does not know.
fn turned_away(turning: Turning<'_>, pid: Option<u32>) -> String {
    let known = match turning {
        Turning::Known(known) => known,
        Turning::InWords(words) => {
            return format!(
                "the vault process turned this psicl away, in words this psicl does not know ({})",
                quoted(words)
            )
        }
    };
    let said = format!("the vault process {}", known.turned(""));
    match known.the_next_has_to() {
        Some(the_same) => format!("{said}. It read nothing of what this psicl asked, and its keys are as they were. Ending it may not help: the next vault process has to {the_same}"),
        None => format!("{said}. {}, and do this again. {KEYS_STAY}", known.ends(pid)),
    }
}

/// What psicl says of a vault process of another version, of whose answer
/// nothing is used. TWO THINGS ARE TOLD APART, by the refusal it answered
/// (`refusal`, as psicl prints it):
///
/// - IT TURNED THIS psicl AWAY as another program ([`turning_away`]),
///   which `serve` does before it reads anything. The words say that, and
///   why ([`Known::turned`]); of words psicl does not know, the words.
///   They do not send the person to this psicl's `psicl vault stop`: a
///   stop of this psicl's is turned away as the request was. WHAT ENDS
///   IT IS SAID WHATEVER THE REASON, with "do this again": a process of
///   another number has to end before this psicl can use the vault.
///   Where psicl knows no way that fits the reason, that is to end it
///   directly ([`end_it_directly`]).
/// - ANYTHING ELSE, WHERE THE REQUEST WAS WRITTEN (`written`): what psicl
///   knows is that it sent the request, and the words say that: what was
///   asked may be done there.
/// - ANYTHING ELSE, WHERE IT WAS NOT: a refusal was read off a connection
///   on which the request could not be written ([`asked_over`]). The
///   process never had the request, and the words say that.
fn other_version(
    theirs: Option<u32>,
    refusal: Option<&str>,
    written: bool,
    pid: Option<u32>,
) -> String {
    let theirs = theirs.map_or("an older one".to_string(), |version| version.to_string());
    let which = format!("the vault process that runs is of another version of psicl (it speaks {theirs}, this psicl {VERSION})");
    match refusal.and_then(turning_away) {
        Some(Turning::Known(known)) => format!(
            "{which}, and it {}. {}, and do this again. {KEYS_STAY}",
            known.turned(""),
            known.ends(pid)
        ),
        Some(Turning::InWords(words)) => format!(
            "{which}, and it turned this psicl away ({}). {}, and do this again. {KEYS_STAY}",
            quoted(words),
            end_it_directly(pid)
        ),
        None if written => format!("{which}; this psicl sent it the request, and it may have done it: end it with `psicl vault stop` and do this again. {KEYS_STAY}"),
        None => format!("{which}; this psicl could not send it the request, so it has not done it: end it with `psicl vault stop` and do this again. {KEYS_STAY}"),
    }
}

/// WHAT psicl MAKES OF A VAULT PROCESS'S ANSWER TO A REQUEST: the answer,
/// or the failure it says. `written`: whether the request was written
/// before the answer was read ([`asked_over`]).
///
/// `pid`: what the home's `vault.pid` names. IT IS READ for every answer
/// of another number and for every turning away, whether or not the
/// failure's words go on to name the process; for an answer that is
/// used, and for any other refusal, it is not read.
///
/// - WHAT A PROCESS OF ANOTHER VERSION ANSWERED IS NOT USED ([`VERSION`]):
///   the failure is [`other_version`]'s words.
/// - A refusal of psicl's own number that is the process TURNING THIS psicl
///   AWAY ([`turning_away`]) is said in psicl's words for its reason
///   ([`turned_away`]).
/// - Any other refusal is the failure, in the process's words.
fn taken(answer: Answer, written: bool, pid: impl FnOnce() -> Option<u32>) -> Result<Answer> {
    if answer.version != Some(VERSION) {
        bail!(
            "{}",
            other_version(answer.version, answer.error.as_deref(), written, pid())
        );
    }
    match answer.error {
        Some(refusal) => match turning_away(&refusal) {
            Some(turning) => bail!("{}", turned_away(turning, pid())),
            None => bail!("{refusal}"),
        },
        None => Ok(answer),
    }
}

/// What a locked process holds of an account: its key roots, sealed to the lock's public key.
struct Boxed {
    sealed: Vec<u8>,
    /// Taken in while the vault was locked, and when: said at the next unlock.
    taken_locked: Option<u64>,
}

/// The lock, as the process holds it.
struct Lock {
    /// `<home>/vault.lock`, read when the process started; none: no password yet.
    file: Option<LockFile>,
    /// A file there that is no lock of psicl's: nothing is answered but that.
    unusable: Option<String>,
    open: bool,
    boxes: std::collections::BTreeMap<String, Boxed>,
    /// The accounts whose box the last unlock dropped ([`Status::dropped`]).
    dropped: Vec<String>,
    /// Wrong tries since the last unlock, by whoever, over whichever connection.
    wrong: u32,
    next_try: Option<Instant>,
    /// The last successful operation while unlocked (or the unlock): the idle time runs from it.
    used: Instant,
    cost: lock::Cost,
}

struct Server {
    home: Home,
    module: Module,
    lock: Lock,
    runner: Option<crate::sealed_run::Runner>,
}

fn now_seconds() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

impl Server {
    /// The process as it starts: LOCKED, whatever the home holds.
    fn new(home: Home, module: Module, cost: lock::Cost, now: Instant) -> Server {
        let (file, unusable) = match LockFile::read(&home) {
            Ok(file) => (file, None),
            Err(error) => (None, Some(format!("{error:#}"))),
        };
        Server {
            home,
            module,
            lock: Lock {
                file,
                unusable,
                open: false,
                boxes: Default::default(),
                dropped: Vec::new(),
                wrong: 0,
                next_try: None,
                used: now,
                cost,
            },
            runner: None,
        }
    }

    /// The one refusal of a vault that is not unlocked.
    fn must_be_open(&self) -> Result<()> {
        if let Some(unusable) = &self.lock.unusable {
            bail!("{unusable}");
        }
        match (&self.lock.file, self.lock.open) {
            (None, _) => bail!("{}", lock::NO_PASSWORD),
            (Some(_), false) => bail!("{}", lock::LOCKED),
            (Some(_), true) => Ok(()),
        }
    }

    fn idle(&self) -> u64 {
        self.lock.file.as_ref().map_or(lock::IDLE, |file| file.idle)
    }

    /// WHEN THE IDLE LOCK IS DUE: the idle time after the last successful
    /// operation, while the vault is unlocked. None: it is locked (or has
    /// no password yet), and nothing is due.
    fn lock_due(&self) -> Option<Instant> {
        match self.lock.open {
            true => self.lock.used.checked_add(Duration::from_secs(self.idle())),
            false => None,
        }
    }

    /// The idle time is over at `now`: the vault locks. (Before every
    /// request is looked at, and when the process's wait ended at the
    /// moment the lock was due: [`next_client`].)
    fn lock_if_idle(&mut self, now: Instant) {
        if self.lock_due().is_some_and(|due| now >= due) {
            self.lock_now();
        }
    }

    /// Locks: the module forgets every unlocked key, every root and the
    /// master; the sealed boxes stay. What was taken in while locked has
    /// been said (at the unlock) and is not said again.
    fn lock_now(&mut self) {
        let _ = self.module.ask(&Request {
            method: method::LOCK.to_string(),
            ..Request::default()
        });
        self.lock.open = false;
        for boxed in self.lock.boxes.values_mut() {
            boxed.taken_locked = None;
        }
        self.lock.dropped.clear();
    }

    fn status(&self, now: Instant) -> Status {
        let taken: Vec<Taken> = self
            .lock
            .boxes
            .iter()
            .filter_map(|(account, boxed)| {
                Some(Taken {
                    account: account.clone(),
                    when: boxed.taken_locked?,
                })
            })
            .collect();
        Status {
            password_set: self.lock.file.is_some(),
            locked: !self.lock.open,
            idle: self.idle(),
            left: if self.lock.open {
                self.idle()
                    .saturating_sub(now.saturating_duration_since(self.lock.used).as_secs())
            } else {
                0
            },
            wrong: self.lock.wrong,
            wait: self.lock.next_try.map_or(0, |at| {
                at.saturating_duration_since(now).as_secs_f64().ceil() as u64
            }),
            taken_locked: taken.len() as u32,
            // LOCKED, NO ACCOUNT IS NAMED: who is signed in here is not told to whoever can reach the socket.
            taken: if self.lock.open { taken } else { Vec::new() },
            dropped: if self.lock.open {
                self.lock.dropped.clone()
            } else {
                Vec::new()
            },
        }
    }

    /// The lock's private key for the password; a wrong one is counted,
    /// and after three the next try waits (1 s, doubling to 64 s),
    /// whichever connection it comes over. A try that comes too early is
    /// not looked at.
    fn password(&mut self, password: &str, now: Instant) -> Result<p256::SecretKey> {
        if let Some(unusable) = &self.lock.unusable {
            bail!("{unusable}");
        }
        let Some(file) = &self.lock.file else {
            bail!("{}", lock::NO_PASSWORD)
        };
        if let Some(at) = self.lock.next_try {
            if now < at {
                bail!(
                    "{} wrong tries at the vault's password: the next is taken in {} s",
                    self.lock.wrong,
                    at.saturating_duration_since(now).as_secs_f64().ceil() as u64
                );
            }
        }
        match file.opens(password) {
            Some(secret) => Ok(secret),
            None => {
                self.lock.wrong += 1;
                let wait = lock::wait_after(self.lock.wrong);
                self.lock.next_try = (wait > 0).then(|| now + Duration::from_secs(wait));
                bail!("that is not the vault's password")
            }
        }
    }

    /// Unlocks: the boxes are opened into the module. Answers the status,
    /// which now names what was taken in while it was locked.
    fn unlock_vault(&mut self, password: &str, now: Instant) -> Result<Answer> {
        let secret = self.password(password, now)?;
        // ONE BOX THAT DOES NOT OPEN, OR THAT THE MODULE WILL NOT TAKE, DOES NOT KEEP THE VAULT LOCKED: a locked
        // vault could never drop it (that needs it unlocked), so every later unlock would stop at it. It is
        // dropped, the others are held, and the answer names it.
        let mut dropped = Vec::new();
        for (account, boxed) in &self.lock.boxes {
            let held = lock::open(&secret, account, &boxed.sealed).and_then(|roots| {
                let reply = self.module.ask(&Request {
                    method: method::ROOTS_HOLD.to_string(),
                    name: account.clone(),
                    text: roots.as_str().to_string(),
                    ..Request::default()
                })?;
                match reply.error {
                    Some(_) => {
                        bail!("the key roots of {account} were not taken by the vault's module")
                    }
                    None => Ok(()),
                }
            });
            if held.is_err() {
                dropped.push(account.clone());
            }
        }
        for account in &dropped {
            self.lock.boxes.remove(account);
        }
        self.lock.dropped = dropped;
        self.lock.open = true;
        self.lock.wrong = 0;
        self.lock.next_try = None;
        self.lock.used = now;
        Ok(Answer {
            bytes: psio::to_pssz(&self.status(now)),
            ..Answer::default()
        })
    }

    /// The first password of a home (by whoever asks first: the design's
    /// limit C), or another one in place of the one that opens the lock.
    fn set_password(&mut self, old: &str, new: &str, now: Instant) -> Result<Answer> {
        if let Some(unusable) = &self.lock.unusable {
            bail!("{unusable}");
        }
        let Some(file) = self.lock.file.clone() else {
            let made = LockFile::make(new, lock::IDLE, self.lock.cost)?;
            made.write(&self.home)?;
            self.lock.file = Some(made);
            self.lock.open = true;
            self.lock.used = now;
            return Ok(Answer::default());
        };
        if !self.lock.open {
            bail!("{}", lock::LOCKED);
        }
        let secret = self.password(old, now)?;
        let made = LockFile::make(new, file.idle, self.lock.cost)?;
        // Every box sealed again, to the new lock, before anything is changed.
        let mut sealed = Vec::new();
        for (account, boxed) in &self.lock.boxes {
            sealed.push((
                account.clone(),
                made.seal(
                    account,
                    lock::open(&secret, account, &boxed.sealed)?.as_str(),
                )?,
            ));
        }
        made.write(&self.home)?;
        for (account, bytes) in sealed {
            if let Some(boxed) = self.lock.boxes.get_mut(&account) {
                boxed.sealed = bytes;
            }
        }
        self.lock.file = Some(made);
        self.lock.wrong = 0;
        self.lock.used = now;
        Ok(Answer::default())
    }

    /// THE SIGN-IN'S HAND-OFF, the one thing a locked vault takes. The
    /// account's signing key goes to its file under its passphrase; its
    /// key roots are sealed to the lock's public key. LOCKED, it is taken
    /// only where it replaces nothing: the vault has no key file and no
    /// box for the account, or the signing key handed in IS the key on
    /// file. And locked, nothing of it stays in the module.
    fn take_in(&mut self, ask: &Ask) -> Result<Answer> {
        if let Some(unusable) = &self.lock.unusable {
            bail!("{unusable}");
        }
        let Some(file) = self.lock.file.clone() else {
            bail!("{}", lock::NO_PASSWORD)
        };
        let path = self.key_path(&ask.name)?;
        if ask.text.trim().is_empty() {
            bail!("no key to take in");
        }
        // The roots are read as the module reads them BEFORE anything is kept: what is not key roots is not boxed.
        psibase_vault::roots::Roots::handed(&ask.roots).map_err(|error| anyhow!("{error}"))?;
        let mut entropy = vec![0u8; 60];
        ring::rand::SecureRandom::fill(&ring::rand::SystemRandom::new(), &mut entropy)
            .map_err(|_| anyhow!("no randomness"))?;
        let request = |m: &str| Request {
            method: m.to_string(),
            name: ask.name.clone(),
            ..Request::default()
        };
        let sealed = self.module(Request {
            passphrase: ask.passphrase.clone(),
            text: ask.text.clone(),
            entropy,
            ..request(method::SEAL)
        });
        if !self.lock.open {
            // (The module keeps a key it sealed as unlocked: not while the vault is locked.)
            let _ = self.module.ask(&request(method::LOCK));
        }
        let sealed = sealed?;
        let on_file = match std::fs::read(&path) {
            Ok(bytes) => Some(
                self.module(Request {
                    file: bytes,
                    ..request(method::PUBLIC)
                })?
                .text,
            ),
            Err(_) => None,
        };
        let same = on_file.as_deref() == Some(sealed.text.as_str());
        if !self.lock.open
            && !same
            && (on_file.is_some() || self.lock.boxes.contains_key(&ask.name))
        {
            bail!("the vault is locked and holds another key for {}: replacing it needs the vault unlocked (`psicl vault unlock`, in a terminal). Nothing was taken in", ask.name);
        }
        let boxed = file.seal(&ask.name, &ask.roots)?;
        if on_file.is_some() && !same {
            // A key of that name from before is put aside: this one is the account's now.
            set_aside(&self.home, &ask.name)?;
        }
        write_private(&path, &sealed.file)?;
        self.lock.boxes.insert(
            ask.name.clone(),
            Boxed {
                sealed: boxed,
                taken_locked: (!self.lock.open).then(now_seconds),
            },
        );
        if self.lock.open {
            self.module(Request {
                text: ask.roots.clone(),
                ..request(method::ROOTS_HOLD)
            })?;
        }
        Ok(Answer {
            text: sealed.text,
            flag: self.lock.open,
            ..Answer::default()
        })
    }

    fn key_path(&self, name: &str) -> Result<PathBuf> {
        if name.is_empty()
            || !name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
        {
            bail!("a key's name is letters, digits, - and _: {name}");
        }
        Ok(self.home.path(format!("keys/{name}.key")))
    }

    fn file(&self, name: &str) -> Result<Vec<u8>> {
        std::fs::read(self.key_path(name)?)
            .with_context(|| format!("the vault has no key `{name}`"))
    }

    fn names(&self) -> Vec<String> {
        let mut names = Vec::new();
        if let Ok(entries) = std::fs::read_dir(self.home.path("keys")) {
            for entry in entries.flatten() {
                if let Some(name) = entry
                    .file_name()
                    .to_str()
                    .and_then(|n| n.strip_suffix(".key"))
                {
                    names.push(name.to_string());
                }
            }
        }
        names.sort();
        names
    }

    fn module(&mut self, request: Request) -> Result<Reply> {
        let reply = self.module.ask(&request)?;
        match reply.error {
            Some(error) => bail!("{error}"),
            None => Ok(reply),
        }
    }

    /// One request, at a time `now`. THE IDLE TIME RUNS FROM THE LAST
    /// SUCCESSFUL OPERATION WHILE UNLOCKED: a refused request, a request
    /// of a locked vault and a question about the lock itself (`status`)
    /// do not move it.
    fn handle_at(&mut self, mut ask: Ask, now: Instant) -> Result<Answer> {
        let answer = self.step(&ask, now);
        // What the request carried of a secret (a passphrase, the password, a key, the roots) is overwritten here.
        for text in [
            &mut ask.passphrase,
            &mut ask.text,
            &mut ask.roots,
            &mut ask.password,
        ] {
            crate::handoff::wipe(text);
        }
        answer
    }

    fn step(&mut self, ask: &Ask, now: Instant) -> Result<Answer> {
        // The table first: what is not in it is not an operation, whatever is written below.
        if !OPS.contains(&ask.op.as_str()) {
            bail!("the vault process has no such operation");
        }
        self.lock_if_idle(now);
        // LOCKED, THE GATE: what is not in the table of a locked vault's operations is refused here, with the one sentence.
        if !WHILE_LOCKED.contains(&ask.op.as_str()) {
            self.must_be_open()?;
        }
        // A KEY GOES OUT IN CLEAR ONLY WITH THE VAULT'S PASSWORD, GIVEN NOW: that the vault is unlocked is not enough.
        if ask.op == "export" {
            self.password(&ask.password, now)?;
        }
        let answer = match ask.op.as_str() {
            // (`served` ends the process on it, and writes this answer last.)
            "stop" => return Ok(Answer::default()),
            "status" => {
                return Ok(Answer {
                    bytes: psio::to_pssz(&self.status(now)),
                    ..Answer::default()
                })
            }
            "unlock_vault" => return self.unlock_vault(&ask.passphrase, now),
            "set_password" => return self.set_password(&ask.passphrase, &ask.text, now),
            "lock_now" => {
                self.lock_now();
                return Ok(Answer::default());
            }
            "take_in" => self.take_in(ask)?,
            "set_idle" => {
                let seconds: u64 = ask
                    .text
                    .trim()
                    .parse()
                    .map_err(|_| anyhow!("the idle time is a number of seconds"))?;
                if !(lock::IDLE_BOUNDS.0..=lock::IDLE_BOUNDS.1).contains(&seconds) {
                    bail!(
                        "the idle time is from {} seconds to {}",
                        lock::IDLE_BOUNDS.0,
                        lock::IDLE_BOUNDS.1
                    );
                }
                let Some(file) = &mut self.lock.file else {
                    bail!("{}", lock::NO_PASSWORD)
                };
                file.idle = seconds;
                file.write(&self.home)?;
                Answer::default()
            }
            "sealed_run" => {
                let said = self.sealed_run(ask)?;
                let answer = Answer {
                    bytes: psio::to_pssz(&said),
                    ..Answer::default()
                };
                // Safety: a run that did not happen is a refused request, answered in words a host reads. It does
                // not move the idle time.
                if !said.reason.is_empty() {
                    return Ok(answer);
                }
                answer
            }
            _ => self.unlocked(ask)?,
        };
        if self.lock.open {
            self.lock.used = now;
        }
        Ok(answer)
    }

    #[cfg(test)]
    fn handle(&mut self, ask: Ask) -> Result<Answer> {
        self.handle_at(ask, Instant::now())
    }

    /// Safety: a sealed module runs here, in an instance that ends with the call. The key is made in
    /// `vault.wasm` for the hash of the bytes that run, and no operation answers it ([`crate::sealed_run`]).
    fn sealed_run(&mut self, ask: &Ask) -> Result<crate::sealed_run::Said> {
        let mut runner = match self.runner.take() {
            Some(runner) => runner,
            None => crate::sealed_run::Runner::new()?,
        };
        let vault = |request: Request| self.module(request);
        let said = crate::sealed_run::answer(&mut runner, vault, &ask.name, &ask.bytes);
        self.runner = Some(runner);
        said
    }

    /// The operations of an UNLOCKED vault ([`Server::handle_at`] refused the rest).
    fn unlocked(&mut self, ask: &Ask) -> Result<Answer> {
        let request = |m: &str| Request {
            method: m.to_string(),
            name: ask.name.clone(),
            ..Request::default()
        };
        Ok(match ask.op.as_str() {
            "names" => Answer {
                names: self.names(),
                ..Answer::default()
            },
            "generate" | "import" => {
                let path = self.key_path(&ask.name)?;
                if ask.op == "import" && ask.text.trim().is_empty() {
                    bail!("no key to take in");
                }
                let mut entropy = vec![0u8; 60];
                ring::rand::SecureRandom::fill(&ring::rand::SystemRandom::new(), &mut entropy)
                    .map_err(|_| anyhow!("no randomness"))?;
                let reply = self.module(Request {
                    passphrase: ask.passphrase.clone(),
                    text: if ask.op == "import" {
                        ask.text.clone()
                    } else {
                        String::new()
                    },
                    entropy,
                    ..request(method::SEAL)
                })?;
                write_private(&path, &reply.file)?;
                Answer {
                    text: reply.text,
                    ..Answer::default()
                }
            }
            // A key is put aside, not destroyed: its file is renamed, so
            // that it is no longer a key of the vault under that name.
            "put_aside" => {
                let aside = set_aside(&self.home, &ask.name)?;
                // The account's key roots go with its key: forgotten, and their box with them.
                let _ = self.module.ask(&request(method::ROOTS_FORGET));
                self.lock.boxes.remove(&ask.name);
                Answer {
                    text: aside,
                    ..Answer::default()
                }
            }
            "has_roots" => Answer {
                flag: self.module(request(method::ROOTS_HELD))?.flag,
                ..Answer::default()
            },
            "app_decap" | "app_sign" | "app_pub" => {
                let method = match ask.op.as_str() {
                    "app_sign" => method::APP_SIGN,
                    "app_pub" => method::APP_PUB,
                    _ => method::APP_DECAP,
                };
                // THE APP IS AN ACCOUNT, and nothing else: a number that is no account's name is refused
                // before the module sees it. So no key is ever derived here for a label that is not an app
                // (the platform's reserved labels, `psibase/...`, have no number and can have none).
                let asked: psibase_vault::roots::Use =
                    psio::from_pssz(&ask.bytes).map_err(|_| {
                        anyhow!(
                            "{}: not a use of the key roots",
                            psibase_vault::roots::fault::BAD
                        )
                    })?;
                if !is_account(asked.app) {
                    bail!(
                        "{}: the app is not an account",
                        psibase_vault::roots::fault::BAD
                    );
                }
                Answer {
                    bytes: self
                        .module(Request {
                            bytes: ask.bytes.clone(),
                            ..request(method)
                        })?
                        .bytes,
                    ..Answer::default()
                }
            }
            // AN APP'S DATA, SEALED OR OPENED (`psibase_vault::sealing`): bytes in, bytes out. The key is made
            // in the module from what the sign-in handed over, used and wiped; NO OPERATION ANSWERS IT, the
            // app's secret or the vault secret, and `export` knows only signing keys' files.
            "app_seal" | "app_open" => {
                let open = ask.op == "app_open";
                let mut entropy = vec![0u8; if open { 0 } else { 12 }];
                ring::rand::SecureRandom::fill(&ring::rand::SystemRandom::new(), &mut entropy)
                    .map_err(|_| anyhow!("no randomness from the system"))?;
                Answer {
                    bytes: self
                        .module(Request {
                            bytes: ask.bytes.clone(),
                            entropy,
                            ..request(if open {
                                method::APP_OPEN
                            } else {
                                method::APP_SEAL
                            })
                        })?
                        .bytes,
                    ..Answer::default()
                }
            }
            // The file a key was put aside as is deleted: for a key whose
            // passphrase nobody has any more (`keep::sign_out`).
            "discard" => {
                discard_aside(&self.home, &ask.name, &ask.text)?;
                Answer::default()
            }
            // Whether a passphrase opens the key: the module opens the
            // file as it does to give a key out, and what it gives stays
            // here and is dropped. Nothing is unlocked, nothing is answered
            // but yes or no.
            "opens" => {
                let file = self.file(&ask.name)?;
                Answer {
                    flag: self
                        .module
                        .ask(&Request {
                            passphrase: ask.passphrase.clone(),
                            file,
                            ..request(method::EXPORT)
                        })
                        .is_ok_and(|reply| reply.error.is_none()),
                    ..Answer::default()
                }
            }
            // The key's file written again under another passphrase: opened
            // with the old one and sealed with the new one by the module,
            // and put in place whole (the old file stays until then).
            "rewrap" => {
                let path = self.key_path(&ask.name)?;
                if ask.text.is_empty() {
                    bail!("a passphrase to keep the key under is needed");
                }
                let file = self.file(&ask.name)?;
                let taken = self
                    .module(Request {
                        passphrase: ask.passphrase.clone(),
                        file,
                        ..request(method::EXPORT)
                    })?
                    .text;
                let mut entropy = vec![0u8; 60];
                ring::rand::SecureRandom::fill(&ring::rand::SystemRandom::new(), &mut entropy)
                    .map_err(|_| anyhow!("no randomness"))?;
                let reply = self.module(Request {
                    passphrase: ask.text.clone(),
                    text: taken,
                    entropy,
                    ..request(method::SEAL)
                })?;
                write_private(&path, &reply.file)?;
                Answer {
                    text: reply.text,
                    ..Answer::default()
                }
            }
            "unlock" => {
                let file = self.file(&ask.name)?;
                let reply = self.module(Request {
                    passphrase: ask.passphrase.clone(),
                    file,
                    ..request(method::OPEN)
                })?;
                Answer {
                    text: reply.text,
                    ..Answer::default()
                }
            }
            "export" => {
                let file = self.file(&ask.name)?;
                // `text`: the form to write it in (empty: as it was taken in).
                let reply = self.module(Request {
                    passphrase: ask.passphrase.clone(),
                    text: ask.text.clone(),
                    file,
                    ..request(method::EXPORT)
                })?;
                Answer {
                    text: reply.text,
                    ..Answer::default()
                }
            }
            "public" => {
                let file = self.file(&ask.name)?;
                Answer {
                    text: self
                        .module(Request {
                            file,
                            ..request(method::PUBLIC)
                        })?
                        .text,
                    ..Answer::default()
                }
            }
            "unlocked" => Answer {
                flag: self.module(request(method::UNLOCKED))?.flag,
                ..Answer::default()
            },
            "spki" => Answer {
                bytes: self.module(request(method::SPKI))?.bytes,
                ..Answer::default()
            },
            "sign" => Answer {
                bytes: self
                    .module(Request {
                        bytes: ask.bytes.clone(),
                        ..request(method::SIGN)
                    })?
                    .bytes,
                ..Answer::default()
            },
            _ => bail!("the vault process has no such operation"),
        })
    }
}

/// A key's name, as a file's: nothing that is a path.
fn key_name(name: &str) -> Result<&str> {
    if name.is_empty()
        || !name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    {
        bail!("a key's name is letters, digits, - and _: {name}");
    }
    Ok(name)
}

/// Puts the key `name` aside: `keys/<name>.key` is renamed to
/// `keys/<name>.aside-<this process's id>`, so that it is no key of the
/// vault under that name. The new file's name.
pub(crate) fn set_aside(home: &Home, name: &str) -> Result<String> {
    let aside = format!("{}.aside-{}", key_name(name)?, std::process::id());
    std::fs::rename(
        home.path(format!("keys/{name}.key")),
        home.path(format!("keys/{aside}")),
    )
    .with_context(|| format!("the vault has no key `{name}`"))?;
    Ok(aside)
}

/// Whether `name` is ONE PLAIN FILE NAME: not empty, and as a path one
/// member that is the whole of it (so no `/`, no `..`, no `.`, no root).
fn one_plain_file_name(name: &str) -> bool {
    let mut members = std::path::Path::new(name).components();
    matches!(
        (members.next(), members.next()),
        (Some(std::path::Component::Normal(member)), None) if member == std::ffi::OsStr::new(name)
    )
}

/// WHETHER `aside` NAMES A FILE THE KEY `name` IS PUT ASIDE AS: one plain
/// file name, and exactly `<name>.aside-<digits>`. ONE RULE, ASKED IN
/// BOTH PLACES: by the process before it deletes such a file
/// ([`discard_aside`]), and by the client before it makes a path of the
/// name a process answered ([`VaultClient::put_aside`]).
fn put_aside_as(name: &str, aside: &str) -> bool {
    one_plain_file_name(aside)
        && aside
            .strip_prefix(name)
            .and_then(|rest| rest.strip_prefix(".aside-"))
            .is_some_and(|digits| !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()))
}

/// Deletes the file the key `name` was put aside as: ONE file, in
/// `keys/`, whose name is exactly `<name>.aside-<digits>`
/// ([`put_aside_as`]) and which is a file itself (not a link, not a
/// directory). Never a key of the vault (`<name>.key`), never anything
/// outside `keys/`.
pub(crate) fn discard_aside(home: &Home, name: &str, aside: &str) -> Result<()> {
    if !put_aside_as(key_name(name)?, aside) {
        bail!("`{aside}` is not a file the key `{name}` was put aside as: nothing is deleted");
    }
    let path = home.path(format!("keys/{aside}"));
    let seen =
        std::fs::symlink_metadata(&path).with_context(|| format!("no {}", path.display()))?;
    if !seen.file_type().is_file() {
        bail!(
            "{} is not a file (a link, or a directory): not deleted",
            path.display()
        );
    }
    std::fs::remove_file(&path).with_context(|| format!("deleting {}", path.display()))
}

/// What ended the vault process's wait ([`woken`]).
enum Woke<C> {
    /// Somebody connected (or the accept failed: the answer says).
    Client(C),
    /// The moment the idle lock was due came.
    LockDue,
}

/// THE VAULT PROCESS WAITS FOR A CLIENT OR FOR THE MOMENT ITS IDLE LOCK IS
/// DUE, whichever comes first, AND FOR NOTHING ELSE. With nothing due (a
/// locked vault) only a client ends the wait. No clock is looked at in
/// between: a vault nobody talks to does not wake until its lock is due,
/// and a locked one not at all.
async fn woken<C>(client: impl std::future::Future<Output = C>, due: Option<Instant>) -> Woke<C> {
    let Some(due) = due else {
        return Woke::Client(client.await);
    };
    tokio::select! {
        client = client => Woke::Client(client),
        _ = tokio::time::sleep_until(due.into()) => Woke::LockDue,
    }
}

/// ONE TURN OF THE VAULT PROCESS: the next client. None: the idle time
/// was over first, and the vault is locked now.
async fn next_client<C>(
    server: &mut Server,
    client: impl std::future::Future<Output = C>,
) -> Option<C> {
    match woken(client, server.lock_due()).await {
        Woke::Client(client) => Some(client),
        Woke::LockDue => {
            server.lock_if_idle(Instant::now());
            None
        }
    }
}

/// The home's file for the one lock of a vault process ([`started`]). It
/// is for this alone: psicl never renames it and never removes it. (The
/// files psicl writes by a rename, `vault.pid` and `vault.lock`, would
/// not do: the name moves to another file then, and a lock on the file
/// of before covers nothing.)
const PROCESS_LOCK: &str = "vault.process.lock";

/// WHAT A VAULT PROCESS SAYS THAT IS NOT GIVEN ITS HOME'S LOCK BECAUSE
/// THE LOCK IS HELD ([`Start::Held`]), on its standard error, before it
/// ends with status 0. ONE LINE FOR EVERY ROAD THAT ENDS THERE. What
/// holds the lock is not known to this process, so the line says that
/// something else holds it, and what that may be: a vault process of the
/// home that runs (whether or not it answers at the socket), one that is
/// starting, one that is ending (it was told to stop, its socket's file
/// is gone, and it has not let the lock go yet), or a psicl that looks
/// at the lock at this moment ([`lock_looked_at`] holds a shared lock
/// for its look). It names no process: a number read from a file of the
/// home may be another process's by the time a person acts on it. It
/// tells the person to run the command again and, where that ends the
/// same way, which command says what answers at the home's socket.
///
/// A psicl that starts a vault process gives it nobody's standard error,
/// so whoever reads this is a person who runs `psicl vault serve` in a
/// terminal, where psicl's last words send them
/// ([`VaultClient::connect`]).
const LOCK_NOT_GIVEN: &str = "the home's lock (`vault.process.lock`) is held by something else, so this vault process ends. It may be a vault process of this home that runs, is starting or is ending, or a psicl looking at the lock this moment. Run the command again; if it ends the same way, `psicl vault status` says what answers at the home's socket";

/// What the start of a vault process came to ([`started`]).
enum Start {
    /// The home's lock was not given because something else holds it. It
    /// may be a vault process of the home that runs, is starting or is
    /// ending, or a psicl that looks at the lock at this moment
    /// ([`lock_looked_at`]). This one ends.
    Held,
    /// This process was given the lock, or the lock is not to be had,
    /// and a vault process answers at the home's socket (one of a psicl
    /// made before there was a lock; one of a home whose file system
    /// gives no locks). This one is not needed.
    Answered,
    /// This process is the home's, and nothing is at the socket's path.
    /// With it, the home's lock where it was given: it is held as long
    /// as this file is open, and the kernel drops it when its holder
    /// ends, however it ends.
    Mine(Option<std::fs::File>),
}

/// THE START OF A VAULT PROCESS, UP TO A SOCKET'S PATH THAT IS FREE TO
/// BIND: ONE STARTING-OR-RUNNING VAULT PROCESS A HOME.
///
/// The home's lock ([`PROCESS_LOCK`]; 0600, made where it is not there) is
/// asked for WITHOUT WAITING, before the look. Only its holder looks
/// whether another answers, removes what is at the socket's path, and
/// binds. So no process removes the socket's file of another that bound
/// it after this one looked; and a socket's file that a process left
/// when it was ended is removed by the next holder.
///
/// - HELD BY SOMETHING ELSE (it may be a vault process of the home that
///   runs, is starting or is ending, or a psicl that looks at the lock at
///   this moment): this one ends. It looks at nothing and removes
///   nothing.
/// - NOT TO BE HAD FOR ANOTHER REASON (the file cannot be opened; the
///   home's file system gives no locks): the start goes on with no lock,
///   by the look alone.
fn started(home: &Home) -> Result<Start> {
    let path = socket_path(home);
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    use std::os::unix::fs::OpenOptionsExt;
    let lock = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .mode(0o600)
        .open(home.path(PROCESS_LOCK));
    let held = match lock.map(|file| file.try_lock().map(|()| file)) {
        Ok(Ok(file)) => Some(file),
        Ok(Err(std::fs::TryLockError::WouldBlock)) => return Ok(Start::Held),
        Ok(Err(std::fs::TryLockError::Error(_))) | Err(_) => None,
    };
    // One vault for a home: if another answers, this one is not needed.
    if UnixStream::connect(&path).is_ok() {
        return Ok(Start::Answered);
    }
    let _ = std::fs::remove_file(&path);
    Ok(Start::Mine(held))
}

/// What a look at the home's lock came to ([`lock_looked_at`]).
#[derive(Debug, PartialEq, Eq)]
enum Look {
    /// The lock was not given because it is held.
    Held,
    /// The lock was given, or there is no such file.
    NotHeld,
    /// The file could not be opened for another reason than that there is
    /// none, or the lock was not given for another reason than that it is
    /// held: whether it is held is not known. With it, the failure in the
    /// system's words.
    NotKnown(String),
}

/// THE LOOK AT THE HOME'S LOCK, for a psicl that found nothing answering
/// at the home's socket ([`VaultClient::found`], [`VaultClient::stop`]).
/// It is made there and nowhere else.
///
/// The lock is asked for WITHOUT WAITING, AS A SHARED LOCK, and given
/// back at once. A start asks for the whole lock ([`started`]), and a
/// vault process holds that as long as it serves: it refuses a shared
/// lock, so the look says "held" of it. Two psicls that look at the same
/// moment are both given the shared lock, and neither says of the other
/// that the lock is held. THREE ANSWERS ([`look_of`]):
///
/// - not given because it is held: held;
/// - given, or no such file (a start makes it, and is given the lock):
///   not held. That is also found of a home whose vault process holds no
///   lock: one of a psicl made before there was a lock, or one whose
///   start was given none;
/// - ANY OTHER FAILURE of the open or of the ask: NOT KNOWN. A start goes
///   on there with no lock, so a vault process may live in such a home
///   and hold none. A psicl that says "not held" there says of that
///   process that it is not there.
///
/// THE FILE IS NEVER MADE HERE: a home that had no lock's file has none
/// after this. IT IS OPENED FOR READING AND FOR WRITING
/// ([`lock_opened_for_a_look`]): for reading, because a file system that
/// gives these locks as byte-range locks gives a shared one only on a
/// file that is open for reading; for writing, so that a folder at the
/// lock's name does not open.
///
/// (While this function has its shared lock, a vault process that starts
/// is not given the whole lock, and ends. A shared lock that STAYS, held
/// by something that is no look, is "not held" to this look and "held" to
/// every start.)
fn lock_looked_at(home: &Home) -> Look {
    look_of(lock_opened_for_a_look(home).map(|file| file.try_lock_shared()))
}

/// THE OPEN OF THE HOME'S LOCK FOR A LOOK ([`lock_looked_at`], which says
/// why it is for both): the file that is there, for reading and for
/// writing. It makes no file.
fn lock_opened_for_a_look(home: &Home) -> std::io::Result<std::fs::File> {
    std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(home.path(PROCESS_LOCK))
}

/// WHAT A LOOK COMES TO, FROM THE OUTCOME OF ITS OPEN AND OF ITS ASK
/// ([`lock_looked_at`], the one maker of `asked` from what the system
/// gave: the outer result is the open's, the inner one the ask's). FIVE
/// OUTCOMES, in four arms:
///
/// - opened, and the lock given: not held;
/// - opened, and the lock refused because it is held: held;
/// - not opened, because there is no such file: not held;
/// - not opened for another reason, OR OPENED AND THE LOCK REFUSED FOR
///   ANOTHER REASON THAN THAT IT IS HELD: not known, with the failure in
///   the system's words.
fn look_of(asked: std::io::Result<Result<(), std::fs::TryLockError>>) -> Look {
    match asked {
        Ok(Ok(())) => Look::NotHeld,
        Ok(Err(std::fs::TryLockError::WouldBlock)) => Look::Held,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Look::NotHeld,
        Ok(Err(std::fs::TryLockError::Error(error))) | Err(error) => {
            Look::NotKnown(error.to_string())
        }
    }
}

/// What a psicl finds that looks for its home's vault process and asks
/// nothing of it ([`VaultClient::found`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Found {
    /// The connect to the home's socket is taken: a process answers. The
    /// home's lock is not looked at.
    Answers,
    /// Nothing answers there, and the home's lock was given to the look
    /// or has no file ([`lock_looked_at`]): psicl says that no vault
    /// process runs. WHAT IS KNOWN IS THAT MUCH. A vault process that
    /// holds no lock (one of a psicl made before there was a lock, or one
    /// whose start was given none) and whose socket's file is gone is
    /// seen by neither the connect nor the look.
    Nothing,
    /// Nothing answers there, AND THE HOME'S LOCK IS HELD
    /// ([`lock_looked_at`]). What holds it was not reached.
    LockHeld,
    /// Nothing answers there, AND THE HOME'S LOCK COULD NOT BE LOOKED AT
    /// ([`lock_looked_at`]): the failure in the system's words. Whether
    /// a vault process lives in the home is not known.
    LockNotKnown(String),
}

/// The command that says the home's lock is held with nothing answering
/// ([`lock_held_said`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HeldAt {
    /// `psicl vault stop` (and `vault reset`, which stops first).
    Stop,
    /// `psicl vault lock`.
    Lock,
    /// `psicl vault status`.
    Status,
}

/// WHAT psicl SAYS WHERE NOTHING ANSWERS AT THE HOME'S SOCKET AND THE
/// HOME'S LOCK IS HELD: ONE BODY in the three commands that find it, each
/// with its own first words and its own last.
///
/// It says what psicl knows, and no more: the connect was not taken, and
/// the lock was not given. WHAT HOLDS THE LOCK IS NOT KNOWN, so the
/// sentence lists what it may be, names no process, and points at no
/// number in a file of the home: the file it names is the lock's. `vault
/// lock` adds what its not being done can mean: the person asked for a
/// lock, and a vault process that was not reached may hold a key open.
pub fn lock_held_said(at: HeldAt) -> String {
    let (lead, more, again) = match at {
        HeldAt::Stop => (
            "nothing was told to stop: nothing answers",
            "",
            "Do this again",
        ),
        HeldAt::Lock => (
            "nothing was told to lock: nothing answers",
            " A vault process that holds it may still hold a key open.",
            "Do this again",
        ),
        HeldAt::Status => ("no vault process answers", "", "Ask again"),
    };
    // ("of this psicl": a vault process of a psicl made before there was a lock asks for none, and serves.)
    format!(
        "{lead} at the home's socket, and the home's lock (`{PROCESS_LOCK}`) is held. Whatever holds it may be a vault process that is starting or ending, one that runs without its socket, or another program. While it is held no new vault process of this psicl can serve the home.{more} {again} in a moment; where it says the same, end the process that holds that file"
    )
}

/// WHAT psicl SAYS WHERE NOTHING ANSWERS AT THE HOME'S SOCKET AND THE
/// HOME'S LOCK COULD NOT BE LOOKED AT: ONE SENTENCE in the four commands
/// that find it. `vault stop`, `vault lock` and `vault reset` fail with
/// it, and `vault status` prints it.
///
/// THREE THINGS, AND NO MORE: the lock could not be looked at; the
/// failure as the system gave it (`error`), inside psicl's quotes; and
/// what follows of it, that whether a vault process holds a key open is
/// not known. It says of no process that it runs or that it does not, and
/// of no key that it is locked. It tells the person nothing to do: what
/// puts the failure right depends on the failure.
pub fn lock_not_known_said(error: &str) -> String {
    format!(
        "the home's lock (`{PROCESS_LOCK}`) could not be looked at ({}), so whether a vault process holds a key open is not known",
        quoted(error)
    )
}

/// `psicl vault serve`: the vault process. Runs until it is told to stop.
/// A vault nobody has asked anything for the idle time locks, and the
/// process goes on waiting.
pub async fn serve(home: Home) -> Result<()> {
    // This process holds keys in its memory: it writes no core file.
    crate::handoff::no_core_file()?;
    // (The home's lock is kept as long as this process serves: [`served`] lets it go, just before
    // the answer to a stop.)
    let held = match started(&home)? {
        Start::Held => {
            eprintln!("psicl: {LOCK_NOT_GIVEN}");
            return Ok(());
        }
        // (No words: no process holds the lock here, so the sentence above is not true of it; and something
        // answers, so no psicl is left without a vault.)
        Start::Answered => return Ok(()),
        Start::Mine(held) => held,
    };
    // (Before the socket is bound: where the module is refused, there is no socket and nothing was asked.)
    let module = Module::Wasm(Wasm::load()?);
    served(home, module, held).await
}

/// WHAT A VAULT PROCESS DOES ONCE THE HOME IS ITS OWN ([`started`]), TO ITS
/// END: it binds the home's socket, answers what psicl asks until it is
/// told to stop, and ends.
///
/// ITS END, IN THIS ORDER: the socket's file and `vault.pid` removed; the
/// keys and the module dropped; the listener closed; the home's lock let
/// go; AND ONLY THEN THE STOP'S ANSWER WRITTEN, and the connection it came
/// over closed. A psicl reads that answer as "the vault process ended"
/// ([`Stopped::Ended`]), and a command that follows it looks at the home
/// at once: where nothing answers, at the home's lock
/// ([`lock_looked_at`]). With the lock let go first, that look does not
/// find this process holding it. With the answer first it can, and the
/// command says that the lock is held, of a home whose process has just
/// been said to have ended.
///
/// `held`: what holds the home's lock, let go by its drop. From [`serve`]
/// that is the lock's file where the start was given it, and closing the
/// file gives the lock back. `module`: the vault's module, loaded before
/// the socket is bound.
async fn served<L>(home: Home, module: Module, held: L) -> Result<()> {
    let path = socket_path(&home);
    let listener = tokio::net::UnixListener::bind(&path)
        .with_context(|| format!("binding {}", path.display()))?;
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600))?;
    write_private(
        &home.path("vault.pid"),
        std::process::id().to_string().as_bytes(),
    )?;
    let me = unsafe { libc_getuid() };
    let mut server = Server::new(home, module, lock::COST, Instant::now());
    // (What the serving ends with: the connection a stop came over, and the stop's answer, NOT YET
    // WRITTEN.)
    let (mut stopping, answer) = 'asked: loop {
        // (Nobody asking: the wait ends at the moment the idle time is over, so that it locks a vault nobody talks to.)
        let stream = match next_client(&mut server, listener.accept()).await {
            None | Some(Err(_)) => continue,
            Some(Ok((stream, _))) => stream,
        };
        // The socket's file is the user's alone; the peer's user is checked too.
        match stream.peer_cred() {
            Ok(peer) if peer.uid() == me => {}
            Ok(peer) => {
                refusal_logged(&format!(
                    "a connection of another user (uid {}) was closed",
                    peer.uid()
                ));
                continue;
            }
            // (A peer that is gone before it is looked at, as whoever only tries whether the socket answers: no refusal.)
            Err(error) if error.kind() == std::io::ErrorKind::NotConnected => continue,
            Err(error) => {
                refusal_logged(&format!(
                    "a connection whose user could not be read was closed: {error}"
                ));
                continue;
            }
        }
        let mut stream = stream.into_std()?;
        // And the peer's PROGRAM is this psicl ([`peer_verdict`]: what that is worth on each system). The
        // weaker bar: it turns away a script that opens the socket itself, and not a program that runs
        // psicl, or one that took its place. The lock is the bar.
        match peer_is_this_program(&stream) {
            Ok(Peer::ThisProgram) => {}
            // (Not a refusal. Said once a connection, so that a log shows this was the path taken.)
            Ok(Peer::NotReadable(pid)) => crate::dev_log(&accepted_unread(pid)),
            Err(not) => {
                refusal_logged(&format!(
                    "a peer that is not this psicl was turned away: {}",
                    not.logged
                ));
                // (The peer is told which of the reasons, in that reason's one sentence, and no more.)
                let refused = Answer {
                    error: Some(not.reason.told().to_string()),
                    version: Some(VERSION),
                    ..Answer::default()
                };
                let _ = write_frame(&mut stream, &psio::to_pssz(&refused));
                continue;
            }
        }
        stream.set_nonblocking(false)?;
        stream.set_read_timeout(Some(Duration::from_secs(10)))?;
        // One connection, one or more requests, one at a time.
        while let Ok(mut frame) = read_frame(&mut stream) {
            let asked = psio::from_pssz::<Ask>(&frame);
            frame.fill(0);
            // (The operation's name, for the log of a refusal: never the account, a key or a password.)
            let op = match &asked {
                Ok(ask) if OPS.contains(&ask.op.as_str()) => ask.op.clone(),
                Ok(_) => "an operation that is none".to_string(),
                Err(_) => "what is not a request".to_string(),
            };
            let stop = matches!(&asked, Ok(ask) if ask.op == "stop");
            let answer = match asked {
                Ok(ask) => server
                    .handle_at(ask, Instant::now())
                    .unwrap_or_else(|error| Answer {
                        error: Some(format!("{error:#}")),
                        ..Answer::default()
                    }),
                Err(error) => Answer {
                    error: Some(format!("not a request: {error}")),
                    ..Answer::default()
                },
            };
            if let Some(why) = &answer.error {
                refusal_logged(&format!("{op} was refused: {why}"));
            }
            let answer = psio::to_pssz(&Answer {
                version: Some(VERSION),
                ..answer
            });
            // A STOP IS NOT ANSWERED HERE: its answer is the last thing this process does, below.
            if stop {
                break 'asked (stream, answer);
            }
            if write_frame(&mut stream, &answer).is_err() {
                break;
            }
        }
    };
    // THE END, IN ITS ORDER (above). The stop's answer is read only after this process has let go
    // of the socket and of the lock.
    let _ = std::fs::remove_file(&path);
    let _ = std::fs::remove_file(server.home.path("vault.pid"));
    drop(server);
    drop(listener);
    drop(held);
    let _ = write_frame(&mut stopping, &answer);
    Ok(())
}

extern "C" {
    #[link_name = "getuid"]
    fn libc_getuid() -> u32;
}

/// The program at the other end of a connection: its executable's path.
#[cfg(target_os = "macos")]
fn peer_program(stream: &UnixStream) -> PeerProgram {
    use std::os::fd::AsRawFd;
    let mut pid: libc::pid_t = 0;
    let mut len = std::mem::size_of::<libc::pid_t>() as libc::socklen_t;
    // SOL_LOCAL (0), LOCAL_PEERPID (2): the process that connected.
    if unsafe {
        libc::getsockopt(
            stream.as_raw_fd(),
            0,
            2,
            &mut pid as *mut _ as *mut libc::c_void,
            &mut len,
        )
    } != 0
    {
        return PeerProgram::Unknown(format!(
            "LOCAL_PEERPID: {}",
            std::io::Error::last_os_error()
        ));
    }
    let mut path = vec![0u8; 4096];
    let got = unsafe {
        libc::proc_pidpath(
            pid,
            path.as_mut_ptr() as *mut libc::c_void,
            path.len() as u32,
        )
    };
    if got > 0 {
        PeerProgram::Path(PathBuf::from(
            String::from_utf8_lossy(&path[..got as usize]).to_string(),
        ))
    } else {
        PeerProgram::Unknown(format!(
            "proc_pidpath of pid {pid}: {}",
            std::io::Error::last_os_error()
        ))
    }
}

#[cfg(target_os = "linux")]
fn peer_program(stream: &UnixStream) -> PeerProgram {
    use std::os::fd::AsRawFd;
    let mut cred: libc::ucred = unsafe { std::mem::zeroed() };
    let mut len = std::mem::size_of::<libc::ucred>() as libc::socklen_t;
    if unsafe {
        libc::getsockopt(
            stream.as_raw_fd(),
            libc::SOL_SOCKET,
            libc::SO_PEERCRED,
            &mut cred as *mut _ as *mut libc::c_void,
            &mut len,
        )
    } != 0
    {
        return PeerProgram::Unknown(format!("SO_PEERCRED: {}", std::io::Error::last_os_error()));
    }
    match std::fs::read_link(format!("/proc/{}/exe", cred.pid)) {
        Ok(path) => PeerProgram::Path(path),
        // THE KERNEL DOES NOT LET ONE PROCESS READ ANOTHER'S `/proc/<pid>/exe` WHERE IT MAY NOT PTRACE-READ IT
        // (proc(5): "permission to dereference or read this symbolic link is governed by a ptrace access mode
        // PTRACE_MODE_READ_FSCREDS check"; ptrace(2): the check is denied where the target's "dumpable"
        // attribute is not 1 and the caller has no CAP_SYS_PTRACE). The user is already known to be this
        // process's own (`peer_cred`, before this), so for a same-user peer EACCES says: it made itself
        // undumpable.
        Err(error) if error.kind() == std::io::ErrorKind::PermissionDenied => {
            PeerProgram::Undumpable(cred.pid)
        }
        Err(error) => PeerProgram::Unknown(format!("/proc/{}/exe: {error}", cred.pid)),
    }
}

#[cfg(not(any(target_os = "macos", target_os = "linux")))]
fn peer_program(_stream: &UnixStream) -> PeerProgram {
    PeerProgram::Unknown("this system has no way to say a peer's program".to_string())
}

/// What the system says of the program at the other end of a connection
/// whose USER is already known to be this process's own.
#[derive(Debug, Clone, PartialEq, Eq)]
enum PeerProgram {
    /// Its executable's path, as the system gives it.
    Path(PathBuf),
    /// LINUX ONLY: a same-user process whose program the kernel does not
    /// let this one read, because it made itself undumpable (its pid).
    #[cfg_attr(not(any(target_os = "linux", test)), allow(dead_code))]
    Undumpable(i32),
    /// It could not be said, and why.
    Unknown(String),
}

/// What Linux appends to the path of a running program whose file was
/// replaced or removed since it started (proc(5), `/proc/pid/exe`).
const DELETED: &str = " (deleted)";

/// Whether two paths are one program's: one file (links followed).
/// `linux`: a path may carry Linux's mark of a file that was replaced
/// since the program started, which is taken off; and where a path has
/// no file to follow to (the program's file was replaced: an older vault
/// process, or an older psicl, after an update), the paths as written
/// are compared, so that a vault process from before an update is still
/// told to stop by the psicl that replaced it. (On macOS the system
/// gives the path alone, and both files are there: nothing changed.)
fn same_file(a: &std::path::Path, b: &std::path::Path, linux: bool) -> bool {
    let unmarked =
        |path: &std::path::Path| match path.to_str().and_then(|text| text.strip_suffix(DELETED)) {
            Some(text) if linux => PathBuf::from(text),
            _ => path.to_path_buf(),
        };
    let (a, b) = (unmarked(a), unmarked(b));
    match (std::fs::canonicalize(&a), std::fs::canonicalize(&b)) {
        (Ok(a), Ok(b)) => a == b,
        _ => linux && a == b,
    }
}

/// WHETHER A PEER IS ANSWERED, from what the system said of its program;
/// or why not (for the log: a path and a pid, never anything of a key).
///
/// THE CLAIM, system by system. The peer's USER is this process's own
/// before this is asked, on both; the socket's file is the user's alone.
///
/// - macOS: the peer's program is THIS psicl's file (`LOCAL_PEERPID`,
///   `proc_pidpath`), or it is turned away.
/// - Linux: the same where the kernel lets the program be read. WHERE
///   THE PEER MADE ITSELF UNDUMPABLE IT IS ANSWERED WITHOUT THE PROGRAM
///   BEING KNOWN. psicl's own sign-in is such a peer, for good reason (it
///   holds an account's keys: `handoff::no_core_file`), and it goes on to
///   be the terminal's session, so every later call of that terminal is
///   one too; nothing an unprivileged process can read says which program
///   an undumpable process runs. So on Linux this check turns away a
///   script that opens the socket as it is, and NOT one that first makes
///   itself undumpable (one `prctl`). What holds there is the socket
///   file's mode, the peer's user, and the lock: a locked vault answers
///   nothing of a key to anybody, and `export` asks the password every
///   time. (terminal-binding-lock-review, A1: "accept a peer whose
///   program cannot be read for that reason and say so".)
///
/// `linux`: whether the undumpable case exists on this system.
fn peer_verdict(
    peer: &PeerProgram,
    me: Option<&std::path::Path>,
    linux: bool,
) -> std::result::Result<Peer, NotAnswered> {
    let not = |reason, logged| Err(NotAnswered { reason, logged });
    match (peer, me) {
        (PeerProgram::Undumpable(pid), _) if linux => Ok(Peer::NotReadable(*pid)),
        (PeerProgram::Undumpable(pid), _) => not(
            TurnedAway::PeerNotSaid,
            format!("pid {pid}: its program could not be read, and on this system that is no psicl's doing"),
        ),
        (PeerProgram::Unknown(why), _) => not(
            TurnedAway::PeerNotSaid,
            format!("its program could not be said ({why})"),
        ),
        (PeerProgram::Path(_), None) => not(
            TurnedAway::SelfNotSaid,
            "this process could not say its own program".to_string(),
        ),
        (PeerProgram::Path(peer), Some(me)) if same_file(peer, me, linux) => Ok(Peer::ThisProgram),
        (PeerProgram::Path(peer), Some(me)) => not(
            TurnedAway::AnotherFile,
            format!(
                "its program is {}, this vault's is {}",
                peer.display(),
                me.display()
            ),
        ),
    }
}

/// A peer that is not answered: the reason it is told ([`TurnedAway::told`]),
/// and what the log says of it (a path and a pid, never anything of a
/// key).
#[derive(Debug, Clone, PartialEq, Eq)]
struct NotAnswered {
    reason: TurnedAway,
    logged: String,
}

fn peer_is_this_program(stream: &UnixStream) -> std::result::Result<Peer, NotAnswered> {
    peer_verdict(
        &peer_program(stream),
        std::env::current_exe().ok().as_deref(),
        cfg!(target_os = "linux"),
    )
}

/// A peer that is answered: as what.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Peer {
    /// Its program is this psicl's.
    ThisProgram,
    /// LINUX ONLY: its program could not be read (its pid). Answered all
    /// the same ([`peer_verdict`]), and said in the log each time.
    NotReadable(i32),
}

/// The log's line for a peer answered without its program being known.
fn accepted_unread(pid: i32) -> String {
    format!("vault: accepted, program not readable (pid {pid}: a same-user process that made itself undumpable; its program is not verified)")
}

/// WHAT `psicl vault status` SAYS OF THE PEER CHECK where it is the
/// weaker one ([`peer_verdict`]), so that whoever looks at the vault's
/// state reads it there; None where the asking program is verified.
pub fn peer_check_note(linux: bool) -> Option<&'static str> {
    linux.then_some("on Linux the vault does not verify which program asks it: any program you run as this user can ask. What protects the keys is the lock")
}

/// A refusal of the vault process, said where a developer asked for
/// psicl's log (`PSICL_LOG`; the vault process has no terminal). WHAT IS
/// WRITTEN: which operation and why, as the asker was told. Never an
/// account's name, a key, a passphrase or a password: a refusal does not
/// repeat what it refused (the tests of each operation hold that).
fn refusal_logged(why: &str) {
    crate::dev_log(&format!("vault: {why}"));
}

// ---------------------------------------------------------------------
// psicl's side

pub use psibase::{to_sign, SignFor, ToSign};

/// What came of telling the vault process to stop. Six things, kept
/// apart: a process that runs on is never said to have ended, and one that
/// may run on is never said to be gone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Stopped {
    /// Nothing answers at the home's socket, and the home's lock was
    /// given to the look or has no file ([`lock_looked_at`]). What is
    /// known is that much ([`Found::Nothing`]).
    NoProcess,
    /// Nothing answers at the home's socket, AND THE HOME'S LOCK IS HELD
    /// ([`lock_looked_at`]): nothing was told to stop, and what holds the
    /// lock was not reached.
    LockHeld,
    /// Nothing answers at the home's socket, AND THE HOME'S LOCK COULD NOT
    /// BE LOOKED AT ([`lock_looked_at`]): the failure in the system's
    /// words. Nothing was told to stop, and whether a vault process lives
    /// in the home is not known.
    LockNotKnown(String),
    /// The process took the stop and answered it with no refusal: its
    /// keys are locked. That answer is the last thing a vault process
    /// does ([`served`]): it has let go of the socket and of the home's
    /// lock before it. (A vault process of a psicl made before the answer
    /// was written last answers first, and lets go after.)
    Ended,
    /// The process answered a refusal, in these words (`why`): it runs
    /// on, and holds what it held. `written`: whether the stop was
    /// written before the refusal was read. A process that was not
    /// written the stop did not refuse a stop.
    Refused { why: String, written: bool },
    /// The stop could not be written, nothing came back within the wait a
    /// request has, or what came back is nothing this psicl reads as an
    /// answer: whether the process ended is not known.
    NoAnswer,
}

impl Stopped {
    /// What `psicl vault stop` says of it. `Ok`: the line, where psicl
    /// found no vault process or the process answered the stop. `Err`:
    /// the failure, where one runs on or may; those words never say that
    /// it ended or that its keys are locked. `pid`: what the home's
    /// `vault.pid` names, where it can be read.
    pub fn said(&self, pid: Option<u32>) -> std::result::Result<&'static str, String> {
        match self {
            Stopped::NoProcess => Ok("no vault process runs"),
            // (No process number here, whatever `pid` is: the home's `vault.pid` says nothing of what
            // holds the lock.)
            Stopped::LockHeld => Err(lock_held_said(HeldAt::Stop)),
            Stopped::LockNotKnown(error) => Err(lock_not_known_said(error)),
            Stopped::Ended => Ok("the vault process ended: its keys are locked"),
            // WHAT IT DID. A turning away psicl knows whole is said as that, in psicl's words for its cause
            // and with what ends such a process ([`Known::turned`], [`Known::ends`]): `serve` turns a peer
            // away before it reads a frame, so it read no stop, written or not. Any other refusal is the
            // process's words, in quotes: psicl adds no cause to words it does not know, and names the one
            // way on that holds of every refusal, which is to end the process directly. THERE IT SAYS
            // "refused the stop" ONLY WHERE THE STOP WAS WRITTEN: a process that was not written it
            // answered a refusal before any stop reached it.
            Stopped::Refused { why, written } => {
                let runs = match pid {
                    Some(pid) => format!("it still runs (the process {pid})"),
                    None => "it still runs".to_string(),
                };
                let (it, ends) = match turning_away(why) {
                    Some(Turning::Known(known)) => (
                        format!("It {}", known.turned(" before it read the stop")),
                        known.ends(pid),
                    ),
                    Some(Turning::InWords(_)) | None if *written => (
                        format!("It refused the stop ({})", quoted(why)),
                        end_it_directly(pid),
                    ),
                    Some(Turning::InWords(_)) | None => (
                        format!(
                            "It answered a refusal before this psicl could send it the stop ({})",
                            quoted(why)
                        ),
                        end_it_directly(pid),
                    ),
                };
                Err(format!(
                    "the vault process did not end: {runs}, and its keys are as they were. {it}. {ends}. The keys' files stay"
                ))
            }
            Stopped::NoAnswer => Err(
                "the stop was not answered in a way this psicl can read: whether the vault process ended is not known. `psicl vault status` says whether one runs"
                    .to_string(),
            ),
        }
    }
}

/// A stop, said to a vault process over a connection that is open, and
/// what came of it.
///
/// THE ANSWER IS READ WHETHER OR NOT THE STOP WAS WRITTEN. A process that
/// turns this program away (`serve`: the peer is not its own program's
/// file) writes its refusal and closes without reading anything, sometimes
/// before the stop is written and sometimes after. The refusal is there to
/// be read both times, and it is what says that the process runs on. The
/// answer's version is not looked at: a process of another version is
/// ended by this too.
fn told_to_stop(stream: &mut (impl Read + Write)) -> Stopped {
    let written = write_frame(stream, &psio::to_pssz(&VaultClient::named("stop", ""))).is_ok();
    let Ok(frame) = read_frame(stream) else {
        return Stopped::NoAnswer;
    };
    match Answer::off_the_socket(&frame) {
        Ok(Answer {
            error: Some(why), ..
        }) => Stopped::Refused { why, written },
        Ok(_) if written => Stopped::Ended,
        _ => Stopped::NoAnswer,
    }
}

/// A request, said to a vault process over a connection that is open, and
/// the answer as the process gave it.
///
/// THE ANSWER IS READ WHETHER OR NOT THE REQUEST WAS WRITTEN, as a stop's
/// is ([`told_to_stop`]). A process that turns this program away writes
/// its refusal and closes without reading anything, sometimes before the
/// request is written and sometimes after: the refusal is there to be
/// read both times, and it is what psicl says ([`taken`]).
///
/// WHERE THE REQUEST WAS NOT WRITTEN, ONLY A REFUSAL IS AN ANSWER. What
/// else is read there answers nothing that was asked. That, and nothing
/// to read at all, is no answer: the failure is of what failed first.
///
/// WHETHER THE REQUEST WAS WRITTEN IS HANDED ON WITH THE ANSWER: what
/// psicl says of a refusal depends on it ([`taken`]). A process that was
/// not written the request has not done it.
fn asked_over(stream: &mut (impl Read + Write), ask: &Ask) -> Result<(Answer, bool)> {
    let written = write_frame(stream, &psio::to_pssz(ask));
    let frame = match read_frame(stream) {
        Ok(frame) => frame,
        Err(read) => return Err(unanswered(written.err().unwrap_or(read))),
    };
    match (Answer::off_the_socket(&frame), written) {
        (answer, Ok(())) => answer
            .map(|answer| (answer, true))
            .map_err(|e| anyhow!("the vault's answer: {e}")),
        (Ok(answer), Err(_)) if answer.error.is_some() => Ok((answer, false)),
        (_, Err(not_written)) => Err(unanswered(not_written)),
    }
}

/// A vault process answered the putting aside of the key `key` and named,
/// for the key's file, what no file of a key put aside is named
/// ([`VaultClient::put_aside`]). The failure is psicl's own sentence:
/// nothing of the answered name is in it, and it names no path, since
/// psicl made none. Of the key's file it says what psicl knows: that it
/// is where it was or where the process put it, and not which of the two;
/// and it names the command that lists the keys the vault has.
#[derive(Debug)]
pub struct NoAsideName {
    key: String,
}

impl std::fmt::Display for NoAsideName {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "the vault process answered that the key `{}` is put aside, and the file name it gave is not the name of a file put aside in the keys' folder: the key's file is where it was or where that process put it, and psicl does not know which (`psicl key list` names the keys the vault has)",
            self.key
        )
    }
}

impl std::error::Error for NoAsideName {}

/// How a vault process came to give a public key, as the failure of
/// [`PublicText::printed`] says it.
enum Gave {
    /// It was asked for the public key of a key.
    Asked,
    /// It answered that the key is made.
    Made,
    /// It answered that the key is taken in.
    TakenIn,
}

/// A PUBLIC KEY AS A VAULT PROCESS GAVE IT (PEM). It is another process's
/// text, and three commands print it (`psicl key generate`, `import` and
/// `public`). THE TEXT HAS ONE WAY OUT OF THIS TYPE,
/// [`PublicText::printed`], which gives it only where psicl prints such
/// text as it came: there is no public member, and nothing writes it. So
/// whoever prints it has asked that, and whoever only asks whether a key
/// is there (a sign-in; a change of passphrase) never has the text.
pub struct PublicText {
    text: String,
    /// The key it was given for, as this psicl named it to the process.
    key: String,
    gave: Gave,
}

impl PublicText {
    fn of(answer: Answer, key: &str, gave: Gave) -> PublicText {
        PublicText {
            text: answer.text,
            key: key.to_string(),
            gave,
        }
    }

    /// THE TEXT, WHERE psicl PRINTS IT AS IT CAME: where the rule for
    /// another process's text of more than one line ([`shown_in_lines`])
    /// changes nothing in it. A public key that the rule changes is no
    /// longer that key, so NOTHING OF IT IS PRINTED, and the failure says
    /// which of the two the rule does to it: it cuts it, or it makes a
    /// character of it a blank (the cut, where both hold). The public key
    /// a vault process of psicl's gives is PEM with a line feed at each
    /// line's end: the rule changes nothing in it.
    pub fn printed(&self) -> Result<&str> {
        if shown_in_lines(&self.text) == self.text {
            return Ok(&self.text);
        }
        let gave = match self.gave {
            Gave::Asked => format!("gave, for the public key of the key `{}`, text", self.key),
            Gave::Made => format!(
                "answered that the key `{}` is made, and gave for its public key text",
                self.key
            ),
            Gave::TakenIn => format!(
                "answered that the key `{}` is taken in, and gave for its public key text",
                self.key
            ),
        };
        let why = if self.text.chars().count() > MOST_SHOWN {
            format!("of more than {MOST_SHOWN} characters")
        } else {
            "with a character that psicl does not print (a control character other than a line feed, a separator of lines or of paragraphs, or a character that turns the direction of text)".to_string()
        };
        bail!("the vault process {gave} {why}: psicl prints nothing of it")
    }
}

/// THE TEXT AS A `&str`, IN A TEST BUILD ONLY. The unit tests of another
/// file read the text of a public key as a `&str`; the psicl a person
/// runs is built without this.
#[cfg(test)]
impl std::ops::Deref for PublicText {
    type Target = str;
    fn deref(&self) -> &str {
        &self.text
    }
}

/// The channel to the vault process. Every call is one request and its
/// answer; nothing of a key but its public half and signatures comes back
/// (and, to `export`, the key the user asked to take out).
#[derive(Clone)]
pub struct VaultClient {
    home: Home,
    /// A test's vault process, asked in this thread instead of over the socket: the answer is treated as the
    /// socket's is (its version, its refusal).
    #[cfg(test)]
    within: Option<std::sync::Arc<std::sync::Mutex<Server>>>,
}

impl VaultClient {
    pub fn new(home: &Home) -> VaultClient {
        VaultClient {
            home: home.clone(),
            #[cfg(test)]
            within: None,
        }
    }
    #[cfg(test)]
    fn within(home: &Home, server: Server) -> VaultClient {
        VaultClient {
            home: home.clone(),
            within: Some(std::sync::Arc::new(std::sync::Mutex::new(server))),
        }
    }
    /// A vault of a test's own on `home`, asked in this thread: the code
    /// the process runs (`psibase_vault::Vault`, no module file, no
    /// socket), opened with a first password and holding no key yet. For a
    /// test elsewhere in psicl that needs something really signed.
    #[cfg(test)]
    pub(crate) fn of_a_test(home: &Home) -> VaultClient {
        let mut server = Server::new(
            home.clone(),
            Module::Native(Box::default()),
            lock::TEST_COST,
            Instant::now(),
        );
        server
            .handle(Ask {
                op: "set_password".into(),
                text: "a test's own password".into(),
                ..Ask::default()
            })
            .expect("a new vault takes its first password");
        VaultClient::within(home, server)
    }

    fn connect(&self) -> Result<UnixStream> {
        let path = socket_path(&self.home);
        if let Ok(stream) = UnixStream::connect(&path) {
            return Ok(stream);
        }
        // Not running: start it, as its own process, and wait for its
        // socket. It is no terminal's, as the broker process is none's
        // (`brokerd::own_session`): a session of its own, nothing of the
        // terminal's as its input or output. The psicl that starts it is
        // only the first to need a key: closing that terminal, or its
        // Ctrl-C, does not end the vault and lock the keys under every
        // other psicl of the home.
        // (A test's own program is no psicl: it starts no vault process.)
        if cfg!(test) {
            bail!("no vault process runs");
        }
        let exe = std::env::current_exe()?;
        let mut command = std::process::Command::new(exe);
        command
            .args(["vault", "serve"])
            .env("PSICL_HOME", &self.home.0)
            .env_remove("PSICL_PASSPHRASE")
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null());
        crate::brokerd::own_session(&mut command);
        command.spawn().context("starting the vault process")?;
        for _ in 0..100 {
            std::thread::sleep(Duration::from_millis(50));
            if let Ok(stream) = UnixStream::connect(&path) {
                return Ok(stream);
            }
        }
        // WHY, where it is the module: the process says it to nobody (nothing of a terminal is its output), so
        // the module is looked at here as the process looks at it, and what refuses it is said. WHAT RUNS OF
        // THE MODULE IN THIS LOOK is what runs of it in the process before it is refused (`Wasm::of`): its
        // start function, if it has one, and `form`. A module has no import, so that code can only compute;
        // nothing bounds how long it computes, here as in the process (no fuel and no epoch is set for it).
        // Its `alloc` and `call` are not run: nothing is asked of a module loaded for this.
        let module = match Wasm::found() {
            Ok((_, module)) => module,
            Err(why) => bail!("the vault process did not start: {why:#}"),
        };
        // THE MODULE IS RIGHT, AND THE LOOK TOOK ITS TIME: a process that is slow to load the same module may
        // have opened its socket meanwhile. So the socket is tried ONCE more: one connect, nothing waited for.
        if let Ok(stream) = UnixStream::connect(&path) {
            return Ok(stream);
        }
        // WHAT IS KNOWN where nothing answers still, and no more: this psicl started the process and waited
        // for its socket, and the module, the file just read, is this psicl's. Whether the process ended is
        // not known (it may be slower still), so that is not said. AND THE NEXT STEP: asked again, a process
        // that was only slow answers; `psicl vault serve` in a terminal is the process with its words in
        // view, and one that ends says why there.
        bail!(
            "nothing answers at {}: this psicl started the vault process and waited for its socket, and the vault's module ({}) is this psicl's. Do this again: a vault process that was only slow is reached then. Where nothing answers again, `psicl vault serve` in a terminal says why it ends",
            path.display(),
            module.display()
        )
    }

    /// One request to the vault process and its answer, as the process
    /// gave it, with whether the request was written ([`asked_over`]).
    fn answered(&self, ask: Ask) -> Result<(Answer, bool)> {
        #[cfg(test)]
        if let Some(server) = &self.within {
            let mut server = server.lock().unwrap();
            let answer = server.handle(ask).unwrap_or_else(|error| Answer {
                error: Some(format!("{error:#}")),
                ..Answer::default()
            });
            let answer = Answer {
                version: Some(VERSION),
                ..answer
            };
            return Ok((answer, true));
        }
        let mut stream = self.connect()?;
        stream.set_read_timeout(Some(ANSWER_WAIT))?;
        // (The first unlock after a start derives the lock's key: scrypt, a second or so.)
        asked_over(&mut stream, &ask)
    }

    fn ask(&self, ask: Ask) -> Result<Answer> {
        // (The request is written before the answer is read, which is where the process's number comes.
        // Whether it was written comes with the answer; whether the process read it is told by what it
        // answered, and only its refusal is looked at for that: `taken`. `stop`, which does not come this
        // way and does not look at the number of its answer, is how a process that answers this psicl ends.)
        let (answer, written) = self.answered(ask)?;
        taken(answer, written, || self.pid())
    }

    fn named(op: &str, name: &str) -> Ask {
        Ask {
            op: op.to_string(),
            name: name.to_string(),
            ..Ask::default()
        }
    }

    /// The names of the keys the vault has. THEY ARE ANOTHER PROCESS'S
    /// WORDS, and psicl prints them (`psicl key list`; the list of the
    /// sign-in screen): each is handed on as psicl prints such words
    /// ([`shown`]).
    pub fn names(&self) -> Result<Vec<String>> {
        let answer = self.ask(Self::named("names", ""))?;
        Ok(answer.names.iter().map(|name| shown(name)).collect())
    }
    /// Makes a key. Its public key (PEM), as the process gave it.
    pub fn generate(&self, name: &str, passphrase: &str) -> Result<PublicText> {
        self.ask(Ask {
            passphrase: passphrase.to_string(),
            ..Self::named("generate", name)
        })
        .map(|answer| PublicText::of(answer, name, Gave::Made))
    }
    /// Takes in a key (the text of a PEM key file). Its public key, as the
    /// process gave it.
    pub fn import(&self, name: &str, key: &str, passphrase: &str) -> Result<PublicText> {
        self.ask(Ask {
            passphrase: passphrase.to_string(),
            text: key.to_string(),
            ..Self::named("import", name)
        })
        .map(|answer| PublicText::of(answer, name, Gave::TakenIn))
    }
    /// Gives a key out: as the text that was taken in (`form` empty), or
    /// as `pem` or `wif`. `password`: the VAULT's, asked of the person for
    /// this export (the vault process refuses without it, unlocked or not).
    ///
    /// THE KEY'S TEXT IS HANDED ON AS THE PROCESS GAVE IT, and
    /// `psicl key export` prints it so: nothing in it is made a blank and
    /// nothing is cut, since what would come of that is no longer the key.
    pub fn export(
        &self,
        name: &str,
        passphrase: &str,
        form: &str,
        password: &str,
    ) -> Result<String> {
        Ok(self
            .ask(Ask {
                passphrase: passphrase.to_string(),
                text: form.to_string(),
                password: password.to_string(),
                ..Self::named("export", name)
            })?
            .text)
    }
    /// Puts a key under another passphrase: `old` opens it, `new` is the
    /// one from now on.
    pub fn rewrap(&self, name: &str, old: &str, new: &str) -> Result<()> {
        self.ask(Ask {
            passphrase: old.to_string(),
            text: new.to_string(),
            ..Self::named("rewrap", name)
        })
        .map(|_| ())
    }
    /// Takes a key out of the vault's list (its file is kept, renamed).
    /// Where the file is now: in the home's `keys`, under the name the
    /// process answered. THAT NAME IS ANOTHER PROCESS'S WORDS, and a
    /// sign-out prints the path made of it. It is bounded as psicl prints
    /// such words ([`shown`]), AND TAKEN ONLY WHERE IT NAMES A FILE THIS
    /// KEY IS PUT ASIDE AS, by the rule the process itself keeps
    /// ([`put_aside_as`]): psicl names a person only a file in the home's
    /// `keys` folder. Of any other answer no path is made and nothing is
    /// printed, and the hand-over fails in psicl's own words
    /// ([`NoAsideName`]).
    pub fn put_aside(&self, name: &str) -> Result<PathBuf> {
        let answer = self.ask(Self::named("put_aside", name))?;
        let aside = shown(&answer.text);
        if !put_aside_as(name, &aside) {
            return Err(NoAsideName {
                key: name.to_string(),
            }
            .into());
        }
        Ok(self.home.path("keys").join(aside))
    }
    /// Whether a passphrase opens a key. Nothing is unlocked by asking.
    pub fn opens(&self, name: &str, passphrase: &str) -> bool {
        self.ask(Ask {
            passphrase: passphrase.to_string(),
            ..Self::named("opens", name)
        })
        .is_ok_and(|answer| answer.flag)
    }
    /// Deletes the file a key was put aside as ([`VaultClient::put_aside`]).
    pub fn discard(&self, name: &str, aside: &std::path::Path) -> Result<()> {
        let file = aside
            .file_name()
            .map(|file| file.to_string_lossy().to_string())
            .unwrap_or_default();
        self.ask(Ask {
            text: file,
            ..Self::named("discard", name)
        })
        .map(|_| ())
    }
    /// THE SIGN-IN'S HAND-OFF: the account's signing key (`key`, kept in
    /// its file under `passphrase`) and its key roots (`handed`:
    /// `psibase_vault::roots::Handed`, JSON; held in the vault process's
    /// memory until it ends, written nowhere). The one thing a LOCKED
    /// vault takes, and then only where it replaces nothing. Whether the
    /// vault is unlocked, so that the keys can be used now.
    pub fn take_in(&self, name: &str, key: &str, passphrase: &str, handed: &str) -> Result<bool> {
        Ok(self
            .ask(Ask {
                passphrase: passphrase.to_string(),
                text: key.to_string(),
                roots: handed.to_string(),
                ..Self::named("take_in", name)
            })?
            .flag)
    }

    // THE LOCK, for whoever shows it (a settings view) or asks for the password.

    /// A STATUS AS THE CLIENT HANDS IT ON. THE ACCOUNTS IT NAMES ARE
    /// ANOTHER PROCESS'S WORDS, and psicl prints them (`psicl vault
    /// status`; an unlock; the sign-in screen): each is handed on as
    /// psicl prints such words ([`shown`]), HERE, once for whoever reads
    /// a status. How many it names is as the process answered.
    fn status_of(answer: Answer) -> Result<Status> {
        let mut status: Status =
            psio::from_pssz(&answer.bytes).map_err(|e| anyhow!("the vault's answer: {e}"))?;
        for taken in &mut status.taken {
            taken.account = shown(&taken.account);
        }
        for account in &mut status.dropped {
            *account = shown(account);
        }
        Ok(status)
    }
    /// What the vault process says of its lock (it is started if none runs: locked).
    pub fn status(&self) -> Result<Status> {
        self.ask(Self::named("status", ""))
            .and_then(Self::status_of)
    }
    /// Unlocks the vault with its password. The status after it: `taken`
    /// names what was taken in while it was locked, to be SHOWN.
    pub fn unlock_vault(&self, password: &str) -> Result<Status> {
        self.ask(Ask {
            passphrase: password.to_string(),
            ..Self::named("unlock_vault", "")
        })
        .and_then(Self::status_of)
    }
    /// Locks it now.
    pub fn lock_now(&self) -> Result<()> {
        self.ask(Self::named("lock_now", "")).map(|_| ())
    }
    /// The first password of this home (`old` empty), or another in place
    /// of `old` (the vault unlocked).
    pub fn set_password(&self, old: &str, new: &str) -> Result<()> {
        self.ask(Ask {
            passphrase: old.to_string(),
            text: new.to_string(),
            ..Self::named("set_password", "")
        })
        .map(|_| ())
    }
    /// The idle time after which it locks (the vault unlocked).
    pub fn set_idle(&self, seconds: u64) -> Result<()> {
        self.ask(Ask {
            text: seconds.to_string(),
            ..Self::named("set_idle", "")
        })
        .map(|_| ())
    }
    /// Drops the lock of this home and every sealed box (the vault process
    /// is ended): for a password nobody has. The keys' files stay.
    ///
    /// Only where no process is left. One that runs on holds the lock's
    /// key and its sealed boxes, and goes on answering under the password
    /// this drops: there it fails in words and removes nothing.
    pub fn reset(&self) -> Result<()> {
        if let Err(why) = self.stop().said(self.pid()) {
            bail!("nothing was dropped, and the vault's password is as it was: {why}");
        }
        match std::fs::remove_file(self.home.path("vault.lock")) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(error).context("removing vault.lock"),
        }
    }
    /// The account's key in ONE app, used: each box's secret (`sign`
    /// false) or each digest's signature. Only for what the broker
    /// handed out (`psibase_broker::Broker::app_keys`).
    pub fn app_keys(
        &self,
        name: &str,
        sign: bool,
        asked: &psibase_vault::roots::Use,
    ) -> Result<Vec<Vec<u8>>> {
        let answer = self.ask(Ask {
            bytes: psio::to_pssz(asked),
            ..Self::named(if sign { "app_sign" } else { "app_decap" }, name)
        })?;
        psio::from_pssz(&answer.bytes).map_err(|e| anyhow!("the vault's answer: {e}"))
    }
    /// A PUBLIC key of the account's in one app (its plain key under a
    /// label, 33 bytes; its extended key, 65). Only for what the broker
    /// handed out.
    pub fn app_public(&self, name: &str, asked: &psibase_vault::roots::Use) -> Result<Vec<u8>> {
        Ok(self
            .ask(Ask {
                bytes: psio::to_pssz(asked),
                ..Self::named("app_pub", name)
            })?
            .bytes)
    }
    /// An app's data of the account, sealed or opened by the vault: ONLY
    /// for what the broker made (`psibase_broker::broker::AppSealCall`: a call it
    /// handed out, or the shell's own for the dock's app). The app is
    /// the call's, never a caller's word. Bytes come back; no key does.
    pub fn app_sealed(&self, call: &psibase_broker::broker::AppSealCall) -> Result<Vec<u8>> {
        Ok(self
            .ask(Ask {
                bytes: psio::to_pssz(&psibase_vault::sealing::Sealing {
                    app: call.app.clone(),
                    name: call.name.clone(),
                    data: call.data.clone(),
                }),
                ..Self::named(if call.open { "app_open" } else { "app_seal" }, &call.user)
            })?
            .bytes)
    }
    /// Safety: ONLY for a call the broker handed out (`sealed_run`,
    /// `sealed_run_shared`). The app in `asked` is that call's stamp,
    /// never a plugin's word. Sealed records and the module's result come
    /// back, or why not; no key does.
    pub fn sealed_run(
        &self,
        name: &str,
        asked: &crate::sealed_run::Asked,
    ) -> Result<crate::sealed_run::Said> {
        let answer = self.ask(Ask {
            bytes: psio::to_pssz(asked),
            ..Self::named("sealed_run", name)
        })?;
        psio::from_pssz(&answer.bytes).map_err(|e| anyhow!("the vault's answer: {e}"))
    }
    /// A key's public key (PEM), as the process gave it.
    pub fn public_key(&self, name: &str) -> Result<PublicText> {
        self.ask(Self::named("public", name))
            .map(|answer| PublicText::of(answer, name, Gave::Asked))
    }
    /// Makes a key usable for signing for as long as the vault process lives.
    pub fn unlock(&self, name: &str, passphrase: &str) -> Result<()> {
        self.ask(Ask {
            passphrase: passphrase.to_string(),
            ..Self::named("unlock", name)
        })
        .map(|_| ())
    }
    pub fn is_unlocked(&self, name: &str) -> bool {
        self.ask(Self::named("unlocked", name))
            .map_or(false, |a| a.flag)
    }
    /// The unlocked key's public key (DER): what a transaction's claim holds.
    pub fn spki(&self, name: &str) -> Result<Vec<u8>> {
        Ok(self.ask(Self::named("spki", name))?.bytes)
    }
    /// The signature of the 32 bytes it is given, as they are: for a
    /// transaction, its [`ToSign::signed_hash`].
    pub fn sign_digest(&self, name: &str, digest: &[u8]) -> Result<Vec<u8>> {
        Ok(self
            .ask(Ask {
                bytes: digest.to_vec(),
                ..Self::named("sign", name)
            })?
            .bytes)
    }
    /// Tells the vault process to stop, if one runs, and says what came of
    /// it: only a process that answered the stop has ended.
    pub fn stop(&self) -> Stopped {
        match UnixStream::connect(socket_path(&self.home)) {
            Ok(mut stream) => {
                // The stop's answer is waited for as every request's is: a process that takes the stop
                // and neither answers nor closes does not keep this psicl. (A wait that cannot be set is
                // no failure of the stop: the answer is read all the same.)
                let _ = stream.set_read_timeout(Some(ANSWER_WAIT));
                told_to_stop(&mut stream)
            }
            Err(_) => match lock_looked_at(&self.home) {
                Look::Held => Stopped::LockHeld,
                Look::NotHeld => Stopped::NoProcess,
                Look::NotKnown(error) => Stopped::LockNotKnown(error),
            },
        }
    }
    /// The pid the home's vault process wrote (`vault.pid`), where it can
    /// be read.
    pub fn pid(&self) -> Option<u32> {
        std::fs::read_to_string(self.home.path("vault.pid"))
            .ok()?
            .trim()
            .parse()
            .ok()
    }
    /// What is found of the home's vault process, with nothing asked of
    /// it. The home's lock is looked at only where the connect is not
    /// taken.
    pub fn found(&self) -> Found {
        match UnixStream::connect(socket_path(&self.home)) {
            Ok(_) => Found::Answers,
            Err(_) => match lock_looked_at(&self.home) {
                Look::Held => Found::LockHeld,
                Look::NotHeld => Found::Nothing,
                Look::NotKnown(error) => Found::LockNotKnown(error),
            },
        }
    }

    /// A transaction with this key's claim, as it is signed for `sign_for`
    /// ([`to_sign`]): what the vault is asked to sign is its `signed_hash`.
    /// The key's claim is the FIRST; claims the transaction came with
    /// (evidence) follow it in their order, and are part of what is signed.
    ///
    /// THE CHECKER THE CLAIM NAMES is taken HERE, out of `read` (the
    /// account's record and the network's key checkers, as the node gave
    /// them just now), by the key the vault holds: the one the record holds
    /// beside that key; for a key no record holds, the code the default
    /// checker account of the key's type holds now
    /// ([`crate::checker::ForClaim::claim_checker`]). No caller names a
    /// checker; where the node's answers give none for the key, nothing is
    /// made to sign. WHERE THE CHECKER WAS TAKEN FROM is said in psicl's
    /// own log, a line for each claim made here: the place of the record,
    /// or that no record holds the key ([`crate::checker::TakenFrom`]: it
    /// has no key and no checker to say).
    pub fn prepare(
        &self,
        name: &str,
        mut transaction: psibase::Transaction,
        sign_for: &SignFor,
        read: &crate::checker::ForClaim,
    ) -> Result<ToSign> {
        let spki = self.spki(name)?;
        let (checker, from) = read.claim_checker(&spki)?;
        crate::dev_log(&from.to_string());
        transaction.claims.insert(0, checker.claim(spki));
        Ok(to_sign(transaction, sign_for)?)
    }

    /// The signed transaction, packed: for the node.
    pub fn assemble(packed: Vec<u8>, signature: Vec<u8>) -> Vec<u8> {
        Self::assemble_with(packed, signature, Vec::new())
    }

    /// The same, with the proofs of the claims that follow the key's (in
    /// the claims' order): the signature is the first proof, as the key's
    /// claim is the first claim.
    pub fn assemble_with(packed: Vec<u8>, signature: Vec<u8>, proofs: Vec<Vec<u8>>) -> Vec<u8> {
        let mut all = vec![signature];
        all.extend(proofs);
        psibase::signed_transaction(packed, all)
    }
}

/// Whether an app ID could be an account. Every wire ID has diagnostic
/// text, including arithmetic codes with no name and an empty primary
/// with a subaccount. Only a tagged hash may lack a primary spelling.
fn is_account(number: u64) -> bool {
    let primary = psibase::AccountNumber::new(number).base();
    primary.is_hashed() || psibase::is_account_name(&primary.to_string())
}

#[cfg(test)]
pub(crate) mod tests {
    use psibase_vault::{method, Request, Vault};
    use ring::{aead, pbkdf2, rand::SecureRandom};
    use std::num::NonZeroU32;

    #[test]
    fn an_app_id_must_have_a_named_or_hashed_primary() {
        let hashed = psibase::account!("0ff1ciai+255");
        assert!(hashed.is_hashed());
        assert!(super::is_account(hashed.value));
        assert!(super::is_account(psibase::account!("alice+255").value));
        for raw in [0u64, 1, 255, 256, 0x0917_8f00_0000_0107, (1 << 63) - 1] {
            let text = psibase::AccountNumber::new(raw).to_string();
            assert_eq!(
                psibase::AccountNumber::from_exact(&text).unwrap().value,
                raw
            );
            assert!(!super::is_account(raw), "{text}");
        }
    }

    /// A key file as psicl wrote it before the vault was a module of its
    /// own (ring: PBKDF2-HMAC-SHA256, AES-256-GCM, the name authenticated)
    /// opens in the module, and signs.
    #[test]
    fn a_key_file_made_before_the_vault_was_a_module_opens_in_it() {
        let mut maker = Vault::new();
        let made = maker.handle(&Request {
            method: method::SEAL.into(),
            name: "old".into(),
            passphrase: "x".into(),
            entropy: vec![3; 60],
            ..Request::default()
        });
        let text = maker
            .handle(&Request {
                method: method::EXPORT.into(),
                name: "old".into(),
                passphrase: "x".into(),
                file: made.file,
                ..Request::default()
            })
            .text;
        // The old writer.
        let random = ring::rand::SystemRandom::new();
        let (mut salt, mut nonce) = ([0u8; 16], [0u8; 12]);
        random.fill(&mut salt).unwrap();
        random.fill(&mut nonce).unwrap();
        let mut key = [0u8; 32];
        pbkdf2::derive(
            pbkdf2::PBKDF2_HMAC_SHA256,
            NonZeroU32::new(200_000).unwrap(),
            &salt,
            b"correct horse",
            &mut key,
        );
        let sealing =
            aead::LessSafeKey::new(aead::UnboundKey::new(&aead::AES_256_GCM, &key).unwrap());
        let mut data = text.as_bytes().to_vec();
        sealing
            .seal_in_place_append_tag(
                aead::Nonce::assume_unique_for_key(nonce),
                aead::Aad::from(b"alice"),
                &mut data,
            )
            .unwrap();
        let hex = |bytes: &[u8]| bytes.iter().map(|b| format!("{b:02x}")).collect::<String>();
        let file = serde_json::json!({
            "public_key": made.text, "kdf": "pbkdf2-hmac-sha256/aes-256-gcm", "iterations": 200_000,
            "salt": hex(&salt), "nonce": hex(&nonce), "ciphertext": hex(&data),
        });
        let mut vault = Vault::new();
        let opened = vault.handle(&Request {
            method: method::OPEN.into(),
            name: "alice".into(),
            passphrase: "correct horse".into(),
            file: serde_json::to_vec(&file).unwrap(),
            ..Request::default()
        });
        assert_eq!((opened.error, opened.text), (None, made.text));
        let signed = vault.handle(&Request {
            method: method::SIGN.into(),
            name: "alice".into(),
            bytes: vec![1; 32],
            ..Request::default()
        });
        assert_eq!(signed.bytes.len(), 64);
    }

    #[test]
    fn a_key_put_aside_is_one_renamed_file_and_only_such_a_file_is_ever_deleted() {
        use super::{discard_aside, set_aside};
        use crate::config::Home;
        let dir = std::env::temp_dir().join(format!("psicl-vault-aside-{}", std::process::id()));
        let elsewhere = dir.join("elsewhere");
        made_with_keys(&dir);
        std::fs::create_dir(&elsewhere).unwrap();
        let home = Home(dir.clone());
        let keys = |name: &str| dir.join("keys").join(name);
        for file in ["alice.key", "bob.key"] {
            std::fs::write(keys(file), "sealed").unwrap();
        }
        std::fs::write(elsewhere.join("precious"), "not the vault's").unwrap();
        let list = || {
            std::fs::read_dir(dir.join("keys"))
                .unwrap()
                .map(|entry| entry.unwrap().file_name().to_string_lossy().to_string())
                .collect::<std::collections::BTreeSet<String>>()
        };
        let set = |names: &[&str]| {
            names
                .iter()
                .map(|name| name.to_string())
                .collect::<std::collections::BTreeSet<String>>()
        };
        // Put aside: renamed, under a name that is no key's; the file's content is as it was.
        let aside = set_aside(&home, "alice").unwrap();
        assert_eq!(aside, format!("alice.aside-{}", std::process::id()));
        assert_eq!(list(), set(&[&aside, "bob.key"]));
        assert_eq!(std::fs::read_to_string(keys(&aside)).unwrap(), "sealed");
        assert!(
            set_aside(&home, "alice").is_err(),
            "there is no such key any more"
        );
        assert!(
            set_aside(&home, "../elsewhere/precious").is_err() && set_aside(&home, "").is_err()
        );
        // Nothing but a file this key was put aside as is deleted: not a key of the vault, not another
        // key's file, not a path, not a link, not a directory.
        std::os::unix::fs::symlink(elsewhere.join("precious"), keys("alice.aside-7")).unwrap();
        std::fs::create_dir(keys("alice.aside-8")).unwrap();
        for (name, file) in [
            ("bob", "bob.key"),
            ("alice", "bob.key"),
            ("bob", aside.as_str()),
            ("alice", "alice.aside-"),
            ("alice", "alice.aside-1x"),
            ("alice", "alice.aside-1/../bob.key"),
            ("alice", "../elsewhere/precious"),
            ("alice", "alice.aside-7"),
            ("alice", "alice.aside-8"),
            ("alice", "alice.aside-9"),
            ("../elsewhere", "precious"),
            ("", ".aside-1"),
        ] {
            assert!(discard_aside(&home, name, file).is_err(), "{name} {file}");
        }
        assert_eq!(
            list(),
            set(&["alice.aside-7", "alice.aside-8", &aside, "bob.key"])
        );
        assert_eq!(
            std::fs::read_to_string(elsewhere.join("precious")).unwrap(),
            "not the vault's"
        );
        // The one file: deleted; a second time there is none.
        discard_aside(&home, "alice", &aside).unwrap();
        assert_eq!(list(), set(&["alice.aside-7", "alice.aside-8", "bob.key"]));
        assert!(discard_aside(&home, "alice", &aside).is_err());
        // (The test's own directory, file by file: nothing is removed by a tree.)
        let _ = std::fs::remove_file(keys("alice.aside-7"));
        let _ = std::fs::remove_dir(keys("alice.aside-8"));
        let _ = std::fs::remove_file(keys("bob.key"));
        let _ = std::fs::remove_file(elsewhere.join("precious"));
        for made in [dir.join("keys"), elsewhere, dir] {
            let _ = std::fs::remove_dir(made);
        }
    }

    /// What must never be on a disk or in an answer, for alice in notes-x: the text the page hands over, and
    /// by name each private thing the roots and the master make. (`enc` is returned for sealing to.)
    fn root_secrets() -> (String, Vec<(&'static str, Vec<u8>)>, psibase_app_keys::Xprv) {
        use psibase_app_keys as keys;
        let chain = [0xc4u8; 32];
        let account = psibase::AccountNumber::from_exact("alice").unwrap().value;
        let enc = keys::root_private(&[1; 32], &chain, account, keys::KIND_ENC).unwrap();
        let sig = keys::root_private(&[1; 32], &chain, account, keys::KIND_SIG).unwrap();
        let hex = |bytes: &[u8]| bytes.iter().map(|b| format!("{b:02x}")).collect::<String>();
        let master = keys::Master::derive(&[1; 32], &chain, account, 0).unwrap();
        let handed = format!(
            r#"{{"chain":"{}","account":"{account}","secret":"{}"}}"#,
            hex(&chain),
            hex(&[1; 32])
        );
        let app = psibase::AccountNumber::from_exact("notes-x").unwrap().value;
        let (extension, first) = (
            master.extension(app).unwrap(),
            master.first_contact().unwrap(),
        );
        let extended = extension.extended("room").unwrap();
        // (A root's CHAIN CODE is half of its PUBLIC root, which `hold_roots` answers: not among these.)
        let secrets = vec![
            ("the enc root's private key", enc.key.to_vec()),
            ("the sig root's private key", sig.key.to_vec()),
            (
                "the app's private key under the enc root",
                keys::app_private(&enc, app).unwrap().to_vec(),
            ),
            (
                "the app's private key under the sig root",
                keys::app_private(&sig, app).unwrap().to_vec(),
            ),
            ("the master", master.bytes().to_vec()),
            ("the app's extension", extension.bytes().to_vec()),
            (
                "the app's plain private key",
                extension.plain("enc").unwrap().to_vec(),
            ),
            ("the app's extended private key", extended.key.to_vec()),
            (
                "a child's private key",
                keys::child_private(&extended, 5).unwrap().to_vec(),
            ),
            ("the first-contact private key", first.key.to_vec()),
            (
                "the app's first-contact private key",
                keys::child_private(&first, app).unwrap().to_vec(),
            ),
            ("the vault secret", vec![1; 32]),
            ("the app's secret", app_secret(1, account, app).to_vec()),
            (
                "the app's settings key",
                settings_key(1, account, app).to_vec(),
            ),
        ];
        (handed, secrets, enc)
    }

    /// Vault derive.ts `K`, written out here: HMAC-SHA-256(key, u32le(1) || kind || chain || account || app).
    fn k(key: &[u8], kind: u8, account: u64, app: u64) -> [u8; 32] {
        let mut text = 1u32.to_le_bytes().to_vec();
        text.push(kind);
        text.extend_from_slice(&[0xc4; 32]);
        text.extend_from_slice(&account.to_le_bytes());
        text.extend_from_slice(&app.to_le_bytes());
        let key = ring::hmac::Key::new(ring::hmac::HMAC_SHA256, key);
        ring::hmac::sign(&key, &text).as_ref().try_into().unwrap()
    }
    /// The app's secret under the vault secret `[p; 32]`, and its settings key.
    fn app_secret(p: u8, account: u64, app: u64) -> [u8; 32] {
        k(&[p; 32], 4, account, app)
    }
    fn settings_key(p: u8, account: u64, app: u64) -> [u8; 32] {
        k(&app_secret(p, account, app), 6, account, app)
    }

    /// A signing key as a sign-in hands one over (a PKCS #8 PEM document).
    pub(crate) fn signing_key(seed: u8) -> String {
        use p256::pkcs8::EncodePrivateKey;
        p256::SecretKey::from_slice(&[seed; 32])
            .unwrap()
            .to_pkcs8_pem(p256::pkcs8::LineEnding::LF)
            .unwrap()
            .to_string()
    }

    const PASSWORD: &str = "the vault's password";

    /// A vault process on `dir` as it starts (locked), and the same with its first password set: unlocked.
    fn started(dir: &std::path::Path) -> super::Server {
        super::Server::new(
            crate::config::Home(dir.to_path_buf()),
            super::Module::Native(Box::default()),
            crate::lock::TEST_COST,
            std::time::Instant::now(),
        )
    }
    fn opened(dir: &std::path::Path) -> super::Server {
        let mut server = started(dir);
        server
            .handle(super::Ask {
                op: "set_password".into(),
                text: PASSWORD.into(),
                ..super::Ask::default()
            })
            .unwrap();
        server
    }

    /// (A test's own directory, file by file: nothing is removed by a tree.)
    fn tidy(dir: &std::path::Path) {
        let mut left = std::collections::BTreeMap::new();
        files_under(dir, dir, &mut left);
        for name in left.keys() {
            let _ = std::fs::remove_file(dir.join(name));
        }
        for made in [dir.join("keys"), dir.to_path_buf()] {
            let _ = std::fs::remove_dir(made);
        }
    }

    /// Whether `said` holds `secret`: as its bytes, or as hex of either case.
    fn holds(said: &[u8], secret: &[u8]) -> bool {
        let has = |what: &[u8]| said.windows(what.len()).any(|w| w == what);
        let hex = secret
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>();
        has(secret) || has(hex.as_bytes()) || has(hex.to_uppercase().as_bytes())
    }

    /// THE EXPORT RULE (packages/user/KeyRoots/APP-KEYS-DESIGN.md, section 3), as far as a test can hold it:
    /// with the two roots and the master held, EVERY operation in the table [`super::OPS`] is asked (a name
    /// in the table that this test has no request for fails it), with requests that succeed and requests
    /// that are refused, and everything of every answer, THE REFUSALS' TEXTS among it, is searched for each
    /// private thing the roots and the master make.
    ///
    /// FAULTS THIS CATCHES (each was planted with the operations unchanged, seen to fail here, and taken out):
    /// `take_in` answering the record it was given; a refusal of `take_in` or of `import` that repeats
    /// its input; an operation that answers only a flag (`has_roots`) carrying the held master; `app_pub`
    /// answering a private key; an operation added to `handle` and not to the table (it is refused), and
    /// one added to the table and not asked here.
    /// WHAT IT DOES NOT SHOW: that no operation EXISTS for giving a root out. That is read, in the table and
    /// in `handle`, which answers nothing outside the table.
    #[test]
    fn no_answer_of_the_vault_process_carries_a_private_key_of_the_roots_or_of_the_master() {
        use super::{Ask, OPS};
        use psibase_app_keys as keys;
        use psibase_vault::roots::{key, Item, Use};
        let dir = std::env::temp_dir().join(format!("psicl-vault-export-{}", std::process::id()));
        made_with_keys(&dir);
        let (handed, mut secrets, enc) = root_secrets();
        let app = psibase::AccountNumber::from_exact("notes-x").unwrap().value;
        // A sealed module of notes-x, and the key of what it seals for alice (Vault sealed/records.ts
        // `sealedRunKey`, written out here): HMAC-SHA-256(P, u32le(1) || 15 || chain || account || app || hash).
        let (sealed_module, its_hash) =
            crate::sealed_run::tests::named(&crate::sealed_run::kit::Shape::default());
        let account = psibase::AccountNumber::from_exact("alice").unwrap().value;
        let run_key = {
            let mut text = 1u32.to_le_bytes().to_vec();
            text.push(15);
            text.extend_from_slice(&[0xc4; 32]);
            text.extend_from_slice(&account.to_le_bytes());
            text.extend_from_slice(&app.to_le_bytes());
            text.extend_from_slice(&its_hash);
            let key = ring::hmac::Key::new(ring::hmac::HMAC_SHA256, &[1; 32]);
            ring::hmac::sign(&key, &text).as_ref().to_vec()
        };
        secrets.push(("a sealed module's run key", run_key));
        let sealed_run = |name: &str, method: &str| Ask {
            op: "sealed_run".into(),
            name: name.into(),
            bytes: psio::to_pssz(&crate::sealed_run::Asked {
                app: "notes-x".into(),
                ..crate::sealed_run::tests::asked(&sealed_module, method, &[], b"what is sealed")
            }),
            ..Ask::default()
        };
        let with_key = |kind: u8, label: &str, child: u64, value: &[u8]| {
            psio::to_pssz(&Use {
                app,
                items: vec![Item {
                    value: value.to_vec(),
                    context: b"note/1".to_vec(),
                }],
                kind,
                label: label.into(),
                child,
                ..Use::default()
            })
        };
        let public = |kind: u8, label: &str| {
            psio::to_pssz(&Use {
                app,
                kind,
                label: label.into(),
                ..Use::default()
            })
        };
        let named = |op: &str| Ask {
            op: op.to_string(),
            name: "alice".to_string(),
            ..Ask::default()
        };
        let scope = keys::Scope {
            chain_id: [0xc4; 32],
            account: psibase::AccountNumber::from_exact("alice").unwrap().value,
            app,
        };
        let sealed = keys::seal_to(
            &keys::app_public(&enc.public().unwrap(), app).unwrap(),
            &scope,
            b"note/1",
            b"hello",
            &[5; 32],
        )
        .unwrap();
        let (eph, _) = keys::split_sealed(&sealed).unwrap();

        let mut server = started(&dir);
        let taken = |roots: String| Ask {
            passphrase: "correct horse".into(),
            text: signing_key(7),
            roots,
            ..named("take_in")
        };
        // (op's request, whether it is to be answered: a refusal is searched as an answer is.)
        let asks = vec![
            (
                Ask {
                    text: PASSWORD.into(),
                    ..named("set_password")
                },
                true,
            ),
            (taken(handed.clone()), true),
            (
                Ask {
                    name: "made".into(),
                    passphrase: "correct horse".into(),
                    ..named("generate")
                },
                true,
            ),
            // Refused, each with the real vault secret whole in what was given.
            (taken(handed.replace("{", r#"{"extra":1,"#)), false),
            (
                taken(handed.replace(r#""secret":""#, r#""secret":"00"#)),
                false,
            ),
            // (What the sign-in's version 2 handed beside it: a root. Not this version's, with the secret whole in it.)
            (
                taken(handed.replace(
                    r#""secret""#,
                    &format!(r#""enc":"{}","secret""#, "11".repeat(64)),
                )),
                false,
            ),
            (
                taken(handed.replace(r#""account":""#, r#""account":"x"#)),
                false,
            ),
            // The roots' text where the signing key belongs, and the roots given under a name that is none.
            (
                Ask {
                    passphrase: "correct horse".into(),
                    text: handed.clone(),
                    roots: handed.clone(),
                    ..named("take_in")
                },
                false,
            ),
            (
                Ask {
                    name: "../alice".into(),
                    ..taken(handed.clone())
                },
                false,
            ),
            (named("status"), true),
            (
                Ask {
                    text: "60".into(),
                    ..named("set_idle")
                },
                true,
            ),
            (
                Ask {
                    text: handed.clone(),
                    bytes: handed.clone().into_bytes(),
                    ..named("../alice")
                },
                false,
            ),
            // The roots' text given where a signing key is taken in.
            (
                Ask {
                    name: "other".into(),
                    passphrase: "correct horse".into(),
                    text: handed.clone(),
                    ..named("import")
                },
                false,
            ),
            (named("has_roots"), true),
            // A sealed module run for her: what it seals; a run that is refused in words (no such method);
            // one for an account whose secret is not held.
            (sealed_run("alice", "wrap"), true),
            (sealed_run("alice", "Wrap"), true),
            (sealed_run("bob", "wrap"), false),
            (named("names"), true),
            (
                Ask {
                    bytes: with_key(key::ROOT, "", 0, &eph),
                    ..named("app_decap")
                },
                true,
            ),
            (
                Ask {
                    bytes: with_key(key::ROOT, "", 0, &[7; 32]),
                    ..named("app_sign")
                },
                true,
            ),
            // Each kind of key an app can name, from the master: a box's secret, or a public key.
            (
                Ask {
                    bytes: with_key(key::PLAIN, "enc", 0, &eph),
                    ..named("app_decap")
                },
                true,
            ),
            (
                Ask {
                    bytes: with_key(key::CHILD, "room", 5, &eph),
                    ..named("app_decap")
                },
                true,
            ),
            (
                Ask {
                    bytes: with_key(key::FIRST_CONTACT, "", 0, &eph),
                    ..named("app_decap")
                },
                true,
            ),
            (
                Ask {
                    bytes: public(key::PLAIN, "enc"),
                    ..named("app_pub")
                },
                true,
            ),
            (
                Ask {
                    bytes: public(key::EXTENDED, "room"),
                    ..named("app_pub")
                },
                true,
            ),
            // An app's data sealed (answered: sealed bytes), and what is refused of it: what was never
            // sealed, and the handed text where a sealing belongs.
            (
                Ask {
                    bytes: sealing("notes-x", "settings", b"alice's settings"),
                    ..named("app_seal")
                },
                true,
            ),
            (
                Ask {
                    bytes: sealing("notes-x", "settings", b"never sealed"),
                    ..named("app_open")
                },
                false,
            ),
            (
                Ask {
                    bytes: handed.clone().into_bytes(),
                    ..named("app_seal")
                },
                false,
            ),
            // What is refused of the roots: a key of the master's that would sign, a key boxes are not sealed
            // to, a public key that is none, an app that is no account, and what is no request at all.
            (
                Ask {
                    bytes: with_key(key::PLAIN, "enc", 0, &[7; 32]),
                    ..named("app_sign")
                },
                false,
            ),
            (
                Ask {
                    bytes: with_key(key::EXTENDED, "room", 0, &eph),
                    ..named("app_decap")
                },
                false,
            ),
            (
                Ask {
                    bytes: public(key::FIRST_CONTACT, ""),
                    ..named("app_pub")
                },
                false,
            ),
            (
                Ask {
                    bytes: psio::to_pssz(&Use {
                        app: 0,
                        items: vec![Item {
                            value: eph.to_vec(),
                            context: b"note/1".to_vec(),
                        }],
                        ..Use::default()
                    }),
                    ..named("app_decap")
                },
                false,
            ),
            (
                Ask {
                    bytes: handed.clone().into_bytes(),
                    ..named("app_decap")
                },
                false,
            ),
            (
                Ask {
                    passphrase: "correct horse".into(),
                    ..named("opens")
                },
                true,
            ),
            (
                Ask {
                    passphrase: "correct horse".into(),
                    text: "another".into(),
                    ..named("rewrap")
                },
                true,
            ),
            (
                Ask {
                    passphrase: "another".into(),
                    ..named("unlock")
                },
                true,
            ),
            (
                Ask {
                    passphrase: "another".into(),
                    password: PASSWORD.into(),
                    ..named("export")
                },
                true,
            ),
            (named("public"), true),
            (named("unlocked"), true),
            (named("spki"), true),
            (
                Ask {
                    bytes: vec![9; 32],
                    ..named("sign")
                },
                true,
            ),
            (
                Ask {
                    text: "alice.aside-0".into(),
                    ..named("discard")
                },
                false,
            ),
            (named("stop"), true),
            // LOCKED, with the roots in their box: what is refused, what is said of the lock, a wrong password, the
            // roots handed in again over the same key, and the unlock.
            (named("lock_now"), true),
            (
                Ask {
                    bytes: with_key(key::PLAIN, "enc", 0, &eph),
                    ..named("app_decap")
                },
                false,
            ),
            (named("status"), true),
            (
                Ask {
                    passphrase: handed.clone(),
                    ..named("unlock_vault")
                },
                false,
            ),
            (taken(handed.clone()), true),
            (
                Ask {
                    passphrase: PASSWORD.into(),
                    ..named("unlock_vault")
                },
                true,
            ),
            (
                Ask {
                    passphrase: PASSWORD.into(),
                    text: "another password".into(),
                    ..named("set_password")
                },
                true,
            ),
            (
                Ask {
                    bytes: with_key(key::PLAIN, "enc", 0, &eph),
                    ..named("app_decap")
                },
                true,
            ),
            // (Last: it forgets the roots.)
            (named("put_aside"), true),
        ];
        let mut asked = std::collections::BTreeSet::new();
        for (ask, answered) in asks {
            let op = ask.op.clone();
            asked.insert(op.clone());
            let (mut said, ok) = match server.handle(ask) {
                Ok(answer) => {
                    let mut said = answer.bytes.clone();
                    said.extend_from_slice(answer.text.as_bytes());
                    said.extend(answer.names.iter().flat_map(|name| name.bytes()));
                    (said, true)
                }
                Err(error) => (format!("{error:#} {error:?}").into_bytes(), false),
            };
            assert_eq!(ok, answered, "{op}: {}", String::from_utf8_lossy(&said));
            said.push(b' ');
            for (what, secret) in &secrets {
                assert!(
                    !holds(&said, secret),
                    "{op} ({}) carries {what}",
                    if ok { "answered" } else { "refused" }
                );
            }
        }
        // The table and this test are of the same operations: none in the table is unasked, and what is not
        // in the table (`../alice` above) was refused.
        asked.remove("../alice");
        assert_eq!(asked.into_iter().collect::<Vec<_>>(), {
            let mut all = OPS.iter().map(|op| op.to_string()).collect::<Vec<_>>();
            all.sort();
            all
        });
        // And what the process itself holds of the roots, whatever its state: boxes, in which nothing of them is readable.
        for (account, boxed) in &server.lock.boxes {
            for (what, secret) in &secrets {
                assert!(
                    !holds(&boxed.sealed, secret),
                    "the box of {account} holds {what}"
                );
            }
        }
        tidy(&dir);
    }

    /// Every file under `dir`, by its path from there.
    fn files_under(
        dir: &std::path::Path,
        from: &std::path::Path,
        found: &mut std::collections::BTreeMap<String, Vec<u8>>,
    ) {
        for entry in std::fs::read_dir(dir).unwrap().flatten() {
            let path = entry.path();
            if path.is_dir() {
                files_under(&path, from, found);
            } else {
                found.insert(
                    path.strip_prefix(from)
                        .unwrap()
                        .to_string_lossy()
                        .to_string(),
                    std::fs::read(&path).unwrap(),
                );
            }
        }
    }

    /// FAULT THIS CATCHES (planted, seen to fail here, taken out): `take_in` also writing what it was
    /// handed of the roots to a file of the home.
    #[test]
    fn the_accounts_key_roots_are_in_the_vault_processs_memory_and_in_no_file_of_the_home() {
        use super::Ask;
        use psibase_app_keys as keys;
        use psibase_vault::roots::{fault, Item, Use};
        let dir = std::env::temp_dir().join(format!("psicl-vault-roots-{}", std::process::id()));
        made_with_keys(&dir);
        let (handed, secrets, enc) = root_secrets();
        let app = psibase::AccountNumber::from_exact("notes-x").unwrap().value;
        let named = |op: &str| Ask {
            op: op.to_string(),
            name: "alice".to_string(),
            ..Ask::default()
        };
        // A box sealed to alice's key in notes-x, by somebody who has her public root.
        let scope = keys::Scope {
            chain_id: [0xc4; 32],
            account: psibase::AccountNumber::from_exact("alice").unwrap().value,
            app,
        };
        let sealed = keys::seal_to(
            &keys::app_public(&enc.public().unwrap(), app).unwrap(),
            &scope,
            b"note/1",
            b"hello",
            &[5; 32],
        )
        .unwrap();
        let (eph, _) = keys::split_sealed(&sealed).unwrap();
        let asked = psio::to_pssz(&Use {
            app,
            expected: vec![],
            items: vec![Item {
                value: eph.to_vec(),
                context: b"note/1".to_vec(),
            }],
            ..Use::default()
        });

        // The sign-in through the browser, as `signin.rs` does it: the key under its passphrase and the roots, in one.
        let mut server = opened(&dir);
        assert!(!server.handle(named("has_roots")).unwrap().flag);
        assert!(
            server
                .handle(Ask {
                    passphrase: "correct horse".into(),
                    text: signing_key(7),
                    roots: handed.clone(),
                    ..named("take_in")
                })
                .unwrap()
                .flag
        );
        assert!(server.handle(named("has_roots")).unwrap().flag);
        // They are used.
        let said: Vec<Vec<u8>> = psio::from_pssz(
            &server
                .handle(Ask {
                    bytes: asked.clone(),
                    ..named("app_decap")
                })
                .unwrap()
                .bytes,
        )
        .unwrap();
        assert_eq!(said.len(), 1);
        // Every tagged hash is a canonical number, including subaccount 255.
        // This check cannot tell whether the corresponding account exists.
        for app in [1 << 63, u64::MAX - 0xff, u64::MAX] {
            assert!(super::is_account(app), "{app}");
        }
        // Both operations reject the null account, a subaccount with no
        // primary, and noncanonical arithmetic codes before deriving keys.
        for app in [0u64, 1, 255, 256, (1 << 63) - 1] {
            assert!(!super::is_account(app), "{app}");
            let bytes = psio::to_pssz(&Use {
                app,
                expected: vec![],
                items: vec![Item {
                    value: eph.to_vec(),
                    context: b"note/1".to_vec(),
                }],
                ..Use::default()
            });
            for op in ["app_decap", "app_sign"] {
                let refused = server
                    .handle(Ask {
                        bytes: bytes.clone(),
                        ..named(op)
                    })
                    .err()
                    .map(|error| format!("{error:#}"))
                    .unwrap();
                assert!(
                    refused.starts_with(fault::BAD) && refused.contains("not an account"),
                    "{op} {app}: {refused}"
                );
            }
        }
        assert!(psibase::AccountNumber::from_exact("psibase/coordinator").is_err());
        // The master's keys are used too, and a refused hand-over is tried: none of it may reach a file.
        let plain = psio::to_pssz(&Use {
            app,
            items: vec![Item {
                value: eph.to_vec(),
                context: b"note/1".to_vec(),
            }],
            kind: psibase_vault::roots::key::PLAIN,
            label: "enc".into(),
            ..Use::default()
        });
        server
            .handle(Ask {
                bytes: plain,
                ..named("app_decap")
            })
            .unwrap();
        assert!(server
            .handle(Ask {
                name: "other".into(),
                passphrase: "correct horse".into(),
                text: handed.clone(),
                ..named("import")
            })
            .is_err());
        // The key under another passphrase, unlocked, exported: none of it writes roots.
        server
            .handle(Ask {
                passphrase: "correct horse".into(),
                text: "another".into(),
                ..named("rewrap")
            })
            .unwrap();
        server
            .handle(Ask {
                passphrase: "another".into(),
                ..named("unlock")
            })
            .unwrap();
        server
            .handle(Ask {
                passphrase: "another".into(),
                password: PASSWORD.into(),
                ..named("export")
            })
            .unwrap();

        // The vault locked and unlocked again, its password changed: the boxes are sealed anew, in memory.
        server.handle(named("lock_now")).unwrap();
        server
            .handle(Ask {
                passphrase: PASSWORD.into(),
                ..named("unlock_vault")
            })
            .unwrap();
        server
            .handle(Ask {
                passphrase: PASSWORD.into(),
                text: "another password".into(),
                ..named("set_password")
            })
            .unwrap();

        // THE HOME: the account's signing key and the lock (which holds nothing secret); and no file holds a
        // private key of the roots or of the master, as bytes or as hex of either case, nor the text that was
        // handed over.
        let mut found = std::collections::BTreeMap::new();
        files_under(&dir, &dir, &mut found);
        assert_eq!(
            found.keys().map(String::as_str).collect::<Vec<_>>(),
            ["keys/alice.key", "vault.lock"]
        );
        let has = |bytes: &[u8], what: &[u8]| bytes.windows(what.len()).any(|w| w == what);
        for (name, bytes) in &found {
            assert!(
                !has(bytes, handed.as_bytes()) && !has(bytes, b"roots"),
                "{name} names key roots"
            );
            for (what, secret) in &secrets {
                assert!(!holds(bytes, secret), "{name} holds {what}");
            }
        }

        // ANOTHER START of the vault process on the same home: it has the key's file and no roots. The
        // passphrase unlocks the key and brings no roots back; a use of them is refused as not held.
        let mut again = started(&dir);
        again
            .handle(Ask {
                passphrase: "another password".into(),
                ..named("unlock_vault")
            })
            .unwrap();
        again
            .handle(Ask {
                passphrase: "another".into(),
                ..named("unlock")
            })
            .unwrap();
        assert!(!again.handle(named("has_roots")).unwrap().flag);
        let refused = again
            .handle(Ask {
                bytes: asked.clone(),
                ..named("app_decap")
            })
            .err()
            .map(|error| format!("{error:#}"))
            .unwrap();
        assert!(refused.starts_with(fault::NOT_HELD), "{refused}");
        // Put aside (signing out): the roots held are forgotten with the key.
        server.handle(named("put_aside")).unwrap();
        assert!(!server.handle(named("has_roots")).unwrap().flag);
        assert!(server
            .handle(Ask {
                bytes: asked,
                ..named("app_decap")
            })
            .is_err());
        // And their box with them: locking and unlocking brings nothing back. (Fault caught: `put_aside` leaving the box.)
        server.handle(named("lock_now")).unwrap();
        server
            .handle(Ask {
                passphrase: "another password".into(),
                ..named("unlock_vault")
            })
            .unwrap();
        assert!(
            !server.handle(named("has_roots")).unwrap().flag,
            "signed out, the roots came back with the unlock"
        );
        tidy(&dir);
    }

    /// A packed request to seal or open `data` for `app` under `name`.
    fn sealing(app: &str, name: &str, data: &[u8]) -> Vec<u8> {
        psio::to_pssz(&psibase_vault::sealing::Sealing {
            app: app.into(),
            name: name.into(),
            data: data.to_vec(),
        })
    }

    /// AN APP'S DATA IN THE VAULT PROCESS: sealed and opened for the app named and no other; nothing while
    /// locked, and again after the unlock (the secret is in the lock's box, not in a file); nothing after the
    /// sign-out, and no unlock brings it back.
    /// FAULTS CAUGHT (planted with the operations unchanged, seen to fail here, then taken out): `app_open`
    /// answered while locked (the two names added to `WHILE_LOCKED`); the sign-out (`put_aside`) not telling
    /// the module to forget; the box not dropped at the sign-out (the unlock brings the secret back); the
    /// module asked with one app whatever the request names; the module writing a sealed record of version
    /// 2 and opening one of any version.
    #[test]
    fn an_apps_data_is_sealed_for_that_app_only_unlocked_and_until_the_sign_out() {
        use super::Ask;
        let dir = std::env::temp_dir().join(format!("psicl-vault-sealing-{}", std::process::id()));
        let (mut server, _, _, _) = with_alice(&dir);
        let named = |op: &str| Ask {
            op: op.to_string(),
            name: "alice".to_string(),
            ..Ask::default()
        };
        let seal = |server: &mut super::Server, app: &str, plain: &[u8]| {
            server.handle(Ask {
                bytes: sealing(app, "settings", plain),
                ..named("app_seal")
            })
        };
        let open = |server: &mut super::Server, app: &str, sealed: &[u8]| {
            server.handle(Ask {
                bytes: sealing(app, "settings", sealed),
                ..named("app_open")
            })
        };
        let sealed = seal(&mut server, "notes-x", b"alice's settings")
            .unwrap()
            .bytes;
        assert_eq!(
            open(&mut server, "notes-x", &sealed).unwrap().bytes,
            b"alice's settings"
        );
        // Two sealings of the same bytes differ (the nonce is the system's, each time).
        assert_ne!(
            seal(&mut server, "notes-x", b"alice's settings")
                .unwrap()
                .bytes,
            sealed
        );
        // ANOTHER APP: refused, and nothing of the data in the refusal.
        for other in ["notes-y", "home"] {
            let why = refusal(open(&mut server, other, &sealed));
            assert!(
                why.starts_with(psibase_vault::sealing::fault::NOT_THIS)
                    && !why.contains("alice's"),
                "{other}: {why}"
            );
        }
        // WHAT THE PROCESS ANSWERS IS THE SEALED RECORD ITSELF, as the module made it: version 1, and the
        // ciphertext with its tag. (That it is the browser's key, the browser's bound text and the browser's
        // bytes: rust/psibase_vault/tests/sealing.rs.)
        let record =
            psio::pssz::decode_strict::<psio::Pssz, psibase_vault::sealing::VaultEnvelope>(&sealed)
                .expect("not the sealed record");
        assert_eq!(
            (record.version, record.ciphertext.len()),
            (1, b"alice's settings".len() + 16)
        );

        // LOCKED: neither, and the refusal is the lock's.
        server.handle(named("lock_now")).unwrap();
        assert_eq!(
            refusal(open(&mut server, "notes-x", &sealed)),
            crate::lock::LOCKED
        );
        assert_eq!(
            refusal(seal(&mut server, "notes-x", b"x")),
            crate::lock::LOCKED
        );
        // UNLOCKED AGAIN: what was sealed before the lock opens (the secret came back from its box).
        server
            .handle(Ask {
                passphrase: PASSWORD.into(),
                ..named("unlock_vault")
            })
            .unwrap();
        assert_eq!(
            open(&mut server, "notes-x", &sealed).unwrap().bytes,
            b"alice's settings"
        );

        // THE SIGN-OUT forgets: nothing is sealed or opened, locked and unlocked again or not.
        server.handle(named("put_aside")).unwrap();
        let not_held = |why: String| {
            assert!(
                why.starts_with(psibase_vault::roots::fault::NOT_HELD),
                "{why}"
            )
        };
        not_held(refusal(open(&mut server, "notes-x", &sealed)));
        not_held(refusal(seal(&mut server, "notes-x", b"x")));
        server.handle(named("lock_now")).unwrap();
        server
            .handle(Ask {
                passphrase: PASSWORD.into(),
                ..named("unlock_vault")
            })
            .unwrap();
        not_held(refusal(open(&mut server, "notes-x", &sealed)));
        tidy(&dir);
    }

    // ------------------------------------------------------------------
    // THE LOCK (APP-KEYS-DESIGN.md, section 3A). Each test names the faults of the implementation it was
    // seen to fail with (planted with the operations unchanged, then taken out).

    /// alice signed in (unlocked): her key roots held, and a box sealed to her plain key in notes-x. The
    /// server, the request that opens the box, the handed roots, the secrets.
    /// NOTHING KEY-LIKE ENTERS A MODULE'S WASM (the owner's rule: apps ask the cli supervisor, the cli
    /// supervisor asks the vault; no key goes to a wasm a user uploaded). A view and a plugin of an app make
    /// EVERY host call the cli supervisor answers from the vault process ([`crate::appkeys::OF_THE_VAULT`];
    /// a name in that list this test has no request for fails it), through the broker, the supervisor's own
    /// function and the vault process's own handling, with requests that succeed; and everything the
    /// modules were delivered is searched for every private thing the handed secret makes.
    /// FAULTS CAUGHT (planted in the vault module with the operations unchanged, seen to fail here, taken
    /// out): `app_seal` answering the settings key after the sealed bytes; `app_xpub` answering the extended
    /// PRIVATE key in the public key's shape; `app_pub` answering the plain private key behind a point's
    /// first byte. (The test fails; whether at the search or earlier, at the supervisor's own check of the
    /// answer's shape or at the opening, was not told apart.)
    /// WHAT IT DOES NOT SHOW: that no OTHER host call reaches the vault process. That is read: in the
    /// driver, only this list's arm hands a module's call to `supervised`.
    #[test]
    fn no_host_call_of_a_view_or_a_plugin_brings_a_key_of_the_account_into_its_wasm() {
        use crate::views::tests::Fake;
        use psibase_broker::broker::Broker;
        use psibase_client_plugin::host::{AppKey, DecapItem, SignItem};
        let dir = std::env::temp_dir().join(format!("psicl-vault-modules-{}", std::process::id()));
        let (server, decap, _, secrets) = with_alice(&dir);
        let eph = psio::from_pssz::<psibase_vault::roots::Use>(&decap.bytes)
            .unwrap()
            .items[0]
            .value
            .clone();
        let vault = super::VaultClient::within(&crate::config::Home(dir.clone()), server);
        let mut broker = Broker::new("alice", &"c4".repeat(32));
        let (plugin, view) = (Fake::default(), Fake::default());
        assert!(broker.add_plugin("notes-x", Box::new(plugin.clone())));
        assert!(broker.add_view("notes-x", Box::new(view.clone())));
        assert!(broker.pump().is_empty());
        for (address, module) in [("notes-x", &plugin), ("notes-x/view", &view)] {
            let mut sealed: Vec<u8> = Vec::new();
            for (n, method) in crate::appkeys::OF_THE_VAULT.iter().enumerate() {
                let request = n as u64 + 1;
                let body = match *method {
                    "app_decap" => psio::to_pssz(&(
                        AppKey::root(),
                        Vec::<u8>::new(),
                        vec![DecapItem {
                            eph: eph.clone(),
                            context: b"note/1".to_vec(),
                        }],
                    )),
                    "app_sign" => psio::to_pssz(&(
                        Vec::<u8>::new(),
                        vec![SignItem {
                            digest: vec![9; 32],
                            context: b"note/1".to_vec(),
                        }],
                    )),
                    "app_pub" => psio::to_pssz(&("enc".to_string(),)),
                    "app_xpub" => psio::to_pssz(&("room".to_string(),)),
                    "app_seal" => psio::to_pssz(&("settings".to_string(), b"plain".to_vec())),
                    "app_open" => psio::to_pssz(&("settings".to_string(), sealed.clone())),
                    other => panic!(
                        "{other}: a call answered from the vault that this test does not make"
                    ),
                };
                module.will_send("host", request, method, &body);
                broker.notify(address, "poke", vec![]);
                let calls = broker.pump();
                let Some(call) = calls.iter().find(|c| c.method == *method) else {
                    // The broker answered it itself: only a view's call for a key of the app (those are
                    // the plugin's to make), and what it was told is searched below with the rest.
                    assert!(
                        address.ends_with("/view") && !matches!(*method, "app_seal" | "app_open"),
                        "{address}: {method} did not reach the host"
                    );
                    assert!(module.got().iter().any(|e| e.in_reply_to == Some(request)));
                    continue;
                };
                let answer = crate::appkeys::supervised(&mut broker, &vault, method, call.id)
                    .unwrap_or_else(|why| panic!("{address}: {method}: {why}"));
                match *method {
                    "app_seal" => sealed = psio::from_pssz(&answer).unwrap(),
                    "app_open" => {
                        assert_eq!(psio::from_pssz::<Vec<u8>>(&answer).unwrap(), b"plain")
                    }
                    _ => {}
                }
                broker.host_reply(call.id, "ok", answer.clone());
                broker.pump();
                // The module was delivered exactly that answer.
                assert!(
                    module.got().iter().any(|e| e.in_reply_to == Some(request)
                        && e.body == answer
                        && !answer.is_empty()),
                    "{address}: {method}: no answer was delivered"
                );
            }
            for envelope in module.got() {
                let all = [
                    envelope.body.as_slice(),
                    envelope.method.as_bytes(),
                    envelope.from.as_bytes(),
                    envelope.to.as_bytes(),
                ]
                .concat();
                for (what, secret) in &secrets {
                    assert!(
                        !holds(&all, secret),
                        "{address} was delivered {what} (in answer to request {:?})",
                        envelope.in_reply_to
                    );
                }
            }
        }
        tidy(&dir);
    }

    fn with_alice(
        dir: &std::path::Path,
    ) -> (
        super::Server,
        super::Ask,
        String,
        Vec<(&'static str, Vec<u8>)>,
    ) {
        use psibase_app_keys as keys;
        use psibase_vault::roots::{key, Item, Use};
        made_with_keys(dir);
        let (handed, secrets, enc) = root_secrets();
        let app = psibase::AccountNumber::from_exact("notes-x").unwrap().value;
        let scope = keys::Scope {
            chain_id: [0xc4; 32],
            account: psibase::AccountNumber::from_exact("alice").unwrap().value,
            app,
        };
        let sealed = keys::seal_to(
            &keys::app_public(&enc.public().unwrap(), app).unwrap(),
            &scope,
            b"note/1",
            b"hello",
            &[5; 32],
        )
        .unwrap();
        let (eph, _) = keys::split_sealed(&sealed).unwrap();
        let decap = super::Ask {
            op: "app_decap".into(),
            name: "alice".into(),
            bytes: psio::to_pssz(&Use {
                app,
                items: vec![Item {
                    value: eph.to_vec(),
                    context: b"note/1".to_vec(),
                }],
                kind: key::PLAIN,
                label: "enc".into(),
                ..Use::default()
            }),
            ..super::Ask::default()
        };
        let mut server = opened(dir);
        server
            .handle(super::Ask {
                op: "take_in".into(),
                name: "alice".into(),
                passphrase: "correct horse".into(),
                text: signing_key(7),
                roots: handed.clone(),
                ..super::Ask::default()
            })
            .unwrap();
        (server, decap, handed, secrets)
    }

    fn refusal(answer: anyhow::Result<super::Answer>) -> String {
        answer
            .err()
            .map(|error| format!("{error:#}"))
            .unwrap_or_else(|| "ANSWERED".to_string())
    }

    fn status_of(server: &mut super::Server) -> super::Status {
        psio::from_pssz(
            &server
                .handle(super::Ask {
                    op: "status".into(),
                    ..super::Ask::default()
                })
                .unwrap()
                .bytes,
        )
        .unwrap()
    }

    /// Whether the module holds anything usable: an unlocked signing key or the roots of `name`.
    fn module_holds(server: &mut super::Server, name: &str) -> bool {
        let mut ask = |m: &str| {
            server
                .module
                .ask(&Request {
                    method: m.into(),
                    name: name.into(),
                    ..Request::default()
                })
                .unwrap()
                .flag
        };
        ask(method::UNLOCKED) || ask(method::ROOTS_HELD)
    }

    /// FAULTS CAUGHT: the lock's check taken out of the dispatcher (a locked decapsulation is answered); an
    /// operation left out of the check (every name of the table is asked here, locked); `lock_now` not
    /// telling the module (roots and an unlocked signing key still in it while locked); a process that
    /// starts unlocked; an unlock that does not open the boxes again; a box that holds a root in the clear.
    #[test]
    fn a_locked_vault_answers_nothing_of_a_key_and_holds_nothing_usable() {
        use super::{Ask, OPS, WHILE_LOCKED};
        let dir = std::env::temp_dir().join(format!("psicl-vault-locked-{}", std::process::id()));
        let (mut server, decap, handed, secrets) = with_alice(&dir);
        let named = |op: &str| Ask {
            op: op.to_string(),
            name: "alice".to_string(),
            ..Ask::default()
        };
        server
            .handle(Ask {
                passphrase: "correct horse".into(),
                ..named("unlock")
            })
            .unwrap();
        let opened_box = server.handle(decap.clone()).unwrap().bytes;
        assert!(module_holds(&mut server, "alice"));

        server.handle(named("lock_now")).unwrap();
        assert!(
            !module_holds(&mut server, "alice"),
            "locked, the module still holds a key or the roots"
        );
        for op in OPS.iter().filter(|op| !WHILE_LOCKED.contains(op)) {
            // (Each as it would be answered unlocked, where one request can be: the box, a digest, the passphrase.)
            let ask = Ask {
                passphrase: "correct horse".into(),
                text: "60".into(),
                bytes: if *op == "sign" {
                    vec![9; 32]
                } else {
                    decap.bytes.clone()
                },
                ..named(op)
            };
            assert_eq!(
                refusal(server.handle(ask)),
                crate::lock::LOCKED,
                "{op}, locked"
            );
        }
        assert!(!module_holds(&mut server, "alice"));
        for boxed in server.lock.boxes.values() {
            assert!(
                !boxed.sealed.windows(6).any(|w| w == b"master")
                    && !secrets
                        .iter()
                        .any(|(_, secret)| holds(&boxed.sealed, secret)),
                "a box holds the roots in the clear"
            );
        }
        assert!(!handed.is_empty());

        // The password, and it is as it was: the same box opens to the same secret.
        server
            .handle(Ask {
                passphrase: PASSWORD.into(),
                ..named("unlock_vault")
            })
            .unwrap();
        assert_eq!(server.handle(decap.clone()).unwrap().bytes, opened_box);

        // ANOTHER START on the same home: locked, though the home has a lock and a key.
        let mut again = started(&dir);
        assert_eq!(refusal(again.handle(named("names"))), crate::lock::LOCKED);
        assert_eq!(
            refusal(again.handle(Ask {
                passphrase: "correct horse".into(),
                ..named("unlock")
            })),
            crate::lock::LOCKED
        );
        // And a home with no password: every one of them refused, saying so.
        let bare = std::env::temp_dir().join(format!("psicl-vault-bare-{}", std::process::id()));
        made_with_keys(&bare);
        let mut none = started(&bare);
        for op in OPS.iter().filter(|op| !WHILE_LOCKED.contains(op)) {
            assert_eq!(
                refusal(none.handle(Ask {
                    passphrase: "x".into(),
                    ..named(op)
                })),
                crate::lock::NO_PASSWORD,
                "{op}, no password"
            );
        }
        assert_eq!(
            refusal(none.handle(Ask {
                passphrase: "correct horse".into(),
                text: signing_key(7),
                roots: handed,
                ..named("take_in")
            })),
            crate::lock::NO_PASSWORD
        );
        tidy(&bare);
        tidy(&dir);
    }

    /// WHICH OPERATIONS A LOCKED VAULT ANSWERS IS SAID HERE, NOT TAKEN FROM THE TABLE. The test above asks
    /// every operation that is NOT in [`super::WHILE_LOCKED`], so a name ADDED to that table left its sight.
    /// This one has its own two lists: the six a locked vault answers, which the table must equal exactly,
    /// and every other operation, each asked of a locked vault (one that was unlocked and locked again with
    /// alice's key and roots in it, and one freshly started) and each refused with the one sentence, which
    /// names no account. The two lists together must be the table of all operations ([`super::OPS`]): a
    /// new operation nobody put in one of them fails it.
    /// FAULTS CAUGHT (each planted alone, seen to fail, taken out): `public`, `unlocked`, `set_idle`, `opens`,
    /// `discard` or `export` added to `WHILE_LOCKED` (each caught by THIS test only); `names` or `has_roots`
    /// added (caught here and by a neighbour).
    #[test]
    fn a_locked_vault_answers_these_six_operations_and_refuses_each_of_the_others_by_name() {
        use super::{Ask, OPS, WHILE_LOCKED};
        const ANSWERED: [&str; 6] = [
            "status",
            "unlock_vault",
            "set_password",
            "take_in",
            "lock_now",
            "stop",
        ];
        const REFUSED: [&str; 21] = [
            "names",
            "generate",
            "import",
            "put_aside",
            "discard",
            "has_roots",
            "app_decap",
            "app_sign",
            "app_pub",
            "app_seal",
            "app_open",
            "sealed_run",
            "opens",
            "rewrap",
            "unlock",
            "export",
            "public",
            "unlocked",
            "spki",
            "sign",
            "set_idle",
        ];
        let sorted = |names: &[&'static str]| {
            let mut names = names.to_vec();
            names.sort();
            names
        };
        assert_eq!(
            sorted(WHILE_LOCKED),
            sorted(&ANSWERED),
            "the table of what a locked vault answers is not the six"
        );
        assert_eq!(
            sorted(OPS),
            sorted(&[&ANSWERED[..], &REFUSED[..]].concat()),
            "an operation is in neither list of this test (or in both, or gone)"
        );

        let dir = std::env::temp_dir().join(format!("psicl-vault-six-{}", std::process::id()));
        let (mut server, decap, _, _) = with_alice(&dir);
        let named = |op: &str| Ask {
            op: op.to_string(),
            name: "alice".to_string(),
            ..Ask::default()
        };
        server
            .handle(Ask {
                passphrase: "correct horse".into(),
                ..named("unlock")
            })
            .unwrap();
        // Unlocked, it names her: what must not be said once it is locked.
        assert!(server
            .handle(named("names"))
            .unwrap()
            .names
            .contains(&"alice".to_string()));
        server.handle(named("lock_now")).unwrap();
        let mut fresh = started(&dir);
        for (which, vault) in [("locked again", &mut server), ("just started", &mut fresh)] {
            for op in REFUSED {
                // (Each as it would be answered unlocked, where one request can be.)
                let said = vault.handle(Ask {
                    passphrase: "correct horse".into(),
                    password: PASSWORD.into(),
                    text: "60".into(),
                    bytes: if op == "sign" {
                        vec![9; 32]
                    } else {
                        decap.bytes.clone()
                    },
                    ..named(op)
                });
                let why = refusal(said);
                assert_eq!(why, crate::lock::LOCKED, "{op}, {which}");
                assert!(
                    !why.contains("alice"),
                    "{op}, {which}: the refusal names her"
                );
            }
        }
        tidy(&dir);
    }

    /// A SEALED RUN THAT DID NOT HAPPEN IS A REFUSED REQUEST, though it is answered in words a host reads
    /// and not as a failure: it does not move the idle time. One that happened does.
    /// FAULTS CAUGHT (each planted alone, seen to fail here, taken out): the idle time moved by a sealed
    /// run that was refused; not moved by one that ran.
    #[test]
    fn a_sealed_run_that_did_not_happen_does_not_move_the_idle_time_and_one_that_ran_does() {
        use super::Ask;
        use crate::sealed_run::{reason, Asked, Said};
        use std::time::Duration;
        let dir =
            std::env::temp_dir().join(format!("psicl-vault-sealed-idle-{}", std::process::id()));
        let (mut server, _, _, _) = with_alice(&dir);
        let named = |op: &str| Ask {
            op: op.to_string(),
            name: "alice".to_string(),
            ..Ask::default()
        };
        let (module, _) =
            crate::sealed_run::tests::named(&crate::sealed_run::kit::Shape::default());
        let run = |method: &str, records: &[Vec<u8>], with_the_bytes: bool| {
            let asked = crate::sealed_run::tests::asked(&module, method, records, b"x");
            Ask {
                bytes: psio::to_pssz(&Asked {
                    module: if with_the_bytes {
                        module.clone()
                    } else {
                        Vec::new()
                    },
                    ..asked
                }),
                ..named("sealed_run")
            }
        };
        let t0 = std::time::Instant::now();
        let at = |seconds: u64| t0 + Duration::from_secs(seconds);
        let said = |server: &mut super::Server, ask: Ask, seconds: u64| -> Said {
            psio::from_pssz(&server.handle_at(ask, at(seconds)).unwrap().bytes).unwrap()
        };
        let left = |server: &mut super::Server, seconds: u64| {
            let status = server.handle_at(named("status"), at(seconds)).unwrap();
            let status: super::Status = psio::from_pssz(&status.bytes).unwrap();
            (status.locked, status.left)
        };
        let set_idle = Ask {
            text: "60".into(),
            ..named("set_idle")
        };
        server.handle_at(set_idle, t0).unwrap();
        // 50 s: refused, as the bytes are not held yet; then run, and the time runs from here.
        let needed = said(&mut server, run("wrap", &[], false), 50);
        assert_eq!(needed.reason, reason::MODULE_NEEDED);
        assert_eq!(said(&mut server, run("wrap", &[], true), 50).reason, "");
        // 100 s: runs that do not happen (what is no method; a record that is none).
        let no_method = said(&mut server, run("Wrap", &[], false), 100);
        assert_eq!(no_method.reason, reason::MALFORMED);
        let no_record = said(&mut server, run("reveal", &[vec![0]], false), 100);
        assert_eq!(no_record.reason, reason::NOT_SEALED_HERE);
        assert_eq!(left(&mut server, 105), (false, 5));
        // 109 s: it runs (59 s after the last run), and the time runs from here.
        assert_eq!(said(&mut server, run("wrap", &[], false), 109).reason, "");
        assert_eq!(left(&mut server, 160), (false, 9));
        let no_record = said(&mut server, run("reveal", &[vec![0]], false), 165);
        assert_eq!(no_record.reason, reason::NOT_SEALED_HERE);
        // 170 s: 61 s after the last run that happened. Locked, whatever was refused in between.
        assert_eq!(
            refusal(server.handle_at(run("wrap", &[], false), at(170))),
            crate::lock::LOCKED
        );
        tidy(&dir);
    }

    /// THE VAULT'S MODULE AS THE BUILD MAKES IT (`vault.wasm`), where every other test here runs the same code
    /// natively: the records of a sealed run are opened and sealed by the module, one record of the most
    /// bytes a call holds and the most records too, and what either sealed the other opens. Run where
    /// `PSICL_VAULT_WASM` names the module (ctest `rs-test-terminal` does); without it the test says so and
    /// shows nothing.
    #[test]
    fn the_vault_module_the_build_makes_opens_and_seals_the_records_of_a_sealed_run() {
        use crate::sealed_run::tests::{asked, named, texts};
        use crate::sealed_run::{kit::Shape, reason, Asked, Said};
        use psibase_vault::sealed_run::{Records, MAX_OUTPUT, MAX_RECORDS, RECORD_OVERHEAD};
        if std::env::var_os("PSICL_VAULT_WASM").is_none() {
            eprintln!("NOT RUN: PSICL_VAULT_WASM names no vault.wasm");
            return;
        }
        let dir = made(
            std::env::temp_dir().join(format!("psicl-vault-sealed-wasm-{}", std::process::id())),
        );
        let (built, natively) = (dir.join("built"), dir.join("natively"));
        let (mut native, _, handed, _) = with_alice(&natively);
        made_with_keys(&built);
        let mut wasm = super::Server::new(
            crate::config::Home(built.clone()),
            super::Module::Wasm(super::Wasm::load().unwrap()),
            crate::lock::TEST_COST,
            std::time::Instant::now(),
        );
        let first = super::Ask {
            op: "set_password".into(),
            text: PASSWORD.into(),
            ..super::Ask::default()
        };
        wasm.handle(first).unwrap();
        let alice = super::Ask {
            op: "take_in".into(),
            name: "alice".into(),
            passphrase: "correct horse".into(),
            text: signing_key(7),
            roots: handed,
            ..super::Ask::default()
        };
        wasm.handle(alice).unwrap();

        // A memory of 128 pages, at most 256: room for a call of the most bytes.
        let (module, hash) = named(&Shape {
            memory: Some(vec![0x01, 0x80, 0x01, 0x80, 0x02]),
            ..Shape::default()
        });
        let run = |server: &mut super::Server, asked: Asked| -> Said {
            let ask = super::Ask {
                op: "sealed_run".into(),
                name: "alice".into(),
                bytes: psio::to_pssz(&asked),
                ..super::Ask::default()
            };
            psio::from_pssz(&server.handle(ask).unwrap().bytes).unwrap()
        };
        let wrapped = |server: &mut super::Server, what: &[u8]| -> Vec<Vec<u8>> {
            let said = run(server, asked(&module, "wrap", &[], what));
            assert_eq!(
                (said.reason.as_str(), said.sealed.len()),
                ("", 1),
                "{}",
                said.message
            );
            said.sealed
        };
        let revealed = |server: &mut super::Server, records: &[Vec<u8>]| -> Vec<String> {
            let said = run(server, asked(&module, "reveal", records, b""));
            assert_eq!(said.reason, "", "{}", said.message);
            texts(&said.result)
        };
        let by_the_module = wrapped(&mut wasm, b"sealed by the module");
        assert_eq!(
            revealed(&mut wasm, &by_the_module),
            ["sealed by the module"]
        );
        assert_eq!(
            revealed(&mut native, &by_the_module),
            ["sealed by the module"]
        );
        let by_the_code = wrapped(&mut native, b"sealed by the code");
        assert_eq!(revealed(&mut wasm, &by_the_code), ["sealed by the code"]);
        let in_chat = Asked {
            app: "chat".into(),
            ..asked(&module, "reveal", &by_the_module, b"")
        };
        assert_eq!(run(&mut wasm, in_chat).reason, reason::NOT_SEALED_HERE);

        // ONE RECORD OF THE MOST BYTES A CALL HOLDS: sealed by the module, then opened and sealed again.
        let most = vec![0x5a; MAX_OUTPUT - 12];
        let large = wrapped(&mut wasm, &most);
        assert_eq!(large[0].len(), 4 + most.len() + RECORD_OVERHEAD);
        let again = run(&mut wasm, asked(&module, "echo", &large, b""));
        assert_eq!(
            (again.reason.as_str(), again.sealed.len()),
            ("", 1),
            "{}",
            again.message
        );
        assert_eq!(again.sealed[0].len(), large[0].len());

        // THE MOST RECORDS A CALL HOLDS: sealed by the module, then opened and sealed again in one run.
        let sealing = Request {
            method: method::SEALED_SEAL.into(),
            name: "alice".into(),
            bytes: psio::to_pssz(&Records {
                app: "notes".into(),
                module: hash.to_vec(),
                records: vec![b"one of many".to_vec(); MAX_RECORDS],
            }),
            entropy: (0..12 * MAX_RECORDS)
                .map(|i| (i / 12 % 251) as u8)
                .collect(),
            ..Request::default()
        };
        let many: Vec<Vec<u8>> = psio::from_pssz(&wasm.module(sealing).unwrap().bytes).unwrap();
        assert_eq!(many.len(), MAX_RECORDS);
        let all = run(&mut wasm, asked(&module, "echo", &many, b""));
        assert_eq!(
            (all.reason.as_str(), all.sealed.len()),
            ("", MAX_RECORDS),
            "{}",
            all.message
        );
        let opened = run(&mut native, asked(&module, "reveal", &all.sealed[..2], b""));
        assert_eq!(opened.reason, "", "{}", opened.message);

        tidy(&built);
        tidy(&natively);
        let _ = std::fs::remove_dir(&dir);
    }

    /// THE VAULT'S MODULE AS THE BUILD MAKES IT IS THIS psicl's, AND IS RUN: its export `form` answers
    /// `psibase_vault::FORM`, the one constant the module and psicl are both built with, and it is loaded.
    /// (What comes of a module that says another number, or none, is shown on the program itself:
    /// `tests/vault_module.rs`.) WHERE `PSICL_VAULT_WASM` IS NOT SET THIS TEST DOES NOT RUN: it says so and
    /// shows nothing, as its two neighbours do. The build's test entry for the terminal sets it (ctest
    /// `rs-test-terminal`, rust/CMakeLists.txt: the module the build's `rust` step made), so there this test
    /// also turns red on a module the build left stale, where that module is not of this psicl's number.
    /// FAULT CAUGHT (planted, seen to fail here, then removed): the module's export answering another number
    /// than the constant.
    #[test]
    fn the_vault_module_the_build_makes_says_this_psicls_number_and_is_run() {
        if std::env::var_os("PSICL_VAULT_WASM").is_none() {
            eprintln!("NOT RUN: PSICL_VAULT_WASM names no vault.wasm");
            return;
        }
        let loaded = super::Wasm::load()
            .map(|_| ())
            .map_err(|why| format!("{why:#}"));
        assert_eq!(loaded, Ok(()));
    }

    /// THE VAULT PROCESS ITSELF, ASKED OVER ITS SOCKET: `serve` runs in a thread of this test, and a client
    /// connects to the home's socket as psicl does. Every other test here asks the process's code in the
    /// test's own thread. Run where `PSICL_VAULT_WASM` names the module; without it the test says so and
    /// shows nothing.
    /// FAULTS CAUGHT (each planted alone, seen to fail here, taken out): a frame read held to one megabyte;
    /// the version left off the process's answer.
    #[test]
    fn the_vault_process_answers_a_sealed_run_over_its_socket_and_ends_when_told() {
        use crate::sealed_run::tests::{asked, named, texts};
        use crate::sealed_run::{kit::Shape, reason, Asked};
        use psibase_vault::sealed_run::{MAX_MODULE, MAX_OUTPUT, RECORD_OVERHEAD};
        if std::env::var_os("PSICL_VAULT_WASM").is_none() {
            eprintln!("NOT RUN: PSICL_VAULT_WASM names no vault.wasm");
            return;
        }
        // (A short path: a socket's name is at most about a hundred bytes.)
        let dir = made(std::path::PathBuf::from(format!(
            "/tmp/psicl-vr-{}",
            std::process::id()
        )));
        let home = crate::config::Home(dir.clone());
        let process = {
            let home = home.clone();
            std::thread::spawn(move || {
                tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                    .unwrap()
                    .block_on(super::serve(home))
            })
        };
        // The process writes its pid once its socket is bound.
        let vault = super::VaultClient::new(&home);
        let since = std::time::Instant::now();
        while vault.pid() != Some(std::process::id()) {
            if process.is_finished() {
                panic!(
                    "the vault process ended as it started: {:?}",
                    process.join().unwrap()
                );
            }
            assert!(
                since.elapsed().as_secs() < 120,
                "the vault process did not start"
            );
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        vault.set_password("", PASSWORD).unwrap();
        let status = vault.status().unwrap();
        assert!(status.password_set && !status.locked);

        // Each account's vault secret, from the record a sign-in through the browser hands a terminal.
        for (account, seed) in [("alice", 7u8), ("bob", 8)] {
            let text = serde_json::to_vec(&crate::handoff::Record {
                v: crate::handoff::VERSION,
                chain: "07".repeat(32),
                account: account.into(),
                key_type: "secp256k1".into(),
                private_key: String::new(),
                expires: 0,
                secret: format!("{seed:02x}").repeat(32),
            })
            .unwrap();
            let record = crate::handoff::read(&text).unwrap();
            let roots = record.roots_for_the_vault().unwrap();
            let unlocked =
                vault.take_in(account, &signing_key(seed), "a passphrase", roots.as_str());
            assert!(unlocked.unwrap());
        }

        let (module, _) = named(&Shape::default());
        let by_hash = |method: &str, records: &[Vec<u8>], args: &[u8]| Asked {
            module: Vec::new(),
            ..asked(&module, method, records, args)
        };
        // The process does not hold the module: it says so, takes the bytes, runs them, and seals.
        let needed = vault.sealed_run("alice", &by_hash("wrap", &[], b"sealed over the socket"));
        assert_eq!(needed.unwrap().reason, reason::MODULE_NEEDED);
        let sealed = vault
            .sealed_run(
                "alice",
                &asked(&module, "wrap", &[], b"sealed over the socket"),
            )
            .unwrap();
        assert_eq!(
            (sealed.reason.as_str(), sealed.sealed.len()),
            ("", 1),
            "{}",
            sealed.message
        );
        // Another connection: the process kept the module, and opens what it sealed.
        let reveal = by_hash("reveal", &sealed.sealed, b"");
        let opened = vault.sealed_run("alice", &reveal).unwrap();
        assert_eq!(opened.reason, "", "{}", opened.message);
        assert_eq!(texts(&opened.result), ["sealed over the socket"]);
        // Another account's secret opens nothing of it, and an account whose secret is not held runs nothing.
        let bobs = vault.sealed_run("bob", &reveal).unwrap();
        assert_eq!(
            (bobs.reason.as_str(), bobs.index),
            (reason::NOT_SEALED_HERE, 0)
        );
        let carols = vault.sealed_run("carol", &reveal).unwrap_err();
        assert!(
            format!("{carols:#}").contains(psibase_vault::roots::fault::NOT_HELD),
            "{carols:#}"
        );

        // THE MOST BYTES ONE CALL SENDS: a module of the most bytes one is (the rest of it a custom section)
        // with the most bytes one call wraps, in one frame, and a record of those bytes in the answer's.
        let (roomy, _) = named(&Shape {
            memory: Some(vec![0x01, 0x80, 0x01, 0x80, 0x02]),
            ..Shape::default()
        });
        let rest = MAX_MODULE - roomy.len() - 5;
        let length = [
            rest as u8 | 0x80,
            (rest >> 7) as u8 | 0x80,
            (rest >> 14) as u8 | 0x80,
            (rest >> 21) as u8,
        ];
        let mut largest = [&roomy[..], &[0x00u8][..], &length[..], &b"\x03pad"[..]].concat();
        largest.resize(MAX_MODULE, 0);
        let most = vec![0x5a; MAX_OUTPUT - 12];
        let call = asked(&largest, "wrap", &[], &most);
        let frame = psio::to_pssz(&call).len();
        assert!(frame > 12 << 20 && frame < super::MAX_FRAME, "{frame}");
        let large = vault.sealed_run("alice", &call).unwrap();
        assert_eq!(
            (large.reason.as_str(), large.sealed.len()),
            ("", 1),
            "{}",
            large.message
        );
        assert_eq!(large.sealed[0].len(), 4 + most.len() + RECORD_OVERHEAD);

        // Told to stop, the process ends, and leaves in its home the keys' files, the password lock's file and
        // the file of the one-process lock (it never removes that one): no socket, no pid, nothing of a module
        // or a record.
        assert_eq!(vault.stop(), super::Stopped::Ended);
        process.join().unwrap().unwrap();
        let mut left = std::collections::BTreeMap::new();
        files_under(&dir, &dir, &mut left);
        // (The home is taken away before what was in it is judged: a red here leaves no folder.)
        tidy(&dir);
        assert_eq!(
            left.keys().map(String::as_str).collect::<Vec<_>>(),
            [
                "keys/alice.key",
                "keys/bob.key",
                "vault.lock",
                "vault.process.lock"
            ]
        );
        assert!(!dir.exists());
    }

    /// FAULTS CAUGHT (each planted alone, seen to fail here, taken out): a frame held to the megabyte it
    /// was before a module went in one (the largest sealed run does not fit); no bound at all.
    #[test]
    fn a_frame_holds_the_largest_sealed_run_and_one_of_more_bytes_is_refused_unread() {
        use psibase_client_plugin::host::MAX_SEALED_INPUT;
        use psibase_vault::sealed_run::MAX_MODULE;
        let largest = psio::to_pssz(&super::Ask {
            op: "sealed_run".into(),
            name: "alice".into(),
            bytes: psio::to_pssz(&crate::sealed_run::Asked {
                app: "notes".into(),
                hash: vec![0; 32],
                module: vec![0; MAX_MODULE],
                method: "a".repeat(64),
                records: vec![Vec::new(); psibase_client_plugin::host::MAX_SEALED_RECORDS],
                args: vec![0; MAX_SEALED_INPUT],
                ..Default::default()
            }),
            ..super::Ask::default()
        });
        assert!(largest.len() > MAX_MODULE + MAX_SEALED_INPUT && largest.len() <= super::MAX_FRAME);
        let mut sent = Vec::new();
        super::write_frame(&mut sent, &largest).unwrap();
        assert!(super::read_frame(&mut &sent[..]).unwrap() == largest);
        // One byte more than a frame holds: refused by its length, before a byte of it is read.
        let length = (super::MAX_FRAME as u32 + 1).to_le_bytes();
        let refused = super::read_frame(&mut &length[..]).unwrap_err();
        assert_eq!(refused.to_string(), "a frame too large");
        let most = (super::MAX_FRAME as u32).to_le_bytes();
        let cut = super::read_frame(&mut &most[..]).unwrap_err();
        assert_ne!(cut.to_string(), "a frame too large");
    }

    /// FAULTS CAUGHT: the idle clock moved by a REFUSED request; moved by `status`; moved by a request of a
    /// locked vault; not moved by a successful one; the idle time not locking at all.
    #[test]
    fn the_idle_time_runs_from_the_last_successful_operation_and_a_refused_one_does_not_move_it() {
        use super::Ask;
        use std::time::Duration;
        let dir = std::env::temp_dir().join(format!("psicl-vault-idle-{}", std::process::id()));
        let (mut server, decap, _, _) = with_alice(&dir);
        let named = |op: &str| Ask {
            op: op.to_string(),
            name: "alice".to_string(),
            ..Ask::default()
        };
        let t0 = std::time::Instant::now();
        let at = |seconds: u64| t0 + Duration::from_secs(seconds);
        server
            .handle_at(
                Ask {
                    text: "60".into(),
                    ..named("set_idle")
                },
                t0,
            )
            .unwrap();
        // 50 s: answered, and the time runs from here.
        server.handle_at(decap.clone(), at(50)).unwrap();
        // 100 s: refused requests (a box that is none; an operation that is none), and a question about the lock.
        assert!(server
            .handle_at(
                Ask {
                    bytes: vec![1, 2, 3],
                    ..named("app_decap")
                },
                at(100)
            )
            .is_err());
        assert!(server
            .handle_at(named("no-such-operation"), at(100))
            .is_err());
        let status: super::Status =
            psio::from_pssz(&server.handle_at(named("status"), at(105)).unwrap().bytes).unwrap();
        assert_eq!((status.locked, status.idle, status.left), (false, 60, 5));
        // 109 s: still answered (59 s after the last answered one), and the time runs from here.
        server.handle_at(decap.clone(), at(109)).unwrap();
        assert!(server
            .handle_at(
                Ask {
                    bytes: vec![1, 2, 3],
                    ..named("app_decap")
                },
                at(160)
            )
            .is_err());
        // 170 s: 61 s after the last ANSWERED request. Locked, whatever was refused in between.
        assert_eq!(
            refusal(server.handle_at(decap.clone(), at(170))),
            crate::lock::LOCKED
        );
        // Locked, asking does not unlock it later either.
        assert_eq!(
            refusal(server.handle_at(decap.clone(), at(171))),
            crate::lock::LOCKED
        );
        assert!(!module_holds(&mut server, "alice"));
        tidy(&dir);
    }

    /// THE VAULT PROCESS WAKES FOR A CLIENT AND AT THE MOMENT ITS IDLE LOCK IS DUE, AND FOR NOTHING ELSE.
    /// (Real time: the first wait is longer than the second after which the lock was looked at before.)
    ///
    /// FAULTS CAUGHT: the lock looked at once a second again; a wait that the moment the lock is due does
    /// not end; a wait's end that locks nothing; a locked vault that still has a moment due.
    #[tokio::test]
    async fn the_vault_process_wakes_for_a_client_or_when_its_idle_lock_is_due_and_for_nothing_else(
    ) {
        use super::{next_client, Ask};
        use std::time::{Duration, Instant};
        let dir = std::env::temp_dir().join(format!("psicl-vault-wake-{}", std::process::id()));
        let (mut server, decap, _, _) = with_alice(&dir);
        let nobody = std::future::pending::<u8>;
        let idle = Duration::from_secs(crate::lock::IDLE);
        let limit = Duration::from_secs(10);

        // Unlocked a moment ago: the lock is due the idle time after the last answered request.
        let due = server.lock_due().expect("an unlocked vault's lock is due");
        assert!(due > Instant::now() + idle - Duration::from_secs(60));
        // NOBODY ASKS AND NOTHING IS DUE SOON: the wait does not end.
        let waited = Duration::from_millis(1500);
        let woke = tokio::time::timeout(waited, next_client(&mut server, nobody())).await;
        assert!(
            woke.is_err(),
            "nobody asked and the lock was not due: the process woke"
        );
        assert!(server.lock.open);
        // A CLIENT ENDS IT, and is handed out.
        let client = std::future::ready(7u8);
        let woke = tokio::time::timeout(limit, next_client(&mut server, client)).await;
        assert_eq!(woke.ok(), Some(Some(7)));
        assert!(server.lock.open);

        // AN ANSWERED REQUEST MOVES THE MOMENT OUT; a refused one does not.
        let later = Instant::now() + Duration::from_secs(100);
        server.handle_at(decap.clone(), later).unwrap();
        assert_eq!(server.lock_due(), Some(later + idle));
        let refused = Ask {
            bytes: vec![1, 2, 3],
            ..decap.clone()
        };
        assert!(server
            .handle_at(refused, later + Duration::from_secs(50))
            .is_err());
        assert_eq!(server.lock_due(), Some(later + idle));

        // THE MOMENT COMES (an idle time of one second, from a request answered now): the wait ends then
        // and not before, with nobody there, and the vault is locked.
        server.lock.file.as_mut().unwrap().idle = 1;
        let now = Instant::now();
        server.handle_at(decap.clone(), now).unwrap();
        let due = now + Duration::from_secs(1);
        assert_eq!(server.lock_due(), Some(due));
        let woke = tokio::time::timeout(limit, next_client(&mut server, nobody())).await;
        assert_eq!(
            woke.ok(),
            Some(None),
            "the lock was due and the wait did not end"
        );
        assert!(
            Instant::now() >= due,
            "the wait ended before the lock was due"
        );
        assert!(
            !server.lock.open,
            "the idle time was over and the vault is not locked"
        );
        assert!(!module_holds(&mut server, "alice"));
        // LOCKED: nothing is due, so only a client ends the wait from here on.
        assert_eq!(server.lock_due(), None);
        tidy(&dir);
    }

    /// FAULTS CAUGHT: `take_in` of a locked vault accepting a signing key that is NOT the one on file for the
    /// account (a program swapping an account's roots for its own while the person is away); a locked
    /// `take_in` leaving the signing key or the roots usable in the module; an account taken in while locked
    /// answered from without the unlock; the locked `status` naming the account; the unlock not saying
    /// which accounts were taken in while locked.
    #[test]
    fn a_locked_vault_takes_a_sign_in_only_where_it_replaces_nothing_and_says_at_the_unlock_what_it_took(
    ) {
        use super::Ask;
        let dir = std::env::temp_dir().join(format!("psicl-vault-takein-{}", std::process::id()));
        let (mut server, decap, handed, _) = with_alice(&dir);
        let named = |op: &str, name: &str| Ask {
            op: op.to_string(),
            name: name.to_string(),
            ..Ask::default()
        };
        let take = |name: &str, key: u8, roots: &str| Ask {
            passphrase: "correct horse".into(),
            text: signing_key(key),
            roots: roots.to_string(),
            ..named("take_in", name)
        };
        let before = server.handle(decap.clone()).unwrap().bytes;
        // Other roots (another passkey's: P = 2 where alice's is 1), as a program that is not alice would hand in.
        let others = {
            let (chain, account) = (
                [0xc4u8; 32],
                psibase::AccountNumber::from_exact("alice").unwrap().value,
            );
            let hex = |bytes: &[u8]| bytes.iter().map(|b| format!("{b:02x}")).collect::<String>();
            format!(
                r#"{{"chain":"{}","account":"{account}","secret":"{}"}}"#,
                hex(&chain),
                hex(&[2; 32])
            )
        };
        assert_ne!(others, handed);
        let key_file = std::fs::read(dir.join("keys/alice.key")).unwrap();
        server.handle(named("lock_now", "")).unwrap();

        // (b) alice's key is on file: another signing key with other roots is REFUSED, and nothing changed.
        let refused = refusal(server.handle(take("alice", 8, &others)));
        assert!(
            refused.contains("replacing it needs the vault unlocked"),
            "{refused}"
        );
        assert_eq!(std::fs::read(dir.join("keys/alice.key")).unwrap(), key_file);
        // (a) an account the vault never had: taken, usable by nobody, named to nobody.
        let bob = handed.replace(
            &psibase::AccountNumber::from_exact("alice")
                .unwrap()
                .value
                .to_string(),
            &psibase::AccountNumber::from_exact("bob")
                .unwrap()
                .value
                .to_string(),
        );
        let answer = server.handle(take("bob", 9, &bob)).unwrap();
        assert!(!answer.flag, "a locked vault said the keys are usable");
        assert!(
            !module_holds(&mut server, "bob"),
            "a locked take_in left a key or roots in the module"
        );
        assert_eq!(
            refusal(server.handle(Ask {
                name: "bob".into(),
                ..decap.clone()
            })),
            crate::lock::LOCKED
        );
        assert_eq!(
            refusal(server.handle(named("has_roots", "bob"))),
            crate::lock::LOCKED
        );
        let locked = server.handle(named("status", "")).unwrap();
        assert!(
            !locked.bytes.windows(3).any(|w| w == b"bob")
                && !locked.text.contains("bob")
                && locked.names.is_empty(),
            "the locked status names an account"
        );
        let status: super::Status = psio::from_pssz(&locked.bytes).unwrap();
        assert_eq!(
            (status.locked, status.taken_locked, status.taken.len()),
            (true, 1, 0)
        );

        // THE UNLOCK says which accounts were taken in while it was locked; alice's box opens as before.
        let unlocked: super::Status = psio::from_pssz(
            &server
                .handle(Ask {
                    passphrase: PASSWORD.into(),
                    ..named("unlock_vault", "")
                })
                .unwrap()
                .bytes,
        )
        .unwrap();
        assert_eq!(
            unlocked
                .taken
                .iter()
                .map(|taken| taken.account.as_str())
                .collect::<Vec<_>>(),
            ["bob"]
        );
        assert!(unlocked.taken[0].when > 1_700_000_000);
        assert_eq!(server.handle(decap.clone()).unwrap().bytes, before);
        assert!(server.handle(named("has_roots", "bob")).unwrap().flag);
        // Locked once more: what was said is not said again; and the SAME signing key may bring roots again.
        server.handle(named("lock_now", "")).unwrap();
        assert_eq!(status_of(&mut server).taken_locked, 0);
        assert!(!server.handle(take("alice", 7, &handed)).unwrap().flag);
        // Unlocked, a new sign-in replaces: the key of before is put aside, and the box opens under the new roots or not at all.
        server
            .handle(Ask {
                passphrase: PASSWORD.into(),
                ..named("unlock_vault", "")
            })
            .unwrap();
        assert!(server.handle(take("alice", 8, &others)).unwrap().flag);
        assert!(std::fs::read_dir(dir.join("keys"))
            .unwrap()
            .flatten()
            .any(|entry| entry
                .file_name()
                .to_string_lossy()
                .starts_with("alice.aside-")));
        assert_ne!(
            server
                .handle(decap)
                .map(|answer| answer.bytes)
                .unwrap_or_default(),
            before
        );
        tidy(&dir);
    }

    /// FAULTS CAUGHT: a wrong password that unlocks; wrong tries not counted, or counted for a connection
    /// (the count is the process's: every request here is as a new connection's); a try taken while the wait
    /// runs (the RIGHT password is refused then, or guessing is not slowed); the count not said in `status`;
    /// a new password that leaves the boxes under the old one; the password changed while locked, or without
    /// the one that opens it; a short password taken.
    #[test]
    fn the_password_unlocks_wrong_tries_wait_longer_each_time_and_a_new_password_seals_the_boxes_anew(
    ) {
        use super::Ask;
        use std::time::Duration;
        let dir = std::env::temp_dir().join(format!("psicl-vault-password-{}", std::process::id()));
        let (mut server, decap, _, _) = with_alice(&dir);
        let before = server.handle(decap.clone()).unwrap().bytes;
        let named = |op: &str| Ask {
            op: op.to_string(),
            ..Ask::default()
        };
        let unlock = |password: &str| Ask {
            passphrase: password.into(),
            ..named("unlock_vault")
        };
        let t0 = std::time::Instant::now();
        let at = |seconds: u64| t0 + Duration::from_secs(seconds);
        server.handle_at(named("lock_now"), t0).unwrap();
        for wrong in 1..=3u32 {
            assert_eq!(
                refusal(server.handle_at(unlock("not the password"), t0)),
                "that is not the vault's password"
            );
            let status: super::Status =
                psio::from_pssz(&server.handle_at(named("status"), t0).unwrap().bytes).unwrap();
            assert_eq!(
                (status.locked, status.wrong, status.wait),
                (true, wrong, if wrong == 3 { 1 } else { 0 })
            );
        }
        // The wait runs: not even the right password is looked at.
        assert!(
            refusal(server.handle_at(unlock(PASSWORD), t0)).contains("the next is taken in 1 s")
        );
        assert_eq!(
            refusal(server.handle_at(decap.clone(), t0)),
            crate::lock::LOCKED
        );
        // After it, a wrong one doubles the wait: 2 s, then 4 s.
        assert_eq!(
            refusal(server.handle_at(unlock("nor this"), at(1))),
            "that is not the vault's password"
        );
        assert!(
            refusal(server.handle_at(unlock(PASSWORD), at(2))).contains("the next is taken in 1 s")
        );
        assert_eq!(
            refusal(server.handle_at(unlock("nor this"), at(3))),
            "that is not the vault's password"
        );
        assert!(
            refusal(server.handle_at(unlock(PASSWORD), at(6))).contains("the next is taken in 1 s")
        );
        // The right one, when the wait is over: unlocked, and the count starts again.
        server.handle_at(unlock(PASSWORD), at(7)).unwrap();
        assert_eq!(
            server.handle_at(decap.clone(), at(7)).unwrap().bytes,
            before
        );
        let status: super::Status =
            psio::from_pssz(&server.handle_at(named("status"), at(7)).unwrap().bytes).unwrap();
        assert_eq!((status.locked, status.wrong, status.wait), (false, 0, 0));

        // A NEW PASSWORD: with the one that opens the lock, unlocked, long enough.
        let change = |old: &str, new: &str| Ask {
            passphrase: old.into(),
            text: new.into(),
            ..named("set_password")
        };
        assert_eq!(
            refusal(server.handle_at(change("not the password", "another password"), at(8))),
            "that is not the vault's password"
        );
        assert!(refusal(server.handle_at(change(PASSWORD, "short"), at(8)))
            .contains("at least 8 characters"));
        server.handle_at(named("lock_now"), at(8)).unwrap();
        assert_eq!(
            refusal(server.handle_at(change(PASSWORD, "another password"), at(8))),
            crate::lock::LOCKED
        );
        server.handle_at(unlock(PASSWORD), at(8)).unwrap();
        server
            .handle_at(change(PASSWORD, "another password"), at(8))
            .unwrap();
        server.handle_at(named("lock_now"), at(9)).unwrap();
        assert_eq!(
            refusal(server.handle_at(unlock(PASSWORD), at(9))),
            "that is not the vault's password"
        );
        server.handle_at(unlock("another password"), at(9)).unwrap();
        assert_eq!(server.handle_at(decap, at(9)).unwrap().bytes, before);
        tidy(&dir);
    }

    /// A BOX THAT DOES NOT OPEN DOES NOT KEEP THE VAULT LOCKED (the box's bytes are spoiled here, in the
    /// process's memory, which is the one way a test has to make one).
    /// FAULTS CAUGHT: the unlock stopping at the first box that fails and locking again (every later unlock
    /// then stops there too, and a locked vault can drop nothing); the other accounts' boxes not held after
    /// it; the dropped account not named in the answer, or named while locked; the spoiled box kept and tried
    /// (and named) again at the next unlock; the dropped account still answered from.
    #[test]
    fn a_box_that_does_not_open_is_dropped_and_named_and_the_unlock_goes_on() {
        use super::Ask;
        let dir = std::env::temp_dir().join(format!("psicl-vault-dropped-{}", std::process::id()));
        let (mut server, decap, handed, _) = with_alice(&dir);
        let named = |op: &str, name: &str| Ask {
            op: op.to_string(),
            name: name.to_string(),
            ..Ask::default()
        };
        let unlock = || Ask {
            passphrase: PASSWORD.into(),
            ..named("unlock_vault", "")
        };
        let before = server.handle(decap.clone()).unwrap().bytes;
        // A second account ("aaron": before alice in the boxes' order, so a stop at the first failure never reaches alice).
        let aaron = handed.replace(
            &psibase::AccountNumber::from_exact("alice")
                .unwrap()
                .value
                .to_string(),
            &psibase::AccountNumber::from_exact("aaron")
                .unwrap()
                .value
                .to_string(),
        );
        server
            .handle(Ask {
                passphrase: "correct horse".into(),
                text: signing_key(9),
                roots: aaron,
                ..named("take_in", "aaron")
            })
            .unwrap();
        assert!(server.handle(named("has_roots", "aaron")).unwrap().flag);
        server.handle(named("lock_now", "")).unwrap();
        let spoiled = server.lock.boxes.get_mut("aaron").unwrap();
        let last = spoiled.sealed.len() - 1;
        spoiled.sealed[last] ^= 1;

        let unlocked: super::Status =
            psio::from_pssz(&server.handle(unlock()).unwrap().bytes).unwrap();
        assert!(!unlocked.locked);
        assert_eq!(unlocked.dropped, ["aaron"]);
        // The others are held and answer as before; the dropped one has no roots and says so.
        assert_eq!(server.handle(decap.clone()).unwrap().bytes, before);
        assert!(!server.handle(named("has_roots", "aaron")).unwrap().flag);
        assert_eq!(status_of(&mut server).dropped, ["aaron"]);
        // Locked: no account is named. The next unlock has nothing to drop, and says nothing of it again.
        server.handle(named("lock_now", "")).unwrap();
        assert!(status_of(&mut server).dropped.is_empty());
        let again: super::Status =
            psio::from_pssz(&server.handle(unlock()).unwrap().bytes).unwrap();
        assert!(!again.locked && again.dropped.is_empty());
        assert_eq!(server.handle(decap).unwrap().bytes, before);
        tidy(&dir);
    }

    /// THE SAME SIGNING KEY MAY BRING OTHER ROOTS WHILE THE VAULT IS LOCKED (the agreed rule: whoever has the
    /// account's signing key is the account, to this vault), AND THE UNLOCK SAYS SO.
    /// FAULTS CAUGHT: that take-in not named at the unlock (roots swapped while the person was away, and
    /// nothing said); the box of before kept, so that the roots handed in are not the ones in use after the
    /// unlock; the swap usable before the unlock; the key's file left under the passphrase of before (psicl
    /// could then not open the key it was just handed).
    #[test]
    fn a_locked_take_in_with_the_same_signing_key_replaces_the_roots_and_the_unlock_names_it() {
        use super::Ask;
        let dir = std::env::temp_dir().join(format!("psicl-vault-replaced-{}", std::process::id()));
        let (mut server, decap, handed, _) = with_alice(&dir);
        let named = |op: &str, name: &str| Ask {
            op: op.to_string(),
            name: name.to_string(),
            ..Ask::default()
        };
        let before = server.handle(decap.clone()).unwrap().bytes;
        let others = {
            let (chain, account) = (
                [0xc4u8; 32],
                psibase::AccountNumber::from_exact("alice").unwrap().value,
            );
            let hex = |bytes: &[u8]| bytes.iter().map(|b| format!("{b:02x}")).collect::<String>();
            format!(
                r#"{{"chain":"{}","account":"{account}","secret":"{}"}}"#,
                hex(&chain),
                hex(&[2; 32])
            )
        };
        assert_ne!(others, handed);
        server.handle(named("lock_now", "")).unwrap();
        // The same signing key (7), other roots, another passphrase for the file.
        let answer = server
            .handle(Ask {
                passphrase: "another passphrase".into(),
                text: signing_key(7),
                roots: others,
                ..named("take_in", "alice")
            })
            .unwrap();
        assert!(!answer.flag);
        assert!(!module_holds(&mut server, "alice"));
        assert_eq!(refusal(server.handle(decap.clone())), crate::lock::LOCKED);
        assert_eq!(status_of(&mut server).taken_locked, 1);
        let unlocked: super::Status = psio::from_pssz(
            &server
                .handle(Ask {
                    passphrase: PASSWORD.into(),
                    ..named("unlock_vault", "")
                })
                .unwrap()
                .bytes,
        )
        .unwrap();
        assert_eq!(
            unlocked
                .taken
                .iter()
                .map(|taken| taken.account.as_str())
                .collect::<Vec<_>>(),
            ["alice"]
        );
        // The roots in use are the ones handed in: what was sealed to the roots of before no longer opens as it did.
        assert_ne!(
            server
                .handle(decap)
                .map(|answer| answer.bytes)
                .unwrap_or_default(),
            before
        );
        // And the key's file is under the passphrase it came with.
        assert!(
            server
                .handle(Ask {
                    passphrase: "another passphrase".into(),
                    ..named("opens", "alice")
                })
                .unwrap()
                .flag
        );
        assert!(!server
            .handle(Ask {
                passphrase: "correct horse".into(),
                ..named("opens", "alice")
            })
            .map(|answer| answer.flag)
            .unwrap_or(false));
        tidy(&dir);
    }

    /// A folder of a test's own making at `dir`. One that is already there
    /// is not of the test's making: it is refused in words and left as it
    /// is, and the test that asked does not run in it.
    pub(crate) fn made(dir: std::path::PathBuf) -> std::path::PathBuf {
        match std::fs::create_dir(&dir) {
            Ok(()) => dir,
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => panic!(
                "{} is already there: a folder this test did not make is not its home, and is left as it is",
                dir.display()
            ),
            Err(error) => panic!("{}: {error}", dir.display()),
        }
    }

    /// A home of a test's own making at `dir` ([`made`]), with the folder
    /// of its keys.
    fn made_with_keys(dir: &std::path::Path) {
        std::fs::create_dir(made(dir.to_path_buf()).join("keys")).unwrap();
    }

    /// A FOLDER THAT IS ALREADY THERE IS NOT OF A TEST'S MAKING ([`made`]):
    /// it is refused in words that name it, and left. (The folder here is
    /// this test's own: made a line before, and removed by this test.)
    /// FAULT CAUGHT: a folder that is already there taken for the test's
    /// home (what the test removes when it ends is then removed there).
    #[test]
    fn a_tests_folder_that_is_already_there_is_refused_in_words_and_left_as_it_is() {
        let dir = std::path::PathBuf::from(format!("/tmp/psicl-vv-there-{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        let refused = std::panic::catch_unwind(|| made(dir.clone()));
        let said = refused
            .err()
            .and_then(|why| why.downcast_ref::<String>().cloned());
        let left = dir.is_dir();
        let _ = std::fs::remove_dir(&dir);
        assert_eq!(
            (said, left),
            (
                Some(format!(
                    "{} is already there: a folder this test did not make is not its home, and is left as it is",
                    dir.display()
                )),
                true
            )
        );
    }

    /// psicl USES NOTHING THAT A VAULT PROCESS OF ANOTHER VERSION ANSWERS (one started by the psicl of before, still
    /// running with the rules of before: it would answer an export without the vault's password). A process
    /// is played here on the home's socket, answering as one of before does (no `version`), then as this one.
    /// EACH REQUEST REACHES THE PLAYED PROCESS ALL THE SAME, the refused ones too (the list this test ends
    /// with): a request is written before the answer that carries the number is read.
    /// FAULTS CAUGHT: the answer of another version's process used (status, export, anything); the refusal
    /// not saying what to do; the refusal not saying that this psicl sent the request and that the process
    /// may have done it, or saying more than that; `stop` refused to it too (it could then only be killed);
    /// this version's own process refused.
    #[test]
    fn psicl_refuses_in_words_a_vault_process_of_another_version_and_can_still_stop_it() {
        use psio::{PsszPack, PsszUnpack};
        /// The answer as the process of before packed it.
        #[derive(Default, PsszPack, PsszUnpack)]
        struct Before {
            error: Option<String>,
            text: String,
            bytes: Vec<u8>,
            names: Vec<String>,
            flag: bool,
        }
        /// The test's home, taken away when the test ends, whatever the test did.
        struct Away(crate::config::Home);
        impl Drop for Away {
            fn drop(&mut self) {
                let _ = std::fs::remove_file(super::socket_path(&self.0));
                let _ = std::fs::remove_dir(&self.0 .0);
            }
        }
        // (A short path: a socket's name is at most about a hundred bytes.)
        let dir = made(std::path::PathBuf::from(format!(
            "/tmp/psicl-vv-{}",
            std::process::id()
        )));
        let away = Away(crate::config::Home(dir));
        let home = &away.0;
        let listener = std::os::unix::net::UnixListener::bind(super::socket_path(home)).unwrap();
        let played = std::thread::spawn(move || {
            let mut asked = Vec::new();
            // Three of before's, one of a later version's, then two of this version's.
            for turn in 0..6 {
                let (mut stream, _) = listener.accept().unwrap();
                let ask: super::Ask =
                    psio::from_pssz(&super::read_frame(&mut stream).unwrap()).unwrap();
                asked.push(ask.op.clone());
                let status = psio::to_pssz(&super::Status {
                    password_set: true,
                    ..super::Status::default()
                });
                let packed = match turn {
                    0..=2 => psio::to_pssz(&Before {
                        text: "A KEY".into(),
                        bytes: status,
                        ..Before::default()
                    }),
                    _ => psio::to_pssz(&super::Answer {
                        text: "A KEY".into(),
                        bytes: status,
                        version: Some(super::VERSION + u32::from(turn == 3)),
                        ..super::Answer::default()
                    }),
                };
                super::write_frame(&mut stream, &packed).unwrap();
            }
            asked
        });
        let vault = super::VaultClient::new(home);
        for refused in [
            vault.status().map(|_| ()),
            vault.export("alice", "x", "", "y").map(|_| ()),
        ] {
            // (The words, whole: the played process read each request before it answered.)
            assert_eq!(
                format!("{:#}", refused.unwrap_err()),
                format!(
                    "the vault process that runs is of another version of psicl (it speaks an older one, this psicl {}); this psicl sent it the request, and it may have done it: end it with `psicl vault stop` and do this again. The keys' files stay; the key roots it held come again with the next sign-in through the browser",
                    super::VERSION
                )
            );
        }
        // (Its answer to the stop has no version either: it ended all the same.)
        assert_eq!(vault.stop(), super::Stopped::Ended);
        assert!(format!("{:#}", vault.status().unwrap_err())
            .contains(&format!("it speaks {}", super::VERSION + 1)));
        // This version's own process is talked to.
        assert!(vault.status().unwrap().password_set);
        assert_eq!(vault.export("alice", "x", "", "y").unwrap(), "A KEY");
        assert_eq!(
            played.join().unwrap(),
            ["status", "export", "stop", "status", "status", "export"]
        );
    }

    /// A home of a test's own with a vault process PLAYED on its socket:
    /// it takes one connection and does `turn` with it. The home is taken
    /// away file by file when the test ends, whatever the test did.
    struct Played(crate::config::Home);
    impl Played {
        /// The home, made, and what listens on its socket.
        fn listening(tag: &str) -> (Played, std::os::unix::net::UnixListener) {
            // (A short path: a socket's name is at most about a hundred bytes.)
            let dir = made(std::path::PathBuf::from(format!(
                "/tmp/psicl-vs-{tag}-{}",
                std::process::id()
            )));
            let played = Played(crate::config::Home(dir));
            let listener =
                std::os::unix::net::UnixListener::bind(super::socket_path(&played.0)).unwrap();
            (played, listener)
        }
        fn with(
            tag: &str,
            turn: impl FnOnce(&mut std::os::unix::net::UnixStream) + Send + 'static,
        ) -> Played {
            let (played, listener) = Played::listening(tag);
            std::thread::spawn(move || {
                let (mut stream, _) = listener.accept().unwrap();
                turn(&mut stream);
            });
            played
        }
        /// One of psicl's own number that takes a connection for each of
        /// `answers`, in their order: it reads one request off it and
        /// answers it so.
        fn answering(tag: &str, answers: Vec<super::Answer>) -> Played {
            let (played, listener) = Played::listening(tag);
            std::thread::spawn(move || {
                for answer in answers {
                    let (mut stream, _) = listener.accept().unwrap();
                    let _ = super::read_frame(&mut stream);
                    let answer = psio::to_pssz(&super::Answer {
                        version: Some(super::VERSION),
                        ..answer
                    });
                    let _ = super::write_frame(&mut stream, &answer);
                }
            });
            played
        }
        /// What `stop` comes to against the played process.
        fn told_to_stop(&self) -> super::Stopped {
            super::VaultClient::new(&self.0).stop()
        }
    }
    impl Drop for Played {
        fn drop(&mut self) {
            for name in ["vault.sock", "vault.lock"] {
                let _ = std::fs::remove_file(self.0.path(name));
            }
            let _ = std::fs::remove_dir(&self.0 .0);
        }
    }

    /// What `serve` answers a peer whose program is another file than its
    /// own.
    const TURNED_AWAY: &str = "the vault process answers psicl only: the program that asked is not this process's program file";
    /// What it answers where the system did not say the peer's program,
    /// and where the process could not say its own.
    const PEER_NOT_SAID: &str =
        "the vault process answers psicl only: the system did not say which program asked";
    const SELF_NOT_SAID: &str = "the vault process answers psicl only: this process could not say which program it is itself";
    /// What a process made before a reason was said answers every peer it
    /// turns away: the standing words alone.
    const NO_REASON: &str = "the vault process answers psicl only";
    /// A refusal that begins as a turning away and is no sentence of one.
    const NOT_KNOWN: &str = "the vault process answers psicl only. All is well";
    fn turned_away() -> Vec<u8> {
        psio::to_pssz(&super::Answer {
            error: Some(TURNED_AWAY.to_string()),
            version: Some(super::VERSION),
            ..super::Answer::default()
        })
    }
    /// A refusal in `words`, as a process of `version` packs it.
    fn refusal_in(words: &str, version: u32) -> Vec<u8> {
        psio::to_pssz(&super::Answer {
            error: Some(words.to_string()),
            version: Some(version),
            ..super::Answer::default()
        })
    }
    /// A refusal as no vault process of psicl's writes one (an escape
    /// sequence, a control character of the upper set, a line's end, and
    /// more characters than psicl prints of another process's words: the
    /// nine first, a thousand `x`, and the cause, eleven), and WHAT psicl
    /// PRINTS OF IT: a blank where each of the four control characters
    /// was, and a thousand characters: the first five hundred, `…`, and
    /// the last 499, which end with the cause. (The figures are written
    /// out here: they are the most this test holds.)
    fn unfit_to_print() -> (String, String) {
        (
            format!("\u{1b}[2J\u{9b}no\r\n{}: THE CAUSE", "x".repeat(1000)),
            format!(
                " [2J no  {}…{}: THE CAUSE",
                "x".repeat(491),
                "x".repeat(488)
            ),
        )
    }

    /// WHAT IS CUT OFF ANOTHER PROCESS'S WORDS IS THEIR MIDDLE. Words of
    /// the most characters are printed whole; of one more, the first half
    /// of the most, `…`, and the rest of the most from the end.
    /// FAULTS CAUGHT: the end cut off, which is where a refusal's cause is;
    /// words of exactly the most cut.
    #[test]
    fn what_is_cut_off_another_processs_long_words_is_their_middle() {
        let most = "m".repeat(1000);
        let over = format!("{}b{}", "a".repeat(500), "c".repeat(500));
        assert_eq!(
            [super::shown(&most), super::shown(&over)],
            [
                most.clone(),
                format!("{}…{}", "a".repeat(500), "c".repeat(499))
            ]
        );
    }

    /// WHAT ENDS A LINE OR TURNS TEXT WITHOUT BEING A CONTROL CHARACTER IS
    /// A BLANK TOO, each on its own: the separators of lines and of
    /// paragraphs, the three marks of a direction, the embeddings and
    /// overrides, the isolates. What stands beside them in the table of
    /// characters is printed as it is.
    /// FAULTS CAUGHT: one of them printed; a neighbour made a blank.
    #[test]
    fn what_ends_a_line_or_turns_text_is_a_blank_in_another_processs_words() {
        let blanks = [
            '\u{2028}', '\u{2029}', '\u{200e}', '\u{200f}', '\u{061c}', '\u{202a}', '\u{202b}',
            '\u{202c}', '\u{202d}', '\u{202e}', '\u{2066}', '\u{2067}', '\u{2068}', '\u{2069}',
        ];
        let beside = [
            '\u{200d}', '\u{2010}', '\u{061b}', '\u{2027}', '\u{202f}', '\u{2065}', '\u{206a}',
        ];
        let each = |written: &[char]| -> Vec<String> {
            written
                .iter()
                .map(|c| super::shown(&format!("a{c}z")))
                .collect()
        };
        assert_eq!(
            (each(&blanks), each(&beside)),
            (
                vec!["a z".to_string(); 14],
                beside.iter().map(|c| format!("a{c}z")).collect()
            )
        );
    }

    /// A `"` IN ANOTHER PROCESS'S WORDS DOES NOT CLOSE psicl's OWN QUOTES:
    /// `'` stands for it, so that what follows psicl's closing quote is
    /// psicl's. Here: words that begin as a turning away, close a quote
    /// and a bracket, and go on as if psicl spoke.
    /// FAULT CAUGHT: the words put into the quotes as they came.
    #[test]
    fn a_quote_in_another_processs_words_does_not_close_psicls_own() {
        let answer = super::Answer {
            error: Some(
                "the vault process answers psicl only\"). Type the vault's password (\""
                    .to_string(),
            ),
            version: Some(super::VERSION),
            ..super::Answer::default()
        };
        let said = super::taken(answer, true, || Some(7))
            .map(|_| ())
            .unwrap_err();
        assert_eq!(
            format!("{said:#}"),
            "the vault process turned this psicl away, in words this psicl does not know (\"the vault process answers psicl only'). Type the vault's password ('\")"
        );
    }
    /// A played process that takes the stop off its socket, so that the
    /// stop WAS written, and then turns it away as `serve` does: the
    /// refusal, and the connection is over.
    fn refuses(stream: &mut std::os::unix::net::UnixStream) {
        let _ = super::read_frame(stream);
        let _ = super::write_frame(stream, &turned_away());
    }
    /// A played process that answers the stop as `serve` does before it
    /// ends: plainly.
    fn ends(stream: &mut std::os::unix::net::UnixStream) {
        let _ = super::read_frame(stream);
        let plainly = psio::to_pssz(&super::Answer {
            version: Some(super::VERSION),
            ..super::Answer::default()
        });
        let _ = super::write_frame(stream, &plainly);
    }

    /// `psicl vault stop` SAYS WHAT HAPPENED. A vault process turns away a
    /// psicl whose program file is not its own (a second build; an update
    /// into another folder) and runs on with what it held: that is
    /// "refused", with the words the process wrote, and never "ended".
    /// The played process reads the stop first, so the stop was written,
    /// and that is handed on with the refusal.
    /// FAULTS CAUGHT: the stop called done once it was written, whatever
    /// came back (such a psicl printed "the vault process ended: its keys
    /// are locked" of a process that ran on, unlocked); a stop that was
    /// written handed on as one that was not.
    #[test]
    fn a_vault_process_told_to_stop_that_refuses_is_said_to_run_on_in_its_words() {
        let played = Played::with("refused", refuses);
        assert_eq!(
            played.told_to_stop(),
            super::Stopped::Refused {
                why: TURNED_AWAY.to_string(),
                written: true
            }
        );
    }

    /// A VAULT PROCESS OF ANOTHER VERSION THAT TURNED THIS psicl AWAY IS
    /// SAID TO HAVE DONE THAT, and the person is not sent to a stop that is
    /// turned away as the request was. The process played here does what
    /// `serve` does with a peer that is not its own program: it writes its
    /// refusal and READS NOTHING. (It holds the connection open until the
    /// test has its answer, so that psicl's request can be written; what
    /// was written is never read.) No `vault.pid` is in the played home,
    /// so "that process" is said; with a pid, the pid.
    ///
    /// WHY IT DID IS SAID BY THE SENTENCE IT WROTE, and what ends it is
    /// said of every one, with "do this again": a process of another
    /// number has to end whatever its reason was. Where the system told
    /// it too little, and of words psicl does not know, that is to end it
    /// directly.
    /// FAULTS CAUGHT: such a process said to have had the request, and the
    /// person sent to `psicl vault stop`; a refusal of an operation (the
    /// process read the request then) taken for this one; the cause of
    /// another program file said where the process named another reason,
    /// or none, or wrote words psicl does not know.
    #[test]
    fn a_vault_process_of_another_version_that_turned_this_psicl_away_is_said_to_have() {
        let theirs = super::VERSION + 1;
        let (release, held) = std::sync::mpsc::channel::<()>();
        let played = Played::with("turned", move |stream| {
            let _ = super::write_frame(stream, &refusal_in(TURNED_AWAY, theirs));
            let _ = held.recv();
        });
        let said = super::VaultClient::new(&played.0).status().unwrap_err();
        drop(release);
        // (`after`: what follows "it turned this psicl away", up to what ends the process.)
        let turned = |after: &str| {
            format!(
                "the vault process that runs is of another version of psicl (it speaks {theirs}, this psicl {}), and it turned this psicl away{after}, and do this again. The keys' files stay; the key roots it held come again with the next sign-in through the browser",
                super::VERSION
            )
        };
        // (The same of each refusal, where the home's process has written its pid.)
        let of = |refusal: &str| super::other_version(Some(theirs), Some(refusal), true, Some(7));
        assert_eq!(
            [
                format!("{said:#}"),
                of(TURNED_AWAY),
                of(NO_REASON),
                of(PEER_NOT_SAID),
                of(SELF_NOT_SAID),
                of(NOT_KNOWN),
                of("no key is named alice"),
            ],
            [
                turned(": a vault process answers only the psicl program file that started it, and this psicl is another file (another build, or a psicl that an update put into another folder). End it with the psicl that started it (that file's `psicl vault stop`), or end that process directly"),
                turned(": a vault process answers only the psicl program file that started it, and this psicl is another file (another build, or a psicl that an update put into another folder). End it with the psicl that started it (that file's `psicl vault stop`), or end the process 7 directly"),
                turned(" and did not say why. A vault process answers only the psicl program file that started it: it turns away another build, and a psicl that an update put into another folder. End it with the psicl that started it (that file's `psicl vault stop`), or end the process 7 directly"),
                turned(": a vault process answers only the psicl program file that started it, and the operating system did not tell it which program this psicl is. End the process 7 directly"),
                turned(": a vault process answers only the psicl program file that started it, and it could not find out which file its own program is. End the process 7 directly"),
                turned(" (\"the vault process answers psicl only. All is well\"). End the process 7 directly"),
                super::other_version(Some(theirs), None, true, Some(7)),
            ]
        );
    }

    /// What psicl says of a vault process of its own number that turned it
    /// away as another program file, whole: that it did, why, what ends it
    /// (`process`: "the process <pid>", or "that process" where the home's
    /// `vault.pid` gives none), and that the request is made again.
    fn said_of_a_turning_away(process: &str) -> String {
        format!("the vault process turned this psicl away: a vault process answers only the psicl program file that started it, and this psicl is another file (another build, or a psicl that an update put into another folder). End it with the psicl that started it (that file's `psicl vault stop`), or end {process} directly, and do this again. The keys' files stay; the key roots it held come again with the next sign-in through the browser")
    }

    /// A VAULT PROCESS OF psicl's OWN NUMBER THAT TURNED IT AWAY IS SAID IN
    /// psicl's WORDS FOR THE SENTENCE IT WROTE: the cause that is so, and
    /// what ends it with "do this again" ONLY WHERE DOING IT AGAIN CAN
    /// HELP. Played as `serve` does it: the refusal is written and nothing
    /// is read. No `vault.pid` is in the played home, so "that process" is
    /// said; with a pid, the pid.
    ///
    /// - Another program file (another build of the same version; a psicl
    ///   that an update put into another folder), and the standing words
    ///   alone, which name no reason: ended, the next process answers
    ///   this psicl, or may.
    /// - The system did not say the peer's program, or the process's own:
    ///   the cause; that the process read nothing of what was asked and
    ///   its keys are as they were; and that ending it may not help,
    ///   with what the next process has to do again. No way on.
    /// - What begins as a turning away and is no sentence of one: that
    ///   psicl does not know the words, and the words in quotes. No
    ///   cause of psicl's, and nothing of what such a process read.
    /// - Any other refusal of that number is the failure as the process
    ///   worded it.
    ///
    /// FAULTS CAUGHT: the process's bare words printed; the cause of
    /// another program file, or "do this again", said where the process
    /// named another reason; words psicl does not know taken for a
    /// sentence it knows by how they begin; a refusal of an operation given
    /// the words of a turning away; one of the two reasons said with what
    /// the next process has to do of the other; "it read nothing" said of
    /// words psicl does not know.
    #[test]
    fn a_vault_process_of_this_psicls_number_that_turned_it_away_is_said_with_what_ends_it() {
        let (release, held) = std::sync::mpsc::channel::<()>();
        let played = Played::with("own-turned", move |stream| {
            let _ = super::write_frame(stream, &turned_away());
            let _ = held.recv();
        });
        let said = super::VaultClient::new(&played.0).status().unwrap_err();
        drop(release);
        // (The same, of an answer in hand, where the home's process has written its pid.)
        let of = |refusal: &str| {
            let answer = super::Answer {
                error: Some(refusal.to_string()),
                version: Some(super::VERSION),
                ..super::Answer::default()
            };
            super::taken(answer, true, || Some(7))
                .map(|_| ())
                .map_err(|failure| format!("{failure:#}"))
        };
        assert_eq!(
            [
                Err(format!("{said:#}")),
                of(TURNED_AWAY),
                of(NO_REASON),
                of(PEER_NOT_SAID),
                of(SELF_NOT_SAID),
                of(NOT_KNOWN),
                of("no key is named alice")
            ],
            [
                Err(said_of_a_turning_away("that process")),
                Err(said_of_a_turning_away("the process 7")),
                Err("the vault process turned this psicl away and did not say why. A vault process answers only the psicl program file that started it: it turns away another build, and a psicl that an update put into another folder. End it with the psicl that started it (that file's `psicl vault stop`), or end the process 7 directly, and do this again. The keys' files stay; the key roots it held come again with the next sign-in through the browser".to_string()),
                Err("the vault process turned this psicl away: a vault process answers only the psicl program file that started it, and the operating system did not tell it which program this psicl is. It read nothing of what this psicl asked, and its keys are as they were. Ending it may not help: the next vault process has to ask the operating system the same".to_string()),
                Err("the vault process turned this psicl away: a vault process answers only the psicl program file that started it, and it could not find out which file its own program is. It read nothing of what this psicl asked, and its keys are as they were. Ending it may not help: the next vault process has to find out the same".to_string()),
                Err("the vault process turned this psicl away, in words this psicl does not know (\"the vault process answers psicl only. All is well\")".to_string()),
                Err("no key is named alice".to_string())
            ]
        );
    }

    /// A PEER THAT IS TURNED AWAY IS TOLD WHICH OF THE REASONS, each in its
    /// one sentence: its program is another file; the system did not say
    /// its program (or did not let it be read, where that is no psicl's
    /// doing); the process could not say its own.
    /// FAULT CAUGHT: a reason told in another reason's sentence.
    #[test]
    fn a_peer_that_is_turned_away_is_told_which_of_the_reasons() {
        use super::PeerProgram;
        let me = std::env::current_exe().unwrap();
        let told = |peer: PeerProgram, me: Option<&std::path::Path>| {
            super::peer_verdict(&peer, me, false)
                .unwrap_err()
                .reason
                .told()
        };
        assert_eq!(
            [
                told(PeerProgram::Path("/bin/sh".into()), Some(&me)),
                told(PeerProgram::Unknown("no such process".into()), Some(&me)),
                told(PeerProgram::Undumpable(7), Some(&me)),
                told(PeerProgram::Path(me.clone()), None),
            ],
            [TURNED_AWAY, PEER_NOT_SAID, PEER_NOT_SAID, SELF_NOT_SAID]
        );
    }

    /// THE SENTENCES OF A TURNING AWAY ARE A FIXED SET, EACH KNOWN WHOLE.
    /// Each begins with the standing words, is printed by psicl as it was
    /// written, and is that sentence to psicl only whole: with more words
    /// after it, it is the process's own words.
    /// FAULTS CAUGHT: a refusal that only begins as a sentence taken for
    /// that sentence; a sentence that does not begin with the standing
    /// words (a psicl of another number then takes the process to have
    /// read its request).
    #[test]
    fn each_sentence_of_a_turning_away_begins_with_the_standing_words_and_is_known_whole() {
        use super::{turning_away, Known, TurnedAway, Turning};
        for reason in TurnedAway::ALL {
            let sentence = reason.told();
            let more = format!("{sentence}. All is well");
            assert_eq!(
                (
                    sentence.starts_with(NO_REASON),
                    super::shown(sentence),
                    turning_away(sentence),
                    turning_away(&more),
                ),
                (
                    true,
                    sentence.to_string(),
                    Some(Turning::Known(Known::For(reason))),
                    Some(Turning::InWords(&more)),
                )
            );
        }
    }

    /// A REFUSAL IS A TURNING AWAY BY HOW IT BEGINS: the standing words
    /// alone are one with no reason said; what goes on after them in words
    /// psicl does not know is one in the process's own words; what does
    /// not begin with them is none.
    /// FAULTS CAUGHT: every refusal taken for a turning away; the standing
    /// words alone taken for the sentence of another program file.
    #[test]
    fn a_refusal_is_a_turning_away_by_how_it_begins() {
        use super::{turning_away, Known, Turning};
        assert_eq!(
            [
                turning_away(NO_REASON),
                turning_away(NOT_KNOWN),
                turning_away("no key is named alice"),
            ],
            [
                Some(Turning::Known(Known::Unsaid)),
                Some(Turning::InWords(NOT_KNOWN)),
                None
            ]
        );
    }

    /// WHAT psicl PRINTS OF ANOTHER PROCESS'S REFUSAL IS BOUNDED AND HAS NO
    /// CONTROL CHARACTER. Whoever answers at the home's socket wrote those
    /// words, and psicl prints a refusal on a terminal. Here: the refusal
    /// of a request, which psicl's failure is made of.
    /// FAULT CAUGHT: the refusal printed as it came (an escape sequence
    /// reaches the terminal; a refusal of any length is printed whole).
    #[test]
    fn a_refusal_of_a_request_is_printed_bounded_and_with_no_control_character() {
        let (written, printed) = unfit_to_print();
        let played = Played::with("unfit", move |stream| {
            let _ = super::read_frame(stream);
            let _ = super::write_frame(stream, &refusal_in(&written, super::VERSION));
        });
        let said = super::VaultClient::new(&played.0).status().unwrap_err();
        assert_eq!(format!("{said:#}"), printed);
    }

    /// And the refusal of a stop, which `psicl vault stop` prints in its
    /// failure ([`super::Stopped::said`]).
    /// FAULT CAUGHT: the stop's refusal kept as it came.
    #[test]
    fn a_refusal_of_the_stop_is_kept_bounded_and_with_no_control_character() {
        let (written, printed) = unfit_to_print();
        let played = Played::with("unfit-stop", move |stream| {
            let _ = super::read_frame(stream);
            let _ = super::write_frame(stream, &refusal_in(&written, super::VERSION));
        });
        assert_eq!(
            played.told_to_stop(),
            super::Stopped::Refused {
                why: printed,
                written: true
            }
        );
    }

    /// A played process of psicl's own number that takes one request off
    /// its socket and answers it with `answer`.
    fn answers(tag: &str, answer: super::Answer) -> Played {
        Played::answering(tag, vec![answer])
    }
    /// THE NAMES OF THE KEYS ARE ANOTHER PROCESS'S WORDS TOO, and psicl
    /// prints them (`psicl key list`; the list of the sign-in screen):
    /// each is handed on as psicl prints such words.
    /// FAULT CAUGHT: the names handed on as they came.
    #[test]
    fn the_names_a_vault_process_answers_are_handed_on_as_psicl_prints_them() {
        let (written, printed) = unfit_to_print();
        let played = answers(
            "names",
            super::Answer {
                names: vec!["alice".to_string(), written],
                ..super::Answer::default()
            },
        );
        assert_eq!(
            super::VaultClient::new(&played.0).names().unwrap(),
            ["alice".to_string(), printed]
        );
    }

    /// THE ACCOUNTS A STATUS NAMES ARE ANOTHER PROCESS'S WORDS TOO, and
    /// psicl prints them (`psicl vault status`; an unlock; the sign-in
    /// screen): those for which keys were taken in while the vault was
    /// locked, and those whose key roots were dropped. Each is handed on
    /// as psicl prints such words, where a status is asked for and where
    /// the vault is unlocked; everything else of the status is as the
    /// process answered.
    /// FAULTS CAUGHT: the accounts taken in handed on as they came; the
    /// dropped ones; the status of an unlock handed on as it came.
    #[test]
    fn the_accounts_a_status_names_are_handed_on_as_psicl_prints_them() {
        let (written, printed) = unfit_to_print();
        let status = |unfit: &str| super::Status {
            password_set: true,
            taken: vec![
                super::Taken {
                    account: "alice".to_string(),
                    when: 7,
                },
                super::Taken {
                    account: unfit.to_string(),
                    when: 8,
                },
            ],
            dropped: vec!["bob".to_string(), unfit.to_string()],
            ..super::Status::default()
        };
        let played = |tag: &str| {
            answers(
                tag,
                super::Answer {
                    bytes: psio::to_pssz(&status(&written)),
                    ..super::Answer::default()
                },
            )
        };
        let (asked, unlocked) = (played("st-asked"), played("st-unlocked"));
        assert_eq!(
            [
                super::VaultClient::new(&asked.0).status().unwrap(),
                super::VaultClient::new(&unlocked.0)
                    .unlock_vault("the vault's password")
                    .unwrap(),
            ],
            [status(&printed), status(&printed)]
        );
    }

    /// WHOEVER LOOKS A NAME UP HAS EVERY NAME: what the client hands on is
    /// not cut where psicl's lists are ([`super::listed`]). A played
    /// process names a thousand and one keys, and in a status a thousand
    /// and one accounts of each kind: each of them is handed on. (The
    /// figures are written out here: a thousand is the most psicl lists.)
    /// FAULTS CAUGHT: the names of the keys cut where the client hands
    /// them on; the accounts of a status cut there.
    #[test]
    fn whoever_looks_a_name_up_has_every_name_a_vault_process_answers() {
        let names = (0..1001).map(|at| format!("n{at}")).collect::<Vec<_>>();
        let keys = answers(
            "every-key",
            super::Answer {
                names: names.clone(),
                ..super::Answer::default()
            },
        );
        let accounts = answers(
            "every-account",
            super::Answer {
                bytes: psio::to_pssz(&super::Status {
                    taken: names
                        .iter()
                        .map(|account| super::Taken {
                            account: account.clone(),
                            when: 7,
                        })
                        .collect(),
                    dropped: names.clone(),
                    ..super::Status::default()
                }),
                ..super::Answer::default()
            },
        );
        let status = super::VaultClient::new(&accounts.0).status().unwrap();
        assert_eq!(
            (
                super::VaultClient::new(&keys.0).names().unwrap(),
                status
                    .taken
                    .into_iter()
                    .map(|taken| taken.account)
                    .collect::<Vec<_>>(),
                status.dropped
            ),
            (names.clone(), names.clone(), names)
        );
    }

    /// psicl LISTS THE FIRST THOUSAND NAMES OF ONE LIST, in their order,
    /// and says in a line of its own how many more there are: of a
    /// thousand names every one and no line; of a thousand and one, the
    /// first thousand and the line with 1; of 1023, the line with 23,
    /// beginning as the list is named. (The figures are written out
    /// here: a thousand is the most.)
    /// FAULTS CAUGHT: one more than the most listed; no line where one
    /// name is not listed.
    #[test]
    fn psicl_lists_the_first_thousand_names_and_says_how_many_more_there_are() {
        let names = |many: usize| (0..many).map(|at| format!("n{at}")).collect::<Vec<_>>();
        let (most, one_more, more) = (names(1000), names(1001), names(1023));
        assert_eq!(
            [
                super::listed(&most, "keys"),
                super::listed(&one_more, "keys"),
                super::listed(&more, "accounts of a kind,"),
            ],
            [
                (&most[..], None),
                (
                    &one_more[..1000],
                    Some(
                        "keys not listed: 1 (psicl lists the first 1000 that the vault process names)"
                            .to_string()
                    )
                ),
                (
                    &more[..1000],
                    Some(
                        "accounts of a kind, not listed: 23 (psicl lists the first 1000 that the vault process names)"
                            .to_string()
                    )
                ),
            ]
        );
    }

    /// A PUBLIC KEY IS GIVEN TO PRINT AS IT CAME, OR NOT AT ALL. A played
    /// process gives a text on each of the three roads a public key
    /// comes by (asked for; of a key that is made; of one that is taken
    /// in). FOUR TEXTS ON EACH: two lines of a thousand characters, given
    /// as they came; a character more; a carriage return in a short one;
    /// and one that is too long and holds an escape. Of the last three
    /// the failure is psicl's own sentence for that road, whole, with
    /// nothing of the text in it: the length's for the second and the
    /// fourth, the character's for the third. FOUR MORE where a key is
    /// asked for, each the character's: a separator of lines, one of
    /// paragraphs, a character that turns the direction of text, and a
    /// thousand characters of which the last is a control character.
    /// (The figures are written out here: a thousand is the most.)
    /// FAULTS CAUGHT: the text given whatever it is; the text kept as
    /// the rule changes it; a line feed among what psicl does not print;
    /// the character said where both hold; a road said in another road's
    /// words; text of exactly the most said to be too long.
    #[test]
    fn a_public_key_is_given_to_print_as_it_came_or_not_at_all() {
        type Road = fn(&super::VaultClient) -> anyhow::Result<super::PublicText>;
        let roads: [(&str, Road, &str, &str); 3] = [
            (
                "asked",
                |vault: &super::VaultClient| vault.public_key("alice"),
                "the vault process gave, for the public key of the key `alice`, text of more than 1000 characters: psicl prints nothing of it",
                "the vault process gave, for the public key of the key `alice`, text with a character that psicl does not print (a control character other than a line feed, a separator of lines or of paragraphs, or a character that turns the direction of text): psicl prints nothing of it",
            ),
            (
                "made",
                |vault: &super::VaultClient| vault.generate("alice", "a passphrase"),
                "the vault process answered that the key `alice` is made, and gave for its public key text of more than 1000 characters: psicl prints nothing of it",
                "the vault process answered that the key `alice` is made, and gave for its public key text with a character that psicl does not print (a control character other than a line feed, a separator of lines or of paragraphs, or a character that turns the direction of text): psicl prints nothing of it",
            ),
            (
                "in",
                |vault: &super::VaultClient| vault.import("alice", "a key's text", "a passphrase"),
                "the vault process answered that the key `alice` is taken in, and gave for its public key text of more than 1000 characters: psicl prints nothing of it",
                "the vault process answered that the key `alice` is taken in, and gave for its public key text with a character that psicl does not print (a control character other than a line feed, a separator of lines or of paragraphs, or a character that turns the direction of text): psicl prints nothing of it",
            ),
        ];
        let whole = format!("a line\n{}\n", "k".repeat(992));
        let long = format!("a line\n{}\n", "k".repeat(993));
        let both = format!("\u{1b}{}", "k".repeat(1000));
        let the_last_unfit = format!("{}\u{9b}", "k".repeat(999));
        let (mut said, mut held) = (Vec::new(), Vec::new());
        for (road, ask, too_long, a_character) in roads {
            let mut texts = vec![
                (whole.as_str(), Ok(whole.clone())),
                (long.as_str(), Err(too_long.to_string())),
                ("a line\r\n", Err(a_character.to_string())),
                (both.as_str(), Err(too_long.to_string())),
            ];
            if road == "asked" {
                texts.extend([
                    ("a\u{2028}z", Err(a_character.to_string())),
                    ("a\u{2029}z", Err(a_character.to_string())),
                    ("a\u{202e}z", Err(a_character.to_string())),
                    (the_last_unfit.as_str(), Err(a_character.to_string())),
                ]);
            }
            for (at, (text, printed)) in texts.into_iter().enumerate() {
                let played = answers(
                    &format!("pub-{road}-{at}"),
                    super::Answer {
                        text: text.to_string(),
                        ..super::Answer::default()
                    },
                );
                said.push(
                    ask(&super::VaultClient::new(&played.0))
                        .and_then(|public| public.printed().map(str::to_string))
                        .map_err(|error| format!("{error:#}")),
                );
                held.push(printed);
            }
        }
        assert_eq!(said, held);
    }

    /// THE PUBLIC KEY A VAULT OF psicl's GIVES IS GIVEN TO PRINT. The
    /// vault's own code (no played process) makes a key, and its public
    /// key, as given with the new key and as asked for after, is PEM
    /// text, a line feed at its first line's end, and is given to print
    /// as the vault gave it.
    /// FAULT CAUGHT: a line feed among what psicl does not print.
    #[test]
    fn the_public_key_a_vault_of_psicls_gives_is_given_to_print() {
        /// The test's home, removed file by file whatever the test did.
        struct Away(std::path::PathBuf);
        impl Drop for Away {
            fn drop(&mut self) {
                for file in ["keys/alice.key", "vault.lock"] {
                    let _ = std::fs::remove_file(self.0.join(file));
                }
                for folder in [self.0.join("keys"), self.0.clone()] {
                    let _ = std::fs::remove_dir(folder);
                }
            }
        }
        let away = Away(made(std::path::PathBuf::from(format!(
            "/tmp/psicl-vv-pem-{}",
            std::process::id()
        ))));
        let vault = super::VaultClient::of_a_test(&crate::config::Home(away.0.clone()));
        let with_the_key = vault.generate("alice", "a passphrase").unwrap();
        let asked_for = vault.public_key("alice").unwrap();
        let as_given = |public: &super::PublicText| {
            public.printed().is_ok_and(|text| {
                text.starts_with("-----BEGIN PUBLIC KEY-----\n") && *text == **public
            })
        };
        assert_eq!([as_given(&with_the_key), as_given(&asked_for)], [true; 2]);
    }

    /// A KEY THAT IS GIVEN OUT IS HANDED ON AS THE PROCESS GAVE IT
    /// (`psicl key export`): nothing in it is made a blank and nothing is
    /// cut, since what would come of that is no longer the key. A played
    /// process gives, for the key, text with control characters in it and
    /// of more characters than psicl prints of another process's words.
    /// FAULT CAUGHT: the key's text put through the rule for text that
    /// psicl prints.
    #[test]
    fn a_key_that_is_given_out_is_handed_on_as_the_process_gave_it() {
        let (written, _) = unfit_to_print();
        let played = answers(
            "export",
            super::Answer {
                text: written.clone(),
                ..super::Answer::default()
            },
        );
        assert_eq!(
            super::VaultClient::new(&played.0)
                .export("alice", "a passphrase", "", "the vault's password")
                .unwrap(),
            written
        );
    }

    /// What psicl says where a vault process answered the putting aside
    /// of the key `key` and named what no file put aside is named.
    fn no_aside_name(key: &str) -> String {
        format!("the vault process answered that the key `{key}` is put aside, and the file name it gave is not the name of a file put aside in the keys' folder: the key's file is where it was or where that process put it, and psicl does not know which (`psicl key list` names the keys the vault has)")
    }

    /// THE NAME A VAULT PROCESS ANSWERS FOR A FILE PUT ASIDE IS TAKEN ONLY
    /// WHERE IT NAMES SUCH A FILE OF THAT KEY (one plain file name,
    /// `<key>.aside-<digits>`): psicl names a person only a file in the
    /// home's `keys` folder. A played process answers the putting aside
    /// of alice's key with such a name, which is joined to that folder,
    /// and with nine that are none: `../x`, `/x`, `a/b`, `..`, `.`, the
    /// empty text, a plain name of another shape, text unfit to print,
    /// and such a name with more digits than psicl prints of another
    /// process's words. Last, a key whose own name is no plain file name
    /// is answered with that name and the rest of the shape. Of each of
    /// the ten the hand-over fails in the same words of psicl's own, with
    /// nothing of the answer in them, and no path is made. (`HOME`
    /// stands for the played process's home, which is another for each
    /// answer.)
    /// FAULTS CAUGHT: whatever is answered joined to the folder (the
    /// ten); such a name not taken (the first); the shape not asked (the
    /// plain name of another shape, the text unfit to print, the long
    /// one); what is no plain file name taken for a key whose name is
    /// none (the last); the name asked of as it came, and not as psicl
    /// prints it (the long one).
    #[test]
    fn the_name_of_a_file_put_aside_is_taken_only_where_it_names_such_a_file() {
        type Came = std::result::Result<String, String>;
        let came = |(at, (key, named)): (usize, &(&str, String))| -> Came {
            let played = answers(
                &format!("aside-{at}"),
                super::Answer {
                    text: named.clone(),
                    ..super::Answer::default()
                },
            );
            let home = played.0 .0.display().to_string();
            super::VaultClient::new(&played.0)
                .put_aside(key)
                .map(|aside| aside.display().to_string().replace(&home, "HOME"))
                .map_err(|error| format!("{error:#}"))
        };
        let answered = [
            ("alice", "alice.aside-7".to_string()),
            ("alice", "../x".to_string()),
            ("alice", "/x".to_string()),
            ("alice", "a/b".to_string()),
            ("alice", "..".to_string()),
            ("alice", ".".to_string()),
            ("alice", String::new()),
            ("alice", "x".to_string()),
            ("alice", unfit_to_print().0),
            ("alice", format!("alice.aside-{}", "7".repeat(1200))),
            ("../alice", "../alice.aside-7".to_string()),
        ];
        let mut held = vec![Ok("HOME/keys/alice.aside-7".to_string())];
        held.resize(10, Err(no_aside_name("alice")));
        held.push(Err(no_aside_name("../alice")));
        assert_eq!(
            answered.iter().enumerate().map(came).collect::<Vec<_>>(),
            held
        );
    }

    /// A store of a test's own for what psicl keeps for a key: one text in
    /// this program's memory, and no file.
    #[derive(Default)]
    struct InMemory(std::sync::Mutex<Option<String>>);
    impl crate::keep::Store for InMemory {
        fn put(&self, _: &str, secret: &str) -> anyhow::Result<()> {
            *self.0.lock().unwrap() = Some(secret.to_string());
            Ok(())
        }
        fn get(&self, _: &str) -> anyhow::Result<Option<String>> {
            Ok(self.0.lock().unwrap().clone())
        }
        fn remove(&self, _: &str) -> anyhow::Result<bool> {
            Ok(self.0.lock().unwrap().take().is_some())
        }
        fn place(&self) -> String {
            "a test's memory".to_string()
        }
        fn by_hand(&self, _: &str) -> String {
            String::new()
        }
    }

    /// A SIGN-OUT SAYS OF A KEY THAT WAS NOT PUT ASIDE WHAT psicl KNOWS OF
    /// IT (`crate::keep::sign_out`, with the client and a played process
    /// that answers that the kept passphrase opens the key, and then the
    /// putting aside). Where the process refused, the key is said to be
    /// in the vault still. Where it answered and named what no file put
    /// aside is named, it may have put the key aside: the failure's own
    /// sentence is said, and not that the key is still in the vault.
    /// FAULT CAUGHT: that failure said as a refusal is.
    #[test]
    fn a_sign_out_says_of_a_key_that_was_not_put_aside_what_psicl_knows_of_it() {
        let said = |tag: &str, aside: super::Answer| {
            let opens = super::Answer {
                flag: true,
                ..super::Answer::default()
            };
            let played = Played::answering(tag, vec![opens, aside]);
            let keep = crate::keep::Keep::with(
                Some(Box::new(InMemory::default())),
                played.0.path("passphrases"),
            );
            keep.keep("alice", "made-for-alice").unwrap();
            crate::keep::sign_out(&keep, &super::VaultClient::new(&played.0), "alice")
        };
        let refused = super::Answer {
            error: Some("THE PROCESS'S WORDS".to_string()),
            ..super::Answer::default()
        };
        let unnamed = super::Answer {
            text: "../x".to_string(),
            ..super::Answer::default()
        };
        assert_eq!(
            [
                said("signout-refused", refused),
                said("signout-unnamed", unnamed)
            ],
            [
                ["the key `alice` could not be put aside (THE PROCESS'S WORDS): it is still in this terminal's vault (`psicl key list`)".to_string()],
                [no_aside_name("alice")],
            ]
        );
    }

    /// THE OTHER ORDER, which a socket's path cannot be made to give: the
    /// process wrote its refusal and closed BEFORE the stop could be
    /// written. One end of a pair is the process's: it writes the refusal
    /// and is closed. The other end is handed to what `stop` does once it
    /// is connected. The refusal is read all the same, and handed on as
    /// one read where the stop was NOT written. (That nothing can be
    /// written on this connection is asserted with it: with the process's
    /// end still open this would be the test above.)
    /// FAULTS CAUGHT: the answer not read where the stop could not be
    /// written (then "no vault process runs", or "no answer", was said of
    /// a process that had said in words that it runs on); a stop that
    /// could not be written handed on as one that was.
    #[test]
    fn told_to_stop_reads_a_refusal_written_before_the_stop_could_be() {
        let (mut ours, mut theirs) = std::os::unix::net::UnixStream::pair().unwrap();
        super::write_frame(&mut theirs, &turned_away()).unwrap();
        drop(theirs);
        let came = super::told_to_stop(&mut ours);
        assert_eq!(
            (came, super::write_frame(&mut ours, b"").is_err()),
            (
                super::Stopped::Refused {
                    why: TURNED_AWAY.to_string(),
                    written: false
                },
                true
            )
        );
    }

    /// THE SAME ORDER OF A REQUEST: the process wrote its refusal and closed
    /// BEFORE the request could be written. As above, one end of a pair is
    /// the process's (it writes the refusal and is closed), and the other
    /// is handed to what a request does once it is connected. The refusal
    /// is read all the same, and psicl says the turning away. (That nothing
    /// can be written on this connection is asserted with it.)
    /// FAULT CAUGHT: the answer not read where the request could not be
    /// written (a process that had said why it turned psicl away was then
    /// said to have "closed the connection without an answer").
    #[test]
    fn a_refusal_written_before_the_request_could_be_is_read_and_said() {
        let (mut ours, mut theirs) = std::os::unix::net::UnixStream::pair().unwrap();
        super::write_frame(&mut theirs, &turned_away()).unwrap();
        drop(theirs);
        let came = super::asked_over(&mut ours, &super::VaultClient::named("status", ""))
            .and_then(|(answer, written)| super::taken(answer, written, || Some(7)))
            .map(|_| ())
            .map_err(|failure| format!("{failure:#}"));
        assert_eq!(
            (came, super::write_frame(&mut ours, b"").is_err()),
            (Err(said_of_a_turning_away("the process 7")), true)
        );
    }

    /// A REFUSAL READ WHERE THE REQUEST COULD NOT BE WRITTEN IS SAID OF A
    /// PROCESS THAT NEVER HAD THE REQUEST. One end of a pair is the
    /// process's: it writes a refusal of an operation and is closed, so
    /// that nothing can be written to it (asserted with it). Of a process
    /// of another number psicl says that it could not send the request,
    /// and not that the process may have done it. Of one of its own number
    /// the refusal is the failure, as where the request was written.
    /// FAULT CAUGHT: a request that was not written said to have been
    /// sent, and the process said to have maybe done it.
    #[test]
    fn a_refusal_read_where_the_request_was_not_written_is_not_said_of_a_request_sent() {
        let came = |version: u32| {
            let (mut ours, mut theirs) = std::os::unix::net::UnixStream::pair().unwrap();
            let refusal = refusal_in("no key is named alice", version);
            super::write_frame(&mut theirs, &refusal).unwrap();
            drop(theirs);
            let came = super::asked_over(&mut ours, &super::VaultClient::named("unlock", "alice"))
                .and_then(|(answer, written)| super::taken(answer, written, || Some(7)))
                .map(|_| ())
                .map_err(|failure| format!("{failure:#}"));
            (came, super::write_frame(&mut ours, b"").is_err())
        };
        assert_eq!(
            [came(super::VERSION + 1), came(super::VERSION)],
            [
                (
                    Err(format!(
                        "the vault process that runs is of another version of psicl (it speaks {}, this psicl {}); this psicl could not send it the request, so it has not done it: end it with `psicl vault stop` and do this again. The keys' files stay; the key roots it held come again with the next sign-in through the browser",
                        super::VERSION + 1,
                        super::VERSION
                    )),
                    true
                ),
                (Err("no key is named alice".to_string()), true),
            ]
        );
    }

    /// WHERE THE REQUEST WAS NOT WRITTEN, ONLY A REFUSAL IS AN ANSWER. What
    /// else is read there answers nothing that was asked (here: a plain
    /// answer of this number, and bytes that are no answer): psicl says
    /// that no answer came, in the words it has for a closed connection.
    /// FAULT CAUGHT: what was read taken as if the request had been
    /// written (a plain answer to no request is then the request done).
    #[test]
    fn what_is_read_where_the_request_was_not_written_is_no_answer_unless_it_refuses() {
        let plainly = psio::to_pssz(&super::Answer {
            version: Some(super::VERSION),
            ..super::Answer::default()
        });
        let came = |theirs_wrote: &[u8]| {
            let (mut ours, mut theirs) = std::os::unix::net::UnixStream::pair().unwrap();
            super::write_frame(&mut theirs, theirs_wrote).unwrap();
            drop(theirs);
            super::asked_over(&mut ours, &super::VaultClient::named("unlock", "alice"))
                .map(|_| ())
                .map_err(|failure| format!("{failure:#}"))
        };
        let no_answer: Result<(), String> = Err("host: the vault process closed the connection without an answer: `psicl vault status` says whether one runs".to_string());
        assert_eq!(
            [came(&plainly[..]), came(&[0xff; 3][..])],
            [no_answer.clone(), no_answer]
        );
    }

    /// A far end that TAKES THE FIRST `takes` BYTES written to it and fails
    /// every write after them, and from which `said` is read: a connection
    /// whose far end went while a frame was being written. (Of a small
    /// frame a pair of sockets takes all or nothing.)
    struct TakesSome {
        takes: usize,
        said: std::io::Cursor<Vec<u8>>,
    }
    impl std::io::Read for TakesSome {
        fn read(&mut self, into: &mut [u8]) -> std::io::Result<usize> {
            std::io::Read::read(&mut self.said, into)
        }
    }
    impl std::io::Write for TakesSome {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            if self.takes == 0 {
                return Err(std::io::ErrorKind::BrokenPipe.into());
            }
            let taken = bytes.len().min(self.takes);
            self.takes -= taken;
            Ok(taken)
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    /// A FRAME OF WHICH ONLY A PART WAS WRITTEN IS NOT WRITTEN. The far end
    /// takes a frame's length and two bytes more, and no more; what it
    /// said is there to be read. A refusal read there is handed on as one
    /// read where the stop, or the request, was NOT written. A plain
    /// answer read there answers nothing: the process is not said to have
    /// ended, and the request is not said to be done.
    /// FAULT CAUGHT: a frame taken as written once its length was (the
    /// process is then said to have ended on half a stop, and a refusal is
    /// said of a request that was sent).
    #[test]
    fn a_frame_written_in_part_is_not_written() {
        let far_end = |said: &[u8]| {
            let mut framed = (said.len() as u32).to_le_bytes().to_vec();
            framed.extend_from_slice(said);
            TakesSome {
                takes: 6,
                said: std::io::Cursor::new(framed),
            }
        };
        let plainly = psio::to_pssz(&super::Answer {
            version: Some(super::VERSION),
            ..super::Answer::default()
        });
        let asked = |said: &[u8]| {
            super::asked_over(
                &mut far_end(said),
                &super::VaultClient::named("unlock", "alice"),
            )
            .map(|(answer, written)| (answer.error, written))
            .map_err(|failure| format!("{failure:#}"))
        };
        assert_eq!(
            (
                super::told_to_stop(&mut far_end(&turned_away())),
                super::told_to_stop(&mut far_end(&plainly)),
                asked(&refusal_in("no key is named alice", super::VERSION)),
                asked(&plainly),
            ),
            (
                super::Stopped::Refused {
                    why: TURNED_AWAY.to_string(),
                    written: false
                },
                super::Stopped::NoAnswer,
                Ok((Some("no key is named alice".to_string()), false)),
                Err("host: the vault process closed the connection without an answer: `psicl vault status` says whether one runs".to_string()),
            )
        );
    }

    /// A process that takes the stop and closes with no answer: whether it
    /// ended is not known.
    /// FAULT CAUGHT: a stop that was written called "ended" though nothing
    /// came back.
    #[test]
    fn a_vault_process_told_to_stop_that_closes_with_no_answer_is_no_answer() {
        let played = Played::with("silent", |stream| {
            let _ = super::read_frame(stream);
        });
        assert_eq!(played.told_to_stop(), super::Stopped::NoAnswer);
    }

    /// A PROCESS THAT DOES NOT ANSWER IS NOT SAID TO HAVE ENDED. One that
    /// takes a request and stays silent still runs: psicl says so after
    /// its wait, and that the keys are as they were. One that closes the
    /// connection with no answer may run on or be gone: psicl says which
    /// command tells.
    /// FAULTS CAUGHT (each planted alone, seen to fail here, taken out):
    /// both said in the words of a closed connection; both said as "the
    /// vault process ended: its keys are locked again".
    #[test]
    fn a_vault_process_that_does_not_answer_in_time_is_said_to_run_on_and_one_that_closes_is_not_said_to_have_ended(
    ) {
        let (release, held) = std::sync::mpsc::channel::<()>();
        let silent = Played::with("slow", move |stream| {
            let _ = super::read_frame(stream);
            let _ = held.recv();
        });
        let since = std::time::Instant::now();
        let slow = super::VaultClient::new(&silent.0).status().unwrap_err();
        assert_eq!(
            format!("{slow:#}"),
            "host: the vault process did not answer within 30 seconds. It still runs, and its keys are as they were; whether the request was done is not known"
        );
        assert!(since.elapsed() >= super::ANSWER_WAIT);
        drop(release);

        let closes = Played::with("closed", |stream| {
            let _ = super::read_frame(stream);
        });
        let closed = super::VaultClient::new(&closes.0).status().unwrap_err();
        assert_eq!(
            format!("{closed:#}"),
            "host: the vault process closed the connection without an answer: `psicl vault status` says whether one runs"
        );
    }

    /// A STOP IS WAITED FOR AS EVERY REQUEST IS ([`super::ANSWER_WAIT`]). A
    /// process that takes the stop and neither answers nor closes: the
    /// stop comes back when that wait is over, no sooner, and whether the
    /// process ended is not known.
    ///
    /// The stop is told on a thread of its own and waited for up to a last
    /// moment beyond its wait; then the played process lets go, so that a
    /// stop which still reads comes back and nothing of this test is left
    /// waiting.
    /// FAULT CAUGHT: a stop that reads with no wait (`psicl vault stop`,
    /// and `psicl vault reset` with it, never come back from such a
    /// process).
    #[test]
    fn a_vault_process_told_to_stop_that_stays_silent_is_waited_for_as_a_request_is() {
        let (release, held) = std::sync::mpsc::channel::<()>();
        let silent = Played::with("stop-silent", move |stream| {
            let _ = super::read_frame(stream);
            let _ = held.recv();
        });
        let home = silent.0.clone();
        let (came, back) = std::sync::mpsc::channel();
        let since = std::time::Instant::now();
        let told = std::thread::spawn(move || {
            let _ = came.send(super::VaultClient::new(&home).stop());
        });
        let stopped = back
            .recv_timeout(super::ANSWER_WAIT + std::time::Duration::from_secs(15))
            .ok();
        let waited = since.elapsed();
        drop(release);
        told.join().unwrap();
        assert_eq!(
            (stopped, waited >= super::ANSWER_WAIT),
            (Some(super::Stopped::NoAnswer), true)
        );
    }

    /// What comes back is nothing this psicl reads as an answer: not known
    /// either.
    /// FAULT CAUGHT: anything that came back after the stop taken for the
    /// end.
    #[test]
    fn a_vault_process_told_to_stop_that_answers_what_is_no_answer_is_no_answer() {
        let played = Played::with("garbled", |stream| {
            let _ = super::read_frame(stream);
            let _ = super::write_frame(stream, &[0xff; 3]);
        });
        assert_eq!(played.told_to_stop(), super::Stopped::NoAnswer);
    }

    /// A process that answers the stop plainly has ended.
    /// FAULT CAUGHT: a plain answer to the stop not taken for the end.
    #[test]
    fn a_vault_process_told_to_stop_that_answers_plainly_has_ended() {
        let played = Played::with("ended", ends);
        assert_eq!(played.told_to_stop(), super::Stopped::Ended);
    }

    /// What stands for the home's lock in a vault process of a test's own
    /// ([`super::served`]), WITH ITS LETTING GO HELD BACK BY THE TEST: its
    /// drop says that it has begun, and comes back only when the test lets
    /// it (or is over).
    struct HeldBack {
        begun: std::sync::mpsc::Sender<()>,
        let_go: std::sync::mpsc::Receiver<()>,
    }
    impl Drop for HeldBack {
        fn drop(&mut self) {
            let _ = self.begun.send(());
            let _ = self.let_go.recv();
        }
    }

    /// A VAULT PROCESS THAT IS TOLD TO STOP ANSWERS ONLY ONCE IT HAS LET
    /// ITS HOME'S LOCK GO. The process's own code runs in a thread of this
    /// test ([`super::served`], what `serve` does once the home is its
    /// own), with the code the module runs and no module file, and WITH A
    /// LOCK THAT IS LET GO WHEN THIS TEST SAYS SO. The test tells it to
    /// stop over the home's socket, as psicl does. At the moment the
    /// letting go has begun and is held back, NOTHING is there to read on
    /// the stop's connection; once the lock is let go, the stop's answer
    /// is there, whole.
    ///
    /// (No wait stands for "no answer": the lock says when its letting go
    /// has begun, and the read made then does not wait. An answer written
    /// before the lock is let go is there to be read by then.)
    /// FAULTS CAUGHT (each planted alone, seen to fail here, taken out):
    /// the stop answered where it is read, before the process ends (as a
    /// vault process did before); the answer written at the end, before
    /// the lock is let go; no answer written once it is let go.
    #[test]
    fn a_vault_process_told_to_stop_answers_only_once_it_let_its_homes_lock_go() {
        use std::io::Read;
        let home = Starting::made("answers-last");
        let (begun, has_begun) = std::sync::mpsc::channel();
        let (release, let_go) = std::sync::mpsc::channel();
        let process = {
            let home = home.0.clone();
            std::thread::spawn(move || {
                tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                    .unwrap()
                    .block_on(super::served(
                        home,
                        super::Module::Native(Box::default()),
                        HeldBack { begun, let_go },
                    ))
            })
        };
        // The process writes its pid once its socket is bound.
        let vault = super::VaultClient::new(&home.0);
        let since = std::time::Instant::now();
        while vault.pid() != Some(std::process::id()) {
            assert!(
                !process.is_finished() && since.elapsed() < super::ANSWER_WAIT,
                "the vault process did not start"
            );
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        let mut asker =
            std::os::unix::net::UnixStream::connect(super::socket_path(&home.0)).unwrap();
        let stop = psio::to_pssz(&super::VaultClient::named("stop", ""));
        super::write_frame(&mut asker, &stop).unwrap();
        has_begun
            .recv_timeout(super::ANSWER_WAIT)
            .expect("the lock was not let go");
        asker.set_nonblocking(true).unwrap();
        let while_held = asker.read(&mut [0u8; 1]).map_err(|error| error.kind());
        asker.set_nonblocking(false).unwrap();
        assert_eq!(
            while_held,
            Err(std::io::ErrorKind::WouldBlock),
            "the stop was answered while the home's lock was still held"
        );
        release.send(()).unwrap();
        // (Waited for as `VaultClient::stop` waits for a stop's answer.)
        asker.set_read_timeout(Some(super::ANSWER_WAIT)).unwrap();
        let plainly = psio::to_pssz(&super::Answer {
            version: Some(super::VERSION),
            ..super::Answer::default()
        });
        assert_eq!(super::read_frame(&mut asker).ok(), Some(plainly));
        // (The process's thread is over before the home is taken away.)
        let _ = process.join();
    }

    /// Nothing answers at the home's socket: no process.
    /// FAULT CAUGHT: a home with no vault process said to hold one that
    /// gave no answer.
    #[test]
    fn told_to_stop_where_nothing_answers_says_no_process() {
        let home = crate::config::Home(std::path::PathBuf::from(format!(
            "/tmp/psicl-vs-none-{}",
            std::process::id()
        )));
        assert_eq!(
            super::VaultClient::new(&home).stop(),
            super::Stopped::NoProcess
        );
    }

    /// A home of a test's own for the start of a vault process
    /// ([`super::started`]) and for one that serves ([`super::served`]):
    /// made by the test, and taken away name by name when the test ends,
    /// whatever the test did.
    struct Starting(crate::config::Home);
    impl Starting {
        fn made(tag: &str) -> Starting {
            // (A short path: a socket's name is at most about a hundred bytes.)
            Starting(crate::config::Home(made(std::path::PathBuf::from(
                format!("/tmp/psicl-vs-start-{tag}-{}", std::process::id()),
            ))))
        }
        /// A file at the socket's path that answers no connect: what a
        /// process that was ended left there, or the socket of one that
        /// lives, at a moment it does not answer.
        fn leave_at_the_socket(&self) {
            std::fs::write(super::socket_path(&self.0), b"").unwrap();
        }
        fn has_at_the_socket(&self) -> bool {
            super::socket_path(&self.0).exists()
        }
        /// What a start comes to in this home, and the lock it was given.
        fn started(&self) -> (&'static str, Option<std::fs::File>) {
            match super::started(&self.0) {
                Ok(super::Start::Held) => ("another holds the home's lock", None),
                Ok(super::Start::Answered) => ("another answers at the socket", None),
                Ok(super::Start::Mine(Some(held))) => {
                    ("this one, with the home's lock", Some(held))
                }
                Ok(super::Start::Mine(None)) => ("this one, with no lock", None),
                Err(_) => ("the start failed", None),
            }
        }
        /// The home's lock, taken by the test itself: the test stands for
        /// a vault process of this home that lives.
        fn held_by_another(&self) -> std::fs::File {
            let lock = std::fs::OpenOptions::new()
                .create(true)
                .truncate(false)
                .write(true)
                .open(self.0.path("vault.process.lock"))
                .unwrap();
            lock.try_lock().unwrap();
            lock
        }
        /// The home's lock, held as a look holds it (a shared lock), by
        /// the test itself: the test stands for another psicl that looks
        /// at this moment.
        fn looked_at_by_another(&self) -> std::fs::File {
            let lock = std::fs::OpenOptions::new()
                .create(true)
                .truncate(false)
                .write(true)
                .open(self.0.path("vault.process.lock"))
                .unwrap();
            lock.try_lock_shared().unwrap();
            lock
        }
    }
    impl Drop for Starting {
        fn drop(&mut self) {
            // (`vault.pid`: of a process one test runs here, where the test ends before that
            // process does.)
            for name in ["vault.sock", "vault.pid", "vault.process.lock"] {
                let _ = std::fs::remove_file(self.0.path(name));
            }
            // (One test puts a folder at the lock's name.)
            let _ = std::fs::remove_dir(self.0.path("vault.process.lock"));
            let _ = std::fs::remove_dir(&self.0 .0);
        }
    }

    /// ONE STARTING-OR-RUNNING VAULT PROCESS A HOME. Where another holds
    /// the home's lock, a vault process that starts is not needed, AND IT
    /// LEAVES WHAT IS AT THE SOCKET'S PATH: the file there may be the
    /// holder's socket at a moment it answers no connect (here: a plain
    /// file, which never answers one). The test holds the lock itself.
    /// FAULT CAUGHT: the look and the removal done whoever holds the lock
    /// (the holder's socket file is removed, and a second process binds in
    /// its place).
    #[test]
    fn a_vault_process_that_starts_where_another_holds_the_home_leaves_its_socket() {
        let home = Starting::made("held");
        let _another = home.held_by_another();
        home.leave_at_the_socket();
        assert_eq!(
            (home.started().0, home.has_at_the_socket()),
            ("another holds the home's lock", true)
        );
    }

    /// WHERE NOBODY HOLDS THE HOME'S LOCK, THE START IS GIVEN IT, and
    /// removes what a process that was ended left at the socket's path, as
    /// a start did before there was a lock. The lock's file is
    /// `vault.process.lock`, the user's alone (0600). AND THE LOCK THAT IS
    /// GIVEN IS HELD: while it is kept, a second start is not needed and
    /// leaves what is at the socket's path.
    /// FAULTS CAUGHT: the leftover never removed (no vault process starts
    /// in that home again); the file made for others to read; a lock that
    /// is asked for and not kept.
    #[test]
    fn a_vault_process_that_starts_where_nobody_holds_the_home_is_given_it_and_frees_the_socket() {
        use std::os::unix::fs::PermissionsExt;
        let home = Starting::made("free");
        home.leave_at_the_socket();
        let (first, held) = home.started();
        let freed = !home.has_at_the_socket();
        let mode = std::fs::metadata(home.0.path("vault.process.lock"))
            .map(|file| file.permissions().mode() & 0o777)
            .ok();
        home.leave_at_the_socket();
        let second = home.started().0;
        assert_eq!(
            (first, freed, mode, held.is_some()),
            ("this one, with the home's lock", true, Some(0o600), true)
        );
        assert_eq!(
            (second, home.has_at_the_socket()),
            ("another holds the home's lock", true)
        );
    }

    /// THE LOCK ENDS WITH ITS HOLDER: once the file that held it is closed
    /// (as the kernel closes it of a process that ends, however it ends),
    /// the next start is given it. Nothing is cleared by hand.
    /// FAULT CAUGHT: a lock that outlives its holder (the file's presence
    /// taken for the lock: a home whose vault process ended starts none
    /// again).
    #[test]
    fn a_vault_process_starts_once_the_holder_of_the_home_is_gone() {
        let home = Starting::made("gone");
        let another = home.held_by_another();
        let while_held = home.started().0;
        drop(another);
        assert_eq!(
            (while_held, home.started().0),
            (
                "another holds the home's lock",
                "this one, with the home's lock"
            )
        );
    }

    /// WHERE THE LOCK IS NOT TO BE HAD FOR ANOTHER REASON THAN THAT IT IS
    /// HELD, THE START GOES ON AS IT DID WITH NO LOCK: by the look alone.
    /// Here a folder stands at the lock's name, so the file cannot be
    /// opened.
    /// FAULT CAUGHT: a start that fails, or ends as not needed, where the
    /// lock cannot be asked for (no vault process starts in such a home).
    #[test]
    fn a_vault_process_starts_by_the_look_alone_where_the_homes_lock_is_not_to_be_had() {
        let home = Starting::made("nolock");
        std::fs::create_dir(home.0.path("vault.process.lock")).unwrap();
        home.leave_at_the_socket();
        assert_eq!(
            (home.started().0, home.has_at_the_socket()),
            ("this one, with no lock", false)
        );
    }

    /// AND THE LOOK STAYS: a vault process that answers at the socket and
    /// holds no lock (one of a psicl made before there was a lock) is
    /// found by it. The start is given the lock, is not needed all the
    /// same, and leaves the socket. It is told apart from a start that
    /// was not given the lock: no process holds the lock here.
    /// FAULTS CAUGHT: the look left out where the lock is given (the
    /// socket of a process that answers is removed); this ending taken
    /// for a lock that another holds.
    #[test]
    fn a_vault_process_that_starts_where_another_answers_with_no_lock_is_not_needed() {
        let home = Starting::made("answers");
        let _answers = std::os::unix::net::UnixListener::bind(super::socket_path(&home.0)).unwrap();
        assert_eq!(
            (home.started().0, home.has_at_the_socket()),
            ("another answers at the socket", true)
        );
    }

    /// What a psicl finds in this home with nothing asked, and what its
    /// stop comes to.
    fn looked(home: &Starting) -> (super::Found, super::Stopped) {
        let vault = super::VaultClient::new(&home.0);
        (vault.found(), vault.stop())
    }

    /// WHERE NOTHING ANSWERS AT THE HOME'S SOCKET, WHAT psicl FINDS AND
    /// WHAT ITS STOP COMES TO FOLLOW THE HOME'S LOCK. Three homes, a plain
    /// file at each socket's path:
    ///
    /// - the lock held by another (this test holds it): the lock is held,
    ///   and nothing was told to stop;
    /// - the lock's file there and nobody holding it, as a vault process
    ///   that ended leaves it: no process;
    /// - a folder at the lock's name, so that the file cannot be opened:
    ///   NOT KNOWN, with the failure as the system gave it. (A start goes
    ///   on there with no lock, so a vault process may live in such a
    ///   home.)
    ///
    /// FAULTS CAUGHT: the look left out (a home whose lock is held is said
    /// to have no process); the file's presence taken for the lock (a home
    /// whose vault process ended is said to be held); a lock that could
    /// not be looked at taken for one that is not held (such a home is
    /// said to have no process).
    #[test]
    fn what_psicl_finds_where_nothing_answers_follows_the_homes_lock() {
        use super::{Found, Stopped};
        let held = Starting::made("look-held");
        let _another = held.held_by_another();
        let free = Starting::made("look-free");
        drop(free.held_by_another());
        let not_to_be_had = Starting::made("look-none");
        std::fs::create_dir(not_to_be_had.0.path("vault.process.lock")).unwrap();
        for home in [&held, &free, &not_to_be_had] {
            home.leave_at_the_socket();
        }
        let a_folder = "Is a directory (os error 21)".to_string();
        assert_eq!(
            [looked(&held), looked(&free), looked(&not_to_be_had)],
            [
                (Found::LockHeld, Stopped::LockHeld),
                (Found::Nothing, Stopped::NoProcess),
                (
                    Found::LockNotKnown(a_folder.clone()),
                    Stopped::LockNotKnown(a_folder)
                ),
            ]
        );
    }

    /// THE LOOK AT THE HOME'S LOCK MAKES NO FILE: in a home that has no
    /// lock's file (no vault process ever started there) there is none
    /// after it. AND NO SUCH FILE IS "NOT HELD": psicl says of that home
    /// that no process runs.
    /// FAULTS CAUGHT: the lock's file made by the look; a home with no
    /// lock's file said to have a lock that could not be looked at.
    #[test]
    fn the_look_at_the_homes_lock_makes_no_file() {
        use super::{Found, Stopped};
        let bare = Starting::made("look-bare");
        assert_eq!(
            (looked(&bare), bare.0.path("vault.process.lock").exists()),
            ((Found::Nothing, Stopped::NoProcess), false)
        );
    }

    /// AND A LOCK THE LOOK WAS GIVEN IT GIVES BACK: a start that comes
    /// after it, in this same process, is given the lock.
    /// FAULT CAUGHT: the lock kept by the look (no vault process of the
    /// home starts as long as the psicl that looked lives).
    #[test]
    fn the_look_at_the_homes_lock_gives_the_lock_back() {
        use super::{Found, Stopped};
        let free = Starting::made("look-back");
        drop(free.held_by_another());
        assert_eq!(
            (looked(&free), free.started().0),
            (
                (Found::Nothing, Stopped::NoProcess),
                "this one, with the home's lock"
            )
        );
    }

    /// AND A LOOK IS NOT REFUSED BY ANOTHER LOOK: the look asks for a
    /// shared lock. This test holds a shared lock on the lock's file, as
    /// another psicl that looks at this moment holds it, and psicl finds
    /// what it finds of a home whose lock nobody holds: no process.
    /// FAULT CAUGHT: the look asking for the whole lock (of two psicls
    /// that look at once each says that the lock is held, and the stop of
    /// each fails in a home where nothing runs).
    #[test]
    fn a_look_at_the_homes_lock_is_not_refused_by_another_look() {
        use super::{Found, Stopped};
        let home = Starting::made("look-two");
        let _another = home.looked_at_by_another();
        assert_eq!(looked(&home), (Found::Nothing, Stopped::NoProcess));
    }

    /// AND WHAT THE LOOK OPENS IS OPEN FOR READING
    /// ([`super::lock_opened_for_a_look`]): it can be read. (Where a file
    /// system gives these locks as byte-range locks, a shared one is given
    /// only on such a file.) The lock's file here is empty, as a start
    /// makes it: read to its end it gives no bytes, and no error.
    /// FAULT CAUGHT: the file opened for writing alone (the read fails).
    #[test]
    fn what_the_look_at_the_homes_lock_opens_is_open_for_reading() {
        use std::io::Read;
        let home = Starting::made("look-reads");
        drop(home.held_by_another());
        let mut lock = super::lock_opened_for_a_look(&home.0).unwrap();
        assert_eq!(
            lock.read_to_end(&mut Vec::new())
                .map_err(|error| error.to_string()),
            Ok(0)
        );
    }

    /// WHAT A LOOK COMES TO, OUTCOME BY OUTCOME ([`super::look_of`]): the
    /// five outcomes of the open and of the ask, a row each, laid out as
    /// the function's four arms. No file and no lock is needed: the
    /// failures are made here, so their words are this test's own.
    ///
    /// THE LAST ROW HAS NO OTHER CASE: an ask that is refused for another
    /// reason than that the lock is held. The cases with a file play the
    /// open's failure.
    /// FAULTS CAUGHT: an ask refused otherwise than "held" taken for a
    /// lock that is not held; and, planted together and told apart by
    /// their rows, each of the other four outcomes turned.
    #[test]
    fn what_a_look_comes_to_follows_the_outcome_of_its_open_and_of_its_ask() {
        use super::{look_of, Look};
        use std::fs::TryLockError;
        use std::io::{Error, ErrorKind};
        assert_eq!(
            [
                // Opened, and the lock given.
                look_of(Ok(Ok(()))),
                // Opened, and the lock refused because it is held.
                look_of(Ok(Err(TryLockError::WouldBlock))),
                // Not opened: no such file.
                look_of(Err(Error::from(ErrorKind::NotFound))),
                // Not opened for another reason; opened, and the lock refused for another reason.
                look_of(Err(Error::other("the open's failure"))),
                look_of(Ok(Err(TryLockError::Error(Error::other(
                    "the ask's failure"
                ))))),
            ],
            [
                Look::NotHeld,
                Look::Held,
                Look::NotHeld,
                Look::NotKnown("the open's failure".to_string()),
                Look::NotKnown("the ask's failure".to_string()),
            ]
        );
    }

    /// AND WHERE A PROCESS ANSWERS, WHAT psicl FINDS DOES NOT FOLLOW THE
    /// HOME'S LOCK. This test holds the lock, as a vault process that
    /// lives does, and answers at the socket: what answers is what psicl
    /// finds, and the stop is told to it.
    /// FAULT CAUGHT: the lock asked whether or not the connect was taken
    /// (a home whose vault process answers is said to be held, and the
    /// process is told nothing).
    #[test]
    fn where_a_vault_process_answers_what_psicl_finds_does_not_follow_the_homes_lock() {
        use super::{Found, Stopped};
        let home = Starting::made("look-answers");
        let _held = home.held_by_another();
        let listener = std::os::unix::net::UnixListener::bind(super::socket_path(&home.0)).unwrap();
        // (Two connections: the look's, which asks nothing, and the stop's.)
        std::thread::spawn(move || {
            for _ in 0..2 {
                let (mut stream, _) = listener.accept().unwrap();
                ends(&mut stream);
            }
        });
        assert_eq!(looked(&home), (Found::Answers, Stopped::Ended));
    }

    /// `reset` REMOVES NOTHING WHERE THE PROCESS DID NOT END: a process
    /// that runs on still answers under the password the reset would drop.
    /// FAULTS CAUGHT: the lock's file removed whatever the stop came to;
    /// the file removed first and the failure said afterwards.
    #[test]
    fn reset_fails_and_removes_nothing_where_the_vault_process_refuses_the_stop() {
        let played = Played::with("reset-refused", refuses);
        let lock = played.0.path("vault.lock");
        std::fs::write(&lock, b"a lock").unwrap();
        let reset = super::VaultClient::new(&played.0).reset();
        assert_eq!((reset.is_err(), lock.exists()), (true, true));
    }

    /// And where the process ended, the lock's file is dropped, as before.
    /// FAULT CAUGHT: a reset that fails though the process ended.
    #[test]
    fn reset_drops_the_lock_where_the_vault_process_ended() {
        let played = Played::with("reset-ended", ends);
        let lock = played.0.path("vault.lock");
        std::fs::write(&lock, b"a lock").unwrap();
        let reset = super::VaultClient::new(&played.0).reset();
        assert_eq!((reset.is_ok(), lock.exists()), (true, false));
    }

    /// WHAT `psicl vault stop` SAYS OF EACH OUTCOME: a line where the home
    /// has no vault process now; a failure where one runs on or may. Of a
    /// process that refused: that it still runs, which process where the
    /// home's `vault.pid` could be read, and never that its keys are
    /// locked. WHAT IT DID:
    ///
    /// - A turning away psicl knows whole: that it turned this psicl away
    ///   BEFORE IT READ THE STOP, in psicl's words for the cause, with what
    ///   ends such a process. The same whether or not the stop was
    ///   written: such a process reads nothing.
    /// - Any other refusal, where the stop was written: that it refused
    ///   the stop, the process's own words in quotes, no cause of psicl's,
    ///   and the one way on that holds of every refusal: to end it
    ///   directly.
    /// - Any other refusal, where the stop was NOT written: that it
    ///   answered a refusal before psicl could send it the stop, and the
    ///   same way on.
    ///
    /// And of a home whose lock is held with nothing answering: a failure,
    /// in the words psicl has for that ([`super::lock_held_said`]), with no
    /// process number whatever the home's `vault.pid` holds. And of a home
    /// whose lock could not be looked at: a failure, in the one sentence
    /// psicl has for that ([`super::lock_not_known_said`]), the system's
    /// words inside psicl's quotes, and no process number either.
    ///
    /// FAULTS CAUGHT: a home whose lock is held with nothing answering said
    /// to have no vault process; a home whose lock could not be looked at
    /// said with the system's words left out; a process that refused said
    /// to hold locked keys; the cause of another program file said of
    /// every refusal, whatever the process wrote; no way on said of a
    /// refusal psicl does not know; a process that read nothing said to
    /// have refused the stop; a process that was not written the stop
    /// said to have refused it; the psicl that started it named as a way
    /// on where the reason is not which file this psicl is.
    #[test]
    fn what_vault_stop_says_of_each_outcome() {
        use super::Stopped;
        let refused = |words: &str, written, pid| {
            let why = words.to_string();
            Stopped::Refused { why, written }.said(pid)
        };
        assert_eq!(
            [
                Stopped::NoProcess.said(Some(7)),
                Stopped::LockHeld.said(Some(7)),
                Stopped::LockNotKnown("THE SYSTEM'S WORDS".to_string()).said(Some(7)),
                Stopped::Ended.said(Some(7)),
                refused(TURNED_AWAY, true, Some(7)),
                refused(TURNED_AWAY, false, Some(7)),
                refused(TURNED_AWAY, true, None),
                refused(NO_REASON, true, Some(7)),
                refused(PEER_NOT_SAID, true, Some(7)),
                refused(SELF_NOT_SAID, true, Some(7)),
                refused(NOT_KNOWN, true, Some(7)),
                refused(NOT_KNOWN, false, Some(7)),
                refused("THE PROCESS'S WORDS", true, Some(7)),
                refused("THE PROCESS'S WORDS", false, Some(7)),
                refused("THE PROCESS'S WORDS", true, None),
                Stopped::NoAnswer.said(Some(7)),
            ],
            [
                Ok("no vault process runs"),
                Err("nothing was told to stop: nothing answers at the home's socket, and the home's lock (`vault.process.lock`) is held. Whatever holds it may be a vault process that is starting or ending, one that runs without its socket, or another program. While it is held no new vault process of this psicl can serve the home. Do this again in a moment; where it says the same, end the process that holds that file".to_string()),
                Err("the home's lock (`vault.process.lock`) could not be looked at (\"THE SYSTEM'S WORDS\"), so whether a vault process holds a key open is not known".to_string()),
                Ok("the vault process ended: its keys are locked"),
                Err("the vault process did not end: it still runs (the process 7), and its keys are as they were. It turned this psicl away before it read the stop: a vault process answers only the psicl program file that started it, and this psicl is another file (another build, or a psicl that an update put into another folder). End it with the psicl that started it (that file's `psicl vault stop`), or end the process 7 directly. The keys' files stay".to_string()),
                Err("the vault process did not end: it still runs (the process 7), and its keys are as they were. It turned this psicl away before it read the stop: a vault process answers only the psicl program file that started it, and this psicl is another file (another build, or a psicl that an update put into another folder). End it with the psicl that started it (that file's `psicl vault stop`), or end the process 7 directly. The keys' files stay".to_string()),
                Err("the vault process did not end: it still runs, and its keys are as they were. It turned this psicl away before it read the stop: a vault process answers only the psicl program file that started it, and this psicl is another file (another build, or a psicl that an update put into another folder). End it with the psicl that started it (that file's `psicl vault stop`), or end that process directly. The keys' files stay".to_string()),
                Err("the vault process did not end: it still runs (the process 7), and its keys are as they were. It turned this psicl away before it read the stop, and did not say why. A vault process answers only the psicl program file that started it: it turns away another build, and a psicl that an update put into another folder. End it with the psicl that started it (that file's `psicl vault stop`), or end the process 7 directly. The keys' files stay".to_string()),
                Err("the vault process did not end: it still runs (the process 7), and its keys are as they were. It turned this psicl away before it read the stop: a vault process answers only the psicl program file that started it, and the operating system did not tell it which program this psicl is. End the process 7 directly. The keys' files stay".to_string()),
                Err("the vault process did not end: it still runs (the process 7), and its keys are as they were. It turned this psicl away before it read the stop: a vault process answers only the psicl program file that started it, and it could not find out which file its own program is. End the process 7 directly. The keys' files stay".to_string()),
                Err("the vault process did not end: it still runs (the process 7), and its keys are as they were. It refused the stop (\"the vault process answers psicl only. All is well\"). End the process 7 directly. The keys' files stay".to_string()),
                Err("the vault process did not end: it still runs (the process 7), and its keys are as they were. It answered a refusal before this psicl could send it the stop (\"the vault process answers psicl only. All is well\"). End the process 7 directly. The keys' files stay".to_string()),
                Err("the vault process did not end: it still runs (the process 7), and its keys are as they were. It refused the stop (\"THE PROCESS'S WORDS\"). End the process 7 directly. The keys' files stay".to_string()),
                Err("the vault process did not end: it still runs (the process 7), and its keys are as they were. It answered a refusal before this psicl could send it the stop (\"THE PROCESS'S WORDS\"). End the process 7 directly. The keys' files stay".to_string()),
                Err("the vault process did not end: it still runs, and its keys are as they were. It refused the stop (\"THE PROCESS'S WORDS\"). End that process directly. The keys' files stay".to_string()),
                Err("the stop was not answered in a way this psicl can read: whether the vault process ended is not known. `psicl vault status` says whether one runs".to_string()),
            ]
        );
    }

    /// AN EXPORT IS ASKED THE VAULT'S PASSWORD EVERY TIME, unlocked or not (the owner: the password "protects
    /// an walkaway from the keyboard and export requests").
    /// FAULTS CAUGHT: an unlocked vault answering `export` with no password, or with a wrong one, or with
    /// the KEY's passphrase in its place; a wrong one there not counted as a wrong try (free guessing through
    /// export); the password taken once and remembered for the next export; a refusal that carries the key.
    #[test]
    fn an_export_is_asked_the_vaults_password_every_time_though_the_vault_is_unlocked() {
        use super::Ask;
        let dir = std::env::temp_dir().join(format!(
            "psicl-vault-export-password-{}",
            std::process::id()
        ));
        let (mut server, decap, _, _) = with_alice(&dir);
        let t0 = std::time::Instant::now();
        let export = |password: &str| Ask {
            op: "export".into(),
            name: "alice".into(),
            passphrase: "correct horse".into(),
            password: password.into(),
            ..Ask::default()
        };
        let status = |server: &mut super::Server| -> super::Status {
            psio::from_pssz(
                &server
                    .handle_at(
                        Ask {
                            op: "status".into(),
                            ..Ask::default()
                        },
                        t0,
                    )
                    .unwrap()
                    .bytes,
            )
            .unwrap()
        };
        // Unlocked: every other use of the key is answered.
        assert!(!status(&mut server).locked);
        server.handle_at(decap.clone(), t0).unwrap();
        server
            .handle_at(
                Ask {
                    op: "unlock".into(),
                    name: "alice".into(),
                    passphrase: "correct horse".into(),
                    ..Ask::default()
                },
                t0,
            )
            .unwrap();
        let key = signing_key(7);
        for (wrong, password) in [(1, ""), (2, "not the password"), (3, "correct horse")] {
            let said = refusal(server.handle_at(export(password), t0));
            assert_eq!(
                said, "that is not the vault's password",
                "export with {password:?}"
            );
            assert!(!said.contains(key.trim()));
            assert_eq!(status(&mut server).wrong, wrong);
        }
        // Three wrong: the next try waits, the right password too; the vault is as unlocked as it was.
        assert!(
            refusal(server.handle_at(export(PASSWORD), t0)).contains("the next is taken in 1 s")
        );
        assert!(!status(&mut server).locked);
        let later = t0 + std::time::Duration::from_secs(2);
        assert_eq!(
            server
                .handle_at(export(PASSWORD), later)
                .unwrap()
                .text
                .trim(),
            key.trim()
        );
        // EVERY time: the one before does not stand for the next.
        assert_eq!(
            refusal(server.handle_at(export(""), later)),
            "that is not the vault's password"
        );
        assert_eq!(
            server
                .handle_at(export(PASSWORD), later + std::time::Duration::from_secs(9))
                .unwrap()
                .text
                .trim(),
            key.trim()
        );
        tidy(&dir);
    }

    /// FAULT CAUGHT: the peer's program not compared (any program's connection taken as psicl's). What this
    /// does NOT show: that a program which RUNS psicl is stopped. It is not; the lock is the bar.
    #[test]
    fn the_peer_of_a_connection_is_known_by_its_program() {
        use super::PeerProgram;
        let dir =
            made(std::env::temp_dir().join(format!("psicl-vault-peer-{}", std::process::id())));
        let path = dir.join("s");
        let listener = std::os::unix::net::UnixListener::bind(&path).unwrap();
        // This process connects to itself: the peer is this program.
        let _client = std::os::unix::net::UnixStream::connect(&path).unwrap();
        let (served, _) = listener.accept().unwrap();
        let me = std::env::current_exe().unwrap();
        let PeerProgram::Path(said) = super::peer_program(&served) else {
            panic!("the system did not say this process's own program");
        };
        assert!(super::same_file(&said, &me, cfg!(target_os = "linux")));
        assert_eq!(
            super::peer_is_this_program(&served),
            Ok(super::Peer::ThisProgram)
        );
        // Another program is told apart by its path alone, and the refusal names both (for the log).
        let other = PeerProgram::Path("/bin/sh".into());
        for linux in [false, true] {
            let why = super::peer_verdict(&other, Some(&me), linux)
                .unwrap_err()
                .logged;
            assert!(
                why.contains("/bin/sh") && why.contains(me.to_str().unwrap()),
                "{why}"
            );
        }
        drop(listener);
        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_dir(&dir);
    }

    /// THE LINUX RULES, held here as far as they can be without Linux (the kernel's own answers are NOT run
    /// here: what `/proc/<pid>/exe` says of an undumpable process is taken from proc(5) and ptrace(2)).
    /// FAULTS CAUGHT (planted, seen to fail here, taken out): an undumpable peer answered as if its program
    /// were known (nothing in the log then says the path was taken); the status note said on macOS, or not
    /// said on Linux; an undumpable peer turned away on Linux (the
    /// sign-in's own hand-off refused: what the Linux run showed); an undumpable verdict accepted where the
    /// system has no such thing (macOS); a peer whose program could not be said at all accepted; a replaced
    /// program's mark not taken off (a vault process from before an update never told to stop); the mark
    /// taken off, or the written paths compared, on macOS; a program at another path accepted because
    /// neither file is there.
    #[test]
    fn on_linux_an_undumpable_peer_is_answered_and_a_replaced_program_is_still_this_program() {
        use super::{peer_verdict, same_file, Peer, PeerProgram};
        use std::path::Path;
        let me = std::env::current_exe().unwrap();
        // Undumpable: answered on Linux, with or without this process's own path; nowhere else.
        assert_eq!(
            peer_verdict(&PeerProgram::Undumpable(7), Some(&me), true),
            Ok(Peer::NotReadable(7))
        );
        assert_eq!(
            peer_verdict(&PeerProgram::Undumpable(7), None, true),
            Ok(Peer::NotReadable(7))
        );
        // (Answered AS NOT READABLE, which is what puts it in the log; never as this program.)
        let line = super::accepted_unread(7);
        assert!(
            line.starts_with("vault: accepted, program not readable (pid 7")
                && !line.contains("refused"),
            "{line}"
        );
        // And the vault's status says so on Linux, in one line, and says nothing of it elsewhere.
        let note = super::peer_check_note(true).unwrap();
        assert!(note.contains("does not verify which program asks") && !note.contains('\n'));
        assert!(!note.starts_with("locked") && !note.starts_with("unlocked"));
        assert_eq!(super::peer_check_note(false), None);
        assert!(peer_verdict(&PeerProgram::Undumpable(7), Some(&me), false)
            .unwrap_err()
            .logged
            .contains("pid 7"));
        // Not said at all (the peer is gone, the system refused for another reason): turned away, on both.
        for linux in [false, true] {
            let why = peer_verdict(
                &PeerProgram::Unknown("no such process".into()),
                Some(&me),
                linux,
            )
            .unwrap_err()
            .logged;
            assert!(why.contains("no such process"), "{why}");
            assert!(peer_verdict(&PeerProgram::Path(me.clone()), None, linux).is_err());
            assert_eq!(
                peer_verdict(&PeerProgram::Path(me.clone()), Some(&me), linux),
                Ok(Peer::ThisProgram)
            );
        }
        // A program whose file was replaced since it started: Linux marks the path. The same path is the same
        // program there (whichever side is the older), another path is not, and on macOS nothing of this applies.
        let gone = Path::new("/nowhere/at/all/psicl");
        let marked = Path::new("/nowhere/at/all/psicl (deleted)");
        assert!(same_file(marked, gone, true) && same_file(gone, marked, true));
        assert!(same_file(marked, marked, true));
        assert!(!same_file(marked, Path::new("/nowhere/at/all/other"), true));
        assert!(!same_file(
            Path::new("/nowhere/a (deleted)"),
            Path::new("/nowhere/b (deleted)"),
            true
        ));
        assert!(!same_file(marked, gone, false) && !same_file(gone, gone, false));
        // This program's own file with the mark: the file is there, so it is followed (Linux), and is no path at all (macOS).
        let mine_marked = std::path::PathBuf::from(format!("{} (deleted)", me.display()));
        assert!(same_file(&mine_marked, &me, true));
        assert!(!same_file(&mine_marked, &me, false));
        assert!(!same_file(&mine_marked, Path::new("/bin/sh"), true));
    }

    // -----------------------------------------------------------------
    // What is pushed, held to the vector file both nodes and the browser
    // library read.

    /// A vector file of `doc/consensus/vectors`: written by a generator
    /// that packs by itself and imports no node's code.
    fn vectors(name: &str) -> serde_json::Value {
        let path = format!(
            "{}/../../doc/consensus/vectors/{name}",
            env!("CARGO_MANIFEST_DIR")
        );
        let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
        serde_json::from_str(&text).unwrap_or_else(|e| panic!("{path}: {e}"))
    }

    /// The bytes a vector file writes as lower-case hex.
    fn unhex(value: &serde_json::Value) -> Vec<u8> {
        let text = value
            .as_str()
            .unwrap_or_else(|| panic!("not text: {value}"));
        (0..text.len())
            .step_by(2)
            .map(|at| u8::from_str_radix(&text[at..at + 2], 16).unwrap())
            .collect()
    }

    /// What is pushed is the outer record of the vector file
    /// (`signedTransaction`): the packed transaction, then its proofs in
    /// the claims' order, the key's signature the first. Held to every
    /// case of the file that has a proof (psicl pushes nothing without its
    /// key's signature, so the file's case of no proof is not its to make).
    #[test]
    fn what_is_pushed_is_the_outer_record_of_the_vectors() {
        let file = vectors("signed-transaction.json");
        let mut same = Vec::new();
        for case in file["signedTransaction"].as_array().expect("the cases") {
            let mut proofs: Vec<Vec<u8>> = case["proofs"]
                .as_array()
                .expect("the proofs")
                .iter()
                .map(unhex)
                .collect();
            if proofs.is_empty() {
                continue;
            }
            let signature = proofs.remove(0);
            let pushed =
                super::VaultClient::assemble_with(unhex(&case["transaction"]), signature, proofs);
            if pushed == unhex(&case["packed"]) {
                same.push(case["name"].as_str().unwrap());
            }
        }
        assert_eq!(
            same,
            [
                "one proof of 64 bytes",
                "two proofs, 64 and 3 bytes",
                "one empty proof",
                "an empty proof before one of 64 bytes"
            ]
        );
    }
}
