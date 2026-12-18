//! The loader of signer modules outside a browser (gofractally/psibase#2554).
//!
//! A key type's signing is one file, `signer.wasm`, published with the
//! type's verify service; the Vault loads it in a browser and this crate
//! loads the same file for the command-line tools. The module's interface
//! is in packages/system/VerifyP384/signer/src/lib.rs.
//!
//! What a module may be, and what it gets:
//! - A plain wasm module with no start function and no import, except the
//!   function `signer.random(ptr, len)`, which fills random bytes when the
//!   module asks. A module with anything else is refused before any of its
//!   code runs.
//! - A fresh instance for every call: nothing a call leaves in memory is
//!   seen by the next. The result is copied out before the instance goes.
//! - At most 16 MiB of memory and a fixed amount of work per call. Running
//!   out of either, like any trap, is a refusal.
//! - No file, no network, no clock, no argument.
//!
//! Before a module is given a real seed it is run against the first entry
//! of the vectors the loader was built or installed with
//! ([`Signer::load`]).
//!
//! Where a module comes from is the caller's matter, under one rule of the
//! design: a key derived from a person's root secret is given only to the
//! module the network's store publishes for the verify service that the
//! account's key record names. A key FILE, which already hands this
//! machine's tools the raw key, may be used with the module that ships
//! with the tools ([`shipped`]).

use std::fmt;
use wasmtime::{
    Caller, Config, Engine, Extern, ExternType, Linker, Module, Store, StoreLimits,
    StoreLimitsBuilder,
};

/// The interface version this loader speaks
pub const VERSION: u32 = 1;
/// A type seed: all a module is given of the user's secret
pub const SEED_SIZE: usize = 64;
/// A transaction id: all a module signs
pub const TXID_SIZE: usize = 32;

/// The most memory an instance may have
const MEMORY_LIMIT: usize = 16 << 20;
/// The work one call may do, in wasmtime's fuel (about one unit for each
/// instruction). A P-384 signature takes about 95 million.
const FUEL: u64 = 4_000_000_000;
/// No public key or proof of any type is near this (ML-DSA-87: 4627 bytes)
const RESULT_LIMIT: u32 = 64 << 10;

const IMPORT_MODULE: &str = "signer";
const IMPORT_RANDOM: &str = "random";
const EXPORTS: [&str; 6] = [
    "alloc",
    "version",
    "public_key",
    "sign",
    "public_key_of_secret",
    "sign_with_secret",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// A file of a module that ships with the tools cannot be read
    Missing(String),
    /// The file is not a signer module this loader runs
    Module(String),
    /// The module answered with a refusal code
    Refused(u32),
    /// The module stopped: a trap, the memory limit or the work limit
    Stopped(String),
    /// The vectors file cannot be read, or the module does not give its
    /// values
    Vectors(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Missing(why) => write!(f, "no signer module: {why}"),
            Error::Module(why) => write!(f, "not a signer module: {why}"),
            Error::Refused(code) => {
                let text = match code {
                    1 => "the seed is not 64 bytes",
                    2 => "the transaction id is not 32 bytes",
                    3 => "this key type cannot make a key from this seed",
                    4 => "a fault inside the module",
                    5 => "the secret is not a private key of this type",
                    _ => "unknown code",
                };
                write!(f, "the signer module refused ({code}: {text})")
            }
            Error::Stopped(why) => write!(f, "the signer module stopped: {why}"),
            Error::Vectors(why) => write!(f, "signer vectors: {why}"),
        }
    }
}

impl std::error::Error for Error {}

fn module_error(e: impl fmt::Display) -> Error {
    Error::Module(e.to_string())
}

fn stopped(e: wasmtime::Error) -> Error {
    Error::Stopped(format!("{:#}", e.root_cause()))
}

fn leb_u32(bytes: &[u8], at: &mut usize) -> Option<u32> {
    let mut value = 0u64;
    for shift in (0..35).step_by(7) {
        let byte = *bytes.get(*at)?;
        *at += 1;
        value |= ((byte & 0x7f) as u64) << shift;
        if byte < 0x80 {
            return u32::try_from(value).ok();
        }
    }
    None
}

/// Whether the (already validated) module has a start section: a function
/// that would run when an instance is made, before any call.
fn has_start(wasm: &[u8]) -> Result<bool, Error> {
    const START: u8 = 8;
    let bad = || Error::Module("the sections cannot be read".into());
    let mut at = 8; // magic and version
    while at < wasm.len() {
        let id = wasm[at];
        at += 1;
        let size = leb_u32(wasm, &mut at).ok_or_else(bad)? as usize;
        if id == START {
            return Ok(true);
        }
        at = at
            .checked_add(size)
            .filter(|end| *end <= wasm.len())
            .ok_or_else(bad)?;
    }
    Ok(false)
}

struct State {
    limits: StoreLimits,
}

/// A signer module that passed the checks on its form. Every call runs in
/// an instance of its own.
pub struct Signer {
    engine: Engine,
    module: Module,
    linker: Linker<State>,
}

impl fmt::Debug for Signer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Signer")
    }
}

#[derive(Clone, Copy)]
enum Entry {
    PublicKey,
    Sign,
    PublicKeyOfSecret,
    SignWithSecret,
}

impl Entry {
    fn name(self) -> &'static str {
        match self {
            Entry::PublicKey => "public_key",
            Entry::Sign => "sign",
            Entry::PublicKeyOfSecret => "public_key_of_secret",
            Entry::SignWithSecret => "sign_with_secret",
        }
    }
}

impl Signer {
    /// The module in `wasm`, after its form is checked and the first entry
    /// of `vectors` (the text of a signer-vectors.json: the vectors the
    /// loader was built or installed with) has run through it: the module makes that entry's public key from
    /// its type seed and its proof over its transaction id, and, where the
    /// entry has a `secret`, the same two from the secret.
    ///
    /// Call this, and not `unchecked`, for a module that will see a seed.
    pub fn load(wasm: &[u8], vectors: &str) -> Result<Signer, Error> {
        let signer = Signer::unchecked(wasm)?;
        let vectors = Vectors::parse(vectors)?;
        let first = vectors
            .entries
            .first()
            .ok_or_else(|| Error::Vectors("the file has no entry".into()))?;
        signer.check(first)?;
        Ok(signer)
    }

    /// The module in `wasm` after the checks on its form only.
    pub fn unchecked(wasm: &[u8]) -> Result<Signer, Error> {
        let mut config = Config::new();
        config.consume_fuel(true);
        // One module with one memory: nothing newer is needed.
        config.wasm_multi_memory(false);
        config.wasm_memory64(false);
        let engine = Engine::new(&config).map_err(module_error)?;
        if !wasm.starts_with(b"\0asm") {
            // (wasmtime would also take the text format)
            return Err(Error::Module("not a wasm binary".into()));
        }
        let module = Module::from_binary(&engine, wasm).map_err(module_error)?;
        if has_start(wasm)? {
            return Err(Error::Module("it has a start function".into()));
        }
        for import in module.imports() {
            let allowed = import.module() == IMPORT_MODULE
                && import.name() == IMPORT_RANDOM
                && matches!(import.ty(), ExternType::Func(_));
            if !allowed {
                return Err(Error::Module(format!(
                    "it imports {}.{}",
                    import.module(),
                    import.name()
                )));
            }
        }
        match module.get_export("memory") {
            Some(ExternType::Memory(_)) => {}
            _ => return Err(Error::Module("it exports no memory".into())),
        }
        for name in EXPORTS {
            match module.get_export(name) {
                Some(ExternType::Func(_)) => {}
                _ => return Err(Error::Module(format!("it does not export {name}"))),
            }
        }
        let mut linker = Linker::new(&engine);
        linker
            .func_wrap(
                IMPORT_MODULE,
                IMPORT_RANDOM,
                |mut caller: Caller<'_, State>, ptr: u32, len: u32| -> wasmtime::Result<()> {
                    let Some(Extern::Memory(memory)) = caller.get_export("memory") else {
                        return Err(wasmtime::Error::msg("no memory"));
                    };
                    let (start, len) = (ptr as usize, len as usize);
                    let Some(area) = memory
                        .data_mut(&mut caller)
                        .get_mut(start..start.saturating_add(len))
                    else {
                        return Err(wasmtime::Error::msg(
                            "random bytes asked for outside the memory",
                        ));
                    };
                    getrandom::getrandom(area)
                        .map_err(|e| wasmtime::Error::msg(format!("no randomness: {e}")))
                },
            )
            .map_err(module_error)?;
        let signer = Signer {
            engine,
            module,
            linker,
        };
        // The types of the import and the exports are found wrong here, and
        // so is a module too large to start.
        let version = signer.version()?;
        if version != VERSION {
            return Err(Error::Module(format!(
                "its interface is version {version}, this loader's is {VERSION}"
            )));
        }
        Ok(signer)
    }

    fn instance(&self) -> Result<(Store<State>, wasmtime::Instance), Error> {
        let limits = StoreLimitsBuilder::new()
            .memory_size(MEMORY_LIMIT)
            .memories(1)
            .tables(1)
            .instances(1)
            .trap_on_grow_failure(true)
            .build();
        let mut store = Store::new(&self.engine, State { limits });
        store.limiter(|state| &mut state.limits);
        store.set_fuel(FUEL).map_err(stopped)?;
        let instance = self
            .linker
            .instantiate(&mut store, &self.module)
            .map_err(module_error)?;
        Ok((store, instance))
    }

    fn version(&self) -> Result<u32, Error> {
        let (mut store, instance) = self.instance()?;
        // Looked up with their types: a module whose functions have other
        // signatures is not a signer module.
        instance
            .get_typed_func::<u32, u32>(&mut store, "alloc")
            .map_err(module_error)?;
        for name in ["public_key", "public_key_of_secret"] {
            instance
                .get_typed_func::<(u32, u32), u64>(&mut store, name)
                .map_err(module_error)?;
        }
        for name in ["sign", "sign_with_secret"] {
            instance
                .get_typed_func::<(u32, u32, u32, u32), u64>(&mut store, name)
                .map_err(module_error)?;
        }
        instance
            .get_typed_func::<(), u32>(&mut store, "version")
            .map_err(module_error)?
            .call(&mut store, ())
            .map_err(stopped)
    }

    /// One call in a fresh instance: `first` (a seed or a secret) and, for
    /// the signing entries, the transaction id.
    fn call(&self, entry: Entry, first: &[u8], txid: Option<&[u8]>) -> Result<Vec<u8>, Error> {
        let (mut store, instance) = self.instance()?;
        let memory = instance
            .get_memory(&mut store, "memory")
            .ok_or_else(|| Error::Module("it exports no memory".into()))?;
        let alloc = instance
            .get_typed_func::<u32, u32>(&mut store, "alloc")
            .map_err(module_error)?;
        let put = |store: &mut Store<State>, bytes: &[u8]| -> Result<(u32, u32), Error> {
            let len = u32::try_from(bytes.len())
                .map_err(|_| Error::Stopped("the input is too long".into()))?;
            let ptr = alloc.call(&mut *store, len).map_err(stopped)?;
            if ptr == 0 && len != 0 {
                return Err(Error::Stopped(
                    "the module has no room for the input".into(),
                ));
            }
            memory
                .write(&mut *store, ptr as usize, bytes)
                .map_err(|_| Error::Stopped("the input was placed outside the memory".into()))?;
            Ok((ptr, len))
        };
        let (first_ptr, first_len) = put(&mut store, first)?;
        let result = match txid {
            None => instance
                .get_typed_func::<(u32, u32), u64>(&mut store, entry.name())
                .map_err(module_error)?
                .call(&mut store, (first_ptr, first_len)),
            Some(txid) => {
                let (txid_ptr, txid_len) = put(&mut store, txid)?;
                instance
                    .get_typed_func::<(u32, u32, u32, u32), u64>(&mut store, entry.name())
                    .map_err(module_error)?
                    .call(&mut store, (first_ptr, first_len, txid_ptr, txid_len))
            }
        }
        .map_err(stopped)?;
        let (ptr, len) = ((result >> 32) as u32, result as u32);
        if ptr == 0 {
            return Err(Error::Refused(len));
        }
        if len > RESULT_LIMIT {
            return Err(Error::Stopped("the result is too long".into()));
        }
        let mut out = vec![0u8; len as usize];
        memory
            .read(&store, ptr as usize, &mut out)
            .map_err(|_| Error::Stopped("the result is outside the memory".into()))?;
        Ok(out)
    }

    /// The public key of a type seed, as a claim carries it.
    pub fn public_key(&self, type_seed: &[u8; SEED_SIZE]) -> Result<Vec<u8>, Error> {
        self.call(Entry::PublicKey, type_seed, None)
    }

    /// The proof of a type seed's key over a transaction id, as the verify
    /// service accepts it.
    pub fn sign(
        &self,
        type_seed: &[u8; SEED_SIZE],
        txid: &[u8; TXID_SIZE],
    ) -> Result<Vec<u8>, Error> {
        self.call(Entry::Sign, type_seed, Some(txid))
    }

    /// The public key of a raw private key of this type (a key file's key,
    /// out of its container).
    pub fn public_key_of_secret(&self, secret: &[u8]) -> Result<Vec<u8>, Error> {
        self.call(Entry::PublicKeyOfSecret, secret, None)
    }

    /// The proof of a raw private key of this type over a transaction id.
    pub fn sign_with_secret(
        &self,
        secret: &[u8],
        txid: &[u8; TXID_SIZE],
    ) -> Result<Vec<u8>, Error> {
        self.call(Entry::SignWithSecret, secret, Some(txid))
    }

    /// Whether the module gives `entry`'s values.
    pub fn check(&self, entry: &Vector) -> Result<(), Error> {
        let wrong = |what: &str| {
            Error::Vectors(format!(
                "the module does not give the {what} of the entry \"{}\"",
                entry.name
            ))
        };
        if self.public_key(&entry.type_seed)? != entry.public_key {
            return Err(wrong("public key"));
        }
        if self.sign(&entry.type_seed, &entry.txid)? != entry.proof {
            return Err(wrong("proof"));
        }
        if let Some(secret) = &entry.secret {
            if self.public_key_of_secret(secret)? != entry.public_key {
                return Err(wrong("public key from the secret"));
            }
            if self.sign_with_secret(secret, &entry.txid)? != entry.proof {
                return Err(wrong("proof from the secret"));
            }
        }
        Ok(())
    }
}

/// The module of the verify service `verifier` that ships with the tools:
/// `signers/<verifier>/signer.wasm` under `data` (the tools' share
/// directory), load-checked against the `signer-vectors.json` beside it,
/// which must name the same verify service. For key files only (see the
/// top of this file).
pub fn shipped(data: &std::path::Path, verifier: &str) -> Result<Signer, Error> {
    let directory = data.join("signers").join(verifier);
    let read = |name: &str| {
        let path = directory.join(name);
        std::fs::read(&path).map_err(|e| Error::Missing(format!("{}: {e}", path.display())))
    };
    let wasm = read("signer.wasm")?;
    let vectors = String::from_utf8(read("signer-vectors.json")?)
        .map_err(|_| Error::Vectors("not text".into()))?;
    let named = Vectors::parse(&vectors)?.verifier;
    if named != verifier {
        return Err(Error::Vectors(format!(
            "the file in {} is of {named}, not of {verifier}",
            directory.display()
        )));
    }
    Signer::load(&wasm, &vectors)
}

/// One entry of a signer-vectors.json
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Vector {
    pub name: String,
    pub type_seed: [u8; SEED_SIZE],
    /// The raw private key the seed gives, where the file states it
    pub secret: Option<Vec<u8>>,
    pub public_key: Vec<u8>,
    pub txid: [u8; TXID_SIZE],
    pub proof: Vec<u8>,
}

/// A signer-vectors.json: the vectors the loader was built or installed
/// with, which a signer module is checked against
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Vectors {
    /// The verify service the module signs for
    pub verifier: String,
    pub entries: Vec<Vector>,
}

fn unhex(text: &str) -> Option<Vec<u8>> {
    if text.len() % 2 != 0 || !text.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    (0..text.len() / 2)
        .map(|i| u8::from_str_radix(&text[2 * i..2 * i + 2], 16).ok())
        .collect()
}

impl Vectors {
    pub fn parse(text: &str) -> Result<Vectors, Error> {
        let bad = |why: String| Error::Vectors(why);
        let doc: serde_json::Value =
            serde_json::from_str(text).map_err(|e| bad(format!("not JSON: {e}")))?;
        if doc["version"] != VERSION {
            return Err(bad(format!("version is not {VERSION}")));
        }
        let verifier = doc["verifier"]
            .as_str()
            .ok_or_else(|| bad("no verifier".into()))?
            .to_string();
        let list = doc["vectors"]
            .as_array()
            .ok_or_else(|| bad("no vectors".into()))?;
        let mut entries = Vec::new();
        for (index, item) in list.iter().enumerate() {
            let field = |name: &str| -> Result<Vec<u8>, Error> {
                item[name]
                    .as_str()
                    .and_then(unhex)
                    .ok_or_else(|| bad(format!("entry {index}: {name} is not hexadecimal")))
            };
            let sized = |name: &str, size: usize| -> Result<Vec<u8>, Error> {
                let bytes = field(name)?;
                if bytes.len() != size {
                    return Err(bad(format!("entry {index}: {name} is not {size} bytes")));
                }
                Ok(bytes)
            };
            entries.push(Vector {
                name: item["name"].as_str().unwrap_or_default().to_string(),
                type_seed: sized("typeSeed", SEED_SIZE)?.try_into().unwrap(),
                secret: match &item["secret"] {
                    serde_json::Value::Null => None,
                    _ => Some(field("secret")?),
                },
                public_key: field("publicKey")?,
                txid: sized("txid", TXID_SIZE)?.try_into().unwrap(),
                proof: field("proof")?,
            });
        }
        Ok(Vectors { verifier, entries })
    }
}
