//! Removing delta files that an attested set has replaced
//! (`doc/consensus/delta-set-attestation.md`, section 11; step 6 of its
//! section 7, for files: the block log is not touched).
//!
//! The merge thread is the one writer of the delta files and the one
//! that removes them ([`Pruner::pass`], between its other work). A file
//! goes only when all of these hold:
//!
//! | | |
//! |---|---|
//! | (i) Replaced by an attested set | A set that does not name the file and whose range covers it is attested: the block that reveals it is irreversible on this node's chain (`DeltaAttestRow.attested` in the state at the head, with `attestedAt` at or below the block the node says is irreversible, [`note_irreversible`]: read by the merge thread at each pass, so also after a restart), and this node's own set at that checkpoint has the attested id |
//! | (ii) The grace time | Since this node saw that attestation, the size of what replaced the file ÷ the slowest supported rate has passed ([`Pruner::rate`], bits a second: a node setting; 0: no wait) |
//! | (iii) Not being served | No stream of this node is giving it to a joiner ([`lease`]) |
//!
//! What that means for each kind of file:
//!
//! | File | Goes when |
//! |---|---|
//! | An older set (`sets/<c>.state`, then `<c>.set`), `c` below the attested checkpoint `A` | The grace time of the attested set's whole size has passed since an attested set above `c` was first seen, and no stream holds `c` |
//! | A merged delta (`merged/<id>.delta`) | No schedule that is still kept names it (every older set that named it is gone, by the rule above; the attested set, every newer set and the merge thread's own state do not name it) |
//! | A block's delta (`<block id>.delta`) of a block below every kept set's checkpoint, below `A`, and below what any stream is giving | At once: what named it went by the rules above |
//! | A block's delta of a block that is not this chain's, at or below the irreversible block | The grace time of its own size has passed |
//! | `merged/*.partial` that no merge under way writes | At once |
//!
//! Never: anything the attested set names; a block's delta from the
//! attested checkpoint on (the tail, the head's with it); anything a
//! newer set names; and, with no attested set, anything at all.
//!
//! Through a stop at any point: a set's schedule file is removed first,
//! and a merged file only when no schedule file names it. So after a
//! restart every kept schedule has its files, and a file whose schedule
//! went is named by nothing and goes at the next pass (the grace time
//! is counted again from the restart: longer, never shorter).

use crate::state_delta_merger::{merged_directory, sets_directory};
use crate::state_delta_set::{
    block_of_delta_name, checkpoint_of_name, schedule_file, set_id, Schedule,
};
use psibase::Checksum256;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

/// The default of the slowest supported rate: 15 Mbit/s (the book's
/// example). PROVISIONAL: a node setting until the chain has the
/// parameter (PB-N-O22).
pub const DEFAULT_RATE: u64 = 15_000_000;

/// What a stream of this node is giving a joiner: the set at a
/// checkpoint (if it gives one) and the block deltas from a block on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Lease {
    pub set: Option<u32>,
    pub from_block: u32,
}

/// For the admin read: bytes in files that stand and in files that are
/// replaced and wait, and what was removed since the node started.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Held {
    pub standing_bytes: u64,
    pub waiting_bytes: u64,
    pub freed_bytes: u64,
    pub removed_files: u64,
}

/// What the node, its streams and its merge thread share about one
/// directory of deltas.
#[derive(Default)]
pub struct Shared {
    leases: Vec<(u64, Lease)>,
    next_lease: u64,
    /// The attested set of the merge thread's last pass.
    pub attested: Option<(u32, Checksum256)>,
    /// What the node says is irreversible ([`note_irreversible`]).
    pub irreversible: u32,
    /// The slowest supported rate the merge thread was started with.
    pub rate: u64,
    pub held: Held,
}

fn registry() -> &'static Mutex<HashMap<PathBuf, Arc<Mutex<Shared>>>> {
    static REGISTRY: OnceLock<Mutex<HashMap<PathBuf, Arc<Mutex<Shared>>>>> = OnceLock::new();
    REGISTRY.get_or_init(Default::default)
}

/// The shared part for the deltas in `deltas`.
pub fn shared(deltas: &Path) -> Arc<Mutex<Shared>> {
    registry()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .entry(deltas.to_path_buf())
        .or_default()
        .clone()
}

/// The node's chain is irreversible through block `number`. (The node
/// says it, after every block: a node that does not vote learns it
/// later than the headers it runs say it.)
pub fn note_irreversible(deltas: &Path, number: u32) {
    let shared = shared(deltas);
    let mut shared = shared.lock().unwrap_or_else(|e| e.into_inner());
    shared.irreversible = shared.irreversible.max(number);
}

/// Held while a stream gives a joiner files.
pub struct LeaseGuard {
    shared: Arc<Mutex<Shared>>,
    id: u64,
}

impl LeaseGuard {
    /// The stream is past the set: it gives block deltas from here on.
    pub fn moved_to(&self, lease: Lease) {
        let mut shared = self.shared.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(mine) = shared.leases.iter_mut().find(|(id, _)| *id == self.id) {
            mine.1 = lease;
        }
    }
}

impl Drop for LeaseGuard {
    fn drop(&mut self) {
        let mut shared = self.shared.lock().unwrap_or_else(|e| e.into_inner());
        shared.leases.retain(|(id, _)| *id != self.id);
    }
}

/// A stream begins to give `lease`. Taken before the stream opens a
/// file; a file that went before that is not there, and the stream says
/// so to the joiner.
pub fn lease(deltas: &Path, lease: Lease) -> LeaseGuard {
    let shared = shared(deltas);
    let id = {
        let mut inner = shared.lock().unwrap_or_else(|e| e.into_inner());
        inner.next_lease += 1;
        let id = inner.next_lease;
        inner.leases.push((id, lease));
        id
    };
    LeaseGuard { shared, id }
}

/// Why a file stays.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Keep {
    /// No set is attested (or this node's set at the attested checkpoint
    /// is not the attested one).
    NoAttestedSet,
    /// It is of the attested set or of a newer one, or the merge thread
    /// works with it.
    Named,
    /// A block's delta from the attested checkpoint on, or from a kept
    /// set's checkpoint on.
    Tail,
    /// The grace time has not passed.
    Grace,
    /// A stream is giving it to a joiner.
    Served,
}

/// What the rules are asked against.
pub struct View<'a> {
    /// The attested checkpoint, if this node's set there is the attested one.
    pub attested: Option<u32>,
    /// Every schedule file that is kept: checkpoint -> the deltas it names.
    pub schedules: &'a BTreeMap<u32, BTreeSet<Checksum256>>,
    /// What the merge thread's own state names (entries, finished merges).
    pub current: &'a BTreeSet<Checksum256>,
    pub leases: &'a [Lease],
    /// Whether the grace time of the set at this checkpoint has passed.
    pub grace_passed: &'a dyn Fn(u32) -> bool,
}

/// May the set at `checkpoint` (its schedule, its directory block) go?
pub fn old_set(checkpoint: u32, view: &View) -> Result<(), Keep> {
    let Some(attested) = view.attested else {
        return Err(Keep::NoAttestedSet);
    };
    if checkpoint >= attested {
        return Err(Keep::Named);
    }
    if !(view.grace_passed)(checkpoint) {
        return Err(Keep::Grace);
    }
    if view
        .leases
        .iter()
        .any(|lease| lease.set == Some(checkpoint))
    {
        return Err(Keep::Served);
    }
    Ok(())
}

/// May the merged delta `id` go?
pub fn merged_delta(id: &Checksum256, view: &View) -> Result<(), Keep> {
    let Some(attested) = view.attested else {
        return Err(Keep::NoAttestedSet);
    };
    if view.current.contains(id)
        || view
            .schedules
            .range(attested..)
            .any(|(_, names)| names.contains(id))
    {
        return Err(Keep::Named);
    }
    // An older set that is kept names it: for its grace time, or for the
    // stream that is giving it.
    for (checkpoint, names) in view.schedules.range(..attested) {
        if names.contains(id) {
            return Err(match old_set(*checkpoint, view) {
                Err(Keep::Served) => Keep::Served,
                _ => Keep::Grace,
            });
        }
    }
    Ok(())
}

/// May the delta of block `number` go?
pub fn block_delta(number: u32, view: &View) -> Result<(), Keep> {
    let Some(attested) = view.attested else {
        return Err(Keep::NoAttestedSet);
    };
    if number >= attested {
        return Err(Keep::Tail);
    }
    if view
        .schedules
        .keys()
        .next()
        .is_some_and(|oldest| number >= *oldest)
    {
        // (the tail of an older set that is still kept)
        return Err(Keep::Grace);
    }
    if view
        .leases
        .iter()
        .any(|lease| number >= lease.from_block.min(lease.set.unwrap_or(u32::MAX)))
    {
        return Err(Keep::Served);
    }
    Ok(())
}

/// The grace time: `bytes` at `rate` bits a second.
pub fn grace(bytes: u64, rate: u64) -> Duration {
    if rate == 0 {
        return Duration::ZERO;
    }
    Duration::from_secs_f64(bytes as f64 * 8.0 / rate as f64)
}

fn names_of(schedule: &Schedule) -> BTreeSet<Checksum256> {
    schedule
        .entries
        .iter()
        .map(|entry| entry.made.reference.id)
        .collect()
}

/// Every schedule kept in `sets`: checkpoint -> (what it names, its bytes).
pub fn kept_schedules(sets: &Path) -> BTreeMap<u32, (BTreeSet<Checksum256>, u64, Checksum256)> {
    let mut found = BTreeMap::new();
    let Ok(files) = std::fs::read_dir(sets) else {
        return found;
    };
    for file in files.flatten() {
        let name = file.file_name();
        let Some(checkpoint) = name
            .to_str()
            .and_then(|name| checkpoint_of_name(name, ".state"))
        else {
            continue;
        };
        let Some(schedule) = std::fs::read_to_string(file.path())
            .ok()
            .and_then(|text| Schedule::from_text(&text, |_| None).ok())
            .filter(|schedule| schedule.checkpoint == Some(checkpoint))
        else {
            continue;
        };
        let bytes = schedule
            .entries
            .iter()
            .map(|entry| entry.made.reference.size)
            .sum();
        let id = set_id(&crate::state_delta_set::set_directory(&schedule.entries));
        found.insert(checkpoint, (names_of(&schedule), bytes, id));
    }
    found
}

/// The id of the block a block delta's file is named for
/// ([`block_of_delta_name`]: exactly the name the node writes).
fn block_id_of_name(name: &str) -> Option<Checksum256> {
    block_of_delta_name(name)?;
    Checksum256::try_from(psio::hex::from_hex(name.strip_suffix(".delta")?).ok()?).ok()
}

/// The id a merged delta's file is named for: exactly what the merger
/// writes. Any other name names none.
fn id_of_name(name: &str) -> Option<Checksum256> {
    let id = Checksum256::try_from(psio::hex::from_hex(name.strip_suffix(".delta")?).ok()?).ok()?;
    let written = crate::state_delta_set::file_of(Path::new(""), &id);
    (written.file_name().and_then(|n| n.to_str()) == Some(name)).then_some(id)
}

/// What [`check`] found of one set that is kept.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Checked {
    pub checkpoint: u32,
    pub id: Checksum256,
    pub deltas: usize,
    pub bytes: u64,
}

/// Reads every file the kept sets of `deltas` name and holds each to
/// its name: a delta's bytes to its id and size, a set's directory
/// block to the schedule beside it. With the sets, the merged deltas
/// that no kept schedule and not the merge state names. For tests and
/// for `psinode-rs-delta-merge --check`; the node does not call it.
pub fn check(deltas: &Path) -> Result<(Vec<Checked>, Vec<PathBuf>), String> {
    use crate::state_delta_set::{file_of, made_of_bytes, set_directory};
    // (the deltas are in a directory of the database's)
    if deltas
        .ancestors()
        .skip(1)
        .take(2)
        .any(crate::state_deltas::join_is_unfinished)
    {
        return Err(crate::state_deltas::JOIN_UNFINISHED.to_string());
    }
    let (sets, merged) = (sets_directory(deltas), merged_directory(deltas));
    let mut named = BTreeSet::new();
    let mut checked = Vec::new();
    let mut read = BTreeMap::new();
    for (checkpoint, (_, _, id)) in kept_schedules(&sets) {
        let text =
            std::fs::read_to_string(schedule_file(&sets, checkpoint)).map_err(|e| e.to_string())?;
        let schedule = Schedule::from_text(&text, |_| None)?;
        let block = set_directory(&schedule.entries);
        let path = sets.join(format!("{checkpoint:08x}.set"));
        match std::fs::read(&path) {
            Ok(kept) if kept == block => {}
            Ok(_) => {
                return Err(format!(
                    "{}: not the directory block of the schedule beside it",
                    path.display()
                ))
            }
            Err(e) => return Err(format!("{}: {e}", path.display())),
        }
        let mut bytes = 0;
        for entry in &schedule.entries {
            let reference = entry.made.reference;
            named.insert(reference.id);
            bytes += reference.size;
            if read.contains_key(&reference.id) {
                continue;
            }
            let path = file_of(&merged, &reference.id);
            let file = std::fs::read(&path).map_err(|e| {
                format!(
                    "the set at block {checkpoint} names {}: {e}",
                    path.display()
                )
            })?;
            if made_of_bytes(&file).reference != reference {
                return Err(format!(
                    "the set at block {checkpoint} names {}: its bytes are not of that id and size",
                    path.display()
                ));
            }
            read.insert(reference.id, ());
        }
        checked.push(Checked {
            checkpoint,
            id,
            deltas: schedule.entries.len(),
            bytes,
        });
    }
    // What the merge state names besides: the merges that are done
    // before their place.
    if let Ok(text) = std::fs::read_to_string(crate::state_delta_merger::state_file(deltas)) {
        let _ = Schedule::from_text(&text, |words| {
            if words[0] == "ready" && words.len() == 6 {
                named.extend(crate::state_delta_set::id_of_hex(words[3]));
            }
            Some(())
        })
        .map(|schedule| named.extend(names_of(&schedule)));
    }
    let mut unnamed = Vec::new();
    if let Ok(files) = std::fs::read_dir(&merged) {
        for file in files.flatten() {
            let name = file.file_name();
            match name.to_str().and_then(id_of_name) {
                Some(id) if named.contains(&id) => {}
                _ => unnamed.push(file.path()),
            }
        }
    }
    unnamed.sort();
    Ok((checked, unnamed))
}

/// The merge thread's part.
pub struct Pruner {
    deltas: PathBuf,
    /// The slowest supported rate, bits a second.
    pub rate: u64,
    shared: Arc<Mutex<Shared>>,
    /// An older set -> when its grace time ends.
    waiting: BTreeMap<u32, Instant>,
    /// A fork's block delta -> when its grace time ends.
    forks: HashMap<PathBuf, Instant>,
    /// The attested checkpoint the last pass was made for, and when.
    last: Option<(u32, Instant)>,
    /// For tests: the removal of every file waits this long.
    pub pause: Option<Duration>,
}

impl Pruner {
    pub fn new(deltas: &Path, rate: u64) -> Pruner {
        shared(deltas)
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .rate = rate;
        Pruner {
            deltas: deltas.to_path_buf(),
            rate,
            shared: shared(deltas),
            waiting: BTreeMap::new(),
            forks: HashMap::new(),
            last: None,
            pause: None,
        }
    }

    /// What the node has said is irreversible.
    pub fn irreversible(&self) -> u32 {
        self.shared
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .irreversible
    }

    /// The next pass is made whatever the time since the last.
    pub fn forget(&mut self) {
        self.last = None;
    }

    fn remove(&self, path: &Path, freed: &mut u64, removed: &mut u64) {
        let bytes = std::fs::metadata(path).map(|m| m.len()).unwrap_or(0);
        if let Some(pause) = self.pause {
            std::thread::sleep(pause);
        }
        if std::fs::remove_file(path).is_ok() {
            *freed += bytes;
            *removed += 1;
        }
    }

    /// One pass. `chain`: the attested set, by the state at the head
    /// (its revealing block irreversible). `current`: what the merge thread's own state names;
    /// `writing`: the `.partial` files of merges under way.
    /// `canonical(n)`: the id of this chain's block `n`, for a block at
    /// or below `irreversible` (`None`: not known). `true`: something was
    /// removed or waits (the caller looks again soon).
    pub fn pass(
        &mut self,
        chain: Option<(u32, Checksum256)>,
        current: &BTreeSet<Checksum256>,
        writing: &BTreeSet<PathBuf>,
        irreversible: u32,
        canonical: &mut dyn FnMut(u32) -> Option<Checksum256>,
    ) -> bool {
        let now = Instant::now();
        // Not every 100 ms: when the attested set moves, when something
        // waits, and now and then for the forks.
        let due = match self.last {
            Some((last, _)) if last != chain.map_or(0, |(through, _)| through) => true,
            Some((_, at)) => {
                !self.waiting.is_empty() && now.duration_since(at) >= Duration::from_millis(200)
                    || now.duration_since(at) >= Duration::from_secs(5)
            }
            None => true,
        };
        if !due {
            return false;
        }
        let moved = self
            .last
            .is_none_or(|(last, _)| last != chain.map_or(0, |(through, _)| through));
        self.last = Some((chain.map_or(0, |(through, _)| through), now));
        let sets = sets_directory(&self.deltas);
        let merged = merged_directory(&self.deltas);
        let kept = kept_schedules(&sets);
        // The lock is held for the whole pass: a stream that begins
        // while files go waits for its lease, then finds what is left.
        let shared = self.shared.clone();
        let mut shared = shared.lock().unwrap_or_else(|e| e.into_inner());
        shared.attested = chain;
        // (i): attested, and this node's set there is the attested one.
        let attested = chain.and_then(|(through, id)| match kept.get(&through) {
            Some((_, _, own)) if *own == id => Some(through),
            Some((_, _, own)) => {
                if moved {
                    log::error!(target: "psinode",
                        "The attested delta set at block {through} is {}, and this node's is {}: nothing is removed",
                        psio::hex::to_hex(&id), psio::hex::to_hex(own));
                }
                None
            }
            // (a set from before this node joined: it has nothing older)
            None => None,
        });
        let schedules: BTreeMap<u32, BTreeSet<Checksum256>> = kept
            .iter()
            .map(|(c, (names, _, _))| (*c, names.clone()))
            .collect();
        let leases: Vec<Lease> = shared.leases.iter().map(|(_, lease)| *lease).collect();
        let (mut freed, mut removed) = (0u64, 0u64);
        // (ii): the clock of each older set starts when an attested set
        // above it is first seen.
        if let Some(attested) = attested {
            let size = kept.get(&attested).map_or(0, |(_, bytes, _)| *bytes);
            for checkpoint in kept.range(..attested).map(|(c, _)| *c) {
                self.waiting
                    .entry(checkpoint)
                    .or_insert(now + grace(size, self.rate));
            }
        }
        self.waiting
            .retain(|checkpoint, _| kept.contains_key(checkpoint));
        let waiting = self.waiting.clone();
        let grace_passed = |checkpoint: u32| {
            waiting
                .get(&checkpoint)
                .is_some_and(|deadline| *deadline <= now)
        };
        let mut schedules_left = schedules.clone();
        // The older sets first: the schedule, then the directory block.
        for checkpoint in schedules.keys().copied() {
            let view = View {
                attested,
                schedules: &schedules_left,
                current,
                leases: &leases,
                grace_passed: &grace_passed,
            };
            if old_set(checkpoint, &view).is_ok() {
                self.remove(&schedule_file(&sets, checkpoint), &mut freed, &mut removed);
                self.remove(
                    &sets.join(format!("{checkpoint:08x}.set")),
                    &mut freed,
                    &mut removed,
                );
                schedules_left.remove(&checkpoint);
                self.waiting.remove(&checkpoint);
            }
        }
        // (a directory block whose schedule went in an earlier life)
        if attested.is_some() {
            if let Ok(files) = std::fs::read_dir(&sets) {
                for file in files.flatten() {
                    let name = file.file_name();
                    let Some(checkpoint) =
                        name.to_str().and_then(|n| checkpoint_of_name(n, ".set"))
                    else {
                        continue;
                    };
                    if attested.is_some_and(|a| checkpoint < a)
                        && !schedule_file(&sets, checkpoint).exists()
                    {
                        self.remove(&file.path(), &mut freed, &mut removed);
                    }
                }
            }
        }
        let view = View {
            attested,
            schedules: &schedules_left,
            current,
            leases: &leases,
            grace_passed: &grace_passed,
        };
        let (mut standing, mut held_waiting) = (0u64, 0u64);
        // The merged deltas, and what a merge left.
        if let Ok(files) = std::fs::read_dir(&merged) {
            for file in files.flatten() {
                let path = file.path();
                let name = file.file_name();
                let Some(name) = name.to_str() else { continue };
                let bytes = file.metadata().map(|m| m.len()).unwrap_or(0);
                if name.ends_with(".partial") {
                    if attested.is_some() && !writing.contains(&path) {
                        self.remove(&path, &mut freed, &mut removed);
                    }
                    continue;
                }
                let Some(id) = id_of_name(name) else { continue };
                match merged_delta(&id, &view) {
                    Ok(()) => self.remove(&path, &mut freed, &mut removed),
                    Err(Keep::Grace | Keep::Served) => held_waiting += bytes,
                    Err(_) => standing += bytes,
                }
            }
        }
        // The blocks' deltas.
        if let Ok(files) = std::fs::read_dir(&self.deltas) {
            for file in files.flatten() {
                let path = file.path();
                let name = file.file_name();
                let Some(name) = name.to_str() else { continue };
                let Some(number) = block_of_delta_name(name) else {
                    continue;
                };
                let bytes = file.metadata().map(|m| m.len()).unwrap_or(0);
                match block_delta(number, &view) {
                    Ok(()) => self.remove(&path, &mut freed, &mut removed),
                    Err(Keep::NoAttestedSet) => standing += bytes,
                    Err(keep) => {
                        // A block of a fork that was abandoned.
                        let foreign = number <= irreversible
                            && block_id_of_name(name)
                                .is_some_and(|id| canonical(number).is_some_and(|own| own != id));
                        if foreign {
                            let deadline = *self
                                .forks
                                .entry(path.clone())
                                .or_insert(now + grace(bytes, self.rate));
                            if deadline <= now
                                && !leases
                                    .iter()
                                    .any(|l| number >= l.from_block.min(l.set.unwrap_or(u32::MAX)))
                            {
                                self.remove(&path, &mut freed, &mut removed);
                                self.forks.remove(&path);
                                continue;
                            }
                            held_waiting += bytes;
                        } else if keep == Keep::Tail {
                            standing += bytes;
                        } else {
                            held_waiting += bytes;
                        }
                    }
                }
            }
        }
        self.forks.retain(|path, _| path.exists());
        shared.held.standing_bytes = standing;
        shared.held.waiting_bytes = held_waiting;
        shared.held.freed_bytes += freed;
        shared.held.removed_files += removed;
        if removed != 0 {
            log::info!(target: "psinode",
                "Delta files removed: {removed} files, {freed} bytes freed (the attested set is at block {}); {standing} bytes stand, {held_waiting} bytes are replaced and wait",
                attested.unwrap_or(0));
        }
        removed != 0 || !self.waiting.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(n: u8) -> Checksum256 {
        psibase::sha256(&[n])
    }

    struct Case {
        attested: Option<u32>,
        schedules: BTreeMap<u32, BTreeSet<Checksum256>>,
        current: BTreeSet<Checksum256>,
        leases: Vec<Lease>,
        passed: bool,
    }

    impl Case {
        /// Sets at 7, 11 and 15; 15 is attested. `id(1)` is named by 7
        /// alone, `id(2)` by 7 and 11, `id(3)` by all, `id(4)` by 15 and
        /// by a newer set at 19.
        fn new() -> Case {
            let names = |ids: &[u8]| ids.iter().map(|n| id(*n)).collect::<BTreeSet<_>>();
            Case {
                attested: Some(15),
                schedules: [
                    (7, names(&[1, 2, 3])),
                    (11, names(&[2, 3])),
                    (15, names(&[3, 4])),
                    (19, names(&[4, 5])),
                ]
                .into(),
                current: names(&[5, 6]),
                leases: Vec::new(),
                passed: true,
            }
        }
        fn ask<T>(&self, f: impl Fn(&View) -> T) -> T {
            let passed = self.passed;
            let grace_passed = move |_: u32| passed;
            f(&View {
                attested: self.attested,
                schedules: &self.schedules,
                current: &self.current,
                leases: &self.leases,
                grace_passed: &grace_passed,
            })
        }
    }

    /// Every condition holds: the older sets, what they alone name and
    /// the blocks below them go; nothing else does.
    #[test]
    fn what_goes_when_every_condition_holds() {
        let case = Case::new();
        assert_eq!(case.ask(|v| old_set(7, v)), Ok(()));
        assert_eq!(case.ask(|v| old_set(11, v)), Ok(()));
        assert_eq!(
            case.ask(|v| old_set(15, v)),
            Err(Keep::Named),
            "the attested set"
        );
        assert_eq!(
            case.ask(|v| old_set(19, v)),
            Err(Keep::Named),
            "a newer set, not attested yet"
        );
        // A merged delta goes when no kept schedule names it: with the
        // older sets still kept it waits for them.
        assert_eq!(case.ask(|v| merged_delta(&id(1), v)), Err(Keep::Grace));
        let mut after = Case::new();
        after.schedules.remove(&7);
        after.schedules.remove(&11);
        assert_eq!(after.ask(|v| merged_delta(&id(1), v)), Ok(()));
        assert_eq!(after.ask(|v| merged_delta(&id(2), v)), Ok(()));
        assert_eq!(
            after.ask(|v| merged_delta(&id(3), v)),
            Err(Keep::Named),
            "of the attested set"
        );
        assert_eq!(after.ask(|v| merged_delta(&id(4), v)), Err(Keep::Named));
        assert_eq!(
            after.ask(|v| merged_delta(&id(5), v)),
            Err(Keep::Named),
            "of a newer set"
        );
        assert_eq!(
            after.ask(|v| merged_delta(&id(6), v)),
            Err(Keep::Named),
            "the merge thread's"
        );
        assert_eq!(
            after.ask(|v| merged_delta(&id(9), v)),
            Ok(()),
            "named by nothing"
        );
        // Blocks: below the attested checkpoint and every kept set.
        assert_eq!(after.ask(|v| block_delta(14, v)), Ok(()));
        assert_eq!(
            after.ask(|v| block_delta(15, v)),
            Err(Keep::Tail),
            "the attested set's last block"
        );
        assert_eq!(
            after.ask(|v| block_delta(40, v)),
            Err(Keep::Tail),
            "the head's"
        );
        assert_eq!(case.ask(|v| block_delta(6, v)), Ok(()));
        assert_eq!(
            case.ask(|v| block_delta(7, v)),
            Err(Keep::Grace),
            "the tail of an older set that is kept"
        );
    }

    /// (i) alone: nothing is attested.
    #[test]
    fn with_no_attested_set_nothing_goes() {
        let mut case = Case::new();
        case.attested = None;
        case.schedules.remove(&7);
        case.schedules.remove(&11);
        assert_eq!(case.ask(|v| old_set(7, v)), Err(Keep::NoAttestedSet));
        assert_eq!(
            case.ask(|v| merged_delta(&id(1), v)),
            Err(Keep::NoAttestedSet)
        );
        assert_eq!(
            case.ask(|v| merged_delta(&id(9), v)),
            Err(Keep::NoAttestedSet)
        );
        assert_eq!(case.ask(|v| block_delta(3, v)), Err(Keep::NoAttestedSet));
    }

    /// (i) alone, the other way: the set that is attested is an older
    /// one; what a newer, unattested set replaced stays.
    #[test]
    fn what_only_an_unattested_set_replaced_stays() {
        let mut case = Case::new();
        case.attested = Some(11);
        assert_eq!(case.ask(|v| old_set(11, v)), Err(Keep::Named));
        assert_eq!(case.ask(|v| old_set(7, v)), Ok(()));
        case.schedules.remove(&7);
        // id(2) is of the attested set at 11, though the set at 15 has replaced it.
        assert_eq!(case.ask(|v| merged_delta(&id(2), v)), Err(Keep::Named));
        assert_eq!(case.ask(|v| block_delta(12, v)), Err(Keep::Tail));
        assert_eq!(case.ask(|v| block_delta(10, v)), Ok(()));
    }

    /// (ii) alone: the grace time has not passed.
    #[test]
    fn within_the_grace_time_nothing_goes() {
        let mut case = Case::new();
        case.passed = false;
        assert_eq!(case.ask(|v| old_set(7, v)), Err(Keep::Grace));
        assert_eq!(case.ask(|v| old_set(11, v)), Err(Keep::Grace));
        assert_eq!(case.ask(|v| merged_delta(&id(1), v)), Err(Keep::Grace));
        assert_eq!(case.ask(|v| merged_delta(&id(2), v)), Err(Keep::Grace));
        assert_eq!(case.ask(|v| block_delta(8, v)), Err(Keep::Grace));
        assert_eq!(
            grace(75_000_000_000, DEFAULT_RATE),
            Duration::from_secs(40_000),
            "the book's example: about 11 hours"
        );
        assert_eq!(grace(1 << 30, 0), Duration::ZERO);
    }

    /// (iii) alone: a stream is giving the set at 7 to a joiner.
    #[test]
    fn what_a_stream_is_giving_stays() {
        let mut case = Case::new();
        case.leases = vec![Lease {
            set: Some(7),
            from_block: 7,
        }];
        assert_eq!(case.ask(|v| old_set(7, v)), Err(Keep::Served));
        assert_eq!(case.ask(|v| old_set(11, v)), Ok(()));
        assert_eq!(case.ask(|v| merged_delta(&id(1), v)), Err(Keep::Served));
        // With the set at 11 gone, id(2) is still of the set being given.
        case.schedules.remove(&11);
        assert_eq!(case.ask(|v| merged_delta(&id(2), v)), Err(Keep::Served));
        // The blocks' deltas a stream is at: from its block on.
        let mut tail = Case::new();
        tail.schedules.remove(&7);
        tail.schedules.remove(&11);
        tail.leases = vec![Lease {
            set: None,
            from_block: 9,
        }];
        assert_eq!(tail.ask(|v| block_delta(9, v)), Err(Keep::Served));
        assert_eq!(tail.ask(|v| block_delta(12, v)), Err(Keep::Served));
        assert_eq!(tail.ask(|v| block_delta(8, v)), Ok(()));
    }

    /// The registry: a lease is there until its guard goes.
    #[test]
    fn a_lease_is_held_until_the_stream_ends() {
        let dir = std::env::temp_dir().join(format!("psinode-prune-lease-{}", std::process::id()));
        let guard = lease(
            &dir,
            Lease {
                set: Some(3),
                from_block: 3,
            },
        );
        assert_eq!(shared(&dir).lock().unwrap().leases.len(), 1);
        guard.moved_to(Lease {
            set: None,
            from_block: 4,
        });
        assert_eq!(
            shared(&dir).lock().unwrap().leases[0].1,
            Lease {
                set: None,
                from_block: 4
            }
        );
        drop(guard);
        assert!(shared(&dir).lock().unwrap().leases.is_empty());
    }

    /// The files of a node: sets at 7, 11, 15 and 19 as in [`Case`],
    /// the deltas they name, the deltas of blocks 5 to 20, and what a
    /// merge left.
    struct Files {
        deltas: PathBuf,
    }

    impl Files {
        fn new(name: &str) -> Files {
            use crate::state_delta_set::{keep_schedule, Entry, Kind, Made, Params};
            let deltas =
                std::env::temp_dir().join(format!("psinode-prune-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&deltas);
            let (merged, sets) = (merged_directory(&deltas), sets_directory(&deltas));
            std::fs::create_dir_all(&merged).unwrap();
            std::fs::create_dir_all(&sets).unwrap();
            for n in 1..=6u8 {
                std::fs::write(
                    crate::state_delta_set::file_of(&merged, &id(n)),
                    vec![n; 1000],
                )
                .unwrap();
            }
            std::fs::write(merged.join("00000002-00000007.partial"), b"left").unwrap();
            for (checkpoint, names) in [
                (7u32, vec![1u8, 2, 3]),
                (11, vec![2, 3]),
                (15, vec![3, 4]),
                (19, vec![4, 5]),
            ] {
                let mut schedule = Schedule::new(Params::default());
                let mut first = 2;
                for (index, n) in names.iter().enumerate() {
                    let last = if index + 1 == names.len() {
                        checkpoint
                    } else {
                        first
                    };
                    schedule.entries.push(Entry {
                        first,
                        last,
                        kind: Kind::Level(0),
                        made: Made {
                            reference: psibase::StateDeltaRef {
                                id: id(*n),
                                size: 1000,
                            },
                            tsize: 1000,
                        },
                        reserved: false,
                    });
                    first = last + 1;
                }
                schedule.checkpoint = Some(checkpoint);
                keep_schedule(&sets, &schedule).unwrap();
                std::fs::write(sets.join(format!("{checkpoint:08x}.set")), b"directory").unwrap();
            }
            for block in 5..=20u32 {
                std::fs::write(deltas.join(Files::block(block, 0)), vec![0u8; 100]).unwrap();
            }
            Files { deltas }
        }
        /// The name of the delta of a block `number` (`fork`: of another block of that number).
        fn block(number: u32, fork: u8) -> String {
            format!("{number:08X}{}.delta", format!("{fork:02X}").repeat(28))
        }
        fn block_id(number: u32, fork: u8) -> Checksum256 {
            block_id_of_name(&Files::block(number, fork)).unwrap()
        }
        fn attested_id(&self, checkpoint: u32) -> Checksum256 {
            kept_schedules(&sets_directory(&self.deltas))[&checkpoint].2
        }
        fn pass(&self, pruner: &mut Pruner, chain: Option<(u32, Checksum256)>) -> bool {
            pruner.forget();
            let current: BTreeSet<Checksum256> = [id(5), id(6)].into();
            pruner.pass(chain, &current, &BTreeSet::new(), 20, &mut |n| {
                Some(Files::block_id(n, 0))
            })
        }
        /// What is there: the sets, the merged deltas (by their number), the blocks, the rest.
        fn there(&self) -> String {
            let list = |directory: &Path, suffix: &str| -> Vec<String> {
                let mut names: Vec<String> = std::fs::read_dir(directory)
                    .unwrap()
                    .flatten()
                    .filter_map(|f| f.file_name().to_str().map(str::to_string))
                    .filter(|n| n.ends_with(suffix))
                    .collect();
                names.sort();
                names
            };
            let number = |name: &str| u32::from_str_radix(&name[..8], 16).unwrap().to_string();
            let sets = sets_directory(&self.deltas);
            let merged = merged_directory(&self.deltas);
            let deltas: Vec<String> = (1..=9u8)
                .filter(|n| crate::state_delta_set::file_of(&merged, &id(*n)).exists())
                .map(|n| n.to_string())
                .collect();
            let blocks: Vec<String> = list(&self.deltas, ".delta")
                .iter()
                .map(|n| number(n))
                .collect();
            format!(
                "schedules {}; sets {}; merged {}; partial {}; blocks {}",
                list(&sets, ".state")
                    .iter()
                    .map(|n| number(n))
                    .collect::<Vec<_>>()
                    .join(","),
                list(&sets, ".set")
                    .iter()
                    .map(|n| number(n))
                    .collect::<Vec<_>>()
                    .join(","),
                deltas.join(","),
                list(&merged, ".partial").len(),
                match (blocks.first(), blocks.last()) {
                    (Some(first), Some(last)) => format!("{first}..{last} ({})", blocks.len()),
                    _ => "none".to_string(),
                }
            )
        }
    }

    impl Drop for Files {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.deltas);
        }
    }

    const ALL: &str =
        "schedules 7,11,15,19; sets 7,11,15,19; merged 1,2,3,4,5,6; partial 1; blocks 5..20 (16)";

    /// On the files: nothing goes with no attested set, nor when the
    /// attested id is not this node's; with it, exactly what the older
    /// sets alone named.
    #[test]
    fn a_pass_over_the_files() {
        let files = Files::new("pass");
        let mut pruner = Pruner::new(&files.deltas, 0);
        assert!(!files.pass(&mut pruner, None));
        assert_eq!(files.there(), ALL);
        assert!(!files.pass(&mut pruner, Some((15, id(99)))));
        assert_eq!(files.there(), ALL, "the attested id is not this node's");
        assert!(!files.pass(&mut pruner, Some((16, id(99)))));
        assert_eq!(
            files.there(),
            ALL,
            "this node has no set at the attested checkpoint"
        );
        let held = shared(&files.deltas).lock().unwrap().held;
        assert_eq!(
            (held.standing_bytes, held.waiting_bytes, held.freed_bytes),
            (6000 + 1600, 0, 0)
        );
        assert!(files.pass(&mut pruner, Some((15, files.attested_id(15)))));
        assert_eq!(
            files.there(),
            "schedules 15,19; sets 15,19; merged 3,4,5,6; partial 0; blocks 15..20 (6)"
        );
        let held = shared(&files.deltas).lock().unwrap().held;
        assert_eq!(
            (held.standing_bytes, held.waiting_bytes, held.removed_files),
            (4000 + 600, 0, 4 + 2 + 1 + 10)
        );
        // Again: nothing more.
        assert!(!files.pass(&mut pruner, Some((15, files.attested_id(15)))));
        assert_eq!(
            files.there(),
            "schedules 15,19; sets 15,19; merged 3,4,5,6; partial 0; blocks 15..20 (6)"
        );
    }

    /// The grace time on the files: within it everything stays and is
    /// counted as replaced and waiting.
    #[test]
    fn a_pass_within_the_grace_time() {
        let files = Files::new("grace");
        // 2000 bytes at 1 bit a second: more than four hours.
        let mut pruner = Pruner::new(&files.deltas, 1);
        assert!(
            files.pass(&mut pruner, Some((15, files.attested_id(15)))),
            "something waits"
        );
        // (what a merge left, and the blocks below every kept set, go at once)
        assert_eq!(files.there(), "schedules 7,11,15,19; sets 7,11,15,19; merged 1,2,3,4,5,6; partial 0; blocks 7..20 (14)");
        let held = shared(&files.deltas).lock().unwrap().held;
        assert_eq!(
            (held.standing_bytes, held.waiting_bytes),
            (4000 + 600, 2000 + 800)
        );
    }

    /// A stream on the files: the set it gives and what that set names
    /// stay until the stream ends.
    #[test]
    fn a_pass_while_a_stream_gives_an_old_set() {
        let files = Files::new("lease");
        let mut pruner = Pruner::new(&files.deltas, 0);
        let stream = lease(
            &files.deltas,
            Lease {
                set: Some(7),
                from_block: 7,
            },
        );
        let chain = Some((15, files.attested_id(15)));
        files.pass(&mut pruner, chain);
        assert_eq!(
            files.there(),
            "schedules 7,15,19; sets 7,15,19; merged 1,2,3,4,5,6; partial 0; blocks 7..20 (14)"
        );
        // The stream is past the set, at the blocks from 12 on.
        stream.moved_to(Lease {
            set: None,
            from_block: 12,
        });
        files.pass(&mut pruner, chain);
        assert_eq!(
            files.there(),
            "schedules 15,19; sets 15,19; merged 3,4,5,6; partial 0; blocks 12..20 (9)"
        );
        drop(stream);
        files.pass(&mut pruner, chain);
        assert_eq!(
            files.there(),
            "schedules 15,19; sets 15,19; merged 3,4,5,6; partial 0; blocks 15..20 (6)"
        );
    }

    /// A stop at any point of a removal: the node that starts again
    /// neither needs a file that went nor keeps one whose schedule went.
    #[test]
    fn a_stop_in_the_middle_of_a_removal() {
        // What a full pass removes, in its order.
        let order = |files: &Files| -> Vec<PathBuf> {
            let (sets, merged) = (
                sets_directory(&files.deltas),
                merged_directory(&files.deltas),
            );
            let mut order = vec![
                schedule_file(&sets, 7),
                sets.join("00000007.set"),
                schedule_file(&sets, 11),
                sets.join("0000000b.set"),
                merged.join("00000002-00000007.partial"),
                crate::state_delta_set::file_of(&merged, &id(1)),
                crate::state_delta_set::file_of(&merged, &id(2)),
            ];
            order.extend((5..15).map(|block| files.deltas.join(Files::block(block, 0))));
            order
        };
        let count = order(&Files::new("stop-count")).len();
        for stopped_after in 0..=count {
            let files = Files::new(&format!("stop-{stopped_after}"));
            for path in order(&files).iter().take(stopped_after) {
                std::fs::remove_file(path).unwrap();
            }
            // Every schedule that is kept has every file it names.
            let merged = merged_directory(&files.deltas);
            for (checkpoint, (names, _, _)) in kept_schedules(&sets_directory(&files.deltas)) {
                for name in names {
                    assert!(
                        crate::state_delta_set::file_of(&merged, &name).exists(),
                        "after {stopped_after} removals the set at {checkpoint} lacks a file"
                    );
                }
            }
            // The node starts again: a pruner that knows nothing.
            let mut pruner = Pruner::new(&files.deltas, 0);
            files.pass(&mut pruner, Some((15, files.attested_id(15))));
            assert_eq!(
                files.there(),
                "schedules 15,19; sets 15,19; merged 3,4,5,6; partial 0; blocks 15..20 (6)",
                "stopped after {stopped_after}"
            );
        }
    }

    /// The delta of a block of an abandoned fork goes once the chain is
    /// irreversible past it; this chain's block of that number stays.
    #[test]
    fn the_delta_of_an_abandoned_forks_block() {
        let files = Files::new("fork");
        std::fs::write(files.deltas.join(Files::block(17, 0xAB)), vec![0u8; 100]).unwrap();
        std::fs::write(files.deltas.join(Files::block(25, 0xAB)), vec![0u8; 100]).unwrap();
        let mut pruner = Pruner::new(&files.deltas, 0);
        // With no attested set it stays, as everything does.
        files.pass(&mut pruner, None);
        assert!(files.deltas.join(Files::block(17, 0xAB)).exists());
        files.pass(&mut pruner, Some((15, files.attested_id(15))));
        assert!(!files.deltas.join(Files::block(17, 0xAB)).exists());
        assert!(
            files.deltas.join(Files::block(17, 0)).exists(),
            "this chain's block 17"
        );
        assert!(
            files.deltas.join(Files::block(25, 0xAB)).exists(),
            "block 25 is not irreversible"
        );
    }

    /// A file whose name is not exactly what this node writes is not a
    /// file of ours: no number is read out of it, and it is left alone.
    #[test]
    fn a_name_that_is_not_exactly_the_digits_names_nothing() {
        assert_eq!(checkpoint_of_name("00000007.state", ".state"), Some(7));
        assert_eq!(checkpoint_of_name("0000001f.set", ".set"), Some(31));
        for name in [
            "+0000007.state",
            "-0000007.state",
            "7.state",
            "000000007.state",
            "0000001F.state",
            " 0000007.state",
            "00000007.set",
            "00000007.state.state",
        ] {
            assert_eq!(checkpoint_of_name(name, ".state"), None, "{name}");
        }
        let block = Files::block(6, 0);
        assert_eq!(block_of_delta_name(&block), Some(6));
        let plus = format!("+{}", &block[1..]);
        let lower = block.replace("0000", "000a").to_lowercase();
        // Seventy bytes, and the eighth is in the middle of a letter.
        let letter = format!("0000000\u{e9}{}", &block[9..]);
        assert_eq!(letter.len(), 70);
        for name in [
            &plus,
            &lower,
            &letter,
            &block[1..].to_string(),
            &format!("{block}.delta"),
        ] {
            assert_eq!(block_of_delta_name(name), None, "{name}");
        }
        assert!(block_id_of_name(&block).is_some());
        assert_eq!(block_id_of_name(&plus), None);
        // A merged delta's file: exactly the name the merger writes.
        let merged = crate::state_delta_set::file_of(Path::new(""), &id(3));
        let merged = merged.file_name().unwrap().to_str().unwrap();
        assert_eq!(id_of_name(merged), Some(id(3)));
        let other_case = if merged.to_uppercase() != merged {
            merged.to_uppercase().replace(".DELTA", ".delta")
        } else {
            merged.to_lowercase()
        };
        for name in [
            format!("+{}", &merged[1..]),
            merged[1..].to_string(),
            format!(" {merged}"),
            other_case,
        ] {
            assert_eq!(id_of_name(&name), None, "{name}");
        }

        let files = Files::new("names");
        let sets = sets_directory(&files.deltas);
        std::fs::rename(sets.join("00000007.state"), sets.join("+0000007.state")).unwrap();
        assert!(
            !kept_schedules(&sets).contains_key(&7),
            "+0000007.state is not the schedule of the set at block 7"
        );
        assert!(crate::state_delta_set::schedule_before(&sets, 11).is_none());
        std::fs::write(files.deltas.join(&plus), vec![0u8; 100]).unwrap();
        std::fs::write(files.deltas.join(&letter), vec![0u8; 100]).unwrap();
        let mut pruner = Pruner::new(&files.deltas, 0);
        assert!(files.pass(&mut pruner, Some((15, files.attested_id(15)))));
        assert!(
            !files.deltas.join(Files::block(6, 0)).exists(),
            "the delta of block 6 goes"
        );
        assert!(
            files.deltas.join(&plus).exists(),
            "a file that is not a block's delta stays"
        );
        assert!(files.deltas.join(&letter).exists());
        assert_eq!(
            crate::state_delta_merger::block_delta_by_number(&files.deltas, 16),
            Some(files.deltas.join(Files::block(16, 0)))
        );
        std::fs::write(
            files
                .deltas
                .join(format!("00000010{}.delta", "+".repeat(56))),
            b"",
        )
        .unwrap();
        assert_eq!(
            crate::state_delta_merger::block_delta_by_number(&files.deltas, 16),
            Some(files.deltas.join(Files::block(16, 0)))
        );
    }
}
