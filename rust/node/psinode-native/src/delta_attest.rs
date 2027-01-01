//! Attesting a delta set: the rules every node holds a block to
//! (doc/consensus/delta-set-attestation.md, section 3: C2, C3, C5, C9),
//! over the rows of `native` they read and write. Nothing here knows of
//! the merge schedule: its parameters are not chain state, so no rule
//! asks whether a block is a checkpoint. A commit for a block that is
//! not one is a row that no honest producer matches.
//!
//! A block is applied in this order, before its first transaction:
//!
//! 1. [`note_block`]: C9's record of the blocks that are within a change
//!    of the producers, and C8: a set whose revealing block this block
//!    says is irreversible is the attested one;
//! 2. [`apply_commit`] for each of `Block::deltaCommits`, in order;
//! 3. [`apply_reveal`] for the header's `deltaSet`.
//!
//! So a commit and the reveal it completes may be in one block: with one
//! producer they are.
//!
//! The signature of a commit (C1) is not checked here: `fork_db` checks
//! it, with the producer's key as the state before the block has it.

use crate::error::{Error, Result};
use psibase as nt;
use psibase::{
    AccountNumber, BlockNum, Checksum256, DeltaAttestRow, DeltaCommit, DeltaCommitRow, DeltaSetRef,
    ProducerChangeBlocks,
};

/// The rows of `native`, by their key bytes.
pub trait Rows {
    fn get(&self, key: &[u8]) -> Result<Option<Vec<u8>>>;
    fn put(&self, key: &[u8], value: &[u8]) -> Result<()>;
    fn remove(&self, key: &[u8]) -> Result<()>;
    /// The first row whose key is at least `key` and begins with the
    /// first `prefix` bytes of it.
    fn at_or_after(&self, key: &[u8], prefix: usize) -> Result<Option<(Vec<u8>, Vec<u8>)>>;
}

impl Rows for crate::db::Database {
    fn get(&self, key: &[u8]) -> Result<Option<Vec<u8>>> {
        Ok(self.kv_get_raw(psibase::DbId::Native, key)?)
    }
    fn put(&self, key: &[u8], value: &[u8]) -> Result<()> {
        Ok(self.kv_put_raw(psibase::DbId::Native, key, value)?)
    }
    fn remove(&self, key: &[u8]) -> Result<()> {
        Ok(self.kv_remove_raw(psibase::DbId::Native, key)?)
    }
    fn at_or_after(&self, key: &[u8], prefix: usize) -> Result<Option<(Vec<u8>, Vec<u8>)>> {
        Ok(self
            .kv_greater_equal_raw(psibase::DbId::Native, key, prefix)?
            .map(|r| (r.key, r.value)))
    }
}

/// How many commits of one producer the state holds. A producer that
/// makes one more loses its commit to the lowest checkpoint. Reveals
/// remove commits; this bounds the rows when nothing is revealed (and
/// what a producer that commits to blocks that are not checkpoints can
/// add).
/// For tests: how this node is to misbehave when it attests
/// (`PSINODE_RS_TEST_DELTA_COMMIT`; empty: it does not). `file:PATH`: the
/// word is read from that file each time, so a test can change it while
/// the node runs. The words: `psinode::delta_attest`.
pub fn test_misbehaviour() -> String {
    match std::env::var("PSINODE_RS_TEST_DELTA_COMMIT") {
        Ok(word) => match word.strip_prefix("file:") {
            Some(path) => std::fs::read_to_string(path)
                .map(|text| text.trim().to_string())
                .unwrap_or_default(),
            None => word,
        },
        Err(_) => String::new(),
    }
}

pub const MAX_OPEN_COMMITS: usize = 16;

/// The checkpoints a node knows set ids of: the newest this many above
/// the revealed one (as the rows are bounded).
pub const MAX_KNOWN_CHECKPOINTS: usize = 16;

/// Commits in one producer's name that did not verify, between two
/// blocks, after which no more in that name are verified until the next
/// block (a verification runs the producer's verify service: a peer must
/// not be able to buy any number of them with unsigned messages).
pub const MAX_UNVERIFIED_A_BLOCK: u32 = 8;

/// What this process's node holds for the blocks it makes: the commits
/// and the set ids (`ForkDb::delta_commits_held`, `delta_sets_known`).
/// Written by the node's thread after each block; read by the admin
/// read of the attested set. (One node a process.)
pub static HELD_COMMITS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
pub static KNOWN_SETS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// The producers a block is made under: the current set, and the next
/// one while a change is pending.
pub struct Producers<'a> {
    pub current: &'a [AccountNumber],
    pub next: Option<&'a [AccountNumber]>,
}

impl Producers<'_> {
    fn has(&self, producer: AccountNumber) -> bool {
        self.current.contains(&producer) || self.next.is_some_and(|next| next.contains(&producer))
    }
}

/// At least two thirds of `n`, as the consensus counts it: more than two
/// thirds (5 of 7, 3 of 4, 3 of 3, 2 of 2, 1 of 1).
pub fn two_thirds(n: usize) -> usize {
    n * 2 / 3 + 1
}

fn attest_row(rows: &dyn Rows) -> Result<DeltaAttestRow> {
    match rows.get(&psio::to_key(&nt::delta_attest_key()))? {
        Some(bytes) => psio::from_pssz(&bytes)
            .map_err(|_| Error::msg("the row of attested delta sets is not one")),
        None => Ok(DeltaAttestRow::default()),
    }
}

fn put_attest_row(rows: &dyn Rows, row: &DeltaAttestRow) -> Result<()> {
    rows.put(&psio::to_key(&nt::delta_attest_key()), &psio::to_pssz(row))
}

/// The set the chain revealed last.
/// The change of the producers that block `through` is within (C9: the
/// state after the block had a change pending), if it is within one.
pub fn change_around(rows: &dyn Rows, through: BlockNum) -> Result<Option<ProducerChangeBlocks>> {
    Ok(attest_row(rows)?
        .changes
        .into_iter()
        .find(|c| c.first <= through && through <= c.last))
}

pub fn revealed(rows: &dyn Rows) -> Result<Option<DeltaSetRef>> {
    Ok(attest_row(rows)?.revealed)
}

/// The row: the set revealed last, the set attested last, and the blocks
/// that revealed them.
pub fn state(rows: &dyn Rows) -> Result<DeltaAttestRow> {
    attest_row(rows)
}

/// Every commit the state holds, in key order (by checkpoint, then by
/// producer).
pub fn commits(rows: &dyn Rows) -> Result<Vec<DeltaCommitRow>> {
    let prefix = psio::to_key(&nt::delta_commit_prefix());
    let mut out = Vec::new();
    let mut from = prefix.clone();
    while let Some((key, value)) = rows.at_or_after(&from, prefix.len())? {
        out.push(
            psio::from_pssz::<DeltaCommitRow>(&value)
                .map_err(|_| Error::msg("a row of a commit to a delta set is not one"))?,
        );
        from = key;
        from.push(0);
    }
    Ok(out)
}

/// C9's record and C8. `before_is_within_a_change`: the state after
/// block `num - 1` has a change of the producers pending
/// (`consensus.next`, read before this block promotes it).
/// `irreversible`: the block's `commitNum` as the node sets it when it
/// starts the block.
pub fn note_block(
    rows: &dyn Rows,
    num: BlockNum,
    irreversible: BlockNum,
    before_is_within_a_change: bool,
) -> Result<()> {
    let mut row = attest_row(rows)?;
    let mut changed = false;
    if row.revealed.is_some() && row.attested != row.revealed && row.revealedAt <= irreversible {
        row.attested = row.revealed;
        row.attestedAt = row.revealedAt;
        changed = true;
    }
    if before_is_within_a_change && num > 0 {
        let within = num - 1;
        match row.changes.last_mut() {
            Some(last) if last.last + 1 == within => {
                last.last = within;
                changed = true;
            }
            Some(last) if last.last >= within => {}
            _ => {
                row.changes.push(ProducerChangeBlocks {
                    first: within,
                    last: within,
                });
                changed = true;
            }
        }
    }
    if changed {
        put_attest_row(rows, &row)?;
    }
    Ok(())
}

/// C2 without the signature. `irreversible`: the block's `commitNum` as
/// the node sets it when it starts the block.
pub fn check_commit(
    rows: &dyn Rows,
    irreversible: BlockNum,
    producers: &Producers,
    commit: &DeltaCommit,
) -> Result<()> {
    let row = attest_row(rows)?;
    if commit.through > irreversible {
        return Err(Error::msg(format!(
            "delta commit of {}: block {} is not irreversible in this block's chain (block {irreversible} is)",
            commit.producer, commit.through
        )));
    }
    if row
        .revealed
        .is_some_and(|set| set.through >= commit.through)
    {
        return Err(Error::msg(format!(
            "delta commit of {} for block {}: the set at block {} has been revealed",
            commit.producer,
            commit.through,
            row.revealed.expect("checked").through
        )));
    }
    if row
        .changes
        .iter()
        .any(|c| c.first <= commit.through && commit.through <= c.last)
    {
        return Err(Error::msg(format!(
            "delta commit of {} for block {}: the block is within a change of the producers",
            commit.producer, commit.through
        )));
    }
    if !producers.has(commit.producer) {
        return Err(Error::msg(format!(
            "delta commit of {}: not a producer of this block",
            commit.producer
        )));
    }
    if rows
        .get(&psio::to_key(&nt::delta_commit_key(
            commit.through,
            commit.producer,
        )))?
        .is_some()
    {
        return Err(Error::msg(format!(
            "delta commit of {} for block {}: the chain has one already",
            commit.producer, commit.through
        )));
    }
    Ok(())
}

/// [`check_commit`], then the row (C3).
pub fn apply_commit(
    rows: &dyn Rows,
    irreversible: BlockNum,
    producers: &Producers,
    commit: &DeltaCommit,
) -> Result<()> {
    check_commit(rows, irreversible, producers, commit)?;
    let own: Vec<DeltaCommitRow> = commits(rows)?
        .into_iter()
        .filter(|c| c.producer == commit.producer)
        .collect();
    if own.len() >= MAX_OPEN_COMMITS {
        // (in key order: the lowest checkpoint first)
        for old in &own[..own.len() + 1 - MAX_OPEN_COMMITS] {
            rows.remove(&psio::to_key(&nt::delta_commit_key(
                old.through,
                old.producer,
            )))?;
        }
    }
    rows.put(
        &psio::to_key(&nt::delta_commit_key(commit.through, commit.producer)),
        &psio::to_pssz(&DeltaCommitRow {
            producer: commit.producer,
            through: commit.through,
            commit: commit.commit,
        }),
    )
}

fn matching(rows: &dyn Rows, set: &DeltaSetRef, producers: &[AccountNumber]) -> Result<usize> {
    let mut n = 0;
    let mut seen: Vec<AccountNumber> = Vec::new();
    for producer in producers {
        // (a set that lists a producer twice counts it once)
        if seen.contains(producer) {
            continue;
        }
        seen.push(*producer);
        if let Some(bytes) =
            rows.get(&psio::to_key(&nt::delta_commit_key(set.through, *producer)))?
        {
            let row: DeltaCommitRow = psio::from_pssz(&bytes)
                .map_err(|_| Error::msg("a row of a commit to a delta set is not one"))?;
            if row.commit == psibase::delta_commit_hash(&set.id, *producer, set.through) {
                n += 1;
            }
        }
    }
    Ok(n)
}

/// C5.
pub fn check_reveal(rows: &dyn Rows, producers: &Producers, set: &DeltaSetRef) -> Result<()> {
    let row = attest_row(rows)?;
    if row.revealed.is_some_and(|last| last.through >= set.through) {
        return Err(Error::msg(format!(
            "deltaSet at block {}: not after the set revealed last, at block {}",
            set.through,
            row.revealed.expect("checked").through
        )));
    }
    for (what, list) in [
        ("the", Some(producers.current)),
        ("the next", producers.next),
    ] {
        let Some(list) = list else { continue };
        let need = two_thirds(list.len());
        let have = if list.is_empty() {
            0
        } else {
            matching(rows, set, list)?
        };
        if list.is_empty() || have < need {
            return Err(Error::msg(format!(
                "deltaSet at block {}: the commits of {have} of {what} {} producers match it; {need} are needed",
                set.through,
                list.len()
            )));
        }
    }
    Ok(())
}

/// [`check_reveal`], then C3 and C6: the commits of every checkpoint at
/// or below the set's are removed, and the set is the one revealed last,
/// by block `num`.
pub fn apply_reveal(
    rows: &dyn Rows,
    num: BlockNum,
    producers: &Producers,
    set: &DeltaSetRef,
) -> Result<()> {
    check_reveal(rows, producers, set)?;
    for commit in commits(rows)? {
        if commit.through > set.through {
            break;
        }
        rows.remove(&psio::to_key(&nt::delta_commit_key(
            commit.through,
            commit.producer,
        )))?;
    }
    let mut row = attest_row(rows)?;
    row.revealed = Some(*set);
    row.revealedAt = num;
    row.changes.retain(|c| c.last > set.through);
    put_attest_row(rows, &row)
}

/// Steps 3 and 4 for a block that was received: its commits, in order,
/// then its reveal ([`note_block`] comes before). What the block has is
/// what must be valid: the first that is not refuses the block.
pub fn apply_received(
    rows: &dyn Rows,
    num: BlockNum,
    irreversible: BlockNum,
    producers: &Producers,
    commits: Option<&[DeltaCommit]>,
    reveal: Option<&DeltaSetRef>,
) -> Result<()> {
    if let Some(commits) = commits {
        if commits.is_empty() {
            return Err(Error::msg("deltaCommits is an empty list"));
        }
        for (i, commit) in commits.iter().enumerate() {
            if commits[..i].iter().any(|c| c.producer == commit.producer) {
                return Err(Error::msg("deltaCommits has two commits of one producer"));
            }
            apply_commit(rows, irreversible, producers, commit)?;
        }
    }
    if let Some(set) = reveal {
        apply_reveal(rows, num, producers, set)?;
    }
    Ok(())
}

/// Step 3 for the block a leader makes: of the commits it holds, those
/// the block takes, which are applied here. For each producer at most
/// one (C10): its commit to the newest checkpoint that is valid in this
/// block.
///
/// Newest first, and nothing below a full producer's rows: a producer
/// that has [`MAX_OPEN_COMMITS`] rows loses its lowest to a new one, so a
/// leader that offered the oldest it holds would, once sixteen
/// checkpoints are open, put back each block the row the block before
/// dropped, and the commits to the newest checkpoint would never enter
/// (seen live: after three of seven producers had not committed for
/// sixteen checkpoints, nothing was attested again when they did). This
/// is the leader's choice among valid blocks, not a rule: a block that
/// takes other valid commits is accepted.
pub fn take_commits(
    rows: &dyn Rows,
    irreversible: BlockNum,
    producers: &Producers,
    mut held: Vec<DeltaCommit>,
) -> Result<Vec<DeltaCommit>> {
    held.sort_by_key(|c| (std::cmp::Reverse(c.through), c.producer.value));
    let open = commits(rows)?;
    let mut taken: Vec<DeltaCommit> = Vec::new();
    for commit in held {
        if taken.iter().any(|c| c.producer == commit.producer) {
            continue;
        }
        // (in key order: the lowest checkpoint first)
        let mut own = open.iter().filter(|c| c.producer == commit.producer);
        let lowest = own.next().map(|c| c.through);
        if own.count() + 1 >= MAX_OPEN_COMMITS
            && lowest.is_some_and(|lowest| commit.through < lowest)
        {
            continue;
        }
        if apply_commit(rows, irreversible, producers, &commit).is_ok() {
            taken.push(commit);
        }
    }
    Ok(taken)
}

/// C6, for the leader: of the sets it knows the id of, the one with the
/// newest checkpoint that the commits in the state (those of this block
/// included) let it reveal.
pub fn newest_revealable(
    rows: &dyn Rows,
    producers: &Producers,
    known: &[DeltaSetRef],
) -> Result<Option<DeltaSetRef>> {
    let mut best: Option<DeltaSetRef> = None;
    for set in known {
        if best.is_some_and(|b| b.through >= set.through) {
            continue;
        }
        if check_reveal(rows, producers, set).is_ok() {
            best = Some(*set);
        }
    }
    Ok(best)
}

/// A commit of `producer` to the set `id` at `through`, with `proof`.
pub fn make_commit(
    producer: AccountNumber,
    through: BlockNum,
    id: &Checksum256,
    proof: Vec<u8>,
) -> DeltaCommit {
    DeltaCommit {
        producer,
        through,
        commit: psibase::delta_commit_hash(id, producer, through),
        proof,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Three of seven producers do not commit for forty checkpoints, then
    /// do: the leader's blocks take the commits to the newest checkpoint,
    /// and a set is revealed in the first block that has five of them.
    /// (With the oldest held commit offered first the rows of the four
    /// went round in a circle and nothing was ever revealed again.)
    #[test]
    fn after_many_open_checkpoints_the_newest_is_revealed() {
        let names: Vec<AccountNumber> = ["a", "b", "c", "d", "e", "f", "g"]
            .iter()
            .map(|n| n.parse().unwrap())
            .collect();
        let producers = Producers {
            current: &names,
            next: None,
        };
        let rows = Mem::default();
        let id = |through: BlockNum| psibase::sha256(&through.to_le_bytes());
        // What a leader holds: every commit it was sent that no reveal
        // has closed, at most MAX_OPEN_COMMITS of a producer (the newest).
        let mut held: Vec<DeltaCommit> = Vec::new();
        let hold = |held: &mut Vec<DeltaCommit>, commit: DeltaCommit| {
            held.push(commit);
        };
        let mut revealed = None;
        let mut most_in_a_block = 0;
        for block in 10u32..400 {
            // A checkpoint every fourth block; its commits are made when
            // it is irreversible, here two blocks later.
            if block % 4 == 1 {
                let through = block - 2;
                let committing = if through < 170 { 4 } else { 7 };
                for producer in &names[..committing] {
                    hold(
                        &mut held,
                        make_commit(*producer, through, &id(through), Vec::new()),
                    );
                }
            }
            let taken = take_commits(&rows, block - 1, &producers, held.clone()).unwrap();
            most_in_a_block = most_in_a_block.max(taken.len());
            let known: Vec<DeltaSetRef> = held
                .iter()
                .map(|c| DeltaSetRef {
                    through: c.through,
                    id: id(c.through),
                })
                .collect();
            if let Some(set) = newest_revealable(&rows, &producers, &known).unwrap() {
                apply_reveal(&rows, block, &producers, &set).unwrap();
                held.retain(|c| c.through > set.through);
                revealed = Some((block, set.through));
                break;
            }
            // No producer has more rows than the bound.
            for producer in &names {
                assert!(
                    commits(&rows)
                        .unwrap()
                        .iter()
                        .filter(|c| c.producer == *producer)
                        .count()
                        <= MAX_OPEN_COMMITS
                );
            }
        }
        // The first checkpoint all seven commit to is 171 (block 173).
        assert_eq!(
            revealed,
            Some((173, 171)),
            "the newest checkpoint is revealed in the block its commits come in"
        );
        assert!(most_in_a_block <= 7);
        assert!(
            commits(&rows).unwrap().is_empty(),
            "the reveal closes every older checkpoint"
        );
    }
    use std::cell::RefCell;
    use std::collections::BTreeMap;

    #[derive(Default)]
    struct Mem(RefCell<BTreeMap<Vec<u8>, Vec<u8>>>);

    impl Rows for Mem {
        fn get(&self, key: &[u8]) -> Result<Option<Vec<u8>>> {
            Ok(self.0.borrow().get(key).cloned())
        }
        fn put(&self, key: &[u8], value: &[u8]) -> Result<()> {
            self.0.borrow_mut().insert(key.to_vec(), value.to_vec());
            Ok(())
        }
        fn remove(&self, key: &[u8]) -> Result<()> {
            self.0.borrow_mut().remove(key);
            Ok(())
        }
        fn at_or_after(&self, key: &[u8], prefix: usize) -> Result<Option<(Vec<u8>, Vec<u8>)>> {
            Ok(self
                .0
                .borrow()
                .range(key.to_vec()..)
                .next()
                .filter(|(k, _)| k.len() >= prefix && k[..prefix] == key[..prefix])
                .map(|(k, v)| (k.clone(), v.clone())))
        }
    }

    fn account(name: &str) -> AccountNumber {
        name.parse().unwrap()
    }
    fn names(list: &[&str]) -> Vec<AccountNumber> {
        list.iter().map(|n| account(n)).collect()
    }
    fn id(n: u8) -> Checksum256 {
        [n; 32].into()
    }
    fn commit(who: &str, through: BlockNum, set: u8) -> DeltaCommit {
        make_commit(account(who), through, &id(set), Vec::new())
    }
    fn refused(result: Result<()>, what: &str) {
        let error = result.expect_err(what).to_string();
        assert!(error.contains(what), "{error:?} does not say {what:?}");
    }

    const SEVEN: [&str; 7] = ["a", "b", "c", "d", "e", "f", "g"];

    #[test]
    fn two_thirds_is_what_the_consensus_counts() {
        assert_eq!([1, 2, 3, 4, 7, 21].map(two_thirds), [1, 2, 3, 3, 5, 15]);
    }

    #[test]
    fn the_key_of_a_commit() {
        let key = psio::to_key(&nt::delta_commit_key(0x01020304, account("a")));
        assert_eq!(key.len(), 15);
        assert_eq!(key[..7], [0, 25, 0, 1, 2, 3, 4]);
        assert_eq!(key[7..], account("a").value.to_be_bytes());
        assert_eq!(psio::to_key(&nt::delta_commit_prefix()), [0, 25, 0]);
        assert_eq!(psio::to_key(&nt::delta_attest_key()), [0, 26, 0]);
    }

    // C2, each rule both ways
    #[test]
    fn a_commit_is_taken_when_every_rule_holds_and_refused_for_each_one_that_does_not() {
        let rows = Mem::default();
        let seven = names(&SEVEN);
        let producers = Producers {
            current: &seven,
            next: None,
        };
        // valid: the checkpoint is irreversible (15 <= 15), by a producer
        apply_commit(&rows, 15, &producers, &commit("a", 15, 1)).unwrap();
        assert_eq!(commits(&rows).unwrap().len(), 1);
        // not yet irreversible
        refused(
            check_commit(&rows, 30, &producers, &commit("b", 31, 1)),
            "is not irreversible",
        );
        check_commit(&rows, 31, &producers, &commit("b", 31, 1)).unwrap();
        // a duplicate: the same producer and checkpoint, whatever it commits to
        refused(
            check_commit(&rows, 15, &producers, &commit("a", 15, 1)),
            "has one already",
        );
        refused(
            check_commit(&rows, 15, &producers, &commit("a", 15, 2)),
            "has one already",
        );
        // (another producer for the same checkpoint, the same one for another)
        check_commit(&rows, 15, &producers, &commit("b", 15, 1)).unwrap();
        check_commit(&rows, 31, &producers, &commit("a", 31, 1)).unwrap();
        // not a producer
        refused(
            check_commit(&rows, 15, &producers, &commit("x", 15, 1)),
            "not a producer",
        );
        // a producer of the next set, during a change
        let next = names(&["a", "x"]);
        let changing = Producers {
            current: &seven,
            next: Some(&next),
        };
        check_commit(&rows, 15, &changing, &commit("x", 15, 1)).unwrap();
        // refused commits wrote nothing
        assert_eq!(commits(&rows).unwrap().len(), 1);
    }

    #[test]
    fn a_commit_after_the_reveal_of_its_checkpoint_or_a_later_one_is_refused() {
        let rows = Mem::default();
        let one = names(&["a"]);
        let producers = Producers {
            current: &one,
            next: None,
        };
        apply_commit(&rows, 40, &producers, &commit("a", 31, 1)).unwrap();
        apply_reveal(
            &rows,
            41,
            &producers,
            &DeltaSetRef {
                through: 31,
                id: id(1),
            },
        )
        .unwrap();
        assert_eq!(
            revealed(&rows).unwrap(),
            Some(DeltaSetRef {
                through: 31,
                id: id(1)
            })
        );
        // C8: attested once a block says the revealing block is irreversible
        note_block(&rows, 42, 40, false).unwrap();
        assert_eq!(state(&rows).unwrap().attested, None);
        note_block(&rows, 43, 41, false).unwrap();
        let row = state(&rows).unwrap();
        assert_eq!(
            (row.attested, row.attestedAt, row.revealedAt),
            (
                Some(DeltaSetRef {
                    through: 31,
                    id: id(1)
                }),
                41,
                41
            )
        );
        // the rows of the checkpoint are gone (C3), and it stays closed
        assert!(commits(&rows).unwrap().is_empty());
        refused(
            check_commit(&rows, 40, &producers, &commit("a", 31, 1)),
            "has been revealed",
        );
        refused(
            check_commit(&rows, 40, &producers, &commit("a", 15, 1)),
            "has been revealed",
        );
        check_commit(&rows, 47, &producers, &commit("a", 47, 1)).unwrap();
    }

    // C9
    #[test]
    fn a_commit_for_a_block_within_a_change_of_the_producers_is_refused() {
        let rows = Mem::default();
        let seven = names(&SEVEN);
        let producers = Producers {
            current: &seven,
            next: None,
        };
        // the states after blocks 14, 15 and 16 have a change pending
        for num in 10..=20u32 {
            note_block(&rows, num, 0, (15..=17).contains(&num)).unwrap();
        }
        assert_eq!(
            attest_row(&rows).unwrap().changes,
            vec![ProducerChangeBlocks {
                first: 14,
                last: 16
            }]
        );
        for through in 14..=16 {
            refused(
                check_commit(&rows, 20, &producers, &commit("a", through, 1)),
                "within a change of the producers",
            );
        }
        check_commit(&rows, 20, &producers, &commit("a", 13, 1)).unwrap();
        check_commit(&rows, 20, &producers, &commit("a", 17, 1)).unwrap();
        // a second change is a second entry; a reveal past the first drops it
        for num in 21..=30u32 {
            note_block(&rows, num, 0, num == 25).unwrap();
        }
        assert_eq!(attest_row(&rows).unwrap().changes.len(), 2);
        for who in ["a", "b", "c", "d", "e"] {
            apply_commit(&rows, 20, &producers, &commit(who, 19, 7)).unwrap();
        }
        apply_reveal(
            &rows,
            31,
            &producers,
            &DeltaSetRef {
                through: 19,
                id: id(7),
            },
        )
        .unwrap();
        assert_eq!(
            attest_row(&rows).unwrap().changes,
            vec![ProducerChangeBlocks {
                first: 24,
                last: 24
            }]
        );
        // noting a block again changes nothing
        note_block(&rows, 25, 0, true).unwrap();
        assert_eq!(
            attest_row(&rows).unwrap().changes,
            vec![ProducerChangeBlocks {
                first: 24,
                last: 24
            }]
        );
    }

    // C5
    #[test]
    fn a_reveal_needs_matching_commits_of_two_thirds() {
        let rows = Mem::default();
        let seven = names(&SEVEN);
        let producers = Producers {
            current: &seven,
            next: None,
        };
        let set = DeltaSetRef {
            through: 15,
            id: id(1),
        };
        for who in ["a", "b", "c", "d"] {
            apply_commit(&rows, 20, &producers, &commit(who, 15, 1)).unwrap();
        }
        // four of seven
        refused(
            check_reveal(&rows, &producers, &set),
            "4 of the 7 producers match it; 5 are needed",
        );
        // a fifth that committed to another id does not count
        apply_commit(&rows, 20, &producers, &commit("e", 15, 2)).unwrap();
        refused(check_reveal(&rows, &producers, &set), "4 of the 7");
        // nor does the id five did not commit to
        refused(
            check_reveal(
                &rows,
                &producers,
                &DeltaSetRef {
                    through: 15,
                    id: id(2),
                },
            ),
            "1 of the 7",
        );
        // nor commits to another checkpoint
        apply_commit(&rows, 40, &producers, &commit("f", 31, 1)).unwrap();
        refused(check_reveal(&rows, &producers, &set), "4 of the 7");
        // the fifth
        apply_commit(&rows, 20, &producers, &commit("g", 15, 1)).unwrap();
        check_reveal(&rows, &producers, &set).unwrap();
        // a commit made for another producer's name does not match
        let forged = DeltaCommit {
            producer: account("f"),
            ..commit("a", 15, 1)
        };
        apply_commit(&rows, 20, &producers, &forged).unwrap();
        assert_eq!(matching(&rows, &set, &seven).unwrap(), 5);
        apply_reveal(&rows, 21, &producers, &set).unwrap();
        // C3: the rows at or below the checkpoint are gone, the later one stays
        assert_eq!(
            commits(&rows)
                .unwrap()
                .iter()
                .map(|c| (c.through, c.producer))
                .collect::<Vec<_>>(),
            vec![(31, account("f"))]
        );
        // C5: a reveal must be after the one before
        refused(
            check_reveal(&rows, &producers, &set),
            "not after the set revealed last",
        );
        refused(
            check_reveal(
                &rows,
                &producers,
                &DeltaSetRef {
                    through: 7,
                    id: id(1),
                },
            ),
            "not after the set revealed last",
        );
    }

    #[test]
    fn during_a_change_a_reveal_needs_two_thirds_of_each_set() {
        let rows = Mem::default();
        let current = names(&["a", "b", "c"]);
        let next = names(&["a", "b", "c", "d", "e", "f", "g"]);
        let producers = Producers {
            current: &current,
            next: Some(&next),
        };
        let set = DeltaSetRef {
            through: 15,
            id: id(1),
        };
        for who in ["a", "b", "c"] {
            apply_commit(&rows, 20, &producers, &commit(who, 15, 1)).unwrap();
        }
        check_reveal(
            &rows,
            &Producers {
                current: &current,
                next: None,
            },
            &set,
        )
        .unwrap();
        refused(
            check_reveal(&rows, &producers, &set),
            "3 of the next 7 producers match it; 5 are needed",
        );
        for who in ["d", "e"] {
            apply_commit(&rows, 20, &producers, &commit(who, 15, 1)).unwrap();
        }
        check_reveal(&rows, &producers, &set).unwrap();
        // no producers (the first block): nothing can be revealed
        refused(
            check_reveal(
                &rows,
                &Producers {
                    current: &[],
                    next: None,
                },
                &set,
            ),
            "0 of the 0",
        );
    }

    #[test]
    fn a_producer_listed_twice_counts_once() {
        let rows = Mem::default();
        let list = names(&["a", "a", "b", "c"]);
        let producers = Producers {
            current: &list,
            next: None,
        };
        apply_commit(&rows, 20, &producers, &commit("a", 15, 1)).unwrap();
        apply_commit(&rows, 20, &producers, &commit("b", 15, 1)).unwrap();
        refused(
            check_reveal(
                &rows,
                &producers,
                &DeltaSetRef {
                    through: 15,
                    id: id(1),
                },
            ),
            "2 of the 4",
        );
    }

    // C6
    #[test]
    fn the_leader_reveals_the_newest_checkpoint_that_has_two_thirds_and_it_closes_the_older() {
        let rows = Mem::default();
        let four = names(&["a", "b", "c", "d"]);
        let producers = Producers {
            current: &four,
            next: None,
        };
        let known = [
            DeltaSetRef {
                through: 15,
                id: id(1),
            },
            DeltaSetRef {
                through: 31,
                id: id(2),
            },
            DeltaSetRef {
                through: 47,
                id: id(3),
            },
        ];
        assert_eq!(newest_revealable(&rows, &producers, &known).unwrap(), None);
        for who in ["a", "b", "c"] {
            apply_commit(&rows, 50, &producers, &commit(who, 15, 1)).unwrap();
            apply_commit(&rows, 50, &producers, &commit(who, 31, 2)).unwrap();
        }
        // two of four at 47: not enough
        apply_commit(&rows, 50, &producers, &commit("a", 47, 3)).unwrap();
        apply_commit(&rows, 50, &producers, &commit("b", 47, 3)).unwrap();
        assert_eq!(
            newest_revealable(&rows, &producers, &known).unwrap(),
            Some(known[1])
        );
        // a leader that does not know the id of 31 reveals 15
        assert_eq!(
            newest_revealable(&rows, &producers, &known[..1]).unwrap(),
            Some(known[0])
        );
        apply_reveal(&rows, 51, &producers, &known[1]).unwrap();
        // 15 is closed with it; the commits to 47 wait
        assert_eq!(
            commits(&rows)
                .unwrap()
                .iter()
                .map(|c| c.through)
                .collect::<Vec<_>>(),
            vec![47, 47]
        );
        refused(
            check_reveal(&rows, &producers, &known[0]),
            "not after the set revealed last",
        );
        assert_eq!(newest_revealable(&rows, &producers, &known).unwrap(), None);
        // the slow producer d commits to 15 after it is closed: refused; to 47: revealed
        refused(
            check_commit(&rows, 50, &producers, &commit("d", 15, 1)),
            "has been revealed",
        );
        apply_commit(&rows, 50, &producers, &commit("d", 47, 3)).unwrap();
        assert_eq!(
            newest_revealable(&rows, &producers, &known).unwrap(),
            Some(known[2])
        );
    }

    #[test]
    fn one_producer_commits_and_reveals_in_one_block() {
        let rows = Mem::default();
        let one = names(&["a"]);
        let producers = Producers {
            current: &one,
            next: None,
        };
        let set = DeltaSetRef {
            through: 15,
            id: id(9),
        };
        refused(
            check_reveal(&rows, &producers, &set),
            "0 of the 1 producers match it; 1 are needed",
        );
        apply_commit(&rows, 16, &producers, &commit("a", 15, 9)).unwrap();
        apply_reveal(&rows, 21, &producers, &set).unwrap();
        assert!(commits(&rows).unwrap().is_empty());
    }

    #[test]
    fn a_producer_holds_a_bounded_number_of_commits() {
        let rows = Mem::default();
        let two = names(&["a", "b"]);
        let producers = Producers {
            current: &two,
            next: None,
        };
        apply_commit(&rows, 10_000, &producers, &commit("b", 1, 1)).unwrap();
        for n in 0..MAX_OPEN_COMMITS as u32 + 3 {
            apply_commit(&rows, 10_000, &producers, &commit("a", 100 + n, 1)).unwrap();
        }
        let all = commits(&rows).unwrap();
        let of_a: Vec<u32> = all
            .iter()
            .filter(|c| c.producer == account("a"))
            .map(|c| c.through)
            .collect();
        assert_eq!(of_a.len(), MAX_OPEN_COMMITS);
        // the lowest went; b's is untouched
        assert_eq!(of_a[0], 103);
        assert_eq!(all.len(), MAX_OPEN_COMMITS + 1);
    }

    #[test]
    fn the_commit_hash_and_what_is_signed() {
        let hash = psibase::delta_commit_hash(&id(1), account("a"), 15);
        let mut bytes = vec![1u8; 32];
        bytes.extend_from_slice(&account("a").value.to_le_bytes());
        bytes.extend_from_slice(&15u32.to_le_bytes());
        assert_eq!(hash, psibase::sha256(&bytes));
        let signed = psibase::delta_commit_signed(account("a"), 15, &hash);
        assert_eq!(signed.len(), 60);
        assert_eq!(&signed[..16], b"psibase.dcommit\0");
        assert_eq!(signed[28..], hash[..]);
    }
}
