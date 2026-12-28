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
/// votes, what an account says of its node with the bounds of its
/// texts, and a release with its bounds are declared once, with the
/// service's interface (`propose`, `vote`, `setCard` and `nameRelease`
/// take them), and are the same here.
pub use psibase::services::producers::{
    AccountRelease, Card, Change, CodeOf, Release, MAX_CODE_FILES, MAX_CODE_NAME, MAX_CONTACT,
    MAX_ENDPOINT, MAX_LABEL, MAX_OPERATOR, MAX_RELEASE_ACCOUNTS, MAX_SET, MAX_SITE, NO, NONE, YES,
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
/// the node's own bounds. The largest upgrade nests 8 calls where it
/// was measured (the service's test of it), so it is made at the least
/// with none to spare.
pub const CALL_DEPTH: (u32, u32) = (ConfigRow::CALL_DEPTH_FLOOR, ConfigRow::CALL_DEPTH_CEILING);
/// The services one transaction calls ([`Change::MaxServices`]): the
/// node's own bounds. (While services are called in every transaction
/// Transact asks for more than the least, and says so itself.) The
/// largest upgrade called 13 where it was measured.
pub const SERVICES: (u32, u32) = (
    ConfigRow::SERVICES_PER_TRANSACTION_FLOOR,
    ConfigRow::SERVICES_PER_TRANSACTION_CEILING,
);
/// The least UI events of a block ([`Change::MaxUiEvents`]). A block
/// that takes fewer than one transaction emits has no room for that
/// transaction, ever. The largest upgrade (32 accounts, four code files
/// each, an older folder taken out of every account's files) emitted
/// 291 where it was measured: of each account four said by the file
/// store and five by SetCode, and three of this service. This is the
/// next power of two over twice that; the service's test of the
/// largest upgrade runs with the limit at this value and holds it to
/// twice what that upgrade emits.
pub const MIN_UI_EVENTS: u32 = 1_024;
/// The most events of a block, UI and history together (the node's
/// bound): the most UI events a decision may set is this less the
/// history events the chain allows when the decision is counted.
pub const MAX_EVENTS: u32 = 1 << 20;

/// The least and the most UI events a decision may set
/// ([`Change::MaxUiEvents`]) while the chain allows `history` history
/// events: what the service holds a proposal to, and what a reader
/// shows.
pub fn ui_event_bounds(history: u32) -> (u32, u32) {
    (MIN_UI_EVENTS, MAX_EVENTS.saturating_sub(history))
}

/// The least and the most of the most producers a set may name
/// ([`Change::MaxProducers`]) while `in_force` producers are in force:
/// what the service holds a proposal to, and what a reader shows.
pub fn max_producers_bounds(in_force: usize) -> (u32, u32) {
    (in_force as u32, MAX_SET as u32)
}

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
/// How many results the service keeps: the last this many decisions that
/// ended, by their numbers. One more ends, and the lowest number goes.
/// A reader that keeps the results by the service's events keeps as many.
pub const MAX_RESULTS: usize = 32;
/// The most decisions open at a time.
pub const MAX_OPEN: usize = 32;
/// The most releases named at a time.
pub const MAX_NAMED: usize = 8;
/// The most candidates one page of the query service answers, and how
/// many it answers where a query names no number.
pub const MAX_PAGE: u32 = 100;

/// How many upgrades the service keeps the way back from: the last this
/// many that were made (a going back is one), by their numbers. One more
/// is made, and the lowest number goes. Counted by the upgrades
/// themselves and by nothing else: a decision that ends takes none out.
/// So the ninth upgrade made after one takes that one's way back: to go
/// back from it is refused from then on ("no upgrade of this number is
/// kept"), and its accounts stay with what they run.
pub const MAX_UPGRADES: usize = 8;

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
/// The most bytes of the data of `CandidateSet`: the address, and 96 for
/// the members beside it (two hashes of 32 bytes among them).
pub const MAX_CANDIDATE_DATA: usize = 96 + MAX_ENDPOINT;
const _: () = assert!(MAX_DECISION_DATA <= MAX_EVENT_DATA);
const _: () = assert!(MAX_CANDIDATE_DATA <= MAX_EVENT_DATA);

/// The most bytes of the data of `CardSet`: the card's four texts, and
/// 48 for what stands beside them.
pub const MAX_CARD_DATA: usize = 48 + MAX_ENDPOINT + MAX_OPERATOR + MAX_SITE + MAX_CONTACT;
const _: () = assert!(MAX_CARD_DATA <= MAX_EVENT_DATA);

/// The most bytes of a packed [`Release`]: for each of its accounts
/// 72 and its code files, each its name and 48; and 128 for what stands
/// before the accounts. A test holds the packing of the largest to it.
/// A release is not carried by an event (it would not fit one): its
/// events carry its id, and a reader asks for the rest.
pub const MAX_RELEASE_DATA: usize =
    128 + MAX_RELEASE_ACCOUNTS * (72 + MAX_CODE_FILES * (48 + MAX_CODE_NAME));
/// The largest release is named in a block of the least size a decision
/// may set, with as much room again.
const _: () = assert!(2 * MAX_RELEASE_DATA <= BLOCK_SIZE.0 as usize);
/// The most bytes of the data of `ReleaseNamed`: the label, and 64 for
/// the members beside it.
pub const MAX_NAMED_DATA: usize = 64 + MAX_LABEL;
const _: () = assert!(MAX_NAMED_DATA <= MAX_EVENT_DATA);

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
/// the results, (with `Decided`) every change that was made, a key a
/// producer took and the releases that are named are public, and so is
/// that a decision for a named release is open (`ReleaseHeld`: the
/// release and nothing of the decision). An open decision and its
/// votes go to the producers in force when the event is emitted, and
/// for an `Admit` to the candidate it names.
///
/// "Public" is whoever the node lets subscribe. A node whose identity
/// gate is off (its admin switched it off, or it is a test node:
/// `identityGate`, packages/local/XHttp/src/XHttp.cpp) lets a socket
/// with no account subscribe (`mayRead`,
/// packages/local/XEvents/src/XEvents.cpp), and a public event goes
/// to every filter of its service, whoever the filter's user is
/// (`wants`, rust/node/psinode-native/src/ui_events.rs). So such a
/// node sends the public events to anybody who reaches it, while the
/// query service answers no signed-out asker on any node. That is
/// meant: such a node serves everybody.
///
/// NOT TOLD: the moment a decided set takes over. That is the node's
/// act, at the first block after block `Decided::block` is final; no
/// action of the service runs then.
#[psibase::ui_events]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProducersUi {
    /// `account` is a candidate with this registration, whole: new, or
    /// changed. `keyVerifier`: the code that checks the key, by the 32
    /// bytes of its hash, as the key's claim holds them (a claim's
    /// member `verifier`). `keyId`: the SHA-256 of its packed claim (the
    /// key is not carried: a key may be larger than an event).
    /// `keyVerifier` is 32 zero bytes and `proven` false for a candidate
    /// with no key. `finality`: it has registered a finality key.
    ///
    /// WHAT IS SAID OF A KEY IS A FUNCTION OF ITS CLAIM ALONE. No
    /// account is said for the code: under which account the chain's
    /// record lists a hash changes with the record, and a reader that
    /// held an account from this event could differ from the service's
    /// answer at a later block. Whoever wants a name for the code asks
    /// the record when it draws (the query service's `codeAccount`).
    #[bit(0)]
    CandidateSet {
        account: AccountNumber,
        endpoint: BoundedString<MAX_ENDPOINT>,
        keyVerifier: [u8; 32],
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
    /// block. `keyVerifier`, `keyId`: of the key taken, as in
    /// `CandidateSet`.
    #[bit(5)]
    KeyTaken {
        account: AccountNumber,
        keyVerifier: [u8; 32],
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
    /// A release was named (`nameRelease`) by `by`, at block time
    /// `named`, and can be decided. `id`: its id ([`Release::id`]);
    /// `label`: what its publisher calls it. What it says of each
    /// account is asked for by its id.
    #[bit(8)]
    ReleaseNamed {
        id: [u8; 32],
        label: BoundedString<MAX_LABEL>,
        by: AccountNumber,
        named: u32,
    },
    /// The named release `id` is erased: the decision for it ended, or
    /// it was named a week with none.
    #[bit(9)]
    ReleaseGone { id: [u8; 32] },
    /// A decision for the named release `id` is open: the release is
    /// not past its time while that is, and goes when the decision ends
    /// (`ReleaseGone`). Said to anybody, since anybody reads how long a
    /// release stays named; it says nothing of the decision (its
    /// number, who opened it, its votes are the producers').
    #[bit(10)]
    ReleaseHeld { id: [u8; 32] },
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
            keyVerifier: [0xff; 32],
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
        let named = ProducersUi::ReleaseNamed {
            id: [0xff; 32],
            label: BoundedString("x".repeat(MAX_LABEL)),
            by: account!("alice"),
            named: u32::MAX,
        };
        assert!(named.into_data().len() <= MAX_NAMED_DATA);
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
                keyVerifier: [9; 32],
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
                keyVerifier: [8; 32],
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
            ProducersUi::ReleaseNamed {
                id: [5; 32],
                label: BoundedString("0.30.1".into()),
                by: account!("bob"),
                named: 100,
            },
            ProducersUi::ReleaseGone { id: [5; 32] },
            ProducersUi::ReleaseHeld { id: [5; 32] },
        ];
        assert_eq!(ProducersUi::MASK, 0b111_1111_1111);
        for (bit, event) in events.into_iter().enumerate() {
            assert_eq!(event.ui_event_bit(), bit as u8);
            let data = event.clone().into_data();
            assert_eq!(ProducersUi::decode(1 << bit, &data), Some(event));
        }
    }

    fn code(sub: u8, name: &str) -> CodeOf {
        CodeOf {
            sub,
            name: BoundedString(name.into()),
            hash: [sub ^ 0x5a; 32],
        }
    }

    fn of(account: AccountNumber, code: Vec<CodeOf>) -> AccountRelease {
        AccountRelease {
            account,
            folder: [0x11; 32],
            code: BoundedList(code),
        }
    }

    /// A release of three accounts, in the order of their numbers: one
    /// with a service and a query service, one with a service, one
    /// with pages alone.
    fn a_release() -> Release {
        let mut accounts = vec![
            of(
                account!("accounts"),
                vec![
                    code(0, "server/accounts.wasm"),
                    code(1, "server/accounts-query.wasm"),
                ],
            ),
            of(account!("tokens"), vec![code(0, "server/tokens.wasm")]),
            of(account!("homepage"), vec![]),
        ];
        accounts.sort_by_key(|of| of.account.value);
        Release {
            folder: [0x22; 32],
            label: BoundedString("0.30.1".into()),
            node: Some([0, 30, 1]),
            accounts: BoundedList(accounts),
        }
    }

    /// The release of the most accounts, each with the most code files
    /// of the longest names. (Held to its lengths alone: no folder has
    /// code files of such names.)
    fn largest_release() -> Release {
        let files = || {
            (0..MAX_CODE_FILES as u8)
                .map(|sub| code(sub, &"x".repeat(MAX_CODE_NAME)))
                .collect()
        };
        Release {
            folder: [0xff; 32],
            label: BoundedString("x".repeat(MAX_LABEL)),
            node: Some([u16::MAX; 3]),
            accounts: BoundedList(
                (1..=MAX_RELEASE_ACCOUNTS as u64)
                    .map(|number| of(AccountNumber::new(number << 8), files()))
                    .collect(),
            ),
        }
    }

    /// A RELEASE IS HELD TO ITS FORM by the one function the service and
    /// whoever builds a release both ask, and to its lengths by its
    /// types. Its accounts stand in the order of their numbers, each
    /// once, so the same release is the same bytes whoever writes it;
    /// each is a primary account; of an account's code each file is for
    /// another of its accounts and names its hash. A FILE'S NAME DOES NOT
    /// SAY WHOSE CODE IT IS: the release says that beside it, as the
    /// folder's own statement does, and the name is where the file is.
    ///
    /// Fault it catches: accounts taken in any order (two producers
    /// that name the same release get two ids, and vote on two
    /// decisions).
    #[test]
    fn a_release_is_held_to_its_form() {
        const ORDER: &str = "a release names its accounts in the order of their numbers, each once";
        assert_eq!(a_release().refused(), None);
        let with = |change: &dyn Fn(&mut Release)| {
            let mut release = a_release();
            change(&mut release);
            release.refused()
        };
        assert_eq!(
            with(&|release| release.accounts.0.clear()),
            Some("a release names at least one account")
        );
        assert_eq!(with(&|release| release.accounts.0.reverse()), Some(ORDER));
        assert_eq!(
            with(&|release| {
                let again = release.accounts.0[1].clone();
                release.accounts.0.insert(1, again)
            }),
            Some(ORDER)
        );
        assert_eq!(
            with(&|release| {
                let last = release.accounts.0.last_mut().unwrap();
                last.account = last.account.with_subaccount(psibase::Subaccount(1))
            }),
            Some("a release names primary accounts")
        );
        // The code of an account: whichever of the three has some.
        let coded = |release: &mut Release, change: &dyn Fn(&mut Vec<CodeOf>)| {
            let of = release.accounts.0.iter_mut();
            change(&mut of.max_by_key(|of| of.code.0.len()).unwrap().code.0)
        };
        assert_eq!(
            with(&|release| coded(release, &|files| files[1].sub = 0)),
            Some("an account is given one code file")
        );
        // (a code file named for another project, whichever account's
        // code the release says it is, and one named for no project)
        for name in ["server/tokens-rs.wasm", "server/service.wasm"] {
            assert_eq!(
                with(&|release| coded(release, &|files| files[0].name.0 = name.into())),
                None,
                "{name}"
            );
        }
        assert_eq!(
            with(&|release| coded(release, &|files| files[0].hash = [0; 32])),
            Some("a code file names its hash")
        );
        // An index service and a validator are code of the account too.
        assert_eq!(
            with(&|release| coded(release, &|files| {
                files.push(code(2, "server/accounts-index1.wasm"));
                files.push(code(255, "server/accounts-validate.wasm"))
            })),
            None
        );

        // ITS LENGTHS, by its types: one over any of them is no release.
        let whole = largest_release();
        let packed = psio::to_pssz(&whole);
        assert!(packed.len() <= MAX_RELEASE_DATA, "{}", packed.len());
        assert_eq!(psio::from_pssz::<Release>(&packed).unwrap(), whole);
        let over = |change: &dyn Fn(&mut Release)| {
            let mut release = largest_release();
            change(&mut release);
            psio::from_pssz::<Release>(&psio::to_pssz(&release)).is_err()
        };
        assert!(over(&|release| release.label.0.push('x')));
        assert!(over(&|release| {
            let one_more = release.accounts.0[0].clone();
            release.accounts.0.push(one_more)
        }));
        assert!(over(&|release| {
            let files = &mut release.accounts.0[0].code.0;
            let one_more = files[0].clone();
            files.push(one_more)
        }));
        assert!(over(&|release| release.accounts.0[0].code.0[0]
            .name
            .0
            .push('x')));
    }

    /// THE ID OF A RELEASE IS THE SHA-256 OF ITS PACKING: a vote for a
    /// release is for exactly those bytes, every one of them.
    ///
    /// Fault it catches: an id of the label alone (a release of other
    /// code under the same label is voted in on the votes of the first).
    #[test]
    fn the_id_of_a_release_is_of_all_it_says() {
        let release = a_release();
        assert_eq!(release.id(), psibase::sha256(&psio::to_pssz(&release)));
        let other = |change: &dyn Fn(&mut Release)| {
            let mut other = a_release();
            change(&mut other);
            other.id()
        };
        let ids = [
            release.id(),
            other(&|release| release.label.0.push('a')),
            other(&|release| release.folder[31] ^= 1),
            other(&|release| release.node = None),
            other(&|release| release.accounts.0[0].folder[0] ^= 1),
            other(&|release| {
                let of = release.accounts.0.iter_mut();
                of.max_by_key(|of| of.code.0.len()).unwrap().code.0[1].hash[31] ^= 1
            }),
            other(&|release| {
                release.accounts.0.pop();
            }),
        ];
        for (at, id) in ids.iter().enumerate() {
            assert!(!ids[..at].contains(id), "{at}");
        }
    }

    /// THE BYTES OF A PROPOSAL OF AN UPGRADE, as a sender in any
    /// language packs the one argument of `propose`: the kind, and the
    /// 32 bytes of the release's id behind their count. (The count is
    /// one byte wide: an upgrade has no member of a length of its own.)
    #[test]
    fn a_proposal_of_an_upgrade_is_these_bytes() {
        let release: [u8; 32] = core::array::from_fn(|at| at as u8 + 1);
        let mut expected: Vec<u8> = vec![
            2, 0, // of the arguments, two bytes are fixed:
            2, 0,  //   where the change begins
            5,  // the kind: an upgrade
            32, // of an upgrade, 32 bytes are fixed: the id
        ];
        expected.extend_from_slice(&release);
        assert_eq!(psio::to_pssz(&(Change::Upgrade { release },)), expected);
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
