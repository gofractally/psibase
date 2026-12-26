//! What the differential test cannot show, because the C++ reference does
//! not expose it or because it is this crate's own: how fast an interrupter
//! works, the module cache and the artifact store, the engine without a pool
//! taking over from the pooled one, a host error keeping its type, and the
//! enumeration of exports.

use psizam::admission::{admit_with, Scope, VmOptions};
use psizam::engine::testing::Double;
use psizam::engine::{
    artifact_key, host_imports, ArtifactCache, ArtifactStore, CallError, CodeKey, EngineHandle,
    EngineOptions, EntryPoint, FloatProfile, Host, HostContext, HostError, HostResult,
    InstanceLimits, ModuleCache, ObtainError, Ptr, Runtime, Runtimes, Span, TrapKind, Value,
};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

fn corpus(module: &str) -> Vec<u8> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/corpus")
        .join(module);
    wat::parse_file(&path).unwrap_or_else(|e| panic!("{module}: {e}"))
}

fn costs(wasm: &[u8]) -> Vec<u32> {
    admit_with(wasm, &VmOptions::default(), 0, Scope::Module)
        .unwrap()
        .costs
}

fn limits() -> InstanceLimits {
    InstanceLimits::of(&VmOptions::default())
}

fn engine_variants() -> Vec<EngineOptions> {
    let mut variants = Vec::new();
    for profile in [FloatProfile::Strict, FloatProfile::Performance] {
        for debug in [false, true] {
            variants.push(EngineOptions::unpooled(profile, debug));
            variants.push(EngineOptions::pooled(profile, debug, 4));
        }
    }
    variants
}

/// T04 (c): an infinite loop is stopped within 50 ms of firing the
/// interrupter, on every engine variant. The best of three attempts is what
/// is held to the bound, so that a busy machine does not fail the test; the
/// worst is printed.
#[test]
fn an_interrupter_stops_a_loop_within_50_ms_on_every_engine_variant() {
    let wasm = corpus("loops.wat");
    let costs = costs(&wasm);
    let mut worst = Duration::ZERO;
    for options in engine_variants() {
        let runtime = Runtime::<()>::new(options, &[]).unwrap();
        let module = runtime
            .engine()
            .compile_metered(&wasm, &costs, None)
            .unwrap();
        for export in ["spin", "spin_counting", "spin_calling"] {
            let mut best = Duration::MAX;
            for _ in 0..3 {
                let mut instance = runtime.instantiate(&module, (), limits()).unwrap();
                instance.init_without_start(1 << 20).unwrap();
                let interrupter = instance.interrupter();
                let fired = Arc::new(Mutex::new(None));
                let timer = {
                    let fired = fired.clone();
                    std::thread::spawn(move || {
                        std::thread::sleep(Duration::from_millis(20));
                        *fired.lock().unwrap() = Some(Instant::now());
                        interrupter.fire();
                    })
                };
                let result = instance.call_dynamic(export, &[]);
                let returned = Instant::now();
                timer.join().unwrap();
                let fired = fired.lock().unwrap().unwrap();
                assert_eq!(
                    result.unwrap_err().trap_kind(),
                    Some(TrapKind::Interrupt),
                    "{export} on {options:?}"
                );
                let took = returned.saturating_duration_since(fired);
                best = best.min(took);
                worst = worst.max(took);
            }
            assert!(
                best < Duration::from_millis(50),
                "{export} on {options:?}: stopped {best:?} after the interrupter fired"
            );
        }
    }
    println!("slowest stop after firing, of all attempts: {worst:?}");
}

/// Every tick of an engine reaches every store of that engine. Only the
/// store whose interrupter fired stops; and one that is told while it is
/// answering another store's tick still stops (gofractally/psibase#2263).
#[test]
fn an_interrupter_stops_its_own_store_and_no_other() {
    let wasm = corpus("loops.wat");
    let costs = costs(&wasm);
    let runtime =
        Runtime::<()>::new(EngineOptions::unpooled(FloatProfile::Strict, false), &[]).unwrap();
    let module = runtime
        .engine()
        .compile_metered(&wasm, &costs, None)
        .unwrap();
    for round in 0..20 {
        let handles = Mutex::new(Vec::new());
        std::thread::scope(|scope| {
            let mut spinners = Vec::new();
            for _ in 0..3 {
                spinners.push(scope.spawn(|| {
                    let mut instance = runtime.instantiate(&module, (), limits()).unwrap();
                    instance.init_without_start(1 << 20).unwrap();
                    handles.lock().unwrap().push(instance.interrupter());
                    instance.call_dynamic("spin", &[])
                }));
            }
            // A store that is never told to stop finishes its work while the
            // others are being stopped around it.
            let finite = scope.spawn(|| {
                let mut instance = runtime.instantiate(&module, (), limits()).unwrap();
                instance.init_without_start(1 << 20).unwrap();
                instance.call_dynamic("count", &[Value::I64(3_000_000)])
            });
            while handles.lock().unwrap().len() < 3 {
                std::thread::sleep(Duration::from_millis(1));
            }
            std::thread::sleep(Duration::from_millis(2));
            // One after another, as close together as they come.
            let interrupters: Vec<_> = handles.lock().unwrap().clone();
            for interrupter in &interrupters {
                interrupter.fire();
            }
            for spinner in spinners {
                let result = spinner.join().unwrap();
                assert_eq!(
                    result.unwrap_err().trap_kind(),
                    Some(TrapKind::Interrupt),
                    "round {round}"
                );
            }
            assert_eq!(
                finite.join().unwrap().unwrap(),
                [Value::I64(3_000_000)],
                "round {round}"
            );
        });
    }
}

#[test]
fn the_host_function_table_is_the_admission_table() {
    let imports = host_imports::<Double>().unwrap();
    // (32 and 9, the two lists of `doc/consensus/host-api.json` in its
    // order: the chain's end with `sha256`, the three of index requests
    // and `getSequence`; the node-local ones end with `vault`)
    assert_eq!(imports.len(), 41);
    assert_eq!(imports.iter().filter(|i| !i.local).count(), 32);
    let names: Vec<&str> = imports.iter().map(|i| i.name).collect();
    assert_eq!(names[0], "getResult");
    assert_eq!(names[18], "kvGetStorageUsage");
    assert_eq!(names[26], "emitEvent");
    assert_eq!(names[27], "sha256");
    assert_eq!(names[30], "indexGasStated");
    assert_eq!(names[31], "getSequence");
    assert_eq!(names[32], "fileAppend");
    assert_eq!(names[39], "eventsWait");
    let call = imports.iter().find(|i| i.name == "call").unwrap();
    assert_eq!(
        (call.params, call.results),
        (
            &[0x7e, 0x7e, 0x7e, 0x7f, 0x7f, 0x7e, 0x7f, 0x7f][..],
            &[0x7e][..]
        )
    );
    let file_read = imports.iter().find(|i| i.name == "fileRead").unwrap();
    assert_eq!(file_read.params, &[0x7f, 0x7f, 0x7e, 0x7f, 0x7f]);
}

/// The compiled module lists every export the binary declares, in order
/// (compared with `wasmparser`'s reading of the export section), for every
/// module of the corpus the engine compiles, and for the service modules of
/// a build tree if `PSINODE_VM_MODULES` names one.
#[test]
fn exports_are_enumerated() {
    let mut modules: Vec<(String, Vec<u8>, Scope)> = Vec::new();
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/corpus");
    for entry in std::fs::read_dir(dir).unwrap().flatten() {
        let path = entry.path();
        if path.extension().is_some_and(|e| e == "wat") {
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            modules.push((name, wat::parse_file(&path).unwrap(), Scope::Module));
        }
    }
    if let Ok(dirs) = std::env::var("PSINODE_VM_MODULES") {
        for dir in dirs.split(':').filter(|d| !d.is_empty()) {
            for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
                let path = entry.path();
                if path.extension().is_some_and(|e| e == "wasm") {
                    let name = path.file_name().unwrap().to_string_lossy().into_owned();
                    modules.push((name, std::fs::read(&path).unwrap(), Scope::DebugChain));
                }
            }
        }
    }
    // In CI the service modules of the C++ build are part of this test.
    if std::env::var_os("PSINODE_REQUIRE").is_some_and(|v| v == "1") {
        assert!(
            modules.iter().any(|(_, _, scope)| matches!(scope, Scope::DebugChain)),
            "PSINODE_REQUIRE=1: no service module; PSINODE_VM_MODULES must name the C++ build directory (its *.wasm): {:?}",
            std::env::var_os("PSINODE_VM_MODULES")
        );
    }
    let options = VmOptions {
        max_table_elements: 100_000,
        ..VmOptions::default()
    };
    let engine = EngineHandle::new(EngineOptions::unpooled(FloatProfile::Strict, false)).unwrap();
    let (mut compiled, mut exports, mut entry_points) = (0, 0, 0);
    for (name, wasm, scope) in &modules {
        let Ok(admitted) = admit_with(wasm, &options, 0, *scope) else {
            continue;
        };
        let Ok(module) = engine.compile_metered(wasm, &admitted.costs, None) else {
            continue;
        };
        compiled += 1;
        let mut declared = Vec::new();
        for payload in wasmparser::Parser::new(0).parse_all(wasm) {
            if let wasmparser::Payload::ExportSection(section) = payload.unwrap() {
                for export in section {
                    declared.push(export.unwrap().name.to_string());
                }
            }
        }
        let listed: Vec<String> = module.exports().into_iter().map(|(name, _)| name).collect();
        assert_eq!(listed, declared, "{name}");
        exports += listed.len();
        // The entry points the engine found are the ones admission found.
        for (entry, index) in [
            (EntryPoint::Start, admitted.entry_points.start),
            (EntryPoint::Called, admitted.entry_points.called),
            (EntryPoint::Serve, admitted.entry_points.serve),
            (
                EntryPoint::ProcessTransaction,
                admitted.entry_points.process_transaction,
            ),
        ] {
            if *scope != Scope::Module {
                assert_eq!(module.has_entry(entry), index.is_some(), "{name}");
                entry_points += usize::from(index.is_some());
            }
        }
    }
    println!(
        "{compiled} modules compiled, {exports} exports, {entry_points} entry points of services"
    );
    assert!(compiled >= 10);
}

fn key_of(wasm: &[u8], options: &VmOptions, vm_version: u8) -> CodeKey {
    // The node's key is the SHA-256 of the code; any 32 bytes do here.
    let mut hash = [0u8; 32];
    for (i, byte) in wasm.iter().enumerate() {
        hash[i % 32] = hash[i % 32].wrapping_mul(31).wrapping_add(*byte);
    }
    CodeKey::new(hash, options, vm_version)
}

fn no_code() -> Result<Vec<u8>, String> {
    Err("the code was not needed".into())
}

#[test]
fn the_module_cache_admits_compiles_keeps_and_evicts() {
    let runtimes = Runtimes::new(false, 4, &host_imports::<Double>().unwrap()).unwrap();
    let cache = ModuleCache::new(&runtimes, 2, None);
    let options = VmOptions::default();
    let host = corpus("host.wat");
    let host_start = corpus("host-start.wat");
    let plain = corpus("traps.wat");

    let key = key_of(&host, &options, 0);
    assert!(cache.get(&key).is_none());
    let compiled = cache
        .obtain(
            &key,
            &options,
            Scope::Local,
            || Ok::<_, String>(host.clone()),
            None,
        )
        .unwrap();
    assert!(!compiled.poolless);
    // obtain does not add; the caller does.
    assert!(!cache.contains(&key));
    cache.add(&key, &compiled);
    assert!(cache.contains(&key));
    assert_eq!(cache.stats().compiled, 1);

    // The same bytes under another version, or other limits, are other code.
    let performance = key_of(&host, &options, 1);
    assert!(cache.get(&performance).is_none());
    let mut smaller = options.clone();
    smaller.max_pages = 16;
    assert_ne!(key, key_of(&host, &smaller, 0));

    // A version this node does not know is not compiled. (Version 2 is
    // version 1 with tail calls: tests/tail_calls.rs.)
    let unknown = key_of(&host, &options, 3);
    assert!(matches!(
        cache.obtain(&unknown, &options, Scope::Local, no_code, None),
        Err(ObtainError::UnsupportedVersion)
    ));

    // Not a service: refused by admission, before the compiler sees it.
    let plain_key = key_of(&plain, &options, 0);
    match cache.obtain(
        &plain_key,
        &options,
        Scope::Local,
        || Ok::<_, String>(plain.clone()),
        None,
    ) {
        Err(ObtainError::Refused(refusal)) => {
            assert_eq!(
                refusal.stage,
                psizam::admission::Stage::Service,
                "{}",
                refusal.reason
            )
        }
        _ => panic!("a module without entry points was not refused"),
    }
    cache.record_refused(&plain_key);
    assert!(cache.refused(&plain_key));

    // Limits under which the code is no longer admitted: refused again.
    let mut tiny = options.clone();
    tiny.max_function_section_elements = 2;
    assert!(matches!(
        cache.obtain(
            &key_of(&host, &tiny, 0),
            &tiny,
            Scope::Local,
            || Ok::<_, String>(host.clone()),
            None
        ),
        Err(ObtainError::Refused(_))
    ));

    // Least recently used goes first.
    let second = key_of(&host_start, &options, 0);
    let compiled_second = cache
        .obtain(
            &second,
            &options,
            Scope::DebugChain,
            || Ok::<_, String>(host_start.clone()),
            None,
        )
        .unwrap();
    cache.add(&second, &compiled_second);
    assert!(cache.get(&key).is_some());
    let third = cache
        .obtain(
            &performance,
            &options,
            Scope::DebugChain,
            || Ok::<_, String>(host.clone()),
            None,
        )
        .unwrap();
    cache.add(&performance, &third);
    assert!(cache.contains(&key));
    assert!(!cache.contains(&second));
    assert!(cache.contains(&performance));

    // An instance from the cache runs.
    let mut instance = cache
        .instantiate(&key, &compiled, Double::default, limits())
        .unwrap();
    instance.init(1 << 20, 7).unwrap();
    instance
        .run(1 << 20, |i| i.enter(EntryPoint::Called, &[13, 0, 0, 0, 0]))
        .unwrap();
    assert_eq!(instance.host().retval, 7u64.to_le_bytes());
}

#[test]
fn what_the_pool_cannot_hold_runs_on_the_engine_without_one() {
    // One slot, so that a second live instance cannot come from the pool.
    let runtimes = Runtimes::new(false, 1, &host_imports::<Double>().unwrap()).unwrap();
    let cache = ModuleCache::new(&runtimes, 8, None);
    let options = VmOptions::default();
    let wasm = corpus("host.wat");
    let key = key_of(&wasm, &options, 0);
    let compiled = cache
        .obtain(
            &key,
            &options,
            Scope::DebugChain,
            || Ok::<_, String>(wasm.clone()),
            None,
        )
        .unwrap();
    cache.add(&key, &compiled);
    let mut instances = Vec::new();
    for service in 1..=3u64 {
        let mut instance = cache
            .instantiate(&key, &compiled, Double::default, limits())
            .unwrap();
        instance.init(1 << 20, service).unwrap();
        instances.push(instance);
    }
    for (index, instance) in instances.iter_mut().enumerate() {
        instance
            .run(1 << 20, |i| i.enter(EntryPoint::Called, &[13, 0, 0, 0, 0]))
            .unwrap();
        assert_eq!(instance.host().retval, (index as u64 + 1).to_le_bytes());
    }
    // Directly, the pooled engine refuses the second instance without
    // running anything.
    let pooled = runtimes.pooled(0).unwrap();
    match pooled.instantiate(&compiled.module, Double::default(), limits()) {
        Err(CallError::Instantiation(_)) => {}
        Err(other) => panic!("not an instantiation error: {other:?}"),
        Ok(_) => panic!("the pool had one slot, and it was taken"),
    }
    drop(instances);

    // A module that fits no slot at all belongs to the engine without a
    // pool from the start (gofractally/psibase#2272).
    let mut large = options.clone();
    large.max_table_elements = 100_000;
    let big = corpus("big-table.wat");
    let cache = ModuleCache::new(&runtimes, 8, None);
    let key = key_of(&big, &large, 0);
    let compiled = cache
        .obtain(
            &key,
            &large,
            Scope::Module,
            || Ok::<_, String>(big.clone()),
            None,
        )
        .unwrap();
    assert!(compiled.poolless);
    assert_eq!(cache.stats().compiled_poolless, 1);
    let mut instance = cache
        .instantiate(&key, &compiled, Double::default, InstanceLimits::of(&large))
        .unwrap();
    instance.init_without_start(1 << 20).unwrap();
    assert_eq!(
        instance.call_dynamic("size", &[]).unwrap(),
        [Value::I32(70000)]
    );
    drop(instance);

    // So does a module that declares psizam's memory16 profile: the pool
    // has no slot of that shape.
    let sixteen = corpus("host-memory16.wat");
    let key = key_of(&sixteen, &options, 1);
    let compiled = cache
        .obtain(
            &key,
            &options,
            Scope::DebugChain,
            || Ok::<_, String>(sixteen.clone()),
            None,
        )
        .unwrap();
    assert!(compiled.poolless);
    let mut instance = cache
        .instantiate(&key, &compiled, Double::default, limits())
        .unwrap();
    instance.init(1 << 20, 1).unwrap();
    instance
        .run(1 << 20, |i| i.enter(EntryPoint::Called, &[1, 0, 0, 0, 0]))
        .unwrap();
    assert_eq!(instance.host().console, b"sixteen");
}

#[derive(Default)]
struct MemoryStore(Mutex<BTreeMap<[u8; 32], Vec<u8>>>);

struct Shared(Arc<MemoryStore>);

impl ArtifactStore for Shared {
    fn read(&self, key: &[u8; 32]) -> Option<Vec<u8>> {
        self.0 .0.lock().unwrap().get(key).cloned()
    }
    fn write(&self, key: &[u8; 32], record: &[u8]) {
        self.0 .0.lock().unwrap().insert(*key, record.to_vec());
    }
    fn erase(&self, key: &[u8; 32]) {
        self.0 .0.lock().unwrap().remove(key);
    }
}

#[test]
fn artifacts_are_stored_loaded_and_discarded_when_damaged() {
    let runtimes = Runtimes::new(false, 4, &host_imports::<Double>().unwrap()).unwrap();
    let store = Arc::new(MemoryStore::default());
    let options = VmOptions::default();
    let wasm = corpus("host.wat");
    let key = key_of(&wasm, &options, 0);

    let cache = ModuleCache::new(
        &runtimes,
        8,
        Some(ArtifactCache::new(Box::new(Shared(store.clone())))),
    );
    cache
        .obtain(
            &key,
            &options,
            Scope::DebugChain,
            || Ok::<_, String>(wasm.clone()),
            None,
        )
        .unwrap();
    assert_eq!((cache.stats().compiled, cache.stats().loaded), (1, 0));
    assert_eq!(store.0.lock().unwrap().len(), 1);

    // A second cache over the same store loads it: the code is not asked for.
    let cache = ModuleCache::new(
        &runtimes,
        8,
        Some(ArtifactCache::new(Box::new(Shared(store.clone())))),
    );
    let loaded = cache
        .obtain(&key, &options, Scope::DebugChain, no_code, None)
        .unwrap();
    assert_eq!((cache.stats().compiled, cache.stats().loaded), (0, 1));
    let mut instance = cache
        .instantiate(&key, &loaded, Double::default, limits())
        .unwrap();
    instance.init(1 << 20, 9).unwrap();
    instance
        .run(1 << 20, |i| i.enter(EntryPoint::Called, &[1, 0, 0, 0, 0]))
        .unwrap();
    assert_eq!(instance.host().console, b"hello");
    drop(instance);

    // Another profile, other limits, another service: other keys.
    let stored: [u8; 32] = *store.0.lock().unwrap().keys().next().unwrap();
    let strict = EngineOptions::pooled(FloatProfile::Strict, false, 4);
    assert_eq!(artifact_key(&key, &strict), stored);
    assert_ne!(
        artifact_key(
            &key,
            &EngineOptions::pooled(FloatProfile::Performance, false, 4)
        ),
        stored
    );
    assert_ne!(
        artifact_key(&key, &EngineOptions::pooled(FloatProfile::Strict, true, 4)),
        stored
    );
    assert_ne!(artifact_key(&key_of(&wasm, &options, 1), &strict), stored);
    let mut other = options.clone();
    other.max_stack_bytes = 4096;
    assert_ne!(artifact_key(&key_of(&wasm, &other, 0), &strict), stored);

    // One flipped bit: discarded, erased, compiled again.
    store.0.lock().unwrap().get_mut(&stored).unwrap()[100] ^= 1;
    let cache = ModuleCache::new(
        &runtimes,
        8,
        Some(ArtifactCache::new(Box::new(Shared(store.clone())))),
    );
    assert!(matches!(
        cache.obtain(&key, &options, Scope::DebugChain, no_code, None),
        Err(ObtainError::Code(_))
    ));
    assert_eq!(cache.stats().discarded, 1);
    assert!(store.0.lock().unwrap().is_empty());

    // A record moved under another key is not that key's artifact.
    let artifacts = ArtifactCache::new(Box::new(Shared(store.clone())));
    artifacts.store(&[1; 32], b"artifact");
    assert_eq!(artifacts.load(&[1; 32]).unwrap(), b"artifact");
    let record = store.0.lock().unwrap()[&[1; 32]].clone();
    store.0.lock().unwrap().insert([2; 32], record);
    assert!(artifacts.load(&[2; 32]).is_none());
    assert_eq!(artifacts.discarded(), 1);

    // The directory store.
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("psinode-vm-artifacts-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let artifacts = ArtifactCache::in_directory(&dir);
    assert!(artifacts.load(&[3; 32]).is_none());
    artifacts.store(&[3; 32], b"on disk");
    assert_eq!(artifacts.load(&[3; 32]).unwrap(), b"on disk");
    artifacts.remove(&[3; 32]);
    assert!(artifacts.load(&[3; 32]).is_none());

    // The directory is this user's alone and so is each record: the C++
    // node, which shares the directory, takes nothing else.
    use std::os::unix::fs::PermissionsExt;
    let mode =
        |path: &std::path::Path| std::fs::metadata(path).unwrap().permissions().mode() & 0o7777;
    let set = |path: &std::path::Path, mode: u32| {
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap()
    };
    artifacts.store(&[4; 32], b"private");
    let record = dir.join("04".repeat(32));
    assert_eq!(mode(&dir), 0o700);
    assert_eq!(mode(&record), 0o600);
    // A record of an earlier build (0644: nobody else could write it) is
    // taken and given the mode
    set(&record, 0o644);
    assert_eq!(artifacts.load(&[4; 32]).unwrap(), b"private");
    assert_eq!(mode(&record), 0o600);
    // One that others can write is not executed: it is erased
    set(&record, 0o666);
    assert!(artifacts.load(&[4; 32]).is_none());
    assert!(!record.exists());
    // Nor is a link followed
    artifacts.store(&[5; 32], b"elsewhere");
    std::os::unix::fs::symlink(dir.join("05".repeat(32)), dir.join("06".repeat(32))).unwrap();
    assert!(artifacts.load(&[6; 32]).is_none());

    // A directory of an earlier build (0755) is given the mode; one that
    // others can write is not used at all, to read or to write
    set(&dir, 0o755);
    let artifacts = ArtifactCache::in_directory(&dir);
    assert_eq!(artifacts.load(&[5; 32]).unwrap(), b"elsewhere");
    assert_eq!(mode(&dir), 0o700);
    set(&dir, 0o777);
    let artifacts = ArtifactCache::in_directory(&dir);
    assert!(artifacts.load(&[5; 32]).is_none());
    artifacts.store(&[7; 32], b"not written");
    assert!(!dir.join("07".repeat(32)).exists());
    assert_eq!(mode(&dir), 0o777);
    let _ = std::fs::remove_dir_all(&dir);
}

// A host whose errors have a type of their own, as the node's will.
#[derive(Debug, PartialEq)]
enum NodeError {
    Timeout,
    ServiceAbort(String),
}
impl std::fmt::Display for NodeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{self:?}")
    }
}
impl std::error::Error for NodeError {}

#[derive(Default)]
struct Typed {
    depth: u32,
    deepest_in_wasm_call: bool,
}

macro_rules! refuse {
    ($( $rust:ident ( $($arg:ident : $ty:ty),* ) -> $ret:ty; )*) => {
        $( fn $rust(_: &mut HostContext<'_, Self>, $($arg: $ty),*) -> HostResult<$ret> {
            $( let _ = $arg; )*
            Err(HostError::new(NodeError::Timeout))
        } )*
    };
}

impl Host for Typed {
    fn abort_message(cx: &mut HostContext<'_, Self>, text: Span) -> HostResult<()> {
        let message = String::from_utf8_lossy(cx.memory().slice(text)?).into_owned();
        Err(HostError::new(NodeError::ServiceAbort(message)))
    }

    // Re-enters the calling instance with operation 4 (abortMessage): the
    // failure of the nested call is the failure of this one, unchanged.
    #[allow(clippy::too_many_arguments)]
    fn call(
        cx: &mut HostContext<'_, Self>,
        _sender: u64,
        _service: u64,
        _method: u64,
        _args: Span,
        _flags: u64,
        _dest: u32,
        _dest_size: i32,
    ) -> HostResult<i64> {
        cx.host_mut().depth += 1;
        cx.host_mut().deepest_in_wasm_call = psizam::engine::in_wasm_call();
        let stack = cx.stack_remaining();
        cx.run(stack, |cx| cx.enter(EntryPoint::Called, &[4, 0, 0, 0, 0]))?;
        Ok(0)
    }

    refuse! {
        get_result(dest: u32, dest_size: i32, offset: u32) -> i64;
        write_console(text: Span) -> ();
        clock_time_get(id: u32, time: Ptr<u64>) -> i32;
        get_random(dest: Span) -> ();
        set_max_cpu_time(nanoseconds: u64) -> ();
        set_retval(data: Span) -> ();
        kv_open(db: u32, prefix: Span, mode: u32) -> u32;
        kv_open_at(handle: u32, prefix: Span, mode: u32) -> u32;
        kv_close(handle: u32) -> ();
        export_handles(data: Span) -> ();
        import_handles(dest: u32, dest_size: i32) -> i64;
        kv_put(handle: u32, key: Span, value: Span, flags: u32) -> i64;
        kv_remove(handle: u32, key: Span) -> ();
        kv_remove_range(handle: u32, lower: Span, upper: Span, flags: u32, max_rows: u32) -> i64;
        kv_get(handle: u32, key: Span, dest: u32, dest_size: i32, offset: u32) -> i64;
        kv_scan(handle: u32, lower: Span, upper: Span, flags: u32, dest: u32, dest_size: i32, max_rows: u32, max_value: u32) -> i64;
        kv_get_storage_usage(dest: u32, dest_size: i32) -> i64;
        checkout_subjective() -> ();
        commit_subjective() -> bool;
        abort_subjective() -> ();
        socket_open(args: Span) -> i32;
        socket_send(fd: i32, message: Span, flags: u32) -> i32;
        socket_set_flags(fd: i32, mask: u32, value: u32) -> i32;
        read_file(path: Span, dest: u32, dest_size: i32) -> i64;
        emit_event(kind: u32, event: Span) -> ();
        file_append(name: Span, data: Span) -> i32;
        file_commit(pending: Span, name: Span) -> i32;
        file_remove(name: Span, pending: u32) -> i32;
        file_size(name: Span, pending: u32) -> i64;
        file_read(name: Span, offset: u64, dest: u32, dest_size: i32) -> i64;
        socket_subscribe(fd: i32, subscription: Span) -> i32;
        events_region(region: Span) -> u32;
        events_wait(region: Span, consumed: u32) -> u32;
        vault(request: Span) -> u32;
        index_event(gas: u64, thread: u32, service: u64, key: Span, value: Span, flags: u32) -> u32;
        index_set_root(root: Span) -> ();
        index_gas_stated() -> u64;
        get_sequence() -> u64;
        sha256(data: Span, out: Ptr<[u8; 32]>) -> ();
    }
}

#[test]
fn a_host_error_arrives_with_its_type_through_nested_calls() {
    let wasm = corpus("host.wat");
    let admitted = admit_with(&wasm, &VmOptions::default(), 0, Scope::DebugChain).unwrap();
    let runtime = Runtime::new(
        EngineOptions::unpooled(FloatProfile::Strict, false),
        &host_imports::<Typed>().unwrap(),
    )
    .unwrap();
    let module = runtime
        .engine()
        .compile_metered(&wasm, &admitted.costs, None)
        .unwrap();
    let mut instance = runtime
        .instantiate(&module, Typed::default(), limits())
        .unwrap();
    assert!(!psizam::engine::in_wasm_call());
    instance.init(1 << 20, 1).unwrap();

    // Directly: operation 4 aborts.
    let error = instance
        .enter(EntryPoint::Called, &[4, 0, 0, 0, 0])
        .unwrap_err();
    let CallError::Host(host) = error else {
        panic!("not a host error: {error:?}");
    };
    assert_eq!(
        host.downcast_ref::<NodeError>(),
        Some(&NodeError::ServiceAbort("abort!".into()))
    );

    // Through a nested call: operation 9 calls `call`, which re-enters with
    // operation 4. Wasm, host, wasm, host; the same error comes out.
    let error = instance
        .enter(EntryPoint::Called, &[9, 1, 0, 0, 0])
        .unwrap_err();
    let CallError::Host(host) = error else {
        panic!("not a host error: {error:?}");
    };
    assert_eq!(
        host.downcast::<NodeError>().unwrap(),
        NodeError::ServiceAbort("abort!".into())
    );
    assert_eq!(instance.host().depth, 1);
    assert!(instance.host().deepest_in_wasm_call);

    // Another type, from a function that only fails.
    let error = instance
        .enter(EntryPoint::Called, &[1, 0, 0, 0, 0])
        .unwrap_err();
    let CallError::Host(host) = error else {
        panic!("not a host error: {error:?}");
    };
    assert_eq!(host.downcast_ref::<NodeError>(), Some(&NodeError::Timeout));

    // A trap below a host function is still a trap at the top: operation 19
    // is `unreachable`; nothing wraps it.
    let error = instance
        .enter(EntryPoint::Called, &[19, 0, 0, 0, 0])
        .unwrap_err();
    assert_eq!(error.trap_kind(), Some(TrapKind::Unreachable));
    assert!(!psizam::engine::in_wasm_call());
}

/// Nothing is reset between the actions an instance runs; a new instance of
/// the same module starts from the module's initial state.
#[test]
fn an_instance_keeps_its_state_between_calls_and_a_new_one_starts_fresh() {
    let wasm = corpus("traps.wat");
    let costs = costs(&wasm);
    let runtime =
        Runtime::<()>::new(EngineOptions::pooled(FloatProfile::Strict, false, 2), &[]).unwrap();
    let module = runtime
        .engine()
        .compile_metered(&wasm, &costs, None)
        .unwrap();
    for _ in 0..3 {
        // The slot of the pool is reused: its memory must come back clean.
        let mut instance = runtime.instantiate(&module, (), limits()).unwrap();
        instance.init_without_start(1 << 20).unwrap();
        assert_eq!(instance.call_dynamic("peek", &[]).unwrap(), [Value::I32(0)]);
        assert_eq!(
            instance.call_dynamic("count", &[]).unwrap(),
            [Value::I32(0)]
        );
        let trapped = instance.call_dynamic("store_then_trap", &[Value::I32(99)]);
        assert_eq!(
            trapped.unwrap_err().trap_kind(),
            Some(TrapKind::Unreachable)
        );
        // What the failed call wrote is still there: undoing a failed
        // action is the database's business, not the engine's.
        assert_eq!(
            instance.call_dynamic("peek", &[]).unwrap(),
            [Value::I32(99)]
        );
        assert_eq!(
            instance.call_dynamic("count", &[]).unwrap(),
            [Value::I32(1)]
        );
        assert_eq!(instance.memory()[16], 99);
        // The budget is as it was set, whatever the calls did.
        assert_eq!(instance.stack_remaining(), 1 << 20);
        instance.run(4096, |i| {
            assert_eq!(i.stack_remaining(), 4096);
            i.call_dynamic("count", &[]).unwrap();
            assert_eq!(i.stack_remaining(), 4096);
        });
        assert_eq!(instance.stack_remaining(), 1 << 20);
    }
}

#[test]
fn compiling_can_be_cancelled_and_the_costs_must_fit() {
    let wasm = corpus("simd.wat");
    let costs = costs(&wasm);
    let engine = EngineHandle::new(EngineOptions::unpooled(FloatProfile::Strict, false)).unwrap();
    let cancel = psizam::engine::CompileCancel::new();
    cancel.cancel();
    assert_eq!(
        engine.compile_metered(&wasm, &costs, Some(&cancel)).err(),
        Some(psizam::engine::CompileError::Cancelled)
    );
    // A handle that is never set changes nothing.
    let cancel = psizam::engine::CompileCancel::new();
    engine
        .compile_metered(&wasm, &costs, Some(&cancel))
        .unwrap();
    // One cost too few.
    let error = engine
        .compile_metered(&wasm, &costs[1..], None)
        .err()
        .unwrap();
    assert!(
        error.to_string().starts_with("stack accounting: "),
        "{error}"
    );
}

/// What putting a service back to its initial state costs today: a new
/// instance from the pool, in the slot the old one left
/// (`cargo test -r -p psizam --features engine --test engine measure_a_new_instance -- --ignored --nocapture`).
/// For a module that touched a few bytes and one that touched 1 MiB, and
/// beside it what copying that much memory costs (what a reset that puts a
/// saved copy back would pay at the least).
#[test]
#[ignore]
fn measure_a_new_instance_from_the_pool() {
    const ROUNDS: u32 = 5000;
    for (name, pages, touched) in [
        ("a few bytes touched", 1u32, 64u32),
        ("1 MiB touched", 17, 1 << 20),
    ] {
        let wasm = wat::parse_str(format!(
            r#"
(module
  (memory (export "memory") {pages})
  (global $g (mut i32) (i32.const 0))
  (func (export "touch")
    (local $at i32)
    (global.set $g (i32.add (global.get $g) (i32.const 1)))
    (loop $next
      (i64.store (local.get $at) (i64.const -1))
      (local.set $at (i32.add (local.get $at) (i32.const 64)))
      (br_if $next (i32.lt_u (local.get $at) (i32.const {touched}))))))
"#
        ))
        .unwrap();
        let costs = costs(&wasm);
        let runtime = Runtime::<()>::new(
            EngineOptions::pooled(FloatProfile::Performance, false, 4),
            &[],
        )
        .unwrap();
        let module = runtime
            .engine()
            .compile_metered(&wasm, &costs, None)
            .unwrap();
        let cycle = |touch: bool| {
            let began = Instant::now();
            for _ in 0..ROUNDS {
                let mut instance = runtime.instantiate(&module, (), limits()).unwrap();
                instance.init_without_start(1 << 20).unwrap();
                if touch {
                    instance.call_void("touch").unwrap();
                }
            }
            began.elapsed().as_secs_f64() * 1e6 / f64::from(ROUNDS)
        };
        cycle(true);
        let untouched = cycle(false);
        let with_touch = cycle(true);
        // The writes alone, in an instance that is kept
        let mut instance = runtime.instantiate(&module, (), limits()).unwrap();
        instance.init_without_start(1 << 20).unwrap();
        instance.call_void("touch").unwrap();
        let began = Instant::now();
        for _ in 0..ROUNDS {
            instance.call_void("touch").unwrap();
        }
        let writes = began.elapsed().as_secs_f64() * 1e6 / f64::from(ROUNDS);
        // A copy of as much memory as was touched
        let saved = instance.memory()[..touched as usize].to_vec();
        let began = Instant::now();
        for _ in 0..ROUNDS {
            instance.memory_mut()[..touched as usize].copy_from_slice(&saved);
        }
        let copy = began.elapsed().as_secs_f64() * 1e6 / f64::from(ROUNDS);
        println!(
            "{name}: a new instance that is not used {untouched:6.2} us; new instance and the writes {with_touch:6.2} us; the writes alone in a kept instance {writes:6.2} us; so a new instance after use costs {:6.2} us; copying that much memory {copy:6.2} us",
            with_touch - writes
        );
    }
}

/// AN INSTANCE OF A CLAIM ENGINE HAS NO GAS UNTIL IT IS GIVEN SOME
/// (doc/consensus/claims-build.md, 4.4, "The order of calls"). The engine
/// counts while it makes an instance, and has to have gas for that; what
/// is left of it is no gas of the module's. So nothing of a module runs on
/// such an engine unless the host said how much it may use: a module that
/// loops for ever ends at once, in its start section's function too.
#[test]
fn an_instance_of_a_claim_engine_has_no_gas_until_it_is_given_some() {
    let seven = wat::parse_str(
        r#"(module (memory (export "memory") 1)
             (data (i32.const 0) "0123456789abcdef")
             (func (export "run") (result i32) (i32.const 7)))"#,
    )
    .unwrap();
    let for_ever = wat::parse_str(
        r#"(module (memory (export "memory") 1)
             (func $begin (loop $again (br $again)))
             (start $begin)
             (func (export "run") (result i32) (i32.const 7)))"#,
    )
    .unwrap();
    let runtime_of = |options: EngineOptions| {
        if options.pool_instances != 0 {
            Runtime::<()>::with_engine(EngineHandle::new(options).unwrap(), &[]).unwrap()
        } else {
            Runtime::<()>::new(options, &[]).unwrap()
        }
    };
    for options in [
        EngineOptions::unpooled(FloatProfile::Strict, false),
        EngineOptions::pooled(FloatProfile::Strict, false, 4),
    ] {
        let options = options.metered_every_operator();
        let runtime = runtime_of(options);
        let module = runtime
            .engine()
            .compile_metered(&seven, &costs(&seven), None)
            .unwrap();
        let mut instance = runtime.instantiate(&module, (), limits()).unwrap();
        assert_eq!(instance.fuel(), Some(0), "{options:?}");
        instance.init_without_start(1 << 20).unwrap();
        assert!(instance.call_dynamic("run", &[]).is_err(), "{options:?}");
        assert_eq!(instance.fuel(), Some(0));
        // Given some, it runs: the function, and its one operator
        instance.set_fuel(10);
        assert_eq!(instance.call_dynamic("run", &[]).unwrap(), [Value::I32(7)]);
        assert_eq!(instance.fuel(), Some(8));

        let module = runtime
            .engine()
            .compile_metered(&for_ever, &costs(&for_ever), None)
            .unwrap();
        let mut instance = runtime.instantiate(&module, (), limits()).unwrap();
        assert_eq!(instance.fuel(), Some(0), "{options:?}");
        assert!(instance.init_without_start(1 << 20).is_err(), "{options:?}");
    }

    // The engines of the index threads are as they were: every run on
    // them is given its gas by the node.
    let runtime = runtime_of(EngineOptions::unpooled(FloatProfile::Strict, false).metered());
    let module = runtime
        .engine()
        .compile_metered(&seven, &costs(&seven), None)
        .unwrap();
    let instance = runtime.instantiate(&module, (), limits()).unwrap();
    assert!(instance.fuel().unwrap() > 1 << 62);
    // And an engine that counts nothing has none to give.
    let runtime = runtime_of(EngineOptions::unpooled(FloatProfile::Strict, false));
    let module = runtime
        .engine()
        .compile_metered(&seven, &costs(&seven), None)
        .unwrap();
    let mut instance = runtime.instantiate(&module, (), limits()).unwrap();
    assert_eq!(instance.fuel(), None);
    instance.init_without_start(1 << 20).unwrap();
    assert_eq!(instance.call_dynamic("run", &[]).unwrap(), [Value::I32(7)]);
}

/// THE KEY OF A CLAIM ENGINE'S ARTIFACT NAMES THE COST TABLE ITSELF: a
/// digest of every entry of it. Code compiled under another table counts
/// otherwise and is not this table's artifact, whatever else of the key is
/// the same. (The table changed once with the key as it was: a grow lost
/// its units for each page and element, and only the engine's own check of
/// an artifact it loads kept the old code out.)
#[test]
fn an_artifact_compiled_under_another_cost_table_is_not_reused() {
    use psizam::engine::{artifact_key_under, every_operator_cost};
    let options = VmOptions::default();
    let wasm = corpus("host.wat");
    let key = key_of(&wasm, &options, 0);
    let claims = EngineOptions::pooled(FloatProfile::Strict, false, 4).metered_every_operator();
    let table = every_operator_cost();
    // The key in use is the key under the table in use.
    assert_eq!(
        artifact_key(&key, &claims),
        artifact_key_under(&key, &claims, &table)
    );
    // The table as it was while a grow cost a unit for each page and
    // element, and a table with one operator's entry changed: other keys.
    let mut grow_by_size = table.clone();
    grow_by_size.variable.memory_grow_per_page = 1;
    grow_by_size.variable.table_grow_per_element = 1;
    let mut free_nop = table.clone();
    free_nop.Nop = 0;
    let before = artifact_key_under(&key, &claims, &grow_by_size);
    assert_ne!(before, artifact_key(&key, &claims));
    assert_ne!(
        artifact_key_under(&key, &claims, &free_nop),
        artifact_key(&key, &claims)
    );
    assert_ne!(artifact_key_under(&key, &claims, &free_nop), before);
    // The table is no part of the key of an engine that does not use it:
    // those keys are as they were.
    for other in [
        EngineOptions::pooled(FloatProfile::Strict, false, 4),
        EngineOptions::pooled(FloatProfile::Strict, false, 4).metered(),
    ] {
        assert_eq!(
            artifact_key_under(&key, &other, &table),
            artifact_key_under(&key, &other, &free_nop)
        );
        assert_ne!(artifact_key(&key, &other), artifact_key(&key, &claims));
    }

    // In a store: what a cache of the claim engines compiled is kept under
    // the key of its table, and found again there...
    let runtimes =
        Runtimes::metered_every_operator(false, 4, &host_imports::<Double>().unwrap()).unwrap();
    let cache_over = |store: &Arc<MemoryStore>| {
        ModuleCache::new(
            &runtimes,
            8,
            Some(ArtifactCache::new(Box::new(Shared(store.clone())))),
        )
    };
    let store = Arc::new(MemoryStore::default());
    let cache = cache_over(&store);
    cache
        .obtain(
            &key,
            &options,
            Scope::DebugChain,
            || Ok::<_, String>(wasm.clone()),
            None,
        )
        .unwrap();
    assert_eq!((cache.stats().compiled, cache.stats().loaded), (1, 0));
    let stored: [u8; 32] = *store.0.lock().unwrap().keys().next().unwrap();
    assert_eq!(stored, artifact_key(&key, &claims));
    let cache = cache_over(&store);
    cache
        .obtain(&key, &options, Scope::DebugChain, no_code, None)
        .unwrap();
    assert_eq!((cache.stats().compiled, cache.stats().loaded), (0, 1));
    // ...and the same artifact, kept under the key of the other table, is
    // not this table's: nothing is loaded, and the code is asked for.
    let artifact = ArtifactCache::new(Box::new(Shared(store.clone())))
        .load(&stored)
        .unwrap();
    let other_store = Arc::new(MemoryStore::default());
    ArtifactCache::new(Box::new(Shared(other_store.clone()))).store(&before, &artifact);
    let cache = cache_over(&other_store);
    assert!(matches!(
        cache.obtain(&key, &options, Scope::DebugChain, no_code, None),
        Err(ObtainError::Code(_))
    ));
    assert_eq!(cache.stats().loaded, 0);
}

/// WHAT THE LARGEST INSTANCE THE LIMITS FOR PROOFS ALLOW TAKES TO MAKE, TO
/// DIRTY AND TO END (doc/consensus/claims-build.md, 4.1, "The numbers":
/// what `setup` stands for). On an engine that counts a claim's gas, with
/// a pool as the node has it, under the default limits a claim's code is
/// held to: 512 pages of memory, 8,192 table elements, a module and a data
/// segment of 8 MiB.
/// `cargo test -p psizam --features engine --test engine measure_the_largest_instance -- --ignored --nocapture`.
/// The times are of this build and this machine, and nothing is pinned.
/// What the engine does to make an instance is in no count (4.4); what a
/// module runs is counted, and `gas` is what the run used here.
///
/// THE LAST COLUMN IS WHAT THE CHARGE FOR A PAGE IS HELD TO (4.1, "The
/// numbers", 2): the time a charged unit buys, in nanoseconds, where the
/// node charges a check a `setup`, a page for each 64 KiB page its
/// instance holds and its count, under the default pair. For a run that
/// writes every page it holds it is to be at most what a unit buys in the
/// costliest standard checker (`what_the_stored_checkers_use` prints
/// those, `ns/gas`). Run by hand on a host that is to be measured; not in
/// the set.
#[test]
#[ignore]
fn measure_the_largest_instance_the_proof_limits_allow() {
    const ROUNDS: usize = 201;
    // The default pair's `setup` and its page (a quarter of it).
    const SETUP: u64 = 1_000_000;
    const PAGE: u64 = SETUP / 4;
    let limit = VmOptions::default();
    let (pages, elements) = (limit.max_pages, limit.max_table_elements);
    assert_eq!((pages, elements), (512, 8192));
    // A data segment as large as the limit on a module leaves room for.
    let data_bytes =
        (limit.max_module_bytes as usize).min(limit.max_data_segment_bytes as usize) - 4096;
    let touch = |stride: u32| {
        format!(
            r#"(func (export "touch")
                 (local $at i32)
                 (loop $next
                   (i32.store8 (local.get $at) (i32.const 1))
                   (local.set $at (i32.add (local.get $at) (i32.const {stride})))
                   (br_if $next (i32.lt_u (local.get $at) (i32.const {})))))"#,
            pages * 65536
        )
    };
    // Each host page read before it is written: a host that gives a
    // page of zeros to a read gives another to the write that follows.
    let read_then_touch = format!(
        r#"(func (export "touch")
             (local $at i32) (local $sum i32)
             (loop $read
               (local.set $sum (i32.add (local.get $sum) (i32.load8_u (local.get $at))))
               (local.set $at (i32.add (local.get $at) (i32.const 4096)))
               (br_if $read (i32.lt_u (local.get $at) (i32.const {end}))))
             (local.set $at (i32.const 0))
             (loop $next
               (i32.store8 (local.get $at) (i32.const 1))
               (local.set $at (i32.add (local.get $at) (i32.const 4096)))
               (br_if $next (i32.lt_u (local.get $at) (i32.const {end})))))"#,
        end = pages * 65536
    );
    let modules: Vec<(&str, String, bool)> = vec![
        (
            "one page, nothing in it",
            r#"(module (memory (export "memory") 1))"#.to_string(),
            false,
        ),
        (
            "512 pages, never written",
            format!(r#"(module (memory (export "memory") {pages}))"#),
            false,
        ),
        (
            "512 pages and a table of 8,192 filled by a segment",
            format!(
                r#"(module (memory (export "memory") {pages})
                     (table {elements} funcref)
                     (func $f)
                     (elem (i32.const 0) {}))"#,
                "$f ".repeat(elements as usize)
            ),
            false,
        ),
        (
            "512 pages and a data segment of 8 MiB",
            format!(
                r#"(module (memory (export "memory") {pages})
                     (data (i32.const 0) "{}"))"#,
                "a".repeat(data_bytes)
            ),
            false,
        ),
        (
            "512 pages, a byte written in every 16 KiB",
            format!(
                r#"(module (memory (export "memory") {pages}) {})"#,
                touch(16384)
            ),
            true,
        ),
        (
            "512 pages, a byte written in every 4 KiB",
            format!(
                r#"(module (memory (export "memory") {pages}) {})"#,
                touch(4096)
            ),
            true,
        ),
        (
            "1 page grown to 512, a byte written in every 4 KiB",
            format!(
                r#"(module (memory (export "memory") 1)
                     (func $grow (drop (memory.grow (i32.const {}))))
                     (start $grow)
                     {})"#,
                pages - 1,
                touch(4096)
            ),
            true,
        ),
        (
            "512 pages, every 4 KiB read and then written",
            format!(r#"(module (memory (export "memory") {pages}) {read_then_touch})"#),
            true,
        ),
    ];
    let runtime = Runtime::<()>::with_engine(
        EngineHandle::new(
            EngineOptions::pooled(FloatProfile::Strict, false, 64).metered_every_operator(),
        )
        .unwrap(),
        &[],
    )
    .unwrap();
    println!(
        "{:<52} {:>9} {:>9} {:>9} {:>9} {:>9} {:>9}   what the whole is worth at 0.045 and at 0.02 ns a unit   charged, and ns a charged unit",
        "instance", "make us", "start us", "run us", "end us", "whole us", "gas"
    );
    for (name, text, touches) in &modules {
        let wasm = wat::parse_str(text).unwrap();
        let module = runtime
            .engine()
            .compile_metered(&wasm, &costs(&wasm), None)
            .unwrap();
        let mut times: Vec<[Duration; 4]> = Vec::new();
        let mut gas = 0;
        let mut held = 0;
        for _ in 0..ROUNDS {
            let began = Instant::now();
            let mut instance = runtime.instantiate(&module, (), limits()).unwrap();
            let made = began.elapsed();
            instance.set_fuel(1 << 40);
            let began = Instant::now();
            instance.init_without_start(1 << 20).unwrap();
            let started = began.elapsed();
            let began = Instant::now();
            if *touches {
                instance.call_void("touch").unwrap();
            }
            let ran = began.elapsed();
            gas = (1 << 40) - instance.fuel().unwrap();
            held = instance.memory().len() as u64 / 65536;
            let began = Instant::now();
            drop(instance);
            times.push([made, started, ran, began.elapsed()]);
        }
        let median = |part: usize| {
            let mut of: Vec<Duration> = times.iter().map(|time| time[part]).collect();
            of.sort();
            of[of.len() / 2].as_secs_f64() * 1e6
        };
        let mut whole: Vec<Duration> = times.iter().map(|time| time.iter().sum()).collect();
        whole.sort();
        let whole = whole[whole.len() / 2].as_secs_f64() * 1e6;
        // What the node charges a check that holds this: a setup, a page
        // for each page held, and the count.
        let charged = SETUP + PAGE * held + gas;
        println!(
            "{name:<52} {:>9.1} {:>9.1} {:>9.1} {:>9.1} {whole:>9.1} {gas:>9}   {:>11.0} {:>11.0}   {charged:>11} {:>7.4}",
            median(0),
            median(1),
            median(2),
            median(3),
            whole * 1e3 / 0.045,
            whole * 1e3 / 0.02,
            whole * 1e3 / charged as f64,
        );
    }
}

/// WHAT A MODULE'S MEMORY IS MADE WITH IS READ FROM THE MODULE
/// (doc/consensus/claims-build.md, 4.1, "Memory"): the node draws a charge
/// for each 64 KiB page of an instance of verify code before the instance
/// is made, so the number has to be known from the compiled module, be the
/// module's own (the least size its memory declares, whatever the greatest
/// and whether or not the memory is exported) and be what the instance
/// then has.
#[test]
fn a_module_says_how_many_pages_its_memory_is_made_with() {
    let runtime =
        Runtime::<()>::new(EngineOptions::unpooled(FloatProfile::Strict, false), &[]).unwrap();
    for (memory, pages) in [
        ("", 0),
        ("(memory 1)", 1),
        (r#"(memory (export "memory") 1)"#, 1),
        (r#"(memory (export "memory") 3 17)"#, 3),
        ("(memory 17 17)", 17),
        ("(memory 0 4)", 0),
    ] {
        let wasm = wat::parse_str(format!("(module {memory} (func (export \"f\")))")).unwrap();
        let module = runtime
            .engine()
            .compile_metered(&wasm, &costs(&wasm), None)
            .unwrap();
        assert_eq!(module.memory_pages(), pages, "{memory}");
        let instance = runtime.instantiate(&module, (), limits()).unwrap();
        assert_eq!(
            instance.memory().len() as u64,
            pages * 65536,
            "{memory}: the instance"
        );
    }
}
