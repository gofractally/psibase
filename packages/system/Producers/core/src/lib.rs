//! What the `producers` service and its readers (its query service, its
//! client plugin) all say: the kinds of change the producers decide, how
//! a decision ends, a vote, and the service's UI events. Declarations
//! only: the service emits a value, a reader decodes the same value, and
//! what each does with it is its own code.
//!
//! Deployed readers know a change by its alternative's number and an
//! event by its bit and its record: none is ever changed or used again.
#![allow(non_snake_case)]

use psibase::{AccountNumber, ConfigRow};
use psio::pssz::{BoundedString, Deferred, Nested};

/// The kinds of change, the most producers a set names, the three
/// votes, and what an account says of its node with the bounds of its
/// texts are declared once, with the service's interface (`propose`,
/// `vote` and `setCard` take them), and are the same here.
pub use psibase::services::producers::{
    Card, Change, MAX_CONTACT, MAX_ENDPOINT, MAX_OPERATOR, MAX_SET, MAX_SITE, NO, NONE, YES,
};

/// A producer takes a key of its own (`takeKey`) at most once in this
/// many seconds: a day.
pub const OWN_KEY_INTERVAL: u32 = 86_400;
/// The most bytes of the data of one UI event (the node's limit).
pub const MAX_EVENT_DATA: usize = 2048;

/// THE LIMITS OF THE CHAIN THE PRODUCERS DECIDE have each a least and a
/// most a decision may set, both allowed. The service holds a value to
/// them when it is proposed and again when its votes are counted, so no
/// decision is open for a value the chain could not go on with; a
/// reader shows them from here and keeps no copy.
///
/// The bytes of a block ([`Change::MaxBlockSize`]). The node itself
/// takes 1,024 and up; in less than this the larger transactions the
/// producers send do not fit.
pub const BLOCK_SIZE: (u32, u32) = (65_536, 8 << 20);
/// How deep one service calls into another ([`Change::MaxCallDepth`]):
/// the node's own bounds.
pub const CALL_DEPTH: (u32, u32) = (ConfigRow::CALL_DEPTH_FLOOR, ConfigRow::CALL_DEPTH_CEILING);
/// The services one transaction calls ([`Change::MaxServices`]): the
/// node's own bounds. (While services are called in every transaction
/// Transact asks for more than the least, and says so itself.)
pub const SERVICES: (u32, u32) = (
    ConfigRow::SERVICES_PER_TRANSACTION_FLOOR,
    ConfigRow::SERVICES_PER_TRANSACTION_CEILING,
);
/// The least UI events of a block ([`Change::MaxUiEvents`]).
pub const MIN_UI_EVENTS: u32 = 256;
/// The most events of a block, UI and history together (the node's
/// bound): the most UI events a decision may set is this less the
/// history events the chain allows when the decision is counted.
pub const MAX_EVENTS: u32 = 1 << 20;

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

/// The most bytes of a packed [`Change`]: `Set` with [`MAX_SET`] names of
/// 8 bytes, and 16 for what stands before them (the alternative's number
/// and length, the form, the list's offset). A test holds the packing of
/// the largest to it.
pub const MAX_CHANGE_DATA: usize = 16 + 8 * MAX_SET;
/// The most bytes of the data of an event that carries a change
/// (`Proposed`, `Decided`): the change, and 32 for the members beside it.
pub const MAX_DECISION_DATA: usize = 32 + MAX_CHANGE_DATA;

/// THE CHANGE AS AN EVENT CARRIES IT: the bytes of the packed
/// [`Change`], which the reader of the event does not look into. The
/// kinds of change grow, and a reader is built with those of its day:
/// of an event whose `kind` it does not have it still reads every other
/// member, and shows the decision by its number as a change it does not
/// know. `decode()` gives the change, or says the bytes are none this
/// reader has.
pub type ChangeBytes = Nested<Change, Deferred>;

/// `change` as an event carries it.
pub fn change_bytes(change: &Change) -> ChangeBytes {
    Nested::new(change).expect("a change the service took is packed")
}
/// The most bytes of the data of `CandidateSet`: the address, and 64 for
/// the members beside it.
pub const MAX_CANDIDATE_DATA: usize = 64 + MAX_ENDPOINT;
const _: () = assert!(MAX_DECISION_DATA <= MAX_EVENT_DATA);
const _: () = assert!(MAX_CANDIDATE_DATA <= MAX_EVENT_DATA);

/// The most bytes of the data of `CardSet`: the card's four texts, and
/// 48 for what stands beside them.
pub const MAX_CARD_DATA: usize = 48 + MAX_ENDPOINT + MAX_OPERATOR + MAX_SITE + MAX_CONTACT;
const _: () = assert!(MAX_CARD_DATA <= MAX_EVENT_DATA);

/// The 32 signs a key is shown in: the digits, and the capital letters
/// without I, L, O and U, which read as another sign.
const SIGNS: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";

/// HOW A KEY IS SHOWN to a person: twelve signs, never hex. `id` is the
/// key's id (the SHA-256 of its packed claim, as the events and the
/// queries give it); its first 60 bits are written five bits a sign,
/// the most significant first. Enough to tell two keys apart by eye
/// and to read one to another operator; it is no key and no id, and
/// nothing is looked up by it.
pub fn fingerprint(id: &[u8; 32]) -> [u8; 12] {
    let first = u64::from_be_bytes(id[..8].try_into().unwrap());
    core::array::from_fn(|at| SIGNS[(first >> (59 - 5 * at) & 31) as usize])
}

/// [`fingerprint`] as it is written: three groups of four.
pub fn fingerprint_text(id: &[u8; 32]) -> String {
    let signs = fingerprint(id);
    let group = |at: usize| core::str::from_utf8(&signs[at..at + 4]).unwrap();
    format!("{}-{}-{}", group(0), group(4), group(8))
}

/// THE SERVICE'S UI EVENTS. Each is an operation a reader applies to
/// what it holds; none is sent for an action that changed nothing.
///
/// Who is sent which: the candidates and what each says of its node,
/// the results, (with `Decided`) every change that was made and a key
/// a producer took are public. An
/// open decision and its votes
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
    /// Decision `id` was opened by `proposer`, whose yes it has. `kind`
    /// is the number of the change's kind ([`Change::kind`]) and
    /// `change` the change ([`ChangeBytes`]). Times are block times, in
    /// seconds: it is open until `expires`.
    #[bit(2)]
    Proposed {
        id: u32,
        kind: u8,
        change: ChangeBytes,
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
    /// change of the producers is pending from `block`. `kind` and
    /// `change`: as in `Proposed`.
    #[bit(4)]
    Decided {
        id: u32,
        kind: u8,
        change: ChangeBytes,
        outcome: u8,
        yes: u8,
        no: u8,
        block: u32,
        at: u32,
    },
    /// `account`, a producer in force, took the key it has registered
    /// in place of its key in force, alone (`takeKey`), in block
    /// `block`: the set with that key in its seat is pending from that
    /// block. `keyService`, `keyId`: of the key taken, as in
    /// `CandidateSet`.
    #[bit(5)]
    KeyTaken {
        account: AccountNumber,
        keyService: AccountNumber,
        keyId: [u8; 32],
        block: u32,
    },
    /// `account` says this of its node ([`Card`]), whole: new, or
    /// changed.
    #[bit(6)]
    CardSet { account: AccountNumber, card: Card },
    /// `account` says nothing of its node any more.
    #[bit(7)]
    CardGone { account: AccountNumber },
}

#[cfg(test)]
mod tests {
    use super::*;
    use psibase::{account, UiEvents};
    use psio::pssz::{BoundedList, Nested};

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
        // A release: the first 8 bytes of its id, least significant
        // first, and nothing of the rest.
        let mut release = [0xff; 32];
        release[..8].copy_from_slice(&[1, 2, 3, 4, 5, 6, 7, 8]);
        assert_eq!(
            Change::Upgrade { release }.key(),
            (5, 0x0807_0605_0403_0201)
        );
        assert_eq!(Change::GoBack(9).key(), (6, 9));
        assert_eq!(Change::MaxBlockSize(1 << 20).key(), (7, 1 << 20));
        assert_eq!(Change::MaxCallDepth(12).key(), (8, 12));
        assert_eq!(Change::MaxServices(48).key(), (9, 48));
        assert_eq!(Change::MaxUiEvents(4_096).key(), (10, 4_096));
        assert_eq!(Change::Freeze(alice).key(), (11, alice.value));
        assert_eq!(Change::Unfreeze(alice).key(), (12, alice.value));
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
            Change::Upgrade {
                release: [0xff; 32],
            },
            Change::GoBack(u32::MAX),
            Change::MaxBlockSize(u32::MAX),
            Change::MaxCallDepth(u32::MAX),
            Change::MaxServices(u32::MAX),
            Change::MaxUiEvents(u32::MAX),
            Change::Freeze(account!("alice")),
            Change::Unfreeze(account!("alice")),
        ]
        .into_iter()
        .enumerate()
        {
            let packed = psio::to_pssz(&change);
            assert_eq!(packed[0], number as u8, "{change:?}");
            assert_eq!(change.kind(), number as u8);
            assert_eq!(psio::from_pssz::<Change>(&packed).unwrap(), change);
            // (an event carries any of them: the set is the largest)
            assert!(packed.len() <= MAX_CHANGE_DATA, "{change:?}");
        }
        // A set of more names than a set may have is not a change.
        let over = psio::to_pssz(&Change::Set {
            bft: false,
            producers: BoundedList(vec![AccountNumber::new(1); MAX_SET + 1]),
        });
        assert!(psio::from_pssz::<Change>(&over).is_err());
    }

    /// THE BYTES OF A PROPOSAL OF A SET, as a sender in any language
    /// packs the one argument of `propose`. A sender that has no
    /// declaration of [`Change`] makes these bytes by a declaration of
    /// its own (the C++ tester's `DefaultTestChain::setProducers` does,
    /// until C++ declares the producers' decisions): for this set they
    /// are these. Headers and offsets are two bytes wide because a set
    /// names `MAX_SET` accounts at most; with no bound they would be
    /// four.
    #[test]
    fn a_proposal_of_a_set_is_these_bytes() {
        let names = [
            account!("dana"),
            account!("elena"),
            account!("frank"),
            account!("gary"),
        ];
        let set = Change::Set {
            bft: true,
            producers: BoundedList(names.to_vec()),
        };
        let mut expected: Vec<u8> = vec![
            2, 0, // of the arguments, two bytes are fixed:
            2, 0, //   where the change begins
            2, // the kind: the whole set
            3, 0, // of a set, three bytes are fixed:
            1, //   BFT
            3, 0, //   where the names begin
        ];
        for name in names {
            expected.extend_from_slice(&name.value.to_le_bytes());
        }
        assert_eq!(psio::to_pssz(&(set,)), expected);
        // (and an action that takes no argument, `takeKey`, is sent one
        // byte: of no arguments, no bytes are fixed)
        assert_eq!(psio::to_pssz(&()), vec![0]);
    }

    #[test]
    fn the_largest_events_are_within_their_declared_bounds() {
        assert!(psio::to_pssz(&largest_set()).len() <= MAX_CHANGE_DATA);
        let proposed = ProducersUi::Proposed {
            id: u32::MAX,
            kind: u8::MAX,
            change: Nested::new(&largest_set()).unwrap(),
            proposer: account!("alice"),
            proposed: u32::MAX,
            expires: u32::MAX,
        };
        assert!(proposed.into_data().len() <= MAX_DECISION_DATA);
        let decided = ProducersUi::Decided {
            id: u32::MAX,
            kind: u8::MAX,
            change: Nested::new(&largest_set()).unwrap(),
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
        let card = ProducersUi::CardSet {
            account: account!("alice"),
            card: largest_card(),
        };
        assert!(card.into_data().len() <= MAX_CARD_DATA);
    }

    fn largest_card() -> Card {
        Card {
            peer: BoundedString("x".repeat(MAX_ENDPOINT)),
            operator: BoundedString("x".repeat(MAX_OPERATOR)),
            country: *b"ZZ",
            site: BoundedString("x".repeat(MAX_SITE)),
            contact: BoundedString("x".repeat(MAX_CONTACT)),
            software: [u16::MAX; 3],
        }
    }

    /// WHAT OF A CARD IS HELD: its lengths (by its types, when it is
    /// unpacked) and the form of the country, by the one function the
    /// service and a page's form both ask. Nothing else: a card is what
    /// its account says.
    #[test]
    fn a_card_is_held_to_its_form_and_nothing_else() {
        let said = |country: [u8; 2]| Card {
            country,
            ..Card::default()
        };
        assert_eq!(largest_card().refused(), None);
        assert_eq!(Card::default().refused(), None);
        assert_eq!(said(*b"DE").refused(), None);
        for country in [*b"de", *b"D\0", *b"\0E", *b"D1", [0xc3, 0x84]] {
            assert_eq!(
                said(country).refused(),
                Some("a country is two capital letters"),
                "{country:?}"
            );
        }
        // The card that says nothing is the one with nothing in it.
        assert!(Card::default().says_nothing());
        assert!(!said(*b"DE").says_nothing());
        let mut software = Card::default();
        software.software = [0, 0, 1];
        assert!(!software.says_nothing());
        // A card of a member over its bound is not a card.
        let mut over = largest_card();
        over.operator.0.push('x');
        assert!(psio::from_pssz::<Card>(&psio::to_pssz(&over)).is_err());
        let whole = largest_card();
        assert_eq!(
            psio::from_pssz::<Card>(&psio::to_pssz(&whole)).unwrap(),
            whole
        );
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
                kind: 0,
                change: Nested::new(&Change::Admit(account!("alice"))).unwrap(),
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
                kind: 0,
                change: Nested::new(&Change::Admit(account!("alice"))).unwrap(),
                outcome: APPLIED,
                yes: 2,
                no: 1,
                block: 40,
                at: 130,
            },
            ProducersUi::KeyTaken {
                account: account!("bob"),
                keyService: account!("verify-k1"),
                keyId: [9; 32],
                block: 41,
            },
            ProducersUi::CardSet {
                account: account!("bob"),
                card: Card {
                    operator: BoundedString("Bob's nodes".into()),
                    country: *b"DE",
                    ..Card::default()
                },
            },
            ProducersUi::CardGone {
                account: account!("bob"),
            },
        ];
        assert_eq!(ProducersUi::MASK, 0b11111111);
        for (bit, event) in events.into_iter().enumerate() {
            assert_eq!(event.ui_event_bit(), bit as u8);
            let data = event.clone().into_data();
            assert_eq!(ProducersUi::decode(1 << bit, &data), Some(event));
        }
    }

    /// A KEY IS SHOWN AS TWELVE LETTERS AND DIGITS, never as hex: the
    /// first 60 bits of its id, five bits a sign, the most significant
    /// first, in the 32 signs that leave out the letters read as
    /// another sign (I, L, O, U). Whoever shows a key (a page, the
    /// terminal) shows these, in three groups of four.
    ///
    /// Fault it catches: an alphabet with a look-alike in it (the
    /// usual base 32 has I, L and O: two operators reading a key to
    /// each other compare signs one of them cannot tell apart).
    #[test]
    fn a_key_is_shown_as_twelve_letters_and_digits() {
        let id = |first: [u8; 8]| {
            let mut id = [0xee; 32];
            id[..8].copy_from_slice(&first);
            id
        };
        let shown = |first| String::from_utf8(fingerprint(&id(first)).to_vec()).unwrap();
        // Every sign, in its order: 0 to 31 in three ids.
        assert_eq!(
            shown([0x00, 0x44, 0x32, 0x14, 0xc7, 0x42, 0x54, 0xbf]),
            "0123456789AB"
        );
        assert_eq!(
            shown([0x63, 0x5c, 0xf8, 0x46, 0x53, 0xa5, 0x6d, 0x70]),
            "CDEFGHJKMNPQ"
        );
        assert_eq!(
            shown([0xa5, 0x6d, 0x7c, 0x67, 0x5b, 0xe7, 0x7d, 0xf0]),
            "MNPQRSTVWXYZ"
        );
        assert_eq!(shown([0; 8]), "000000000000");
        assert_eq!(shown([0xff; 8]), "ZZZZZZZZZZZZ");
        // 60 bits and no more: the low half of the eighth byte, and
        // every byte after it, is not shown.
        assert_eq!(shown([0, 0, 0, 0, 0, 0, 0, 0x0f]), "000000000000");
        assert_eq!(shown([0, 0, 0, 0, 0, 0, 0, 0x10]), "000000000001");
        // The id of the key that is no key (the empty claim's).
        let none = psibase::sha256(&psio::to_pssz(&psibase::Claim::default()));
        assert_eq!(fingerprint(&none).len(), 12);
        // In groups, as it is shown.
        assert_eq!(
            fingerprint_text(&id([0x00, 0x44, 0x32, 0x14, 0xc7, 0x42, 0x54, 0xbf])),
            "0123-4567-89AB"
        );
    }

    /// A READER READS AN EVENT OF A KIND ADDED AFTER IT WAS BUILT. The two
    /// events that carry a change carry the kind's number beside it and
    /// the change as bytes of its own, which the reader of the event does
    /// not look into: of a kind it does not have it still reads the
    /// decision's number, the kind's number and every other member, and
    /// finds only the change itself unreadable. Of a kind it has, the
    /// bytes are the change, whole.
    ///
    /// Fault it catches: the change unpacked when the event is read (one
    /// new kind, and every reader built before it loses the whole event:
    /// a page drops a decision it could have shown by its number).
    #[test]
    fn an_event_of_a_kind_not_known_here_is_still_read() {
        // The kinds as a later service has them: those of today, and
        // one more.
        #[allow(dead_code)]
        #[derive(psio::PsszPack)]
        enum Later {
            Admit(AccountNumber),
            Remove(AccountNumber),
            Set {
                bft: bool,
                producers: BoundedList<AccountNumber, MAX_SET>,
            },
            MaxProducers(u8),
            SnapshotInterval(u32),
            Upgrade {
                release: [u8; 32],
            },
            GoBack(u32),
            MaxBlockSize(u32),
            MaxCallDepth(u32),
            MaxServices(u32),
            MaxUiEvents(u32),
            Freeze(AccountNumber),
            Unfreeze(AccountNumber),
            Rename(AccountNumber),
        }
        // The data of the two events as a service packs them, made here
        // alone: the members in their order, the change a list of bytes.
        #[derive(psio::PsszPack)]
        struct Proposed {
            id: u32,
            kind: u8,
            change: Vec<u8>,
            proposer: AccountNumber,
            proposed: u32,
            expires: u32,
        }
        #[derive(psio::PsszPack)]
        struct Decided {
            id: u32,
            kind: u8,
            change: Vec<u8>,
            outcome: u8,
            yes: u8,
            no: u8,
            block: u32,
            at: u32,
        }
        let (alice, bob) = (account!("alice"), account!("bob"));
        let later = psio::to_pssz(&Later::Rename(alice));
        assert_eq!(later[0], 13);
        assert!(
            psio::from_pssz::<Change>(&later).is_err(),
            "the reader has this kind"
        );

        let data = psio::to_pssz(&Proposed {
            id: 7,
            kind: 13,
            change: later.clone(),
            proposer: bob,
            proposed: 100,
            expires: 604_900,
        });
        let Some(ProducersUi::Proposed {
            id,
            kind,
            change,
            proposer,
            proposed,
            expires,
        }) = ProducersUi::decode(1 << 2, &data)
        else {
            panic!("`Proposed` of a kind not known here is not read")
        };
        assert_eq!(
            (id, kind, proposer, proposed, expires),
            (7, 13, bob, 100, 604_900)
        );
        assert_eq!(change.bytes(), later);
        assert!(change.decode().is_err());

        let data = psio::to_pssz(&Decided {
            id: 7,
            kind: 13,
            change: later.clone(),
            outcome: APPLIED,
            yes: 3,
            no: 1,
            block: 40,
            at: 130,
        });
        let Some(ProducersUi::Decided {
            id,
            kind,
            change,
            outcome,
            yes,
            no,
            block,
            at,
        }) = ProducersUi::decode(1 << 4, &data)
        else {
            panic!("`Decided` of a kind not known here is not read")
        };
        assert_eq!(
            (id, kind, outcome, yes, no, block, at),
            (7, 13, APPLIED, 3, 1, 40, 130)
        );
        assert_eq!(change.bytes(), later);
        assert!(change.decode().is_err());

        // A kind the reader has: the bytes are the change.
        let known = Change::Set {
            bft: true,
            producers: BoundedList(vec![alice, bob]),
        };
        let data = psio::to_pssz(&Proposed {
            id: 8,
            kind: known.kind(),
            change: psio::to_pssz(&known),
            proposer: bob,
            proposed: 100,
            expires: 604_900,
        });
        let Some(ProducersUi::Proposed { kind, change, .. }) = ProducersUi::decode(1 << 2, &data)
        else {
            panic!("`Proposed` is not read")
        };
        assert_eq!(kind, 2);
        assert_eq!(change.decode().unwrap(), known);
    }
}
