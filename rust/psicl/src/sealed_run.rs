//! Sealed runs in the vault process: what the browser's vault does as
//! `ks/sealed-run` (packages/user/Vault/ui/src/sealed/ `module.ts`,
//! `runner-core.ts`, `op.ts`), here.
//!
//! ```text
//!   a plugin ── sealed_run ──> the broker ── HostCall ──> psicl ── Asked ──> the vault process
//!   (names a module of its     stamps the app, holds     fetches the         checks the bytes are the hash's,
//!    app, no app, no account)  the contract's bounds     module's bytes      opens, RUNS, seals (here)
//! ```
//!
//! THE MODULE IS NOT TRUSTED, and neither is whoever asks. It runs under
//! wasmtime in an instance of its own for each call, with one import of
//! this host's (randomness) and the `run` of the libraries its own bytes
//! name by hash. It is handed opened records and answers records to seal:
//! the key ([`psibase_vault::sealed_run`]) is made, used and wiped in
//! `vault.wasm`, and is the account's in the asking app FOR THE HASH OF
//! THE MODULE'S BYTES, made here from the bytes that run. So what one
//! module sealed opens for no other module, app or account.
//!
//! The rules that need no runtime (what a record is, which bytes are a
//! module's, the bounds) are `psibase_vault::sealed_run`'s.

use anyhow::{anyhow, bail, Result};
use psibase_client_plugin::host::{is_seal_name, is_sealed_hash, is_sealed_method};
use psibase_vault::sealed_run::{
    binary_fault, opened_size, pack, unpack, Opened, Records, INTERFACE_VERSION, MAX_INPUT,
    MAX_LIBRARIES, MAX_MODULE, MAX_OUTPUT, MAX_RECORDS, NOT_WASM,
};
use psibase_vault::{method, Reply, Request};
use psio::{PsszPack, PsszUnpack};
use sha2::{Digest, Sha256};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};
use std::time::Duration;
use wasmtime::{
    AsContextMut, Caller, Engine, ExternType, Instance, Linker, Memory, Module, Store, TypedFunc,
};

// MIRRORED: packages/user/Vault/ui/src/sealed/runner-core.ts `MAX_KEPT`, runner-client.ts `ANSWER_MS`.
pub const MAX_KEPT: usize = 16;
pub const ANSWER: Duration = Duration::from_secs(10);
/// Safety: the tables of one run have at most this many entries together,
/// what a browser's engine takes for one table. A memory is held to the
/// pages its module states; nothing a module states holds its tables.
const MAX_TABLE_ELEMENTS: usize = 10_000_000;

/// MIRRORED: the reasons of the browser's vault (`detail.reason`;
/// packages/user/Vault/README.md, "The call"), and `malformed` for what
/// it refuses with no reason.
pub mod reason {
    pub const MODULE_NEEDED: &str = "module-needed";
    pub const LIBRARY_NEEDED: &str = "library-needed";
    pub const NOT_THIS_MODULE: &str = "not-this-module";
    pub const MODULE_REFUSED: &str = "module-refused";
    pub const MODULE_FAILED: &str = "module-failed";
    pub const MODULE_DECLINED: &str = "module-declined";
    pub const NOT_SEALED_HERE: &str = "not-sealed-here";
    pub const MALFORMED: &str = "malformed";
}

/// Safety: `app` is the broker's stamp of whose plugin asked, never a
/// plugin's word. `module` empty: the module kept under `hash` runs.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack)]
pub struct Asked {
    pub app: String,
    pub hash: Vec<u8>,
    pub module: Vec<u8>,
    pub libraries: Vec<Vec<u8>>,
    pub method: String,
    pub records: Vec<Vec<u8>>,
    pub args: Vec<u8>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack)]
pub struct Said {
    pub reason: String,
    pub message: String,
    pub code: u32,
    pub index: u32,
    pub package: String,
    pub module: String,
    pub hash: String,
    pub result: Vec<u8>,
    pub sealed: Vec<Vec<u8>>,
}

/// MIRRORED: module.ts `LibraryNamed`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Library {
    pub name: String,
    pub package: String,
    pub module: String,
    pub hash: String,
}

/// MIRRORED: module.ts `ModuleError`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fault {
    pub reason: &'static str,
    pub message: String,
    pub code: u32,
    pub library: Option<Library>,
}

impl Fault {
    fn of(reason: &'static str, message: impl Into<String>) -> Fault {
        Fault {
            reason,
            message: message.into(),
            code: 0,
            library: None,
        }
    }
}

impl std::fmt::Display for Fault {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.reason, self.message)
    }
}

impl std::error::Error for Fault {}

impl From<Fault> for Said {
    fn from(fault: Fault) -> Said {
        let library = fault.library.unwrap_or(Library {
            name: String::new(),
            package: String::new(),
            module: String::new(),
            hash: String::new(),
        });
        Said {
            reason: fault.reason.to_string(),
            message: fault.message,
            code: fault.code,
            package: library.package,
            module: library.module,
            hash: library.hash,
            ..Said::default()
        }
    }
}

fn failed(why: &str) -> Fault {
    Fault::of(reason::MODULE_FAILED, why)
}

fn sha256(bytes: &[u8]) -> [u8; 32] {
    Sha256::digest(bytes).into()
}

pub(crate) fn hash_of(hex: &str) -> Option<[u8; 32]> {
    let mut hash = [0u8; 32];
    for (i, byte) in hash.iter_mut().enumerate() {
        *byte = u8::from_str_radix(hex.get(2 * i..2 * i + 2)?, 16).ok()?;
    }
    Some(hash)
}

/// Safety: a library is named by a package that is an app's name, a
/// module's name, and the whole hash of the library's bytes (module.ts
/// `libraryNamed`).
pub fn library_named(name: &str) -> Option<Library> {
    let (package, rest) = name.strip_prefix("lib:")?.split_once('/')?;
    let (module, hash) = rest.split_once('@')?;
    (psibase_broker::valid_app(package) && is_seal_name(module) && is_sealed_hash(hash)).then(
        || Library {
            name: name.to_string(),
            package: package.to_string(),
            module: module.to_string(),
            hash: hash.to_string(),
        },
    )
}

/// MIRRORED: module.ts `librariesOf`.
fn libraries_of(module: &Module) -> Vec<Library> {
    let mut named: Vec<Library> = Vec::new();
    for asked in module.imports() {
        if let Some(library) = library_named(asked.module()) {
            if !named.iter().any(|one| one.name == library.name) {
                named.push(library);
            }
        }
    }
    named
}

/// MIRRORED: module.ts `interfaceFault`.
fn interface_fault(module: &Module) -> Option<String> {
    for asked in module.imports() {
        let taken = matches!(asked.ty(), ExternType::Func(_))
            && match asked.module() {
                "sealed" => asked.name() == "random",
                library => asked.name() == "run" && library_named(library).is_some(),
            };
        if !taken {
            return Some(format!("a sealed module imports nothing but sealed.random and the `run` of a library (lib:<package>/<module>@<hash>), and this one imports {}.{}", asked.module(), asked.name()));
        }
    }
    if libraries_of(module).len() > MAX_LIBRARIES {
        return Some(format!(
            "a sealed module calls at most {MAX_LIBRARIES} libraries"
        ));
    }
    if !matches!(module.get_export("memory"), Some(ExternType::Memory(_))) {
        return Some("a sealed module exports its memory as `memory`".to_string());
    }
    ["alloc", "version", "run"]
        .into_iter()
        .find(|name| !matches!(module.get_export(name), Some(ExternType::Func(_))))
        .map(|name| format!("a sealed module exports the function `{name}`"))
}

struct State {
    tables_left: usize,
    made: Vec<(String, Made)>,
}

impl wasmtime::ResourceLimiter for State {
    /// Safety: the engine holds a memory to the pages its module states, whatever is said here.
    fn memory_growing(&mut self, _: usize, _: usize, _: Option<usize>) -> Result<bool> {
        Ok(true)
    }

    fn table_growing(&mut self, current: usize, desired: usize, _: Option<usize>) -> Result<bool> {
        let more = desired.saturating_sub(current);
        let allowed = more <= self.tables_left;
        if allowed {
            self.tables_left -= more;
        }
        Ok(allowed)
    }
}

#[derive(Clone)]
struct Room {
    memory: Memory,
    alloc: TypedFunc<u32, u32>,
}

#[derive(Clone)]
struct Made {
    room: Room,
    run: TypedFunc<(u32, u32, u32, u32), u64>,
}

impl Made {
    fn of(mut store: impl AsContextMut<Data = State>, instance: &Instance) -> Result<Made> {
        let made = Made {
            room: Room {
                memory: instance
                    .get_memory(&mut store, "memory")
                    .ok_or_else(|| anyhow!("no memory"))?,
                alloc: instance.get_typed_func(&mut store, "alloc")?,
            },
            run: instance.get_typed_func(&mut store, "run")?,
        };
        let version: TypedFunc<(), u32> = instance.get_typed_func(&mut store, "version")?;
        if version.call(&mut store, ())? != INTERFACE_VERSION {
            return Err(Fault::of(
                reason::MODULE_REFUSED,
                format!("a sealed module's version is {INTERFACE_VERSION}"),
            )
            .into());
        }
        Ok(made)
    }
}

fn span(at: u32, length: u32) -> std::ops::Range<usize> {
    at as usize..at as usize + length as usize
}

fn handed(
    mut store: impl AsContextMut<Data = State>,
    to: &Room,
    bytes: &[u8],
    no_room: &str,
) -> Result<u32> {
    let at = to.alloc.call(&mut store, bytes.len() as u32)?;
    match to
        .memory
        .data_mut(&mut store)
        .get_mut(span(at, bytes.len() as u32))
    {
        Some(room) if at != 0 => room.copy_from_slice(bytes),
        _ => return Err(failed(no_room).into()),
    }
    Ok(at)
}

fn answered(said: u64) -> (u32, u32) {
    ((said >> 32) as u32, said as u32)
}

/// Safety: `sealed.random` writes into the asking instance's own memory, and nowhere else.
fn random(mut caller: Caller<'_, State>, at: u32, length: u32) -> Result<()> {
    let memory = caller
        .get_export("memory")
        .and_then(wasmtime::Extern::into_memory)
        .ok_or_else(|| anyhow!("no memory"))?;
    let into = memory
        .data_mut(&mut caller)
        .get_mut(span(at, length))
        .ok_or_else(|| anyhow!("randomness was asked for outside the memory"))?;
    ring::rand::SecureRandom::fill(&ring::rand::SystemRandom::new(), into)
        .map_err(|_| anyhow!("no randomness from the system"))
}

/// Safety: a library is handed the method and the bytes the module names
/// within its own memory, runs in an instance of its own (one for the
/// run, made at the first call), and its answer is put into the module's
/// memory (module.ts `runOnce`, `call`).
fn called(
    caller: &mut Caller<'_, State>,
    base: &Linker<State>,
    name: &str,
    library: &Module,
    (method_at, method_length): (u32, u32),
    (input_at, input_length): (u32, u32),
) -> Result<u64> {
    let own = |caller: &mut Caller<'_, State>, export: &str| {
        caller
            .get_export(export)
            .ok_or_else(|| anyhow!("no {export}"))
    };
    let wasm = Room {
        memory: own(caller, "memory")?
            .into_memory()
            .ok_or_else(|| anyhow!("no memory"))?,
        alloc: own(caller, "alloc")?
            .into_func()
            .ok_or_else(|| anyhow!("no alloc"))?
            .typed(&*caller)?,
    };
    let memory = wasm.memory.data(&*caller);
    let (Some(method), Some(input)) = (
        memory.get(span(method_at, method_length)),
        memory.get(span(input_at, input_length)),
    ) else {
        return Err(failed("the module handed a library what is not within its memory").into());
    };
    if !std::str::from_utf8(method).is_ok_and(is_sealed_method) {
        return Err(failed("the module asked a library for what is no method").into());
    }
    if input.len() > MAX_INPUT {
        return Err(failed("the module handed a library more than a call takes").into());
    }
    let (method, input) = (method.to_vec(), input.to_vec());
    let made = caller.data().made.iter().find(|(made, _)| made == name);
    let lib = match made.map(|(_, lib)| lib.clone()) {
        Some(lib) => lib,
        None => {
            let instance = base.instantiate(&mut *caller, library)?;
            let lib = Made::of(&mut *caller, &instance)?;
            caller.data_mut().made.push((name.to_string(), lib.clone()));
            lib
        }
    };
    let no_room = "the library had no room for what it was handed";
    let method_there = handed(&mut *caller, &lib.room, &method, no_room)?;
    let input_there = handed(&mut *caller, &lib.room, &input, no_room)?;
    let said = lib.run.call(
        &mut *caller,
        (method_there, method_length, input_there, input_length),
    )?;
    let (at, length) = answered(said);
    if at == 0 && length == 0 {
        return Err(failed("the library refused without a code of its own").into());
    }
    if at == 0 {
        return Ok(said);
    }
    let answer = (length as usize <= MAX_OUTPUT)
        .then(|| lib.room.memory.data(&*caller).get(span(at, length)))
        .flatten()
        .ok_or_else(|| failed("the library's answer is not within its memory, or is too large"))?
        .to_vec();
    if length == 0 {
        return Ok(1 << 32);
    }
    let here = handed(
        &mut *caller,
        &wasm,
        &answer,
        "the module had no room for the library's answer",
    )?;
    Ok((u64::from(here) << 32) | u64::from(length))
}

fn ran(
    engine: &Engine,
    module: &Module,
    method: &str,
    input: &[u8],
    libraries: &[(String, Module)],
) -> Result<Vec<u8>> {
    let mut base = Linker::new(engine);
    base.func_wrap("sealed", "random", random)?;
    let mut linker = base.clone();
    for (name, library) in libraries {
        let (base, called_as, library) = (base.clone(), name.clone(), library.clone());
        linker.func_wrap(
            name,
            "run",
            move |mut caller: Caller<'_, State>,
                  method_at: u32,
                  method_length: u32,
                  input_at: u32,
                  input_length: u32| {
                called(
                    &mut caller,
                    &base,
                    &called_as,
                    &library,
                    (method_at, method_length),
                    (input_at, input_length),
                )
            },
        )?;
    }
    let mut store = Store::new(
        engine,
        State {
            tables_left: MAX_TABLE_ELEMENTS,
            made: Vec::new(),
        },
    );
    store.limiter(|state| state);
    store.set_epoch_deadline(1);
    let instance = linker.instantiate(&mut store, module)?;
    let wasm = Made::of(&mut store, &instance)?;
    let no_room = "the module had no room for what it was handed";
    let method_at = handed(&mut store, &wasm.room, method.as_bytes(), no_room)?;
    let input_at = handed(&mut store, &wasm.room, input, no_room)?;
    let said = wasm.run.call(
        &mut store,
        (method_at, method.len() as u32, input_at, input.len() as u32),
    )?;
    let (at, length) = answered(said);
    if at == 0 && length == 0 {
        return Err(failed("the module refused without a code of its own").into());
    }
    if at == 0 {
        return Err(Fault {
            code: length,
            ..Fault::of(
                reason::MODULE_DECLINED,
                format!("the module refused, with its code {length}"),
            )
        }
        .into());
    }
    Ok((length as usize <= MAX_OUTPUT)
        .then(|| wasm.room.memory.data(&store).get(span(at, length)))
        .flatten()
        .ok_or_else(|| failed("the module's answer is not within its memory, or is too large"))?
        .to_vec())
}

/// Safety: when the time of a run is over the engine's clock is moved,
/// and the module's code stops where it is. Let go when the run ends, the
/// bound moves nothing, and is waited for: no run's bound reaches the
/// next run.
struct Bound {
    over: Arc<AtomicBool>,
    ended: Option<mpsc::Sender<()>>,
    timer: Option<std::thread::JoinHandle<()>>,
}

impl Bound {
    fn of(engine: &Engine, within: Duration) -> Bound {
        let over = Arc::new(AtomicBool::new(false));
        let (ended, wait) = mpsc::channel::<()>();
        let (engine, said) = (engine.clone(), over.clone());
        let timer = std::thread::spawn(move || {
            if wait.recv_timeout(within) == Err(mpsc::RecvTimeoutError::Timeout) {
                said.store(true, Ordering::SeqCst);
                engine.increment_epoch();
            }
        });
        Bound {
            over,
            ended: Some(ended),
            timer: Some(timer),
        }
    }
}

impl Drop for Bound {
    fn drop(&mut self) {
        drop(self.ended.take());
        if let Some(timer) = self.timer.take() {
            let _ = timer.join();
        }
    }
}

/// Safety: each call runs in an instance of its own, and so does each
/// library it calls, once for the call; it is stopped when [`ANSWER`] is
/// over. Every instance ends with the call, and its memory with it
/// (module.ts `runOnce`).
fn run_once(
    engine: &Engine,
    module: &Module,
    method: &str,
    input: &[u8],
    libraries: &[(String, Module)],
) -> Result<Vec<u8>, Fault> {
    let bound = Bound::of(engine, ANSWER);
    let said = ran(engine, module, method, input, libraries);
    let over = bound.over.load(Ordering::SeqCst);
    said.map_err(|error| match error.downcast::<Fault>() {
        Ok(fault) => fault,
        Err(_) if over => failed(&format!(
            "the module did not answer within {} seconds, and was stopped",
            ANSWER.as_secs()
        )),
        Err(_) => failed("the module stopped before it answered"),
    })
}

#[derive(Clone)]
struct Kept {
    module: Module,
    libraries: Vec<Library>,
}

/// Safety: a compiled module is kept under the hash made HERE of its
/// bytes, and nothing a module does can reach that table. A library is
/// the module kept under the hash the calling module's import names, and
/// calls no library itself (runner-core.ts `serveRunner`).
pub struct Runner {
    engine: Engine,
    kept: Vec<([u8; 32], Kept)>,
}

impl Runner {
    pub fn new() -> Result<Runner> {
        let mut config = crate::wasm::config();
        config.epoch_interruption(true);
        Ok(Runner {
            engine: Engine::new(&config)?,
            kept: Vec::new(),
        })
    }

    fn keep(&mut self, bytes: &[u8]) -> Result<(), Fault> {
        let refused = |why: String| Fault::of(reason::MODULE_REFUSED, why);
        if let Some(fault) = binary_fault(bytes) {
            return Err(refused(fault));
        }
        let module = Module::new(&self.engine, bytes).map_err(|_| refused(NOT_WASM.to_string()))?;
        if let Some(fault) = interface_fault(&module) {
            return Err(refused(fault));
        }
        let hash = sha256(bytes);
        self.kept.retain(|(kept, _)| *kept != hash);
        self.kept.push((
            hash,
            Kept {
                libraries: libraries_of(&module),
                module,
            },
        ));
        if self.kept.len() > MAX_KEPT {
            self.kept.remove(0);
        }
        Ok(())
    }

    fn held(&mut self, hash: &[u8; 32]) -> Option<Kept> {
        let at = self.kept.iter().position(|(kept, _)| kept == hash)?;
        let found = self.kept.remove(at);
        self.kept.push(found.clone());
        Some(found.1)
    }

    fn linked(&mut self, hash: &[u8; 32]) -> Result<(Module, Vec<(String, Module)>), Fault> {
        let Some(kept) = self.held(hash) else {
            return Err(Fault::of(
                reason::MODULE_NEEDED,
                "the runner does not hold this module: send its bytes",
            ));
        };
        let mut called = Vec::new();
        for library in kept.libraries {
            let (package, module) = (library.package.clone(), library.module.clone());
            let Some(found) = hash_of(&library.hash).and_then(|hash| self.held(&hash)) else {
                return Err(Fault {
                    library: Some(library),
                    ..Fault::of(
                        reason::LIBRARY_NEEDED,
                        format!(
                            "the runner does not hold the library {package}/{module}: send its bytes"
                        ),
                    )
                });
            };
            if !found.libraries.is_empty() {
                return Err(Fault::of(
                    reason::MODULE_REFUSED,
                    format!("a library calls no library, and {package}/{module} does"),
                ));
            }
            called.push((library.name, found.module));
        }
        Ok((kept.module, called))
    }

    fn prepare(
        &mut self,
        hash: &[u8; 32],
        module: &[u8],
        libraries: &[Vec<u8>],
    ) -> Result<(), Fault> {
        for library in libraries {
            self.keep(library)?;
        }
        if !module.is_empty() {
            self.keep(module)?;
        }
        self.linked(hash).map(|_| ())
    }

    fn run(&mut self, hash: &[u8; 32], method: &str, input: &[u8]) -> Result<Vec<u8>, Fault> {
        let (module, called) = self.linked(hash)?;
        run_once(&self.engine, &module, method, input, &called)
    }
}

/// Safety: bytes that were opened are overwritten when they are let go.
/// (That they do not outlive the call in this process's memory is nothing
/// a test here can show: a debugger or a core file would.)
struct Open(Vec<u8>);

impl Drop for Open {
    fn drop(&mut self) {
        self.0.fill(0);
    }
}

/// MIRRORED: op.ts `sealedRunAsked`.
fn asked_fault(asked: &Asked) -> Option<String> {
    if asked.hash.len() != 32 {
        return Some("the module's hash is 32 bytes".to_string());
    }
    if asked.module.len() > MAX_MODULE {
        return Some(format!("a module is 1 to {MAX_MODULE} bytes"));
    }
    if asked.libraries.len() > MAX_LIBRARIES
        || asked
            .libraries
            .iter()
            .any(|library| library.is_empty() || library.len() > MAX_MODULE)
    {
        return Some(format!(
            "the libraries are at most {MAX_LIBRARIES} modules of 1 to {MAX_MODULE} bytes"
        ));
    }
    if !is_sealed_method(&asked.method) {
        return Some(
            "a method is 1 to 64 of a-z, 0-9 and '_', and starts with a letter".to_string(),
        );
    }
    if asked.records.len() > MAX_RECORDS {
        return Some(format!("at most {MAX_RECORDS} records a call"));
    }
    if opened_size(asked.records.iter().map(Vec::len), asked.args.len()) > MAX_INPUT {
        return Some(format!(
            "the opened records and the arguments are at most {MAX_INPUT} bytes a call"
        ));
    }
    None
}

/// Safety: the bytes run are the bytes named, by a hash made here: a hash
/// somebody states is taken for no bytes but these. Every record is
/// opened and sealed in `vault.wasm` (`vault`) under the key of that hash
/// in the asking app; the module sees opened bytes and never the key, and
/// what goes back is sealed records and the module's result (keystore.ts
/// `ks/sealed-run`, op.ts `sealedRun`).
pub fn answer(
    runner: &mut Runner,
    mut vault: impl FnMut(Request) -> Result<Reply>,
    account: &str,
    packed: &[u8],
) -> Result<Said> {
    let refused = |reason: &'static str, why: &str| Ok(Said::from(Fault::of(reason, why)));
    let Ok(asked) = psio::from_pssz::<Asked>(packed) else {
        return refused(reason::MALFORMED, "not a sealed run");
    };
    if let Some(fault) = asked_fault(&asked) {
        return refused(reason::MALFORMED, &fault);
    }
    let hash: [u8; 32] = asked.hash[..].try_into().expect("32 bytes: checked");
    if !asked.module.is_empty() && sha256(&asked.module) != hash {
        return refused(
            reason::NOT_THIS_MODULE,
            "the bytes are not the module that was named",
        );
    }
    let request = |method: &str, bytes: Vec<u8>, entropy: Vec<u8>| Request {
        method: method.to_string(),
        name: account.to_string(),
        bytes,
        entropy,
        ..Request::default()
    };
    // Safety: before a module is taken or compiled. A vault that does not hold the account's secret runs nothing.
    if !vault(request(method::ROOTS_HELD, vec![], vec![]))?.flag {
        bail!("{}", psibase_vault::roots::fault::NOT_HELD);
    }
    if let Err(fault) = runner.prepare(&hash, &asked.module, &asked.libraries) {
        return Ok(fault.into());
    }
    let records = |records: Vec<Vec<u8>>| {
        psio::to_pssz(&Records {
            app: asked.app.clone(),
            module: hash.to_vec(),
            records,
        })
    };
    let opened = vault(request(
        method::SEALED_OPEN,
        records(asked.records.clone()),
        vec![],
    ))?;
    let opened: Opened = psio::from_pssz(&opened.bytes)
        .map_err(|e| anyhow!("vault.wasm answered what is not opened records: {e}"))?;
    if let Some(index) = opened.not_sealed_here {
        return Ok(Said {
            index,
            ..Fault::of(reason::NOT_SEALED_HERE, "a record was not sealed by this module for this app and account on this network, or was changed").into()
        });
    }
    let input = Open(pack(&opened.records, &asked.args));
    opened
        .records
        .into_iter()
        .for_each(|plain| drop(Open(plain)));
    let output = match runner.run(&hash, &asked.method, &input.0) {
        Ok(output) => Open(output),
        Err(fault) => return Ok(fault.into()),
    };
    let Some((to_seal, result)) = unpack(&output.0) else {
        return refused(
            reason::MODULE_FAILED,
            "the module's answer is not records to seal and a result",
        );
    };
    let mut entropy = vec![0u8; 12 * to_seal.len()];
    ring::rand::SecureRandom::fill(&ring::rand::SystemRandom::new(), &mut entropy)
        .map_err(|_| anyhow!("no randomness from the system"))?;
    let sealed = vault(request(method::SEALED_SEAL, records(to_seal), entropy))?;
    Ok(Said {
        result,
        sealed: psio::from_pssz(&sealed.bytes)
            .map_err(|e| anyhow!("vault.wasm answered what is not sealed records: {e}"))?,
        ..Said::default()
    })
}

#[cfg(test)]
#[path = "../../psibase_vault/tests/sealed_kit/mod.rs"]
pub(crate) mod kit;

#[cfg(test)]
pub(crate) mod tests {
    use super::kit::{answer_at, calls, library_name, run, sealed_module, Import, Shape};
    use super::*;
    use psibase_vault::Vault;

    pub(crate) fn hex(bytes: &[u8]) -> String {
        bytes.iter().map(|b| format!("{b:02x}")).collect()
    }

    /// The bytes of the module a shape makes, and their hash.
    pub(crate) fn named(shape: &Shape) -> (Vec<u8>, [u8; 32]) {
        let module = sealed_module(shape);
        let hash = sha256(&module);
        (module, hash)
    }

    /// A module that differs from the plain one in its hash alone.
    pub(crate) fn marked(mark: u8) -> Shape {
        Shape {
            only_changes_the_hash: Some(mark),
            ..Shape::default()
        }
    }

    fn running(run: Vec<u8>) -> Shape {
        Shape {
            run: Some(run),
            ..Shape::default()
        }
    }

    /// Why not, in a refusal's own words (`reason: message`); nothing: it was done.
    fn said<T>(done: Result<T, Fault>) -> String {
        done.err()
            .map(|fault| fault.to_string())
            .unwrap_or_default()
    }

    fn refused_as(module: &[u8]) -> String {
        said(Runner::new().unwrap().keep(module))
    }

    /// One run of the module `shape` makes, in a runner of its own.
    fn run_of(shape: &Shape, method: &str, input: &[u8]) -> Result<Vec<u8>, Fault> {
        let mut runner = Runner::new().unwrap();
        let (module, hash) = named(shape);
        runner.prepare(&hash, &module, &[])?;
        runner.run(&hash, method, input)
    }

    const HASH: &str = "5e5e5e5e5e5e5e5e5e5e5e5e5e5e5e5e5e5e5e5e5e5e5e5e5e5e5e5e5e5e5e5e";

    fn library() -> String {
        library_name(HASH, "tools", "prove")
    }

    /// A memory of 128 pages, at most 256.
    const LARGE: [u8; 5] = [0x01, 0x80, 0x01, 0x80, 0x02];

    fn input() -> Vec<u8> {
        pack(&[b"one".to_vec(), b"two".to_vec()], b"args")
    }

    /// module.test.ts, "what is taken for a sealed module".
    /// FAULTS CAUGHT (each planted alone, seen to fail here, taken out): the
    /// bytes not read before they are compiled; a compiled module's
    /// imports and exports not looked at; bytes that do not compile said
    /// as a module that failed; any function of `sealed` taken for its
    /// randomness; a function exported as the memory, or a global as a
    /// function of the interface, let by.
    #[test]
    fn a_module_of_the_interface_is_taken_and_any_other_is_refused_before_anything_of_it_runs() {
        assert_eq!(refused_as(&sealed_module(&Shape::default())), "");
        let with_random = Shape {
            imports: vec![Import::Random],
            ..Shape::default()
        };
        assert_eq!(refused_as(&sealed_module(&with_random)), "");
        let pages = |limits: &[u8]| Shape {
            memory: Some(limits.to_vec()),
            ..Shape::default()
        };
        assert_eq!(
            refused_as(&sealed_module(&pages(&[0x01, 1, 0x80, 0x02]))),
            ""
        );

        let without = |export: &'static str| Shape {
            without: export,
            ..Shape::default()
        };
        let as_another_kind = |export: &'static str, kind: u8| Shape {
            without: export,
            also_exports: vec![(export, kind, 0)],
            ..Shape::default()
        };
        let whole = sealed_module(&Shape::default());
        let refused: Vec<(&str, Vec<u8>, &str)> = vec![
            (
                "bytes that are no module",
                b"not a module at all".to_vec(),
                "not a WebAssembly module",
            ),
            ("a module cut short", whole[..40].to_vec(), "not a WebAssembly module"),
            (
                "a module whose code is not valid",
                sealed_module(&running(vec![0x6a])),
                "not a WebAssembly module",
            ),
            (
                "a start function",
                sealed_module(&Shape {
                    start: true,
                    ..Shape::default()
                }),
                "a sealed module has no start function",
            ),
            (
                "an import that is not randomness",
                sealed_module(&Shape {
                    imports: vec![Import::Random, Import::Clock],
                    ..Shape::default()
                }),
                "a sealed module imports nothing but sealed.random and the `run` of a library (lib:<package>/<module>@<hash>), and this one imports env.now",
            ),
            (
                "another function of `sealed`",
                sealed_module(&Shape {
                    imports: vec![Import::Field("sealed".into(), "run")],
                    ..Shape::default()
                }),
                "and this one imports sealed.run",
            ),
            (
                "a memory that is imported",
                sealed_module(&Shape {
                    imports: vec![Import::Memory],
                    no_memory: true,
                    ..Shape::default()
                }),
                "a sealed module has one memory of its own",
            ),
            (
                "an imported memory beside its own",
                sealed_module(&Shape {
                    imports: vec![Import::Memory],
                    ..Shape::default()
                }),
                "and this one imports env.memory",
            ),
            (
                "a memory with no stated most",
                sealed_module(&pages(&[0x00, 1])),
                "states its most pages",
            ),
            (
                "a shared memory",
                sealed_module(&pages(&[0x03, 1, 16])),
                "states its most pages",
            ),
            (
                "a memory of more pages than are allowed",
                sealed_module(&pages(&[0x01, 1, 0x81, 0x02])),
                "a sealed module's memory is at most 256 pages",
            ),
            (
                "no memory exported",
                sealed_module(&without("memory")),
                "a sealed module exports its memory as `memory`",
            ),
            (
                "a function exported as its memory",
                sealed_module(&as_another_kind("memory", 0x00)),
                "a sealed module exports its memory as `memory`",
            ),
            (
                "no allocator",
                sealed_module(&without("alloc")),
                "a sealed module exports the function `alloc`",
            ),
            (
                "no version",
                sealed_module(&without("version")),
                "a sealed module exports the function `version`",
            ),
            (
                "no entry",
                sealed_module(&without("run")),
                "a sealed module exports the function `run`",
            ),
            (
                "a global exported as its entry",
                sealed_module(&as_another_kind("run", 0x03)),
                "a sealed module exports the function `run`",
            ),
        ];
        for (what, module, why) in refused {
            let words = refused_as(&module);
            assert!(
                words.starts_with("module-refused: ") && words.contains(why),
                "{what}: {words}"
            );
        }
    }

    /// module.test.ts, "one run of a module".
    /// FAULTS CAUGHT (each planted alone, seen to fail here, taken out): the
    /// method, or the input, not written into the module's memory; the
    /// version not asked; room at 0 taken, or room that ends after the
    /// memory; an answer of the most bytes refused, and one byte more
    /// taken; an answer outside the memory taken as one of no bytes; a
    /// refusal with no code taken for a refusal of the module's own; a
    /// refusal said without its code; randomness asked for outside the
    /// memory let by; a run that ended in time said to have been stopped.
    #[test]
    fn one_run_hands_the_method_and_the_input_in_and_takes_the_answer_out_of_the_modules_memory() {
        let plain = Shape::default();
        assert_eq!(run_of(&plain, "echo", &input()).unwrap(), input());
        assert_eq!(
            unpack(&run_of(&plain, "wrap", &input()).unwrap()),
            Some((vec![input()], vec![]))
        );
        assert_eq!(
            unpack(&run_of(&plain, "reveal", &input()).unwrap()),
            Some((vec![], input()))
        );

        // Randomness, and nothing else.
        let random = Shape {
            imports: vec![Import::Random],
            ..running(run::answers_eight_random_bytes())
        };
        let eight = || {
            unpack(&run_of(&random, "any", &pack(&[], &[])).unwrap())
                .unwrap()
                .1
        };
        let (first, second) = (eight(), eight());
        assert_eq!((first.len(), second.len()), (8, 8));
        assert_ne!(first, second);

        // An instance of its own: nothing of one call is there in the next.
        let mut runner = Runner::new().unwrap();
        let (counter, hash) = named(&running(run::answers_how_often_its_instance_ran()));
        runner.prepare(&hash, &counter, &[]).unwrap();
        for _ in 0..3 {
            let counted = runner.run(&hash, "count", &pack(&[], &[])).unwrap();
            assert_eq!(unpack(&counted).unwrap().1, 1u32.to_le_bytes());
        }

        // A module's own refusal is said with its code.
        assert_eq!(
            run_of(&running(run::declines(7)), "sum", &input()),
            Err(Fault {
                code: 7,
                ..Fault::of(
                    reason::MODULE_DECLINED,
                    "the module refused, with its code 7"
                )
            })
        );
        assert_eq!(
            run_of(&running(run::declines(u32::MAX)), "sum", &input())
                .unwrap_err()
                .code,
            u32::MAX
        );

        // The most a call gives back, and one byte more.
        let roomy = |run: Vec<u8>| Shape {
            memory: Some(vec![0x01, 0x80, 0x01, 0x80, 0x01]),
            ..running(run)
        };
        let most = run_of(&roomy(answer_at(1024, MAX_OUTPUT as u64)), "echo", &input());
        assert_eq!(most.map(|answer| answer.len()), Ok(MAX_OUTPUT));

        let stopped = "module-failed: the module stopped before it answered";
        let outside =
            "module-failed: the module's answer is not within its memory, or is too large";
        let failures: Vec<(&str, Shape, &str)> = vec![
            ("stops in a trap", running(run::traps()), stopped),
            (
                "answers outside its memory",
                running(run::answers_outside_its_memory()),
                outside,
            ),
            (
                "answers what ends after its memory",
                running(answer_at(65536 - 8, 16)),
                outside,
            ),
            (
                "answers more than a call gives back",
                roomy(answer_at(1024, MAX_OUTPUT as u64 + 1)),
                outside,
            ),
            (
                "has no room for the input",
                Shape {
                    no_room: true,
                    ..Shape::default()
                },
                "module-failed: the module had no room for what it was handed",
            ),
            (
                "has room only after its memory",
                Shape {
                    memory: Some(vec![0x01, 1, 1]),
                    ..Shape::default()
                },
                "module-failed: the module had no room for what it was handed",
            ),
            (
                "refuses without a code of its own",
                running(run::declines(0)),
                "module-failed: the module refused without a code of its own",
            ),
            (
                "asks for randomness outside its memory",
                Shape {
                    imports: vec![Import::Random],
                    ..running([vec![0x41, 0x7f, 0x41, 0x08, 0x10, 0x00], run::declines(1)].concat())
                },
                stopped,
            ),
            (
                "is of another version",
                Shape {
                    version: Some(2),
                    ..Shape::default()
                },
                "module-refused: a sealed module's version is 1",
            ),
        ];
        // (The input of the one with a single page is larger than the page.)
        let large = pack(&[], &vec![0; 70_000]);
        let plain_input = input();
        for (what, shape, why) in failures {
            let given = match what {
                "has room only after its memory" => &large,
                _ => &plain_input,
            };
            assert_eq!(
                said(run_of(&shape, "echo", given)),
                why,
                "a module that {what}"
            );
        }
    }

    /// module.test.ts, "the libraries a sealed module names".
    /// FAULTS CAUGHT (each planted alone, seen to fail here, taken out): a
    /// package that is no app's name, a module's name that is none, or a
    /// hash that is not whole, taken; a fifth library taken; a library
    /// named twice counted twice; an import of a library that is no
    /// function, or another function of a library than its `run`, let by.
    #[test]
    fn a_module_names_up_to_four_libraries_as_imports_of_run_from_lib_package_module_at_hash() {
        let importing = |imports: Vec<Import>| {
            sealed_module(&Shape {
                imports,
                ..Shape::default()
            })
        };
        let part = |i: usize| Import::Library(library_name(HASH, "tools", &format!("part{i}")));
        let four: Vec<Import> = (0..MAX_LIBRARIES).map(part).collect();
        assert_eq!(refused_as(&importing(vec![Import::Library(library())])), "");
        assert_eq!(
            refused_as(&importing([vec![Import::Random], four.clone()].concat())),
            ""
        );
        // (Named again, a library is the same one.)
        assert_eq!(
            refused_as(&importing([four.clone(), vec![part(0), part(3)]].concat())),
            ""
        );
        let runner = Runner::new().unwrap();
        let named_by = |imports: Vec<Import>| {
            libraries_of(&Module::new(&runner.engine, importing(imports)).unwrap())
        };
        let other = library_name(HASH, "range-proof", "prove.v2");
        assert_eq!(
            named_by(vec![
                Import::Random,
                Import::Library(other.clone()),
                Import::Library(library()),
                Import::Library(library()),
            ]),
            vec![
                Library {
                    name: other,
                    package: "range-proof".into(),
                    module: "prove.v2".into(),
                    hash: HASH.into()
                },
                Library {
                    name: library(),
                    package: "tools".into(),
                    module: "prove".into(),
                    hash: HASH.into()
                },
            ]
        );
        assert_eq!(named_by(vec![]), vec![]);

        let wrong: Vec<(&str, Import)> = vec![
            (
                "another prefix",
                Import::Library(format!("libs:tools/prove@{HASH}")),
            ),
            ("no package", Import::Library(format!("lib:prove@{HASH}"))),
            (
                "a package that is no app's name",
                Import::Library(library_name(HASH, "Tools", "prove")),
            ),
            (
                "a package with a path in it",
                Import::Library(format!("lib:tools/more/prove@{HASH}")),
            ),
            (
                "a module's name that is none",
                Import::Library(library_name(HASH, "tools", "Prove")),
            ),
            ("no hash", Import::Library("lib:tools/prove".into())),
            (
                "a hash cut short",
                Import::Library(library_name(&HASH[1..], "tools", "prove")),
            ),
            (
                "a hash in capitals",
                Import::Library(library_name(&HASH.to_uppercase(), "tools", "prove")),
            ),
            (
                "something after the hash",
                Import::Library(format!("{}0", library())),
            ),
            (
                "a field other than `run`",
                Import::Field(library(), "alloc"),
            ),
            ("a library's table", Import::Table(library())),
        ];
        for (what, import) in wrong {
            let words = refused_as(&importing(vec![import]));
            assert!(
                words.starts_with("module-refused: a sealed module imports nothing but sealed.random and the `run` of a library"),
                "an import with {what}: {words}"
            );
        }
        let five: Vec<Import> = (0..MAX_LIBRARIES + 1).map(part).collect();
        assert_eq!(
            refused_as(&importing(five)),
            "module-refused: a sealed module calls at most 4 libraries"
        );
    }

    /// One run of `caller`, which imports the library named [`library`]
    /// as its first library, with `library` there under that name.
    fn calling(caller: &Shape, of: &Shape, method: &str, given: &[u8]) -> Result<Vec<u8>, Fault> {
        let engine = Runner::new().unwrap().engine;
        let caller = Shape {
            imports: [caller.imports.clone(), vec![Import::Library(library())]].concat(),
            ..caller.clone()
        };
        run_once(
            &engine,
            &Module::new(&engine, sealed_module(&caller)).unwrap(),
            method,
            given,
            &[(library(), Module::new(&engine, sealed_module(of)).unwrap())],
        )
    }

    /// module.test.ts, "a module's call of a library".
    /// FAULTS CAUGHT (each planted alone, seen to fail here, taken out): a
    /// library made before it is called; a library made anew for each
    /// call of one run; the library's refusal failing the run; an answer
    /// of no bytes not said as at 1; a library's version not asked.
    #[test]
    fn a_module_calls_a_library_in_an_instance_of_the_librarys_own_and_gets_its_answer_or_its_refusal(
    ) {
        let plain = Shape::default();
        let says = |run: Vec<u8>| running(run);
        assert_eq!(
            unpack(
                &calling(
                    &says(calls::and_answers_what_it_said(0)),
                    &plain,
                    "wrap",
                    &input()
                )
                .unwrap()
            ),
            Some((vec![input()], vec![]))
        );
        assert_eq!(
            unpack(
                &calling(
                    &says(calls::and_answers_what_it_said(0)),
                    &plain,
                    "reveal",
                    &input()
                )
                .unwrap()
            ),
            Some((vec![], input()))
        );
        let with_random = Shape {
            imports: vec![Import::Random],
            ..says(calls::and_answers_what_it_said(1))
        };
        assert_eq!(
            unpack(&calling(&with_random, &plain, "wrap", &input()).unwrap()),
            Some((vec![input()], vec![]))
        );
        assert_eq!(
            calling(
                &says(calls::with_its_input_as_the_method(0)),
                &plain,
                "any",
                b"sum"
            )
            .unwrap(),
            b"sum"
        );

        // The library has randomness in its own memory.
        let random = Shape {
            imports: vec![Import::Random],
            ..running(run::answers_eight_random_bytes())
        };
        let eight = || {
            let answer = calling(
                &says(calls::and_answers_what_it_said(0)),
                &random,
                "any",
                &pack(&[], &[]),
            );
            unpack(&answer.unwrap()).unwrap().1
        };
        let (first, second) = (eight(), eight());
        assert_eq!((first.len(), second.len()), (8, 8));
        assert_ne!(first, second);

        // One instance of the library for the run, made new for every run.
        let counter = running(run::answers_how_often_its_instance_ran());
        let counted = |run: Vec<u8>| {
            let answer = calling(&says(run), &counter, "count", &pack(&[], &[])).unwrap();
            unpack(&answer).unwrap().1
        };
        assert_eq!(
            counted(calls::twice_and_answers_what_it_said_last(0)),
            2u32.to_le_bytes()
        );
        assert_eq!(
            counted(calls::twice_and_answers_what_it_said_last(0)),
            2u32.to_le_bytes()
        );
        assert_eq!(
            counted(calls::and_answers_what_it_said(0)),
            1u32.to_le_bytes()
        );

        // No instance of a library the run does not call: one that could not be made stops nothing.
        let of_another_version = Shape {
            version: Some(2),
            ..Shape::default()
        };
        assert_eq!(
            calling(&plain, &of_another_version, "echo", &input()).unwrap(),
            input()
        );
        assert_eq!(
            said(calling(
                &says(calls::and_answers_what_it_said(0)),
                &of_another_version,
                "echo",
                &input()
            )),
            "module-refused: a sealed module's version is 1"
        );

        // The library's own refusal goes to the module with its code; an answer of no bytes is at 1, length 0.
        let declines = running(run::declines(9));
        let nothing = running(run::answers_nothing_at_all());
        assert_eq!(
            calling(
                &says(calls::and_answers_what_it_said(0)),
                &declines,
                "sum",
                &input()
            ),
            Err(Fault {
                code: 9,
                ..Fault::of(
                    reason::MODULE_DECLINED,
                    "the module refused, with its code 9"
                )
            })
        );
        assert_eq!(
            calling(
                &says(calls::and_answers_nothing_of_it(0)),
                &declines,
                "sum",
                &input()
            )
            .unwrap(),
            pack(&[], &[])
        );
        assert_eq!(
            calling(
                &says(calls::and_answers_what_it_said(0)),
                &nothing,
                "sum",
                &input()
            )
            .unwrap(),
            b""
        );
        let number = |of: &Shape| {
            let answer = calling(
                &says(calls::and_answers_the_number_it_got(0)),
                of,
                "sum",
                &input(),
            );
            unpack(&answer.unwrap()).unwrap().1
        };
        assert_eq!(number(&nothing), (1u64 << 32).to_le_bytes());
        assert_eq!(number(&declines), 9u64.to_le_bytes());
    }

    /// module.test.ts, "a module's call of a library": what fails the
    /// whole run, and the most a call takes and gives back.
    /// FAULTS CAUGHT (each planted alone, seen to fail here, taken out): a
    /// method, or an input, outside the module's memory taken; what is no
    /// method handed on; an input of one byte more than a call takes
    /// handed on, and one of the most refused; a library's answer outside
    /// its memory, or of one byte more than a call gives back, copied,
    /// and one of the most refused; a library's refusal with no code
    /// handed on as an answer; room at 0 taken.
    #[test]
    fn a_library_is_handed_and_answers_within_the_bounds_of_a_call_or_the_whole_run_has_failed() {
        let large = |run: Vec<u8>| Shape {
            memory: Some(LARGE.to_vec()),
            ..running(run)
        };
        let of = |memory: &[u8], run: Vec<u8>| Shape {
            memory: Some(memory.to_vec()),
            ..running(run)
        };
        let plain = Shape::default();
        let stopped = "the module stopped before it answered";
        let too_large = "the library's answer is not within its memory, or is too large";
        let failing: Vec<(&str, Shape, Shape, &str)> = vec![
            (
                "a library that stops in a trap",
                plain.clone(),
                running(run::traps()),
                stopped,
            ),
            (
                "a library that answers outside its memory",
                plain.clone(),
                running(run::answers_outside_its_memory()),
                too_large,
            ),
            (
                "a library that answers more than a call gives back",
                large(vec![]),
                large(answer_at(1024, MAX_OUTPUT as u64 + 1)),
                too_large,
            ),
            (
                "a library that has no room for what it is handed",
                plain.clone(),
                Shape {
                    no_room: true,
                    ..Shape::default()
                },
                "the library had no room for what it was handed",
            ),
            (
                "a library that refuses without a code of its own",
                plain.clone(),
                running(run::declines(0)),
                "the library refused without a code of its own",
            ),
            (
                "an answer the module has no room for",
                of(&[0x01, 1, 1], vec![]),
                of(&[0x01, 2, 2], answer_at(8, 100_000)),
                "the module had no room for the library's answer",
            ),
        ];
        for (what, caller, library, why) in failing {
            let caller = Shape {
                run: Some(calls::and_answers_nothing_of_it(0)),
                ..caller
            };
            assert_eq!(
                said(calling(&caller, &library, "echo", &input())),
                format!("module-failed: {why}"),
                "{what}"
            );
        }

        // The most a call gives back from a library, and the most a call takes for one.
        assert_eq!(
            calling(
                &large(calls::and_answers_nothing_of_it(0)),
                &large(answer_at(1024, MAX_OUTPUT as u64)),
                "echo",
                &input()
            )
            .unwrap(),
            pack(&[], &[])
        );
        assert_eq!(
            calling(
                &large(calls::with_input_at(0, 0, MAX_INPUT as i64)),
                &large(run::answers_no_records_and_no_result()),
                "echo",
                &input()
            )
            .unwrap(),
            pack(&[], &[])
        );

        let not_within = "the module handed a library what is not within its memory";
        let handing: Vec<(&str, Vec<u8>, &str)> = vec![
            (
                "input that is not within its memory",
                calls::with_input_at(0, 0x7fff_0000, 16),
                not_within,
            ),
            (
                "input that ends after its memory",
                calls::with_input_at(0, 128 * 65536 - 8, 16),
                not_within,
            ),
            (
                "a method that is not within its memory",
                calls::with_method_at(0, 0x7fff_0000, 4),
                not_within,
            ),
            (
                "a method that ends after its memory",
                calls::with_method_at(0, 128 * 65536 - 2, 4),
                not_within,
            ),
            (
                "more input than a call takes",
                calls::with_input_at(0, 0, MAX_INPUT as i64 + 1),
                "the module handed a library more than a call takes",
            ),
        ];
        for (what, run, why) in handing {
            assert_eq!(
                said(calling(
                    &large(run),
                    &large(run::answers_no_records_and_no_result()),
                    "echo",
                    &input()
                )),
                format!("module-failed: {why}"),
                "a module that hands a library {what}"
            );
        }
        for method in ["Sum", "2sum", "", &"a".repeat(65), "sum\u{e9}"] {
            assert_eq!(
                said(calling(
                    &running(calls::with_its_input_as_the_method(0)),
                    &plain,
                    "any",
                    method.as_bytes()
                )),
                "module-failed: the module asked a library for what is no method",
                "{method:?}"
            );
        }
    }

    /// runner.test.ts, "the runner, asked by the vault's worker".
    /// FAULTS CAUGHT (each planted alone, seen to fail here, taken out):
    /// the bytes not read before they are compiled, so that a module that
    /// is refused is kept; a module kept under the hash it was sent for
    /// and not the hash of its bytes; 17 kept; the one put in first let
    /// go though it was used since.
    #[test]
    fn the_runner_keeps_the_sixteen_modules_used_last_each_under_the_hash_of_its_bytes() {
        let needed = "module-needed: the runner does not hold this module: send its bytes";
        let mut runner = Runner::new().unwrap();
        let (module, hash) = named(&Shape::default());
        assert_eq!(said(runner.prepare(&hash, &[], &[])), needed);
        assert_eq!(said(runner.run(&hash, "echo", &pack(&[], &[]))), needed);
        runner.prepare(&hash, &module, &[]).unwrap();
        runner.prepare(&hash, &[], &[]).unwrap();
        assert_eq!(runner.run(&hash, "echo", &input()).unwrap(), input());

        // Bytes that are no sealed module: nothing is held for their hash.
        let (with_start, its_hash) = named(&Shape {
            start: true,
            ..Shape::default()
        });
        assert!(said(runner.prepare(&its_hash, &with_start, &[])).starts_with("module-refused: "));
        assert_eq!(said(runner.prepare(&its_hash, &[], &[])), needed);

        // Bytes sent for another hash are kept under their own.
        let (other, others_hash) = named(&marked(250));
        let mut fresh = Runner::new().unwrap();
        assert_eq!(said(fresh.prepare(&hash, &other, &[])), needed);
        fresh.prepare(&others_hash, &[], &[]).unwrap();

        let mut runner = Runner::new().unwrap();
        let modules: Vec<(Vec<u8>, [u8; 32])> =
            (0..=MAX_KEPT as u8).map(|i| named(&marked(i))).collect();
        for (module, hash) in &modules[..MAX_KEPT] {
            runner.prepare(hash, module, &[]).unwrap();
        }
        runner.prepare(&modules[0].1, &[], &[]).unwrap();
        runner
            .prepare(&modules[MAX_KEPT].1, &modules[MAX_KEPT].0, &[])
            .unwrap();
        assert_eq!(said(runner.prepare(&modules[1].1, &[], &[])), needed);
        runner.prepare(&modules[0].1, &[], &[]).unwrap();
        runner.prepare(&modules[2].1, &[], &[]).unwrap();
        assert_eq!(MAX_KEPT, 16);
    }

    /// runner.test.ts, "the libraries of a module, in the runner".
    /// FAULTS CAUGHT (each planted alone, seen to fail here, taken out): a
    /// library that calls a library run; the libraries sent not kept; a
    /// library not marked as used by the run that used it; 17 kept.
    #[test]
    fn the_runner_takes_for_a_library_the_module_kept_under_the_hash_the_import_names() {
        let (library, library_hash) = named(&marked(200));
        let calling = |mark: u8, of: &[u8; 32], from: &str, module: &str| {
            named(&Shape {
                imports: vec![Import::Library(library_name(&hex(of), from, module))],
                run: Some(calls::and_answers_what_it_said(0)),
                ..marked(mark)
            })
        };
        let lacks = |hash: &[u8; 32], from: &str, module: &str| Fault {
            library: Some(Library {
                name: library_name(&hex(hash), from, module),
                package: from.into(),
                module: module.into(),
                hash: hex(hash),
            }),
            ..Fault::of(
                reason::LIBRARY_NEEDED,
                format!("the runner does not hold the library {from}/{module}: send its bytes"),
            )
        };

        // Which library it lacks; nothing runs until it holds it.
        let mut runner = Runner::new().unwrap();
        let (caller, hash) = calling(1, &library_hash, "tools", "prove");
        let lacking = Err(lacks(&library_hash, "tools", "prove"));
        assert_eq!(runner.prepare(&hash, &caller, &[]), lacking);
        assert_eq!(
            runner.run(&hash, "wrap", &input()),
            lacking.clone().map(|()| vec![])
        );
        runner.prepare(&hash, &[], &[library.clone()]).unwrap();
        assert_eq!(
            unpack(&runner.run(&hash, "wrap", &input()).unwrap()),
            Some((vec![input()], vec![]))
        );

        // The module kept under the hash the import names, and no other that was sent.
        let mut runner = Runner::new().unwrap();
        let (caller, hash) = calling(2, &library_hash, "tools", "prove");
        let (other, _) = named(&marked(201));
        assert_eq!(runner.prepare(&hash, &caller, &[other.clone()]), lacking);
        runner
            .prepare(&hash, &[], &[other, library.clone()])
            .unwrap();

        // One compiled copy of a library for every module that names it, under whatever package and name.
        let (second, second_hash) = calling(4, &library_hash, "range-proof", "prove.v2");
        runner.prepare(&second_hash, &second, &[]).unwrap();
        assert_eq!(
            unpack(&runner.run(&second_hash, "reveal", &input()).unwrap()),
            Some((vec![], input()))
        );

        // A library that calls a library is refused, and runs as a module all the same.
        let (middle, middle_hash) = calling(5, &library_hash, "tools", "prove");
        let (top, top_hash) = calling(6, &middle_hash, "tools", "middle");
        let nested = "module-refused: a library calls no library, and tools/middle does";
        assert_eq!(
            said(runner.prepare(&top_hash, &top, &[middle, library.clone()])),
            nested
        );
        assert_eq!(said(runner.run(&top_hash, "wrap", &input())), nested);
        runner.prepare(&middle_hash, &[], &[]).unwrap();
        assert_eq!(
            unpack(&runner.run(&middle_hash, "reveal", &input()).unwrap()),
            Some((vec![], input()))
        );

        // A library is kept as a module is: one a run used is not the one unused longest.
        let mut runner = Runner::new().unwrap();
        let (caller, hash) = calling(7, &library_hash, "tools", "prove");
        runner.prepare(&hash, &caller, &[library]).unwrap();
        let keep = |marks: std::ops::Range<u8>, runner: &mut Runner| {
            for mark in marks {
                let (module, hash) = named(&marked(mark));
                runner.prepare(&hash, &module, &[]).unwrap();
            }
        };
        keep(100..100 + MAX_KEPT as u8 - 2, &mut runner);
        runner.run(&hash, "wrap", &input()).unwrap();
        keep(150..152, &mut runner);
        runner.prepare(&hash, &[], &[]).unwrap();
        keep(160..160 + MAX_KEPT as u8 - 1, &mut runner);
        assert_eq!(
            said(runner.prepare(&hash, &[], &[])),
            "module-needed: the runner does not hold this module: send its bytes"
        );
        assert_eq!(runner.prepare(&hash, &caller, &[]), lacking);
    }

    /// runner.test.ts, "a runner that does not answer": here the module
    /// is stopped where it is, and the runner goes on.
    /// FAULTS CAUGHT (each planted alone, seen to fail here, taken out): no
    /// bound (the test does not end); a bound of another length; a run
    /// that ended in time said to have been stopped; a bound that is not
    /// let go when its run ends, and stops a later one.
    #[test]
    fn a_module_that_does_not_answer_within_ten_seconds_is_stopped_and_the_next_run_is_not() {
        let mut runner = Runner::new().unwrap();
        let (endless, endless_hash) = named(&running(run::never_ends()));
        let (plain, plain_hash) = named(&Shape::default());
        runner.prepare(&endless_hash, &endless, &[]).unwrap();
        runner.prepare(&plain_hash, &plain, &[]).unwrap();
        // (A run that ended two seconds before: its bound is gone with it.)
        assert_eq!(runner.run(&plain_hash, "echo", &input()).unwrap(), input());
        std::thread::sleep(Duration::from_secs(2));
        let began = std::time::Instant::now();
        assert_eq!(
            said(runner.run(&endless_hash, "echo", &input())),
            "module-failed: the module did not answer within 10 seconds, and was stopped"
        );
        let took = began.elapsed();
        assert!(
            took >= Duration::from_secs(10) && took < Duration::from_secs(13),
            "{took:?}"
        );
        assert_eq!(runner.run(&plain_hash, "echo", &input()).unwrap(), input());
        assert_eq!(
            said(run_of(&running(run::traps()), "echo", &input())),
            "module-failed: the module stopped before it answered"
        );
        // (It is still held: the bytes are not asked for again.)
        runner.prepare(&endless_hash, &[], &[]).unwrap();
    }

    /// This host's own bound (a browser's engine has one of its own): the
    /// tables of one run, the module's and its libraries', hold ten million
    /// entries together.
    /// FAULTS CAUGHT (each planted alone, seen to fail here, taken out): no
    /// bound; a bound that each table has to itself, a library's too.
    #[test]
    fn the_tables_of_one_run_hold_ten_million_entries_together_and_no_more() {
        let stopped = "module-failed: the module stopped before it answered";
        let tables = |entries: &[u64]| Shape {
            tables: entries.to_vec(),
            ..Shape::default()
        };
        assert_eq!(
            run_of(&tables(&[MAX_TABLE_ELEMENTS as u64]), "echo", &input()).unwrap(),
            input()
        );
        assert_eq!(
            said(run_of(
                &tables(&[MAX_TABLE_ELEMENTS as u64 + 1]),
                "echo",
                &input()
            )),
            stopped
        );
        assert_eq!(
            run_of(&tables(&[5_000_000, 5_000_000]), "echo", &input()).unwrap(),
            input()
        );
        assert_eq!(
            said(run_of(&tables(&[5_000_000, 5_000_001]), "echo", &input())),
            stopped
        );
        let caller = Shape {
            run: Some(calls::and_answers_what_it_said(0)),
            ..tables(&[5_000_000])
        };
        assert_eq!(
            calling(&caller, &tables(&[5_000_000]), "echo", &input()).unwrap(),
            input()
        );
        assert_eq!(
            said(calling(&caller, &tables(&[5_000_001]), "echo", &input())),
            stopped
        );
    }

    // ONE SEALED RUN, as the vault process answers it ([`answer`]), with
    // the vault's own code holding the secret: sealed-run-ops.test.ts.

    const CHAIN: [u8; 32] = [7; 32];
    const OTHER_CHAIN: [u8; 32] = [8; 32];

    /// What the sign-in hands over for `account` on `chain`, from the vault secret `[p; 32]`.
    pub(crate) fn handed(account: &str, p: u8, chain: &[u8; 32]) -> String {
        format!(
            r#"{{"chain":"{}","account":"{}","secret":"{}"}}"#,
            hex(chain),
            psibase_vault::sealing::number_of(account),
            hex(&[p; 32])
        )
    }

    fn holds(said: &[u8], what: &[u8]) -> bool {
        said.windows(what.len()).any(|w| w == what)
    }

    /// The two parts of a vault process that a sealed run uses: the
    /// vault's code, which holds the secrets, and a runner.
    struct Host {
        vault: Vault,
        runner: Runner,
        /// How often the vault's code was asked.
        asks: usize,
    }

    impl Host {
        fn new() -> Host {
            Host {
                vault: Vault::new(),
                runner: Runner::new().unwrap(),
                asks: 0,
            }
        }

        fn holding(account: &str, p: u8, chain: &[u8; 32]) -> Host {
            let mut host = Host::new();
            host.hold(account, p, chain);
            host
        }

        fn hold(&mut self, account: &str, p: u8, chain: &[u8; 32]) {
            let reply = self.vault.handle(&Request {
                method: method::ROOTS_HOLD.into(),
                name: account.into(),
                text: handed(account, p, chain),
                ..Request::default()
            });
            assert_eq!(reply.error, None);
        }

        fn packed(&mut self, account: &str, packed: &[u8]) -> Result<Said> {
            let (vault, asks) = (&mut self.vault, &mut self.asks);
            let asked_of_the_vault = |request: Request| {
                *asks += 1;
                let reply = vault.handle(&request);
                match reply.error {
                    Some(error) => bail!("{error}"),
                    None => Ok(reply),
                }
            };
            answer(&mut self.runner, asked_of_the_vault, account, packed)
        }

        fn ask(&mut self, account: &str, asked: &Asked) -> Result<Said> {
            self.packed(account, &psio::to_pssz(asked))
        }

        /// alice's run of `method` of `module` in notes.
        fn run(&mut self, module: &[u8], method: &str, records: &[Vec<u8>], args: &[u8]) -> Said {
            self.ask("alice", &asked(module, method, records, args))
                .unwrap()
        }

        /// What was sealed for alice by `module`'s `wrap` of `what`.
        fn sealed(&mut self, module: &[u8], what: &str) -> Vec<u8> {
            let said = self.run(module, "wrap", &[], what.as_bytes());
            assert_eq!(
                (said.reason.as_str(), said.sealed.len()),
                ("", 1),
                "{said:?}"
            );
            said.sealed[0].clone()
        }

        /// What `module`'s `reveal` says alice's `records` were, each as it was wrapped.
        fn revealed(&mut self, module: &[u8], records: &[Vec<u8>]) -> Vec<String> {
            let said = self.run(module, "reveal", records, b"");
            assert_eq!(said.reason, "", "{said:?}");
            texts(&said.result)
        }
    }

    /// The texts `wrap` was handed, from what `reveal` answered of their records.
    pub(crate) fn texts(result: &[u8]) -> Vec<String> {
        let (records, _) = unpack(result).unwrap();
        records
            .iter()
            .map(|record| String::from_utf8(unpack(record).unwrap().1).unwrap())
            .collect()
    }

    /// A run in the app notes of `module`, which goes with its bytes.
    pub(crate) fn asked(module: &[u8], method: &str, records: &[Vec<u8>], args: &[u8]) -> Asked {
        Asked {
            app: "notes".into(),
            hash: sha256(module).to_vec(),
            module: module.to_vec(),
            method: method.into(),
            records: records.to_vec(),
            args: args.to_vec(),
            ..Asked::default()
        }
    }

    fn refusal(reason: &'static str, message: &str) -> Said {
        Fault::of(reason, message).into()
    }

    fn not_sealed_here(index: u32) -> Said {
        Said {
            index,
            ..refusal(
                reason::NOT_SEALED_HERE,
                "a record was not sealed by this module for this app and account on this network, or was changed",
            )
        }
    }

    fn module_needed() -> Said {
        refusal(
            reason::MODULE_NEEDED,
            "the runner does not hold this module: send its bytes",
        )
    }

    /// FAULTS CAUGHT (each planted alone, seen to fail here, taken out):
    /// the opened records answered in place of the sealed ones; the
    /// records the module was handed not opened; every record sealed with
    /// one nonce; the arguments not handed to the module; the module's
    /// result not answered; bytes that are held already kept a second
    /// time.
    #[test]
    fn a_sealed_run_seals_what_the_module_says_to_seal_opens_it_for_the_same_module_and_answers_the_modules_result(
    ) {
        let mut host = Host::holding("alice", 0x2a, &CHAIN);
        let (module, _) = named(&Shape::default());
        let wrapped = host.run(&module, "wrap", &[], b"amount 250");
        assert_eq!(
            wrapped,
            Said {
                sealed: wrapped.sealed.clone(),
                ..Said::default()
            }
        );
        assert_eq!(wrapped.sealed.len(), 1);
        assert_eq!(
            wrapped.sealed[0].len(),
            pack(&[], b"amount 250").len() + psibase_vault::sealed_run::RECORD_OVERHEAD
        );
        assert!(!holds(&wrapped.sealed[0], b"amount 250"));
        assert_eq!(host.revealed(&module, &wrapped.sealed), ["amount 250"]);

        let echoed = host.run(&module, "echo", &wrapped.sealed, b"public");
        assert_eq!(echoed.result, b"public");
        assert_eq!(echoed.sealed.len(), 1);
        assert_ne!(echoed.sealed[0], wrapped.sealed[0]);
        assert_eq!(host.revealed(&module, &echoed.sealed), ["amount 250"]);

        // A list of records in one call, in their order; and each sealed with randomness of its own.
        let records = ["one", "two", "three"].map(|what| host.sealed(&module, what));
        assert_eq!(host.revealed(&module, &records), ["one", "two", "three"]);
        assert_eq!(host.revealed(&module, &[]), Vec::<String>::new());
        let again = host.run(
            &module,
            "echo",
            &[records[0].clone(), records[0].clone()],
            b"",
        );
        assert_ne!(again.sealed[0], again.sealed[1]);
        // (The bytes went with every one of these calls: they are kept once.)
        assert_eq!(host.runner.kept.len(), 1);
    }

    /// FAULTS CAUGHT (each planted alone, seen to fail here, taken out):
    /// the vault's code told another hash than the one of the bytes that
    /// run; told another app than the one asked for; told another account;
    /// the index of the record that did not open not said.
    #[test]
    fn a_sealed_run_opens_nothing_for_another_module_app_account_or_network_and_says_which_record()
    {
        let mut host = Host::holding("alice", 0x2a, &CHAIN);
        let (module, _) = named(&Shape::default());
        let (another, _) = named(&marked(1));
        let record = host.sealed(&module, "amount 250");
        let reveal = |module: &[u8], records: &[Vec<u8>]| asked(module, "reveal", records, b"");

        // Another module's bytes, whatever those bytes do; what it sealed itself it opens.
        assert_eq!(
            host.run(&another, "reveal", &[record.clone()], b""),
            not_sealed_here(0)
        );
        let its_own = host.sealed(&another, "its own");
        assert_eq!(host.revealed(&another, &[its_own]), ["its own"]);

        // Another app, though it runs the same bytes for the same account.
        let in_chat = |asked: Asked| Asked {
            app: "chat".into(),
            ..asked
        };
        assert_eq!(
            host.ask("alice", &in_chat(reveal(&module, &[record.clone()])))
                .unwrap(),
            not_sealed_here(0)
        );
        let theirs = host
            .ask(
                "alice",
                &in_chat(asked(&module, "wrap", &[], b"chat's own")),
            )
            .unwrap()
            .sealed;
        assert_eq!(
            host.run(&module, "reveal", &theirs, b""),
            not_sealed_here(0)
        );
        assert_eq!(
            texts(
                &host
                    .ask("alice", &in_chat(reveal(&module, &theirs)))
                    .unwrap()
                    .result
            ),
            ["chat's own"]
        );
        assert_eq!(host.revealed(&module, &[record.clone()]), ["amount 250"]);

        // Another account, with a secret of its own and with the very same secret.
        host.hold("bob", 0x2b, &CHAIN);
        assert_eq!(
            host.ask("bob", &reveal(&module, &[record.clone()]))
                .unwrap(),
            not_sealed_here(0)
        );
        let mut same_secret = Host::holding("bob", 0x2a, &CHAIN);
        assert_eq!(
            same_secret
                .ask("bob", &reveal(&module, &[record.clone()]))
                .unwrap(),
            not_sealed_here(0)
        );
        // The same account and secret on another network.
        let mut there = Host::holding("alice", 0x2a, &OTHER_CHAIN);
        assert_eq!(
            there.run(&module, "reveal", &[record.clone()], b""),
            not_sealed_here(0)
        );
        // Another vault process that was handed the same secret: it opens.
        let mut elsewhere = Host::holding("alice", 0x2a, &CHAIN);
        assert_eq!(
            elsewhere.revealed(&module, &[record.clone()]),
            ["amount 250"]
        );

        // A record that was changed: which of the list it was.
        let other = host.sealed(&module, "two");
        let mut changed = other.clone();
        *changed.last_mut().unwrap() ^= 1;
        assert_eq!(
            host.run(&module, "reveal", &[record.clone(), other, changed], b""),
            not_sealed_here(2)
        );
        assert_eq!(
            host.run(&module, "reveal", &[vec![0]], b""),
            not_sealed_here(0)
        );
    }

    /// FAULTS CAUGHT (each planted alone, seen to fail here, taken out):
    /// bytes run as the module of a hash that is not theirs; the vault's
    /// code asked before the bytes are held to the hash.
    #[test]
    fn the_bytes_handed_in_run_only_as_the_module_of_their_own_hash_and_are_asked_for_once() {
        let mut host = Host::holding("alice", 0x2a, &CHAIN);
        let (module, hash) = named(&Shape::default());
        let (another, _) = named(&marked(1));
        let as_another = Asked {
            module: another,
            ..asked(&module, "wrap", &[], b"x")
        };
        assert_eq!(
            host.ask("alice", &as_another).unwrap(),
            refusal(
                reason::NOT_THIS_MODULE,
                "the bytes are not the module that was named"
            )
        );
        assert_eq!((host.asks, host.runner.kept.len()), (0, 0));

        // The hash is enough once the bytes were sent, until the vault process is gone.
        let by_hash = |method: &str, records: &[Vec<u8>]| Asked {
            module: Vec::new(),
            ..asked(&module, method, records, b"amount 250")
        };
        assert_eq!(
            host.ask("alice", &by_hash("wrap", &[])).unwrap(),
            module_needed()
        );
        let record = host.sealed(&module, "amount 250");
        assert_eq!(
            texts(
                &host
                    .ask("alice", &by_hash("reveal", &[record.clone()]))
                    .unwrap()
                    .result
            ),
            ["amount 250"]
        );
        assert_eq!(host.runner.kept.len(), 1);
        assert_eq!(host.runner.kept[0].0, hash);
        let mut started_again = Host::holding("alice", 0x2a, &CHAIN);
        assert_eq!(
            started_again
                .ask("alice", &by_hash("reveal", &[record]))
                .unwrap(),
            module_needed()
        );
    }

    /// FAULTS CAUGHT (each planted alone, seen to fail here, taken out): a
    /// module's own refusal said without its code; an answer that is no
    /// list of records taken as a result.
    #[test]
    fn bytes_that_are_no_sealed_module_are_refused_and_a_modules_own_refusal_is_said_with_its_code()
    {
        let mut host = Host::holding("alice", 0x2a, &CHAIN);
        let mut of = |shape: Shape| host.run(&sealed_module(&shape), "wrap", &[], b"");
        assert_eq!(
            of(Shape {
                imports: vec![Import::Clock],
                ..Shape::default()
            }),
            refusal(reason::MODULE_REFUSED, "a sealed module imports nothing but sealed.random and the `run` of a library (lib:<package>/<module>@<hash>), and this one imports env.now")
        );
        assert_eq!(
            of(running(run::declines(9))),
            Said {
                code: 9,
                ..refusal(
                    reason::MODULE_DECLINED,
                    "the module refused, with its code 9"
                )
            }
        );
        assert_eq!(
            of(running(run::traps())),
            refusal(
                reason::MODULE_FAILED,
                "the module stopped before it answered"
            )
        );
        assert_eq!(
            of(running(run::answers_no_list())),
            refusal(
                reason::MODULE_FAILED,
                "the module's answer is not records to seal and a result"
            )
        );
        // What refused or failed sealed nothing; what is no module is not held.
        assert_eq!(host.runner.kept.len(), 3);
    }

    /// FAULTS CAUGHT (each planted alone, seen to fail here, taken out):
    /// each of the bounds left out, one at a time (the hash's length, a
    /// module's size, the number of libraries, a library's size, an empty
    /// library, the method, the number of records, the size of the opened
    /// input); a bound one lower than it is.
    #[test]
    fn what_is_no_sealed_run_is_refused_before_the_vaults_code_is_asked_or_anything_is_compiled() {
        // (It holds nothing: were its code asked, the answer would be that, and not "malformed".)
        let mut host = Host::new();
        let (module, hash) = named(&Shape::default());
        let plain = || asked(&module, "wrap", &[], b"");
        let malformed = |why: &str| refusal(reason::MALFORMED, why);
        let method = "a method is 1 to 64 of a-z, 0-9 and '_', and starts with a letter";
        let libraries = "the libraries are at most 4 modules of 1 to 8388608 bytes";
        let not_runs: Vec<(Asked, &str)> = vec![
            (
                Asked {
                    hash: hash[..31].to_vec(),
                    ..plain()
                },
                "the module's hash is 32 bytes",
            ),
            (
                Asked {
                    hash: [&hash[..], &[0]].concat(),
                    ..plain()
                },
                "the module's hash is 32 bytes",
            ),
            (
                Asked {
                    hash: Vec::new(),
                    ..plain()
                },
                "the module's hash is 32 bytes",
            ),
            (
                Asked {
                    module: vec![0; MAX_MODULE + 1],
                    ..plain()
                },
                "a module is 1 to 8388608 bytes",
            ),
            (
                Asked {
                    libraries: vec![module.clone(); MAX_LIBRARIES + 1],
                    ..plain()
                },
                libraries,
            ),
            (
                Asked {
                    libraries: vec![module.clone(), Vec::new()],
                    ..plain()
                },
                libraries,
            ),
            (
                Asked {
                    libraries: vec![vec![0; MAX_MODULE + 1]],
                    ..plain()
                },
                libraries,
            ),
            (asked(&module, "Wrap", &[], b""), method),
            (asked(&module, "", &[], b""), method),
            (asked(&module, &"a".repeat(65), &[], b""), method),
            (
                asked(&module, "wrap", &vec![Vec::new(); MAX_RECORDS + 1], b""),
                "at most 4096 records a call",
            ),
            (
                asked(&module, "wrap", &[], &vec![0; MAX_INPUT - 3]),
                "the opened records and the arguments are at most 4194304 bytes a call",
            ),
        ];
        for (not_a_run, why) in not_runs {
            assert_eq!(host.ask("alice", &not_a_run).unwrap(), malformed(why));
        }
        assert_eq!(
            host.packed("alice", b"not a packed request").unwrap(),
            malformed("not a sealed run")
        );
        assert_eq!((host.asks, host.runner.kept.len()), (0, 0));

        // AT EACH BOUND it is a request: what is said then is of the bytes and the records, by a vault that
        // holds the account's secret.
        let mut host = Host::holding("alice", 0x2a, &CHAIN);
        let largest = vec![0; MAX_MODULE];
        assert_eq!(
            host.ask("alice", &asked(&largest, "wrap", &[], b""))
                .unwrap(),
            refusal(reason::MODULE_REFUSED, "not a WebAssembly module")
        );
        let four = Asked {
            libraries: (2..2 + MAX_LIBRARIES as u8)
                .map(|mark| named(&marked(mark)).0)
                .chain([largest])
                .skip(1)
                .collect(),
            ..asked(&module, &"a".repeat(64), &[], b"")
        };
        assert_eq!(four.libraries.len(), MAX_LIBRARIES);
        assert_eq!(
            host.ask("alice", &four).unwrap(),
            refusal(reason::MODULE_REFUSED, "not a WebAssembly module")
        );
        assert_eq!(
            host.run(&module, "reveal", &vec![Vec::new(); MAX_RECORDS], b""),
            not_sealed_here(0)
        );
    }

    /// op.ts `sealedRunAsked`, at its most.
    /// FAULTS CAUGHT (each planted alone, seen to fail here, taken out):
    /// an opened input of one byte more than its most taken, and one of
    /// its most refused. (How the input is counted:
    /// `psibase_vault::sealed_run::opened_size`, and its own test.)
    #[test]
    fn the_opened_input_is_taken_up_to_its_most_the_count_and_each_records_length_counted_in() {
        let mut host = Host::holding("alice", 0x2a, &CHAIN);
        let (roomy, _) = named(&Shape {
            memory: Some(LARGE.to_vec()),
            ..Shape::default()
        });
        let too_large = refusal(
            reason::MALFORMED,
            "the opened records and the arguments are at most 4194304 bytes a call",
        );
        let alone = vec![0u8; MAX_INPUT - 4];
        assert!(host.run(&roomy, "echo", &[], &alone).result == alone);
        let one_more = [&alone[..], &[0]].concat();
        assert_eq!(host.run(&roomy, "echo", &[], &one_more), too_large);

        let record = host.sealed(&roomy, &"x".repeat(100));
        let beside = vec![0u8; MAX_INPUT - 4 - (4 + pack(&[], &[0; 100]).len())];
        assert!(host.run(&roomy, "echo", &[record.clone()], &beside).result == beside);
        let one_more = [&beside[..], &[0]].concat();
        assert_eq!(host.run(&roomy, "echo", &[record], &one_more), too_large);
    }

    /// FAULTS CAUGHT (each planted alone, seen to fail here, taken out):
    /// the module compiled before the vault's code is asked whether it
    /// holds the account's secret; the vault's code told another account;
    /// what the vault's code answered taken for opened records, or for
    /// sealed ones, though it is none.
    #[test]
    fn a_vault_that_does_not_hold_the_accounts_secret_compiles_and_runs_nothing() {
        let (module, _) = named(&Shape::default());
        let not_held = |host: &mut Host, account: &str| {
            let said = host.ask(account, &asked(&module, "wrap", &[], b"x"));
            let why = format!("{:#}", said.expect_err("it holds nothing of that account"));
            assert!(
                why.starts_with(psibase_vault::roots::fault::NOT_HELD),
                "{why}"
            );
            assert_eq!(host.runner.kept.len(), 0);
        };
        let mut host = Host::new();
        not_held(&mut host, "alice");
        assert_eq!(host.asks, 1);
        // Another account than the one whose secret it holds.
        let mut host = Host::holding("alice", 0x2a, &CHAIN);
        not_held(&mut host, "bob");

        // The vault's code is believed only what is an answer of its: anything else ends the call.
        let mut runner = Runner::new().unwrap();
        let no_answer = |request: Request| {
            Ok(Reply {
                flag: request.method == method::ROOTS_HELD,
                bytes: b"neither opened nor sealed records".to_vec(),
                ..Reply::default()
            })
        };
        let packed = psio::to_pssz(&asked(&module, "wrap", &[], b"x"));
        let why = answer(&mut runner, no_answer, "alice", &packed).unwrap_err();
        assert!(
            format!("{why:#}").starts_with("vault.wasm answered what is not opened records"),
            "{why:#}"
        );
        let opens_and_seals_nothing = |request: Request| {
            Ok(Reply {
                flag: true,
                bytes: match request.method.as_str() {
                    method::SEALED_OPEN => psio::to_pssz(&Opened::default()),
                    _ => b"no list".to_vec(),
                },
                ..Reply::default()
            })
        };
        let why = answer(&mut runner, opens_and_seals_nothing, "alice", &packed).unwrap_err();
        assert!(
            format!("{why:#}").starts_with("vault.wasm answered what is not sealed records"),
            "{why:#}"
        );
    }

    /// sealed-run-ops.test.ts, "a sealed run of a module that calls a library".
    /// FAULTS CAUGHT (each planted alone, seen to fail here, taken out):
    /// the libraries sent not kept; the vault's code told another hash
    /// than the one of the module that was run, or another app; which
    /// library is lacked not said.
    #[test]
    fn a_sealed_run_of_a_module_that_calls_a_library_takes_the_library_by_its_hash_and_seals_under_the_modules_key(
    ) {
        let (module, _) = named(&Shape::default());
        let (another, _) = named(&marked(1));
        let (library, library_hash) = named(&marked(77));
        let (caller, _) = named(&Shape {
            imports: vec![Import::Library(library_name(
                &hex(&library_hash),
                "tools",
                "prove",
            ))],
            run: Some(calls::and_answers_what_it_said(0)),
            ..Shape::default()
        });
        let lacks = Said {
            package: "tools".into(),
            module: "prove".into(),
            hash: hex(&library_hash),
            ..refusal(
                reason::LIBRARY_NEEDED,
                "the runner does not hold the library tools/prove: send its bytes",
            )
        };
        let by_hash = |method: &str, records: &[Vec<u8>], args: &[u8]| Asked {
            module: Vec::new(),
            ..asked(&caller, method, records, args)
        };
        let with = |asked: Asked, module: &[u8], libraries: &[&Vec<u8>]| Asked {
            module: module.to_vec(),
            libraries: libraries.iter().map(|one| (*one).clone()).collect(),
            ..asked
        };

        let mut host = Host::holding("alice", 0x2a, &CHAIN);
        let wrap = by_hash("wrap", &[], b"amount 250");
        assert_eq!(host.ask("alice", &wrap).unwrap(), module_needed());
        assert_eq!(
            host.ask("alice", &with(wrap.clone(), &caller, &[]))
                .unwrap(),
            lacks
        );
        let wrapped = host
            .ask("alice", &with(wrap.clone(), &[], &[&library]))
            .unwrap();
        assert_eq!((wrapped.reason.as_str(), wrapped.sealed.len()), ("", 1));
        let reveal = by_hash("reveal", &wrapped.sealed, b"");
        assert_eq!(
            texts(&host.ask("alice", &reveal).unwrap().result),
            ["amount 250"]
        );
        let in_chat = Asked {
            app: "chat".into(),
            ..reveal
        };
        assert_eq!(host.ask("alice", &in_chat).unwrap(), not_sealed_here(0));
        assert_eq!(
            host.run(&library, "reveal", &wrapped.sealed, b""),
            not_sealed_here(0)
        );

        // A library is kept under the hash of its bytes made here: bytes that are not the library named
        // leave it lacking.
        let mut host = Host::holding("alice", 0x2a, &CHAIN);
        let wrap = by_hash("wrap", &[], b"");
        assert_eq!(
            host.ask("alice", &with(wrap.clone(), &caller, &[&module, &another]))
                .unwrap(),
            lacks
        );
        assert_eq!(host.ask("alice", &wrap).unwrap(), lacks);
        let wrapped = host
            .ask("alice", &with(wrap, &[], &[&another, &library]))
            .unwrap();
        assert_eq!((wrapped.reason.as_str(), wrapped.sealed.len()), ("", 1));
    }
}
