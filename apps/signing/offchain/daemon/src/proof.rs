//! A REQUEST, PROVEN FROM BLOCK HEADERS (gofractally/psibase#2732).
//!
//! A provider's daemon asks one node what waits for it, and that node can
//! say anything. So a request is signed only when the daemon has been
//! handed, and has checked itself, that:
//!
//! 1. THE PRODUCERS whose commits it counts are the chain's: they descend
//!    from the chain's first block, whose id is the chain id the provider
//!    wrote in the daemon's configuration, by changes each made final by
//!    the set before it ([`first`], [`follow`]);
//! 2. THE BLOCK IS FINAL: a deciding share of those producers committed
//!    the request's block, or a block that names it through the headers
//!    between, and every one of their signatures verifies, checked here;
//! 3. THE EVENT IS IN THE BLOCK: the leaf (emitter `signhash`, the
//!    request's key, the value) folds by its path to the event root in
//!    that block's header;
//! 4. THE VALUE IS A REQUEST: exactly a request's record, under the key of
//!    the id it names ([`request`]).
//!
//! Whether the request is THIS provider's (its account, a key derived from
//! its own secret, nothing else in its journal under the id) is the
//! daemon's own check of the record [`request`] gives back.
//!
//! The checks of 1 to 3 are the relay's (`relay-core`: what one chain
//! applies to another chain's proof), used as they are. What is here is
//! what a daemon adds. It makes every claim itself, from what it holds and
//! from the proof: nothing a node says ABOUT a proof is read. It verifies
//! each signature with its own code, where a chain calls a verify service.
//! And it sorts a refusal into what a daemon can do about it ([`No`]).

use psibase::{AccountNumber, Checksum256, KeyType};
use relay_core::{
    block_signing_hash, check_block, check_block_events, check_change, check_first_block,
    commit_signing_hash, read_consensus, read_header, settled, BlockConfirm, BlockProof,
    CheckpointClaim, DescentProof, EventPath, EventsClaim, EventsProof, ProducerChange,
    SignatureCheck,
};
use signing_core::Requested;

/// The account whose events are requests: the signing service's. The
/// merkle service takes a leaf's emitter from its caller, so no other
/// service can say an event under this name.
pub const EMITTER: AccountNumber = psibase::account!("signhash");

/// WHERE A DAEMON STANDS: the chain, the producers it has followed to (the
/// hash a header names while they are in office with no change pending),
/// and how many changes of producers that was from the chain's first set.
/// Kept in the daemon's journal. It only ever moves forward.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Followed {
    pub chain: Checksum256,
    pub consensus: Checksum256,
    pub changes: u32,
}

/// WHY NOTHING IS SIGNED, by what the daemon does next.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum No {
    /// The node is behind the daemon. Nothing is recorded; it is asked
    /// again on the next pass.
    NotYet(String),
    /// The proof follows more changes of producers than one proof may ask
    /// signatures for. The daemon follows the producers first ([`follow`])
    /// and asks again.
    Behind(String),
    /// What was handed is not a proof of what it is handed for. The node
    /// that handed it is believed about nothing else: the pass stops, and
    /// the reason is journalled and said where the operator sees it.
    Wrong(String),
    /// Nothing is wrong with what was handed, and it can never show this
    /// daemon the request: said on every pass, and the request stays
    /// waiting on the chain.
    Never(String),
}

/// What the relay says of a proof that is not a fault of the proof.
const CRASH_TOLERANT: &str =
    "the chain is crash-tolerant: it gives no proof that a block is irreversible";
/// (A node can make any confirm read this way by adding an aggregate to
/// it. It gains nothing: nothing is signed either way.)
const AGGREGATE: &str =
    "a chain that proves finality with one aggregated signature is not accepted yet";
const OTHER_VERIFIER: &str = "the chain's new producers use a verify service, or a version of one, its old producers did not: register the chain again";
const TOO_MANY: &str = "the proof asks for more signatures to be checked than one proof may";
/// Producers with no key sign nothing: a chain started with no block key
/// has such a first set. (A node can say it of producers that have keys.
/// It gains nothing: nothing is signed either way.)
const NO_BLOCK_KEY: &str = "a producer of the chain has no key: its blocks are not signed";
const NO_COMMIT_KEY: &str = "a producer of the chain has no key: its commits are not signed";

/// A refusal of the relay's, sorted. Whatever is not named here is a
/// proof that is wrong.
fn sorted(why: &'static str) -> No {
    match why {
        CRASH_TOLERANT | AGGREGATE => No::Never(why.into()),
        OTHER_VERIFIER => No::Never(
            "the chain's producers changed to a verify service, or a version of one, the \
             producers before them did not use: this daemon follows them no further until its \
             provider names a later point to start from"
                .into(),
        ),
        NO_BLOCK_KEY | NO_COMMIT_KEY => No::Never(
            "the chain has producers with no key: they sign nothing, so no proof leads through \
             them. Where producers with keys came after them, this daemon's provider names a \
             later point to start from"
                .into(),
        ),
        TOO_MANY => No::Behind(why.into()),
        _ => No::Wrong(why.into()),
    }
}

/// THE KINDS OF KEY A DAEMON VERIFIES ITSELF, by the verify service a
/// producer's key names. A key of any other kind is never guessed at: a
/// proof that rests on one is [`No::Never`], naming the service.
#[derive(Clone, Copy)]
enum Kind {
    K1,
    R1,
}
const KINDS: [(AccountNumber, Kind); 2] = [
    (psibase::VERIFY_K1, Kind::K1),
    (psibase::VERIFY_R1, Kind::R1),
];

/// A key's point as both verify services take it: exactly the DER
/// SubjectPublicKeyInfo of the curve, holding an uncompressed (04) or a
/// compressed (02, 03) point, and no third way of writing the same point.
fn point(spki: &[u8], curve: KeyType) -> Option<&[u8]> {
    let point = psibase::ec_point(spki, curve)?;
    let prefix = if point.len() == 65 {
        0x04
    } else {
        0x02 | (point[0] & 1)
    };
    (point[0] == prefix).then_some(point)
}

/// WHETHER A SIGNATURE IS THE KEY'S, by the rules of the verify service
/// the key names (`packages/system/VerifyK1`, `VerifyR1`): 64 bytes, r
/// then s, each from 1 to the curve's order less 1, s in the low half,
/// over the hash as it is. `None`: the key is of a kind not in [`KINDS`].
pub fn verifies(check: &SignatureCheck) -> Option<bool> {
    let (_, kind) = KINDS
        .iter()
        .find(|(service, _)| *service == check.claim.service)?;
    Some(match kind {
        Kind::K1 => {
            use k256::ecdsa::signature::hazmat::PrehashVerifier;
            point(&check.claim.rawData, KeyType::Secp256k1).is_some_and(|point| {
                match (
                    k256::ecdsa::VerifyingKey::from_sec1_bytes(point),
                    k256::ecdsa::Signature::from_slice(&check.signature),
                ) {
                    // (k256 refuses an s in the high half itself; p256,
                    // below, does not. The tests hold both to it.)
                    (Ok(key), Ok(signature)) => key.verify_prehash(&check.hash, &signature).is_ok(),
                    _ => false,
                }
            })
        }
        Kind::R1 => {
            use p256::ecdsa::signature::hazmat::PrehashVerifier;
            use p256::elliptic_curve::scalar::IsHigh;
            point(&check.claim.rawData, KeyType::Secp256r1).is_some_and(|point| {
                match (
                    p256::ecdsa::VerifyingKey::from_sec1_bytes(point),
                    p256::ecdsa::Signature::from_slice(&check.signature),
                ) {
                    (Ok(key), Ok(signature)) => {
                        !bool::from(signature.s().is_high())
                            && key.verify_prehash(&check.hash, &signature).is_ok()
                    }
                    _ => false,
                }
            })
        }
    })
}

/// WHOSE SIGNATURE A CHECK IS OF, among the signatures a proof gives: the
/// block signature that proves a change out of a crash-tolerant set, each
/// change's commits, and the commits of the block the proof ends at
/// (`last`: that block's id and its commits). The hash a check carries is
/// of the block, the producer and the key together, so the name found is
/// the one the signature was to be verified for.
fn whose(
    check: &SignatureCheck,
    changes: &[ProducerChange],
    last: Option<(&Checksum256, &BlockConfirm)>,
) -> Option<AccountNumber> {
    let committed = |block: &Checksum256, confirm: &BlockConfirm| {
        confirm
            .commits
            .iter()
            .chain(confirm.nextCommits.iter().flatten())
            .map(|commit| commit.producer)
            .find(|producer| commit_signing_hash(block, *producer, &check.claim) == check.hash)
    };
    changes
        .iter()
        .find_map(|change| {
            let ended = read_header(&change.ended)?;
            if block_signing_hash(&ended.id) == check.hash {
                return Some(ended.producer);
            }
            committed(
                &read_header(&change.committed)?.id,
                change.confirm.as_ref()?,
            )
        })
        .or_else(|| last.and_then(|(block, confirm)| committed(block, confirm)))
}

/// Every signature a proof rests on, verified. One that does not verify
/// makes the proof wrong, whatever else is in it; only a proof whose every
/// verifiable signature is right can be one this daemon cannot read, and
/// then the producer whose key it is and the key's kind are said.
fn signed(
    checks: &[SignatureCheck],
    changes: &[ProducerChange],
    last: Option<(&Checksum256, &BlockConfirm)>,
) -> Result<(), No> {
    let mut unread = None;
    for check in checks {
        match verifies(check) {
            Some(true) => {}
            Some(false) => {
                return Err(No::Wrong(
                    "a producer's signature in the proof is not that producer's".into(),
                ))
            }
            None => unread = unread.or(Some(check)),
        }
    }
    let Some(check) = unread else {
        return Ok(());
    };
    // Every check is of a block signature or a commit the proof gives, so
    // a name is found. (No test can make one that is not: the relay's
    // checks make no other. Were they to, the kind is still said.)
    let who = whose(check, changes, last).map_or("a producer".into(), |producer| {
        format!("the producer {producer}")
    });
    Err(No::Never(format!(
        "{who} has a key of a kind this daemon does not verify (its verify service is {}): the \
         daemon verifies verify-k1 and verify-r1 keys",
        check.claim.service
    )))
}

/// The chain's line of producers, walked from its first block; `held`, if
/// given, must be on it.
fn walked(
    chain: &Checksum256,
    held: Option<&Followed>,
    proof: &DescentProof,
) -> Result<Followed, No> {
    if held.is_some_and(|held| held.changes as usize > proof.changes.len()) {
        return Err(No::NotYet(
            "the node shows fewer changes of producers than this daemon has followed".into(),
        ));
    }
    let on_the_line = |changes: usize, consensus: &psibase::Consensus| {
        held.is_none_or(|held| {
            held.changes as usize != changes || held.consensus == settled(consensus)
        })
    };
    let off = || {
        No::Wrong(
            "the line of producers shown does not pass through the producers this daemon has \
             followed to"
                .into(),
        )
    };
    let mut checks = Vec::new();
    let mut current = check_first_block(chain, &proof.first).map_err(sorted)?;
    if !on_the_line(0, &current) {
        return Err(off());
    }
    for (index, change) in proof.changes.iter().enumerate() {
        current = check_change(&current, change, &mut checks).map_err(sorted)?;
        if !on_the_line(index + 1, &current) {
            return Err(off());
        }
    }
    signed(&checks, &proof.changes, None)?;
    Ok(Followed {
        chain: *chain,
        consensus: settled(&current),
        changes: proof.changes.len() as u32,
    })
}

/// THE PRODUCERS OF THE CHAIN WHOSE ID IS `chain`, FROM ITS FIRST BLOCK:
/// what a daemon does on its first start. `proof` is what `merkle+1`'s
/// `descent` answers: the first block's header, whose id is the chain id,
/// and every change of producers since, each proven by the set before it.
pub fn first(chain: &Checksum256, proof: &DescentProof) -> Result<Followed, No> {
    walked(chain, None, proof)
}

/// THE SAME, FOR A DAEMON THAT ALREADY STANDS SOMEWHERE: the line shown
/// must pass through where it stands, and it is taken to the line's end.
/// It never goes back: a line that ends before where the daemon stands is
/// [`No::NotYet`], and one that does not hold its producers is wrong.
pub fn follow(held: &Followed, proof: &DescentProof) -> Result<Followed, No> {
    walked(&held.chain, Some(held), proof)
}

/// What a daemon is handed for one request. None of it is believed.
pub struct Handed<'a> {
    /// The event's value.
    pub value: &'a [u8],
    /// The event's place in its block's tree, and the hashes beside it.
    pub path: &'a EventPath,
    /// The block's header, the headers after it up to a block the
    /// producers committed, their commits of that block, and each change
    /// of producers since the daemon's own.
    pub block: &'a BlockProof,
}

/// A request shown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shown {
    /// The request, read from the event's value.
    pub request: Requested,
    /// The id of the block the event is in.
    pub block: Checksum256,
    /// Where the daemon stands after the proof: further along when the
    /// proof followed a change of producers.
    pub followed: Followed,
}

/// CHECKS WHAT A DAEMON IS HANDED FOR ONE REQUEST, from where it stands.
///
/// What holds when this returns `Ok`: `request` is exactly the record the
/// signing service said as an event, under the key of its own id, in the
/// block `block`; that block is final, by the commits of a deciding share
/// of the producers `followed`, each signature verified here; and those
/// producers are reached from `held` by changes each made final by the
/// set before it.
pub fn request(held: &Followed, handed: &Handed) -> Result<Shown, No> {
    let request = Requested::read(handed.value)
        .map_err(|_| No::Wrong("the event's value is not exactly a request's record".into()))?;
    let leaf = merkle_core::leaf_hash(&merkle_core::Leaf {
        emitter: EMITTER,
        key: signing_core::request_key(request.id).to_vec(),
        value: handed.value.to_vec(),
    });
    // The event's block is the first header's: its number and its event
    // root are read from the header, and from nothing said beside it. (A
    // block's events are one partition today, whose root the header
    // carries as it is: the relay's `event_root`. When there are more, the
    // partitions' roots are handed with the path.)
    let header = handed
        .block
        .headers
        .first()
        .and_then(|bytes| read_header(bytes))
        .ok_or_else(|| No::Wrong("the proof's first header is not a block header".into()))?;
    check_block_events(
        &EventsClaim {
            chain: held.chain,
            checkpoint: header.blockNum,
            rangeRoot: header.eventMerkleRoot,
            leaves: vec![leaf],
        },
        &EventsProof {
            block: header.blockNum,
            siblings: Vec::new(),
            partitionRoots: vec![header.eventMerkleRoot],
            paths: vec![handed.path.clone()],
        },
    )
    .map_err(sorted)?;
    // The producers the proof ends at: the ones it gives, which the check
    // holds to what the changes lead to from `held` and to what the last
    // header names.
    let (_, consensus) = read_consensus(&handed.block.consensus).map_err(sorted)?;
    let to = settled(&consensus.current);
    let checks = check_block(
        &CheckpointClaim {
            chain: held.chain,
            fromConsensus: held.consensus,
            toConsensus: to,
            changes: handed.block.changes.len() as u32,
            checkpoint: header.blockNum,
            rangeRoot: header.eventMerkleRoot,
        },
        handed.block,
    )
    .map_err(sorted)?;
    let last = handed
        .block
        .headers
        .last()
        .and_then(|bytes| read_header(bytes));
    signed(
        &checks,
        &handed.block.changes,
        last.as_ref().map(|last| (&last.id, &handed.block.confirm)),
    )?;
    Ok(Shown {
        request,
        block: header.id,
        followed: Followed {
            chain: held.chain,
            consensus: to,
            changes: held.changes + handed.block.changes.len() as u32,
        },
    })
}

// The chain its tests make by hand is also what the tests of a pass
// (`main.rs`) are answered from.
#[cfg(test)]
pub(crate) mod tests;
