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
    // (33 and 9, the two lists of `doc/consensus/host-api.json` in its
    // order: the chain's end with `sha256`, the three of index requests,
    // `getSequence` and `getCalledServices`; the node-local ones end with
    // `vault`)
    assert_eq!(imports.len(), 42);
    assert_eq!(imports.iter().filter(|i| !i.local).count(), 33);
    let names: Vec<&str> = imports.iter().map(|i| i.name).collect();
    assert_eq!(names[0], "getResult");
    assert_eq!(names[18], "kvGetStorageUsage");
    assert_eq!(names[26], "emitEvent");
    assert_eq!(names[27], "sha256");
    assert_eq!(names[30], "indexGasStated");
    assert_eq!(names[31], "getSequence");
    assert_eq!(names[32], "getCalledServices");
    assert_eq!(names[33], "fileAppend");
    assert_eq!(names[40], "eventsWait");
    assert_eq!(names[41], "vault");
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
        Err(CallError::PoolFull(_)) => {}
        Err(other) => panic!("not a full pool: {other:?}"),
        Ok(_) => panic!("the pool had one slot, and it was taken"),
    }
    drop(instances);

    // A module that fits no slot at all belongs to the engine without a
    // pool from the start (gofractally/psibase#2272): one that declares
    // psizam's memory16 profile, of which the pool has no slot. (A table
    // made larger than a slot took the same road: the test below.)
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
    assert_eq!(cache.stats().compiled_poolless, 1);
    let mut instance = cache
        .instantiate(&key, &compiled, Double::default, limits())
        .unwrap();
    instance.init(1 << 20, 1).unwrap();
    instance
        .run(1 << 20, |i| i.enter(EntryPoint::Called, &[1, 0, 0, 0, 0]))
        .unwrap();
    assert_eq!(instance.host().console, b"sixteen");
}

/// A TABLE MADE LARGER THAN A SLOT OF THE POOL, UNDER LIMITS BUILT BY HAND
/// (gofractally/psibase#2272). The engine with a pool refuses to compile
/// a module whose table is made with more elements than a slot holds, and
/// the engine without one compiles and runs it.
///
/// NO STATE HOLDS LIMITS THAT ADMIT SUCH A MODULE ANY MORE: the ceiling of
/// `max_table_elements` is what a slot holds (gofractally/psibase#3399),
/// so under every limits a chain can write admission refuses the module
/// before a compiler sees it, and no chain reaches this road of the cache
/// by a table. The road is as it was, and this holds the engine to it
/// under limits no state can hold: 70,000 elements under a limit of
/// 100,000. (The road itself is still taken by a module that fits no slot
/// for another reason: `what_the_pool_cannot_hold_runs_on_the_engine_without_one`.)
#[test]
fn a_table_made_larger_than_a_slot_runs_without_a_pool_under_limits_built_by_hand() {
    let runtimes = Runtimes::new(false, 1, &host_imports::<Double>().unwrap()).unwrap();
    let mut large = VmOptions::default();
    large.max_table_elements = 100_000;
    assert_eq!(
        large.check_ceilings().unwrap_err().to_string(),
        "wasm configuration: max_table_elements is 100000, above its ceiling of 65536",
        "limits no state can hold"
    );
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
    // Under the highest limits a state can hold the module is no code.
    let mut highest = VmOptions::default();
    highest.max_table_elements = VmOptions::member("max_table_elements").unwrap().ceiling;
    let refusal = admit_with(&big, &highest, 0, Scope::Module).unwrap_err();
    assert_eq!(
        refusal.reason,
        "native WASM exceeds max_table_elements: 70000 is more than 65536"
    );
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
        get_called_services(dest: u32, dest_size: i32) -> i64;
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

/// THE LEAST AN ENTRY POINT COSTS OF THE STACK, AND A FUNCTION IS ENTERED
/// WITH EXACTLY ITS COST (doc/consensus/claims-build.md, 4.3, B2d). A
/// function's cost is the bytes of its parameters, locals and operands at
/// their most, and 16 more for every function. So one with none of the
/// three costs the 16 alone, and a function of an entry point's type costs
/// no less than the 16 and the bytes of the parameters the node enters it
/// with: `called`, with three of 64 bits and two of 32, costs 48 at least;
/// the entries that take their bytes (`processTransaction`, `serve`,
/// `recv`, `close`), with two of 32 bits, 24. Given exactly its cost a
/// function is entered; given one byte less, nothing of the module runs:
/// `stack overflow`. On every engine a node has, and on the engine of a
/// claim's run.
#[test]
fn the_least_an_entry_point_costs_of_the_stack() {
    let wasm = wat::parse_str(
        r#"(module (memory (export "memory") 1)
             (func (export "run"))
             (func (export "one") (param i32))
             (func (export "called") (param i64 i64 i64 i32 i32))
             (func (export "processTransaction") (param i32 i32)))"#,
    )
    .unwrap();
    assert_eq!(costs(&wasm), [16, 20, 48, 24]);
    let mut variants = engine_variants();
    variants.push(EngineOptions::unpooled(FloatProfile::Strict, false).metered_every_operator());
    for options in variants {
        let runtime = if options.pool_instances != 0 {
            Runtime::<()>::with_engine(EngineHandle::new(options).unwrap(), &[]).unwrap()
        } else {
            Runtime::<()>::new(options, &[]).unwrap()
        };
        let module = runtime
            .engine()
            .compile_metered(&wasm, &costs(&wasm), None)
            .unwrap();
        // Whether the export is entered, given this stack
        let entered = |export: &str, arguments: &[Value], stack: u32| {
            let mut instance = runtime.instantiate(&module, (), limits()).unwrap();
            if instance.fuel().is_some() {
                instance.set_fuel(100);
            }
            instance.init_without_start(stack).unwrap();
            match instance.call_dynamic(export, arguments) {
                Ok(_) => true,
                Err(CallError::Trap { kind, message }) => {
                    assert_eq!(
                        (kind, message.as_str()),
                        (TrapKind::StackOverflow, "stack overflow"),
                        "{options:?}"
                    );
                    false
                }
                Err(other) => panic!("{options:?}: {other}"),
            }
        };
        let (word, long) = (Value::I32(1), Value::I64(1));
        let entries: [(&str, &[Value], u32); 4] = [
            ("run", &[], 16),
            ("one", &[word], 20),
            ("called", &[long, long, long, word, word], 48),
            ("processTransaction", &[word, word], 24),
        ];
        for (export, arguments, cost) in entries {
            for (stack, runs) in [
                (0, false),
                (cost - 1, false),
                (cost, true),
                (cost + 1, true),
            ] {
                assert_eq!(
                    entered(export, arguments, stack),
                    runs,
                    "{options:?}: {export} with {stack}"
                );
            }
        }
    }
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

/// THE CODE A CLAIM NAMES IS HELD TO ITS RULE WHERE A CACHE OF THE CLAIM
/// ENGINES ADMITS IT, BEFORE A COMPILER IS GIVEN IT
/// (`doc/consensus/claims.md`, section 7; the cases of the rule are
/// `tests/claim_code.rs`). A module with one operator of floats is refused
/// there in the rule's words, and nothing is compiled; the same module
/// with an operator of integers in its place is compiled there; and a
/// cache of the engines that count nothing, and one of the index threads'
/// engines, admit and compile the module with the float.
#[test]
fn a_cache_of_the_claim_engines_refuses_a_float_before_it_compiles() {
    let imports = host_imports::<Double>().unwrap();
    let options = VmOptions::default();
    let module = |body: &str| {
        wat::parse_str(format!(
            r#"(module (memory (export "memory") 1)
                 (func (export "called") (param i64 i64 i64 i32 i32) {body}))"#
        ))
        .unwrap()
    };
    let float = module("(drop (f64.sqrt (f64.const 2)))");
    let plain = module("(drop (i64.popcnt (i64.const 2)))");
    let obtain = |cache: &ModuleCache<'_, Double>, wasm: &Vec<u8>| {
        cache
            .obtain(
                &key_of(wasm, &options, 0),
                &options,
                Scope::Chain,
                || Ok::<_, String>(wasm.clone()),
                None,
            )
            .map(|_| ())
    };

    let claims = Runtimes::metered_every_operator(false, 4, &imports).unwrap();
    let cache = ModuleCache::new(&claims, 8, None);
    match obtain(&cache, &float) {
        Err(ObtainError::Refused(refusal)) => assert_eq!(
            (refusal.stage, &*refusal.reason),
            (
                psizam::admission::Stage::Claim,
                "the float operator 0x44: a claim's code may hold none"
            )
        ),
        other => panic!("{:?}", other.map_err(|e| e.to_string())),
    }
    assert_eq!(cache.stats().compiled, 0);
    obtain(&cache, &plain).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(cache.stats().compiled, 1);

    for others in [
        Runtimes::new(false, 4, &imports).unwrap(),
        Runtimes::metered(false, 4, &imports).unwrap(),
    ] {
        let cache = ModuleCache::new(&others, 8, None);
        obtain(&cache, &float).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(cache.stats().compiled, 1);
    }
}

/// A module with one table, which a call grows by what it is given.
fn growing_table() -> Vec<u8> {
    wat::parse_str(
        r#"(module (memory (export "memory") 1)
             (table 1 funcref)
             (func (export "called") (param i64 i64 i64 i32 i32))
             (func (export "grow") (param i32) (result i32)
               (table.grow (ref.null func) (local.get 0)))
             (func (export "size") (result i32) (table.size)))"#,
    )
    .unwrap()
}

/// The engine of a claim's run, without a pool and with one, as a node
/// has both: an instance comes from the pool, or from the engine without
/// one where no slot is free.
fn claim_engines() -> [(&'static str, Runtime<()>); 2] {
    let without = EngineOptions::unpooled(FloatProfile::Strict, false).metered_every_operator();
    let with = EngineOptions::pooled(FloatProfile::Strict, false, 4).metered_every_operator();
    [
        ("without a pool", Runtime::<()>::new(without, &[]).unwrap()),
        ("from the pool", Runtime::<()>::new(with, &[]).unwrap()),
    ]
}

/// THE ELEMENTS A CLAIM'S RUN CAN BE GRANTED ARE BOUNDED BY THE LIMITS FOR
/// PROOFS (doc/consensus/claims-build.md, 4.1, "Tables"). A table's
/// elements are not charged: a `table.grow` costs the operator's weight
/// whatever it asks. What bounds them is that code has ONE TABLE AT THE
/// MOST, which is admission's own rule and no member of the limits (a
/// second table, and a table that is imported, are refused whatever the
/// limits say), and that the one table holds `max_table_elements` of the
/// limits at the most, where it is made and through every grow. A table
/// never shrinks, so that is the most one instance is ever granted. And
/// the limits for proofs allow no more than the default of the member,
/// 8,192, on any chain: a ceiling of their own, which the node holds
/// wherever it takes limits from (its `check_limits`, and the test
/// `a_chain_holds_its_limits_for_proofs_to_a_table_of_8192_elements`).
///
/// Under the default limits, on the engine of a claim's run without a
/// pool and with one: a table made with one element is granted the 8,191
/// more that the limit allows and holds 8,192; the next grow, of one, is
/// refused (-1) and the table is as it was; a grow of nothing is granted.
/// A grow that would pass the limit in one step is refused whole. And a
/// module whose table is MADE larger than the limit is no code.
#[test]
fn the_table_of_a_claims_code_is_one_and_grows_to_the_limit_and_no_further() {
    use psizam::admission::{admit_for_a_claim, Stage};
    // One table at the most, under any limits: the default ones, every
    // member at its ceiling, and limits no state can hold (two tables
    // allowed by the member, which is above its ceiling of 1).
    let mut two_allowed = VmOptions::at_ceiling();
    two_allowed.max_table_section_elements = 2;
    for (options, two_tables) in [
        (
            VmOptions::default(),
            "native WASM exceeds max_table_section_elements: 2 is more than 1",
        ),
        (
            VmOptions::at_ceiling(),
            "native WASM exceeds max_table_section_elements: 2 is more than 1",
        ),
        (two_allowed, "native WASM permits one table and one memory"),
    ] {
        for (text, words) in [
            ("(module (table 1 funcref) (table 1 funcref))", two_tables),
            (
                r#"(module (import "env" "table" (table 1 funcref)))"#,
                "native WASM permits function imports only",
            ),
            (
                r#"(module (import "env" "table" (table 1 funcref)) (table 1 funcref))"#,
                "native WASM permits function imports only",
            ),
        ] {
            let wasm = wat::parse_str(text).unwrap();
            let refusal = admit_for_a_claim(&wasm, &options, 0, Scope::Local).unwrap_err();
            assert_eq!(
                (refusal.stage, &*refusal.reason),
                (Stage::Declarations, words),
                "{text}"
            );
        }
    }

    let options = VmOptions::default();
    let most = options.max_table_elements;
    assert_eq!(most, 8192);
    // Made larger than the limit: no code.
    let larger = wat::parse_str(format!("(module (table {} funcref))", most + 1)).unwrap();
    let refusal = admit_for_a_claim(&larger, &options, 0, Scope::Local).unwrap_err();
    assert_eq!(
        (refusal.stage, &*refusal.reason),
        (
            Stage::Declarations,
            "native WASM exceeds max_table_elements: 8193 is more than 8192"
        )
    );

    let wasm = growing_table();
    let admitted = admit_for_a_claim(&wasm, &options, 0, Scope::Local).unwrap();
    let most = most as i32;
    for (which, runtime) in claim_engines() {
        let module = runtime
            .engine()
            .compile_metered(&wasm, &admitted.costs, None)
            .unwrap();
        let instance = || {
            let mut instance = runtime
                .instantiate(&module, (), InstanceLimits::of(&options))
                .unwrap();
            instance.set_fuel(1 << 30);
            instance.init_without_start(1 << 20).unwrap();
            instance
        };
        let mut one = instance();
        let mut ask = |name: &str, by: &[Value]| match one.call_dynamic(name, by).unwrap()[..] {
            [Value::I32(answer)] => answer,
            ref other => panic!("{other:?}"),
        };
        assert_eq!(ask("size", &[]), 1, "{which}");
        // To the limit: granted (the answer is the size before).
        assert_eq!(ask("grow", &[Value::I32(most - 1)]), 1, "{which}");
        assert_eq!(ask("size", &[]), most, "{which}");
        // One more: refused, and nothing is changed.
        assert_eq!(ask("grow", &[Value::I32(1)]), -1, "{which}");
        assert_eq!(ask("size", &[]), most, "{which}");
        assert_eq!(ask("grow", &[Value::I32(0)]), most, "{which}");
        assert_eq!(ask("grow", &[Value::I32(-1)]), -1, "{which}");
        assert_eq!(ask("size", &[]), most, "{which}");

        // Past the limit in one step: refused whole.
        let mut another = instance();
        let mut ask = |name: &str, by: &[Value]| match another.call_dynamic(name, by).unwrap()[..] {
            [Value::I32(answer)] => answer,
            ref other => panic!("{other:?}"),
        };
        assert_eq!(ask("grow", &[Value::I32(most)]), -1, "{which}");
        assert_eq!(ask("size", &[]), 1, "{which}");
        assert_eq!(ask("grow", &[Value::I32(most - 1)]), 1, "{which}");
    }
}

/// A GROW IS ANSWERED BY THE CHAIN'S LIMITS AND BY NOTHING OF THE NODE
/// (gofractally/psibase#3399): an instance comes from the pool or, where
/// no slot is free, from the engine without one, and which of the two a
/// node gives is its own matter (the size of its pool, what else it is
/// running). So a table grows alike in both, under every limits a state
/// can hold.
///
/// A slot of the pool holds a table of so many elements, and in a slot the
/// engine grows a table no further, whatever the limits say; out of a slot
/// a table grows to the limit. So THE MOST ELEMENTS LIMITS MAY ALLOW IS
/// WHAT A SLOT HOLDS: the ceiling of `max_table_elements` and the slot are
/// one number, which is asked here so that neither is moved alone. Under
/// limits at that ceiling, the highest a state can hold, a table made
/// with one element is granted the grow to the limit by both engines and
/// refused one more by both. A slot smaller than the ceiling fails this.
#[test]
fn a_table_grows_alike_in_a_slot_of_the_pool_and_out_of_one() {
    let slot = EngineOptions::pooled(FloatProfile::Strict, false, 4).pool_table_elements;
    let ceiling = VmOptions::member("max_table_elements").unwrap().ceiling;
    assert_eq!(
        ceiling, slot,
        "the ceiling of max_table_elements, and what a slot of the pool holds"
    );
    let mut options = VmOptions::default();
    options.max_table_elements = ceiling;
    options.check_ceilings().unwrap();
    let wasm = growing_table();
    let admitted = psizam::admission::admit_for_a_claim(&wasm, &options, 0, Scope::Local).unwrap();
    let mut answers = Vec::new();
    for (which, runtime) in claim_engines() {
        let module = runtime
            .engine()
            .compile_metered(&wasm, &admitted.costs, None)
            .unwrap();
        let mut instance = runtime
            .instantiate(&module, (), InstanceLimits::of(&options))
            .unwrap();
        instance.set_fuel(1 << 30);
        instance.init_without_start(1 << 20).unwrap();
        let mut ask = |name: &str, by: &[Value]| match instance.call_dynamic(name, by).unwrap()[..]
        {
            [Value::I32(answer)] => answer,
            ref other => panic!("{other:?}"),
        };
        let to_the_limit = ask("grow", &[Value::I32(ceiling as i32 - 1)]);
        let one_more = ask("grow", &[Value::I32(1)]);
        answers.push((which, to_the_limit, one_more, ask("size", &[])));
    }
    let granted = (1, -1, ceiling as i32);
    assert_eq!(
        answers,
        [
            ("without a pool", granted.0, granted.1, granted.2),
            ("from the pool", granted.0, granted.1, granted.2),
        ]
    );
}

/// LIMITS THAT ALLOW A TABLE LARGER THAN A SLOT OF THE POOL ARE NO LIMITS
/// OF A CHAIN (gofractally/psibase#3399): as many elements as a slot
/// holds is the most, and one more is above the ceiling, in the words of
/// every ceiling. (A node asks the ceilings wherever it takes limits
/// from: `check_limits` of the node's `native_functions`, held by its
/// tests of each of those places.)
#[test]
fn limits_that_allow_a_table_larger_than_a_slot_of_the_pool_are_refused() {
    let slot = EngineOptions::pooled(FloatProfile::Strict, false, 4).pool_table_elements;
    assert_eq!(slot, 65_536);
    let mut options = VmOptions::default();
    options.max_table_elements = slot;
    assert_eq!(options.check_ceilings(), Ok(()));
    options.max_table_elements = slot + 1;
    assert_eq!(
        options.check_ceilings().unwrap_err().to_string(),
        "wasm configuration: max_table_elements is 65537, above its ceiling of 65536"
    );
    assert_eq!(VmOptions::at_ceiling().max_table_elements, slot);
}

/// WHAT A TABLE GROWN BY ONE `table.grow` ADDS TO AN INSTANCE, which no
/// count pays for: a grow costs the operator's weight whatever it asks
/// (doc/consensus/claims-build.md, 4.1, "Tables"). For each number of
/// elements, under limits built by hand that allow it, on the engine of a
/// claim's run without a pool and from the pool (where a slot holds that
/// many): an instance whose start function grows its table of one element
/// to that number, made, started and ended, beside the same instance with
/// a grow of nothing. `more` is the difference of the two wholes, and
/// what it is for an element.
///
/// A MEASURING TEST: it holds no rule and pins nothing. The times are of
/// this build and this machine. Run by hand on a host that is to be
/// measured; not in the set:
/// `cargo test --release -p psizam --features engine --test engine measure_a_table_grown_by_one_grow -- --ignored --nocapture`.
#[test]
#[ignore]
fn measure_a_table_grown_by_one_grow() {
    const ROUNDS: usize = 201;
    let slot = EngineOptions::pooled(FloatProfile::Strict, false, 4).pool_table_elements;
    let module = |by: u32| {
        wat::parse_str(format!(
            r#"(module (memory (export "memory") 1)
                 (table 1 funcref)
                 (func $grow (drop (table.grow (ref.null func) (i32.const {by}))))
                 (start $grow)
                 (func (export "size") (result i32) (table.size)))"#
        ))
        .unwrap()
    };
    let engines = claim_engines();
    println!(
        "{:<16} {:>10} {:>9} {:>9} {:>9} {:>9} {:>12} {:>9} {:>11}",
        "engine",
        "elements",
        "make us",
        "start us",
        "end us",
        "whole us",
        "no grow us",
        "more us",
        "ns/element"
    );
    for elements in [8_192u32, 65_536, 1_048_576] {
        let mut options = VmOptions::default();
        options.max_table_elements = elements;
        for (which, runtime) in &engines {
            if *which == "from the pool" && elements > slot {
                continue;
            }
            // The medians of the parts and of the whole, in microseconds.
            let time = |by: u32| -> [f64; 4] {
                let wasm = module(by);
                let costs = admit_with(&wasm, &options, 0, Scope::Module).unwrap().costs;
                let compiled = runtime
                    .engine()
                    .compile_metered(&wasm, &costs, None)
                    .unwrap();
                let mut times: Vec<[Duration; 3]> = Vec::new();
                for _ in 0..ROUNDS {
                    let began = Instant::now();
                    let mut instance = runtime
                        .instantiate(&compiled, (), InstanceLimits::of(&options))
                        .unwrap();
                    let made = began.elapsed();
                    instance.set_fuel(1 << 30);
                    let began = Instant::now();
                    instance.init_without_start(1 << 20).unwrap();
                    let started = began.elapsed();
                    assert_eq!(
                        instance.call_dynamic("size", &[]).unwrap(),
                        [Value::I32(by as i32 + 1)]
                    );
                    let began = Instant::now();
                    drop(instance);
                    times.push([made, started, began.elapsed()]);
                }
                let median = |mut of: Vec<Duration>| {
                    of.sort();
                    of[of.len() / 2].as_secs_f64() * 1e6
                };
                [
                    median(times.iter().map(|time| time[0]).collect()),
                    median(times.iter().map(|time| time[1]).collect()),
                    median(times.iter().map(|time| time[2]).collect()),
                    median(times.iter().map(|time| time.iter().sum()).collect()),
                ]
            };
            let grown = time(elements - 1);
            let plain = time(0);
            let more = grown[3] - plain[3];
            println!(
                "{which:<16} {elements:>10} {:>9.1} {:>9.1} {:>9.1} {:>9.1} {:>12.1} {more:>9.1} {:>11.3}",
                grown[0],
                grown[1],
                grown[2],
                grown[3],
                plain[3],
                more * 1e3 / f64::from(elements),
            );
        }
    }
}

/// WHAT THE LARGEST INSTANCE THE LIMITS FOR PROOFS ALLOW TAKES TO MAKE, TO
/// DIRTY AND TO END (doc/consensus/claims-build.md, 4.1, "The numbers":
/// what `setup` stands for). On an engine that counts a claim's gas, with
/// a pool as the node has it, under the default limits a claim's code is
/// held to: 512 pages of memory, 8,192 table elements, a module and a data
/// segment of 8 MiB.
/// `COSTLIEST_CHECKER_UNIT_NS=0.046 CHEAPEST_CHECKER_UNIT_NS=0.027 cargo test --release -p psizam --features engine --test engine measure_the_largest_instance -- --ignored --nocapture`.
/// The times are of this build and this machine, and nothing is pinned.
/// What the engine does to make an instance is in no count (4.4); what a
/// module runs is counted, and `gas` is what the run used here.
///
/// IT IS TOLD THE HOST'S OWN TWO RATES, what a unit takes in the costliest
/// and in the cheapest standard checker ON THE HOST THAT IS MEASURED, in
/// nanoseconds (`what_the_stored_checkers_use` of the node's tests prints
/// them, `ns/gas`): a time is worth another number of units on every
/// host, and one host's rates say nothing of another's times.
///
/// THE LAST TWO COLUMNS ARE WHAT THE CHARGE FOR A PAGE IS HELD TO (4.1,
/// "The numbers", 2): the time a charged unit buys, in nanoseconds, where
/// the node charges a check a `setup`, a page for each 64 KiB page its
/// instance holds and its count, under the default pair; and how many
/// times that the costliest checker's unit is. For a run that writes
/// every page it holds the first is to be at most what a unit buys in the
/// costliest standard checker: the second at least 1. Run by hand on a
/// host that is to be measured; not in the set.
#[test]
#[ignore]
fn measure_the_largest_instance_the_proof_limits_allow() {
    const ROUNDS: usize = 201;
    // The default pair's `setup` and its page (a quarter of it).
    const SETUP: u64 = 1_000_000;
    const PAGE: u64 = SETUP / 4;
    let rate = |name: &str, which: &str| -> f64 {
        std::env::var(name)
            .ok()
            .and_then(|text| text.parse().ok())
            .unwrap_or_else(|| {
                panic!(
                    "{name}: what a unit of the {which} standard checker takes on this host, \
                     in nanoseconds (`what_the_stored_checkers_use` prints it, `ns/gas`)"
                )
            })
    };
    let costliest = rate("COSTLIEST_CHECKER_UNIT_NS", "costliest");
    let cheapest = rate("CHEAPEST_CHECKER_UNIT_NS", "cheapest");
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
        "{:<52} {:>9} {:>9} {:>9} {:>9} {:>9} {:>9}   what the whole is worth in units of this host's costliest checker ({costliest} ns) and of its cheapest ({cheapest} ns)   charged, ns a charged unit, and how many times that the costliest checker's unit is",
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
        let a_charged_unit = whole * 1e3 / charged as f64;
        println!(
            "{name:<52} {:>9.1} {:>9.1} {:>9.1} {:>9.1} {whole:>9.1} {gas:>9}   {:>11.0} {:>11.0}   {charged:>11} {a_charged_unit:>7.4} {:>7.2}",
            median(0),
            median(1),
            median(2),
            median(3),
            whole * 1e3 / costliest,
            whole * 1e3 / cheapest,
            costliest / a_charged_unit,
        );
    }
}

/// WHAT A COUNTED UNIT BUYS IN CODE THAT IS NO CHECKER. A claim's code is
/// any code a chain holds that admission admits for a claim, and its run
/// is counted by the node's cost table (doc/consensus/claims-build.md,
/// 4.1); what a number of units is worth in time is read at the costliest
/// row here ("The numbers"). This prints, for operators whose time is far
/// from an addition's, what a unit takes where the code is written to
/// make it take long: on an engine that counts a claim's gas, with a pool
/// as the node has it, the gate of its grows set as the node sets it.
///
/// THE ROWS ARE IN TWO SETS. The first is under the default limits for
/// proofs, 8 pages of memory: a weight of the cost table is the smallest
/// power of two that brings its rows of this set to at most a nanosecond
/// a unit on both reference hosts. The second is of a chain that raised
/// its limits for proofs, up to the 512 pages they may allow: what a unit
/// of the same code is worth there. EVERY ROW IS ADMITTED AS A CLAIM'S
/// CODE IS, under the limits of its set, so none holds what a claim's
/// code may not (a float, a vector, an atomic operator).
///
/// WHAT THE BOUND RESTS ON. A unit's worth is "no code we could write
/// takes more than a nanosecond for it on either reference host": the
/// rows below, measured on two hosts that are named by their kind, an
/// Apple arm64 machine of the laptop class whose pages are 16 KiB, and an
/// x86-64 server whose pages are 4 KiB. MEASURED, NOT PROVEN: these are
/// the rows thought of, each written to make its operator take as long as
/// it can (memory and code that are not at hand, an access across the end
/// of a page, a jump or a call that no processor foresees), and a row
/// found later that is above a nanosecond a unit is a fault of the table.
/// The weights follow the worst row and not the usual cost, which is far
/// lower: what a budget of B units bounds is B times the most a unit can
/// take, and that is a nanosecond only where every weight covers its
/// worst row. The usual cost is not what the count is for.
///
/// A RUN MEASURES A HOST ONLY WHILE THE HOST DOES NOTHING ELSE. The rows
/// of plain operators from code at hand (`i64.add`, `memory.size`) take
/// the same from run to run on an idle host, and a run in which they take
/// more is no measurement of it. Where runs of an idle host differ, the
/// highest stands.
///
/// A MEASURING TEST: it holds no rule and pins nothing. The times are of
/// this build and this machine. Run by hand on a host that is to be
/// measured; not in the set. It is told what a unit of the costliest
/// standard checker takes on that host, in nanoseconds (the `ns/gas`
/// that `what_the_stored_checkers_use` of the node's tests prints), and
/// prints each row's unit as a multiple of it:
/// `COSTLIEST_CHECKER_UNIT_NS=0.046 cargo test --release -p psizam --features engine --test engine measure_what_a_counted_unit_buys -- --ignored --nocapture`.
///
/// A row is one module whose `run` makes a number of rounds; the count is
/// the engine's, read from the gas before and after, and the time is the
/// median of the runs after a first one that is not timed (so that every
/// page a row reads or writes is there: no row has a page fault in it).
/// The node's calls a claim's code may make are not here: this crate has
/// none of them (`measure_what_a_unit_of_the_nodes_calls_buys` of the
/// node's tests).
#[test]
#[ignore]
fn measure_what_a_counted_unit_buys() {
    const RUNS: usize = 15;
    const AMPLE: u64 = 1 << 44;
    // The default pair's page (a quarter of its `setup`), for the gate.
    const PAGE: u64 = 250_000;
    const UNIT: &str = "COSTLIEST_CHECKER_UNIT_NS";
    let checker_unit: f64 = std::env::var(UNIT)
        .ok()
        .and_then(|text| text.parse().ok())
        .unwrap_or_else(|| {
            panic!(
                "{UNIT}: what a unit of the costliest standard checker takes on this host, \
                 in nanoseconds (`what_the_stored_checkers_use` prints it, `ns/gas`)"
            )
        });
    use psizam::admission::admit_for_a_claim;
    // The pages the limits for proofs allow where a chain wrote none (the
    // library's `WasmConfigRow::DEFAULT_PROOF_PAGES`), and the most a
    // chain's limits for proofs may allow (the node's
    // `PROOF_PAGES_CEILING`). Every other member is the default of the
    // type for both.
    const DEFAULT_PAGES: usize = 8;
    const MOST_PAGES: usize = 512;
    let limit = VmOptions::default();
    assert_eq!(limit.max_pages as usize, MOST_PAGES);
    let elements = limit.max_table_elements as usize;
    assert_eq!(elements, 8192);
    // What the direct calls below are made of, each within what the limits
    // for proofs allow. A `br_table` has no more targets than blocks are
    // open around it (`max_nested_structures`, the function and the loop
    // among them); a module has no more functions than
    // `max_function_section_elements`, `run` among them.
    const ARMS: usize = 1000;
    const LEAVES: usize = 16_384;
    const CALLED: usize = 19_999;
    assert!(ARMS + 3 <= limit.max_nested_structures as usize);
    assert!(ARMS < limit.max_br_table_elements as usize);
    assert!(LEAVES < limit.max_function_section_elements as usize);
    assert_eq!(CALLED + 1, limit.max_function_section_elements as usize);

    /// One row: a module, the pages the limits it runs under allow, what
    /// is written into its memory before it runs, and how many rounds one
    /// call of its `run` makes.
    struct Row {
        name: String,
        module: String,
        allowed: usize,
        prepare: fn(&mut [u8]),
        rounds: u64,
    }
    // A function `run` that makes `rounds` rounds of `body`: 8 units a
    // round beside the body's (the four that count the rounds down and the
    // `br_if` at its weight of 4; the `loop` counts once, where it is
    // entered).
    let run = |locals: &str, before: &str, body: &str, after: &str, rounds: u64| {
        format!(
            r#"(func (export "run") (local $n i32) {locals}
                 {before}
                 (local.set $n (i32.const {rounds}))
                 (loop $next
                   {body}
                   (br_if $next (local.tee $n (i32.sub (local.get $n) (i32.const 1)))))
                 {after})"#
        )
    };
    // `depth` times `wrap` around `innermost`: one expression, each part
    // of which waits for the one inside it.
    let nest = |innermost: &str, depth: usize, wrap: &dyn Fn(String) -> String| {
        (0..depth).fold(innermost.to_string(), |inner, _| wrap(inner))
    };
    fn nothing(_: &mut [u8]) {}
    // A walk that visits every one of `count` places `stride` bytes apart
    // before it comes back to the first, in an order with no fixed step:
    // each place holds the address of the next. (Where `count` is a power
    // of two, a multiplier that is 1 more than a multiple of 4 and an odd
    // increment visit every place; any other count is put in an order
    // that is drawn, and that is one round through all of them.)
    fn walk(memory: &mut [u8], count: usize, stride: usize) {
        walk_from(memory, 0, count, stride);
    }
    // That walk over places that begin at `first`.
    fn walk_from(memory: &mut [u8], first: usize, count: usize, stride: usize) {
        assert!(first + (count - 1) * stride + 4 <= memory.len());
        let mut next: Vec<usize> = (0..count).collect();
        if count.is_power_of_two() {
            for (place, next) in next.iter_mut().enumerate() {
                *next = (place * 0x4_e6d5 + 0x3_39b1) & (count - 1);
            }
        } else {
            let mut state = 0x9e37_79b9_7f4a_7c15u64;
            for place in (1..count).rev() {
                state ^= state << 13;
                state ^= state >> 7;
                state ^= state << 17;
                next.swap(place, (state >> 16) as usize % place);
            }
        }
        for (place, next) in next.into_iter().enumerate() {
            let at = first + place * stride;
            memory[at..at + 4].copy_from_slice(&((first + next * stride) as u32).to_le_bytes());
        }
    }
    // The walk over the places 2 bytes before the end of every 4 KiB but
    // the last: the 4 bytes a load reads there lie in two lines of the
    // cache and in two pages of the host. (A walk begins at address 0,
    // which is no place of this one: it is given the address of the
    // first.)
    fn across_the_ends(memory: &mut [u8]) {
        let count = memory.len() / 4096 - 1;
        walk_from(memory, 4094, count, 4096);
        memory[..4].copy_from_slice(&4094u32.to_le_bytes());
    }
    // The same over the ends of every 16 KiB but the last, which are
    // the ends of a page on a host whose pages are 16 KiB: every load
    // lies in two of its pages.
    fn across_the_ends_of_16(memory: &mut [u8]) {
        let count = memory.len() / 16384 - 1;
        walk_from(memory, 16382, count, 16384);
        memory[..4].copy_from_slice(&16382u32.to_le_bytes());
    }
    fn every_line(memory: &mut [u8]) {
        walk(memory, memory.len() / 64, 64);
    }
    fn a_line_a_host_page(memory: &mut [u8]) {
        walk(memory, memory.len() / 4096, 4096);
    }
    // Bytes under 64 in no order: which function, of 64, is called next.
    fn targets(memory: &mut [u8]) {
        let mut state = 0x9e37_79b9_7f4a_7c15u64;
        for byte in memory.iter_mut() {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            *byte = (state >> 32) as u8 & 63;
        }
    }
    // Bytes in no order: which function, of a whole table, is called
    // next.
    fn scattered(memory: &mut [u8]) {
        let mut state = 0x9e37_79b9_7f4a_7c15u64;
        for byte in memory.iter_mut() {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            *byte = (state >> 32) as u8;
        }
    }
    fn written(memory: &mut [u8]) {
        memory.fill(1);
    }
    // Numbers under `bound` in no order, two bytes each.
    fn numbers_under(memory: &mut [u8], bound: u64) {
        let mut state = 0x9e37_79b9_7f4a_7c15u64;
        for pair in memory.chunks_exact_mut(2) {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            pair.copy_from_slice(&(((state >> 32) % bound) as u16).to_le_bytes());
        }
    }
    // Which arm of the `br_table` is next, and which leaf of the branches.
    fn arms(memory: &mut [u8]) {
        numbers_under(memory, ARMS as u64);
    }
    fn leaves(memory: &mut [u8]) {
        numbers_under(memory, LEAVES as u64);
    }
    // Which of `count` functions each of the `CALLED` calls of a line is
    // of: every function as often as any other, in turn, or (drawn) in
    // no order.
    fn called(count: usize, drawn: bool) -> Vec<usize> {
        let mut order: Vec<usize> = (0..CALLED).map(|call| call % count).collect();
        if drawn {
            let mut state = 0x9e37_79b9_7f4a_7c15u64;
            for place in (1..CALLED).rev() {
                state ^= state << 13;
                state ^= state >> 7;
                state ^= state << 17;
                order.swap(place, (state >> 16) as usize % (place + 1));
            }
        }
        order
    }
    // Two-way branches on `$x` that end at the leaf of its number, of the
    // numbers from `low` up to `high`: each `if` halves what is left, so
    // a leaf of 16,384 is come to by 14 of them, 4 units each (the local,
    // the constant, the comparison, the `if`).
    fn branches(low: usize, high: usize, leaf: &dyn Fn(usize) -> String, text: &mut String) {
        if high - low == 1 {
            text.push_str(&leaf(low));
        } else {
            let middle = (low + high) / 2;
            text.push_str(&format!(
                "(if (i32.lt_u (local.get $x) (i32.const {middle})) (then "
            ));
            branches(low, middle, leaf, text);
            text.push_str(") (else ");
            branches(middle, high, leaf, text);
            text.push_str("))\n");
        }
    }

    let loads = |pages: usize, rounds: u64| {
        format!(
            r#"(module (memory (export "memory") {pages})
                 (global $out (mut i32) (i32.const 0))
                 {})"#,
            run(
                "(local $p i32)",
                "",
                &format!(
                    "(local.set $p {})",
                    nest("(local.get $p)", 64, &|inner| format!("(i32.load {inner})"))
                ),
                "(global.set $out (local.get $p))",
                rounds
            )
        )
    };
    // The largest dividend there is by a divisor under 65, and that
    // quotient by 3: two divisions with quotients of 58 bits and more,
    // each waiting for the one before. (The operands come from globals
    // that can be set, so that none is a constant to the compiler.)
    let divisions = |rounds: u64| {
        format!(
            r#"(module
                 (global $big (mut i64) (i64.const -1))
                 (global $small (mut i64) (i64.const 3))
                 (global $out (mut i64) (i64.const 0))
                 {})"#,
            run(
                "(local $v i64) (local $big i64) (local $small i64)",
                "(local.set $big (global.get $big)) (local.set $small (global.get $small))
                 (local.set $v (i64.const 1))",
                &format!(
                    "(local.set $v {})",
                    nest("(local.get $v)", 16, &|inner| {
                        format!(
                        "(i64.div_u (local.get $big) (i64.clz (i64.rem_u {inner} (local.get $small))))"
                    )
                    })
                ),
                "(global.set $out (local.get $v))",
                rounds
            )
        )
    };
    // 64 functions that each give back the address after the one they
    // are handed; which is called hangs on the byte at that address.
    let indirect = |rounds: u64| {
        let functions: String = (0..64)
            .map(|i| format!("(func $f{i} (type $t) (i32.add (local.get 0) (i32.const 1)))\n"))
            .collect();
        let names: String = (0..64).map(|i| format!("$f{i} ")).collect();
        format!(
            r#"(module (memory (export "memory") 2)
                 (type $t (func (param i32) (result i32)))
                 (table 64 funcref)
                 (elem (i32.const 0) {names})
                 {functions}
                 (global $out (mut i32) (i32.const 0))
                 {})"#,
            run(
                "(local $p i32)",
                "",
                &format!(
                    "{} (local.set $p (i32.and (local.get $p) (i32.const 65535)))",
                    "(local.set $p (call_indirect (type $t) (local.get $p) (i32.load8_u (local.get $p))))"
                        .repeat(16)
                ),
                "(global.set $out (local.get $p))",
                rounds
            )
        )
    };
    // A table as large as the limits for proofs allow, every element
    // another function, each of which gives back the address two after
    // the one it is handed; which is called hangs on the two bytes at
    // that address, which are in no order: neither the element nor the
    // function it names is one the processor has at hand or can foresee.
    let indirect_of_a_whole_table = |rounds: u64| {
        let functions: String = (0..elements)
            .map(|i| format!("(func $f{i} (type $t) (i32.add (local.get 0) (i32.const 2)))\n"))
            .collect();
        let names: String = (0..elements).map(|i| format!("$f{i} ")).collect();
        format!(
            r#"(module (memory (export "memory") 2)
                 (type $t (func (param i32) (result i32)))
                 (table {elements} funcref)
                 (elem (i32.const 0) {names})
                 {functions}
                 (global $out (mut i32) (i32.const 0))
                 {})"#,
            run(
                "(local $p i32)",
                "",
                &format!(
                    "{} (local.set $p (i32.and (local.get $p) (i32.const 65534)))",
                    format!(
                        "(local.set $p (call_indirect (type $t) (local.get $p)
                           (i32.and (i32.load16_u (local.get $p)) (i32.const {}))))",
                        elements - 1
                    )
                    .repeat(16)
                ),
                "(global.set $out (local.get $p))",
                rounds
            )
        )
    };
    // THE WALK OF THE LOADS WITH A STORE AT EVERY PLACE IT COMES TO: 4
    // bytes are stored 8 bytes after the address that was read there, so
    // the addresses stay as they were written. What is stored is another
    // number every round.
    let stores_by_the_walk = |pages: usize, rounds: u64| {
        format!(
            r#"(module (memory (export "memory") {pages})
                 (global $out (mut i32) (i32.const 0))
                 {})"#,
            run(
                "(local $p i32)",
                "",
                &"(i32.store offset=8 (local.tee $p (i32.load (local.get $p))) (local.get $n))"
                    .repeat(64),
                "(global.set $out (local.get $p))",
                rounds
            )
        )
    };
    // STORES ALONE, at one place in every 4 KiB: no load gives the
    // address. Each is 37 places on from the last, an odd number of
    // them, so every place is come to before the first comes again; the
    // address is reckoned from the last and is no constant to the
    // compiler.
    let stores_reckoned = |pages: usize, rounds: u64| {
        let (step, mask) = (37 * 4096, pages * 65536 - 4096);
        format!(
            r#"(module (memory (export "memory") {pages})
                 (global $out (mut i32) (i32.const 0))
                 {})"#,
            run(
                "(local $p i32)",
                "",
                &format!(
                    "(i32.store
                       (local.tee $p
                         (i32.and (i32.add (local.get $p) (i32.const {step})) (i32.const {mask})))
                       (local.get $n))"
                )
                .repeat(64),
                "(global.set $out (local.get $p))",
                rounds
            )
        )
    };
    // The same stores with the addresses as constants of the code, every
    // place once a round in a drawn order: 3 units a store, the fewest
    // there are.
    //
    // `across`: the stores are 2 bytes before the end of every so many
    // bytes but the last (4 KiB, or 16 KiB, which is a page of one of
    // the hosts), so that the 4 bytes of each lie in two lines of the
    // cache and in two pages of a host.
    let stores_at_constants = |pages: usize, across: Option<usize>, rounds: u64| {
        let apart = across.unwrap_or(4096);
        let places = pages * 65536 / apart;
        assert!(places.is_power_of_two());
        let stores: String = (0..places)
            .map(|place| ((place * 0x4_e6d5 + 0x3_39b1) & (places - 1)) * apart)
            .filter(|at| across.is_none() || at + apart < pages * 65536)
            .map(|at| {
                let at = if across.is_some() { at + apart - 2 } else { at };
                format!("(i32.store (i32.const {at}) (local.get $n))\n")
            })
            .collect();
        format!(
            r#"(module (memory (export "memory") {pages}) {})"#,
            run("", "", &stores, "", rounds)
        )
    };
    // DIRECT CALLS OF MANY FUNCTIONS IN NO ORDER: the twin of the call
    // through a whole table, without the table.
    //
    // `ARMS` functions, each called from an arm of its own of one
    // `br_table`; which arm hangs on the two bytes at the address, which
    // are in no order. Every block around the `br_table` is entered again
    // each time, and a `block` counts a unit: a `br_table` of so many
    // arms is not come to for less than as many units.
    let direct_through_a_br_table = |rounds: u64| {
        let functions: String = (0..ARMS)
            .map(|i| {
                format!(
                    "(func $f{i} (param i32) (result i32) (i32.add (local.get 0) (i32.const 2)))\n"
                )
            })
            .collect();
        let opened: String = (0..ARMS).rev().map(|i| format!("block $a{i}\n")).collect();
        let labels: String = (0..ARMS).map(|i| format!("$a{i} ")).collect();
        let ends: String = (0..ARMS)
            .map(|i| format!("end\n(local.set $p (call $f{i} (local.get $p)))\nbr $out\n"))
            .collect();
        format!(
            r#"(module (memory (export "memory") 2)
                 {functions}
                 (global $out (mut i32) (i32.const 0))
                 {})"#,
            run(
                "(local $p i32)",
                "",
                &format!(
                    "block $out
                     {opened}
                     (br_table {labels} $out (i32.load16_u (local.get $p)))
                     {ends}
                     end
                     (local.set $p (i32.and (local.get $p) (i32.const 65534)))"
                ),
                "(global.set $out (local.get $p))",
                rounds
            )
        )
    };
    // `LEAVES` functions, each called from a place of its own that is
    // come to by two-way branches on the two bytes at the address, which
    // are in no order: no branch can be foreseen and no function is
    // called by an order.
    let direct_by_branches = |rounds: u64| {
        let functions: String = (0..LEAVES)
            .map(|i| {
                format!(
                    "(func $f{i} (param i32) (result i32) (i32.add (local.get 0) (i32.const 2)))\n"
                )
            })
            .collect();
        let mut found = String::new();
        branches(
            0,
            LEAVES,
            &|i| format!("(local.set $p (call $f{i} (local.get $p)))"),
            &mut found,
        );
        format!(
            r#"(module (memory (export "memory") 2)
                 {functions}
                 (global $out (mut i32) (i32.const 0))
                 {})"#,
            run(
                "(local $p i32) (local $x i32)",
                "",
                &format!(
                    "(local.set $x (i32.load16_u (local.get $p)))
                     {found}
                     (local.set $p (i32.and (local.get $p) (i32.const 65534)))"
                ),
                "(global.set $out (local.get $p))",
                rounds
            )
        )
    };
    // The same branches with no call: each of the `LEAVES` places sets a
    // number of its own. What the branches take by themselves.
    let branches_alone = |rounds: u64| {
        let mut found = String::new();
        branches(
            0,
            LEAVES,
            &|i| format!("(local.set $v (i32.const {i}))"),
            &mut found,
        );
        format!(
            r#"(module (memory (export "memory") 2)
                 (global $out (mut i32) (i32.const 0))
                 {})"#,
            run(
                "(local $p i32) (local $x i32) (local $v i32)",
                "",
                &format!(
                    "(local.set $x (i32.load16_u (local.get $p)))
                     {found}
                     (local.set $p
                       (i32.and (i32.add (local.get $p) (i32.const 2)) (i32.const 65534)))"
                ),
                "(global.set $out (i32.add (local.get $p) (local.get $v)))",
                rounds
            )
        )
    };
    // A LINE OF `CALLED` CALLS, as many as a module may have functions
    // beside `run`, of `count` functions that do nothing: 2 units a call
    // (the call, and the function that begins) and no branch between
    // them. The functions are called in turn, in the order they lie in,
    // or each call is of one that is drawn: the code called next is then
    // not the code that lies next. The line itself is the same code
    // whatever the count; what differs is how much code it calls into.
    let direct_in_a_line = |count: usize, drawn: bool, rounds: u64| {
        let functions: String = (0..count).map(|i| format!("(func $f{i})\n")).collect();
        let calls: String = called(count, drawn)
            .iter()
            .map(|i| format!("(call $f{i})\n"))
            .collect();
        format!("(module {functions} {})", run("", "", &calls, "", rounds))
    };
    // THE TWIN OF THAT LINE THROUGH A TABLE: every call is a
    // `call_indirect` of an element that is a constant of the code and
    // is drawn, in a table of `count` elements, each another function
    // that does nothing. 2 units a call beside the `call_indirect` (the
    // constant, and the function that begins). No load gives the element
    // and no call waits for the last: what is left is the table and the
    // code the calls go to.
    let indirect_in_a_line = |count: usize, rounds: u64| {
        let functions: String = (0..count).map(|i| format!("(func $f{i})\n")).collect();
        let names: String = (0..count).map(|i| format!("$f{i} ")).collect();
        let calls: String = called(count, true)
            .iter()
            .map(|i| format!("(call_indirect (type $t) (i32.const {i}))\n"))
            .collect();
        format!(
            r#"(module (type $t (func))
                 (table {count} funcref)
                 (elem (i32.const 0) {names})
                 {functions}
                 {})"#,
            run("", "", &calls, "", rounds)
        )
    };
    // A CHAIN OF CALLS: `count` functions, each of which calls one other
    // and does nothing else, and the last calls none. A round goes down
    // through all of them and comes back up: 2 units a function (the
    // call, and the function that begins). Which function a function
    // calls is drawn, so neither the code a call goes to nor the code it
    // comes back to lies beside the code that ran last; and a call that
    // comes back so far down is not one a processor keeps the way back
    // of. `through_a_table`: every call is a `call_indirect` of an
    // element that is a constant, one unit more a function.
    let calls_in_a_chain = |count: usize, through_a_table: bool, rounds: u64| {
        let mut order: Vec<usize> = (0..count).collect();
        let mut state = 0x9e37_79b9_7f4a_7c15u64;
        for place in (1..count).rev() {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            order.swap(place, (state >> 16) as usize % (place + 1));
        }
        let mut calls: Vec<Option<usize>> = vec![None; count];
        for pair in order.windows(2) {
            calls[pair[0]] = Some(pair[1]);
        }
        let functions: String = calls
            .iter()
            .enumerate()
            .map(|(i, of)| match of {
                Some(next) if through_a_table => {
                    format!("(func $f{i} (call_indirect (type $t) (i32.const {next})))\n")
                }
                Some(next) => format!("(func $f{i} (call $f{next}))\n"),
                None => format!("(func $f{i})\n"),
            })
            .collect();
        let table = if through_a_table {
            let names: String = (0..count).map(|i| format!("$f{i} ")).collect();
            format!("(table {count} funcref) (elem (i32.const 0) {names})")
        } else {
            String::new()
        };
        format!(
            "(module (type $t (func)) {table} {functions} {})",
            run("", "", &format!("(call $f{})", order[0]), "", rounds)
        )
    };
    // One function that does nothing, called 64 times a round: what a
    // call takes where all the code is at hand.
    let direct_at_hand = |rounds: u64| {
        format!(
            "(module (func $f) {})",
            run("", "", &"(call $f)".repeat(64), "", rounds)
        )
    };
    // JUMPS OVER CODE THAT IS NEVER RUN. A `br_if` that is always taken,
    // on a number that is no constant to the compiler, leaves its block
    // over `filler` stores that never run: the code that runs next lies
    // that much code further on. 3 units a jump (the block, the local,
    // the `br_if`), `jumps` of them a round, in as many functions as
    // their bytes need (`max_code_bytes` a function; a store is 8 bytes
    // of a body and a jump 7).
    //
    // `by`: the operator that jumps. An `if` whose condition is never 0
    // and whose other arm is empty, the stores being its `else`: the
    // same jump for 2 units (the local, the `if`), the fewest a jump
    // over code has, 6 bytes. A `br_table` whose number is always past
    // its one entry, so that it leaves two blocks where the entry leaves
    // one: 4 units (the two blocks, the local, the `br_table`), 12 bytes.
    let jumps_over_code = |by: &str, jumps: usize, filler: usize, rounds: u64| {
        let skipped: String = (0..filler)
            .map(|i| format!("i32.const {} local.get 0 i32.store\n", 8 * i))
            .collect();
        let (jump, bytes) = match by {
            "br_if" => (format!("block local.get 0 br_if 0\n{skipped}end\n"), 7),
            "if" => (format!("local.get 0 if else\n{skipped}end\n"), 6),
            "br_table" => (
                format!("block block local.get 0 br_table 0 1 end\n{skipped}end\n"),
                12,
            ),
            other => panic!("no jump by {other}"),
        };
        let in_a_function = (limit.max_code_bytes as usize - 64) / (bytes + 8 * filler);
        let functions = jumps.div_ceil(in_a_function);
        assert!(functions * (bytes + 8 * filler) * in_a_function < limit.max_module_bytes as usize);
        let bodies: String = (0..functions)
            .map(|i| {
                let here = in_a_function.min(jumps - i * in_a_function);
                format!("(func $j{i} (param i32)\n{})\n", jump.repeat(here))
            })
            .collect();
        let called: String = (0..functions)
            .map(|i| format!("(call $j{i} (local.get $one))\n"))
            .collect();
        format!(
            r#"(module (memory (export "memory") 1)
                 (global $one (mut i32) (i32.const 1))
                 {bodies}
                 {})"#,
            run(
                "(local $one i32)",
                "(local.set $one (global.get $one))",
                &called,
                "",
                rounds
            )
        )
    };
    // PLAIN OPERATORS IN MORE CODE THAN A PROCESSOR KEEPS AT HAND. No
    // operator here has a weight and none is run twice in a round: a
    // round is `functions` calls, each of a function that is one line of
    // `in_a_function` steps with no branch in it. A step multiplies the
    // value by a 64-bit constant and takes an exclusive or with another,
    // 4 units, each step waiting for the last; the constants are a
    // step's own, and they are code (24 bytes of a body a step). With
    // bodies as long as the limits for proofs allow (`max_code_bytes`)
    // and as many of them as a module's bytes hold (`max_module_bytes`),
    // the code of a round is several times what a processor keeps beside
    // its core; with one short body the same steps are run from code at
    // hand. (A line of constants set to globals shows nothing: the
    // compiler leaves out every one but the last of a global.)
    let plain_in_a_line = |in_a_function: usize, functions: usize, rounds: u64| {
        let mut state = 0x9e37_79b9_7f4a_7c15u64;
        let mut drawn = || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state
        };
        let bodies: String = (0..functions)
            .map(|i| {
                let steps: String = (0..in_a_function)
                    .map(|_| {
                        format!(
                            "i64.const {:#x} i64.mul i64.const {:#x} i64.xor\n",
                            drawn() | 1,
                            drawn()
                        )
                    })
                    .collect();
                format!("(func $l{i} (param i64) (result i64) local.get 0\n{steps})\n")
            })
            .collect();
        let calls: String = (0..functions)
            .map(|i| format!("(local.set $x (call $l{i} (local.get $x)))\n"))
            .collect();
        format!(
            r#"(module
                 (global $x (mut i64) (i64.const 1))
                 {bodies}
                 {})"#,
            run(
                "(local $x i64)",
                "(local.set $x (global.get $x))",
                &calls,
                "(global.set $x (local.get $x))",
                rounds
            )
        )
    };
    let deep = |depth: u64, rounds: u64| {
        format!(
            r#"(module
                 (func $down (param i32) (result i32)
                   (if (result i32) (local.get 0)
                     (then (i32.add (call $down (i32.sub (local.get 0) (i32.const 1))) (i32.const 1)))
                     (else (i32.const 0))))
                 (global $out (mut i32) (i32.const 0))
                 {})"#,
            run(
                "",
                "",
                &format!("(global.set $out (call $down (i32.const {depth})))"),
                "",
                rounds
            )
        )
    };
    // (a memory of one page asked for as many more as the limits allow)
    let grow_refused = |allowed: usize, rounds: u64| {
        format!(
            r#"(module (memory (export "memory") 1) {})"#,
            run(
                "",
                "",
                &format!("(drop (memory.grow (i32.const {allowed})))").repeat(8),
                "",
                rounds
            )
        )
    };
    let size = |rounds: u64| {
        format!(
            r#"(module (memory (export "memory") 1)
                 (global $out (mut i64) (i64.const 0))
                 {})"#,
            run(
                "(local $v i64)",
                "",
                &"(local.set $v (i64.add (local.get $v) (i64.extend_i32_u (memory.size))))"
                    .repeat(16),
                "(global.set $out (local.get $v))",
                rounds
            )
        )
    };
    let fill = |pages: usize, rounds: u64| {
        format!(
            r#"(module (memory (export "memory") {pages}) {})"#,
            run(
                "",
                "",
                &format!(
                    "(memory.fill (i32.const 0) (local.get $n) (i32.const {}))",
                    pages * 65536
                ),
                "",
                rounds
            )
        )
    };
    let copy = |pages: usize, rounds: u64| {
        let half = pages * 65536 / 2;
        format!(
            r#"(module (memory (export "memory") {pages}) {})"#,
            run(
                "",
                "",
                &format!("(memory.copy (i32.const {half}) (i32.const 0) (i32.const {half}))"),
                "",
                rounds
            )
        )
    };

    // One operator of two operands 64 times over, each waiting for the
    // last: what an operator that waits takes, and nothing else. (The
    // other operand comes from a global that can be set.)
    let waiting = |operator: &str, rounds: u64| {
        format!(
            r#"(module
                 (global $other (mut i64) (i64.const 0x9e3779b97f4a7c15))
                 (global $out (mut i64) (i64.const 0))
                 {})"#,
            run(
                "(local $v i64) (local $other i64)",
                "(local.set $other (global.get $other))",
                &format!(
                    "(local.set $v {})",
                    nest("(local.get $v)", 64, &|inner| format!(
                        "({operator} {inner} (local.get $other))"
                    ))
                ),
                "(global.set $out (local.get $v))",
                rounds
            )
        )
    };
    // An operator of one operand 64 times over: a unit an operator, with
    // no operator between that fetches an operand.
    let waiting_alone = |operator: &str, rounds: u64| {
        format!(
            r#"(module
                 (global $out (mut i64) (i64.const 0))
                 {})"#,
            run(
                "(local $v i64)",
                "(local.set $v (i64.const 0x9e3779b97f4a7c15))",
                &format!(
                    "(local.set $v {})",
                    nest("(local.get $v)", 64, &|inner| format!(
                        "({operator} {inner})"
                    ))
                ),
                "(global.set $out (local.get $v))",
                rounds
            )
        )
    };
    // The wide multiplication takes two values and gives two, so a line
    // of them needs no operator between: each multiplies the two halves
    // the last gave and waits for both. A unit a multiplication, and 12 a
    // round beside (the loop's 8, the two halves fetched and kept). The
    // halves run to nothing within the first round, so the row is of a
    // multiplication of nothing by nothing; `wide_kept` is the same
    // operator on values that stay.
    let wide = |operator: &str, line: usize, rounds: u64| {
        format!(
            r#"(module
                 (global $other (mut i64) (i64.const 0x9e3779b97f4a7c15))
                 (global $out (mut i64) (i64.const 0))
                 {})"#,
            run(
                "(local $low i64) (local $high i64)",
                "(local.set $low (global.get $other)) (local.set $high (global.get $other))",
                &format!(
                    "(local.get $low) (local.get $high) {} (local.set $high) (local.set $low)",
                    format!("{operator} ").repeat(line)
                ),
                "(global.set $out (i64.xor (local.get $low) (local.get $high)))",
                rounds
            )
        )
    };
    // The wide multiplication by a number that stays, 64 times over, its
    // two halves made one for the next (`i64.xor`): 3 units a
    // multiplication, each waiting for the last, on values that do not
    // run to nothing.
    let wide_kept = |operator: &str, rounds: u64| {
        format!(
            r#"(module
                 (global $other (mut i64) (i64.const 0x9e3779b97f4a7c15))
                 (global $out (mut i64) (i64.const 0))
                 {})"#,
            run(
                "(local $v i64) (local $other i64)",
                "(local.set $other (global.get $other)) (local.set $v (global.get $other))",
                &format!(
                    "(local.get $v) {} (local.set $v)",
                    format!("(local.get $other) {operator} i64.xor ").repeat(64)
                ),
                "(global.set $out (local.get $v))",
                rounds
            )
        )
    };
    // A function with `locals` locals of 8 bytes that it does not use,
    // called 16 times a round: what its frame costs a call. (Parameters
    // and locals together are held to `max_function_locals`; a local of a
    // claim's code is of 8 bytes at the most.)
    let framed = |locals: usize, rounds: u64| {
        format!(
            r#"(module
                 (func $framed (param i64) (result i64) {}
                   (i64.add (local.get 0) (i64.const 1)))
                 (global $out (mut i64) (i64.const 0))
                 {})"#,
            if locals == 0 {
                String::new()
            } else {
                format!("(local {})", "i64 ".repeat(locals))
            },
            run(
                "(local $v i64)",
                "",
                &"(local.set $v (call $framed (local.get $v)))".repeat(16),
                "(global.set $out (local.get $v))",
                rounds
            )
        )
    };
    // A function that gives each of its `locals` locals of 8 bytes a
    // value of its own and reads every one of them after a call: every
    // one has to be kept in the frame over the call. A local costs the
    // 4 operators that set it and the 2 that read it.
    let kept = |locals: usize, rounds: u64| {
        format!(
            r#"(module
                 (func $leaf (param i64) (result i64)
                   (i64.add (local.get 0) (i64.const 1)))
                 (func $kept (param i64) (result i64) (local {})
                   {}
                   (local.set 0 (call $leaf (local.get 0)))
                   (local.get 0)
                   {})
                 (global $out (mut i64) (i64.const 0))
                 {})"#,
            "i64 ".repeat(locals),
            (1..=locals)
                .map(|i| format!("(local.set {i} (i64.add (local.get 0) (i64.const {i})))"))
                .collect::<String>(),
            (1..=locals)
                .map(|i| format!("(i64.add (local.get {i}))"))
                .collect::<String>(),
            run(
                "(local $v i64)",
                "",
                "(local.set $v (call $kept (local.get $v)))",
                "(global.set $out (local.get $v))",
                rounds
            )
        )
    };
    // A function that takes the most values a function may
    // (`max_function_params`) and gives back the most
    // (`max_function_results`), called 16 times a round: each call is
    // handed the results of the one before and as many more values as it
    // takes.
    let (most_in, most_out) = (
        limit.max_function_params as usize,
        limit.max_function_results as usize,
    );
    let carried = |rounds: u64| {
        let call = |handed: usize| {
            format!(
                "{} (call $many)",
                "(local.get $v) ".repeat(most_in - handed)
            )
        };
        format!(
            r#"(module
                 (func $many (param {}) (result {}) {})
                 (global $out (mut i64) (i64.const 0))
                 {})"#,
            "i64 ".repeat(most_in),
            "i64 ".repeat(most_out),
            (0..most_out)
                .map(|i| format!("(local.get {i}) "))
                .collect::<String>(),
            run(
                "(local $v i64)",
                "",
                &format!(
                    "{} {} (local.set $v) {}",
                    call(0),
                    call(most_out).repeat(15),
                    "(drop) ".repeat(most_out - 1)
                ),
                "(global.set $out (local.get $v))",
                rounds
            )
        )
    };
    // 8 bytes are stored and 8 bytes are loaded 4 bytes before them, so
    // that the load has half of what was just stored and cannot be
    // handed it; what is loaded is what is stored next.
    let straddled = |rounds: u64| {
        format!(
            r#"(module (memory (export "memory") 1) {})"#,
            run(
                "",
                "",
                &"(i64.store (i32.const 64) (i64.load (i32.const 60)))".repeat(16),
                "",
                rounds
            )
        )
    };
    // The same with a value that is another each time (after a few
    // rounds the bytes above only move a value that no longer changes,
    // which a processor may foresee): 8 bytes are loaded at `from`,
    // multiplied, and stored at 64. From 68 the load has the upper half
    // of what was just stored; from 64 it has all of it.
    let straddled_product = |from: u32, rounds: u64| {
        format!(
            r#"(module (memory (export "memory") 1)
                 (global $by (mut i64) (i64.const 0x9e3779b97f4a7c15))
                 {})"#,
            run(
                "(local $by i64)",
                "(local.set $by (global.get $by))",
                &format!(
                    "(i64.store (i32.const 64)
                       (i64.mul (i64.load (i32.const {from})) (local.get $by)))"
                )
                .repeat(16),
                "",
                rounds
            )
        )
    };
    // An operator that has a size or that the compiled code may ask the
    // engine for, at the least it can be asked: 8 times a round. What is
    // counted by its size counts nothing or one here. (`$one` is 1 and
    // `$none` is 0, and neither is a constant to the compiler.)
    let asked_of_the_engine = |once: &str, rounds: u64| {
        format!(
            r#"(module (memory (export "memory") 1)
                 (table $t 1 funcref)
                 (func $f)
                 (elem $e func $f)
                 (data $d "d")
                 (global $one (mut i32) (i32.const 1))
                 (global $none (mut i32) (i32.const 0))
                 {})"#,
            run(
                "(local $one i32) (local $none i32)",
                "(local.set $one (global.get $one)) (local.set $none (global.get $none))",
                &once.repeat(8),
                "",
                rounds
            )
        )
    };
    // THE SAME KIND OF OPERATOR AT PLACES THAT ARE NOT AT HAND: asked 128
    // times a round for one byte or one element, each time at another
    // place whose number is a constant of the code. Of the memory, the
    // places are one in every 4 KiB of the 8 pages, 128 of them; of a
    // table as large as the limits for proofs allow, one element in
    // every 512, which is 4 KiB of the table's own memory, 16 of them.
    // `once` is handed two places, for an operator that has a source.
    // (`$one` is 1 and `$two` is 2, and neither is a constant to the
    // compiler; `$v` is a number to add to.)
    let asked_at_places =
        |once: &dyn Fn(usize, usize) -> String, of_the_table: bool, rounds: u64| {
            let (places, apart) = if of_the_table {
                (elements / 512, 512)
            } else {
                (DEFAULT_PAGES * 65536 / 4096, 4096)
            };
            assert!(places.is_power_of_two());
            let asks: String = (0..128usize)
                .map(|ask| {
                    let to = ((ask * 0x4_e6d5 + 0x3_39b1) & (places - 1)) * apart;
                    let from = ((ask * 0x2_c9b5 + 0x1_0007) & (places - 1)) * apart;
                    once(to, from) + "\n"
                })
                .collect();
            format!(
                r#"(module (memory (export "memory") {DEFAULT_PAGES})
                 (table $t {elements} funcref)
                 (func $f)
                 (elem $e func $f)
                 (data $d "da")
                 (global $one (mut i32) (i32.const 1))
                 (global $two (mut i32) (i32.const 2))
                 (global $v (mut i32) (i32.const 0))
                 {})"#,
                run(
                    "(local $one i32) (local $two i32) (local $v i32)",
                    "(local.set $one (global.get $one)) (local.set $two (global.get $two))",
                    &asks,
                    "(global.set $v (local.get $v))",
                    rounds
                )
            )
        };

    let runtime = Runtime::<()>::with_engine(
        EngineHandle::new(
            EngineOptions::pooled(FloatProfile::Strict, false, 64).metered_every_operator(),
        )
        .unwrap(),
        &[],
    )
    .unwrap();
    // One run of a module's `run`, as often as is asked: the count of one
    // run and the median of the times. The module is admitted as a
    // claim's code is, under limits for proofs that allow `allowed` pages,
    // and its instance is held to them.
    let measure = |text: &str, allowed: usize, prepare: fn(&mut [u8]), runs: usize| {
        let wasm = wat::parse_str(text).unwrap();
        let mut options = VmOptions::default();
        options.max_pages = allowed as u32;
        let admitted = admit_for_a_claim(&wasm, &options, 0, Scope::Module)
            .unwrap_or_else(|refusal| panic!("a row that is no claim's code: {refusal}"));
        let module = runtime
            .engine()
            .compile_metered(&wasm, &admitted.costs, None)
            .unwrap();
        let mut instance = runtime
            .instantiate(&module, (), InstanceLimits::of(&options))
            .unwrap();
        instance.set_fuel(AMPLE);
        instance.gate_grows(PAGE);
        instance.init_without_start(limit.max_stack_bytes)?;
        prepare(instance.memory_mut());
        let held = instance.memory().len();
        instance.call_void("run")?;
        let mut times = Vec::new();
        let mut gas = None;
        for _ in 0..runs {
            instance.set_fuel(AMPLE);
            let began = Instant::now();
            instance.call_void("run")?;
            times.push(began.elapsed());
            let used = AMPLE - instance.fuel().unwrap();
            // The count of a run is the same every time
            assert_eq!(*gas.get_or_insert(used), used);
        }
        // (no row grows its memory: the one that asks is refused)
        assert_eq!(instance.memory().len(), held);
        times.sort();
        Ok::<_, CallError>((gas.unwrap(), times[times.len() / 2]))
    };
    // The deepest the stack a claim's code is given goes, by halves
    let depth = (0..8)
        .map(|halved| 32768u64 >> halved)
        .find(|depth| measure(&deep(*depth, 1), DEFAULT_PAGES, nothing, 1).is_ok())
        .expect("a depth the stack holds");

    let row =
        |name: &str, module: String, allowed: usize, prepare: fn(&mut [u8]), rounds: u64| Row {
            name: name.to_string(),
            module,
            allowed,
            prepare,
            rounds,
        };
    // UNDER THE DEFAULT LIMITS FOR PROOFS.
    let mut rows = Vec::new();
    // The walk within memories up to the default: where the caches of the
    // processor end.
    for held in [1usize, 2, 4, DEFAULT_PAGES] {
        rows.push(row(
            &format!("i32.load, each of the address the last gave: every 64 bytes of {held} pages"),
            loads(held, 20_000),
            DEFAULT_PAGES,
            every_line,
            20_000,
        ));
    }
    let frame = limit.max_function_locals as usize - 1;
    rows.extend([
        row(
            &format!("the same, one place in every 4 KiB of the {DEFAULT_PAGES} pages"),
            loads(DEFAULT_PAGES, 20_000),
            DEFAULT_PAGES,
            a_line_a_host_page,
            20_000,
        ),
        row(
            "the same, each load across the end of a 4 KiB (two lines, two host pages)",
            loads(DEFAULT_PAGES, 20_000),
            DEFAULT_PAGES,
            across_the_ends,
            20_000,
        ),
        row(
            "the same, each load across the end of a 16 KiB",
            loads(DEFAULT_PAGES, 20_000),
            DEFAULT_PAGES,
            across_the_ends_of_16,
            20_000,
        ),
        row(
            "that walk with an i32.store at every place it comes to, 64 a round",
            stores_by_the_walk(DEFAULT_PAGES, 20_000),
            DEFAULT_PAGES,
            a_line_a_host_page,
            20_000,
        ),
        row(
            "i32.store alone at one place in every 4 KiB, the address reckoned, 64 a round",
            stores_reckoned(DEFAULT_PAGES, 20_000),
            DEFAULT_PAGES,
            nothing,
            20_000,
        ),
        row(
            "i32.store at every such place once, the addresses constants in a drawn order",
            stores_at_constants(DEFAULT_PAGES, None, 20_000),
            DEFAULT_PAGES,
            nothing,
            20_000,
        ),
        row(
            "the same stores, each across the end of a 4 KiB (two lines, two host pages)",
            stores_at_constants(DEFAULT_PAGES, Some(4096), 20_000),
            DEFAULT_PAGES,
            nothing,
            20_000,
        ),
        row(
            "the same stores, each across the end of a 16 KiB",
            stores_at_constants(DEFAULT_PAGES, Some(16384), 20_000),
            DEFAULT_PAGES,
            nothing,
            20_000,
        ),
        row(
            "i64.div_u and i64.rem_u in turn, quotients of 58 bits and more",
            divisions(50_000),
            DEFAULT_PAGES,
            nothing,
            50_000,
        ),
        row(
            "call_indirect, 16 a round, which of 64 functions hangs on the last",
            indirect(50_000),
            DEFAULT_PAGES,
            targets,
            50_000,
        ),
        row(
            &format!(
                "call_indirect, 16 a round, through a table of {elements}, each another function"
            ),
            indirect_of_a_whole_table(50_000),
            DEFAULT_PAGES,
            scattered,
            50_000,
        ),
        row(
            &format!("call from one of {ARMS} arms of a br_table, each another function"),
            direct_through_a_br_table(50_000),
            DEFAULT_PAGES,
            arms,
            50_000,
        ),
        row(
            &format!("call of one of {LEAVES} functions, found by 14 branches in no order"),
            direct_by_branches(50_000),
            DEFAULT_PAGES,
            leaves,
            50_000,
        ),
        row(
            &format!("the 14 branches in no order to one of {LEAVES} places, no call"),
            branches_alone(50_000),
            DEFAULT_PAGES,
            leaves,
            50_000,
        ),
        row(
            "call of one function that does nothing, 64 a round",
            direct_at_hand(200_000),
            DEFAULT_PAGES,
            nothing,
            200_000,
        ),
        row(
            &format!("a line of {CALLED} calls of {CALLED} functions that do nothing, in turn"),
            direct_in_a_line(CALLED, false, 200),
            DEFAULT_PAGES,
            nothing,
            200,
        ),
    ]);
    for count in [1usize, 64, 1024, 4096, CALLED] {
        rows.push(row(
            &format!("the same line, each call of one of {count} functions that is drawn"),
            direct_in_a_line(count, true, 200),
            DEFAULT_PAGES,
            nothing,
            200,
        ));
    }
    for count in [1usize, 64, elements] {
        rows.push(row(
            &format!("that line as call_indirect, each of a drawn one of {count} elements"),
            indirect_in_a_line(count, 200),
            DEFAULT_PAGES,
            nothing,
            200,
        ));
    }
    rows.extend([
        row(
            &format!("a chain of {CALLED} functions, each a call of another that is drawn"),
            calls_in_a_chain(CALLED, false, 100),
            DEFAULT_PAGES,
            nothing,
            100,
        ),
        row(
            &format!("a chain of {elements} functions, each a call_indirect of a drawn other"),
            calls_in_a_chain(elements, true, 100),
            DEFAULT_PAGES,
            nothing,
            100,
        ),
        row(
            "a chain of 64 functions, each a call of another that is drawn",
            calls_in_a_chain(64, false, 20_000),
            DEFAULT_PAGES,
            nothing,
            20_000,
        ),
    ]);
    // As many bodies of the longest a claim's code may have as a module's
    // bytes hold, one being left for the rest of the module.
    let bodies = (limit.max_module_bytes / limit.max_code_bytes) as usize - 1;
    let longest = limit.max_code_bytes as usize - 64;
    rows.extend([
        row(
            "64 products and exclusive ors by 64-bit constants, each of the last",
            plain_in_a_line(64, 1, 100_000),
            DEFAULT_PAGES,
            nothing,
            100_000,
        ),
        row(
            &format!(
                "a line of {} of them in {bodies} functions, each run once a round",
                bodies * (longest / 24)
            ),
            plain_in_a_line(longest / 24, bodies, 20),
            DEFAULT_PAGES,
            nothing,
            20,
        ),
    ]);
    rows.extend([
        row(
            "br_if over 24 stores that never run, 30000 a round",
            jumps_over_code("br_if", 30_000, 24, 100),
            DEFAULT_PAGES,
            nothing,
            100,
        ),
        row(
            "br_if over 400 stores that never run, 2000 a round",
            jumps_over_code("br_if", 2_000, 400, 1_000),
            DEFAULT_PAGES,
            nothing,
            1_000,
        ),
        row(
            "if over 24 stores of an else that never runs, 30000 a round",
            jumps_over_code("if", 30_000, 24, 100),
            DEFAULT_PAGES,
            nothing,
            100,
        ),
        row(
            "if over 400 stores of an else that never runs, 2000 a round",
            jumps_over_code("if", 2_000, 400, 1_000),
            DEFAULT_PAGES,
            nothing,
            1_000,
        ),
        row(
            "if over 2 stores of an else that never runs, 100000 a round",
            jumps_over_code("if", 100_000, 2, 100),
            DEFAULT_PAGES,
            nothing,
            100,
        ),
        row(
            "br_if over 2 stores that never run, 100000 a round",
            jumps_over_code("br_if", 100_000, 2, 100),
            DEFAULT_PAGES,
            nothing,
            100,
        ),
        row(
            "br_table that leaves over 2 stores that never run, 100000 a round",
            jumps_over_code("br_table", 100_000, 2, 100),
            DEFAULT_PAGES,
            nothing,
            100,
        ),
        row(
            "br_table that leaves over 24 stores that never run, 30000 a round",
            jumps_over_code("br_table", 30_000, 24, 100),
            DEFAULT_PAGES,
            nothing,
            100,
        ),
        row(
            "calls and returns: a function that calls itself, a round a descent",
            deep(depth, 200),
            DEFAULT_PAGES,
            nothing,
            200,
        ),
        row(
            "memory.grow beyond the limits (refused: -1), 8 a round",
            grow_refused(DEFAULT_PAGES, 100_000),
            DEFAULT_PAGES,
            nothing,
            100_000,
        ),
        row(
            "memory.size added up, 16 a round (a plain unit)",
            size(1_000_000),
            DEFAULT_PAGES,
            nothing,
            1_000_000,
        ),
        row(
            &format!("memory.fill of {DEFAULT_PAGES} pages"),
            fill(DEFAULT_PAGES, 256),
            DEFAULT_PAGES,
            written,
            256,
        ),
        row(
            &format!(
                "memory.copy of {} pages onto the other {}",
                DEFAULT_PAGES / 2,
                DEFAULT_PAGES / 2
            ),
            copy(DEFAULT_PAGES, 256),
            DEFAULT_PAGES,
            written,
            256,
        ),
        row(
            "i64.add, each waiting for the last, 64 a round",
            waiting("i64.add", 200_000),
            DEFAULT_PAGES,
            nothing,
            200_000,
        ),
        row(
            "i64.mul, each waiting for the last, 64 a round",
            waiting("i64.mul", 200_000),
            DEFAULT_PAGES,
            nothing,
            200_000,
        ),
        row(
            "i64.mul_wide_u, each of the two halves the last gave, 1024 a round",
            wide("i64.mul_wide_u", 1024, 20_000),
            DEFAULT_PAGES,
            nothing,
            20_000,
        ),
        row(
            "i64.mul_wide_s, each of the two halves the last gave, 1024 a round",
            wide("i64.mul_wide_s", 1024, 20_000),
            DEFAULT_PAGES,
            nothing,
            20_000,
        ),
        row(
            "i64.mul_wide_u by a number that stays, its halves made one, 64 a round",
            wide_kept("i64.mul_wide_u", 200_000),
            DEFAULT_PAGES,
            nothing,
            200_000,
        ),
        row(
            "i64.mul_wide_s by a number that stays, its halves made one, 64 a round",
            wide_kept("i64.mul_wide_s", 200_000),
            DEFAULT_PAGES,
            nothing,
            200_000,
        ),
        row(
            "i64.popcnt, each of what the last gave, 64 a round",
            waiting_alone("i64.popcnt", 200_000),
            DEFAULT_PAGES,
            nothing,
            200_000,
        ),
        row(
            "i64.clz, each of what the last gave, 64 a round",
            waiting_alone("i64.clz", 200_000),
            DEFAULT_PAGES,
            nothing,
            200_000,
        ),
        row(
            "i64.ctz, each of what the last gave, 64 a round",
            waiting_alone("i64.ctz", 200_000),
            DEFAULT_PAGES,
            nothing,
            200_000,
        ),
        row(
            &format!("call of a function with {frame} locals of 8 bytes, 16 a round"),
            framed(frame, 200_000),
            DEFAULT_PAGES,
            nothing,
            200_000,
        ),
        row(
            "the same function with no local",
            framed(0, 200_000),
            DEFAULT_PAGES,
            nothing,
            200_000,
        ),
        row(
            &format!("call of a function that keeps {frame} locals over a call"),
            kept(frame, 5_000),
            DEFAULT_PAGES,
            nothing,
            5_000,
        ),
        row(
            &format!("call that takes {most_in} values and gives {most_out} back, 16 a round"),
            carried(50_000),
            DEFAULT_PAGES,
            nothing,
            50_000,
        ),
        row(
            "i64.store, then i64.load of half of it and 4 bytes before, 16 a round",
            straddled(100_000),
            DEFAULT_PAGES,
            nothing,
            100_000,
        ),
        row(
            "i64.store of a product, then i64.load of its upper half and 4 bytes after",
            straddled_product(68, 100_000),
            DEFAULT_PAGES,
            written,
            100_000,
        ),
        row(
            "the same, the load of the 8 bytes that were stored",
            straddled_product(64, 100_000),
            DEFAULT_PAGES,
            written,
            100_000,
        ),
    ]);
    // (A fill of nothing is asked of a place that was never written and
    // of one that was: a host's library may fill a short length by a
    // store under a mask, which is slow on some processors where the
    // place it would have stored to is not there to be written, and a
    // store of nothing never brings it there.)
    let fresh: fn(&mut [u8]) = nothing;
    rows.extend(
        [
            (
                "memory.fill of nothing, in memory never written",
                "(memory.fill (i32.const 64) (i32.const 1) (i32.const 0))",
                fresh,
            ),
            (
                "memory.fill of nothing, in memory that was written",
                "(memory.fill (i32.const 64) (i32.const 1) (i32.const 0))",
                written,
            ),
            (
                "memory.fill of nothing, its length no constant, never written",
                "(memory.fill (i32.const 64) (i32.const 1) (local.get $none))",
                fresh,
            ),
            (
                "memory.fill of one byte",
                "(memory.fill (i32.const 64) (i32.const 1) (i32.const 1))",
                fresh,
            ),
            (
                "memory.fill of one byte, the last of 4 KiB before memory never written",
                "(memory.fill (i32.const 4095) (i32.const 1) (i32.const 1))",
                fresh,
            ),
            (
                "memory.copy of one byte",
                "(memory.copy (i32.const 64) (i32.const 128) (i32.const 1))",
                fresh,
            ),
            (
                "memory.copy of one byte, its length no constant",
                "(memory.copy (i32.const 64) (i32.const 128) (local.get $one))",
                fresh,
            ),
            (
                "memory.copy of nothing, its length no constant, never written",
                "(memory.copy (i32.const 64) (i32.const 128) (local.get $none))",
                fresh,
            ),
            (
                "memory.init of nothing",
                "(memory.init $d (i32.const 64) (i32.const 0) (i32.const 0))",
                fresh,
            ),
            ("data.drop", "(data.drop $d)", fresh),
            ("elem.drop", "(elem.drop $e)", fresh),
            ("ref.func", "(drop (ref.func $f))", fresh),
            ("table.get", "(drop (table.get $t (i32.const 0)))", fresh),
            (
                "table.init of nothing",
                "(table.init $t $e (i32.const 0) (i32.const 0) (i32.const 0))",
                fresh,
            ),
            (
                "table.fill of nothing",
                "(table.fill $t (i32.const 0) (ref.null func) (i32.const 0))",
                fresh,
            ),
            (
                "table.grow beyond the limits (refused: -1)",
                "(drop (table.grow $t (ref.null func) (i32.const 8193)))",
                fresh,
            ),
        ]
        .map(|(name, once, prepare)| {
            row(
                &format!("{name}, 8 a round"),
                asked_of_the_engine(once, 100_000),
                DEFAULT_PAGES,
                prepare,
                100_000,
            )
        }),
    );
    // The byte before the end of the `span` bytes a place of the memory
    // lies in (of the first, for a place in the last): 2 bytes from
    // there lie in two lines of the cache and, where `span` is a page of
    // the host, in two of its pages.
    fn end_of(span: usize, place: usize) -> usize {
        (place / span + 1).min(DEFAULT_PAGES * 65536 / span - 1) * span - 1
    }
    let at_places: [(&str, &dyn Fn(usize, usize) -> String, bool); 13] = [
        (
            "memory.copy of 2 bytes across the end of a 4 KiB to across another",
            &|to: usize, from: usize| {
                format!(
                    "(memory.copy (i32.const {}) (i32.const {}) (i32.const 2))",
                    end_of(4096, to),
                    end_of(4096, from)
                )
            },
            false,
        ),
        (
            "memory.copy of 2 bytes across the end of a 16 KiB to across another",
            &|to: usize, from: usize| {
                format!(
                    "(memory.copy (i32.const {}) (i32.const {}) (i32.const 2))",
                    end_of(16384, to),
                    end_of(16384, from)
                )
            },
            false,
        ),
        (
            "memory.copy of 2 bytes across ends of 16 KiB, its length no constant",
            &|to: usize, from: usize| {
                format!(
                    "(memory.copy (i32.const {}) (i32.const {}) (local.get $two))",
                    end_of(16384, to),
                    end_of(16384, from)
                )
            },
            false,
        ),
        (
            "memory.init of 2 bytes across the end of a 4 KiB",
            &|to: usize, _: usize| {
                format!(
                    "(memory.init $d (i32.const {}) (i32.const 0) (local.get $two))",
                    end_of(4096, to)
                )
            },
            false,
        ),
        (
            "memory.init of 2 bytes across the end of a 16 KiB",
            &|to: usize, _: usize| {
                format!(
                    "(memory.init $d (i32.const {}) (i32.const 0) (local.get $two))",
                    end_of(16384, to)
                )
            },
            false,
        ),
        (
            "memory.copy of one byte from one place in every 4 KiB to another",
            &|to: usize, from: usize| {
                format!("(memory.copy (i32.const {to}) (i32.const {from}) (i32.const 1))")
            },
            false,
        ),
        (
            "memory.copy of one byte between such places, length no constant",
            &|to: usize, from: usize| {
                format!("(memory.copy (i32.const {to}) (i32.const {from}) (local.get $one))")
            },
            false,
        ),
        (
            "memory.init of one byte at one place in every 4 KiB",
            &|to: usize, _: usize| {
                format!("(memory.init $d (i32.const {to}) (i32.const 0) (local.get $one))")
            },
            false,
        ),
        (
            "table.set of one element in every 512 of the table",
            &|to: usize, _: usize| format!("(table.set $t (i32.const {to}) (ref.func $f))"),
            true,
        ),
        (
            "table.get of one element in every 512, and whether it is null",
            &|to: usize, _: usize| {
                format!(
                    "(local.set $v (i32.add (local.get $v)
                       (ref.is_null (table.get $t (i32.const {to})))))"
                )
            },
            true,
        ),
        (
            "table.fill of one element in every 512",
            &|to: usize, _: usize| {
                format!("(table.fill $t (i32.const {to}) (ref.func $f) (local.get $one))")
            },
            true,
        ),
        (
            "table.copy of one element in every 512 to another",
            &|to: usize, from: usize| {
                format!("(table.copy $t $t (i32.const {to}) (i32.const {from}) (local.get $one))")
            },
            true,
        ),
        (
            "table.init of one element in every 512",
            &|to: usize, _: usize| {
                format!("(table.init $t $e (i32.const {to}) (i32.const 0) (local.get $one))")
            },
            true,
        ),
    ];
    for (name, once, of_the_table) in at_places {
        rows.push(row(
            &format!("{name}, 128 a round"),
            asked_at_places(once, of_the_table, 20_000),
            DEFAULT_PAGES,
            written,
            20_000,
        ));
    }
    let by_default = rows.len();
    // ON A CHAIN THAT RAISED ITS LIMITS FOR PROOFS, up to the most they
    // may allow: the walk within larger memories, and the operators that
    // are counted by the byte over the whole of the largest.
    for held in [16usize, 32, 64, 128, 256, MOST_PAGES] {
        rows.push(row(
            &format!("i32.load, each of the address the last gave: every 64 bytes of {held} pages"),
            loads(held, 20_000),
            MOST_PAGES,
            every_line,
            20_000,
        ));
    }
    rows.extend([
        row(
            &format!("the same, one place in every 4 KiB of the {MOST_PAGES} pages"),
            loads(MOST_PAGES, 20_000),
            MOST_PAGES,
            a_line_a_host_page,
            20_000,
        ),
        row(
            &format!("memory.fill of {MOST_PAGES} pages"),
            fill(MOST_PAGES, 4),
            MOST_PAGES,
            written,
            4,
        ),
        row(
            &format!(
                "memory.copy of {} pages onto the other {}",
                MOST_PAGES / 2,
                MOST_PAGES / 2
            ),
            copy(MOST_PAGES, 4),
            MOST_PAGES,
            written,
            4,
        ),
    ]);
    println!(
        "the costliest standard checker's unit here ({UNIT}): {checker_unit} ns; \
         a descent is {depth} calls deep"
    );
    let mut most = (0f64, String::new());
    for (at, row) in rows.iter().enumerate() {
        if at == 0 || at == by_default {
            println!(
                "{}",
                if at == 0 {
                    format!("UNDER THE DEFAULT LIMITS FOR PROOFS ({DEFAULT_PAGES} pages):")
                } else {
                    format!(
                        "ON A CHAIN THAT RAISED ITS LIMITS FOR PROOFS (up to {MOST_PAGES} pages):"
                    )
                }
            );
            println!(
                "{:<80} {:>13} {:>13} {:>9} {:>9} {:>12}",
                "what a round is",
                "units a round",
                "ns a round",
                "ns a unit",
                "times it",
                "2^32 units s"
            );
        }
        let (gas, time) = measure(&row.module, row.allowed, row.prepare, RUNS).unwrap();
        let nanoseconds = time.as_secs_f64() * 1e9;
        let unit = nanoseconds / gas as f64;
        println!(
            "{:<80} {:>13.2} {:>13.1} {:>9.4} {:>9.1} {:>12.1}",
            row.name,
            gas as f64 / row.rounds as f64,
            nanoseconds / row.rounds as f64,
            unit,
            unit / checker_unit,
            unit * (1u64 << 32) as f64 / 1e9,
        );
        if at < by_default && unit > most.0 {
            most = (unit, row.name.clone());
        }
        if at + 1 == by_default {
            println!(
                "the most a unit took under the default limits: {:.4} ns ({})",
                most.0, most.1
            );
        }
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
