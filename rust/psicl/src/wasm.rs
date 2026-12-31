//! Loading a client plugin or a view: a plain wasm module with the
//! four-function interface, under wasmtime without the component model.
//!
//! ```text
//! imports (module "psi"):  send(ptr, len)   log(ptr, len)   now_ms() -> u64
//! exports:                 alloc(len) -> ptr   deliver(ptr, len)   schema(out) -> len   memory
//! ```
//!
//! A module that imports anything else does not load, with one allowance: a
//! module built for `wasm32-wasip1` carries a handful of imports of Rust's
//! standard library (where a panic's message goes, the environment, the
//! clock, exit). Those few are satisfied here by inert stand-ins: no file,
//! no socket, no argument and no environment variable exists behind them.

use anyhow::{anyhow, bail, Context, Result};
use psibase_broker::ModuleIo;
use psibase_client_plugin::Envelope;
use psio::pssz::schema_ir::Schema;
use std::time::{SystemTime, UNIX_EPOCH};
use wasmtime::{Caller, Engine, Extern, Instance, Linker, Memory, Module, Store, TypedFunc};

const WASI: &str = "wasi_snapshot_preview1";
/// The imports of the standard library a `wasm32-wasip1` module may have.
const WASI_ALLOWED: &[&str] = &[
    "fd_write",
    "environ_get",
    "environ_sizes_get",
    "clock_time_get",
    "proc_exit",
    "random_get",
];

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

#[derive(Default)]
struct State {
    name: String,
    outbox: Vec<Vec<u8>>,
    log: Vec<String>,
}

fn memory(caller: &mut Caller<'_, State>) -> Result<Memory> {
    match caller.get_export("memory") {
        Some(Extern::Memory(memory)) => Ok(memory),
        _ => bail!("the module exports no memory"),
    }
}

fn bytes(caller: &mut Caller<'_, State>, ptr: u32, len: u32) -> Result<Vec<u8>> {
    let memory = memory(caller)?;
    let data = memory.data(&caller);
    let (start, end) = (ptr as usize, ptr as usize + len as usize);
    data.get(start..end)
        .map(|b| b.to_vec())
        .ok_or_else(|| anyhow!("out of the module's memory"))
}

fn write(caller: &mut Caller<'_, State>, ptr: u32, bytes: &[u8]) -> Result<()> {
    let memory = memory(caller)?;
    memory
        .write(caller, ptr as usize, bytes)
        .map_err(|_| anyhow!("out of the module's memory"))
}

fn linker(engine: &Engine) -> Result<Linker<State>> {
    let mut linker = Linker::new(engine);
    linker.func_wrap(
        "psi",
        "send",
        |mut caller: Caller<'_, State>, ptr: u32, len: u32| -> Result<()> {
            let envelope = bytes(&mut caller, ptr, len)?;
            caller.data_mut().outbox.push(envelope);
            Ok(())
        },
    )?;
    linker.func_wrap(
        "psi",
        "log",
        |mut caller: Caller<'_, State>, ptr: u32, len: u32| -> Result<()> {
            let text = String::from_utf8_lossy(&bytes(&mut caller, ptr, len)?).into_owned();
            caller.data_mut().log.push(text);
            Ok(())
        },
    )?;
    linker.func_wrap("psi", "now_ms", || -> u64 { now_ms() })?;

    // The standard library's imports of a wasm32-wasip1 module. Errno 0 is
    // success, 8 is "bad file descriptor".
    linker.func_wrap(
        WASI,
        "fd_write",
        |mut caller: Caller<'_, State>,
         fd: u32,
         iovs: u32,
         count: u32,
         written: u32|
         -> Result<u32> {
            // Only what a panic writes: standard output and error, to the log.
            if fd != 1 && fd != 2 {
                return Ok(8);
            }
            let mut text = Vec::new();
            for i in 0..count {
                let iov = bytes(&mut caller, iovs + i * 8, 8)?;
                let ptr = u32::from_le_bytes(iov[0..4].try_into().unwrap());
                let len = u32::from_le_bytes(iov[4..8].try_into().unwrap());
                text.extend(bytes(&mut caller, ptr, len)?);
            }
            write(&mut caller, written, &(text.len() as u32).to_le_bytes())?;
            let text = String::from_utf8_lossy(&text).trim_end().to_string();
            if !text.is_empty() {
                caller.data_mut().log.push(text);
            }
            Ok(0)
        },
    )?;
    linker.func_wrap(WASI, "environ_get", |_environ: u32, _buffer: u32| -> u32 {
        0
    })?;
    linker.func_wrap(
        WASI,
        "environ_sizes_get",
        |mut caller: Caller<'_, State>, count: u32, size: u32| -> Result<u32> {
            write(&mut caller, count, &0u32.to_le_bytes())?;
            write(&mut caller, size, &0u32.to_le_bytes())?;
            Ok(0)
        },
    )?;
    linker.func_wrap(
        WASI,
        "clock_time_get",
        |mut caller: Caller<'_, State>, _id: u32, _precision: u64, time: u32| -> Result<u32> {
            write(&mut caller, time, &(now_ms() * 1_000_000).to_le_bytes())?;
            Ok(0)
        },
    )?;
    linker.func_wrap(WASI, "proc_exit", |code: u32| -> Result<()> {
        bail!("the module exited ({code})")
    })?;
    linker.func_wrap(
        WASI,
        "random_get",
        |mut caller: Caller<'_, State>, ptr: u32, len: u32| -> Result<u32> {
            let mut random = vec![0u8; len as usize];
            ring::rand::SecureRandom::fill(&ring::rand::SystemRandom::new(), &mut random)
                .map_err(|_| anyhow!("no randomness"))?;
            write(&mut caller, ptr, &random)?;
            Ok(0)
        },
    )?;
    Ok(linker)
}

/// The contract versions this client runs: see
/// `psibase_client_plugin::CONTRACT` and `CONTRACT_STREAMS`.
pub const CONTRACTS: std::ops::RangeInclusive<u32> =
    psibase_client_plugin::CONTRACT..=psibase_client_plugin::CONTRACT_STREAMS;
pub const BUILT_FOR_NEWER: &str = "it was built for a newer psicl than this one: update psicl";
pub const BUILT_FOR_OLDER: &str =
    "it was built for an older contract than this psicl runs: ask the app's author for a new build";

/// Why a module of this contract version is not run here, if it is not.
pub fn contract_refusal(contract: u32) -> Option<&'static str> {
    if contract > *CONTRACTS.end() {
        Some(BUILT_FOR_NEWER)
    } else if contract < *CONTRACTS.start() {
        Some(BUILT_FOR_OLDER)
    } else {
        None
    }
}

/// A module's code, checked and compiled: instantiated once per start.
#[derive(Clone)]
pub struct Code {
    engine: Engine,
    module: Module,
    name: String,
}

impl Code {
    /// Compiles `wasm` and refuses it if it is not a client plugin or view:
    /// an import outside `psi` (and the standard library's few), or a
    /// missing export.
    ///
    /// The compiled code is kept beside the cache of modules, by the hash of
    /// the wasm, so that the next start does not compile again. (The file
    /// is psicl's own, private to the user; wasmtime refuses one made by
    /// another version of itself, and then the module is compiled.)
    pub fn load(
        engine: &Engine,
        name: &str,
        wasm: &[u8],
        cache: Option<&std::path::Path>,
    ) -> Result<Code> {
        use sha2::Digest;
        let compiled = cache.map(|dir| {
            let hash: String = sha2::Sha256::digest(wasm)
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect();
            dir.join(format!("{hash}.cwasm"))
        });
        let cached = compiled
            .as_ref()
            .filter(|path| path.exists())
            // Safety: the file was written by this program, below, into a
            // directory only the user can write.
            .and_then(|path| unsafe { Module::deserialize_file(engine, path) }.ok());
        let module = match cached {
            Some(module) => module,
            None => {
                let module = Module::new(engine, wasm)
                    .with_context(|| format!("{name}: not a wasm module"))?;
                if let (Some(path), Ok(bytes)) = (&compiled, module.serialize()) {
                    let _ = crate::config::write_private(path, &bytes);
                }
                module
            }
        };
        for import in module.imports() {
            let allowed = match import.module() {
                "psi" => matches!(import.name(), "send" | "log" | "now_ms"),
                WASI => WASI_ALLOWED.contains(&import.name()),
                _ => false,
            };
            if !allowed {
                bail!(
                    "{name} imports {}.{}: a client plugin or view imports only psi.send, psi.log and psi.now_ms",
                    import.module(),
                    import.name()
                );
            }
        }
        for export in ["memory", "alloc", "deliver", "schema"] {
            if module.get_export(export).is_none() {
                bail!("{name} does not export `{export}`");
            }
        }
        Ok(Code {
            engine: engine.clone(),
            module,
            name: name.to_string(),
        })
    }

    /// One start of the module.
    pub fn start(&self) -> Result<Running> {
        let mut store = Store::new(
            &self.engine,
            State {
                name: self.name.clone(),
                ..State::default()
            },
        );
        let instance = linker(&self.engine)?.instantiate(&mut store, &self.module)?;
        // The contract the module was built for (its export `contract`; a
        // module without one is of version 1). One this client does not
        // know is not run: it is refused in words.
        let contract = match instance.get_typed_func::<(), u32>(&mut store, "contract") {
            Ok(function) => function.call(&mut store, ())?,
            Err(_) => 1,
        };
        if let Some(why) = contract_refusal(contract) {
            bail!("{}: {why}", self.name);
        }
        // A wasm32-wasip1 library sets itself up here.
        if let Some(initialize) = instance.get_func(&mut store, "_initialize") {
            initialize.typed::<(), ()>(&store)?.call(&mut store, ())?;
        }
        Ok(Running {
            alloc: instance.get_typed_func(&mut store, "alloc")?,
            deliver: instance.get_typed_func(&mut store, "deliver")?,
            schema: instance.get_typed_func(&mut store, "schema")?,
            memory: instance
                .get_memory(&mut store, "memory")
                .ok_or_else(|| anyhow!("no memory"))?,
            instance,
            store,
            contract,
        })
    }
}

/// A running instance of a module.
pub struct Running {
    store: Store<State>,
    #[allow(dead_code)]
    instance: Instance,
    memory: Memory,
    alloc: TypedFunc<u32, u32>,
    deliver: TypedFunc<(u32, u32), ()>,
    schema: TypedFunc<u32, u32>,
    /// What its export `contract` said (none: 1).
    contract: u32,
}

impl Running {
    /// The module's schema: its methods, events and tables.
    pub fn schema(&mut self) -> Result<Schema> {
        let len = self.schema.call(&mut self.store, 0);
        // A module that fails here has said why.
        self.flush_log();
        let len = len?;
        let ptr = self.alloc.call(&mut self.store, len)?;
        self.schema.call(&mut self.store, ptr)?;
        let data = self.memory.data(&self.store);
        let bytes = data
            .get(ptr as usize..(ptr + len) as usize)
            .ok_or_else(|| anyhow!("schema out of memory"))?;
        let schema: Schema = psio::from_pssz(bytes).map_err(|e| anyhow!("not a schema: {e}"))?;
        Ok(schema)
    }

    fn flush_log(&mut self) {
        let name = self.store.data().name.clone();
        for line in std::mem::take(&mut self.store.data_mut().log) {
            crate::dev_log(&format!("[{name}] {line}"));
        }
    }
}

impl ModuleIo for Running {
    fn deliver(&mut self, envelope: &Envelope) -> Result<Vec<Envelope>> {
        let packed = psio::to_pssz(envelope);
        let ptr = self.alloc.call(&mut self.store, packed.len() as u32)?;
        self.memory.write(&mut self.store, ptr as usize, &packed)?;
        let result = self
            .deliver
            .call(&mut self.store, (ptr, packed.len() as u32));
        self.flush_log();
        result?;
        let mut sent = Vec::new();
        for bytes in std::mem::take(&mut self.store.data_mut().outbox) {
            match psio::from_pssz::<Envelope>(&bytes) {
                Ok(envelope) => sent.push(envelope),
                Err(error) => crate::dev_log(&format!(
                    "[{}] sent what is not an envelope: {error}",
                    self.store.data().name
                )),
            }
        }
        Ok(sent)
    }
    fn contract(&self) -> u32 {
        self.contract
    }
}

pub fn engine() -> Result<Engine> {
    Ok(Engine::new(&config())?)
}

/// How every engine of psicl is made (the vault process's too).
///
/// On macOS wasmtime by default hears of a module's traps on a thread of
/// its own that waits in `mach_msg`, and ends the whole process
/// (`mach_msg failed with 268451845`, abort) when that wait is interrupted
/// by a signal: any signal the process handles that happens to be given
/// to that thread. psicl on a terminal handles one, SIGWINCH (the window's
/// size changed), so a psicl that ran wasm itself could end, once in many
/// resizes, with the tty left as it was (seen in `tests/pty_test.py`: a
/// private terminal, a resize). With signal handlers instead, as on every
/// other unix, there is no such thread.
pub fn config() -> wasmtime::Config {
    let mut config = wasmtime::Config::new();
    config.macos_use_mach_ports(false);
    config
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The smallest module a client loads: `memory`, `alloc`, `deliver`,
    /// `schema`, and `contract` if one is given, which answers it.
    fn module(contract: Option<u8>) -> Vec<u8> {
        fn section(id: u8, content: Vec<u8>) -> Vec<u8> {
            let mut out = vec![id, content.len() as u8];
            out.extend(content);
            out
        }
        fn export(name: &str, kind: u8, index: u8) -> Vec<u8> {
            let mut out = vec![name.len() as u8];
            out.extend(name.as_bytes());
            out.extend([kind, index]);
            out
        }
        let functions = 3 + contract.iter().count() as u8;
        let mut wasm = b"\0asm\x01\0\0\0".to_vec();
        // (i32) -> i32, (i32, i32) -> (), () -> i32
        wasm.extend(section(
            1,
            vec![
                3, 0x60, 1, 0x7f, 1, 0x7f, 0x60, 2, 0x7f, 0x7f, 0, 0x60, 0, 1, 0x7f,
            ],
        ));
        wasm.extend(section(
            3,
            [&[functions][..], &[0, 1, 0, 2][..functions as usize]].concat(),
        ));
        wasm.extend(section(5, vec![1, 0, 1]));
        let mut exports = vec![functions + 1];
        exports.extend(export("memory", 2, 0));
        exports.extend(export("alloc", 0, 0));
        exports.extend(export("deliver", 0, 1));
        exports.extend(export("schema", 0, 2));
        if contract.is_some() {
            exports.extend(export("contract", 0, 3));
        }
        wasm.extend(section(7, exports));
        // Each body: no locals; a constant, or nothing; end.
        let mut code = vec![
            functions, 4, 0, 0x41, 0, 0x0b, 2, 0, 0x0b, 4, 0, 0x41, 0, 0x0b,
        ];
        if let Some(contract) = contract {
            code.extend([4, 0, 0x41, contract, 0x0b]);
        }
        wasm.extend(section(10, code));
        wasm
    }

    /// THE CONTRACTS THIS CLIENT RUNS ARE THE LIBRARY'S RANGE ([`CONTRACTS`],
    /// from the library's two constants): a module of either end is run
    /// and says which. One of a contract above the range is refused, when
    /// it is started, as built for a newer client; one of a contract below
    /// it, and one with no `contract` export at all (which is contract 1),
    /// as built for an older contract: each in the words a person reads.
    #[test]
    fn a_module_of_the_librarys_contracts_is_run_and_says_which_and_an_older_or_a_newer_one_is_refused(
    ) {
        let engine = engine().unwrap();
        let start = |contract: Option<u8>| {
            Code::load(&engine, "tiny", &module(contract), None)
                .unwrap()
                .start()
        };
        let (oldest, newest) = (*CONTRACTS.start() as u8, *CONTRACTS.end() as u8);
        assert_eq!(
            (oldest as u32, newest as u32),
            (
                psibase_client_plugin::CONTRACT,
                psibase_client_plugin::CONTRACT_STREAMS
            )
        );
        for declared in [oldest, newest] {
            let running = start(Some(declared)).unwrap();
            assert_eq!(ModuleIo::contract(&running), declared as u32, "{declared}");
        }
        let refused = |contract: Option<u8>| start(contract).err().map(|why| format!("{why}"));
        assert_eq!(
            refused(Some(newest + 1)),
            Some(format!("tiny: {BUILT_FOR_NEWER}"))
        );
        let older = Some(format!("tiny: {BUILT_FOR_OLDER}"));
        assert_eq!(
            [
                refused(None),
                refused(Some(1)),
                refused(Some(2)),
                refused(Some(oldest - 1))
            ],
            [older.clone(), older.clone(), older.clone(), older]
        );
        assert_eq!(contract_refusal(0), Some(BUILT_FOR_OLDER));
    }
}
