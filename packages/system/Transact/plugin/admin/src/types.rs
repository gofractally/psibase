use crate::bindings::host::db::store::{Bucket, Database, DbMode, StorageDuration};
use crate::bindings::host::http as Host;
use crate::bindings::host::types::types as HostTypes;
use crate::errors::ErrorType::*;
use crate::replay;
use psibase::{BlockTime, Tapos, TimePointSec};
use serde::Deserialize;

/// What `/common/tapos/head` answers: the head block's reference, number
/// and time, all of one block (gofractally/psibase#2512).
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct HeadReply {
    ref_block_index: u8,
    ref_block_suffix: u32,
    #[allow(dead_code)]
    block_num: u32,
    time: BlockTime,
}

/// The node's head block as a signer needs it. The TIME is the chain's:
/// this computer's clock has no part in a transaction's header.
pub struct Head {
    ref_block_index: u8,
    ref_block_suffix: u32,
    /// The block's time in whole seconds (rounded down)
    time: TimePointSec,
}

impl Head {
    /// Asked of the node. (A query: in a call that is made again for the
    /// vault's signature it is answered as the first time, so the
    /// transaction made again is the one that was signed.)
    pub fn read() -> Result<Head, HostTypes::Error> {
        let text = Host::api::get_json("/common/tapos/head")?;
        let reply: HeadReply = serde_json::from_str(&text).map_err(|e| {
            TransactionError(format!(
                "The node did not say what its head block is ({e}): nothing was signed."
            ))
        })?;
        Ok(Head {
            ref_block_index: reply.ref_block_index,
            ref_block_suffix: reply.ref_block_suffix,
            time: reply.time.floor::<psio::time::Seconds>(),
        })
    }

    /// The header of a HASH-MODE transaction: it expires
    /// `Tapos::HASH_SIGN_AHEAD_SECONDS` after the head's time.
    pub fn hash_tapos(&self) -> Tapos {
        Tapos::hash(self.time, self.ref_block_index, self.ref_block_suffix)
    }

    /// The header of a SEQUENCED transaction of `account` (the sender of
    /// its first action), and its sequence: the head's time in seconds, or
    /// one above the last this browser signed for the account
    /// ([`SequenceMemory`]). The memory is written here.
    pub fn sequenced_tapos(&self, account: &str) -> (Tapos, u32) {
        let sequence = replay::next_sequence(self.time.ticks(), SequenceMemory::last(account));
        SequenceMemory::signed(account, sequence);
        (
            Tapos::sequenced(sequence, self.ref_block_index, self.ref_block_suffix),
            sequence,
        )
    }
}

/// THE LAST SEQUENCE THIS BROWSER SIGNED FOR EACH ACCOUNT, and the ids of
/// the last transactions it sent for it.
///
/// Where it lives: this plugin's storage in the supervisor's origin (the
/// `transact` service's, persistent, not transactional), one key per
/// account. Not the plugin's memory: a plugin is instantiated for a call
/// and disposed after it. Every page of every app of this network has its
/// own supervisor frame, and all of them read this one store, so two tabs
/// do not sign the same sequence one after the other. (Where a browser
/// keeps a frame's storage apart under each top-level site, each site has
/// its own memory; two of them that sign within one second give the same
/// sequence, and the second is refused and signed again: `lib.rs`.)
///
/// What is written in a round of a call is written when the round is over
/// (supervisor: `beginRoundWrites`); a round cut off to ask the vault for
/// the signature writes nothing, so the round made again reads the same
/// memory and signs the same sequence.
pub struct SequenceMemory;

/// How many sent transactions are remembered per account
const SENT_KEPT: usize = 8;

type Record = (u32, Vec<(u32, Vec<u8>)>);

impl SequenceMemory {
    fn bucket() -> Bucket {
        Bucket::new(
            Database {
                mode: DbMode::NonTransactional,
                duration: StorageDuration::Persistent,
            },
            "tx-sequence",
        )
    }

    fn load(account: &str) -> Record {
        Self::bucket()
            .get(account)
            .and_then(|bytes| psio::from_pssz::<Record>(&bytes).ok())
            .unwrap_or_default()
    }

    fn store(account: &str, record: &Record) {
        Self::bucket().set(account, &psio::to_pssz(record));
    }

    /// The last sequence signed for `account` here; none if none was.
    pub fn last(account: &str) -> Option<u32> {
        Some(Self::load(account).0).filter(|last| *last != 0)
    }

    fn signed(account: &str, sequence: u32) {
        let mut record = Self::load(account);
        record.0 = sequence;
        Self::store(account, &record);
    }

    /// The chain's last sequence of `account` was read (after a refusal):
    /// the next one signed here is above it.
    pub fn raise(account: &str, chain_last: u32) {
        let mut record = Self::load(account);
        if chain_last > record.0 {
            record.0 = chain_last;
            Self::store(account, &record);
        }
    }

    /// Records that the transaction `id`, signed with `sequence`, is being
    /// sent. True if it was sent before from this browser: then a refusal
    /// of it does not say that it was not applied.
    pub fn sending(account: &str, sequence: u32, id: &[u8; 32]) -> bool {
        let mut record = Self::load(account);
        let before = record.1.iter().any(|(_, sent)| sent.as_slice() == id);
        if !before {
            record.1.push((sequence, id.to_vec()));
            let excess = record.1.len().saturating_sub(SENT_KEPT);
            record.1.drain(..excess);
            Self::store(account, &record);
        }
        before
    }
}
