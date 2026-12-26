//! WHAT A NODE REMEMBERS OF ITS OWN PRE-CHECKS OF CLAIMS, for a run that
//! called other code as for one that called nothing
//! (doc/consensus/claims-build.md, 3.2 and 4.5; gofractally/psibase#3275).
//!
//! A node runs a claim's code before the claim's transaction is in a
//! block (a pre-check, on a worker), and the run leaves a token. Where the
//! transaction is checked for a block and the token is handed back, a
//! token that stands for the run lets the node take what it remembers of
//! the run in place of running the code again. This file is the
//! remembering: what is kept for a run, how much of it at the most, the
//! question a check asks of it, and the counts of what was run and what
//! was taken.
//!
//! WHO ASKS THIS FILE. A pre-check that accepted remembers its run here
//! (`run_queue::run_action`). The check of a transaction's proofs asks
//! for the run a token may stand for (`BlockContext::remembered_run`),
//! makes the token again from the state it checks on, and takes the run
//! only where that is the token it was handed. Each of the two counts what
//! it does.
//!
//! IT IS THE NODE'S OWN MATTER, AND IT DECIDES NO BLOCK. A check takes a
//! remembered run only where the token it was handed is the token the
//! state it checks on makes; what a token commits to, for a run that
//! called, is [`calling_context`]. Nothing is accepted or refused from
//! what is kept here against the state: a run this file does not hold, or
//! holds under codes the state no longer has, is run again, and the run
//! says what the claim is worth.
//!
//! WHAT IS KEPT FOR A RUN ([`Remembered`]): what the run used
//! (`claim_gas::Run`: the count, the codes it called, the pages), which is
//! what the claim's budget is held to where the run is taken; WHETHER THE
//! RUN MADE A CALL; and each code it called, as its id and the hash the
//! id named for that run ([`Called`]). A run can have made a call and
//! called no code but its own (a call to its own id): it is kept as a run
//! that made a call, with no called code, because that is the form of
//! what its token commits to.
//!
//! THE QUESTION A CHECK ASKS ([`recall`]): the run under this token, if
//! every code it called is HELD on the state the check is made on, under
//! the same id with the same hash ([`held_copy`]). The binding of an id is
//! for good on a chain and says nothing of whether the code is still
//! there: what is asked is a copy the chain runs. An id that names other
//! code there (another fork), an id that names nothing there, an id whose
//! code has no copy left: no run is answered, and the claim is run.
//!
//! HOW MUCH IS KEPT: at most [`MAX_RUNS`] runs and at most [`MAX_BYTES`]
//! bytes ([`bytes_of`] each). One more than either and the memory STARTS
//! OVER with that one; the claims whose runs were dropped are run where
//! they are checked. All or nothing: whoever can have the node pre-check
//! that many claims that accept has it drop every run it holds, at the
//! cost of one run for each such claim and of no verdict.
//!
//! THE COUNTS ([`Counts`]): runs of a claim's code made as pre-checks,
//! runs made where a transaction is checked for a block, and remembered
//! runs taken there in place of a run. Each thread counts its own, in a
//! block no other thread writes, by a plain load and store: COUNTING takes
//! no lock (a thread's first count apart, which makes its block known to a
//! reader) and writes no line another thread writes (`health::counters`
//! has the rule). A reader sums the blocks, with what threads that have
//! ended had counted. That is said of the counts only. What is remembered
//! is one map behind one lock, taken once where a pre-check that accepted
//! remembers its run and once where a check asks for a run ([`recall`],
//! which lets go of it before the state is asked).

use crate::db::Database;
use crate::Result;
use psibase::claim_gas::Run;
use psibase::{Checksum256, CodeId};
use std::collections::HashMap;
use std::sync::atomic::AtomicU64;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};

/// One code a run called: its id, and the hash the id named on the state
/// the run read (the hash of the stored, compressed module).
pub type Called = (CodeId, Checksum256);

/// What the process remembers of one pre-check that accepted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Remembered {
    /// What the run used.
    pub run: Run,
    /// `None`: the run made no call. Otherwise the codes it called, each
    /// once, in the order of their ids: none where every call it made was
    /// to its own id. (The code the claim itself names is never among
    /// them: a token commits to it apart.)
    pub called: Option<Vec<Called>>,
}

/// The most codes one run can have called: a check enters at most
/// `WasmConfigRow::MAX_EXECUTION_MEMORIES` codes, the claim's own and
/// these.
pub const MOST_CALLED: usize = psibase::WasmConfigRow::MAX_EXECUTION_MEMORIES as usize - 1;

/// What one remembered run is counted as, in bytes: its token (32), what
/// the run used (24), and the id (8) and the hash (32) of each code it
/// called. What it is kept IN (the places of the map, each of one size
/// whatever the run called) is not counted: the count of runs bounds
/// that.
pub const fn bytes_of(called: usize) -> usize {
    32 + 24 + 40 * called
}

/// The most runs remembered.
pub const MAX_RUNS: usize = 1 << 16;

/// The most bytes remembered ([`bytes_of`]). As many runs that called
/// nothing as the count allows are under it (3,670,016 bytes): for those
/// the count is the bound, as it was before runs that called were
/// remembered. A run that called is larger, up to 2,576 bytes for one
/// that called [`MOST_CALLED`] codes, and of those this many bytes are
/// 3,256 runs: a twentieth of what the count alone would let in.
pub const MAX_BYTES: usize = 8 << 20;

const _: () = assert!(MAX_RUNS * bytes_of(0) <= MAX_BYTES);
const _: () = assert!(MAX_BYTES / bytes_of(MOST_CALLED) < MAX_RUNS / 16);

/// How much is remembered now.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Holds {
    pub runs: usize,
    /// The sum of [`bytes_of`] over the runs.
    pub bytes: usize,
}

struct Entry {
    run: Run,
    called: Option<Box<[Called]>>,
}

impl Entry {
    fn bytes(&self) -> usize {
        bytes_of(self.called.as_ref().map_or(0, |called| called.len()))
    }
}

/// The memory. A node has one (`remember_run`, [`recall`], [`holds`]); it
/// is a type so that its rules can be asked of one that is nobody else's.
#[derive(Default)]
pub struct ClaimMemory {
    runs: HashMap<Checksum256, Entry>,
    bytes: usize,
}

impl ClaimMemory {
    pub fn new() -> ClaimMemory {
        ClaimMemory::default()
    }

    /// Remembers the run of the pre-check that left `token`: what it used,
    /// and what it called. `None`: it made no call. `Some`: it made a call,
    /// to these codes (to none of them where it called only its own id).
    /// The codes are a set: their order and a code given twice say nothing.
    ///
    /// Where this run would be one more than [`MAX_RUNS`], or would take
    /// the bytes over [`MAX_BYTES`], everything remembered so far is
    /// dropped first.
    ///
    /// ONE TOKEN, ONE RUN: a token remembered again is the same run made
    /// again, since a token is made over the action that was run and all
    /// of the chain's state the run hangs on ([`calling_context`]). The
    /// later one is kept; a build with debug assertions asks, before
    /// anything is changed, that the two are one run.
    pub fn remember(&mut self, token: &Checksum256, run: Run, called: Option<&[Called]>) {
        let called = called.map(|called| {
            let mut called = called.to_vec();
            called.sort_unstable();
            called.dedup();
            called.into_boxed_slice()
        });
        if let Some(before) = self.runs.get(token) {
            // A run that is not the same twice would be priced, where it
            // is taken, as a run the block's state does not make.
            debug_assert!(
                before.run == run && before.called == called,
                "two runs under one token are not the same run: {:?} that called {:?}, \
                 then {:?} that called {:?}",
                before.run,
                before.called,
                run,
                called
            );
        }
        if let Some(before) = self.runs.remove(token) {
            self.bytes -= before.bytes();
        }
        let entry = Entry { run, called };
        let size = entry.bytes();
        if size > MAX_BYTES {
            // (no run calls so many: nothing is dropped to make room for
            // what could not be kept by itself)
            return;
        }
        if self.runs.len() >= MAX_RUNS || self.bytes + size > MAX_BYTES {
            self.forget();
        }
        self.bytes += size;
        self.runs.insert(*token, entry);
    }

    /// What is remembered under `token`, with no question to any state.
    fn get(&self, token: &Checksum256) -> Option<Remembered> {
        self.runs.get(token).map(|entry| Remembered {
            run: entry.run,
            called: entry.called.as_ref().map(|called| called.to_vec()),
        })
    }

    /// THE RUN UNDER `token`, WHERE EVERY CODE IT CALLED IS HELD: `held`
    /// answers, for an id, the hash of the code the id names on the state
    /// the check is made on where that state holds a copy of it
    /// ([`held_copy`]), and `None` where it holds none. A code the run
    /// called that is not held there, or is other code under the same id,
    /// and no run is answered. So is a token nothing is remembered under.
    /// A run that made no call, or called only its own id, asks the state
    /// nothing.
    ///
    /// The codes in the answer are as THE STATE has them, which is as the
    /// run had them. What the caller then makes of them
    /// ([`calling_context`]) is made from the state.
    ///
    /// An error of `held` is handed on, and nothing remembered is changed
    /// by it.
    pub fn recall(
        &self,
        token: &Checksum256,
        held: impl FnMut(CodeId) -> Result<Option<Checksum256>>,
    ) -> Result<Option<Remembered>> {
        match self.get(token) {
            Some(remembered) => as_held(remembered, held),
            None => Ok(None),
        }
    }

    pub fn holds(&self) -> Holds {
        Holds {
            runs: self.runs.len(),
            bytes: self.bytes,
        }
    }

    /// Forgets everything.
    pub fn forget(&mut self) {
        self.runs.clear();
        self.bytes = 0;
    }
}

/// `remembered`, where the state holds every code it called as the run
/// had it.
fn as_held(
    remembered: Remembered,
    mut held: impl FnMut(CodeId) -> Result<Option<Checksum256>>,
) -> Result<Option<Remembered>> {
    let Remembered { run, called } = remembered;
    let Some(called) = called else {
        return Ok(Some(Remembered { run, called: None }));
    };
    let mut now = Vec::with_capacity(called.len());
    for (id, hash) in called {
        match held(id)? {
            Some(found) if found == hash => now.push((id, found)),
            _ => return Ok(None),
        }
    }
    Ok(Some(Remembered {
        run,
        called: Some(now),
    }))
}

/// THE HASH OF THE CODE AN ID NAMES, WHERE THIS STATE HOLDS A COPY OF IT:
/// the lookup a run of code by its id makes for every code it enters
/// (`execution_context::code_of_id`: the binding of the id, table 31, AND
/// a row of stored code of that hash which the chain runs, table 3).
/// `None`: the id is bound to nothing here, or to code of which this state
/// holds no copy. Read from the state each time. (The version the row
/// was stored under is not part of the answer: code named by its id runs
/// by the rules of one version whatever its row says.)
pub fn held_copy(database: &Database, id: CodeId) -> Result<Option<Checksum256>> {
    Ok(crate::execution_context::code_of_id(database, id)?.map(|(hash, _version)| hash))
}

/// What [`calling_context`] is the hash of.
#[derive(psio::PsszPack)]
struct CallingContext {
    code: Checksum256,
    limits: Checksum256,
    depth_limit: u32,
    called: Vec<CalledCode>,
}

#[derive(psio::PsszPack)]
struct CalledCode {
    id: CodeId,
    hash: Checksum256,
}

/// WHAT THE TOKEN OF A RUN THAT MADE A CALL COMMITS TO besides the action
/// that was run: everything of the chain's state the outcome of such a
/// run hangs on, as a hash.
///
/// * `code`: the hash of the code the claim's id names;
/// * `limits`: the hash of the chain's limits for proofs as they are
///   stored (what the token of a run that called nothing commits to as
///   well: `BlockContext::claim_run_context`);
/// * `depth_limit`: the chain's limit of calls open one inside another
///   (`ConfigRow::call_depth_limit`), which no run that made no call can
///   meet and every run that made one can;
/// * `called`: the codes the run called, each as its id and the hash the
///   id named. A set: their order and a code given twice say nothing.
///
/// WHICH RUNS: every run that MADE A CALL ([`Remembered::called`] is
/// `Some`), also one that called only its own id. Such a run entered no
/// other code, so `called` is empty and it drew the setup of none, and all
/// the same it hangs on the limit of open calls. A run that made no call
/// keeps the token it has always had, which this is never equal to: the
/// two are hashes of different forms.
pub fn calling_context(
    code: &Checksum256,
    limits: &Checksum256,
    depth_limit: u32,
    called: &[Called],
) -> Checksum256 {
    let mut called = called.to_vec();
    called.sort_unstable();
    called.dedup();
    psibase::sha256(&psio::to_pssz(&CallingContext {
        code: *code,
        limits: *limits,
        depth_limit,
        called: called
            .into_iter()
            .map(|(id, hash)| CalledCode { id, hash })
            .collect(),
    }))
}

fn memory() -> MutexGuard<'static, ClaimMemory> {
    static MEMORY: OnceLock<Mutex<ClaimMemory>> = OnceLock::new();
    MEMORY
        .get_or_init(Default::default)
        .lock()
        .unwrap_or_else(|e| e.into_inner())
}

/// WHAT A PRE-CHECK THAT ACCEPTED LEAVES: [`ClaimMemory::remember`], of the
/// process's memory. THE ONE WAY A RUN COMES TO BE REMEMBERED IN A NODE
/// (`run_queue::run_action`, for the run it has just made). Not public:
/// nothing outside this crate can put a run here, and a run that is here
/// is priced in place of a run at a block.
pub(crate) fn remember_run(token: &Checksum256, run: Run, called: Option<&[Called]>) {
    memory().remember(token, run, called);
}

/// A TEST'S DOOR: plants a run in the process's memory, as if a pre-check
/// had left it. Behind the crate's feature `testing`, which no build of
/// the node has (the crate's manifest; tests/node_build_features.rs).
#[cfg(any(test, feature = "testing"))]
pub fn remember(token: &Checksum256, run: Run, called: Option<&[Called]>) {
    remember_run(token, run, called);
}

/// [`ClaimMemory::recall`], of the process's memory. The state is asked
/// after the memory has been let go of: no other thread waits on a read
/// of a database.
pub fn recall(
    token: &Checksum256,
    held: impl FnMut(CodeId) -> Result<Option<Checksum256>>,
) -> Result<Option<Remembered>> {
    let remembered = memory().get(token);
    match remembered {
        Some(remembered) => as_held(remembered, held),
        None => Ok(None),
    }
}

/// [`ClaimMemory::holds`], of the process's memory.
pub fn holds() -> Holds {
    memory().holds()
}

/// A TEST'S DOOR: forgets every pre-check this process remembers, which is
/// what a node that is started again remembers. Behind the crate's feature
/// `testing`, as [`remember`] is: a node drops what it remembers only where
/// the memory starts over at one of its bounds ([`ClaimMemory::remember`]).
#[cfg(any(test, feature = "testing"))]
pub fn forget() {
    memory().forget();
}

/// The counts of one thread, or their sum.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Counts {
    /// Runs of a claim's code made as pre-checks (a posted verify run,
    /// which a worker makes).
    pub on_workers: u64,
    /// Runs of a claim's code made where a transaction's proofs are
    /// checked for a block.
    pub at_blocks: u64,
    /// Remembered runs taken there in place of a run.
    pub taken: u64,
}

/// One thread's block. Written by that thread only.
#[repr(align(128))]
#[derive(Default)]
struct Slot {
    on_workers: AtomicU64,
    at_blocks: AtomicU64,
    taken: AtomicU64,
}

impl Slot {
    fn read(&self) -> Counts {
        Counts {
            on_workers: self.on_workers.load(Relaxed),
            at_blocks: self.at_blocks.load(Relaxed),
            taken: self.taken.load(Relaxed),
        }
    }
}

impl Counts {
    fn and(self, more: Counts) -> Counts {
        Counts {
            on_workers: self.on_workers + more.on_workers,
            at_blocks: self.at_blocks + more.at_blocks,
            taken: self.taken + more.taken,
        }
    }
}

/// The blocks of the threads that are running, and what those that have
/// ended had counted. The process has one, locked where a thread counts
/// for the first time, where it ends, and by a reader of the sum: never
/// where a run is counted.
struct Threads {
    running: Vec<Arc<Slot>>,
    ended: Counts,
}

impl Threads {
    const fn new() -> Threads {
        Threads {
            running: Vec::new(),
            ended: Counts {
                on_workers: 0,
                at_blocks: 0,
                taken: 0,
            },
        }
    }

    /// A block for a thread that begins to count.
    fn begin(&mut self) -> Arc<Slot> {
        let slot = Arc::new(Slot::default());
        self.running.push(slot.clone());
        slot
    }

    /// The thread of this block has ended: what it counted is kept, and
    /// its block is not.
    fn end(&mut self, slot: &Arc<Slot>) {
        let before = self.running.len();
        self.running.retain(|running| !Arc::ptr_eq(running, slot));
        if self.running.len() < before {
            self.ended = self.ended.and(slot.read());
        }
    }

    fn sum(&self) -> Counts {
        self.running
            .iter()
            .fold(self.ended, |sum, slot| sum.and(slot.read()))
    }
}

static THREADS: Mutex<Threads> = Mutex::new(Threads::new());

fn threads() -> MutexGuard<'static, Threads> {
    THREADS.lock().unwrap_or_else(|e| e.into_inner())
}

/// This thread's block: made known to the reader where the thread first
/// counts, and given back where the thread ends.
struct Mine(Arc<Slot>);

impl Drop for Mine {
    fn drop(&mut self) {
        threads().end(&self.0);
    }
}

thread_local! {
    static MINE: Mine = Mine(threads().begin());
}

/// One more, by a plain load and store: this thread is the only writer.
/// (A thread that is ending and has given its block back counts nothing.)
#[inline]
fn one_more(which: impl Fn(&Slot) -> &AtomicU64) {
    let _ = MINE.try_with(|mine| {
        let counter = which(&mine.0);
        counter.store(counter.load(Relaxed).wrapping_add(1), Relaxed);
    });
}

/// This thread made a run of a claim's code as a pre-check.
pub fn count_on_worker() {
    one_more(|slot| &slot.on_workers);
}

/// This thread made a run of a claim's code where a transaction's proofs
/// are checked for a block.
pub fn count_at_block() {
    one_more(|slot| &slot.at_blocks);
}

/// This thread took a remembered run there in place of a run.
pub fn count_taken() {
    one_more(|slot| &slot.taken);
}

/// [`Counts`] of this thread, since it began.
pub fn counts() -> Counts {
    MINE.try_with(|mine| mine.0.read()).unwrap_or_default()
}

/// [`Counts`] of every thread of the process, also of those that have
/// ended: what a reader of the node's figures takes.
pub fn counts_summed() -> Counts {
    threads().sum()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Error;

    fn token(n: u64) -> Checksum256 {
        let mut token = [0x5a; 32];
        token[..8].copy_from_slice(&n.to_le_bytes());
        token
    }

    fn code(n: u8) -> Called {
        ([n; 8], [n.wrapping_add(100); 32])
    }

    fn run(counted: u64, called: u64) -> Run {
        Run {
            counted,
            called,
            pages: called + 1,
        }
    }

    /// A state that holds these codes.
    fn state(held: &[Called]) -> impl FnMut(CodeId) -> Result<Option<Checksum256>> + '_ {
        move |id| {
            Ok(held
                .iter()
                .find(|(held_id, _)| *held_id == id)
                .map(|(_, hash)| *hash))
        }
    }

    /// Tests that read the process's memory or the sum of the counts, one
    /// at a time.
    fn the_process() -> MutexGuard<'static, ()> {
        static ONE: Mutex<()> = Mutex::new(());
        ONE.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// A RUN IS ANSWERED ONLY WHERE EVERY CODE IT CALLED IS HELD AS THE RUN
    /// HAD IT: held under the same id with the same hash, it is; one of
    /// them not held, other code under one of the ids, or nothing held at
    /// all, and it is not. The memory is the same afterwards: the next
    /// check, on a state that holds them, is answered.
    #[test]
    fn a_run_is_answered_only_where_every_code_it_called_is_held() {
        let mut memory = ClaimMemory::new();
        let (a, b) = (code(1), code(2));
        memory.remember(&token(1), run(700, 2), Some(&[a, b]));
        let remembered = Remembered {
            run: run(700, 2),
            called: Some(vec![a, b]),
        };
        let recall = |held: &[Called]| memory.recall(&token(1), state(held)).unwrap();
        assert_eq!(recall(&[a, b]), Some(remembered.clone()));
        // (the state holds more than the run called)
        assert_eq!(recall(&[code(9), b, a]), Some(remembered.clone()));
        // one of the two is not held
        assert_eq!(recall(&[a]), None);
        assert_eq!(recall(&[b]), None);
        // nothing is held
        assert_eq!(recall(&[]), None);
        // other code under the id of one of them
        assert_eq!(recall(&[a, (b.0, [0xee; 32])]), None);
        // a token nothing is remembered under
        assert_eq!(memory.recall(&token(2), state(&[a, b])).unwrap(), None);
        assert_eq!(recall(&[a, b]), Some(remembered));
    }

    /// The codes a run called are a set: the order they are given in, and
    /// a code given twice, say nothing, in what is kept and in what a
    /// token commits to.
    #[test]
    fn the_codes_a_run_called_are_a_set() {
        let mut memory = ClaimMemory::new();
        let (a, b) = (code(1), code(2));
        memory.remember(&token(1), run(700, 2), Some(&[b, a, b]));
        assert_eq!(
            memory.recall(&token(1), state(&[a, b])).unwrap(),
            Some(Remembered {
                run: run(700, 2),
                called: Some(vec![a, b]),
            })
        );
        assert_eq!(memory.holds().bytes, bytes_of(2));
        let (hash, limits) = ([7; 32], [8; 32]);
        assert_eq!(
            calling_context(&hash, &limits, 14, &[b, a, b]),
            calling_context(&hash, &limits, 14, &[a, b])
        );
    }

    /// WHETHER A RUN MADE A CALL IS KEPT, apart from the codes it called:
    /// a run that made none, and a run that called only its own id, which
    /// entered no other code, are answered as the two they are. Neither
    /// asks the state anything, and both are counted as a run with no
    /// called code.
    #[test]
    fn a_run_that_called_only_its_own_id_is_kept_as_one_that_made_a_call() {
        let mut memory = ClaimMemory::new();
        memory.remember(&token(1), run(300, 0), None);
        memory.remember(&token(2), run(400, 0), Some(&[]));
        let asked = |id: CodeId| -> Result<Option<Checksum256>> {
            panic!("the state was asked for {id:?}")
        };
        assert_eq!(
            memory.recall(&token(1), asked).unwrap(),
            Some(Remembered {
                run: run(300, 0),
                called: None
            })
        );
        assert_eq!(
            memory.recall(&token(2), asked).unwrap(),
            Some(Remembered {
                run: run(400, 0),
                called: Some(Vec::new())
            })
        );
        assert_eq!(
            memory.holds(),
            Holds {
                runs: 2,
                bytes: 2 * bytes_of(0)
            }
        );
    }

    /// A state that cannot be read hands its error on, and the run stays
    /// remembered.
    #[test]
    fn an_error_of_the_state_is_handed_on_and_nothing_is_dropped() {
        let mut memory = ClaimMemory::new();
        let a = code(1);
        memory.remember(&token(1), run(700, 1), Some(&[a]));
        let failed = memory.recall(&token(1), |_| Err(Error::msg("the state cannot be read")));
        assert_eq!(
            failed.map_err(|e| e.what()),
            Err("the state cannot be read".to_string())
        );
        assert!(memory.recall(&token(1), state(&[a])).unwrap().is_some());
        assert_eq!(
            memory.holds(),
            Holds {
                runs: 1,
                bytes: bytes_of(1)
            }
        );
    }

    /// The bytes counted are the token, the run and each called code; a
    /// token remembered again (the same run, its codes in another order)
    /// is counted once; forgetting leaves nothing.
    #[test]
    fn what_is_held_is_counted_run_by_run() {
        let mut memory = ClaimMemory::new();
        assert_eq!(memory.holds(), Holds::default());
        memory.remember(&token(1), run(300, 0), None);
        memory.remember(&token(2), run(700, 3), Some(&[code(1), code(2), code(3)]));
        assert_eq!(
            memory.holds(),
            Holds {
                runs: 2,
                bytes: 56 + (56 + 3 * 40)
            }
        );
        memory.remember(&token(2), run(700, 3), Some(&[code(3), code(1), code(2)]));
        assert_eq!(
            memory.holds(),
            Holds {
                runs: 2,
                bytes: 56 + (56 + 3 * 40)
            }
        );
        let held = [code(1), code(2), code(3)];
        assert_eq!(
            memory.recall(&token(2), state(&held)).unwrap(),
            Some(Remembered {
                run: run(700, 3),
                called: Some(held.to_vec()),
            })
        );
        memory.forget();
        assert_eq!(memory.holds(), Holds::default());
        assert_eq!(memory.recall(&token(1), state(&[])).unwrap(), None);
    }

    /// ONE TOKEN, ONE RUN. A token is made over the action that was run
    /// and everything of the chain's state the run hangs on, so a run
    /// remembered under a token that is held already is that run made
    /// again: it used the same and called the same, and is kept as it was.
    /// A run under a held token that is NOT the run that is held (another
    /// count, other codes, a call where there was none) is a fault of what
    /// the token commits to, and a build that asserts stops at it.
    #[test]
    #[cfg(debug_assertions)]
    fn another_run_under_a_held_token_is_caught_where_assertions_are_on() {
        let stopped = |later: Run, called: Option<&[Called]>| {
            std::panic::catch_unwind(|| {
                let mut memory = ClaimMemory::new();
                memory.remember(&token(1), run(700, 1), Some(&[code(1)]));
                memory.remember(&token(1), later, called);
                memory.holds()
            })
            .map_err(|_| "stopped")
        };
        let one = Holds {
            runs: 1,
            bytes: bytes_of(1),
        };
        // the same run again, and its code given twice
        assert_eq!(stopped(run(700, 1), Some(&[code(1)])), Ok(one));
        assert_eq!(stopped(run(700, 1), Some(&[code(1), code(1)])), Ok(one));
        // another count; other code; a run that made no call
        assert_eq!(stopped(run(701, 1), Some(&[code(1)])), Err("stopped"));
        assert_eq!(stopped(run(700, 1), Some(&[code(2)])), Err("stopped"));
        assert_eq!(stopped(run(700, 1), None), Err("stopped"));
    }

    /// THE BOUND IN COUNT, for runs that called nothing: as many as the
    /// count allows are held together, under the bound in bytes; one more
    /// and the memory starts over with that one.
    #[test]
    fn the_memory_starts_over_at_its_count_for_runs_that_called_nothing() {
        let mut memory = ClaimMemory::new();
        for n in 0..MAX_RUNS as u64 {
            memory.remember(&token(n), run(n, 0), None);
        }
        assert_eq!(
            memory.holds(),
            Holds {
                runs: MAX_RUNS,
                bytes: MAX_RUNS * 56
            }
        );
        assert!(memory.holds().bytes <= MAX_BYTES);
        assert!(memory.recall(&token(0), state(&[])).unwrap().is_some());
        memory.remember(&token(MAX_RUNS as u64), run(1, 0), None);
        assert_eq!(memory.holds(), Holds { runs: 1, bytes: 56 });
        assert_eq!(memory.recall(&token(0), state(&[])).unwrap(), None);
        assert!(memory
            .recall(&token(MAX_RUNS as u64), state(&[]))
            .unwrap()
            .is_some());
    }

    /// THE BOUND IN BYTES, for runs that called the most codes a check
    /// can enter: at no moment more bytes than the bound, each run counted
    /// with its called codes, and the memory starts over by the bytes long
    /// before the count is reached. What was dropped is not answered.
    #[test]
    fn the_memory_starts_over_by_its_bytes_for_runs_that_called_many() {
        let mut memory = ClaimMemory::new();
        let called: Vec<Called> = (0..MOST_CALLED as u8).map(code).collect();
        let each = bytes_of(MOST_CALLED);
        assert_eq!(each, 2576);
        let fit = MAX_BYTES / each;
        assert!(fit < MAX_RUNS / 16, "{fit} of the largest runs fit");
        for n in 0..fit as u64 {
            memory.remember(&token(n), run(n, MOST_CALLED as u64), Some(&called));
            assert_eq!(
                memory.holds(),
                Holds {
                    runs: n as usize + 1,
                    bytes: (n as usize + 1) * each
                }
            );
        }
        assert!(memory.holds().bytes <= MAX_BYTES);
        assert!(memory.recall(&token(0), state(&called)).unwrap().is_some());
        // One more does not fit
        memory.remember(
            &token(fit as u64),
            run(1, MOST_CALLED as u64),
            Some(&called),
        );
        assert_eq!(
            memory.holds(),
            Holds {
                runs: 1,
                bytes: each
            }
        );
        assert_eq!(memory.recall(&token(0), state(&called)).unwrap(), None);
        assert!(memory
            .recall(&token(fit as u64), state(&called))
            .unwrap()
            .is_some());
    }

    /// Runs of every size together: neither bound is ever passed, and the
    /// memory starts over ONLY where one more run would pass one of them
    /// (here the bytes, which these runs reach first), with nothing kept
    /// but that run.
    #[test]
    fn neither_bound_is_passed_and_the_memory_starts_over_only_at_a_bound() {
        let mut memory = ClaimMemory::new();
        let mut started_over = 0;
        let mut before = Holds::default();
        for n in 0..3 * MAX_RUNS as u64 {
            let called: Vec<Called> = (0..(n % 7) as u8).map(code).collect();
            // (of the runs with no called code, every other one made no
            // call and the rest called their own id)
            let made = (n % 7 != 0 || n % 2 == 0).then_some(called.as_slice());
            memory.remember(&token(n), run(n, n % 7), made);
            let now = memory.holds();
            assert!(now.runs <= MAX_RUNS && now.bytes <= MAX_BYTES, "{now:?}");
            let size = bytes_of(called.len());
            if before.runs == MAX_RUNS || before.bytes + size > MAX_BYTES {
                started_over += 1;
                assert_eq!(
                    now,
                    Holds {
                        runs: 1,
                        bytes: size
                    }
                );
                assert!(before.runs < MAX_RUNS, "the bytes were reached first");
            } else {
                assert_eq!(
                    now,
                    Holds {
                        runs: before.runs + 1,
                        bytes: before.bytes + size
                    }
                );
            }
            before = now;
        }
        assert!(started_over >= 3, "started over {started_over} times");
    }

    /// WHAT A CALLING RUN'S TOKEN COMMITS TO changes with each part of
    /// it: the claim's code, the limits for proofs, the limit of open
    /// calls, the id of a called code, its hash, one code more or fewer.
    /// A run that called only its own id has no called code and commits
    /// to the limit of open calls all the same. And it is never what the
    /// token of a run that made no call commits to.
    #[test]
    fn a_calling_runs_context_changes_with_each_thing_the_run_hangs_on() {
        let (hash, limits) = ([7u8; 32], [8u8; 32]);
        let (a, b) = (code(1), code(2));
        let context = calling_context(&hash, &limits, 14, &[a, b]);
        let others = [
            calling_context(&[9; 32], &limits, 14, &[a, b]),
            calling_context(&hash, &[9; 32], 14, &[a, b]),
            calling_context(&hash, &limits, 8, &[a, b]),
            calling_context(&hash, &limits, 14, &[a, (b.0, [0xee; 32])]),
            calling_context(&hash, &limits, 14, &[a, ([0xee; 8], b.1)]),
            calling_context(&hash, &limits, 14, &[a]),
            calling_context(&hash, &limits, 14, &[a, b, code(3)]),
            calling_context(&hash, &limits, 14, &[]),
        ];
        for (n, other) in others.iter().enumerate() {
            assert_ne!(*other, context, "the change {n}");
            for later in &others[n + 1..] {
                assert_ne!(other, later);
            }
        }
        // Its own id only: no called code, and the limit is in it
        assert_ne!(
            calling_context(&hash, &limits, 14, &[]),
            calling_context(&hash, &limits, 8, &[])
        );
        // What the token of a run commits to today, whether it called or
        // not (`BlockContext::claim_run_context`): another form
        for called in [false, true] {
            let today = psibase::sha256(&psio::to_pssz(&(hash, limits, called)));
            assert_ne!(calling_context(&hash, &limits, 14, &[]), today);
            assert_ne!(context, today);
        }
    }

    fn counted(on_workers: u64, at_blocks: u64, taken: u64) -> Counts {
        Counts {
            on_workers,
            at_blocks,
            taken,
        }
    }

    /// THE SUM, of threads that are nobody else's: every running thread's
    /// block and what ended threads had counted, each once. A thread that
    /// ends leaves its counts and no block; ending it twice adds nothing.
    #[test]
    fn the_sum_has_each_threads_counts_once_while_it_runs_and_after() {
        let mut threads = Threads::new();
        assert_eq!(threads.sum(), Counts::default());
        let (a, b) = (threads.begin(), threads.begin());
        a.on_workers.store(5, Relaxed);
        a.taken.store(1, Relaxed);
        b.at_blocks.store(7, Relaxed);
        b.taken.store(2, Relaxed);
        assert_eq!(threads.sum(), counted(5, 7, 3));
        threads.end(&a);
        assert_eq!(threads.sum(), counted(5, 7, 3));
        assert_eq!(threads.running.len(), 1);
        // The thread that still runs counts on; the one that ended is as
        // it was
        b.at_blocks.store(8, Relaxed);
        assert_eq!(threads.sum(), counted(5, 8, 3));
        threads.end(&a);
        assert_eq!(threads.sum(), counted(5, 8, 3));
        threads.end(&b);
        assert_eq!(threads.sum(), counted(5, 8, 3));
        assert!(threads.running.is_empty());
        let c = threads.begin();
        c.on_workers.store(1, Relaxed);
        assert_eq!(threads.sum(), counted(6, 8, 3));
    }

    /// THE COUNTS ARE EACH THREAD'S OWN, AND THE SUM HAS THOSE OF A THREAD
    /// THAT ENDED. What another thread counts does not show in this
    /// thread's; it shows in the sum while that thread runs and after it
    /// has ended; and a thread that ended leaves no block behind.
    ///
    /// (The sums are asked for at the least what these two threads
    /// counted: other threads of the process may count as well.)
    #[test]
    fn the_counts_are_each_threads_own_and_the_sum_keeps_an_ended_threads() {
        let _one = the_process();
        let since = |before: Counts, now: Counts| {
            counted(
                now.on_workers - before.on_workers,
                now.at_blocks - before.at_blocks,
                now.taken - before.taken,
            )
        };
        let at_least = |sum: Counts, least: Counts| {
            assert!(
                sum.on_workers >= least.on_workers
                    && sum.at_blocks >= least.at_blocks
                    && sum.taken >= least.taken,
                "{sum:?} is less than {least:?}"
            );
        };
        let (here, all) = (counts(), counts_summed());
        let (says, said) = std::sync::mpsc::channel();
        let (go_on, wait) = std::sync::mpsc::channel::<()>();
        let worker = std::thread::spawn(move || {
            assert_eq!(counts(), Counts::default(), "a thread begins at nothing");
            for _ in 0..3 {
                count_on_worker();
            }
            count_taken();
            let block = MINE.with(|mine| Arc::downgrade(&mine.0));
            says.send((counts(), block)).unwrap();
            wait.recv().unwrap();
        });
        // While the other thread runs
        let (its, block) = said.recv().unwrap();
        assert_eq!(its, counted(3, 0, 1));
        assert_eq!(counts(), here, "another thread's are not this thread's");
        at_least(since(all, counts_summed()), counted(3, 0, 1));
        let known = block.upgrade().expect("a running thread has its block");
        assert!(threads()
            .running
            .iter()
            .any(|slot| Arc::ptr_eq(slot, &known)));
        drop(known);
        go_on.send(()).unwrap();
        worker.join().unwrap();
        // After it has ended
        assert!(block.upgrade().is_none(), "no block is left of it");
        at_least(since(all, counts_summed()), counted(3, 0, 1));
        count_at_block();
        count_at_block();
        count_taken();
        assert_eq!(since(here, counts()), counted(0, 2, 1));
        at_least(since(all, counts_summed()), counted(3, 2, 2));
    }

    /// The process's one memory, through the doors a node uses.
    #[test]
    fn the_process_has_one_memory() {
        let _one = the_process();
        forget();
        assert_eq!(holds(), Holds::default());
        let a = code(1);
        remember(&token(1), run(700, 1), Some(&[a]));
        remember(&token(2), run(300, 0), None);
        assert_eq!(
            holds(),
            Holds {
                runs: 2,
                bytes: bytes_of(1) + bytes_of(0)
            }
        );
        // (remembered on this thread, asked on another)
        let asked = std::thread::spawn(move || recall(&token(1), state(&[a])).unwrap());
        assert_eq!(
            asked.join().unwrap(),
            Some(Remembered {
                run: run(700, 1),
                called: Some(vec![a]),
            })
        );
        assert_eq!(recall(&token(1), state(&[])).unwrap(), None);
        forget();
        assert_eq!(holds(), Holds::default());
        assert_eq!(recall(&token(2), state(&[])).unwrap(), None);
    }
}
