//! Where the engine's memory is: the address ranges of the linear memories
//! and of the compiled code, for the node's memory statistics
//! (`GET /native/admin/perf`, `psinode-http/src/perf.rs`). Node-local
//! bookkeeping: nothing here is read by anything that executes.
//!
//! The C++ node asks its engine for the same two lists
//! (`SharedState::linearMemorySpan`, `SharedState::codeSpan`). Its wasmtime
//! engine answers with empty lists ("wasmtime owns its code and memory
//! mappings", `ExecutionContextWasmtime.cpp`), so there the two numbers are
//! 0; only psizam's own engines report ranges. This is the answer for
//! wasmtime.
//!
//! Three kinds of range, by how often they change:
//!
//! * **Pool slots.** An engine with an instance pool has one reservation
//!   for all its linear memories, made when the engine is made and kept
//!   until it is dropped; an instance gets a slot of it. wasmtime does not
//!   say where the reservation is, so [`PoolRanges::probe`] finds out once,
//!   when the engine is made: it instantiates a module with an empty memory
//!   as many times as there are slots, all alive at once, and notes where
//!   each memory is. No page is touched (the memory has no pages). The
//!   slots are evenly spaced in the one reservation, with only their guard
//!   regions between them, so they are registered as one range, from the
//!   first slot to the end of the last (as separate ranges if they should
//!   ever not be evenly spaced). After
//!   that **an instantiation in a pool does nothing here**: no lock and
//!   no write (it reads that its engine has a pool). Pages a slot keeps resident between instances
//!   (`linear_memory_keep_resident`) are counted too, which is right: they
//!   are memory the engine holds for wasm.
//! * **Memories outside a pool** (a module too big for the pool, or the
//!   pool full) are mapped for one instance and unmapped with it, so each
//!   is registered for the life of its instance ([`LiveMemory`]). The list
//!   is per thread: a thread writes only its own list, in a 128-byte line
//!   of its own, under a lock that only the statistics reader ever
//!   contends for (and an instance dropped on another thread than the one
//!   that made it). No counter or lock shared by the threads that
//!   instantiate.
//! * **Compiled code.** A module is compiled or loaded rarely and dropped
//!   when a cache evicts it: one list under one mutex ([`CodeRange`]).
//!
//! A linear memory's range is the 4 GiB from its base: the engine reserves
//! at least that much for every memory (wasmtime's `memory_reservation` on
//! a 64-bit target; `max_memory_size` of the pool), so a wasm32 memory
//! never moves and never reaches past it.

use std::cell::OnceCell;
use std::ops::Range;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

/// What every linear memory has reserved from its base (module comment).
const MEMORY_RESERVATION: usize = 1 << 32;
const _: () = assert!(usize::BITS == 64);

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

fn next_id() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    // Per engine and per module, never per instance.
    NEXT.fetch_add(1, Ordering::Relaxed)
}

static POOLS: Mutex<Vec<(u64, Vec<Range<usize>>)>> = Mutex::new(Vec::new());
static CODE: Mutex<Vec<(u64, Range<usize>)>> = Mutex::new(Vec::new());
static THREADS: Mutex<Vec<Arc<ThreadMemories>>> = Mutex::new(Vec::new());

/// The memory slots of one engine's pool, registered until dropped.
pub(crate) struct PoolRanges {
    id: u64,
}

impl PoolRanges {
    /// Finds the slots of `engine`'s pool (module comment). `None`, and
    /// nothing registered, if the engine will not have it; the engine works
    /// the same either way.
    pub(crate) fn probe(engine: &wasmtime::Engine, slots: u32) -> Option<PoolRanges> {
        // `(module (memory 0))`, with the (empty) list of stack costs the
        // engine's compiler asks every module for.
        const EMPTY_MEMORY: &[u8] = &[0, b'a', b's', b'm', 1, 0, 0, 0, 5, 3, 1, 0, 0];
        let wasm = crate::engine::stack_meter::with_costs(EMPTY_MEMORY, &[]).ok()?;
        let module = wasmtime::Module::new(engine, &wasm).ok()?;
        let mut stores = Vec::with_capacity(slots as usize);
        let mut bases = Vec::with_capacity(slots as usize);
        for _ in 0..slots {
            let mut store = wasmtime::Store::new(engine, ());
            let Ok(instance) = wasmtime::Instance::new(&mut store, &module, &[]) else {
                break;
            };
            let (memory, _) = instance.psizam_memory0(&store)?;
            bases.push(memory.data_ptr(&store) as usize);
            stores.push(store);
        }
        drop(stores);
        let id = next_id();
        lock(&POOLS).push((id, pool_ranges(bases)));
        Some(PoolRanges { id })
    }
}

/// The slots at `bases` as ranges: one if they are evenly spaced (module
/// comment).
fn pool_ranges(mut bases: Vec<usize>) -> Vec<Range<usize>> {
    bases.sort_unstable();
    bases.dedup();
    let of = |base: usize| base..base.saturating_add(MEMORY_RESERVATION);
    match (bases.first(), bases.last()) {
        (Some(&first), Some(&last)) if bases.len() > 1 => {
            let step = bases[1] - first;
            if bases.windows(2).all(|w| w[1] - w[0] == step) {
                vec![first..of(last).end]
            } else {
                bases.into_iter().map(of).collect()
            }
        }
        _ => bases.into_iter().map(of).collect(),
    }
}

impl Drop for PoolRanges {
    fn drop(&mut self) {
        lock(&POOLS).retain(|(id, _)| *id != self.id);
    }
}

/// A module's compiled image, registered until dropped.
pub(crate) struct CodeRange {
    id: u64,
}

impl CodeRange {
    pub(crate) fn of(module: &wasmtime::Module) -> CodeRange {
        let image = module.image_range();
        let id = next_id();
        lock(&CODE).push((id, image.start as usize..image.end as usize));
        CodeRange { id }
    }
}

impl Drop for CodeRange {
    fn drop(&mut self) {
        lock(&CODE).retain(|(id, _)| *id != self.id);
    }
}

/// The live memories outside a pool of the instances one thread made. In a
/// line of its own (with the `Arc`'s counts, which the same thread
/// writes): what a thread writes here no other thread's cache holds.
#[repr(align(128))]
struct ThreadMemories {
    bases: Mutex<Vec<usize>>,
}

thread_local! {
    static MINE: OnceCell<Arc<ThreadMemories>> = const { OnceCell::new() };
}

/// A linear memory outside a pool, registered until dropped.
pub(crate) struct LiveMemory {
    list: Arc<ThreadMemories>,
    base: usize,
}

impl LiveMemory {
    /// `base`: where the memory of an instance this thread just made is.
    pub(crate) fn new(base: usize) -> LiveMemory {
        let list = MINE.with(|mine| {
            mine.get_or_init(|| {
                // Once per thread.
                let list = Arc::new(ThreadMemories {
                    bases: Mutex::new(Vec::new()),
                });
                lock(&THREADS).push(list.clone());
                list
            })
            .clone()
        });
        lock(&list.bases).push(base);
        LiveMemory { list, base }
    }
}

impl Drop for LiveMemory {
    fn drop(&mut self) {
        let mut bases = lock(&self.list.bases);
        if let Some(at) = bases.iter().position(|b| *b == self.base) {
            bases.swap_remove(at);
        }
    }
}

/// The ranges at this moment, unsorted. A memory or a module that is being
/// made or dropped while this runs may or may not be in it.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct EngineRanges {
    pub memory: Vec<Range<usize>>,
    pub code: Vec<Range<usize>>,
}

pub fn snapshot() -> EngineRanges {
    let of = |base: usize| base..base.saturating_add(MEMORY_RESERVATION);
    let mut memory = Vec::new();
    for (_, ranges) in lock(&POOLS).iter() {
        memory.extend(ranges.iter().cloned());
    }
    {
        let mut threads = lock(&THREADS);
        threads.retain(|list| {
            let bases = lock(&list.bases);
            memory.extend(bases.iter().copied().map(of));
            // Held by this list alone: its thread has ended and no
            // instance it made is left.
            !(bases.is_empty() && Arc::strong_count(list) == 1)
        });
    }
    let code = lock(&CODE).iter().map(|(_, range)| range.clone()).collect();
    EngineRanges { memory, code }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::{EngineHandle, EngineOptions, FloatProfile, InstanceLimits, Runtime};

    // Other tests of this binary make engines, modules and instances at
    // the same time, and the system gives an address that was freed to
    // whoever maps next: what is certain is that a range is there while
    // its owner lives, and that an owner's own entry (by id) goes with it.

    fn limits() -> InstanceLimits {
        InstanceLimits::of(&crate::admission::VmOptions::default())
    }

    /// `(module (memory 1))`.
    const ONE_PAGE: &[u8] = &[0, b'a', b's', b'm', 1, 0, 0, 0, 5, 3, 1, 0, 1];

    #[test]
    fn every_slot_of_a_pool_is_known_when_the_engine_is_made() {
        const SLOTS: u32 = 256;
        let start = std::time::Instant::now();
        let handle =
            EngineHandle::new(EngineOptions::pooled(FloatProfile::Strict, false, SLOTS)).unwrap();
        let took = start.elapsed();
        let id = handle.pool.as_ref().expect("the probe").id;
        let pool = lock(&POOLS)
            .iter()
            .find(|(i, _)| *i == id)
            .unwrap()
            .1
            .clone();
        // Evenly spaced: one range.
        assert_eq!(pool.len(), 1);
        let pool = pool[0].clone();
        eprintln!("an engine with {SLOTS} slots, probed: {took:?}");

        // Every instance the pool can hold at once is in one of them, and
        // an instantiation registers nothing.
        let runtime = Runtime::<()>::with_engine(handle.clone(), &[]).unwrap();
        let module = runtime
            .engine()
            .compile_metered(ONE_PAGE, &[], None)
            .unwrap();
        let instances: Vec<_> = (0..SLOTS)
            .map(|_| runtime.instantiate(&module, (), limits()).unwrap())
            .collect();
        let mut used: Vec<usize> = instances
            .iter()
            .map(|i| i.memory().as_ptr() as usize)
            .collect();
        used.sort_unstable();
        used.dedup();
        assert_eq!(used.len(), SLOTS as usize);
        // The first and the last slot are the range's ends, the others
        // inside it, none overlapping.
        assert_eq!(
            (used[0], used[used.len() - 1] + MEMORY_RESERVATION),
            (pool.start, pool.end)
        );
        assert!(used.windows(2).all(|w| w[1] - w[0] >= MEMORY_RESERVATION));
        assert!(instances.iter().all(|i| i.live_memory.is_none()));
        assert!(
            MINE.with(|mine| mine.get().is_none()),
            "no list for a thread that only used a pool"
        );
        assert!(snapshot().memory.contains(&pool));

        drop(instances);
        drop(module);
        drop(runtime);
        assert!(lock(&POOLS).iter().any(|(i, _)| *i == id));
        drop(handle);
        assert!(!lock(&POOLS).iter().any(|(i, _)| *i == id));
    }

    #[test]
    fn slots_as_ranges() {
        const G: usize = MEMORY_RESERVATION;
        assert_eq!(pool_ranges(vec![]), vec![]);
        assert_eq!(pool_ranges(vec![G]), vec![G..2 * G]);
        // Evenly spaced, in any order: one range, guards included.
        assert_eq!(pool_ranges(vec![7 * G, G, 4 * G]), vec![G..8 * G]);
        // Not evenly spaced: each slot alone.
        assert_eq!(
            pool_ranges(vec![G, 3 * G, 9 * G]),
            vec![G..2 * G, 3 * G..4 * G, 9 * G..10 * G]
        );
    }

    #[test]
    fn a_memory_outside_a_pool_is_listed_while_its_instance_lives() {
        let runtime =
            Runtime::<()>::new(EngineOptions::unpooled(FloatProfile::Strict, false), &[]).unwrap();
        let module = runtime
            .engine()
            .compile_metered(ONE_PAGE, &[], None)
            .unwrap();
        let instance = runtime.instantiate(&module, (), limits()).unwrap();
        let base = instance.memory().as_ptr() as usize;
        assert_eq!(instance.live_memory.as_ref().map(|m| m.base), Some(base));
        assert!(snapshot()
            .memory
            .contains(&(base..base + MEMORY_RESERVATION)));
        let mine = MINE.with(|mine| mine.get().unwrap().clone());
        assert!(lock(&mine.bases).contains(&base));
        drop(instance);
        assert!(lock(&mine.bases).is_empty());
    }

    #[test]
    fn a_thread_that_ended_leaves_what_lives_and_then_nothing() {
        // Addresses nothing else in the process can be given: they are
        // inside this allocation.
        let held = vec![0u8; 16];
        let base = held.as_ptr() as usize;
        let (memory, list) = std::thread::spawn(move || {
            let memory = LiveMemory::new(base);
            let dropped_here = LiveMemory::new(base + 1);
            drop(dropped_here);
            let list = Arc::downgrade(&memory.list);
            (memory, list)
        })
        .join()
        .unwrap();
        // Its thread is gone; the instance is not.
        let now = snapshot().memory;
        assert!(now.contains(&(base..base + MEMORY_RESERVATION)));
        assert!(!now.iter().any(|r| r.start == base + 1));
        assert!(list.upgrade().is_some());
        // Dropped on another thread than the one that made it.
        drop(memory);
        assert!(!snapshot().memory.iter().any(|r| r.start == base));
        assert!(
            list.upgrade().is_none(),
            "the list of a thread that ended is released"
        );
    }

    #[test]
    fn a_module_is_listed_until_its_last_clone_is_dropped() {
        let handle =
            EngineHandle::new(EngineOptions::unpooled(FloatProfile::Strict, false)).unwrap();
        let module = handle.compile_metered(ONE_PAGE, &[], None).unwrap();
        let id = module.0.code.id;
        let image = lock(&CODE)
            .iter()
            .find(|(i, _)| *i == id)
            .unwrap()
            .1
            .clone();
        assert!(!image.is_empty());
        assert!(snapshot().code.contains(&image));
        // A loaded artifact is a module of its own, with its own image.
        let loaded = unsafe { handle.load(&module.serialize().unwrap()) }.unwrap();
        assert_ne!(loaded.0.code.id, id);
        let clone = module.clone();
        drop(module);
        assert!(lock(&CODE).iter().any(|(i, _)| *i == id));
        drop(clone);
        assert!(!lock(&CODE).iter().any(|(i, _)| *i == id));
    }
}
