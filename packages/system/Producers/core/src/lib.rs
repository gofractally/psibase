//! What the `producers` service and its readers (its query service, its
//! client plugin) all say: the kinds of change the producers decide, how
//! a decision ends, a vote, and the service's UI events. Declarations
//! only: the service emits a value, a reader decodes the same value, and
//! what each does with it is its own code.
//!
//! Deployed readers know a change by its alternative's number and an
//! event by its bit and its record: none is ever changed or used again.
#![allow(non_snake_case)]

use psibase::AccountNumber;
use psio::pssz::{BoundedList, BoundedString};

/// The most producers a set names, and the most `MaxProducers` allows.
pub const MAX_SET: usize = 128;
/// The most bytes of a candidate's node address.
pub const MAX_ENDPOINT: usize = 256;
/// The most bytes of the data of one UI event (the node's limit).
pub const MAX_EVENT_DATA: usize = 2048;

/// How a decision ended: the change was made.
pub const APPLIED: u8 = 1;
/// How a decision ended: too many voted no for it ever to carry.
pub const REFUSED: u8 = 2;
/// How a decision ended: nobody carried it in its lifetime.
pub const EXPIRED: u8 = 3;
/// How a decision ended: its proposer took it back.
pub const WITHDRAWN: u8 = 4;
/// How a decision ended: its change stopped being possible.
pub const VOID: u8 = 5;

/// A vote: none (a vote taken back).
pub const NONE: u8 = 0;
/// A vote: yes.
pub const YES: u8 = 1;
/// A vote: no.
pub const NO: u8 = 2;

/// One kind of change the producers decide. A PSSZ variant: the number
/// of an alternative is part of the interface.
#[derive(
    Debug,
    Clone,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
pub enum Change {
    /// 0: a registered candidate joins the producers, with the key it
    /// has registered.
    Admit(AccountNumber),
    /// 1: a producer leaves.
    Remove(AccountNumber),
    /// 2: the whole set, in this order, and the form of consensus (BFT,
    /// or else CFT). A producer in force keeps the key in force; a
    /// candidate takes the key it has registered.
    Set {
        bft: bool,
        producers: BoundedList<AccountNumber, MAX_SET>,
    },
    /// 3: the most producers a set may name.
    MaxProducers(u8),
    /// 4: the time between snapshots, in seconds (0: none).
    SnapshotInterval(u32),
}

impl Change {
    /// Which kind it is: the alternative's number.
    pub fn kind(&self) -> u8 {
        match self {
            Change::Admit(_) => 0,
            Change::Remove(_) => 1,
            Change::Set { .. } => 2,
            Change::MaxProducers(_) => 3,
            Change::SnapshotInterval(_) => 4,
        }
    }

    /// What makes two changes the same decision: the kind and its
    /// subject. `Admit`, `Remove`: the account. `MaxProducers`,
    /// `SnapshotInterval`: the value. `Set`: the first 8 bytes of the
    /// SHA-256 of its packing, least significant first.
    pub fn key(&self) -> (u8, u64) {
        let subject = match self {
            Change::Admit(account) | Change::Remove(account) => account.value,
            Change::Set { .. } => {
                let hash = psibase::sha256(&psio::to_pssz(self));
                u64::from_le_bytes(hash[..8].try_into().unwrap())
            }
            Change::MaxProducers(most) => u64::from(*most),
            Change::SnapshotInterval(seconds) => u64::from(*seconds),
        };
        (self.kind(), subject)
    }
}

/// The most bytes of a packed [`Change`]: `Set` with [`MAX_SET`] names of
/// 8 bytes, and 16 for what stands before them (the alternative's number
/// and length, the form, the list's offset). A test holds the packing of
/// the largest to it.
pub const MAX_CHANGE_DATA: usize = 16 + 8 * MAX_SET;
/// The most bytes of the data of an event that carries a change
/// (`Proposed`, `Decided`): the change, and 32 for the members beside it.
pub const MAX_DECISION_DATA: usize = 32 + MAX_CHANGE_DATA;
/// The most bytes of the data of `CandidateSet`: the address, and 64 for
/// the members beside it.
pub const MAX_CANDIDATE_DATA: usize = 64 + MAX_ENDPOINT;
const _: () = assert!(MAX_DECISION_DATA <= MAX_EVENT_DATA);
const _: () = assert!(MAX_CANDIDATE_DATA <= MAX_EVENT_DATA);

/// THE SERVICE'S UI EVENTS. Each is an operation a reader applies to
/// what it holds; none is sent for an action that changed nothing.
///
/// Who is sent which: the candidates, the results and (with `Decided`)
/// every change that was made are public. An open decision and its votes
/// go to the producers in force when the event is emitted, and for an
/// `Admit` to the candidate it names.
///
/// NOT TOLD: the moment a decided set takes over. That is the node's
/// act, at the first block after block `Decided::block` is final; no
/// action of the service runs then.
#[psibase::ui_events]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProducersUi {
    /// `account` is a candidate with this registration, whole: new, or
    /// changed. `keyId`: the SHA-256 of its packed claim (the key is not
    /// carried: a key may be larger than an event). `keyService` is 0 and
    /// `proven` false for a candidate with no key. `finality`: it has
    /// registered a finality key.
    #[bit(0)]
    CandidateSet {
        account: AccountNumber,
        endpoint: BoundedString<MAX_ENDPOINT>,
        keyService: AccountNumber,
        keyId: [u8; 32],
        proven: bool,
        finality: bool,
    },
    /// `account` is no candidate any more.
    #[bit(1)]
    CandidateGone { account: AccountNumber },
    /// Decision `id` was opened by `proposer`, whose yes it has. Times
    /// are block times, in seconds: it is open until `expires`.
    #[bit(2)]
    Proposed {
        id: u32,
        change: Change,
        proposer: AccountNumber,
        proposed: u32,
        expires: u32,
    },
    /// `voter`'s vote on decision `id` is now `vote` ([`YES`], [`NO`],
    /// or [`NONE`]: taken back).
    #[bit(3)]
    Voted {
        id: u32,
        voter: AccountNumber,
        vote: u8,
    },
    /// Decision `id` ended as `outcome` ([`APPLIED`] ... [`VOID`]) in
    /// block `block`, at time `at`, and is erased. `yes`, `no`: the
    /// votes of the producers in force then, as counts. An applied
    /// change of the producers is pending from `block`.
    #[bit(4)]
    Decided {
        id: u32,
        change: Change,
        outcome: u8,
        yes: u8,
        no: u8,
        block: u32,
        at: u32,
    },
}

#[cfg(test)]
mod tests {
    use super::*;
    use psibase::{account, UiEvents};

    fn largest_set() -> Change {
        Change::Set {
            bft: true,
            producers: BoundedList((0..MAX_SET as u64).map(AccountNumber::new).collect()),
        }
    }

    #[test]
    fn a_key_is_the_kind_and_its_subject() {
        let alice = account!("alice");
        assert_eq!(Change::Admit(alice).key(), (0, alice.value));
        assert_eq!(Change::Remove(alice).key(), (1, alice.value));
        assert_eq!(Change::MaxProducers(21).key(), (3, 21));
        assert_eq!(Change::SnapshotInterval(3_600).key(), (4, 3_600));
        // A set: its names, their order and its form all tell two apart.
        let set = |bft, names: &[AccountNumber]| Change::Set {
            bft,
            producers: BoundedList(names.to_vec()),
        };
        let bob = account!("bob");
        let one = set(false, &[alice, bob]);
        assert_eq!(one.key().0, 2);
        assert_eq!(one.key(), set(false, &[alice, bob]).key());
        assert_ne!(one.key(), set(false, &[bob, alice]).key());
        assert_ne!(one.key(), set(true, &[alice, bob]).key());
        assert_ne!(one.key(), set(false, &[alice]).key());
    }

    #[test]
    fn a_change_is_its_number_and_packs_back() {
        for (number, change) in [
            Change::Admit(account!("alice")),
            Change::Remove(account!("alice")),
            largest_set(),
            Change::MaxProducers(128),
            Change::SnapshotInterval(u32::MAX),
        ]
        .into_iter()
        .enumerate()
        {
            let packed = psio::to_pssz(&change);
            assert_eq!(packed[0], number as u8, "{change:?}");
            assert_eq!(change.kind(), number as u8);
            assert_eq!(psio::from_pssz::<Change>(&packed).unwrap(), change);
        }
        // A set of more names than a set may have is not a change.
        let over = psio::to_pssz(&Change::Set {
            bft: false,
            producers: BoundedList(vec![AccountNumber::new(1); MAX_SET + 1]),
        });
        assert!(psio::from_pssz::<Change>(&over).is_err());
    }

    #[test]
    fn the_largest_events_are_within_their_declared_bounds() {
        assert!(psio::to_pssz(&largest_set()).len() <= MAX_CHANGE_DATA);
        let proposed = ProducersUi::Proposed {
            id: u32::MAX,
            change: largest_set(),
            proposer: account!("alice"),
            proposed: u32::MAX,
            expires: u32::MAX,
        };
        assert!(proposed.into_data().len() <= MAX_DECISION_DATA);
        let decided = ProducersUi::Decided {
            id: u32::MAX,
            change: largest_set(),
            outcome: VOID,
            yes: 128,
            no: 128,
            block: u32::MAX,
            at: u32::MAX,
        };
        assert!(decided.into_data().len() <= MAX_DECISION_DATA);
        let candidate = ProducersUi::CandidateSet {
            account: account!("alice"),
            endpoint: BoundedString("x".repeat(MAX_ENDPOINT)),
            keyService: account!("verify-k1"),
            keyId: [0xff; 32],
            proven: true,
            finality: true,
        };
        assert!(candidate.into_data().len() <= MAX_CANDIDATE_DATA);
    }

    #[test]
    fn an_event_is_its_bit_and_decodes_back() {
        let events = [
            ProducersUi::CandidateSet {
                account: account!("alice"),
                endpoint: BoundedString("https://alice.example".into()),
                keyService: account!("verify-k1"),
                keyId: [7; 32],
                proven: true,
                finality: false,
            },
            ProducersUi::CandidateGone {
                account: account!("alice"),
            },
            ProducersUi::Proposed {
                id: 7,
                change: Change::Admit(account!("alice")),
                proposer: account!("bob"),
                proposed: 100,
                expires: 604_900,
            },
            ProducersUi::Voted {
                id: 7,
                voter: account!("bob"),
                vote: NO,
            },
            ProducersUi::Decided {
                id: 7,
                change: Change::Admit(account!("alice")),
                outcome: APPLIED,
                yes: 2,
                no: 1,
                block: 40,
                at: 130,
            },
        ];
        assert_eq!(ProducersUi::MASK, 0b11111);
        for (bit, event) in events.into_iter().enumerate() {
            assert_eq!(event.ui_event_bit(), bit as u8);
            let data = event.clone().into_data();
            assert_eq!(ProducersUi::decode(1 << bit, &data), Some(event));
        }
    }
}
