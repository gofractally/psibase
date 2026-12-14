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
//! an agent, until it has been idle for a while (`$CLPSI_VAULT_IDLE`
//! seconds, 900) or is told to stop: a key is unlocked once, with its
//! passphrase, and signs for every clpsi of the user after that. The
//! passphrase goes from the user to this channel and nowhere else: it is
//! typed into clpsi's own question (never a view's) or given in
//! `$CLPSI_PASSPHRASE`; no plugin and no view is on the way.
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
//! anything made from them. When the process ends they are gone, and
//! the account's key in an app is answered again only after the next
//! sign-in through the browser.

use crate::config::{write_private, Home};
use anyhow::{anyhow, bail, Context, Result};
use psibase_vault::{method, Reply, Request};
use psio::{PsszPack, PsszUnpack};
use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::time::Duration;

/// What clpsi asks the vault process. The process adds what the module
/// needs of the world (the key's file, randomness) and stores what comes
/// back. NEVER `Debug`: it carries a passphrase (`crate::keep::never_debug`).
#[derive(Clone, Default, PsszPack, PsszUnpack)]
pub(crate) struct Ask {
    /// `names`, `generate`, `import`, `export`, `public`, `unlock`,
    /// `unlocked`, `spki`, `sign`, `stop`; `rewrap` (`passphrase`: the
    /// one the key is under, `text`: the one to put it under); `opens`
    /// (whether `passphrase` opens the key: a flag, nothing is unlocked);
    /// `put_aside` (answers the file's new name) and `discard` (`text`:
    /// that name; the file is deleted). The account's key roots:
    /// `hold_roots` (`text`: `psibase_vault::roots::Handed`, JSON; kept
    /// in the process's memory only), `has_roots` (a flag), `app_decap`
    /// and `app_sign` (`bytes`: a packed `psibase_vault::roots::Use`;
    /// answers a packed `Vec<Vec<u8>>`). `put_aside` forgets them (they
    /// are made again from the passkey at the next sign-in through the
    /// browser).
    op: String,
    name: String,
    passphrase: String,
    text: String,
    bytes: Vec<u8>,
}

#[derive(Debug, Clone, Default, PsszPack, PsszUnpack)]
struct Answer {
    error: Option<String>,
    text: String,
    bytes: Vec<u8>,
    names: Vec<String>,
    flag: bool,
}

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

struct Server {
    home: Home,
    module: Module,
}

impl Server {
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

    fn handle(&mut self, ask: Ask) -> Result<Answer> {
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
                // The account's key roots go with its key: forgotten.
                let _ = self.module.ask(&request(method::ROOTS_FORGET));
                Answer {
                    text: aside,
                    ..Answer::default()
                }
            }
            // THE ACCOUNT'S KEY ROOTS: handed to the module, which holds
            // them in its memory. Nothing of them is written anywhere:
            // the module answers no file for them, and none is made here.
            "hold_roots" => {
                key_name(&ask.name)?;
                Answer {
                    bytes: self
                        .module(Request {
                            text: ask.text.clone(),
                            ..request(method::ROOTS_HOLD)
                        })?
                        .bytes,
                    ..Answer::default()
                }
            }
            "has_roots" => Answer {
                flag: self.module(request(method::ROOTS_HELD))?.flag,
                ..Answer::default()
            },
            "app_decap" | "app_sign" => {
                let method = if ask.op == "app_sign" {
                    method::APP_SIGN
                } else {
                    method::APP_DECAP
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
            other => bail!("the vault process has no `{other}`"),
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

/// `clpsi vault serve`: the vault process. Runs until it is told to stop
/// or nobody has asked it anything for the idle time.
pub async fn serve(home: Home) -> Result<()> {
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
    let idle = Duration::from_secs(
        std::env::var("CLPSI_VAULT_IDLE")
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(900),
    );
    let me = unsafe { libc_getuid() };
    let mut server = Server { home, module };
    loop {
        let accepted = tokio::time::timeout(idle, listener.accept()).await;
        let stream = match accepted {
            // Idle: the keys are locked by ending.
            Err(_) => break,
            Ok(Err(_)) => continue,
            Ok(Ok((stream, _))) => stream,
        };
        // The socket's file is the user's alone; the peer is checked too.
        match stream.peer_cred() {
            Ok(peer) if peer.uid() == me => {}
            _ => continue,
        }
        let mut stream = stream.into_std()?;
        stream.set_nonblocking(false)?;
        stream.set_read_timeout(Some(Duration::from_secs(10)))?;
        // One connection, one or more requests, one at a time.
        let mut stop = false;
        while let Ok(frame) = read_frame(&mut stream) {
            let answer = match psio::from_pssz::<Ask>(&frame) {
                Ok(ask) if ask.op == "stop" => {
                    stop = true;
                    Answer::default()
                }
                Ok(ask) => server.handle(ask).unwrap_or_else(|error| Answer {
                    error: Some(format!("{error:#}")),
                    ..Answer::default()
                }),
                Err(error) => Answer {
                    error: Some(format!("not a request: {error}")),
                    ..Answer::default()
                },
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

// ---------------------------------------------------------------------
// clpsi's side

/// The channel to the vault process. Every call is one request and its
/// answer; nothing of a key but its public half and signatures comes back
/// (and, to `export`, the key the user asked to take out).
#[derive(Clone)]
pub struct VaultClient {
    home: Home,
}

impl VaultClient {
    pub fn new(home: &Home) -> VaultClient {
        VaultClient { home: home.clone() }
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

    fn ask(&self, ask: Ask) -> Result<Answer> {
        let mut stream = self.connect()?;
        stream.set_read_timeout(Some(Duration::from_secs(30)))?;
        let gone = |_| anyhow!("host: the vault process ended: its keys are locked again");
        write_frame(&mut stream, &psio::to_pssz(&ask)).map_err(gone)?;
        let frame = read_frame(&mut stream).map_err(gone)?;
        let answer =
            psio::from_pssz::<Answer>(&frame).map_err(|e| anyhow!("the vault's answer: {e}"))?;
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
    /// as `pem` or `wif`.
    pub fn export(&self, name: &str, passphrase: &str, form: &str) -> Result<String> {
        Ok(self
            .ask(Ask {
                passphrase: passphrase.to_string(),
                text: form.to_string(),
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
    /// Hands the vault process the key roots of the account `name`
    /// (`handed`: `psibase_vault::roots::Handed`, JSON), to hold in its
    /// memory until it ends: nothing of them is written anywhere. The
    /// two PUBLIC roots (65 + 65 bytes).
    pub fn hold_roots(&self, name: &str, handed: &str) -> Result<Vec<u8>> {
        Ok(self
            .ask(Ask {
                text: handed.to_string(),
                ..Self::named("hold_roots", name)
            })?
            .bytes)
    }
    /// Whether the vault process holds key roots of the account `name`.
    pub fn has_roots(&self, name: &str) -> bool {
        self.ask(Self::named("has_roots", name))
            .is_ok_and(|answer| answer.flag)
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

/// Whether a number is an account's: not 0, and the number of the name it reads as.
fn is_account(number: u64) -> bool {
    number != 0
        && psibase::AccountNumber::from_exact(&psibase::AccountNumber::new(number).to_string())
            .is_ok_and(|named| named.value == number)
}

#[cfg(test)]
mod tests {
    use psibase_vault::{method, Request, Vault};
    use ring::{aead, pbkdf2, rand::SecureRandom};
    use std::num::NonZeroU32;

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

    /// What must never be on a disk: an account's two root private keys, and its private key in an app.
    fn root_secrets() -> (String, Vec<Vec<u8>>, psibase_app_keys::Xprv) {
        use psibase_app_keys as keys;
        let chain = [0xc4u8; 32];
        let account = psibase::AccountNumber::from_exact("alice").unwrap().value;
        let enc = keys::root_private(&[1; 32], &chain, account, keys::KIND_ENC).unwrap();
        let sig = keys::root_private(&[1; 32], &chain, account, keys::KIND_SIG).unwrap();
        let hex = |bytes: &[u8]| bytes.iter().map(|b| format!("{b:02x}")).collect::<String>();
        let whole = |root: &keys::Xprv| hex(&[root.key, root.chain_code].concat());
        let handed = format!(
            r#"{{"chain":"{}","account":"{account}","enc":"{}","sig":"{}"}}"#,
            hex(&chain),
            whole(&enc),
            whole(&sig)
        );
        let app = psibase::AccountNumber::from_exact("notes-x").unwrap().value;
        let secrets = vec![
            enc.key.to_vec(),
            enc.chain_code.to_vec(),
            sig.key.to_vec(),
            sig.chain_code.to_vec(),
            keys::app_private(&enc, app).unwrap().to_vec(),
            keys::app_private(&sig, app).unwrap().to_vec(),
        ];
        (handed, secrets, enc)
    }

    /// THE EXPORT RULE (packages/user/KeyRoots/APP-KEYS-DESIGN.md, section 3): no operation of the terminal's
    /// vault process answers a root's private key or an app's (a child's) private key. Today
    /// the process holds the two roots; when it is handed the master, the first-contact secret and every
    /// child private key join `root_secrets` and this test must still pass.
    #[test]
    fn no_operation_of_the_vault_process_answers_a_root_or_a_childs_private_key() {
        use super::{Ask, Module, Server};
        use crate::config::Home;
        use psibase_app_keys as keys;
        use psibase_vault::roots::{Item, Use};
        let dir = std::env::temp_dir().join(format!("clpsi-vault-export-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("keys")).unwrap();
        let (handed, secrets, enc) = root_secrets();
        let app = psibase::AccountNumber::from_exact("notes-x").unwrap().value;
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
        let decap = psio::to_pssz(&Use {
            app,
            expected: vec![],
            items: vec![Item {
                value: eph.to_vec(),
                context: b"note/1".to_vec(),
            }],
        });
        let sign = psio::to_pssz(&Use {
            app,
            expected: vec![],
            items: vec![Item {
                value: vec![7; 32],
                context: b"signed-text/1".to_vec(),
            }],
        });

        let mut server = Server {
            home: Home(dir.clone()),
            module: Module::Native(Box::default()),
        };
        // EVERY operation the process has (`handle`), with the roots held; `export` gives the account's
        // signing key, which is its purpose, and nothing of the roots.
        let asks = vec![
            Ask {
                passphrase: "correct horse".into(),
                ..named("generate")
            },
            Ask {
                text: handed.clone(),
                ..named("hold_roots")
            },
            named("has_roots"),
            named("names"),
            Ask {
                bytes: decap,
                ..named("app_decap")
            },
            Ask {
                bytes: sign,
                ..named("app_sign")
            },
            Ask {
                passphrase: "correct horse".into(),
                ..named("opens")
            },
            Ask {
                passphrase: "correct horse".into(),
                text: "another".into(),
                ..named("rewrap")
            },
            Ask {
                passphrase: "another".into(),
                ..named("unlock")
            },
            Ask {
                passphrase: "another".into(),
                ..named("export")
            },
            named("public"),
            named("unlocked"),
            named("spki"),
            Ask {
                bytes: vec![9; 32],
                ..named("sign")
            },
        ];
        let has = |bytes: &[u8], what: &[u8]| bytes.windows(what.len()).any(|w| w == what);
        for ask in asks {
            let op = ask.op.clone();
            let answer = server
                .handle(ask)
                .unwrap_or_else(|error| panic!("{op}: {error:#}"));
            let mut said = answer.bytes.clone();
            said.extend_from_slice(answer.text.as_bytes());
            said.extend(answer.names.iter().flat_map(|name| name.bytes()));
            // (A chain code is half of a PUBLIC root, which `hold_roots` answers: the private keys are what is never said.)
            for secret in [&secrets[0], &secrets[2], &secrets[4], &secrets[5]] {
                let hex = secret
                    .iter()
                    .map(|b| format!("{b:02x}"))
                    .collect::<String>();
                assert!(
                    !has(&said, secret)
                        && !has(&said, hex.as_bytes())
                        && !has(&said, hex.to_uppercase().as_bytes()),
                    "{op} answers a private key of the roots"
                );
            }
        }
        // And there is no operation named for giving one out.
        for none in [
            "export_roots",
            "roots",
            "master",
            "export_master",
            "extension",
            "app_private",
            "child_private",
            "first_contact",
            "first_contact_private",
            "app_secret",
        ] {
            assert!(
                server
                    .handle(Ask {
                        passphrase: "another".into(),
                        bytes: vec![1; 32],
                        text: handed.clone(),
                        ..named(none)
                    })
                    .is_err(),
                "{none}"
            );
        }
        server.handle(named("put_aside")).unwrap();

        // (The test's own directory, file by file: nothing is removed by a tree.)
        let mut left = std::collections::BTreeMap::new();
        files_under(&dir, &dir, &mut left);
        for name in left.keys() {
            let _ = std::fs::remove_file(dir.join(name));
        }
        for made in [dir.join("keys"), dir] {
            let _ = std::fs::remove_dir(made);
        }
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

    #[test]
    fn the_accounts_key_roots_are_in_the_vault_processs_memory_and_in_no_file_of_the_home() {
        use super::{Ask, Module, Server};
        use crate::config::Home;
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
        });

        // The sign-in through the browser, as `signin.rs` does it: the key under its passphrase, then the roots.
        let mut server = Server {
            home: Home(dir.clone()),
            module: Module::Native(Box::default()),
        };
        server
            .handle(Ask {
                passphrase: "correct horse".into(),
                ..named("generate")
            })
            .unwrap();
        assert!(!server.handle(named("has_roots")).unwrap().flag);
        let public = server
            .handle(Ask {
                text: handed.clone(),
                ..named("hold_roots")
            })
            .unwrap()
            .bytes;
        assert_eq!(public.len(), 130);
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
        // AN APP THAT IS NO ACCOUNT is refused, for both uses, before anything is derived: 0, and numbers
        // that are no name's (a name reads back as another number, or as none).
        for app in [0u64, u64::MAX, u64::MAX - 0xff, 1 << 63] {
            assert!(!super::is_account(app), "{app}");
            let bytes = psio::to_pssz(&Use {
                app,
                expected: vec![],
                items: vec![Item {
                    value: eph.to_vec(),
                    context: b"note/1".to_vec(),
                }],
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
                ..named("export")
            })
            .unwrap();

        // THE HOME: one file, the account's signing key; and no file holds a root, a chain code or an
        // app's private key, as bytes or as hex of either case, nor the text that was handed over.
        let mut found = std::collections::BTreeMap::new();
        files_under(&dir, &dir, &mut found);
        assert_eq!(
            found.keys().map(String::as_str).collect::<Vec<_>>(),
            ["keys/alice.key"]
        );
        let has = |bytes: &[u8], what: &[u8]| bytes.windows(what.len()).any(|w| w == what);
        for (name, bytes) in &found {
            assert!(
                !has(bytes, handed.as_bytes()) && !has(bytes, b"roots"),
                "{name} names key roots"
            );
            for secret in &secrets {
                let hex = secret
                    .iter()
                    .map(|b| format!("{b:02x}"))
                    .collect::<String>();
                assert!(
                    !has(bytes, secret)
                        && !has(bytes, hex.as_bytes())
                        && !has(bytes, hex.to_uppercase().as_bytes()),
                    "{name} holds key material of the roots"
                );
            }
        }

        // ANOTHER START of the vault process on the same home: it has the key's file and no roots. The
        // passphrase unlocks the key and brings no roots back; a use of them is refused as not held.
        let mut again = Server {
            home: Home(dir.clone()),
            module: Module::Native(Box::default()),
        };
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
        // There is no operation that reads or writes a file of roots.
        for gone in ["import_roots", "roots-open", "roots-seal", "roots-rewrap"] {
            assert!(
                again
                    .handle(Ask {
                        passphrase: "another".into(),
                        text: handed.clone(),
                        ..named(gone)
                    })
                    .is_err(),
                "{gone}"
            );
        }
        // Put aside (signing out): the roots held are forgotten with the key.
        server.handle(named("put_aside")).unwrap();
        assert!(!server.handle(named("has_roots")).unwrap().flag);
        assert!(server
            .handle(Ask {
                bytes: asked,
                ..named("app_decap")
            })
            .is_err());

        // (The test's own directory, file by file: nothing is removed by a tree.)
        let mut left = std::collections::BTreeMap::new();
        files_under(&dir, &dir, &mut left);
        for name in left.keys() {
            let _ = std::fs::remove_file(dir.join(name));
        }
        for made in [dir.join("keys"), dir] {
            let _ = std::fs::remove_dir(made);
        }
    }
}
