//! `headerValidation.hpp`: maintains the auth-service database, the small
//! database that holds only what verifies block signatures: the `CodeRow`s
//! (flag `isVerify` alone) and `CodeByHashRow`s of the verify services named
//! in the header chain, and the wasm configuration of proofs. It is advanced
//! only by `newConsensus` and `authCode` in headers, so a light client can
//! maintain it.
//!
//! (The plan puts this in `rust/psibase`. It is here because it is written
//! against the node's `Database`; the C++ template has one other user, the
//! light validator of the snapshot tools, which is not ported.)

use crate::db::Database;
use crate::error::{check, Error, Result};
use psibase as nt;
use psibase::{
    AccountNumber, BlockHeader, BlockHeaderAuthAccount, BlockHeaderCode, BlockHeaderWasmConfig,
    Checksum256, CodeByHashRow, CodeRow, Consensus, ConsensusData, Producer, WasmConfigRow,
};

/// A change of consensus that changes both sides (header-v2.md, L5): a
/// header's, and what a service's put of the status row is refused with
/// where it asks for a change of the producers in a block that announces
/// the verify services.
pub const CHANGES_BOTH: &str =
    "a change of consensus changes the producers or the verify services, not both";
/// A claim that names code the record's own list lacks (header-v2.md, L5,
/// read by hash: doc/consensus/claims-build.md, 5.2). The words are L5's
/// and say "verify service" of what is listed code.
pub const CLAIM_WITHOUT_SERVICE: &str =
    "a producer's claim names a verify service the chain does not have yet";
/// A header announces a change while one is pending (header-v2.md, L6).
pub const CHANGE_PENDING: &str = "a change of consensus is pending";
/// A service's put of the status row changes the consensus in office
/// (`consensus.current`), which only the node writes, in a chain's first
/// block as in every other (doc/consensus/claims-build.md, 4.3, "Where
/// limits are held").
pub const CURRENT_NOT_WRITTEN: &str =
    "a service does not write the consensus in office: it asks for a change of it";
/// A service's put of the status row asks for a change whose verify
/// services or whose limits for proofs are not those in office
/// (doc/consensus/claims-build.md, 4.3, "The status row is not a way
/// in"; header-v2.md, L5). In every block, a chain's first too: the
/// services side of a change is never a put's to write.
pub const SERVICES_NOT_WRITTEN: &str =
    "a service does not write the verify services of a change: the node announces them from the state";
/// A service removes the status row. The row is the node's: the node
/// writes it before any service of a block runs and where the block
/// ends, so its removal never has a meaning
/// (doc/consensus/claims-build.md, 4.3, "The status row is not a way
/// in").
pub const STATUS_ROW_NOT_REMOVED: &str = "a service does not remove the status row";
/// A service's write is one that is held to the status row (a put of the
/// row itself; the put or the removal of a code row or of a row of stored
/// code, of which it is asked whether the code under a producer's claim
/// stays), and the state has no status row. The node never makes such a
/// state, and nothing is passed on it.
pub const NO_STATUS_ROW: &str =
    "the state has no status row: the node writes one before any service runs";
/// A service's put of the status row differs from the row before it in a
/// member that is the node's. Of the row a service writes two things: the
/// change it asks for (`consensus.next`) and the root of events of the
/// header being built (`current.eventMerkleRoot`). Every other member is
/// the node's, which wrote it before any service of the block ran and
/// forms the block's own header from it where the block ends
/// (doc/consensus/claims-build.md, 4.3, "The status row is not a way
/// in").
pub const REST_NOT_WRITTEN: &str =
    "a service writes only the pending change and the root of events of the status row: the rest is the node's";
/// A service's put of the status row asks for a change whose number
/// (`consensus.next.blockNum`) is not that of the block the put is in.
/// The block's end announces a change that has the block's number, and a
/// block's start makes a change current by its number: one of another
/// number came into office with no header having announced it.
pub const CHANGE_OF_ANOTHER_BLOCK: &str =
    "a change of consensus is numbered for the block it is asked in";
/// A verify service that a claim names is taken away (header-v2.md, L5: what keeps a change of the services inside the rule).
pub const SERVICE_OF_A_CLAIM: &str = "a producer's claim names this verify service";

/// A header without the root of the deployment tree
/// (doc/consensus/deployment-directory.md).
pub const NO_DEPLOYMENT_ROOT: &str = "the header has no deploymentRoot";

/// THE ONE RULE OF THE MEMBER `deploymentRoot`: every header of every
/// chain has it, the first block's too. No chain is without the
/// deployment tree, and no setting of a node makes one. The root of the
/// header, or the refusal.
///
/// It is asked at every place a header is taken: where a block's header
/// is read, before the block has a state (`BlockHeaderState::next`), and
/// where the block is executed (`BlockContext::start_block`); where a light
/// record's header is read (`read_light_header`); where a header comes
/// before a snapshot (`ForkDb::push_light_header`) and from a snapshot's
/// file (psinode `load_snapshot.rs`); where a state is taken as the state
/// of its head (`check_deployment_head` for a snapshot, from a peer or
/// from a file; `check_own_deployment_head` for a store that is opened
/// and for a stored state that is signed, where a failure is this node's
/// own damage); and where a state delta or a set of them makes a head and
/// is named by the header of the block after (`state_deltas.rs`). What
/// the root must BE is another rule: the block that is executed has the
/// root its own end computes, and a state that is taken has the root row
/// its head names.
pub fn deployment_root(header: &BlockHeader) -> Result<Checksum256> {
    header
        .deploymentRoot
        .ok_or_else(|| Error::msg(NO_DEPLOYMENT_ROOT))
}

fn producers_of(data: &ConsensusData) -> &[Producer] {
    match data {
        ConsensusData::CftConsensus(c) => &c.producers,
        ConsensusData::BftConsensus(c) => &c.producers,
    }
}

/// THE CLAIMS RULE, WITH THE NODE'S WORDS FOR IT. The rule is the
/// library's and is here in no form (`Consensus::claims_are_listed`:
/// every claim of the record names code of the record's own list, or
/// none). Asked of a header's record as it arrives, of the record a block
/// announces at its end, and of the record a service writes.
pub fn check_claims_are_listed(consensus: &Consensus) -> Result<()> {
    check(consensus.claims_are_listed(), CLAIM_WITHOUT_SERVICE)
}

/// THE CODE UNDER A PRODUCER'S CLAIM IS HELD (claims-build.md, 5.2): every
/// hash that a claim of `consensus` names is held by an entry of that
/// record's own list. An entry holds a hash where it has that hash; the
/// code row of the entry's account, as `db` has it now, carries the flag
/// `isVerify`, that hash and `vmType` 0; and a row of stored code of that
/// hash is there (H.3). Which claims a record has is the library's to say
/// (`Consensus::claimed_code`).
///
/// The node asks it of each record of the status row after a write that
/// can make it false, and of the record a service writes
/// (`native_functions.rs`): a write that leaves it false is refused.
pub fn claims_are_held(db: &Database, consensus: &Consensus) -> Result<bool> {
    for hash in consensus.claimed_code() {
        let mut held = false;
        for entry in &consensus.services {
            if entry.vmType != 0 || entry.codeHash != hash {
                continue;
            }
            let row = db.kv_get::<CodeRow, _>(CodeRow::DB, &nt::code_key(entry.codeNum))?;
            if row.is_some_and(|row| {
                row.flags & CodeRow::IS_VERIFY != 0 && row.codeHash == hash && row.vmType == 0
            }) {
                held = true;
                break;
            }
        }
        if !held || crate::execution_context::code_of_hash(db, &hash)?.is_none() {
            return Ok(false);
        }
    }
    Ok(true)
}

/// Whether the two differ on the side of the producers: their names,
/// claims, order, the algorithm, how finality is proved.
pub fn producers_differ(a: &Consensus, b: &Consensus) -> bool {
    a.data != b.data || a.aggregateFinality != b.aggregateFinality
}

/// Whether the two differ on the side of the verify services: the
/// services, the wasm configuration their code runs under.
pub fn services_differ(a: &Consensus, b: &Consensus) -> bool {
    a.services != b.services || a.wasmConfig != b.wasmConfig
}

/// header-v2.md, L5: what a header's `newConsensus` may be, against
/// the consensus `current` it changes from. It changes the producers or
/// the verify services, not both, and every claim names code it lists
/// (the claims rule, which is the library's). The first change of a chain, from the consensus
/// with no producers that a chain starts with, is not held to it.
pub fn check_consensus_change(current: &Consensus, announced: &Consensus) -> Result<()> {
    if producers_of(&current.data).is_empty() {
        return Ok(());
    }
    check(
        !(producers_differ(current, announced) && services_differ(current, announced)),
        CHANGES_BOTH,
    )?;
    check_claims_are_listed(announced)
}

type CodeKey = (
    nt::NativeTable,
    nt::NativeIndex,
    psibase::Checksum256,
    u8,
    u8,
);

/// `std::ranges::set_difference` over sorted ranges, as the algorithm is
/// written (the inputs are sorted by construction; if one were not, this
/// gives what the C++ gives).
fn set_difference<T: Ord + Clone>(a: &[T], b: &[T]) -> Vec<T> {
    let mut result = Vec::new();
    let (mut i, mut j) = (0, 0);
    while i < a.len() {
        if j == b.len() {
            result.extend_from_slice(&a[i..]);
            break;
        }
        if a[i] < b[j] {
            result.push(a[i].clone());
            i += 1;
        } else {
            if !(b[j] < a[i]) {
                i += 1;
            }
            j += 1;
        }
    }
    result
}

/// `std::ranges::includes` over sorted ranges.
fn includes<T: Ord>(a: &[T], b: &[T]) -> bool {
    let (mut i, mut j) = (0, 0);
    while j < b.len() {
        if i == a.len() || b[j] < a[i] {
            return false;
        }
        if !(a[i] < b[j]) {
            j += 1;
        }
        i += 1;
    }
    true
}

/// The verify services a header (or a state's consensus) names, as code
/// rows flagged for verify mode. These rows are held to the rule of every
/// such row: verify code is stored without tail calls
/// (doc/consensus/tail-calls.md, section 1).
pub fn write_code(db: &Database, accounts: &[BlockHeaderAuthAccount]) -> Result<()> {
    for account in accounts {
        crate::native_functions::check_verify_code_version(CodeRow::IS_VERIFY, account.vmVersion)?;
        let row = CodeRow {
            codeNum: account.codeNum,
            flags: CodeRow::IS_VERIFY,
            codeHash: account.codeHash,
            vmType: account.vmType,
            vmVersion: account.vmVersion,
        };
        db.kv_put(CodeRow::DB, &row.key(), &row)?;
    }
    Ok(())
}

pub fn update_code(
    db: &Database,
    old_services: &[BlockHeaderAuthAccount],
    services: &[BlockHeaderAuthAccount],
) -> Result<()> {
    let old: Vec<AccountNumber> = old_services.iter().map(|s| s.codeNum).collect();
    let new: Vec<AccountNumber> = services.iter().map(|s| s.codeNum).collect();
    for account in set_difference(&old, &new) {
        db.kv_remove(CodeRow::DB, &nt::code_key(account))?;
    }
    write_code(db, services)
}

/// C++ `makeCodeIndex`: the code of a header by the key of its row, sorted,
/// the first of equal keys kept.
fn make_code_index(auth_code: &[BlockHeaderCode]) -> Vec<(CodeKey, &BlockHeaderCode)> {
    let mut seq: Vec<(CodeKey, &BlockHeaderCode)> = auth_code
        .iter()
        .map(|code| {
            let code_hash = psibase::sha256(&code.code);
            (
                nt::code_by_hash_key(&code_hash, code.vmType, code.vmVersion),
                code,
            )
        })
        .collect();
    seq.sort_by_key(|entry| entry.0);
    seq.dedup_by(|later, first| later.0 == first.0);
    seq
}

pub fn copy_code_by_hash(
    dest: &Database,
    src: &Database,
    services: &[BlockHeaderAuthAccount],
) -> Result<()> {
    for key in nt::get_code_keys(services) {
        match src.kv_get::<CodeByHashRow, _>(CodeByHashRow::DB, &key)? {
            Some(row) => dest.kv_put(CodeByHashRow::DB, &key, &row)?,
            None => return Err(Error::msg("Missing code for auth service")),
        }
    }
    Ok(())
}

pub fn update_code_by_hash(
    db: &Database,
    old_services: &[BlockHeaderAuthAccount],
    new_services: &[BlockHeaderAuthAccount],
    auth_code: &[BlockHeaderCode],
) -> Result<()> {
    let prev_keys = nt::get_code_keys(old_services);
    let next_keys = nt::get_code_keys(new_services);
    let removed = set_difference(&prev_keys, &next_keys);
    let added = set_difference(&next_keys, &prev_keys);
    let code = make_code_index(auth_code);
    let code_keys: Vec<CodeKey> = code.iter().map(|(key, _)| *key).collect();
    check(includes(&next_keys, &code_keys), "Wrong code")?;
    for r in &removed {
        db.kv_remove(CodeByHashRow::DB, r)?;
    }
    for a in &added {
        let Ok(at) = code.binary_search_by(|(key, _)| key.cmp(a)) else {
            return Err(Error::msg("Missing required code"));
        };
        // A header carries the code as it is stored, compressed, and not
        // the size it inflates to: that is read from the stream here, so
        // the row is the one the chain's own state holds (which was held
        // to its stated size when it was written). No header byte states
        // a size that could be wrong.
        let stream = &code[at].1.code;
        let inflated = psibase::inflated_size(stream, u64::from(psibase::MAX_INFLATED_CODE))
            .map_err(|why| Error::msg(format!("Wrong code: {why}")))?;
        let row = CodeByHashRow {
            codeHash: a.2,
            vmType: a.3,
            vmVersion: a.4,
            inflatedSize: inflated as u32,
            code: stream.clone(),
        };
        db.kv_put(CodeByHashRow::DB, a, &row)?;
    }
    Ok(())
}

/// The limits for proofs of a consensus, as the row that verify code
/// runs under.
fn limits_row(wasm_config: &BlockHeaderWasmConfig) -> WasmConfigRow {
    WasmConfigRow {
        numExecutionMemories: wasm_config.numExecutionMemories,
        vmOptions: wasm_config.vmOptions.clone(),
    }
}

/// What a node fails with whose own state holds limits for proofs that no
/// block could have written ([`copy_services`]); the words of the check
/// follow.
pub const STATE_LIMITS_NO_BLOCK_WROTE: &str =
    "the state holds limits for proofs that no block could have written: ";

/// LIMITS FOR PROOFS THAT A CONSENSUS ANNOUNCES ARE HELD TO WHAT A BLOCK
/// COULD HAVE WRITTEN, WHERE THEY CHANGE (doc/consensus/claims-build.md,
/// 4.3). The rule, which is the same for every node:
///
/// - limits other than those in force (`held`) must pass the check of a
///   service's write of the row of limits for proofs
///   (`native_functions::check_limits`), and are refused in its words;
/// - limits equal to those in force are not checked again;
/// - a chain starts with a consensus that announces none (every member
///   zero), under which no code runs: the first call of a run is over
///   their count of services. A consensus that still has those has
///   changed nothing; one that goes back to them is a change, and
///   refused.
///
/// The answer is the words; each of the two writers below asks this
/// first and gives them the kind of its own failure. The write itself
/// ([`write_wasm_config`]) is private to them.
pub fn check_announced_limits(
    held: &BlockHeaderWasmConfig,
    announced: &BlockHeaderWasmConfig,
) -> std::result::Result<(), String> {
    if held == announced {
        return Ok(());
    }
    crate::native_functions::check_limits(nt::PROOF_WASM_CONFIG_TABLE, &limits_row(announced))
}

fn write_wasm_config(dest: &Database, wasm_config: &BlockHeaderWasmConfig) -> Result<()> {
    dest.kv_put(
        WasmConfigRow::DB,
        &WasmConfigRow::key(nt::PROOF_WASM_CONFIG_TABLE),
        &limits_row(wasm_config),
    )?;
    Ok(())
}

/// Makes the database that block signatures are checked with from a
/// state: the verify services and the limits for proofs of the state's
/// consensus.
///
/// WHAT THIS COPIES IS THIS NODE'S OWN. Every caller gives it the
/// consensus of a status row of this node's database: a state the node is
/// loading (`BlockAuthState::read`); a state the node is making final
/// (the database, which writes these rows as it finishes a revision);
/// and, in the loader of a snapshot file, the database being loaded
/// into, before it is cleared (not the file's). The limits are held all
/// the same ([`check_announced_limits`], as a change from the consensus
/// a chain starts with), which covers the node reading its own state.
///
/// The rows of a state that blocks made were each held where a service
/// put them, so what this guards is a state with rows that came in by a
/// put of the node's own hand: a snapshot's, a test's. Such a state
/// gives no such database, and the failure is THE NODE'S OWN
/// ([`Error::Storage`], with [`STATE_LIMITS_NO_BLOCK_WROTE`] and the
/// words of the check): it says nothing of any block, and where a block
/// was being executed the block is not called invalid for it.
pub fn copy_services(
    dest: &Database,
    src: &Database,
    services: &[BlockHeaderAuthAccount],
    wasm_config: &BlockHeaderWasmConfig,
) -> Result<()> {
    check_announced_limits(&BlockHeaderWasmConfig::default(), wasm_config)
        .map_err(|words| Error::Storage(format!("{STATE_LIMITS_NO_BLOCK_WROTE}{words}")))?;
    copy_code_by_hash(dest, src, services)?;
    write_code(dest, services)?;
    write_wasm_config(dest, wasm_config)
}

/// Advances that database by a header's change of the verify services
/// side: the code the header carries, and the limits it announces.
///
/// The limits are asked first ([`check_announced_limits`]), before any
/// code of the header is read: of a header with limits no block could
/// have written nothing is written, and where a header fails on both, the
/// words are those of its limits. The failure is the header's own (a
/// block with such a header is refused as it arrives).
pub fn update_services(
    db: &Database,
    old_services: &[BlockHeaderAuthAccount],
    old_wasm_config: &BlockHeaderWasmConfig,
    new_services: &[BlockHeaderAuthAccount],
    new_wasm_config: &BlockHeaderWasmConfig,
    auth_code: &[BlockHeaderCode],
) -> Result<()> {
    check_announced_limits(old_wasm_config, new_wasm_config).map_err(Error::msg)?;
    update_code_by_hash(db, old_services, new_services, auth_code)?;
    update_code(db, old_services, new_services)?;
    if old_wasm_config != new_wasm_config {
        write_wasm_config(db, new_wasm_config)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sorted_range_algorithms() {
        assert_eq!(set_difference(&[1, 2, 3, 5], &[2, 4, 5]), vec![1, 3]);
        assert_eq!(set_difference::<u8>(&[], &[1]), Vec::<u8>::new());
        assert_eq!(set_difference(&[1, 2], &[]), vec![1, 2]);
        assert!(includes(&[1, 2, 3], &[1, 3]));
        assert!(includes::<u8>(&[1], &[]));
        assert!(!includes(&[1, 3], &[2]));
        assert!(!includes(&[1], &[1, 2]));
    }

    /// THE DEFAULT PASSES ITS OWN CHECK. A table with no row of limits
    /// has the default of that table (`WasmConfigRow::default_for`), and
    /// a chain whose state has no row for proofs announces the proofs'
    /// default in its headers. So what no row means must itself be limits
    /// a block could have written, in both tables: else a chain that
    /// never wrote limits would be one whose headers no node takes. This
    /// holds a later change of a default, of a ceiling or of a floor to
    /// each other.
    #[test]
    fn the_default_limits_pass_their_own_check() {
        for table in [
            nt::TRANSACTION_WASM_CONFIG_TABLE,
            nt::PROOF_WASM_CONFIG_TABLE,
        ] {
            let default = WasmConfigRow::default_for(table);
            assert_eq!(
                crate::native_functions::check_limits(table, &default),
                Ok(()),
                "table {table}"
            );
            // (and as the bytes of a row, where a service writes it and
            // where a snapshot file gives it)
            let key = psio::to_key(&WasmConfigRow::key(table));
            let written = crate::native_functions::verify_wasm_config_row(
                table,
                &key,
                &psio::to_pssz(&default),
            );
            assert_eq!(written.err().map(|e| e.to_string()), None, "table {table}");
        }
        // As a header announces it, a change from the consensus a chain
        // starts with (which is not the default: every member is zero).
        let default = WasmConfigRow::default_for(nt::PROOF_WASM_CONFIG_TABLE);
        let announced = BlockHeaderWasmConfig {
            numExecutionMemories: default.numExecutionMemories,
            vmOptions: default.vmOptions.clone(),
        };
        assert_ne!(announced, BlockHeaderWasmConfig::default());
        assert_eq!(
            check_announced_limits(&BlockHeaderWasmConfig::default(), &announced),
            Ok(())
        );
        // (the rule's other two sentences: the limits in force are not
        // asked again, whatever they are; and no chain goes back to none)
        assert_eq!(
            check_announced_limits(
                &BlockHeaderWasmConfig::default(),
                &BlockHeaderWasmConfig::default()
            ),
            Ok(())
        );
        assert_eq!(
            check_announced_limits(&announced, &BlockHeaderWasmConfig::default()),
            Err("numExecutionMemories too small for a service to run".to_string())
        );
    }
}

#[cfg(test)]
mod consensus_change_tests {
    use super::*;
    use psibase::{CftConsensus, Claim};

    fn service(name: &str, code: u8) -> BlockHeaderAuthAccount {
        BlockHeaderAuthAccount {
            codeNum: name.parse().unwrap(),
            codeHash: psibase::sha256(&[code]),
            vmType: 0,
            vmVersion: 0,
        }
    }
    /// The hash of the code the cases list under a verify service's
    /// name: `verify-x` holds the code `service(.., 1)` has, `verify-y`
    /// that of `service(.., 2)`.
    fn code_under(name: &str) -> Checksum256 {
        match name {
            "verify-x" => psibase::sha256(&[1]),
            "verify-y" => psibase::sha256(&[2]),
            other => panic!("the cases list no code under {other}"),
        }
    }
    fn producer(name: &str, under: Option<&str>) -> Producer {
        Producer {
            name: name.parse().unwrap(),
            auth: match under {
                Some(service) => Claim {
                    verifier: code_under(service),
                    rawData: name.as_bytes().to_vec().into(),
                },
                None => Claim::default(),
            },
            finality: None,
        }
    }
    fn consensus(producers: Vec<Producer>, services: Vec<BlockHeaderAuthAccount>) -> Consensus {
        Consensus {
            data: ConsensusData::CftConsensus(CftConsensus { producers }),
            services,
            ..Consensus::default()
        }
    }
    fn text(result: Result<()>) -> String {
        result.err().map(|e| e.to_string()).unwrap_or_default()
    }

    const VECTORS: &str = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../doc/consensus/vectors/consensus-change.json"
    );

    /// The cases of doc/consensus/vectors/consensus-change.json: the
    /// consensus a header changes from, the one it announces, and the
    /// text it is refused with ("": taken).
    fn cases() -> Vec<(&'static str, Consensus, Consensus, &'static str)> {
        let plain = || vec![producer("a", None), producer("b", None)];
        let x = || vec![service("verify-x", 1)];
        let current = consensus(plain(), x());
        let keyed = consensus(
            vec![
                producer("a", Some("verify-x")),
                producer("b", Some("verify-x")),
            ],
            x(),
        );
        let with = |change: &dyn Fn(&mut Consensus), from: &Consensus| {
            let mut consensus = from.clone();
            change(&mut consensus);
            consensus
        };
        let y = code_under("verify-y");
        let finality_under_y = |c: &mut Consensus| {
            if let ConsensusData::CftConsensus(cft) = &mut c.data {
                cft.producers[1].finality = Some(Claim {
                    verifier: y,
                    rawData: Vec::new().into(),
                });
            }
        };
        vec![
            (
                "the verify services alone: one more",
                current.clone(),
                consensus(
                    plain(),
                    vec![service("verify-x", 1), service("verify-y", 2)],
                ),
                "",
            ),
            (
                "the verify services alone: the code of one",
                current.clone(),
                consensus(plain(), vec![service("verify-x", 3)]),
                "",
            ),
            (
                "the verify services alone: the wasm configuration",
                current.clone(),
                with(&|c| c.wasmConfig.numExecutionMemories = 7, &current),
                "",
            ),
            (
                "the producers alone: claims under a verify service that is there",
                current.clone(),
                keyed.clone(),
                "",
            ),
            (
                "the producers alone: their order",
                current.clone(),
                consensus(vec![producer("b", None), producer("a", None)], x()),
                "",
            ),
            (
                "the producers alone: the algorithm",
                current.clone(),
                with(
                    &|c| {
                        c.data = ConsensusData::BftConsensus(psibase::BftConsensus {
                            producers: plain(),
                        })
                    },
                    &current,
                ),
                "",
            ),
            (
                "the producers alone: aggregate finality under a verify service that is there",
                current.clone(),
                with(
                    &|c| c.aggregateFinality = Some(code_under("verify-x")),
                    &current,
                ),
                "",
            ),
            ("nothing", current.clone(), current.clone(), ""),
            (
                "both: a producer less and a verify service more",
                current.clone(),
                consensus(
                    vec![producer("a", None)],
                    vec![service("verify-x", 1), service("verify-y", 2)],
                ),
                CHANGES_BOTH,
            ),
            (
                "both: claims and the wasm configuration",
                current.clone(),
                with(&|c| c.wasmConfig.numExecutionMemories = 7, &keyed),
                CHANGES_BOTH,
            ),
            (
                "both: a verify service more and aggregate finality under it",
                current.clone(),
                with(
                    &|c| c.aggregateFinality = Some(y),
                    &consensus(
                        plain(),
                        vec![service("verify-x", 1), service("verify-y", 2)],
                    ),
                ),
                CHANGES_BOTH,
            ),
            (
                "the producers: a claim under a service that is not there",
                current.clone(),
                consensus(
                    vec![producer("a", Some("verify-y")), producer("b", None)],
                    x(),
                ),
                CLAIM_WITHOUT_SERVICE,
            ),
            (
                "the producers: a claim for finality under a service that is not there",
                current.clone(),
                with(&finality_under_y, &current),
                CLAIM_WITHOUT_SERVICE,
            ),
            (
                "the producers: aggregate finality under a service that is not there",
                current.clone(),
                with(&|c| c.aggregateFinality = Some(y), &current),
                CLAIM_WITHOUT_SERVICE,
            ),
            (
                "the verify services: less one that a claim names",
                keyed.clone(),
                with(&|c| c.services.clear(), &keyed),
                CLAIM_WITHOUT_SERVICE,
            ),
            (
                "the verify services: other code under the account that held a claim's",
                keyed.clone(),
                with(&|c| c.services = vec![service("verify-x", 3)], &keyed),
                CLAIM_WITHOUT_SERVICE,
            ),
            (
                "the first change of a chain sets both",
                Consensus::default(),
                keyed.clone(),
                "",
            ),
            (
                "the first change of a chain is not held to the claims",
                Consensus::default(),
                consensus(vec![producer("a", Some("verify-y"))], x()),
                "",
            ),
        ]
    }

    fn hex(bytes: &[u8]) -> String {
        bytes.iter().map(|b| format!("{b:02x}")).collect()
    }

    /// The cases end as the rule says, and the file has them: the two
    /// consensuses packed, the outcome, the text. (Run with
    /// `PSIBASE_WRITE_VECTORS` set to write the file from the cases.)
    #[test]
    fn a_change_of_consensus_changes_one_thing() {
        let mut rows = Vec::new();
        for (name, current, announced, expected) in cases() {
            assert_eq!(
                text(check_consensus_change(&current, &announced)),
                expected,
                "{name}"
            );
            rows.push(serde_json::json!({
                "name": name,
                "current": hex(&psio::to_pssz(&current)),
                "announced": hex(&psio::to_pssz(&announced)),
                "outcome": if expected.is_empty() { "taken" } else { "refused" },
                "why": if expected.is_empty() { serde_json::Value::Null } else { expected.into() },
            }));
        }
        let file = serde_json::json!({
            "definition": "doc/consensus/header-v2.md, section 4, L5: a header's newConsensus against the consensus it changes from.",
            "note": [
                "`current` and `announced` are the PSSZ of a Consensus, hex. `current` is the consensus in force for the block (not a pending one); `announced` is the header's newConsensus.",
                "`outcome`: whether a header that announces it is taken or refused. `why` is the text it is refused with; the text is not consensus.",
                "The producers side is `data` and `aggregateFinality`; the verify services side is `services` and `wasmConfig`.",
            ],
            "cases": rows,
        });
        if std::env::var_os("PSIBASE_WRITE_VECTORS").is_some() {
            std::fs::write(VECTORS, serde_json::to_string_pretty(&file).unwrap() + "\n").unwrap();
        }
        let stored: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(VECTORS).expect("the vectors")).unwrap();
        assert_eq!(stored, file);
        // and read back from the file, each ends as the file says
        for case in stored["cases"].as_array().unwrap() {
            let unhex = |text: &str| {
                (0..text.len() / 2)
                    .map(|i| u8::from_str_radix(&text[2 * i..2 * i + 2], 16).unwrap())
                    .collect::<Vec<u8>>()
            };
            let current: Consensus =
                psio::from_pssz(&unhex(case["current"].as_str().unwrap())).unwrap();
            let announced: Consensus =
                psio::from_pssz(&unhex(case["announced"].as_str().unwrap())).unwrap();
            let why = text(check_consensus_change(&current, &announced));
            assert_eq!(why, case["why"].as_str().unwrap_or(""), "{}", case["name"]);
        }
    }
}
