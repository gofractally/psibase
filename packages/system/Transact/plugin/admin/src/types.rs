use crate::bindings::host::db::store::{Bucket, Database, DbMode, StorageDuration};
use crate::bindings::host::http as Host;
use crate::bindings::host::types::types as HostTypes;
use crate::errors::ErrorType::*;
use crate::replay;
use crate::signing_head;
use psibase::{SigningHead, Tapos};

/// The node's signing head, as a transaction is made and signed for it
/// (gofractally/psibase#3275): the block the header names, with its whole
/// id, the head's time, and the pair the budget for proofs is counted in,
/// all of one answer of the node. The TIME is the chain's: this computer's
/// clock has no part in a transaction's header.
pub struct Head(SigningHead);

impl Head {
    /// Asked of the node, as the packed record, once for a transaction:
    /// `make_transaction` asks, inside `finish-tx`, and nothing else in
    /// this plugin does. A head that does not name the block it says it
    /// names is not taken (`signing_head::head_of`).
    pub fn read() -> Result<Head, HostTypes::Error> {
        let packed = Host::api::get_bytes(signing_head::ENDPOINT)?;
        signing_head::head_of(&packed).map(Head).map_err(|why| {
            TransactionError(format!(
                "The node did not say what its head block is ({why}): nothing was signed."
            ))
            .into()
        })
    }

    /// The header of a transaction with `claims` claims (EVERY claim it
    /// carries: the user's, the extra ones, the evidence ones), and the
    /// sequence of a sequenced one.
    ///
    /// SEQUENCED where `account` is given (the sender of its first action,
    /// by the name it signed in with): the head's time in seconds, or one
    /// above the last this browser signed for the account
    /// ([`SequenceMemory`]), which is written here, and only for a header
    /// that is made. HASH MODE otherwise: it expires
    /// `Tapos::HASH_SIGN_AHEAD_SECONDS` after the head's time.
    ///
    /// Where the chain's limit for proofs does not cover the claims there
    /// is no header: the error says so and nothing is signed.
    pub fn header(
        &self,
        claims: usize,
        account: Option<&str>,
    ) -> Result<(Tapos, Option<u32>), HostTypes::Error> {
        replay::header(
            &self.0,
            claims,
            account.map(SequenceMemory::last),
            |sequence| {
                if let Some(account) = account {
                    SequenceMemory::signed(account, sequence);
                }
            },
        )
        .ok_or_else(|| {
            TransactionError(format!(
                "{}: nothing was signed.",
                signing_head::limit_does_not_cover(claims)
            ))
            .into()
        })
    }

    /// What the proofs of the packed transaction are over: the 32 bytes a
    /// key signs for it and this head's block (`replay::proof_input`).
    pub fn proof_input(&self, packed: &[u8]) -> Result<[u8; 32], HostTypes::Error> {
        replay::proof_input(&self.0, packed).ok_or_else(|| {
            TransactionError(format!(
                "{}: nothing was signed.",
                psibase::NOT_THE_HEADS_BLOCK
            ))
            .into()
        })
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
