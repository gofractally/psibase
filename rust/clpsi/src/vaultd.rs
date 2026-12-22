//! The vault as its own security domain: `vault.wasm` in a process of its
//! own, and clpsi's side of the channel to it.
//!
//! ```text
//!   clpsi ── unix socket (~/.clpsi/vault.sock, 0600, same user only) ── clpsi vault serve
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
//! with its passphrase, and signs for every clpsi of the user. Passphrase
//! and password go from the user to this channel and nowhere else: typed
//! into clpsi's own question (never a view's); no plugin and no view is on
//! the way, and the vault's password is in no file and no variable.
//!
//! The process owns the key files (`~/.clpsi/keys/<name>.key`) and the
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

/// What clpsi asks the vault process. The process adds what the module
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
    /// no items; answers a public key). `put_aside` forgets them and the
    /// account's unlocked signing key (the roots are made again from the
    /// passkey at the next sign-in through the browser). `forget` is THE
    /// SIGN-OUT (`name`: the account): the same two are forgotten and the
    /// key's file stays; with `text` `aside` the file is put aside too,
    /// and its new name is answered.
    ///
    /// THE LOCK. Answered while locked: `status` (a packed [`Status`]),
    /// `unlock_vault` (`passphrase`: the vault's password), `set_password`
    /// (`passphrase`: the one now, `text`: the new one; while none is set,
    /// by anybody; else only unlocked), `stop`, and `take_in`: THE
    /// SIGN-IN'S HAND-OFF (`name`: the account, `text`: its signing key,
    /// `passphrase`: what to keep that key's file under, `roots`:
    /// `psibase_vault::roots::Handed`, JSON; answers the signing key's
    /// public key, and `flag`: whether the vault is unlocked, so the keys
    /// usable), and `forget`, which opens nothing and only removes:
    /// signing out needs no password. Only unlocked: `lock_now`,
    /// `set_idle` (`text`: seconds), and every other operation above.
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
    /// process of a clpsi from before this member answers without it,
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
    "forget",
    "take_in",
    "has_roots",
    "app_decap",
    "app_sign",
    "app_pub",
    "app_seal",
    "app_open",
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
/// nothing to a locked vault; `forget` opens nothing and only removes:
/// signing out needs no password.)
pub(crate) const WHILE_LOCKED: &[&str] = &[
    "status",
    "unlock_vault",
    "set_password",
    "take_in",
    "forget",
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

fn read_frame(stream: &mut impl Read) -> std::io::Result<Vec<u8>> {
    let mut len = [0u8; 4];
    stream.read_exact(&mut len)?;
    let len = u32::from_le_bytes(len) as usize;
    if len > 1 << 20 {
        return Err(std::io::Error::other("a frame too large"));
    }
    let mut bytes = vec![0u8; len];
    stream.read_exact(&mut bytes)?;
    Ok(bytes)
}

// ---------------------------------------------------------------------
// The vault process

/// `vault.wasm`: `$CLPSI_VAULT_WASM`, or beside the clpsi binary.
fn module_path() -> Result<PathBuf> {
    if let Some(path) = std::env::var_os("CLPSI_VAULT_WASM") {
        return Ok(PathBuf::from(path));
    }
    let beside = std::env::current_exe()?.with_file_name("vault.wasm");
    if beside.exists() {
        return Ok(beside);
    }
    bail!("no vault.wasm beside clpsi ({}): rust/clpsi/dev-build.sh makes it; or set CLPSI_VAULT_WASM", beside.display())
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

impl Wasm {
    fn load() -> Result<Wasm> {
        let path = module_path()?;
        let bytes = std::fs::read(&path).with_context(|| format!("reading {}", path.display()))?;
        let engine = wasmtime::Engine::new(&crate::wasm::config())?;
        let module =
            wasmtime::Module::new(&engine, &bytes).context("vault.wasm is not a wasm module")?;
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

/// WHAT THE VAULT PROCESS AND clpsi SAY TO EACH OTHER, numbered: raised
/// whenever an operation's meaning changes (2: `export` is asked the
/// vault's password every time; 3: `put_aside` forgets the account's
/// unlocked signing key too, and `forget` is new, which a process from
/// before does not know: the sign-out then says that the vault did not
/// forget the account). The process outlives the program that
/// started it, so after clpsi is replaced an older process may still run,
/// with the older rules. clpsi does not talk to it: every answer carries
/// the number, and another number is refused IN WORDS that say what to do
/// (`VaultClient::ask`). `stop` is the one thing still said to it.
pub(crate) const VERSION: u32 = 3;

/// What clpsi says of a vault process of another version.
fn other_version(theirs: Option<u32>) -> String {
    let theirs = theirs.map_or("an older one".to_string(), |version| version.to_string());
    format!(
        "the vault process that runs is of another version of clpsi (it speaks {theirs}, this clpsi {VERSION}): end it with `clpsi vault stop` and do this again. The keys' files stay; the key roots it held come again with the next sign-in through the browser"
    )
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
    /// A file there that is no lock of clpsi's: nothing is answered but that.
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
            bail!("the vault is locked and holds another key for {}: replacing it needs the vault unlocked (`clpsi vault unlock`, in a terminal). Nothing was taken in", ask.name);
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

    /// THE SIGN-OUT, LOCKED OR NOT: what the process holds of the account
    /// `name` goes.
    /// The box of its key roots is dropped, so that no unlock brings them
    /// back, and the module forgets its unlocked signing key and its
    /// roots. With `text` `aside` the key's file is put aside too, as
    /// `put_aside` does (no such file: nothing to put aside, and that is
    /// no refusal). NOTHING IS OPENED OR READ, no password and no
    /// passphrase is taken, and nothing is answered but the new name of
    /// that file.
    fn forget(&mut self, ask: &Ask) -> Result<Answer> {
        let aside = match ask.text.as_str() {
            "" => false,
            "aside" => true,
            _ => bail!("forget takes `aside` or nothing"),
        };
        // What is held goes first: whatever becomes of the file, the roots and the key are gone.
        self.lock.boxes.remove(&ask.name);
        self.module(Request {
            method: method::FORGET.to_string(),
            name: ask.name.clone(),
            ..Request::default()
        })?;
        Ok(Answer {
            text: match aside && self.key_path(&ask.name)?.exists() {
                true => set_aside(&self.home, &ask.name)?,
                false => String::new(),
            },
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
            // (The process ends after answering: `serve`.)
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
            "forget" => self.forget(ask)?,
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
                // The account's key roots and its unlocked signing key go with the file: the module
                // forgets both at once, and the roots' box goes with them.
                let _ = self.module.ask(&request(method::FORGET));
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
pub(crate) fn key_name(name: &str) -> Result<&str> {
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

/// Deletes the file the key `name` was put aside as: ONE file, in
/// `keys/`, whose name is exactly `<name>.aside-<digits>` and which is a
/// file itself (not a link, not a directory). Never a key of the vault
/// (`<name>.key`), never anything outside `keys/`.
pub(crate) fn discard_aside(home: &Home, name: &str, aside: &str) -> Result<()> {
    let digits = aside
        .strip_prefix(key_name(name)?)
        .and_then(|rest| rest.strip_prefix(".aside-"))
        .unwrap_or_default();
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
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

/// `clpsi vault serve`: the vault process. Runs until it is told to stop.
/// A vault nobody has asked anything for the idle time locks, and the
/// process goes on waiting.
pub async fn serve(home: Home) -> Result<()> {
    // This process holds keys in its memory: it writes no core file.
    crate::handoff::no_core_file()?;
    let path = socket_path(&home);
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    // One vault for a home: if another answers, this one is not needed.
    if UnixStream::connect(&path).is_ok() {
        return Ok(());
    }
    let _ = std::fs::remove_file(&path);
    let module = Module::Wasm(Wasm::load()?);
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
    loop {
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
        // And the peer's PROGRAM is this clpsi ([`peer_verdict`]: what that is worth on each system). The
        // weaker bar: it turns away a script that opens the socket itself, and not a program that runs
        // clpsi, or one that took its place. The lock is the bar.
        match peer_is_this_program(&stream) {
            Ok(Peer::ThisProgram) => {}
            // (Not a refusal. Said once a connection, so that a log shows this was the path taken.)
            Ok(Peer::NotReadable(pid)) => crate::dev_log(&accepted_unread(pid)),
            Err(why) => {
                refusal_logged(&format!(
                    "a peer that is not this clpsi was turned away: {why}"
                ));
                let refused = Answer {
                    error: Some("the vault process answers clpsi only".to_string()),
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
        let mut stop = false;
        while let Ok(mut frame) = read_frame(&mut stream) {
            let asked = psio::from_pssz::<Ask>(&frame);
            frame.fill(0);
            // (The operation's name, for the log of a refusal: never the account, a key or a password.)
            let op = match &asked {
                Ok(ask) if OPS.contains(&ask.op.as_str()) => ask.op.clone(),
                Ok(_) => "an operation that is none".to_string(),
                Err(_) => "what is not a request".to_string(),
            };
            let answer = match asked {
                Ok(ask) => {
                    stop = ask.op == "stop";
                    server
                        .handle_at(ask, Instant::now())
                        .unwrap_or_else(|error| Answer {
                            error: Some(format!("{error:#}")),
                            ..Answer::default()
                        })
                }
                Err(error) => Answer {
                    error: Some(format!("not a request: {error}")),
                    ..Answer::default()
                },
            };
            if let Some(why) = &answer.error {
                refusal_logged(&format!("{op} was refused: {why}"));
            }
            let answer = Answer {
                version: Some(VERSION),
                ..answer
            };
            if write_frame(&mut stream, &psio::to_pssz(&answer)).is_err() || stop {
                break;
            }
        }
        if stop {
            break;
        }
    }
    let _ = std::fs::remove_file(&path);
    let _ = std::fs::remove_file(server.home.path("vault.pid"));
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
/// process, or an older clpsi, after an update), the paths as written
/// are compared, so that a vault process from before an update is still
/// told to stop by the clpsi that replaced it. (On macOS the system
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
/// - macOS: the peer's program is THIS clpsi's file (`LOCAL_PEERPID`,
///   `proc_pidpath`), or it is turned away.
/// - Linux: the same where the kernel lets the program be read. WHERE
///   THE PEER MADE ITSELF UNDUMPABLE IT IS ANSWERED WITHOUT THE PROGRAM
///   BEING KNOWN. clpsi's own sign-in is such a peer, for good reason (it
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
) -> std::result::Result<Peer, String> {
    match (peer, me) {
        (PeerProgram::Undumpable(pid), _) if linux => Ok(Peer::NotReadable(*pid)),
        (PeerProgram::Undumpable(pid), _) => Err(format!(
            "pid {pid}: its program could not be read, and on this system that is no clpsi's doing"
        )),
        (PeerProgram::Unknown(why), _) => Err(format!("its program could not be said ({why})")),
        (PeerProgram::Path(_), None) => {
            Err("this process could not say its own program".to_string())
        }
        (PeerProgram::Path(peer), Some(me)) if same_file(peer, me, linux) => Ok(Peer::ThisProgram),
        (PeerProgram::Path(peer), Some(me)) => Err(format!(
            "its program is {}, this vault's is {}",
            peer.display(),
            me.display()
        )),
    }
}

fn peer_is_this_program(stream: &UnixStream) -> std::result::Result<Peer, String> {
    peer_verdict(
        &peer_program(stream),
        std::env::current_exe().ok().as_deref(),
        cfg!(target_os = "linux"),
    )
}

/// A peer that is answered: as what.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Peer {
    /// Its program is this clpsi's.
    ThisProgram,
    /// LINUX ONLY: its program could not be read (its pid). Answered all
    /// the same ([`peer_verdict`]), and said in the log each time.
    NotReadable(i32),
}

/// The log's line for a peer answered without its program being known.
fn accepted_unread(pid: i32) -> String {
    format!("vault: accepted, program not readable (pid {pid}: a same-user process that made itself undumpable; its program is not verified)")
}

/// WHAT `clpsi vault status` SAYS OF THE PEER CHECK where it is the
/// weaker one ([`peer_verdict`]), so that whoever looks at the vault's
/// state reads it there; None where the asking program is verified.
pub fn peer_check_note(linux: bool) -> Option<&'static str> {
    linux.then_some("on Linux the vault does not verify which program asks it: any program you run as this user can ask. What protects the keys is the lock")
}

/// A refusal of the vault process, said where a developer asked for
/// clpsi's log (`CLPSI_LOG`; the vault process has no terminal). WHAT IS
/// WRITTEN: which operation and why, as the asker was told. Never an
/// account's name, a key, a passphrase or a password: a refusal does not
/// repeat what it refused (the tests of each operation hold that).
fn refusal_logged(why: &str) {
    crate::dev_log(&format!("vault: {why}"));
}

// ---------------------------------------------------------------------
// clpsi's side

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
    /// test elsewhere in clpsi that needs something really signed.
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
        // terminal's as its input or output. The clpsi that starts it is
        // only the first to need a key: closing that terminal, or its
        // Ctrl-C, does not end the vault and lock the keys under every
        // other clpsi of the home.
        // (A test's own program is no clpsi: it starts no vault process.)
        if cfg!(test) {
            bail!("no vault process runs");
        }
        let exe = std::env::current_exe()?;
        let mut command = std::process::Command::new(exe);
        command
            .args(["vault", "serve"])
            .env("CLPSI_HOME", &self.home.0)
            .env_remove("CLPSI_PASSPHRASE")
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
        bail!("the vault process did not start (is vault.wasm beside clpsi? see CLPSI_VAULT_WASM)")
    }

    /// One request to the vault process and its answer, as the process gave it.
    fn answered(&self, ask: Ask) -> Result<Answer> {
        #[cfg(test)]
        if let Some(server) = &self.within {
            let mut server = server.lock().unwrap();
            let answer = server.handle(ask).unwrap_or_else(|error| Answer {
                error: Some(format!("{error:#}")),
                ..Answer::default()
            });
            return Ok(Answer {
                version: Some(VERSION),
                ..answer
            });
        }
        let mut stream = self.connect()?;
        stream.set_read_timeout(Some(Duration::from_secs(30)))?;
        // (The first unlock after a start derives the lock's key: scrypt, a second or so.)
        let gone = |_| anyhow!("host: the vault process ended: its keys are locked again");
        write_frame(&mut stream, &psio::to_pssz(&ask)).map_err(gone)?;
        let frame = read_frame(&mut stream).map_err(gone)?;
        psio::from_pssz::<Answer>(&frame).map_err(|e| anyhow!("the vault's answer: {e}"))
    }

    fn ask(&self, ask: Ask) -> Result<Answer> {
        let answer = self.answered(ask)?;
        // A PROCESS OF ANOTHER VERSION IS NOT TALKED TO: whatever it answered is not used. (`stop`, which does not
        // come this way and looks at no answer, is how it ends.)
        if answer.version != Some(VERSION) {
            bail!("{}", other_version(answer.version));
        }
        match answer.error {
            Some(error) => bail!("{error}"),
            None => Ok(answer),
        }
    }

    fn named(op: &str, name: &str) -> Ask {
        Ask {
            op: op.to_string(),
            name: name.to_string(),
            ..Ask::default()
        }
    }

    /// The names of the keys the vault has.
    pub fn names(&self) -> Result<Vec<String>> {
        Ok(self.ask(Self::named("names", ""))?.names)
    }
    /// Makes a key. Its public key (PEM).
    pub fn generate(&self, name: &str, passphrase: &str) -> Result<String> {
        Ok(self
            .ask(Ask {
                passphrase: passphrase.to_string(),
                ..Self::named("generate", name)
            })?
            .text)
    }
    /// Takes in a key (the text of a PEM key file). Its public key.
    pub fn import(&self, name: &str, key: &str, passphrase: &str) -> Result<String> {
        Ok(self
            .ask(Ask {
                passphrase: passphrase.to_string(),
                text: key.to_string(),
                ..Self::named("import", name)
            })?
            .text)
    }
    /// Gives a key out: as the text that was taken in (`form` empty), or
    /// as `pem` or `wif`. `password`: the VAULT's, asked of the person for
    /// this export (the vault process refuses without it, unlocked or not).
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
    /// Where the file is now.
    pub fn put_aside(&self, name: &str) -> Result<PathBuf> {
        Ok(self
            .home
            .path("keys")
            .join(self.ask(Self::named("put_aside", name))?.text))
    }
    /// THE SIGN-OUT (`forget`): the vault process forgets the account,
    /// LOCKED OR NOT: its key roots and its unlocked signing key, and with
    /// `aside` its key's file is put aside too (where it is now; none: the
    /// vault has no such file). Nothing is opened and nobody is asked
    /// anything.
    pub fn forget(&self, name: &str, aside: bool) -> Result<Option<PathBuf>> {
        let answer = self.ask(Ask {
            text: if aside { "aside" } else { "" }.to_string(),
            ..Self::named("forget", name)
        })?;
        Ok((!answer.text.is_empty()).then(|| self.home.path("keys").join(answer.text)))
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

    /// What the vault process says of its lock (it is started if none runs: locked).
    pub fn status(&self) -> Result<Status> {
        psio::from_pssz(&self.ask(Self::named("status", ""))?.bytes)
            .map_err(|e| anyhow!("the vault's answer: {e}"))
    }
    /// Unlocks the vault with its password. The status after it: `taken`
    /// names what was taken in while it was locked, to be SHOWN.
    pub fn unlock_vault(&self, password: &str) -> Result<Status> {
        psio::from_pssz(
            &self
                .ask(Ask {
                    passphrase: password.to_string(),
                    ..Self::named("unlock_vault", "")
                })?
                .bytes,
        )
        .map_err(|e| anyhow!("the vault's answer: {e}"))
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
    pub fn reset(&self) -> Result<()> {
        self.stop();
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
    pub fn public_key(&self, name: &str) -> Result<String> {
        Ok(self.ask(Self::named("public", name))?.text)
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
    /// The signature of a transaction's digest.
    pub fn sign_digest(&self, name: &str, digest: &[u8]) -> Result<Vec<u8>> {
        Ok(self
            .ask(Ask {
                bytes: digest.to_vec(),
                ..Self::named("sign", name)
            })?
            .bytes)
    }
    /// Ends the vault process, if one runs: every key is locked.
    pub fn stop(&self) -> bool {
        let Ok(mut stream) = UnixStream::connect(socket_path(&self.home)) else {
            return false;
        };
        let sent = write_frame(&mut stream, &psio::to_pssz(&Self::named("stop", ""))).is_ok();
        let _ = read_frame(&mut stream);
        sent
    }
    pub fn is_running(&self) -> bool {
        UnixStream::connect(socket_path(&self.home)).is_ok()
    }

    /// A transaction with this key's claim, packed, and its digest: what
    /// the vault is asked to sign. The key's claim is the FIRST; claims the
    /// transaction came with (evidence) follow it in their order, and are
    /// part of what is signed.
    pub fn prepare(
        &self,
        name: &str,
        mut transaction: psibase::Transaction,
    ) -> Result<(Vec<u8>, [u8; 32])> {
        let spki = self.spki(name)?;
        let service =
            psibase::verifier_for(&spki).ok_or_else(|| anyhow!("no verifier accepts this key"))?;
        transaction.claims.insert(
            0,
            psibase::Claim {
                service,
                rawData: spki.into(),
            },
        );
        let packed = psio::to_pssz(&transaction);
        let digest = psibase::sha256(&packed);
        Ok((packed, digest))
    }

    /// The signed transaction, packed: for the node.
    pub fn assemble(packed: Vec<u8>, signature: Vec<u8>) -> Vec<u8> {
        Self::assemble_with(packed, signature, Vec::new())
    }

    /// The same, with the proofs of the claims that follow the key's (in
    /// the claims' order): the signature is the first proof, as the key's
    /// claim is the first claim.
    pub fn assemble_with(packed: Vec<u8>, signature: Vec<u8>, proofs: Vec<Vec<u8>>) -> Vec<u8> {
        let mut all = vec![signature.into()];
        all.extend(proofs.into_iter().map(Into::into));
        psio::to_pssz(&psibase::SignedTransaction {
            transaction: psio::pssz::Nested::unchecked(packed),
            proofs: all,
            subjectiveData: None,
        })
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
mod tests {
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

    /// A key file as clpsi wrote it before the vault was a module of its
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
        let dir = std::env::temp_dir().join(format!("clpsi-vault-aside-{}", std::process::id()));
        let elsewhere = dir.join("elsewhere");
        std::fs::create_dir_all(dir.join("keys")).unwrap();
        std::fs::create_dir_all(&elsewhere).unwrap();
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
    fn signing_key(seed: u8) -> String {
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
        let dir = std::env::temp_dir().join(format!("clpsi-vault-export-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("keys")).unwrap();
        let (handed, secrets, enc) = root_secrets();
        let app = psibase::AccountNumber::from_exact("notes-x").unwrap().value;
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
            // (Last: they forget the roots.)
            (named("put_aside"), true),
            (named("forget"), true),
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
        let dir = std::env::temp_dir().join(format!("clpsi-vault-roots-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("keys")).unwrap();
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
    /// module asked with one app whatever the request names.
    #[test]
    fn an_apps_data_is_sealed_for_that_app_only_unlocked_and_until_the_sign_out() {
        use super::Ask;
        let dir = std::env::temp_dir().join(format!("clpsi-vault-sealing-{}", std::process::id()));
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
        // (That it is the browser's key and the browser's bound text: rust/psibase_vault/tests/sealing.rs.)
        assert!(
            sealed.starts_with(br#"{"v":1,"alg":"A256GCM","nonce":""#),
            "not the sealed text"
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

    /// What the sign-in hands over for `account`, all of it from the vault secret `[p; 32]`.
    fn handed_for(account: &str, p: u8) -> String {
        format!(
            r#"{{"chain":"{}","account":"{}","secret":"{}"}}"#,
            "c4".repeat(32),
            psibase::AccountNumber::from_exact(account).unwrap().value,
            format!("{p:02x}").repeat(32)
        )
    }

    /// What every request that needs the signing key or the key roots of `name` is answered, each in words:
    /// the refusal, or what was answered. (`sealed`: something sealed for `name` in notes-x; every answer
    /// here is the same each time it is asked.)
    fn answered_for(server: &mut super::Server, name: &str, sealed: &[u8]) -> Vec<String> {
        answers_of(|ask| server.handle(ask), name, sealed)
    }

    /// ([`answered_for`], of whoever answers: a vault's code in this thread, or a vault process through
    /// its client.)
    fn answers_of(
        mut asked: impl FnMut(super::Ask) -> anyhow::Result<super::Answer>,
        name: &str,
        sealed: &[u8],
    ) -> Vec<String> {
        use psibase_vault::roots::{key, Item, Use};
        let named = |op: &str| super::Ask {
            op: op.to_string(),
            name: name.to_string(),
            ..super::Ask::default()
        };
        let app = psibase::AccountNumber::from_exact("notes-x").unwrap().value;
        let (public, signed) = (
            psio::to_pssz(&Use {
                app,
                kind: key::PLAIN,
                label: "enc".into(),
                ..Use::default()
            }),
            psio::to_pssz(&Use {
                app,
                items: vec![Item {
                    value: vec![9; 32],
                    context: b"note/1".to_vec(),
                }],
                ..Use::default()
            }),
        );
        [
            named("unlocked"),
            named("spki"),
            super::Ask {
                bytes: vec![9; 32],
                ..named("sign")
            },
            named("has_roots"),
            super::Ask {
                bytes: public,
                ..named("app_pub")
            },
            super::Ask {
                bytes: signed,
                ..named("app_sign")
            },
            super::Ask {
                bytes: sealing("notes-x", "settings", sealed),
                ..named("app_open")
            },
        ]
        .into_iter()
        .map(|ask| {
            let op = ask.op.clone();
            match asked(ask) {
                Ok(answer) => format!("{op}: {} {:?}", answer.flag, answer.bytes),
                Err(error) => format!("{op}: REFUSED {error:#}"),
            }
        })
        .collect()
    }

    /// alice signed in on a home of the test's own (as [`with_alice`]) and bob beside her, his signing key
    /// under a passphrase of his own and his roots from another secret. The server; what is sealed for
    /// alice and for bob in notes-x; what alice's sign-in handed over.
    fn with_alice_and_bob(dir: &std::path::Path) -> (super::Server, Vec<u8>, Vec<u8>, String) {
        let (mut server, _, handed, _) = with_alice(dir);
        server
            .handle(super::Ask {
                op: "take_in".into(),
                name: "bob".into(),
                passphrase: "bob's own".into(),
                text: signing_key(8),
                roots: handed_for("bob", 2),
                ..super::Ask::default()
            })
            .unwrap();
        let mut sealed = |name: &str| {
            server
                .handle(super::Ask {
                    op: "app_seal".into(),
                    name: name.into(),
                    bytes: sealing("notes-x", "settings", b"what was sealed"),
                    ..super::Ask::default()
                })
                .unwrap()
                .bytes
        };
        let (alices, bobs) = (sealed("alice"), sealed("bob"));
        (server, alices, bobs, handed)
    }

    /// What a home that `name` never signed in on answers ([`answered_for`]): an unlocked vault with no key.
    fn never_answered_for(tag: &str, name: &str, sealed: &[u8]) -> Vec<String> {
        let dir =
            std::env::temp_dir().join(format!("clpsi-vault-never-{tag}-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("keys")).unwrap();
        let answered = answered_for(&mut opened(&dir), name, sealed);
        tidy(&dir);
        answered
    }

    /// A KEY PUT ASIDE SIGNS NOTHING MORE, AT ONCE: the module forgets the account's unlocked signing key
    /// with its roots, and every request that needs either is answered as on a home the account never
    /// signed in on. The other account of the vault is answered as before, answer for answer.
    /// FAULTS CAUGHT (each planted alone, seen to fail here, taken out): `put_aside` telling the module to
    /// forget the roots alone, as before; the module's `forget` leaving the unlocked key; leaving the
    /// roots; forgetting every account's keys; every account's roots.
    #[test]
    fn a_key_put_aside_signs_nothing_more_and_the_other_account_is_answered_as_before() {
        let dir = std::env::temp_dir().join(format!("clpsi-vault-signs-{}", std::process::id()));
        let (mut server, alices, bobs, _) = with_alice_and_bob(&dir);
        let before = answered_for(&mut server, "alice", &alices);
        let bob = answered_for(&mut server, "bob", &bobs);
        // (Signed in, each of them is answered: what follows is not a comparison of refusals.)
        for answers in [&before, &bob] {
            assert!(
                answers.iter().all(|answer| !answer.contains("REFUSED"))
                    && answers[0].starts_with("unlocked: true")
                    && answers[3].starts_with("has_roots: true"),
                "{answers:?}"
            );
        }
        server
            .handle(super::Ask {
                op: "put_aside".into(),
                name: "alice".into(),
                ..super::Ask::default()
            })
            .unwrap();
        assert_eq!(
            answered_for(&mut server, "alice", &alices),
            never_answered_for("aside", "alice", &alices)
        );
        assert_eq!(answered_for(&mut server, "bob", &bobs), bob);
        tidy(&dir);
    }

    /// The vault process a test's client asks ([`super::VaultClient::within`]), to ask it directly.
    fn inside(client: &super::VaultClient) -> std::sync::MutexGuard<'_, super::Server> {
        client.within.as_ref().unwrap().lock().unwrap()
    }

    /// The vault locks and is unlocked again: what it holds then is what its boxes held.
    fn locked_and_unlocked(server: &mut super::Server) {
        for (op, passphrase) in [("lock_now", ""), ("unlock_vault", PASSWORD)] {
            server
                .handle(super::Ask {
                    op: op.into(),
                    passphrase: passphrase.into(),
                    ..super::Ask::default()
                })
                .unwrap();
        }
    }

    /// `forget`, THE OPERATION: of one account, by a name that is a key's name, with its key's file or
    /// without it.
    /// FAULTS CAUGHT (each planted alone, seen to fail here, taken out): a text that is neither `aside`
    /// nor nothing taken for nothing; the module taking what is no name; the file put aside unasked; the
    /// file left where it was asked aside; an account with no file refused.
    #[test]
    fn forget_is_of_one_account_by_its_name_with_its_keys_file_or_without() {
        let dir = std::env::temp_dir().join(format!("clpsi-vault-forget-{}", std::process::id()));
        let (mut server, _, bobs, _) = with_alice_and_bob(&dir);
        let forget = |server: &mut super::Server, name: &str, text: &str| {
            server.handle(super::Ask {
                op: "forget".into(),
                name: name.into(),
                text: text.into(),
                ..super::Ask::default()
            })
        };
        let both = vec!["alice".to_string(), "bob".to_string()];
        let bob = answered_for(&mut server, "bob", &bobs);
        // What is no name, and a word that is neither `aside` nor nothing: refused, nothing forgotten or moved.
        for (name, text, why) in [
            ("", "", "a key's name is"),
            ("../bob", "", "a key's name is"),
            ("bob.key", "", "a key's name is"),
            ("bob", "all", "forget takes `aside` or nothing"),
        ] {
            let said = refusal(forget(&mut server, name, text));
            assert!(said.starts_with(why), "{name:?} {text:?}: {said}");
        }
        assert_eq!(
            (answered_for(&mut server, "bob", &bobs), server.names()),
            (bob, both.clone())
        );
        // Without its file: the file stays where it is, and nothing is answered.
        let answer = forget(&mut server, "alice", "").unwrap();
        assert_eq!((answer.text.as_str(), server.names()), ("", both));
        // With it: the file is put aside, and its new name is the answer.
        let answer = forget(&mut server, "bob", "aside").unwrap();
        assert_eq!(
            (answer.text, server.names()),
            (
                format!("bob.aside-{}", std::process::id()),
                vec!["alice".to_string()]
            )
        );
        // An account the vault has no file of: nothing to put aside, and that is no refusal.
        assert_eq!(refusal(forget(&mut server, "carol", "aside")), "ANSWERED");
        tidy(&dir);
    }

    /// SIGNING OUT, THE KEY UNDER A PASSPHRASE THE PERSON TYPED (clpsi keeps nothing for it): the key's file
    /// is the person's own and stays, and the vault forgets the account all the same. Every request that
    /// needs her roots or her signing key is answered as on a home she never signed in on, at once and
    /// after the vault locked and was unlocked again; nothing is said, for nothing remains; and the other
    /// account is answered as before.
    /// FAULTS CAUGHT (each planted alone, seen to fail here, taken out): the sign-out telling the vault
    /// only where a key goes aside, as before; `forget` leaving the roots' box (the unlock brings them
    /// back); not telling the module; dropping every account's box; putting the file aside unasked.
    #[test]
    fn signing_out_forgets_the_account_where_its_key_is_the_persons_own_and_stays() {
        let dir =
            std::env::temp_dir().join(format!("clpsi-vault-out-typed-{}", std::process::id()));
        let (mut server, alices, bobs, _) = with_alice_and_bob(&dir);
        let bob = answered_for(&mut server, "bob", &bobs);
        let never = never_answered_for("typed", "alice", &alices);
        let client = super::VaultClient::within(&crate::config::Home(dir.clone()), server);
        let keep = crate::keep::Keep::with(None, dir.join("passphrases"));
        let said = crate::keep::sign_out(&keep, &client, "alice");
        assert!(said.is_empty(), "{said:?}");
        let mut server = inside(&client);
        assert_eq!(answered_for(&mut server, "alice", &alices), never);
        assert_eq!(
            (answered_for(&mut server, "bob", &bobs), server.names()),
            (bob.clone(), vec!["alice".to_string(), "bob".to_string()])
        );
        // (Locked, the module forgot every signing key: of bob, what his roots answer is compared.)
        locked_and_unlocked(&mut server);
        assert_eq!(answered_for(&mut server, "alice", &alices), never);
        assert_eq!(answered_for(&mut server, "bob", &bobs)[3..], bob[3..]);
        let _ = std::fs::remove_dir(dir.join("passphrases"));
        tidy(&dir);
    }

    /// SIGNING OUT, THE KEY UNDER A PASSPHRASE clpsi MADE AND KEPT: the vault forgets the account and puts
    /// its key aside in the one operation, and with the passphrase confirmed gone that file is deleted:
    /// nothing of the key remains, and nothing is said.
    /// FAULTS CAUGHT (each planted alone, seen to fail here, taken out): `forget` leaving the file where
    /// it was asked aside; the sign-out asking it without the file.
    #[test]
    fn signing_out_deletes_the_key_clpsi_kept_a_passphrase_for_and_the_vault_forgets_the_account() {
        let dir = std::env::temp_dir().join(format!("clpsi-vault-out-kept-{}", std::process::id()));
        let (server, alices, _, _) = with_alice_and_bob(&dir);
        let never = never_answered_for("kept", "alice", &alices);
        let client = super::VaultClient::within(&crate::config::Home(dir.clone()), server);
        let keep = crate::keep::Keep::with(None, dir.join("passphrases"));
        keep.keep("alice", "correct horse").unwrap();
        let said = crate::keep::sign_out(&keep, &client, "alice");
        assert!(said.is_empty(), "{said:?}");
        let mut left = std::collections::BTreeMap::new();
        files_under(&dir.join("keys"), &dir.join("keys"), &mut left);
        assert_eq!(left.keys().collect::<Vec<_>>(), ["bob.key"]);
        assert_eq!(answered_for(&mut inside(&client), "alice", &alices), never);
        // (Asked aside once more, there is no file of hers: the client reads no name as no file.)
        assert_eq!(
            client
                .forget("alice", true)
                .map_err(|error| format!("{error:#}")),
            Ok(None)
        );
        let _ = std::fs::remove_dir(dir.join("passphrases"));
        tidy(&dir);
    }

    /// SIGNING OUT WITH THE VAULT LOCKED. Nobody is asked the vault's password and nothing is opened: the
    /// vault stays locked, forgets the account (the box of its roots goes, so that no unlock brings them
    /// back) and puts aside the key clpsi kept a passphrase for. That file is KEPT, because a locked vault
    /// does not say whether the passphrase opened it, and the user is told where it is. Unlocked
    /// afterwards, every request that needs her roots or her signing key is answered as on a home she
    /// never signed in on, and the other account's roots as before. HER NEXT SIGN-IN, with the same
    /// secret and another signing key, is taken in while the vault is still locked (it replaces nothing),
    /// and what was sealed before the sign-out opens. Unlocked, the vault does say: a key that what is
    /// kept does not open stays, and nothing is said.
    /// FAULTS CAUGHT (each planted alone, seen to fail here, taken out): `forget` not among what a locked
    /// vault answers; a locked vault's silence taken for "does not open"; an unlocked vault's "does not
    /// open" taken for silence; `forget` moving no file while locked; leaving the roots' box.
    #[test]
    fn signing_out_with_the_vault_locked_forgets_the_account_and_the_next_sign_in_opens_the_same_data(
    ) {
        let dir =
            std::env::temp_dir().join(format!("clpsi-vault-out-locked-{}", std::process::id()));
        let (mut server, alices, bobs, handed) = with_alice_and_bob(&dir);
        let bob = answered_for(&mut server, "bob", &bobs);
        let never = never_answered_for("locked", "alice", &alices);
        let asked = |op: &str, passphrase: &str| super::Ask {
            op: op.into(),
            passphrase: passphrase.into(),
            ..super::Ask::default()
        };
        server.handle(asked("lock_now", "")).unwrap();
        let client = super::VaultClient::within(&crate::config::Home(dir.clone()), server);
        let keep = crate::keep::Keep::with(None, dir.join("passphrases"));
        keep.keep("alice", "correct horse").unwrap();
        let said = crate::keep::sign_out(&keep, &client, "alice");
        let aside = format!("alice.aside-{}", std::process::id());
        assert!(
            said.len() == 1 && said[0].contains("the vault is locked") && said[0].contains(&aside),
            "{said:?}"
        );
        let mut left = std::collections::BTreeMap::new();
        files_under(&dir.join("keys"), &dir.join("keys"), &mut left);
        assert_eq!(left.keys().collect::<Vec<_>>(), [aside.as_str(), "bob.key"]);
        {
            let mut server = inside(&client);
            assert!(status_of(&mut server).locked, "the sign-out opened nothing");
            server.handle(asked("unlock_vault", PASSWORD)).unwrap();
            assert_eq!(answered_for(&mut server, "alice", &alices), never);
            assert_eq!(answered_for(&mut server, "bob", &bobs)[3..], bob[3..]);
            server.handle(asked("lock_now", "")).unwrap();
        }
        let usable = client.take_in("alice", &signing_key(11), "correct horse", &handed);
        assert_eq!(usable.map_err(|error| format!("{error:#}")), Ok(false));
        let opened = {
            let mut server = inside(&client);
            server.handle(asked("unlock_vault", PASSWORD)).unwrap();
            server.handle(super::Ask {
                op: "app_open".into(),
                name: "alice".into(),
                bytes: sealing("notes-x", "settings", &alices),
                ..super::Ask::default()
            })
        };
        assert_eq!(opened.unwrap().bytes, b"what was sealed");
        keep.keep("bob", "of a key from before").unwrap();
        let said = crate::keep::sign_out(&keep, &client, "bob");
        assert!(
            said.is_empty() && inside(&client).names().contains(&"bob".to_string()),
            "{said:?}"
        );
        let _ = std::fs::remove_dir(dir.join("passphrases"));
        tidy(&dir);
    }

    /// SIGNING OUT OF ANOTHER NETWORK (`clpsi logout --network <address>`) is a sign-out like the home's own: the
    /// session beside the home's own goes, and the vault forgets that network's account. A network nobody
    /// is signed in on: nothing is removed and nothing forgotten.
    /// FAULTS CAUGHT (each planted alone, seen to fail here, taken out): the session's file removed and
    /// the vault not told, as before; a sign-out answered where no session was there to remove.
    #[test]
    fn signing_out_of_another_network_forgets_that_networks_account_in_the_vault() {
        use crate::networks;
        let dir = std::env::temp_dir().join(format!("clpsi-vault-out-side-{}", std::process::id()));
        let (mut server, alices, bobs, _) = with_alice_and_bob(&dir);
        let bob = answered_for(&mut server, "bob", &bobs);
        let never = never_answered_for("side", "alice", &alices);
        let home = crate::config::Home(dir.clone());
        let client = super::VaultClient::within(&home, server);
        let keep = crate::keep::Keep::with(None, dir.join("passphrases"));
        let alice = crate::config::Session {
            api: Some("https://side.example".into()),
            user: Some("alice".into()),
            key: Some("alice".into()),
            ..Default::default()
        };
        networks::save_side(&home, "side.example", &alice).unwrap();
        assert!(crate::keep::sign_out_side(&home, "other.example", &keep, &client).is_none());
        let out = crate::keep::sign_out_side(&home, "side.example", &keep, &client);
        assert!(
            matches!(&out, Some((was, said)) if was.user == alice.user && said.is_empty()),
            "{:?}",
            out.map(|(_, said)| said)
        );
        assert!(networks::side(&home, "side.example").is_none());
        assert_eq!(answered_for(&mut inside(&client), "alice", &alices), never);
        assert_eq!(answered_for(&mut inside(&client), "bob", &bobs), bob);
        for made in ["networks", "passphrases"] {
            let _ = std::fs::remove_dir(dir.join(made));
        }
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
        let dir = std::env::temp_dir().join(format!("clpsi-vault-modules-{}", std::process::id()));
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
        std::fs::create_dir_all(dir.join("keys")).unwrap();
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
        let dir = std::env::temp_dir().join(format!("clpsi-vault-locked-{}", std::process::id()));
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
        let bare = std::env::temp_dir().join(format!("clpsi-vault-bare-{}", std::process::id()));
        std::fs::create_dir_all(bare.join("keys")).unwrap();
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
    /// This one has its own two lists: the seven a locked vault answers, which the table must equal exactly,
    /// and every other operation, each asked of a locked vault (one that was unlocked and locked again with
    /// alice's key and roots in it, and one freshly started) and each refused with the one sentence, which
    /// names no account. The two lists together must be the table of all operations ([`super::OPS`]): a
    /// new operation nobody put in one of them fails it.
    /// FAULTS CAUGHT (each planted alone, seen to fail, taken out): `public`, `unlocked`, `set_idle`, `opens`,
    /// `discard` or `export` added to `WHILE_LOCKED` (each caught by THIS test only); `names` or `has_roots`
    /// added (caught here and by a neighbour).
    #[test]
    fn a_locked_vault_answers_these_seven_operations_and_refuses_each_of_the_others_by_name() {
        use super::{Ask, OPS, WHILE_LOCKED};
        const ANSWERED: [&str; 7] = [
            "status",
            "unlock_vault",
            "set_password",
            "take_in",
            "forget",
            "lock_now",
            "stop",
        ];
        const REFUSED: [&str; 20] = [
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
            "the table of what a locked vault answers is not the seven"
        );
        assert_eq!(
            sorted(OPS),
            sorted(&[&ANSWERED[..], &REFUSED[..]].concat()),
            "an operation is in neither list of this test (or in both, or gone)"
        );

        let dir = std::env::temp_dir().join(format!("clpsi-vault-six-{}", std::process::id()));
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

    /// FAULTS CAUGHT: the idle clock moved by a REFUSED request; moved by `status`; moved by a request of a
    /// locked vault; not moved by a successful one; the idle time not locking at all.
    #[test]
    fn the_idle_time_runs_from_the_last_successful_operation_and_a_refused_one_does_not_move_it() {
        use super::Ask;
        use std::time::Duration;
        let dir = std::env::temp_dir().join(format!("clpsi-vault-idle-{}", std::process::id()));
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
        let dir = std::env::temp_dir().join(format!("clpsi-vault-wake-{}", std::process::id()));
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
        let dir = std::env::temp_dir().join(format!("clpsi-vault-takein-{}", std::process::id()));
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
        let dir = std::env::temp_dir().join(format!("clpsi-vault-password-{}", std::process::id()));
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
        let dir = std::env::temp_dir().join(format!("clpsi-vault-dropped-{}", std::process::id()));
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
    /// unlock; the swap usable before the unlock; the key's file left under the passphrase of before (clpsi
    /// could then not open the key it was just handed).
    #[test]
    fn a_locked_take_in_with_the_same_signing_key_replaces_the_roots_and_the_unlock_names_it() {
        use super::Ask;
        let dir = std::env::temp_dir().join(format!("clpsi-vault-replaced-{}", std::process::id()));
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

    /// clpsi DOES NOT TALK TO A VAULT PROCESS OF ANOTHER VERSION (one started by the clpsi of before, still
    /// running with the rules of before: it would answer an export without the vault's password). A process
    /// is played here on the home's socket, answering as one of before does (no `version`), then as this one.
    /// FAULTS CAUGHT: the answer of another version's process used (status, export, anything); the refusal
    /// not saying what to do; `stop` refused to it too (it could then only be killed); this version's own
    /// process refused.
    #[test]
    fn clpsi_refuses_in_words_a_vault_process_of_another_version_and_can_still_stop_it() {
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
        // (A short path: a socket's name is at most about a hundred bytes.)
        let dir = std::path::PathBuf::from(format!("/tmp/clpsi-vv-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let home = crate::config::Home(dir.clone());
        let listener = std::os::unix::net::UnixListener::bind(super::socket_path(&home)).unwrap();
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
        let vault = super::VaultClient::new(&home);
        for refused in [
            vault.status().map(|_| ()),
            vault.export("alice", "x", "", "y").map(|_| ()),
        ] {
            let said = format!("{:#}", refused.unwrap_err());
            assert!(
                said.contains("another version of clpsi")
                    && said.contains("it speaks an older one")
                    && said.contains("clpsi vault stop"),
                "{said}"
            );
        }
        assert!(vault.stop());
        assert!(format!("{:#}", vault.status().unwrap_err())
            .contains(&format!("it speaks {}", super::VERSION + 1)));
        // This version's own process is talked to.
        assert!(vault.status().unwrap().password_set);
        assert_eq!(vault.export("alice", "x", "", "y").unwrap(), "A KEY");
        assert_eq!(
            played.join().unwrap(),
            ["status", "export", "stop", "status", "status", "export"]
        );
        let _ = std::fs::remove_file(super::socket_path(&home));
        let _ = std::fs::remove_dir(&dir);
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
            "clpsi-vault-export-password-{}",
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

    /// FAULT CAUGHT: the peer's program not compared (any program's connection taken as clpsi's). What this
    /// does NOT show: that a program which RUNS clpsi is stopped. It is not; the lock is the bar.
    #[test]
    fn the_peer_of_a_connection_is_known_by_its_program() {
        use super::PeerProgram;
        let dir = std::env::temp_dir().join(format!("clpsi-vault-peer-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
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
            let why = super::peer_verdict(&other, Some(&me), linux).unwrap_err();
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
            .contains("pid 7"));
        // Not said at all (the peer is gone, the system refused for another reason): turned away, on both.
        for linux in [false, true] {
            let why = peer_verdict(
                &PeerProgram::Unknown("no such process".into()),
                Some(&me),
                linux,
            )
            .unwrap_err();
            assert!(why.contains("no such process"), "{why}");
            assert!(peer_verdict(&PeerProgram::Path(me.clone()), None, linux).is_err());
            assert_eq!(
                peer_verdict(&PeerProgram::Path(me.clone()), Some(&me), linux),
                Ok(Peer::ThisProgram)
            );
        }
        // A program whose file was replaced since it started: Linux marks the path. The same path is the same
        // program there (whichever side is the older), another path is not, and on macOS nothing of this applies.
        let gone = Path::new("/nowhere/at/all/clpsi");
        let marked = Path::new("/nowhere/at/all/clpsi (deleted)");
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

    /// THE VAULT PROCESS OF THE TEST BELOW, and no test by itself: that test starts this test program once
    /// more with this one test named and the home to serve in `CLPSI_TEST_VAULT_HOME`. It is
    /// [`super::serve`], as `clpsi vault serve` runs it: the socket, the look at who asks, the module as it
    /// is shipped (vault.wasm). Without that variable (run by hand with `--ignored`) it does nothing.
    #[test]
    #[ignore = "the vault process of another test, which starts it"]
    fn the_vault_process_of_a_test() {
        let Some(home) = std::env::var_os("CLPSI_TEST_VAULT_HOME") else {
            return;
        };
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(super::serve(crate::config::Home(home.into())))
            .unwrap();
    }

    /// A vault process of a test's own on a home of its own: THIS TEST PROGRAM started once more, as
    /// [`the_vault_process_of_a_test`]. The process answers the program it is itself, so the test's
    /// [`super::VaultClient`] is answered over the socket. It is ended, and its home taken away file by
    /// file (nothing is removed by a tree), whatever the test does. THE MODULE IS WHERE
    /// `CLPSI_VAULT_WASM` SAYS, as the suite's command names it: a test program has no clpsi beside it,
    /// and so no vault.wasm.
    struct Process(std::process::Child, std::path::PathBuf);
    impl Process {
        fn started(tag: &str) -> Process {
            use std::process::Stdio;
            // (A short path: a socket's name is at most about a hundred bytes.)
            let home =
                std::path::PathBuf::from(format!("/tmp/clpsi-vs-{tag}-{}", std::process::id()));
            std::fs::create_dir_all(&home).unwrap();
            let mut process = Process(
                std::process::Command::new(std::env::current_exe().unwrap())
                    .args([
                        "--exact",
                        "vaultd::tests::the_vault_process_of_a_test",
                        "--ignored",
                        "--nocapture",
                    ])
                    .env("CLPSI_TEST_VAULT_HOME", &home)
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .spawn()
                    .unwrap(),
                home,
            );
            let end = std::time::Instant::now() + std::time::Duration::from_secs(60);
            while std::os::unix::net::UnixStream::connect(process.1.join("vault.sock")).is_err() {
                assert!(
                    std::time::Instant::now() < end && process.0.try_wait().unwrap().is_none(),
                    "the vault process did not open its socket: it needs the vault's module, vault.wasm, named by CLPSI_VAULT_WASM (rust/clpsi/dev-build.sh builds one)"
                );
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
            process
        }
    }
    impl Drop for Process {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
            // (The socket is no file to read. Then each file by its own path, and the folders they were in.)
            let _ = std::fs::remove_file(self.1.join("vault.sock"));
            tidy(&self.1);
            for made in ["passphrases", "networks"] {
                let _ = std::fs::remove_dir(self.1.join(made));
            }
            let _ = std::fs::remove_dir(&self.1);
        }
    }

    /// THE SIGN-OUT WITH THE VAULT UNLOCKED, THROUGH A VAULT PROCESS: its socket, its look at who asks, and
    /// its module as it is shipped (vault.wasm). alice and bob are signed in to one process, each with an
    /// unlocked signing key and key roots in the module. Then what `clpsi logout` calls is called for
    /// alice ([`crate::signed_out`]: the store of kept passphrases is given, a file store, where the
    /// command finds the system's). Nothing is left to say; the process answers for her as for an account
    /// that never signed in (a signing request is refused, her roots are not there); bob's key still
    /// signs, he is answered as before, answer for answer; and the key her kept passphrase opened is gone
    /// from the vault's folder. THE NEXT SIGN-IN with the same secret opens what was sealed for her
    /// before. And the session on another network, by what `clpsi logout --network <address>` calls
    /// ([`crate::keep::sign_out_side`]). AT THE END each sign-out has left the other account's: bob's key
    /// is gone from the vault's folder too (what was kept for it was still there to open it), and alice's
    /// key of the sign-in since, with what is kept for it, is there.
    ///
    /// WHAT THIS IS NOT: the `clpsi` binary itself. The process is this test program started once more
    /// ([`Process`]) and the sign-out is the function the command's arm calls, not the command; the
    /// binary's own arms are run, with the vault locked, by tests/vault_peer.rs.
    ///
    /// FAULTS CAUGHT (each planted alone, seen to fail here, taken out): the client not sending `forget`;
    /// the process answering `forget` and not telling the module; the module, as it is built for the
    /// process, leaving the unlocked key at `forget`, leaving the roots, forgetting every account's key,
    /// every account's roots; what the command calls signing nobody out; an unlocked vault taken for one
    /// that did not say; the file a key was put aside as not deleted; the key left in the vault's list; a
    /// process that takes no key in again under a name it forgot; another network's sign-out asking the
    /// vault nothing, or not finding the session; a store that removes every kept passphrase at one
    /// sign-out. (And, for the line that says both are signed in: the module not keeping a key it sealed
    /// unlocked.)
    #[test]
    fn a_sign_out_through_an_unlocked_vault_process_forgets_that_account_and_no_other() {
        let process = Process::started("so");
        let home = crate::config::Home(process.1.clone());
        let client = super::VaultClient::new(&home);
        let keep = crate::keep::Keep::with(None, home.path("passphrases"));
        client.set_password("", PASSWORD).unwrap();
        let (alices_roots, _, _) = root_secrets();
        let answers = |name: &str, sealed: &[u8]| answers_of(|ask| client.ask(ask), name, sealed);
        let session = |address: &str, name: &str| crate::config::Session {
            api: Some(crate::networks::api_of(address)),
            user: Some(name.to_string()),
            key: Some(name.to_string()),
            ..crate::config::Session::default()
        };
        // Both sign in as the terminal's sign-in does: the key and the roots go to the vault, and the
        // passphrase the key's file is under is kept. alice on the home's own network, bob on another.
        for (name, seed, passphrase, roots) in [
            ("alice", 7, "correct horse", alices_roots.clone()),
            ("bob", 8, "bob's own", handed_for("bob", 2)),
        ] {
            client
                .take_in(name, &signing_key(seed), passphrase, &roots)
                .unwrap();
            keep.keep(name, passphrase).unwrap();
        }
        session("home.example", "alice").save(&home).unwrap();
        crate::networks::save_side(&home, "side.example", &session("side.example", "bob")).unwrap();
        let sealed_for = |name: &str| {
            client
                .ask(super::Ask {
                    op: "app_seal".into(),
                    name: name.into(),
                    bytes: sealing("notes-x", "settings", b"what was sealed"),
                    ..super::Ask::default()
                })
                .unwrap()
                .bytes
        };
        let (alices, bobs) = (sealed_for("alice"), sealed_for("bob"));
        let (before, bob) = (answers("alice", &alices), answers("bob", &bobs));
        // (Signed in, each of them is answered: what follows is not a comparison of refusals.)
        for answers in [&before, &bob] {
            assert!(
                answers.iter().all(|answer| !answer.contains("REFUSED"))
                    && answers[0].starts_with("unlocked: true")
                    && answers[3].starts_with("has_roots: true"),
                "{answers:?}"
            );
        }

        // `clpsi logout`: the home's own session, as the command reads it.
        let said = crate::signed_out(&keep, &home, &crate::config::Session::load(&home));
        assert_eq!(said, Vec::<String>::new());
        assert_eq!(
            answers("alice", &alices),
            never_answered_for("process", "alice", &alices)
        );
        assert_eq!(answers("bob", &bobs), bob);
        let keys = || {
            let mut keys = std::collections::BTreeMap::new();
            files_under(&home.path("keys"), &home.path("keys"), &mut keys);
            keys.into_keys().collect::<Vec<_>>()
        };
        assert_eq!(keys(), ["bob.key"]);

        // THE NEXT SIGN-IN: a key made anew, as a sign-in through the browser makes one, and the same secret.
        let words = |error: anyhow::Error| format!("{error:#}");
        let again = client
            .take_in("alice", &signing_key(11), "another", &alices_roots)
            .map_err(words);
        keep.keep("alice", "another").unwrap();
        let opened = client
            .ask(super::Ask {
                op: "app_open".into(),
                name: "alice".into(),
                bytes: sealing("notes-x", "settings", &alices),
                ..super::Ask::default()
            })
            .map(|answer| answer.bytes)
            .map_err(words);
        assert_eq!((again, opened), (Ok(true), Ok(b"what was sealed".to_vec())));

        // `clpsi logout --network side.example`: bob's session, beside the home's own.
        let said = crate::keep::sign_out_side(
            &home,
            "side.example",
            &keep,
            &super::VaultClient::new(&home),
        )
        .map(|(_, said)| said);
        assert_eq!(
            (said, answers("bob", &bobs)),
            (
                Some(Vec::new()),
                never_answered_for("process-side", "bob", &bobs)
            )
        );

        // WHAT IS LEFT. alice's sign-out left what is kept for bob's key: so his key left the vault at HIS
        // sign-out. And his left hers, the one of her sign-in since, with what is kept for it.
        assert_eq!(
            (keys(), keep.kept("alice")),
            (vec!["alice.key".to_string()], vec!["another".to_string()])
        );
    }
}
