//! A node that joins by state deltas itself
//! (`doc/consensus/state-deltas.md`, section 12, "In the node";
//! `doc/consensus/delta-set-attestation.md`, rule L4 without its steps 1
//! and 2): started with `--delta-sync-from ADDRESS --trusted-head ID`, it
//! brings its own database to the block before the trusted one by deltas
//! from the node at `ADDRESS`, before anything else of it starts, and then
//! starts on that database as it starts on any other: its merge thread
//! goes on from the schedule it was given, it connects to its peers and
//! runs the blocks from the trusted one on, and produces if it is a
//! producer.
//!
//! | The database has | The node |
//! |---|---|
//! | No state | Takes the peer's newest delta set from before the trusted block (the base, the merged deltas), then the block deltas up to the block before the trusted one |
//! | A state more than `--delta-sync-threshold` blocks before the block before the trusted one | Takes the block deltas after its head, up to the block before the trusted one |
//! | A state nearer than that, or at or past it | Takes nothing: it catches up by running blocks, as without the option |
//!
//! The threshold's default is 256 blocks (half a level-L range of the
//! default merge parameters, which is 512). Below it a connection for deltas saves
//! little over running the blocks, which also checks the producers'
//! signatures; above it applying is some hundred times faster than
//! running (`state-deltas.md`, section 9).
//!
//! With `--trusted-genesis ID` (the id of the chain's first block) an
//! empty database takes only a set the producers attested: [`attested`]
//! (`delta-set-attestation.md`, section 10). The rest of this text is of
//! `--trusted-head`.
//!
//! UNATTESTED. What is checked is what `psinoder-delta-sync` checks
//! ([`crate::delta_sync::Join`]): every block delta is the one the next
//! header names, the headers link to each other and to the trusted block,
//! and every chunk and file of the set is the one the set id names. The
//! set id itself is the peer's word; so is the state of the set's
//! checkpoint, of which only the head block's id is tied to the trusted
//! block. Before anything is applied the peer is asked for the header of
//! the trusted block's number: a peer on another chain, or one that does
//! not have the block, is refused with nothing written.
//!
//! Any failure stops the node before it starts (exit status 1) with the
//! reason; the database holds what was applied before it, each group of
//! deltas whole. Started again with the same options the node goes on
//! from its head. Nothing is applied twice: every request names the
//! database's head, and a delta is applied only to the block before its
//! own (`state_deltas::apply_block_deltas`).
//!
//! While this runs the node serves nothing: no HTTP listener, no peer.
//!
//! For tests, `PSINODE_RS_TEST_DELTA_JOIN_PAUSE=STAGE:MS` makes the join
//! sleep `MS` milliseconds each time it is at `STAGE` (`base`: a chunk of
//! the set's first delta is written; `merged`: a chunk of a later one;
//! `proof`: the proof of the attested set is verified and nothing is asked for yet;
//! `set`: the set is whole and not applied; `applied`: the set is
//! applied; `tail`: a group of block deltas is applied; `unmark`: the
//! join has ended at its block and the mark of an unfinished join is
//! still there, about to be removed), after it has
//! logged `Delta join: at STAGE`. `PSINODE_RS_TEST_DELTA_JOIN_BATCH=N`
//! makes a group of block deltas N deltas (64 otherwise).

use crate::delta_sync::{http_get, run_stream, Batch, Join, JoinOptions, Progress};
use crate::settings::Settings;
use psibase::Checksum256;
use psinode_options::options::DeltaSync;
use std::time::{Duration, Instant};

/// How long a message of the stream is waited for. (The peer itself waits
/// up to 30 s for the block after a set's checkpoint.)
const READ_TIMEOUT: Duration = Duration::from_secs(120);

/// What [`join`] did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// `--delta-sync-from` was not given.
    NotAsked,
    /// The database is at or past the block before the trusted one.
    AtTrusted,
    /// The database is within the threshold of it: by blocks.
    Near { behind: u32 },
    /// Deltas were applied; the head is the block before the trusted one.
    Joined {
        head: u32,
        from_set: Option<u32>,
        deltas: u64,
    },
    /// `--trusted-genesis` alone, and the database has a state: it goes
    /// on by running blocks.
    HasState,
}

/// What [`attested`] found.
enum Found {
    Attested(crate::delta_proof::Attested),
    /// The database has a state: the attested path is for an empty one.
    HasState,
    /// The peer has no attested set it can prove.
    Nothing,
    /// The database holds an unfinished join and a state, and no proof
    /// of an attested set: the join was begun with `--trusted-head`.
    NoProofKept,
}

/// Steps 1 and 2 of `doc/consensus/delta-set-attestation.md`, section 5:
/// asks the peer for its proof of an attested delta set and checks it
/// from the chain's first block. The database is opened for the check
/// (the verify services of the producers run in it) and closed again;
/// no state is written.
///
/// `older_than`: the newest the peer can prove whose checkpoint is before
/// this block, not the newest of all.
fn attested(
    settings: &Settings,
    address: &str,
    host: &str,
    genesis: &Checksum256,
    older_than: Option<u32>,
) -> Result<Found, String> {
    use psinode_native::db::{Database, SharedDatabase};
    let state = settings.database.join("state");
    if state.exists() {
        let _ = psinode_storage::wait_unlocked(&state, Duration::from_secs(2));
    }
    std::fs::create_dir_all(&settings.database)
        .map_err(|e| format!("{}: {e}", settings.database.display()))?;
    let shared = SharedDatabase::open_to_join(
        &settings.database,
        &settings.db,
        psinode_storage::OpenMode::Resize,
    )
    .map_err(|e| format!("{}: {e}", settings.database.display()))?;
    let has_state = {
        let db = Database::new(shared.clone(), shared.get_head());
        let _reading = db.start_read().map_err(|e| e.to_string())?;
        db.kv_get::<psibase::StatusRow, _>(psibase::StatusRow::DB, &psibase::status_key())
            .map_err(|e| e.to_string())?
            .is_some_and(|status| status.head.is_some())
    };
    if has_state && psinode_native::state_deltas::join_is_unfinished(&settings.database) {
        return unfinished(settings, &shared, genesis);
    }
    if has_state {
        return Ok(Found::HasState);
    }
    let which =
        older_than.map_or_else(|| "newest".to_string(), |before| format!("before/{before}"));
    let Some(bytes) = http_get(
        address,
        host,
        &format!("{}{which}", crate::http::DELTA_SET_PROOF_TARGET),
    )?
    else {
        return Ok(Found::Nothing);
    };
    let proof: psibase::DeltaSetProof = psibase::exact_pssz(&bytes)
        .map_err(|e| format!("{address}: the proof of the attested delta set: {e}"))?;
    let artifacts = settings
        .artifacts
        .as_ref()
        .map(psizam::engine::ArtifactCache::in_directory);
    let wasm_cache =
        psinode_native::vm_engine::WasmCache::new(16, artifacts).map_err(|e| e.to_string())?;
    let system_context = std::rc::Rc::new(psinode_native::system_context::SystemContext::new(
        shared.clone(),
        wasm_cache,
    ));
    let chain = psinode_native::fork_db::ForkDb::new(system_context).map_err(|e| e.to_string())?;
    let found = crate::delta_proof::verify(&chain, genesis, &proof).map_err(|e| {
        format!(
            "{address}: the proof of the attested delta set is refused: {e}. Nothing was applied"
        )
    })?;
    // Kept, for the node that joins from this one: the one proof this
    // database, which has no state, keeps.
    crate::delta_proof::keep_alone(&shared, &proof)?;
    // (for tests: the node this joins from goes on meanwhile)
    pause_for("proof");
    log::info!(target: "psinode",
        "Delta join: ATTESTED: the delta set at block {} is {}; block {} {} names it and is irreversible (proven at block {}, {} changes of the producers from the chain's first block {})",
        found.set.through,
        psio::hex::to_hex(&found.set.id).to_lowercase(),
        found.reveal,
        psio::hex::to_hex(&found.reveal_id).to_lowercase(),
        found.proven,
        found.changes,
        psio::hex::to_hex(genesis).to_lowercase());
    Ok(Found::Attested(found))
}

/// A database that holds a join from an attested set that did not
/// finish, and has a state: the join is continued to the block the set
/// was proven by. The proof is the one the store kept when the join
/// began ([`crate::delta_proof::keep`]); it is checked again from the
/// chain's first block as `--trusted-genesis` names it now, so that a
/// store whose join was of another chain is refused and nothing more is
/// applied to it. (The check needs a database with no state: an empty
/// one beside the mark, `join-unfinished.proof-check`, removed again.)
fn unfinished(
    settings: &Settings,
    shared: &psinode_native::db::SharedDatabase,
    genesis: &Checksum256,
) -> Result<Found, String> {
    use psinode_native::db::SharedDatabase;
    let Some(proof) =
        crate::delta_proof::kept(shared).map_err(|e| format!("{UNFINISHED_OTHER}: {e}"))?
    else {
        return Ok(Found::NoProofKept);
    };
    let scratch = settings.database.join("join-unfinished.proof-check");
    let _ = std::fs::remove_dir_all(&scratch);
    std::fs::create_dir_all(&scratch).map_err(|e| format!("{}: {e}", scratch.display()))?;
    let checked = (|| {
        let config = psinode_storage::DatabaseConfig::with_sizes(32 * 1024 * 1024);
        let empty = SharedDatabase::open(&scratch, &config, psinode_storage::OpenMode::Resize)
            .map_err(|e| e.to_string())?;
        let wasm_cache =
            psinode_native::vm_engine::WasmCache::new(16, None).map_err(|e| e.to_string())?;
        let system_context = std::rc::Rc::new(psinode_native::system_context::SystemContext::new(
            empty, wasm_cache,
        ));
        let chain =
            psinode_native::fork_db::ForkDb::new(system_context).map_err(|e| e.to_string())?;
        crate::delta_proof::verify(&chain, genesis, &proof)
    })();
    let _ = std::fs::remove_dir_all(&scratch);
    let found = checked.map_err(|e| format!("{UNFINISHED_OTHER}: {e}. Nothing was applied"))?;
    log::info!(target: "psinode",
        "Delta join: this database holds a join that did not finish: it is continued. ATTESTED: the delta set at block {} is {}; block {} {} names it (the proof the join began with, checked again from the chain's first block {})",
        found.set.through,
        psio::hex::to_hex(&found.set.id).to_lowercase(),
        found.reveal,
        psio::hex::to_hex(&found.reveal_id).to_lowercase(),
        psio::hex::to_hex(genesis).to_lowercase());
    Ok(Found::Attested(found))
}

/// What a database with an unfinished join of another chain is refused
/// with (before the reason).
pub const UNFINISHED_OTHER: &str =
    "this database holds a join by deltas that did not finish, and it is not of the chain the options name";

use crate::delta_sync::pause_for;

/// The host name of x-admin on the node at `address`.
pub fn admin_host(address: &str, given: Option<&str>) -> String {
    match given {
        Some(host) => host.to_string(),
        None if address.contains('/') => "x-admin.psibase.localhost".to_string(),
        None => format!("x-admin.{address}"),
    }
}

/// Joins by deltas if the options ask for it and the database is far
/// enough behind. Called before the node opens its database; the
/// database is closed again when this returns.
pub fn join(settings: &Settings, options: &DeltaSync) -> Result<Outcome, String> {
    let Some(address) = options.from.as_deref() else {
        if options.trusted_head.is_some() || options.trusted_genesis.is_some() {
            return Err("trusted-head or trusted-genesis is given without delta-sync-from: there is nothing to hold to it".to_string());
        }
        return Ok(Outcome::NotAsked);
    };
    let host = admin_host(address, options.host.as_deref());
    // A set whose checkpoint is within a change of consensus cannot be
    // joined from. The join falls back by itself to the newest set before
    // it (on the attested path: the newest before it the node can prove),
    // and fails only when there is none.
    let mut older_than: Option<u32> = None;
    let mut fallbacks = 0;
    while let Some(genesis) = options.trusted_genesis {
        match attested(settings, address, &host, &genesis.into(), older_than)? {
            // The revealing block is the trusted block: the set is the
            // one its header names, and the headers after the set must
            // lead to it.
            Found::Attested(found) => {
                match join_from(
                    settings,
                    address,
                    &host,
                    found.reveal_id,
                    options.threshold,
                    Some((found.set.through, found.set.id)),
                    None,
                )? {
                    Ok(outcome) => return Ok(outcome),
                    Err(WithinChange { checkpoint }) => {
                        log::warn!(target: "psinode",
                            "Delta join: the attested delta set at block {checkpoint} is within a change of the producers and cannot be joined from: nothing of it was applied. The newest attested set before it is asked for");
                        fall_back(address, &mut fallbacks, older_than, checkpoint)?;
                        older_than = Some(checkpoint);
                        continue;
                    }
                }
            }
            Found::Nothing if older_than.is_some() && options.trusted_head.is_none() => {
                return Err(format!(
                    "{address}: the attested delta set at block {} is within a change of the producers and cannot be joined from, and the node has no older attested set it can prove and give the blocks after. Nothing was applied. A set attested after the change will do; with --trusted-head the node's newest set that can be joined from is taken, unattested",
                    older_than.unwrap_or(0)
                ));
            }
            Found::HasState if options.trusted_head.is_none() => {
                log::info!(target: "psinode", "Delta join: the database has a state: an attested delta set is for an empty database. It catches up by running blocks");
                return Ok(Outcome::HasState);
            }
            Found::HasState => {}
            Found::NoProofKept if options.trusted_head.is_none() => {
                return Err("this database holds a join by deltas that did not finish, begun with --trusted-head and not from an attested set: give the --trusted-head again to continue it".to_string());
            }
            Found::NoProofKept => {}
            Found::Nothing if options.trusted_head.is_none() => {
                return Err(format!(
                    "{address}: the node has no attested delta set it can prove from the chain's first block (none is attested yet; or it joined by --trusted-head; or it joined by an attested set and no later set is proven yet). Nothing was applied. With --trusted-head the node's newest set before that block is taken, unattested"
                ));
            }
            Found::Nothing => {
                log::warn!(target: "psinode", "Delta join: {address} has no attested delta set it can prove: trusted-head is used");
            }
        }
        break;
    }
    let Some(trusted) = options.trusted_head else {
        return Err(
            "delta-sync-from needs trusted-genesis or trusted-head: the id of the chain's first block, or of a block of the chain that the operator vouches for. Without one the chain would be the word of the node the deltas come from"
                .to_string(),
        );
    };
    let mut set_before = None;
    loop {
        match join_from(
            settings,
            address,
            &host,
            trusted.into(),
            options.threshold,
            None,
            set_before,
        )? {
            Ok(outcome) => return Ok(outcome),
            Err(WithinChange { checkpoint }) => {
                log::warn!(target: "psinode",
                    "Delta join: the delta set at block {checkpoint} is within a change of the producers and cannot be joined from: nothing of it was applied. The newest set before it is asked for");
                fall_back(address, &mut fallbacks, set_before, checkpoint)?;
                set_before = Some(checkpoint);
            }
        }
    }
}

fn join_from(
    settings: &Settings,
    address: &str,
    host: &str,
    trusted: Checksum256,
    threshold: u32,
    attested: Option<(u32, Checksum256)>,
    set_before: Option<u32>,
) -> Result<Result<Outcome, WithinChange>, String> {
    let hex = |id: &Checksum256| psio::hex::to_hex(id);
    let number = psibase::get_block_num(&trusted);
    if number < 3 {
        return Err(format!(
            "trusted-head {} is block {number}: a block after the chain's first is needed",
            hex(&trusted)
        ));
    }
    let target = number - 1;
    let started = Instant::now();
    let mut batch = Batch::default();
    if let Some(deltas) = std::env::var("PSINODE_RS_TEST_DELTA_JOIN_BATCH")
        .ok()
        .and_then(|n| n.parse().ok())
        .filter(|n| *n > 0)
    {
        batch.deltas = deltas;
    }
    // (a node restarted right after its last process was killed can find
    // the store locked for an instant: `run::open_database`)
    let state = settings.database.join("state");
    if state.exists() {
        let _ = psinode_storage::wait_unlocked(&state, Duration::from_secs(2));
    }
    let mut join = Join::open(
        &settings.database,
        &settings.db,
        JoinOptions {
            from_set: true,
            trusted_head: Some(trusted),
            batch,
            attested,
            set_before,
        },
    )?;
    let from = join.head();
    let marked = join.is_marked();
    if let (true, Some((head, own))) = (marked, from) {
        // The state of an unfinished join is of the chain the options
        // name, as far as the node the deltas come from can say: its
        // block of the head's number is the head. (Past the trusted
        // block the database's own block is held to it below.)
        if head >= 3 && head < number {
            let theirs = http_get(
                address,
                host,
                &format!(
                    "{}{}/next-header",
                    crate::http::STATE_DELTA_TARGET,
                    head - 1
                ),
            )?
            .map(|bytes| {
                psibase::packed_header_block_id(&bytes)
                    .map_err(|e| format!("{address}: the header of block {head}: {e}"))
            })
            .transpose()?;
            if theirs != Some(own) {
                return Err(format!(
                    "{UNFINISHED_OTHER}: block {head} of it is {}, and {address} has {}. Nothing was applied",
                    hex(&own),
                    theirs.map_or_else(|| "no such block".to_string(), |id| hex(&id))
                ));
            }
        }
        log::info!(target: "psinode", "Delta join: this database holds a join that did not finish, at block {head}: it is continued");
    }
    if let Some((head, _)) = from {
        if head >= number {
            // The database is past the trusted block: it must have it.
            if let Some(own) = join.block_id_of(number)?.filter(|own| *own != trusted) {
                return Err(format!(
                    "block {number} of this database is {}, not the trusted block {}: this database is of another chain or another fork",
                    hex(&own),
                    hex(&trusted)
                ));
            }
        }
        if head >= target {
            log::info!(target: "psinode", "Delta join: the database is at block {head}, at or past the block before the trusted block {number}: nothing to take");
            if marked {
                // (a join that ended and was stopped before its mark went)
                join.unmark()?;
                log::info!(target: "psinode", "Delta join: the mark of a join that did not finish is removed: the database is at the block the join was for");
            }
            return Ok(Ok(Outcome::AtTrusted));
        }
        let behind = target - head;
        // (an unfinished join is continued by deltas however near it is:
        // what it applied is not yet tied to the trusted block)
        if behind <= threshold && !marked {
            log::info!(target: "psinode", "Delta join: the database is at block {head}, {behind} blocks before block {target}: within delta-sync-threshold ({threshold}), it catches up by blocks");
            return Ok(Ok(Outcome::Near { behind }));
        }
    }
    // The peer's block of the trusted block's number, before anything is
    // written here.
    let header = http_get(address, host, &format!("{}{target}/next-header", crate::http::STATE_DELTA_TARGET))?
        .ok_or_else(|| {
            format!(
                "{address}: the node does not have block {number}: its chain does not reach the trusted block {} (or it joined by deltas after that block). Nothing was applied",
                hex(&trusted)
            )
        })?;
    // P: the id of the bytes the peer gave
    let theirs = psibase::packed_header_block_id(&header)
        .map_err(|e| format!("{address}: the header of block {number}: {e}"))?;
    psibase::exact_pssz::<psibase::BlockHeader>(&header)
        .map_err(|e| format!("{address}: the header of block {number}: {e}"))?;
    if theirs != trusted {
        return Err(format!(
            "{address}: block {number} of the node's chain is {}, not the trusted block {}: the node is on another chain or another fork. Nothing was applied",
            hex(&theirs),
            hex(&trusted)
        ));
    }
    match from {
        Some((head, _)) => {
            log::info!(target: "psinode", "Delta join: from block {head} to block {target} by the block deltas of {address}")
        }
        None if attested.is_some() => {
            log::info!(target: "psinode", "Delta join: an empty database; to block {target} by the attested delta set and the block deltas after it, from {address}")
        }
        None => {
            log::info!(target: "psinode", "Delta join: an empty database; to block {target} by a delta set{} and block deltas of {address}. UNATTESTED: the set is that node's word",
            set_before.map(|before| format!(" from before block {before}")).unwrap_or_default())
        }
    }
    let mut last_logged = Instant::now();
    let mut progress = |event: Progress| match event {
        Progress::Set {
            checkpoint,
            id,
            deltas,
        } => {
            log::info!(target: "psinode", "Delta join: the delta set at block {checkpoint}, {} ({deltas} deltas)", psio::hex::to_hex(&id).to_lowercase());
        }
        Progress::Chunk { entry, of, bytes } => {
            if last_logged.elapsed() >= Duration::from_secs(10) {
                last_logged = Instant::now();
                log::info!(target: "psinode", "Delta join: delta {} of {of} of the set, {bytes} bytes so far", entry + 1);
            }
            pause_for(if entry == 0 { "base" } else { "merged" });
        }
        Progress::SetWhole { .. } => pause_for("set"),
        Progress::SetApplied { checkpoint } => {
            log::info!(target: "psinode", "Delta join: the delta set is applied: at block {checkpoint}");
            pause_for("applied");
        }
        Progress::Group { head, deltas } => {
            if last_logged.elapsed() >= Duration::from_secs(10) {
                last_logged = Instant::now();
                log::info!(target: "psinode", "Delta join: at block {head}, {deltas} block deltas applied");
            }
            pause_for("tail");
        }
    };
    if let Err(e) = run_stream(&mut join, address, host, Some(READ_TIMEOUT), &mut progress) {
        return match join.within_change {
            // Nothing of that set was applied: the caller takes an older one.
            Some(checkpoint) if join.head().is_none() => Ok(Err(WithinChange { checkpoint })),
            _ => Err(e),
        };
    }
    let mut notes = Vec::new();
    let synced = join
        .finish(&mut notes)
        .map_err(|e| format!("{address}: {e}"))?;
    let head = synced.head.map_or(0, |(head, _)| head);
    if head != target {
        return Err(format!(
            "{address}: the stream ended at block {head}, before block {target}, the block before the trusted block"
        ));
    }
    // The join is at the block it was for, and every header after what
    // it applied led to the trusted block: the state is one a node
    // starts on, and `finish` has removed the mark.
    log::info!(target: "psinode",
        "Delta join: at block {head} in {:.1} s{}; {} block deltas, {} bytes. The trusted block {} is run next, from a peer",
        started.elapsed().as_secs_f64(),
        synced.set.as_ref().map(|set| format!("; the delta set at block {} ({} deltas, {} bytes)", set.checkpoint, set.deltas, set.bytes)).unwrap_or_default(),
        synced.deltas,
        synced.delta_bytes,
        hex(&trusted));
    Ok(Ok(Outcome::Joined {
        head,
        from_set: synced.set.map(|set| set.checkpoint),
        deltas: synced.deltas,
    }))
}

/// How many sets in turn a join falls back from before it gives up.
/// (Each is at a lower checkpoint than the one before, so the turns end
/// by themselves; this holds whatever a node answers.)
const MAX_FALLBACKS: u32 = 16;

/// One more fallback to an older set, from the set at `checkpoint`: it
/// is below the one before, and there were not too many.
fn fall_back(
    address: &str,
    fallbacks: &mut u32,
    before: Option<u32>,
    checkpoint: u32,
) -> Result<(), String> {
    *fallbacks += 1;
    if before.is_some_and(|before| checkpoint >= before) {
        return Err(format!(
            "{address}: the delta set is at block {checkpoint}, which is not below block {}, where a set was asked for from before: nothing of it is applied",
            before.unwrap_or(0)
        ));
    }
    if *fallbacks > MAX_FALLBACKS {
        return Err(format!(
            "{address}: {MAX_FALLBACKS} delta sets in turn, down to the one at block {checkpoint}, are within a change of the producers and cannot be joined from: the join is given up. Nothing was applied"
        ));
    }
    Ok(())
}

/// The set a join was given has its checkpoint within a change of
/// consensus and cannot be joined from
/// (`state_deltas::SET_WITHIN_CHANGE`); nothing was applied.
struct WithinChange {
    checkpoint: u32,
}
