//! The view's invariant, and what of the service is not the transfer
//! rule (the rule's own tests are in `rules`).
//!
//! `query(n+1) == apply(query(n), events(n+1))`, for every account and
//! for a reader who is not signed in, over long random sequences of
//! actions, with the events taken through their bytes and through the
//! same audience check a node makes. And at every block the token's
//! invariants (`MemLedger::check`): nothing is made or lost by moving it.

use crate::actions::Action;
use crate::events::{self, Audience, Event};
use crate::ledger::{mine_key, Addr, Ledger, LedgerRead, Slice};
use crate::model::fuzz::{
    handler, likely_action, random_action, Cast, Rng, EXCHANGE_TERMS, FUEL, FUEL_TERMS, SAVINGS,
    TRADING,
};
use crate::model::{MemLedger, OTHER_SERVICE, SERVICE};
use crate::view::{read_token, snapshot, snapshot_first, snapshot_within, Reach, View};
use crate::{flag, kind, orders, terms, Account, Amount, Error, State, Tid};
use crate::{proxy, token_flag};
use core::ops::Bound;
use std::collections::BTreeSet;

const ALICE: Account = 10;
const BOB: Account = 11;
const CAROL: Account = 12;
const DAVE: Account = 13;
const USERS: [Account; 4] = [ALICE, BOB, CAROL, DAVE];
const EXCHANGE: Account = 20;
const VSERVER: Account = 21;
const NOBODY: Account = 99; // does not exist

const CAST: Cast = Cast {
    users: USERS,
    service: SERVICE,
    other: OTHER_SERVICE,
    exchange: EXCHANGE,
    vserver: VSERVER,
    nobody: NOBODY,
    data: &[1, 2, 3],
    icons: [
        crate::model::icon_handle(0),
        crate::model::icon_handle(1),
        crate::model::icon_handle(2),
    ],
};

fn ledger() -> MemLedger {
    let mut l = MemLedger::default();
    l.accounts.extend(USERS);
    l.accounts
        .extend([SERVICE, OTHER_SERVICE, EXCHANGE, VSERVER]);
    l
}

/// A token of `owner`'s with `amount` minted to the owner.
fn token(l: &mut MemLedger, owner: Account, amount: Amount) -> Tid {
    let id = l
        .push(
            owner,
            &Action::Create {
                precision: 4,
                max_issued: 1_000_000,
                flags: 0,
                may_proxy: 0,
            },
        )
        .unwrap()
        .token()
        .unwrap();
    if amount > 0 {
        l.push(
            owner,
            &Action::Mint {
                token: id,
                amount,
                memo: "m".into(),
            },
        )
        .unwrap();
    }
    id
}

/// A ledger with one token of alice's, 1000 minted, and the offers of an
/// exchange and of the resource service.
fn world() -> (MemLedger, Tid) {
    let mut l = ledger();
    let t = token(&mut l, ALICE, 1000);
    for account in [BOB, CAROL, DAVE, EXCHANGE, VSERVER] {
        l.push(account, &Action::Accept { token: t }).unwrap();
    }
    l.push(
        EXCHANGE,
        &Action::SetOffer {
            token: t,
            kind: TRADING,
            terms: Some(EXCHANGE_TERMS),
        },
    )
    .unwrap();
    l.push(
        VSERVER,
        &Action::SetOffer {
            token: t,
            kind: FUEL,
            terms: Some(FUEL_TERMS),
        },
    )
    .unwrap();
    (l, t)
}

fn send(
    l: &mut MemLedger,
    sender: Account,
    token: Tid,
    from: Addr,
    to: Addr,
    amount: Amount,
) -> crate::Result<crate::actions::Done> {
    l.push(
        sender,
        &Action::Transfer {
            token,
            from,
            to,
            amount,
            memo: "memo".into(),
            data: vec![1, 2],
            flags: 0,
            terms: 0,
        },
    )
}

fn own(account: Account) -> Addr {
    Addr::own(account)
}

fn mine_of(emitted: &[(Audience, Event)], reader: Account) -> Vec<Event> {
    emitted
        .iter()
        .filter(|(audience, _)| audience.includes(Some(reader)))
        .map(|(_, e)| e.clone())
        .collect()
}

#[test]
fn a_memo_is_at_most_80_bytes_and_data_at_most_256_of_pjson() {
    let (mut l, t) = world();
    let with = |memo: &str, data: Vec<u8>| Action::Transfer {
        token: t,
        from: own(ALICE),
        to: own(BOB),
        amount: 1,
        memo: memo.into(),
        data,
        flags: 0,
        terms: 0,
    };
    // 80 bytes, which is fewer than 80 characters of this text.
    let text = "é".repeat(40);
    assert_eq!(text.len(), 80);
    l.push(ALICE, &with(&text, Vec::new())).unwrap();
    assert_eq!(
        l.push(ALICE, &with(&"é".repeat(41), Vec::new())),
        Err(Error::MemoTooLong)
    );
    l.push(ALICE, &with("", vec![5; 256])).unwrap();
    assert_eq!(
        l.push(ALICE, &with("", vec![5; 257])),
        Err(Error::DataTooLong)
    );
    // The model's "not pjson" starts with 0xff.
    assert_eq!(l.push(ALICE, &with("", vec![0xff, 1])), Err(Error::BadData));
    l.check(t);
}

/// THE ICON: a handle in a row of its own, the issuer's to set, replace
/// and remove; an event where it changed and none where it did not; 36
/// bytes that are no content id refused.
#[test]
fn an_icon_is_a_content_id_the_issuer_sets_replaces_and_removes() {
    use crate::model::icon_handle;
    let mut l = ledger();
    let t = token(&mut l, ALICE, 0);
    let set = |handle| Action::SetIcon { token: t, handle };
    let events = |l: &mut MemLedger| -> Vec<Event> {
        std::mem::take(&mut l.events)
            .into_iter()
            .map(|(_, event)| event)
            .collect()
    };
    events(&mut l);

    // Only the issuer.
    assert_eq!(l.push(BOB, &set(icon_handle(1))), Err(Error::NotOwner));
    assert_eq!(
        l.push(BOB, &Action::RemoveIcon { token: t }),
        Err(Error::NotOwner)
    );

    // Not a content id: each of the four leading bytes is looked at, and
    // only the two codecs of a file are taken.
    for (place, bad) in [(0, 0), (0, 2), (1, 0x71), (1, 0), (2, 0x13), (3, 0x1f)] {
        let mut handle = icon_handle(1);
        handle[place] = bad;
        assert_eq!(
            l.push(ALICE, &set(handle)),
            Err(Error::NotContentId),
            "byte {place} = {bad:#x}"
        );
    }
    assert_eq!(l.push(ALICE, &set([0; 36])), Err(Error::NotContentId));
    assert_eq!(Error::NotContentId.message(), "not a content id");
    assert_eq!(l.icon(t), None);
    assert!(events(&mut l).is_empty());

    // The first icon; then the same again, which is nothing.
    l.push(ALICE, &set(icon_handle(1))).unwrap();
    assert_eq!(l.icon(t), Some(icon_handle(1)));
    assert_eq!(
        events(&mut l),
        [Event::IconSet {
            token: t,
            handle: icon_handle(1)
        }]
    );
    l.push(ALICE, &set(icon_handle(1))).unwrap();
    assert!(events(&mut l).is_empty());

    // Another in its place (a file of several chunks: the other codec).
    let several = crate::model::several_handle(2);
    l.push(ALICE, &set(several)).unwrap();
    assert_eq!(l.icon(t), Some(several));
    assert_eq!(
        events(&mut l),
        [Event::IconSet {
            token: t,
            handle: several
        }]
    );

    // Taken away; and there is then none to take.
    l.push(ALICE, &Action::RemoveIcon { token: t }).unwrap();
    assert_eq!(l.icon(t), None);
    assert_eq!(events(&mut l), [Event::IconRemoved { token: t }]);
    assert_eq!(
        l.push(ALICE, &Action::RemoveIcon { token: t }),
        Err(Error::NoIcon)
    );
    assert!(events(&mut l).is_empty());

    // THE FILE IS IN THE CONTENT STORE, AND SMALL (`Ledger::file_size`):
    // a handle the store has nothing under is refused, and so is a file
    // of one byte more than an icon may be; one of exactly that many is
    // taken. Each refusal leaves the icon as it was, with no event.
    let absent = icon_handle(9);
    assert_eq!(l.files.get(&absent), None);
    assert_eq!(l.push(ALICE, &set(absent)), Err(Error::IconNotStored));
    let large = icon_handle(8);
    l.files.insert(large, crate::MAX_ICON_BYTES + 1);
    assert_eq!(l.push(ALICE, &set(large)), Err(Error::IconTooLarge));
    assert_eq!(l.icon(t), None);
    assert!(events(&mut l).is_empty());
    l.files.insert(large, crate::MAX_ICON_BYTES);
    l.push(ALICE, &set(large)).unwrap();
    assert_eq!(l.icon(t), Some(large));
    assert_eq!(crate::MAX_ICON_BYTES, 32_768);
    assert_eq!(
        Error::IconNotStored.message(),
        "the icon's file is not in the file store: store it first"
    );
    assert_eq!(
        Error::IconTooLarge.message(),
        "an icon's file is at most 32,768 bytes"
    );
    // The file is asked for where the icon is set: one that leaves the
    // store afterwards is still the token's icon (a reader that finds no
    // image shows none), and setting the same handle again is nothing.
    l.files.remove(&large);
    events(&mut l);
    l.push(ALICE, &set(large)).unwrap();
    assert!(events(&mut l).is_empty());
    assert_eq!(l.icon(t), Some(large));
    // Whoever is not the issuer learns nothing of the store: refused first.
    assert_eq!(l.push(BOB, &set(absent)), Err(Error::NotOwner));
    l.push(ALICE, &Action::RemoveIcon { token: t }).unwrap();
    events(&mut l);

    // The icon is no part of the record a transfer reads.
    l.push(ALICE, &set(icon_handle(2))).unwrap();
    let record = l.token(t);
    l.push(ALICE, &Action::RemoveIcon { token: t }).unwrap();
    assert_eq!(l.token(t), record);
    l.check(t);
}

/// What a test of the display data was told, as events alone.
fn said(l: &mut MemLedger) -> Vec<Event> {
    std::mem::take(&mut l.events)
        .into_iter()
        .map(|(audience, event)| {
            // (Every event of the display data is for everybody.)
            assert_eq!(audience, Audience::Public, "{event:?}");
            event
        })
        .collect()
}

/// WHAT A TOKEN IS, IN ITS ISSUER'S WORDS (gofractally/psibase#2987):
/// three texts in a row of their own, the issuer's alone to give, each
/// one line and held to its bound; an event that names the token and
/// none of the words, only where a text changed; all three empty removes
/// the row. The faults this catches: somebody else describing a token; a
/// text one past its bound taken, or one at it refused; a control
/// character kept; an event where nothing changed, or none where
/// something did; an empty row kept; a cancelled token described.
#[test]
fn a_tokens_words_are_its_issuers_three_lines_each_held_to_its_bound() {
    use crate::ledger::Words;
    let mut l = ledger();
    let t = token(&mut l, ALICE, 0);
    let say = |token: Tid, display_name: &str, description: &str, rim: &str| Action::Describe {
        token,
        display_name: display_name.into(),
        description: description.into(),
        rim: rim.into(),
    };
    l.events.clear();

    // Only the issuer, and of a token there is.
    assert_eq!(l.push(BOB, &say(t, "Gold", "", "")), Err(Error::NotOwner));
    assert_eq!(
        l.push(ALICE, &say(99, "Gold", "", "")),
        Err(Error::TokenNotFound)
    );

    // EACH BOUND: one past it is refused. A description is counted in
    // CHARACTERS: 61 of one byte each are too many.
    let (name, name_over) = ("n".repeat(32), "n".repeat(33));
    let (rim, rim_over) = ("r".repeat(16), "r".repeat(17));
    // (60 characters of four bytes each: the most bytes there can be.)
    let description = "\u{1F315}".repeat(60);
    assert_eq!((description.len(), description.chars().count()), (240, 60));
    assert_eq!(
        (crate::MAX_DISPLAY_NAME, crate::MAX_DESCRIPTION_CHARS),
        (32, 60)
    );
    assert_eq!((crate::MAX_DESCRIPTION, crate::MAX_RIM), (240, 16));
    assert_eq!(
        l.push(ALICE, &say(t, &name_over, "", "")),
        Err(Error::DisplayNameTooLong)
    );
    assert_eq!(
        l.push(ALICE, &say(t, "", &"d".repeat(61), "")),
        Err(Error::DescriptionTooLong)
    );
    assert_eq!(
        l.push(ALICE, &say(t, "", &"\u{1F315}".repeat(61), "")),
        Err(Error::DescriptionTooLong)
    );
    assert_eq!(
        l.push(ALICE, &say(t, "", "", &rim_over)),
        Err(Error::RimTooLong)
    );
    // (The bounds are held before the token is looked at: whoever sends
    // a text too long is told that, whoever they are.)
    assert_eq!(
        l.push(BOB, &say(t, &name_over, "", "")),
        Err(Error::DisplayNameTooLong)
    );

    // ONE LINE EACH: a line break, a tab, an escape, a delete and a zero
    // byte are refused, in whichever of the three they are; and so are
    // the control characters past U+007F (the next-line mark U+0085, the
    // last of them U+009F) and the two separators that end a line or a
    // paragraph (U+2028, U+2029).
    for bad in [
        "a\nb",
        "a\tb",
        "a\u{1b}[31m",
        "a\u{7f}",
        "\0",
        "a\u{1f}",
        "a\u{80}b",
        "a\u{85}b",
        "a\u{9f}",
        "a\u{2028}b",
        "a\u{2029}b",
    ] {
        for place in 0..3 {
            let mut texts = ["Gold", "A token", "2026"];
            texts[place] = bad;
            assert_eq!(
                l.push(ALICE, &say(t, texts[0], texts[1], texts[2])),
                Err(Error::NotOneLine),
                "{bad:?} in text {place}"
            );
        }
    }
    assert_eq!(l.words(t), None);
    assert!(said(&mut l).is_empty());
    // (The characters on either side of each range are text: a space,
    // U+007E, U+00A0, U+2027 and U+202A are taken.)
    for fine in [" ", "~", "\u{a0}", "\u{2027}", "\u{202a}"] {
        assert!(crate::one_line(fine), "{fine:?}");
    }
    for bad in ["\u{1f}", "\u{7f}", "\u{9f}", "\u{2028}", "\u{2029}"] {
        assert!(!crate::one_line(bad), "{bad:?}");
    }

    // AT THE BOUNDS they are taken; the event names the token only.
    l.push(ALICE, &say(t, &name, &description, &rim)).unwrap();
    assert_eq!(
        l.words(t),
        Some(Words {
            display_name: name.clone(),
            description: description.clone(),
            rim: rim.clone(),
        })
    );
    assert_eq!(said(&mut l), [Event::Described { token: t }]);
    // The same texts again: nothing.
    l.push(ALICE, &say(t, &name, &description, &rim)).unwrap();
    assert!(said(&mut l).is_empty());
    // One text changed: said again.
    l.push(ALICE, &say(t, "Gold", &description, &rim)).unwrap();
    assert_eq!(said(&mut l), [Event::Described { token: t }]);
    // An empty text is none: the rim alone.
    l.push(ALICE, &say(t, "", "", "2026-12-21")).unwrap();
    assert_eq!(
        l.words(t),
        Some(Words {
            rim: "2026-12-21".into(),
            ..Words::default()
        })
    );
    assert_eq!(said(&mut l), [Event::Described { token: t }]);

    // The words are no part of the record a transfer reads.
    let record = l.token(t);
    // ALL THREE EMPTY REMOVE THE ROW; and again that is nothing.
    l.push(ALICE, &say(t, "", "", "")).unwrap();
    assert_eq!(l.words(t), None);
    assert_eq!(l.state.words.len(), 0);
    assert_eq!(said(&mut l), [Event::Described { token: t }]);
    l.push(ALICE, &say(t, "", "", "")).unwrap();
    assert!(said(&mut l).is_empty());
    assert_eq!(l.token(t), record);

    assert_eq!(
        Error::DisplayNameTooLong.message(),
        "display name longer than 32 bytes"
    );
    assert_eq!(
        Error::DescriptionTooLong.message(),
        "description longer than 60 characters"
    );
    assert_eq!(Error::RimTooLong.message(), "rim longer than 16 bytes");
    assert_eq!(Error::NotOneLine.message(), "not one line of text");
    l.check(t);

    // A cancelled token is described no more.
    l.push(ALICE, &Action::Cancel { token: t, days: 0 })
        .unwrap();
    assert_eq!(
        l.push(ALICE, &say(t, "Gold", "", "")),
        Err(Error::Cancelled)
    );
}

/// AN ACCOUNT'S MARK (gofractally/psibase#2987): a content id in a row
/// keyed by the sender, under the icon's rule for the file. The faults
/// this catches: 36 bytes that are no content id taken; a file the store
/// has not, or one too large, taken; one account's mark set or removed
/// by another; an event where nothing changed; a mark removed that was
/// not there.
#[test]
fn an_accounts_mark_is_its_own_a_content_id_the_store_has_and_small() {
    use crate::model::{icon_handle, several_handle};
    let mut l = ledger();
    // (BOB issues nothing: a mark needs no token.)
    let t = token(&mut l, ALICE, 0);
    l.events.clear();
    let set = |handle| Action::SetMark { handle };

    // Not a content id.
    for (place, bad) in [(0, 0), (1, 0x71), (2, 0x13), (3, 0x1f)] {
        let mut handle = icon_handle(1);
        handle[place] = bad;
        assert_eq!(l.push(ALICE, &set(handle)), Err(Error::NotContentId));
    }
    // None to remove.
    assert_eq!(l.push(ALICE, &Action::RemoveMark), Err(Error::NoMark));
    assert!(said(&mut l).is_empty());

    // The first mark; the same again is nothing; another in its place.
    l.push(ALICE, &set(icon_handle(1))).unwrap();
    assert_eq!(l.mark(ALICE), Some(icon_handle(1)));
    assert_eq!(
        said(&mut l),
        [Event::MarkSet {
            issuer: ALICE,
            handle: icon_handle(1)
        }]
    );
    l.push(ALICE, &set(icon_handle(1))).unwrap();
    assert!(said(&mut l).is_empty());
    let several = several_handle(2);
    l.push(ALICE, &set(several)).unwrap();
    assert_eq!(
        said(&mut l),
        [Event::MarkSet {
            issuer: ALICE,
            handle: several
        }]
    );

    // EACH ACCOUNT'S OWN: BOB's is BOB's, and ALICE's is as it was; BOB
    // takes his away and ALICE's is still there.
    assert_eq!(l.mark(BOB), None);
    assert_eq!(l.push(BOB, &Action::RemoveMark), Err(Error::NoMark));
    l.push(BOB, &set(icon_handle(2))).unwrap();
    assert_eq!(l.mark(BOB), Some(icon_handle(2)));
    assert_eq!(l.mark(ALICE), Some(several));
    said(&mut l);
    l.push(BOB, &Action::RemoveMark).unwrap();
    assert_eq!(said(&mut l), [Event::MarkRemoved { issuer: BOB }]);
    assert_eq!((l.mark(BOB), l.mark(ALICE)), (None, Some(several)));

    // THE FILE IS IN THE CONTENT STORE, AND SMALL: as an icon's.
    let absent = icon_handle(9);
    assert_eq!(l.push(ALICE, &set(absent)), Err(Error::MarkNotStored));
    let large = icon_handle(8);
    l.files.insert(large, crate::MAX_ICON_BYTES + 1);
    assert_eq!(l.push(ALICE, &set(large)), Err(Error::MarkTooLarge));
    assert_eq!(l.mark(ALICE), Some(several));
    assert!(said(&mut l).is_empty());
    l.files.insert(large, crate::MAX_ICON_BYTES);
    l.push(ALICE, &set(large)).unwrap();
    assert_eq!(l.mark(ALICE), Some(large));
    assert_eq!(
        Error::MarkNotStored.message(),
        "the mark's file is not in the file store: store it first"
    );
    assert_eq!(
        Error::MarkTooLarge.message(),
        "a mark's file is at most 32,768 bytes"
    );
    assert_eq!(Error::NoMark.message(), "the account has no mark");
    // A mark is no token's: no token's icon or record changed.
    assert_eq!(l.icon(t), None);
    l.check(t);
}

/// A TRUSTEE'S NAMES FOR ITS KINDS OF ACCOUNT (gofractally/psibase#2987):
/// rows keyed by (sender, kind). The faults this catches: a kind of the
/// token rule's own named; a name past 24 bytes taken, or one of 24
/// refused; a control character kept; one trustee's name answered for
/// another; an empty name kept as a row; an event where nothing changed.
#[test]
fn a_trustee_names_its_own_kinds_of_account_from_sixteen_up() {
    let mut l = ledger();
    let t = token(&mut l, ALICE, 0);
    l.events.clear();
    let name = |kind: u8, name: &str| Action::NameKind {
        kind,
        name: name.into(),
    };

    // The kinds below 16 are the token rule's: nobody names them.
    for kind in [kind::NONE, kind::WAITING, kind::RETIRED, 15] {
        assert_eq!(
            l.push(EXCHANGE, &name(kind, "Mine")),
            Err(Error::KindNotFree),
            "kind {kind}"
        );
    }
    assert_eq!(kind::FIRST_FREE, 16);
    // At most 24 bytes, one line.
    assert_eq!(
        l.push(EXCHANGE, &name(16, &"k".repeat(25))),
        Err(Error::KindNameTooLong)
    );
    for bad in [
        "Trading\nbalance",
        "Trading\u{85}balance",
        "Trading\u{2028}",
    ] {
        assert_eq!(
            l.push(EXCHANGE, &name(16, bad)),
            Err(Error::NotOneLine),
            "{bad:?}"
        );
    }
    assert!(said(&mut l).is_empty());
    assert_eq!(l.state.kind_names.len(), 0);

    // The first and the last kind there is; 24 bytes are taken.
    l.push(EXCHANGE, &name(16, "Trading balance")).unwrap();
    l.push(EXCHANGE, &name(255, &"k".repeat(24))).unwrap();
    assert_eq!(
        l.kind_name(EXCHANGE, 16).as_deref(),
        Some("Trading balance")
    );
    assert_eq!(
        said(&mut l),
        [
            Event::KindNamed {
                trustee: EXCHANGE,
                kind: 16,
                name: "Trading balance".into()
            },
            Event::KindNamed {
                trustee: EXCHANGE,
                kind: 255,
                name: "k".repeat(24)
            },
        ]
    );
    // The same name again: nothing.
    l.push(EXCHANGE, &name(16, "Trading balance")).unwrap();
    assert!(said(&mut l).is_empty());

    // EACH TRUSTEE'S OWN: the same kind is another account's to name,
    // and neither changes the other's.
    assert_eq!(l.kind_name(VSERVER, 16), None);
    l.push(VSERVER, &name(16, "Fuel")).unwrap();
    assert_eq!(l.kind_name(VSERVER, 16).as_deref(), Some("Fuel"));
    assert_eq!(
        l.kind_name(EXCHANGE, 16).as_deref(),
        Some("Trading balance")
    );
    said(&mut l);

    // An empty name takes the name away, and says so; again is nothing.
    l.push(EXCHANGE, &name(16, "")).unwrap();
    assert_eq!(l.kind_name(EXCHANGE, 16), None);
    assert_eq!(l.state.kind_names.len(), 2);
    assert_eq!(
        said(&mut l),
        [Event::KindNamed {
            trustee: EXCHANGE,
            kind: 16,
            name: String::new()
        }]
    );
    l.push(EXCHANGE, &name(16, "")).unwrap();
    assert!(said(&mut l).is_empty());
    assert_eq!(l.kind_name(VSERVER, 16).as_deref(), Some("Fuel"));
    assert_eq!(
        Error::KindNotFree.message(),
        "a trustee names its kinds of account from 16 up"
    );
    assert_eq!(
        Error::KindNameTooLong.message(),
        "kind name longer than 24 bytes"
    );
    l.check(t);
}

/// THE TWO TOKENS A TOKEN STANDS FOR (gofractally/psibase#2987): a row of
/// the token's own, the issuer's alone to give. The faults this catches:
/// somebody else's say; a half that is no token, the token itself, or
/// the other half; an event where nothing changed; a row kept for none.
#[test]
fn a_tokens_halves_are_two_other_tokens_that_exist_named_by_its_issuer() {
    let mut l = ledger();
    let share = token(&mut l, ALICE, 0);
    let a = token(&mut l, BOB, 0);
    let b = token(&mut l, CAROL, 0);
    l.events.clear();
    let halves = |token: Tid, a: Tid, b: Tid| Action::SetHalves { token, a, b };

    // Only the issuer (not even a half's issuer), of a token there is.
    assert_eq!(l.push(BOB, &halves(share, a, b)), Err(Error::NotOwner));
    assert_eq!(l.push(ALICE, &halves(99, a, b)), Err(Error::TokenNotFound));
    // A half is a token that exists, not the token itself, and not the
    // other half; one of the two left 0 is no half.
    for (x, y) in [
        (a, 99),
        (99, b),
        (share, b),
        (a, share),
        (a, a),
        (a, 0),
        (0, b),
    ] {
        assert_eq!(
            l.push(ALICE, &halves(share, x, y)),
            Err(Error::BadHalves),
            "({x}, {y})"
        );
    }
    assert_eq!(l.halves(share), None);
    assert!(said(&mut l).is_empty());

    // Said; the same again is nothing; the other way round is a change.
    l.push(ALICE, &halves(share, a, b)).unwrap();
    assert_eq!(l.halves(share), Some((a, b)));
    assert_eq!(said(&mut l), [Event::HalvesSet { token: share, a, b }]);
    l.push(ALICE, &halves(share, a, b)).unwrap();
    assert!(said(&mut l).is_empty());
    l.push(ALICE, &halves(share, b, a)).unwrap();
    assert_eq!(
        said(&mut l),
        [Event::HalvesSet {
            token: share,
            a: b,
            b: a
        }]
    );
    // A half that is cancelled is still a token: it may be named.
    l.push(CAROL, &Action::Cancel { token: b, days: 0 })
        .unwrap();
    said(&mut l);
    l.push(ALICE, &halves(share, a, b)).unwrap();
    assert_eq!(said(&mut l), [Event::HalvesSet { token: share, a, b }]);

    // The halves are no part of the record a transfer reads.
    let record = l.token(share);
    // BOTH 0: the token stands for none, the row is gone; again nothing.
    l.push(ALICE, &halves(share, 0, 0)).unwrap();
    assert_eq!(l.halves(share), None);
    assert_eq!(l.state.halves.len(), 0);
    assert_eq!(
        said(&mut l),
        [Event::HalvesSet {
            token: share,
            a: 0,
            b: 0
        }]
    );
    l.push(ALICE, &halves(share, 0, 0)).unwrap();
    assert!(said(&mut l).is_empty());
    assert_eq!(l.token(share), record);
    assert_eq!(
        Error::BadHalves.message(),
        "the halves are two other tokens that exist"
    );
    l.check(share);

    // A cancelled token's halves are said no more.
    l.push(
        ALICE,
        &Action::Cancel {
            token: share,
            days: 0,
        },
    )
    .unwrap();
    assert_eq!(l.push(ALICE, &halves(share, a, b)), Err(Error::Cancelled));
}

/// WHAT IS A TOKEN'S GOES WITH ITS RECORD, WHAT IS AN ACCOUNT'S STAYS
/// (gofractally/psibase#2987): sweeping a cancelled token's record
/// removes its words and its halves, as its icon; the issuer's mark and
/// a trustee's names for its kinds are of no one token and are left.
/// The faults this catches: words or halves left behind for a number
/// that is no token; a mark or a kind's name taken with a token; a row
/// that names the swept token as a half rewritten.
#[test]
fn a_swept_record_takes_the_tokens_words_and_halves_and_leaves_marks_and_kind_names() {
    use crate::actions::SweepItem;
    use crate::model::icon_handle;
    let mut l = ledger();
    let t = token(&mut l, ALICE, 0);
    let half = token(&mut l, ALICE, 0);
    let other = token(&mut l, BOB, 0);
    for (sender, action) in [
        (
            ALICE,
            Action::Describe {
                token: t,
                display_name: "Gold".into(),
                description: "An ounce".into(),
                rim: "2026".into(),
            },
        ),
        (
            ALICE,
            Action::SetHalves {
                token: t,
                a: half,
                b: other,
            },
        ),
        // (Another token stands for the one that will be swept.)
        (
            BOB,
            Action::SetHalves {
                token: other,
                a: t,
                b: half,
            },
        ),
        (
            ALICE,
            Action::SetMark {
                handle: icon_handle(1),
            },
        ),
        (
            ALICE,
            Action::NameKind {
                kind: 16,
                name: "Vault".into(),
            },
        ),
        (ALICE, Action::Cancel { token: t, days: 0 }),
    ] {
        l.push(sender, &action).unwrap();
    }
    l.events.clear();
    l.push(
        ALICE,
        &Action::Sweep {
            token: t,
            items: vec![SweepItem::Row(Addr::own(ALICE)), SweepItem::Record],
        },
    )
    .unwrap();
    assert_eq!(l.token(t), None);
    assert_eq!((l.words(t), l.halves(t)), (None, None));
    // What is not the token's is as it was.
    assert_eq!(l.mark(ALICE), Some(icon_handle(1)));
    assert_eq!(l.kind_name(ALICE, 16).as_deref(), Some("Vault"));
    // (A row that names the swept token as a half is left as it is: its
    // reader finds no such token and shows that half plain.)
    assert_eq!(l.halves(other), Some((t, half)));
    // The sweep says that the token is gone, and nothing of its words.
    let told: Vec<Event> = std::mem::take(&mut l.events)
        .into_iter()
        .map(|(_, event)| event)
        .collect();
    assert!(told.contains(&Event::TokenRemoved { token: t }));
    assert!(!told
        .iter()
        .any(|event| matches!(event, Event::Described { .. } | Event::HalvesSet { .. })));
}

/// A SETTING IS NAMED ONE WAY EVERYWHERE, BY ITS BIT'S VALUE: what
/// `Create` takes to start a token with is what `SetTokenConf` takes to
/// turn on later. One call takes one setting or several; a setting that
/// is on already is nothing new; the event is emitted only where the
/// byte changed; nothing turns a setting off.
#[test]
fn a_setting_is_turned_on_by_its_bit_value_one_or_several_and_never_off() {
    let mut l = ledger();
    let t = token(&mut l, ALICE, 0);
    let conf = |token, setting| Action::SetTokenConf { token, setting };
    let said = |l: &mut MemLedger| -> Vec<(Audience, Event)> { std::mem::take(&mut l.events) };
    let (recall, freeze, cancel, sees) = (
        token_flag::UNRECALLABLE,
        token_flag::UNFREEZABLE,
        token_flag::UNCANCELLABLE,
        token_flag::ISSUER_SEES_ALL,
    );
    assert_eq!((recall, freeze, cancel, sees), (1, 2, 4, 16));
    said(&mut l);

    // The same values start a token with the settings.
    let started = l
        .push(
            BOB,
            &Action::Create {
                precision: 0,
                max_issued: 1,
                flags: freeze | cancel,
                may_proxy: 0,
            },
        )
        .unwrap()
        .token()
        .unwrap();
    assert_eq!(l.token(started).unwrap().flags, freeze | cancel);
    said(&mut l);

    // Refused: no bit; a bit that is no setting (alone, and beside one
    // that is); the setting fixed at creation (alone, and beside one that
    // could be turned on); anybody but the issuer. Nothing changes.
    for none in [0, 32, 64, 128, 32 | recall] {
        assert_eq!(l.push(ALICE, &conf(t, none)), Err(Error::BadFlag), "{none}");
    }
    for history in [8, 8 | recall] {
        assert_eq!(
            l.push(ALICE, &conf(t, history)),
            Err(Error::HistoryBySetHistory),
            "{history}"
        );
    }
    assert_eq!(Error::BadFlag.message(), "no such setting");
    for fixed in [sees, sees | recall] {
        assert_eq!(l.push(ALICE, &conf(t, fixed)), Err(Error::FixedAtCreation));
    }
    assert_eq!(l.push(BOB, &conf(t, recall)), Err(Error::NotOwner));
    assert_eq!(l.token(t).unwrap().flags, 0);
    assert!(said(&mut l).is_empty());

    // One setting: the byte is that bit, and the event says the byte.
    l.push(ALICE, &conf(t, freeze)).unwrap();
    assert_eq!(l.token(t).unwrap().flags, freeze);
    assert_eq!(
        said(&mut l),
        [(
            Audience::Public,
            Event::TokenFlagsSet {
                token: t,
                flags: freeze
            }
        )]
    );
    // The same again: nothing written, nothing said.
    l.push(ALICE, &conf(t, freeze)).unwrap();
    assert!(said(&mut l).is_empty());

    // Several in one call, one of them on already: the others are turned
    // on, and one event says the whole byte.
    l.push(ALICE, &conf(t, freeze | recall | cancel)).unwrap();
    assert_eq!(l.token(t).unwrap().flags, recall | freeze | cancel);
    assert_eq!(
        said(&mut l),
        [(
            Audience::Public,
            Event::TokenFlagsSet {
                token: t,
                flags: recall | freeze | cancel
            }
        )]
    );
    // All of them again, in any grouping: nothing.
    for again in [recall, cancel, recall | freeze, recall | freeze | cancel] {
        l.push(ALICE, &conf(t, again)).unwrap();
    }
    assert!(said(&mut l).is_empty());
    assert_eq!(l.token(t).unwrap().flags, recall | freeze | cancel);

    // A token that may still proxy anything keeps its issuer's rights.
    let proxied = l
        .push(
            ALICE,
            &Action::Create {
                precision: 0,
                max_issued: 1,
                flags: sees,
                may_proxy: proxy::READ,
            },
        )
        .unwrap()
        .token()
        .unwrap();
    for right in [recall, freeze, cancel, recall | freeze | cancel] {
        assert_eq!(
            l.push(ALICE, &conf(proxied, right)),
            Err(Error::GiveUpProxyFirst)
        );
    }
    l.push(
        ALICE,
        &Action::GiveUpProxy {
            token: proxied,
            bits: proxy::READ,
        },
    )
    .unwrap();
    l.push(ALICE, &conf(proxied, cancel)).unwrap();
    assert_eq!(l.token(proxied).unwrap().flags, sees | cancel);
    l.check(t);
}

/// THE EVENTS' NUMBERS, which are part of the interface: 0 to one less
/// than their count, each event its own, with none left out. (A number
/// left unused in the middle would be a bit of every subscription's mask
/// that selects nothing.) Each event reads back under its own number
/// and under no other.
#[test]
fn the_events_are_numbered_0_to_one_less_than_their_count_with_none_left_out() {
    let addr = own(ALICE);
    let numbered: [(u8, Event); 22] = [
        (
            0,
            Event::TokenCreated {
                token: 1,
                precision: 4,
                max_issued: 1000,
                issuer: ALICE,
                flags: 0,
            },
        ),
        (1, Event::TokenFlagsSet { token: 1, flags: 1 }),
        (
            2,
            Event::Transferred {
                token: 1,
                seq: (1_800_000_000 << 32) | 7,
                from: addr,
                from_terms: 0,
                to: own(BOB),
                to_terms: 0,
                amount: 5,
                flags: 0,
                memo: "m".to_string(),
                data: vec![1, 2],
                by: ALICE,
            },
        ),
        (
            3,
            Event::Supply {
                token: 1,
                issued: 5,
                retired: 0,
            },
        ),
        (
            4,
            Event::IconSet {
                token: 1,
                handle: [7; 36],
            },
        ),
        (5, Event::IconRemoved { token: 1 }),
        (
            6,
            Event::OfferSet {
                trustee: ALICE,
                token: 1,
                kind: 16,
                terms: Some(1),
            },
        ),
        (
            7,
            Event::StateSet {
                account: ALICE,
                token: 1,
                state: State::Accept,
            },
        ),
        (
            8,
            Event::HolderSet {
                token: 1,
                account: BOB,
                issuer: ALICE,
                holder: 1,
            },
        ),
        (
            9,
            Event::OrdersSet {
                token: 1,
                addr,
                terms: 0,
                orders: 1,
            },
        ),
        (
            10,
            Event::Accepted {
                token: 1,
                account: BOB,
                issuer: ALICE,
            },
        ),
        (
            11,
            Event::ProxiesSet {
                token: 1,
                proxies: 1,
                may_proxy: 3,
            },
        ),
        (
            12,
            Event::Cancelled {
                token: 1,
                deadline: 99,
            },
        ),
        (13, Event::Swept { token: 1, addr }),
        (14, Event::TokenRemoved { token: 1 }),
        (
            15,
            Event::NameSet {
                token: 1,
                name: crate::name::TokenName::parse("gold").unwrap(),
            },
        ),
        (
            16,
            Event::DayClosed {
                token: 1,
                day: 20_000,
                transfers: 1,
                volume: 2,
                moves: 3,
                moved: 4,
                holders: 5,
                issued: 6,
                retired: 7,
            },
        ),
        (17, Event::Described { token: 1 }),
        (
            18,
            Event::MarkSet {
                issuer: ALICE,
                handle: crate::model::icon_handle(3),
            },
        ),
        (19, Event::MarkRemoved { issuer: ALICE }),
        (
            20,
            Event::KindNamed {
                trustee: EXCHANGE,
                kind: 16,
                name: "Trading balance".into(),
            },
        ),
        (
            21,
            Event::HalvesSet {
                token: 3,
                a: 1,
                b: 2,
            },
        ),
    ];
    // Every number from 0, once, and as many as there are kinds.
    assert_eq!(numbered.len(), events::EVENT_COUNT as usize);
    for (at, (number, event)) in numbered.iter().enumerate() {
        assert_eq!(*number as usize, at);
        assert_eq!(event.index(), *number, "{event:?}");
        // It reads back under its own number, and is no event under the
        // number after the last.
        assert_eq!(
            Event::from_data(*number, &event.data()).as_ref(),
            Some(event)
        );
        assert_eq!(Event::from_data(events::EVENT_COUNT, &event.data()), None);
    }
    for (number, event) in &numbered {
        assert_eq!(event.index(), *number, "{event:?}");
    }
}

#[test]
fn packed_events_carry_their_readers_and_read_back() {
    let (mut l, t) = world();
    send(&mut l, ALICE, t, own(ALICE), own(BOB), 30).unwrap();
    send(
        &mut l,
        ALICE,
        t,
        own(ALICE),
        Addr::escrow(VSERVER, CAROL, FUEL),
        3,
    )
    .unwrap();
    let emitted = l.take_events();
    assert!(emitted.len() >= 6);
    for (audience, event) in &emitted {
        let packed = events::pack(audience, event);
        let (read_audience, body) = events::unpack(&packed).expect("it unpacks");
        assert_eq!(&read_audience, audience);
        let (service, read) = events::unpack_body(body).expect("the body reads");
        assert_eq!((service, &read), (0, event));
        assert_eq!(
            Event::from_data(event.index(), &event.data()).as_ref(),
            Some(event)
        );
        // One byte more or less is not that event.
        let data = event.data();
        assert_eq!(
            Event::from_data(event.index(), &data[..data.len() - 1]),
            None
        );
        let mut longer = data.clone();
        longer.push(0);
        assert_eq!(Event::from_data(event.index(), &longer), None);
    }
    // A movement is for the accounts of both addresses, and nobody else.
    let fuel = emitted
        .iter()
        .rev()
        .find(|(_, e)| matches!(e, Event::Transferred { .. }))
        .unwrap();
    assert_eq!(fuel.0, Audience::of(&[ALICE, CAROL, VSERVER]));
    // The largest event fits what a node carries.
    let largest = Event::Transferred {
        token: t,
        seq: u64::MAX,
        from: Addr::tagged(1, 2, 3, u64::MAX),
        from_terms: u8::MAX,
        to: Addr::tagged(4, 5, 6, u64::MAX),
        to_terms: u8::MAX,
        amount: u64::MAX,
        flags: flag::ALL,
        memo: "é".repeat(40),
        data: vec![7; 256],
        by: u64::MAX,
    };
    assert!(
        largest.data().len() <= events::MAX_EVENT_DATA,
        "{} bytes",
        largest.data().len()
    );
}

#[test]
fn a_view_takes_the_blocks_after_the_one_it_was_read_at_each_in_as_many_parts_as_it_comes() {
    let mut l = ledger();
    let t = token(&mut l, ALICE, 100);
    l.take_events();
    // Read at block 5: that block is in it whole.
    let mut bob = snapshot(&l, BOB, 5, &BTreeSet::new());
    assert!(
        !bob.takes(4) && !bob.takes(5),
        "a view takes events of the block it was read at"
    );
    assert!(bob.takes(6));
    // Two transfers to bob in block 6, sent as two parts.
    send(&mut l, ALICE, t, own(ALICE), own(BOB), 3).unwrap();
    let first = l.take_events();
    send(&mut l, ALICE, t, own(ALICE), own(BOB), 4).unwrap();
    let second = l.take_events();
    let mine = |emitted: &[(Audience, Event)]| -> Vec<Event> {
        emitted
            .iter()
            .filter(|(audience, _)| audience.includes(Some(BOB)))
            .map(|(_, e)| e.clone())
            .collect()
    };
    assert!(bob.apply_block(6, &mine(&first)));
    // The view has come to block 6, and the block's next part is still taken.
    assert_eq!(bob.block, 6);
    assert!(bob.takes(6), "the second part of a block is refused");
    assert!(bob.apply_block(6, &mine(&second)));
    for id in bob.missing_tokens() {
        bob.supply_token(id, read_token(&l, id).unwrap());
    }
    // Two movements named bob; a view read afresh has taken none.
    assert_eq!(bob.moves, 2);
    assert_eq!(
        bob,
        View {
            since: 5,
            moves: 2,
            ..snapshot(&l, BOB, 6, &BTreeSet::new())
        }
    );
    // Held as bytes between parts, it still knows where it was read.
    let held = View::from_bytes(&bob.to_bytes()).unwrap();
    assert_eq!(held, bob);
    assert!(!held.takes(5) && held.takes(6) && held.takes(7));
    // On to block 7: nothing more of block 6 is taken.
    assert!(bob.apply_block(7, &[]));
    assert!(!bob.takes(6) && bob.takes(7) && bob.takes(8));
}

#[test]
fn a_view_counts_every_movement_that_names_its_reader_whatever_it_changes() {
    let (mut l, t) = world();
    l.push(
        EXCHANGE,
        &Action::SetOffer {
            token: t,
            kind: SAVINGS,
            terms: Some(EXCHANGE_TERMS),
        },
    )
    .unwrap();
    // Bob accepts the token and deposits 20 with the exchange.
    l.push(
        BOB,
        &Action::SetState {
            token: t,
            state: State::Accept,
        },
    )
    .unwrap();
    send(&mut l, ALICE, t, own(ALICE), own(BOB), 50).unwrap();
    send(
        &mut l,
        BOB,
        t,
        own(BOB),
        Addr::escrow(EXCHANGE, BOB, TRADING),
        20,
    )
    .unwrap();
    l.take_events();

    let mine = |who: Account, emitted: &[(Audience, Event)]| -> Vec<Event> {
        emitted
            .iter()
            .filter(|(audience, _)| audience.includes(Some(who)))
            .map(|(_, e)| e.clone())
            .collect()
    };
    let mut exchange = snapshot(&l, EXCHANGE, 5, &BTreeSet::new());
    let mut bob = snapshot(&l, BOB, 5, &BTreeSet::new());
    let mut carol = snapshot(&l, CAROL, 5, &BTreeSet::new());
    assert_eq!((exchange.moves, bob.moves), (0, 0));

    // The exchange moves 5 of what it holds for bob from one of its
    // holdings to another. For the exchange no figure changes: it holds
    // 20 for others before and after. It is a movement all the same, and
    // an entry in the history of both.
    let shown = |view: &View| {
        let h = view.holding(t);
        (h.own, h.held_for_others, h.held_for_me)
    };
    let before = shown(&exchange);
    send(
        &mut l,
        EXCHANGE,
        t,
        Addr::escrow(EXCHANGE, BOB, TRADING),
        Addr::escrow(EXCHANGE, BOB, SAVINGS),
        5,
    )
    .unwrap();
    let moved = l.take_events();
    assert!(exchange.apply_block(6, &mine(EXCHANGE, &moved)));
    assert!(bob.apply_block(6, &mine(BOB, &moved)));
    assert!(carol.apply_block(6, &mine(CAROL, &moved)));
    assert_eq!(shown(&exchange), before, "the exchange's figures moved");
    assert_eq!((exchange.moves, bob.moves, carol.moves), (1, 1, 0));

    // A setting is not a movement.
    l.push(
        BOB,
        &Action::SetState {
            token: t,
            state: State::Ask,
        },
    )
    .unwrap();
    let set = l.take_events();
    assert!(bob.apply_block(7, &mine(BOB, &set)));
    assert_eq!(bob.moves, 1);

    // The count is kept with the view between calls, and starts again
    // with a view read anew.
    assert_eq!(View::from_bytes(&bob.to_bytes()).unwrap().moves, 1);
    assert_eq!(snapshot(&l, BOB, 7, &BTreeSet::new()).moves, 0);
    l.check(t);
}

#[test]
fn a_state_is_the_accounts_own_and_is_told_to_it_alone() {
    let (mut l, t) = world();
    l.take_events();
    l.push(
        BOB,
        &Action::SetState {
            token: t,
            state: State::Reject,
        },
    )
    .unwrap();
    assert_eq!(
        l.take_events(),
        vec![(
            Audience::of(&[BOB]),
            Event::StateSet {
                account: BOB,
                token: t,
                state: State::Reject
            }
        )]
    );
    // It is the arrival bits of the account's own address, and a row
    // with nothing but a state in it is kept.
    assert_eq!(
        l.row(t, &own(BOB)).unwrap(),
        crate::ledger::Row {
            amount: 0,
            terms: terms::OWN | terms::REFUSES,
            orders: 0
        }
    );
    // The same again: nothing changes, nobody is told.
    l.push(
        BOB,
        &Action::SetState {
            token: t,
            state: State::Reject,
        },
    )
    .unwrap();
    assert!(l.take_events().is_empty());
    // Back to ask: the row has nothing in it and stays, as the record
    // that bob accepted the token.
    l.push(
        BOB,
        &Action::SetState {
            token: t,
            state: State::Ask,
        },
    )
    .unwrap();
    assert_eq!(l.row(t, &own(BOB)), Some(crate::ledger::Row::own()));
    // A state is set on a balance, which an account that has not accepted
    // the token has not.
    assert_eq!(
        l.push(
            BOB,
            &Action::SetState {
                token: 99,
                state: State::Accept
            }
        ),
        Err(Error::TokenNotFound)
    );
    let other = token(&mut l, ALICE, 0);
    assert_eq!(
        l.push(
            BOB,
            &Action::SetState {
                token: other,
                state: State::Accept
            }
        ),
        Err(Error::NotAccepted)
    );
    l.check(t);
}

#[test]
fn a_view_sums_what_its_reader_holds_and_what_is_held_for_it_from_the_rows() {
    let (mut l, t) = world();
    l.push(
        BOB,
        &Action::SetState {
            token: t,
            state: State::Accept,
        },
    )
    .unwrap();
    send(&mut l, ALICE, t, own(ALICE), own(BOB), 50).unwrap();
    send(
        &mut l,
        BOB,
        t,
        own(BOB),
        Addr::escrow(EXCHANGE, BOB, TRADING),
        20,
    )
    .unwrap();
    send(
        &mut l,
        BOB,
        t,
        own(BOB),
        Addr::escrow(VSERVER, BOB, FUEL),
        5,
    )
    .unwrap();
    send(&mut l, BOB, t, own(BOB), own(CAROL), 4).unwrap(); // waits: bob holds it for carol
    let bob = snapshot(&l, BOB, 1, &BTreeSet::new()).holding(t);
    // Fuel is held for bob and he cannot withdraw it: not in "for me".
    assert_eq!(
        (bob.own, bob.held_for_others, bob.held_for_me, bob.state),
        (21, 4, 20, State::Accept)
    );
    let exchange = snapshot(&l, EXCHANGE, 1, &BTreeSet::new()).holding(t);
    assert_eq!(
        (exchange.own, exchange.held_for_others, exchange.held_for_me),
        (0, 20, 0)
    );
    let carol = snapshot(&l, CAROL, 1, &BTreeSet::new()).holding(t);
    assert_eq!(
        (carol.own, carol.held_for_others, carol.held_for_me),
        (0, 0, 4)
    );
}

#[test]
fn a_view_that_holds_part_of_a_list_takes_the_events_inside_it_and_leaves_the_rest() {
    let mut l = ledger();
    // Four tokens of alice's. Bob accepts the first, the third and the
    // fourth and has some of each; of the second he has nothing and has
    // said nothing. (Alice accepts the fourth, to be paid back in it.)
    let tokens: Vec<Tid> = (0..4).map(|_| token(&mut l, ALICE, 1000)).collect();
    for t in [tokens[0], tokens[2], tokens[3]] {
        l.push(BOB, &Action::Accept { token: t }).unwrap();
        l.push(
            BOB,
            &Action::SetState {
                token: t,
                state: State::Accept,
            },
        )
        .unwrap();
        send(&mut l, ALICE, t, own(ALICE), own(BOB), 10).unwrap();
    }
    l.push(
        ALICE,
        &Action::SetState {
            token: tokens[3],
            state: State::Accept,
        },
    )
    .unwrap();
    l.take_events();
    let settle = |view: &mut View, l: &MemLedger| {
        for id in view.missing_tokens() {
            view.supply_token(id, read_token(l, id).unwrap());
        }
    };

    // Pages of two: bob's balances in the first and the third token, and
    // the view knows it holds his rows through the third.
    let mut bob = snapshot_first(&l, BOB, 1, &BTreeSet::new(), 2);
    assert_eq!(
        bob.holdings().keys().copied().collect::<Vec<_>>(),
        vec![tokens[0], tokens[2]]
    );
    assert_eq!(bob.reach.mine, Some(mine_key(tokens[2], &own(BOB))));
    // One that reads a hundred rows holds all three and says so.
    let whole = snapshot(&l, BOB, 1, &BTreeSet::new());
    assert_eq!((whole.holdings().len(), whole.reach), (3, Reach::default()));

    // A payment in a token the view holds: applied.
    send(&mut l, ALICE, tokens[0], own(ALICE), own(BOB), 5).unwrap();
    // One in a token inside what it holds, of which bob had nothing: it
    // had nothing, so this is all of it. (It waits: bob asks for this
    // token.)
    send(&mut l, ALICE, tokens[1], own(ALICE), own(BOB), 7).unwrap();
    // One in the fourth token, past what it holds: nothing here changes,
    // though it is a movement of bob's all the same.
    send(&mut l, ALICE, tokens[3], own(ALICE), own(BOB), 9).unwrap();
    assert!(bob.apply_block(2, &mine_of(&l.take_events(), BOB)));
    settle(&mut bob, &l);
    assert_eq!(bob.holding(tokens[0]).own, 15);
    assert_eq!(bob.holding(tokens[1]).held_for_me, 7);
    assert!(!bob.holdings().contains_key(&tokens[3]));
    assert_eq!(bob.moves, 3);
    assert_eq!(
        bob,
        View {
            since: 1,
            moves: 3,
            ..snapshot_within(&l, BOB, 2, &BTreeSet::new(), &bob.reach)
        }
    );

    // Out of the fourth token and gone: the view never held it and is
    // not told it missed anything.
    send(&mut l, BOB, tokens[3], own(BOB), own(ALICE), 19).unwrap();
    assert!(bob.apply_block(3, &mine_of(&l.take_events(), BOB)));
    assert_eq!(
        bob,
        View {
            since: 1,
            moves: 4,
            ..snapshot_within(&l, BOB, 3, &BTreeSet::new(), &bob.reach)
        }
    );

    // The list of what an account holds for others has its own reach.
    // Alice sent carol three transfers that wait; a view of alice's with
    // pages of two holds the first two of them.
    for t in &tokens[..3] {
        send(&mut l, ALICE, *t, own(ALICE), own(CAROL), 1).unwrap();
        // (Carol accepts each token, to take what waits for her.)
        l.push(CAROL, &Action::Accept { token: *t }).unwrap();
    }
    l.take_events();
    let mut alice = snapshot_first(&l, ALICE, 3, &BTreeSet::new(), 2);
    let held: Vec<_> = alice.escrows().map(|(key, _)| *key).collect();
    assert_eq!(held.len(), 2);
    assert_eq!(
        alice.reach.held,
        Some(crate::ledger::held_key(held[1].0, &held[1].1))
    );
    // Carol takes the third, which that view does not hold, then the
    // first, which it does: that one goes.
    let waiting = |l: &MemLedger, t: Tid| {
        l.state
            .rows
            .keys()
            .find(|key| key.0 == t && key.1.is_pending() && key.1.beneficiary == CAROL)
            .unwrap()
            .1
    };
    let third = waiting(&l, tokens[2]);
    send(&mut l, CAROL, tokens[2], third, own(CAROL), 1).unwrap();
    let first = waiting(&l, tokens[0]);
    send(&mut l, CAROL, tokens[0], first, own(CAROL), 1).unwrap();
    assert!(
        alice.apply_block(4, &mine_of(&l.take_events(), ALICE)),
        "an event past the view's reach was taken for a gap"
    );
    assert_eq!(alice.escrows().count(), 1);
    assert_eq!(
        alice,
        View {
            since: 3,
            moves: 2,
            ..snapshot_within(&l, ALICE, 4, &BTreeSet::new(), &alice.reach)
        }
    );
    // Held as bytes, it still knows how far it reaches.
    assert_eq!(View::from_bytes(&alice.to_bytes()).unwrap(), alice);
}

/// THE TOKENS AN ACCOUNT ISSUES are a list by issuer, written once when
/// each is created, read a page at a time; and the accounts that hold a
/// token whose issuer sees all are a list by token.
#[test]
fn the_tokens_an_account_issues_are_listed_from_their_creation() {
    let mut l = ledger();
    let mine: Vec<Tid> = (0..5)
        .map(|i| token(&mut l, if i % 2 == 0 { ALICE } else { BOB }, 0))
        .collect();
    let numbers = |l: &MemLedger, account: Account, slice: &Slice<Tid>| {
        let page = l.issued_by(account, slice);
        (
            page.rows.iter().map(|row| row.0).collect::<Vec<_>>(),
            page.more,
        )
    };
    assert_eq!(
        numbers(&l, ALICE, &Slice::first(100)),
        (vec![mine[0], mine[2], mine[4]], false)
    );
    assert_eq!(numbers(&l, BOB, &Slice::first(1)), (vec![mine[1]], true));
    assert_eq!(
        numbers(&l, ALICE, &Slice::after(mine[0], 1)),
        (vec![mine[2]], true)
    );
    let last = Slice {
        from: Bound::Unbounded,
        to: Bound::Unbounded,
        limit: 2,
        from_end: true,
    };
    assert_eq!(numbers(&l, ALICE, &last), (vec![mine[2], mine[4]], true));
    assert_eq!(numbers(&l, CAROL, &Slice::first(100)), (vec![], false));
    // Holders, of a token whose issuer sees all; of another, nobody.
    let seen = l
        .push(
            ALICE,
            &Action::Create {
                precision: 0,
                max_issued: 5,
                flags: token_flag::ISSUER_SEES_ALL,
                may_proxy: 0,
            },
        )
        .unwrap()
        .token()
        .unwrap();
    for account in [CAROL, BOB] {
        l.push(account, &Action::Accept { token: seen }).unwrap();
        l.push(account, &Action::Accept { token: mine[0] }).unwrap();
    }
    let holders = |l: &MemLedger, token: Tid| {
        l.holders_of(token, &Slice::first(100))
            .rows
            .iter()
            .map(|row| row.0)
            .collect::<Vec<_>>()
    };
    assert_eq!(holders(&l, seen), vec![ALICE, BOB, CAROL]);
    assert_eq!(holders(&l, mine[0]), Vec::<Account>::new());
}

// ---- the invariant ----

/// Gives a view the events of one block that its reader may read, through
/// their bytes, as a node would.
fn deliver(view: &mut View, block: u32, emitted: &[(Audience, Event)], l: &MemLedger) {
    let reader = (view.me != 0).then_some(view.me);
    let received: Vec<Event> = emitted
        .iter()
        .filter(|(audience, _)| audience.includes(reader))
        .map(|(audience, event)| {
            let packed = events::pack(audience, event);
            let (_, body) = events::unpack(&packed).unwrap();
            events::unpack_body(body).unwrap().1
        })
        .collect();
    // As a node sends them: in parts, a transaction at a time, while the
    // block is being built. Where the cut falls differs from block to
    // block and from reader to reader; a part may be empty.
    let cut = (block as usize * 7 + view.me as usize) % (received.len() + 1);
    for part in [&received[..cut], &received[cut..]] {
        assert!(
            view.takes(block),
            "{} does not take a part of block {block}",
            view.me
        );
        assert!(
            view.apply_block(block, part),
            "{} was sent an event it could not apply",
            view.me
        );
    }
    assert!(
        !view.takes(block - 1),
        "{} takes a block it has gone past",
        view.me
    );
    for id in view.missing_tokens() {
        // (A row of a cancelled token whose record was swept mentions a
        // token there is no longer anything to read of.)
        if let Some(info) = read_token(l, id) {
            view.supply_token(id, info);
        }
    }
}

fn run(seed: u64, blocks: u32, counts: &mut std::collections::BTreeMap<String, usize>) -> usize {
    let mut r = Rng(seed);
    let mut l = ledger();
    // EVERY USER'S ACCOUNT IS A SERVICE that answers for the tokens it
    // issues (`fuzz::handler`), and one of the tokens may be proxied in
    // every way, and proxies transfers from the start.
    for user in USERS {
        l.issuer_services.insert(user, handler());
    }
    let proxied = l
        .push(
            CAROL,
            &Action::Create {
                precision: 2,
                max_issued: 1_000_000,
                flags: token_flag::ISSUER_SEES_ALL,
                may_proxy: proxy::ALL,
            },
        )
        .unwrap()
        .token()
        .unwrap();
    l.push(
        CAROL,
        &Action::Mint {
            token: proxied,
            amount: 500,
            memo: "m".into(),
        },
    )
    .unwrap();
    let mut tokens = vec![
        token(&mut l, ALICE, 500),
        token(&mut l, BOB, 500),
        token(&mut l, ALICE, 500),
        proxied,
    ];
    for t in tokens.clone() {
        for trustee in [EXCHANGE, VSERVER] {
            l.push(trustee, &Action::Accept { token: t }).unwrap();
        }
        // The users accept it, and two of them let payments land.
        for user in USERS {
            l.push(user, &Action::Accept { token: t }).unwrap();
        }
        for user in [BOB, CAROL] {
            l.push(
                user,
                &Action::SetState {
                    token: t,
                    state: State::Accept,
                },
            )
            .unwrap();
        }
        l.push(
            EXCHANGE,
            &Action::SetOffer {
                token: t,
                kind: TRADING,
                terms: Some(EXCHANGE_TERMS),
            },
        )
        .unwrap();
        l.push(
            VSERVER,
            &Action::SetOffer {
                token: t,
                kind: FUEL,
                terms: Some(FUEL_TERMS),
            },
        )
        .unwrap();
    }
    l.push(
        CAROL,
        &Action::SetProxies {
            token: proxied,
            proxies: proxy::TRANSFER,
        },
    )
    .unwrap();
    l.take_events();

    // Each account, twice (one also watching a token it may not hold),
    // the two services, and a reader who is not signed in.
    let mut views: Vec<View> = Vec::new();
    for user in USERS {
        views.push(snapshot(&l, user, 0, &BTreeSet::new()));
        views.push(snapshot(&l, user, 0, &BTreeSet::from([tokens[1]])));
    }
    views.push(snapshot(&l, EXCHANGE, 0, &BTreeSet::new()));
    views.push(snapshot(&l, VSERVER, 0, &BTreeSet::new()));
    views.push(snapshot(&l, 0, 0, &tokens.iter().copied().collect()));
    views.push(snapshot(&l, 0, 0, &BTreeSet::new()));

    let mut accepted = 0;
    for block in 1..=blocks {
        for _ in 0..=r.below(4) {
            let (sender, action) = match (r.below(3) != 0)
                .then(|| likely_action(&mut r, &CAST, &l))
                .flatten()
            {
                Some(chosen) => chosen,
                None => random_action(&mut r, &CAST, &tokens),
            };
            if let Ok(done) = l.push(sender, &action) {
                accepted += 1;
                let name = format!("{action:?}");
                *counts
                    .entry(name.split([' ', '{']).next().unwrap().to_string())
                    .or_default() += 1;
                if let Some(id) = done.token() {
                    if tokens.len() < 7 {
                        tokens.push(id);
                    }
                }
            }
        }
        let emitted = l.take_events();
        *counts.entry("asked".to_string()).or_default() += std::mem::take(&mut l.asked).len();

        for (audience, event) in &emitted {
            match event {
                Event::Swept { .. } => *counts.entry("swept".to_string()).or_default() += 1,
                Event::TokenRemoved { .. } => {
                    *counts.entry("removed".to_string()).or_default() += 1
                }
                _ => {}
            }
            match audience {
                Audience::Public => assert!(event.parties().is_empty(), "{event:?} is public"),
                Audience::Accounts(readers) => {
                    assert!(!readers.is_empty(), "{event:?} is to nobody");
                    assert!(readers.len() <= 64);
                    // The readers of an event are exactly the accounts
                    // it is about.
                    let parties = event.parties();
                    for reader in readers {
                        // (And, for a transfer, the issuer of a token
                        // that lets its issuer see all.)
                        let sees = matches!(event, Event::Transferred { token, .. } if {
                            l.token(*token).is_some_and(|t| t.issuer == *reader && t.flags & token_flag::ISSUER_SEES_ALL != 0)
                        });
                        assert!(parties.contains(reader) || sees, "{event:?} to {reader}");
                    }
                    for party in parties {
                        assert!(readers.contains(&party), "{event:?} not to {party}");
                    }
                }
            }
            assert!(event.data().len() <= events::MAX_EVENT_DATA);
            if let Event::Transferred { flags, .. } = event {
                if flags & flag::BY_ISSUER != 0 {
                    *counts.entry("by-issuer".to_string()).or_default() += 1;
                }
            }
            if let Event::Transferred { from, to, .. } = event {
                let label = match (
                    from.is_own(),
                    to.is_own(),
                    to.is_pending(),
                    from.is_pending(),
                ) {
                    _ if from.kind == kind::UNISSUED => "minted",
                    _ if to.kind == kind::RETIRED => "retired",
                    (true, true, _, _) => "landed",
                    (true, false, true, _) => "waits",
                    (_, true, _, true) => "left-waiting",
                    (false, true, _, _) => "withdrawn",
                    (true, false, false, _) => "deposited",
                    _ => "between-escrows",
                };
                *counts.entry(format!("moved:{label}")).or_default() += 1;
            }
            if let Event::OrdersSet { orders, .. } = event {
                if *orders & orders::FROZEN != 0 {
                    *counts.entry("frozen".to_string()).or_default() += 1;
                }
                if *orders & orders::PROVES != 0 {
                    *counts.entry("ordered".to_string()).or_default() += 1;
                }
            }
        }
        // Every merkle event is of a transfer that happened in this block.
        for proof in std::mem::take(&mut l.proofs) {
            assert!(emitted.iter().any(
                |(_, e)| matches!(e, Event::Transferred { token, from, to, amount, .. }
                if (*token, *from, *to, *amount) == (proof.0, proof.1, proof.2, proof.3))
            ));
            *counts.entry("proven".to_string()).or_default() += 1;
        }

        for view in &mut views {
            deliver(view, block, &emitted, &l);
            // The same but for the block it was read at: what the view
            // holds, read afresh as far as the view reaches.
            let fresh = View {
                since: view.since,
                moves: view.moves,
                ..snapshot_within(&l, view.me, block, &view.watched, &view.reach)
            };
            assert_eq!(*view, fresh, "seed {seed} block {block} reader {}", view.me);
            // Held as bytes between blocks, as a page holds it.
            *view = View::from_bytes(&view.to_bytes()).expect("a view reads its own bytes");
            assert_eq!(*view, fresh);
        }
        for id in &tokens {
            l.check(*id);
        }
        // Readers who start now with pages of one row and of two: by now
        // most accounts have more than that, so these views hold part of
        // their lists and must leave the rest alone.
        if [20, 60, 120].contains(&block) {
            for user in USERS.into_iter().chain([EXCHANGE, VSERVER]) {
                for limit in [1, 2] {
                    let view = snapshot_first(&l, user, block, &BTreeSet::new(), limit);
                    if view.reach != Reach::default() {
                        *counts.entry("partial-views".to_string()).or_default() += 1;
                    }
                    views.push(view);
                }
            }
        }
    }
    accepted
}

#[test]
fn query_plus_events_is_the_next_query() {
    let mut counts = std::collections::BTreeMap::new();
    let mut accepted = 0;
    for seed in 1..=400 {
        accepted += run(seed * 0x9E37_79B9_7F4A_7C15, 200, &mut counts);
    }
    // The sequences must actually do things, not only be refused: every
    // kind of action has to have succeeded many times, and funds have to
    // have moved in every way they can.
    assert!(accepted > 20_000, "only {accepted} actions were accepted");
    for kind in [
        "Create",
        "Mint",
        "Burn",
        "Transfer",
        "SetState",
        "SetOffer",
        "SetTokenConf",
        "SetIcon",
        "RemoveIcon",
        "Describe",
        "SetMark",
        "RemoveMark",
        "NameKind",
        "SetHalves",
        "Freeze",
        "SetOrder",
        "Accept",
        "SetHolder",
        "SetProxies",
        "GiveUpProxy",
        "BaseTransfer",
        "BaseSetOrder",
        "BaseSetOffer",
        "IssuerEvent",
        "Cancel",
        "Sweep",
    ] {
        let n = counts.get(kind).copied().unwrap_or(0);
        assert!(n >= 20, "{kind} succeeded only {n} times: {counts:?}");
    }
    // And many of the views held only part of what their reader had.
    let partial = counts.get("partial-views").copied().unwrap_or(0);
    assert!(
        partial >= 2_000,
        "only {partial} views held part of a list: {counts:?}"
    );
    let removed = counts.get("removed").copied().unwrap_or(0);
    assert!(
        removed >= 20,
        "only {removed} records were swept: {counts:?}"
    );
    for what in ["frozen", "ordered", "proven", "by-issuer", "asked", "swept"] {
        let n = counts.get(what).copied().unwrap_or(0);
        assert!(n >= 100, "{what} only {n} times: {counts:?}");
    }
    for way in [
        "minted",
        "retired",
        "landed",
        "waits",
        "left-waiting",
        "withdrawn",
        "deposited",
        "between-escrows",
    ] {
        let n = counts.get(&format!("moved:{way}")).copied().unwrap_or(0);
        assert!(n >= 300, "funds {way} only {n} times: {counts:?}");
    }
}
/// A NAME IS STORED ONLY AS THE EXACT CODE OF ITS TEXT: a number whose
/// text does not encode back to it is refused by `SetName` and by
/// `CreateNamed`, nothing is written or emitted, and the token can still
/// be named.
#[test]
fn a_number_that_is_no_names_code_is_not_given_as_a_name() {
    use crate::name::TokenName;
    let (mut l, t) = world();
    let gold = TokenName::parse("gold").unwrap().number();
    let stray = (1..10_000u64)
        .map(|n| gold ^ (n << 40))
        .filter_map(TokenName::from_number)
        .find(|n| !n.is_code())
        .expect("some number near a name's is no name's");
    l.take_events();
    let last = l.config().last_token;
    assert_eq!(
        l.push(
            ALICE,
            &Action::SetName {
                token: t,
                name: stray
            }
        ),
        Err(Error::BadName)
    );
    assert_eq!(
        l.push(
            ALICE,
            &Action::CreateNamed {
                precision: 2,
                max_issued: 100,
                flags: 0,
                may_proxy: 0,
                name: stray
            }
        ),
        Err(Error::BadName)
    );
    assert_eq!((l.name(t), l.named(ALICE, &stray)), (None, None));
    assert_eq!(l.config().last_token, last, "no token was made");
    assert!(l.take_events().is_empty());
    // Still to be named, with a name's code.
    let name = TokenName::parse("gold").unwrap();
    l.push(ALICE, &Action::SetName { token: t, name }).unwrap();
    assert_eq!(l.name(t), Some(name));
}

#[test]
fn an_issuer_names_its_token_once_and_no_two_of_its_tokens_alike() {
    use crate::actions::SweepItem;
    use crate::name::TokenName;
    let (mut l, t) = world();
    let name = |text: &str| TokenName::parse(text).unwrap();
    let psi = name("psi");
    // Only the token's issuer names it; a token that is not there has none.
    for sender in [BOB, SERVICE, OTHER_SERVICE] {
        assert_eq!(
            l.push(
                sender,
                &Action::SetName {
                    token: t,
                    name: psi
                }
            ),
            Err(Error::NotOwner)
        );
    }
    assert_eq!(
        l.push(
            ALICE,
            &Action::SetName {
                token: 99,
                name: psi
            }
        ),
        Err(Error::TokenNotFound)
    );
    l.take_events();

    let mut holder = snapshot(&l, ALICE, 0, &BTreeSet::new());
    let mut public = snapshot(&l, 0, 0, &BTreeSet::from([t]));
    assert_eq!(holder.tokens[&t].name, None);

    l.push(
        ALICE,
        &Action::SetName {
            token: t,
            name: psi,
        },
    )
    .unwrap();
    assert_eq!((l.name(t), l.named(ALICE, &psi)), (Some(psi), Some(t)));
    let emitted = l.take_events();
    assert_eq!(
        emitted,
        vec![(
            Audience::Public,
            Event::NameSet {
                token: t,
                name: psi
            }
        )]
    );
    for view in [&mut holder, &mut public] {
        deliver(view, 1, &emitted, &l);
        assert_eq!(view.tokens[&t].name, Some(psi));
        assert_eq!(
            *view,
            View {
                since: view.since,
                moves: view.moves,
                ..snapshot(&l, view.me, 1, &view.watched)
            }
        );
    }

    // Given once: not changed, not given again, the same or another.
    for again in [psi, name("gold"), name("open-psi")] {
        assert_eq!(
            l.push(
                ALICE,
                &Action::SetName {
                    token: t,
                    name: again
                }
            ),
            Err(Error::Named)
        );
    }

    // No two tokens of one issuer alike; a part before a hyphen tells
    // them apart (a bridge's psi of one network and its psi of another);
    // another issuer's names are its own.
    let second = token(&mut l, ALICE, 0);
    let third = token(&mut l, ALICE, 0);
    let bobs = token(&mut l, BOB, 0);
    assert_eq!(
        l.push(
            ALICE,
            &Action::SetName {
                token: second,
                name: psi
            }
        ),
        Err(Error::NameTaken)
    );
    l.push(
        ALICE,
        &Action::SetName {
            token: second,
            name: name("open-psi"),
        },
    )
    .unwrap();
    assert_eq!(
        l.push(
            ALICE,
            &Action::SetName {
                token: third,
                name: name("open-psi")
            }
        ),
        Err(Error::NameTaken)
    );
    l.push(
        ALICE,
        &Action::SetName {
            token: third,
            name: name("closed-psi"),
        },
    )
    .unwrap();
    l.push(
        BOB,
        &Action::SetName {
            token: bobs,
            name: psi,
        },
    )
    .unwrap();
    assert_eq!(
        (l.named(ALICE, &psi), l.named(BOB, &psi)),
        (Some(t), Some(bobs))
    );
    assert_eq!(l.named(ALICE, &name("closed-psi")), Some(third));

    // Created with its name: all of it or none.
    let born = |name| Action::CreateNamed {
        precision: 2,
        max_issued: 500,
        flags: 0,
        may_proxy: 0,
        name,
    };
    let before = l.config().last_token;
    assert_eq!(l.push(ALICE, &born(psi)), Err(Error::NameTaken));
    assert_eq!(l.config().last_token, before);
    let gold = l.push(ALICE, &born(name("gold"))).unwrap().token().unwrap();
    assert_eq!(
        (l.name(gold), l.named(ALICE, &name("gold"))),
        (Some(name("gold")), Some(gold))
    );

    // A cancelled token is not named. A NAME, ONCE GIVEN, IS NEVER GIVEN
    // AGAIN: also after the token that had it is cancelled and its record
    // swept, the issuer can give that name to no other token.
    let fourth = token(&mut l, BOB, 0);
    l.push(
        BOB,
        &Action::Cancel {
            token: fourth,
            days: 0,
        },
    )
    .unwrap();
    assert_eq!(
        l.push(
            BOB,
            &Action::SetName {
                token: fourth,
                name: name("gold")
            }
        ),
        Err(Error::Cancelled)
    );
    l.push(
        BOB,
        &Action::Cancel {
            token: bobs,
            days: 0,
        },
    )
    .unwrap();
    let items: Vec<SweepItem> = l
        .rows_of(bobs)
        .into_iter()
        .map(|(addr, _)| SweepItem::Row(addr))
        .chain([SweepItem::Record])
        .collect();
    l.push(BOB, &Action::Sweep { token: bobs, items }).unwrap();
    // The token is gone, and the name stays used: by a later `setName`
    // and by a token created with its name alike, with nothing written.
    assert_eq!(l.token(bobs), None);
    let fifth = token(&mut l, BOB, 0);
    assert_eq!(
        l.push(
            BOB,
            &Action::SetName {
                token: fifth,
                name: psi,
            },
        ),
        Err(Error::NameTaken)
    );
    assert_eq!(l.name(fifth), None);
    let before = l.config().last_token;
    assert_eq!(l.push(BOB, &born(psi)), Err(Error::NameTaken));
    assert_eq!(l.config().last_token, before);
    assert_eq!(
        Error::NameTaken.message(),
        "the issuer has used this name before"
    );
    // The swept token's own number is what the name was given to, for
    // good; it names no other token.
    assert_eq!(l.named(BOB, &psi), Some(bobs));
    // Another name is the issuer's to give, and another issuer's use of
    // the same name is its own.
    l.push(
        BOB,
        &Action::SetName {
            token: fifth,
            name: name("silver"),
        },
    )
    .unwrap();
    assert_eq!(l.named(BOB, &name("silver")), Some(fifth));
    assert_eq!(l.named(ALICE, &psi), Some(t));
    l.check(t);
}

#[test]
fn a_tokens_totals_count_what_changes_hands_and_what_changes_keeper_and_a_day_closes_once() {
    use crate::stats::Stats;
    const DAY: u32 = 86_400;
    let mut l = ledger();
    l.time = 20_000 * DAY + 5;
    // Alice issues 1000 into her own balance: the issuer's funds staying
    // the issuer's, in no total; she is the token's one holder.
    let t = token(&mut l, ALICE, 1000);
    let stats = |l: &MemLedger| l.token(t).unwrap().stats;
    assert_eq!(
        stats(&l),
        Stats {
            holders: 1,
            day: 20_000,
            ..Stats::default()
        }
    );
    for account in [BOB, CAROL, EXCHANGE] {
        l.push(account, &Action::Accept { token: t }).unwrap();
        l.push(
            account,
            &Action::SetState {
                token: t,
                state: State::Accept,
            },
        )
        .unwrap();
    }
    l.push(
        EXCHANGE,
        &Action::SetOffer {
            token: t,
            kind: TRADING,
            terms: Some(EXCHANGE_TERMS),
        },
    )
    .unwrap();
    assert_eq!(stats(&l).holders, 1, "accepting a token is not holding it");
    l.take_events();

    // A transfer: another account's now. Bob holds some: two holders.
    send(&mut l, ALICE, t, Addr::own(ALICE), Addr::own(BOB), 100).unwrap();
    assert_eq!(
        stats(&l),
        Stats {
            transfers: 1,
            volume: 100,
            holders: 2,
            day: 20_000,
            ..Stats::default()
        }
    );
    // Bob puts 40 into the exchange's keeping: his still, a custody move.
    let bobs = Addr::escrow(EXCHANGE, BOB, TRADING);
    send(&mut l, BOB, t, Addr::own(BOB), bobs, 40).unwrap();
    assert_eq!(
        stats(&l),
        Stats {
            transfers: 1,
            volume: 100,
            moves: 1,
            moved: 40,
            holders: 2,
            day: 20_000
        }
    );
    // The exchange fills a trade: Bob's 10 are Carol's, in its keeping: a transfer.
    let carols = Addr::escrow(EXCHANGE, CAROL, TRADING);
    send(&mut l, EXCHANGE, t, bobs, carols, 10).unwrap();
    assert_eq!(
        (stats(&l).transfers, stats(&l).volume, stats(&l).holders),
        (2, 110, 2),
        "what an app keeps for an account does not make it a holder"
    );
    // Bob sends all he has in his balance: one holder fewer, one more (Carol).
    send(&mut l, BOB, t, Addr::own(BOB), Addr::own(CAROL), 60).unwrap();
    assert_eq!(
        (stats(&l).transfers, stats(&l).volume, stats(&l).holders),
        (3, 170, 2)
    );
    assert!(
        l.take_events()
            .iter()
            .all(|(_, e)| !matches!(e, Event::DayClosed { .. })),
        "no day closed within the day"
    );
    let first_day = stats(&l);

    // TWO DAYS LATER (nothing moved in between) Carol retires 5: a
    // transfer to the issuer's retired address, and the first movement of
    // a new day: the totals as they stood at the close of the last
    // active day, in ONE public event, with what had been issued and
    // retired by then.
    l.time += 2 * DAY;
    l.push(
        CAROL,
        &Action::Burn {
            token: t,
            amount: 5,
            memo: String::new(),
        },
    )
    .unwrap();
    let closed: Vec<_> = l
        .take_events()
        .into_iter()
        .filter(|(_, e)| matches!(e, Event::DayClosed { .. }))
        .collect();
    assert_eq!(
        closed,
        vec![(
            Audience::Public,
            Event::DayClosed {
                token: t,
                day: 20_000,
                transfers: 3,
                volume: 170,
                moves: 1,
                moved: 40,
                holders: 2,
                issued: 1000,
                retired: 0
            }
        )]
    );
    assert_eq!(
        stats(&l),
        Stats {
            transfers: 4,
            volume: 175,
            day: 20_002,
            ..first_day
        }
    );
    // The same day again: no event.
    send(&mut l, ALICE, t, Addr::own(ALICE), Addr::own(BOB), 1).unwrap();
    assert!(l
        .take_events()
        .iter()
        .all(|(_, e)| !matches!(e, Event::DayClosed { .. })));

    // A day on which the token is only issued is a day of it too: the
    // mint is in no total, and closes the day before with its own
    // amount left out of what had been issued by then.
    l.time += DAY;
    let before = stats(&l);
    l.push(
        ALICE,
        &Action::Mint {
            token: t,
            amount: 7,
            memo: String::new(),
        },
    )
    .unwrap();
    let closed: Vec<_> = l
        .take_events()
        .into_iter()
        .filter_map(|(_, e)| match e {
            Event::DayClosed {
                day,
                issued,
                retired,
                transfers,
                ..
            } => Some((day, issued, retired, transfers)),
            _ => None,
        })
        .collect();
    assert_eq!(closed, vec![(20_002, 1000, 5, 5)]);
    assert_eq!(
        stats(&l),
        Stats {
            day: 20_003,
            ..before
        }
    );
    // The event's bytes are its own.
    let event = Event::DayClosed {
        token: t,
        day: 20_002,
        transfers: 5,
        volume: u128::from(u64::MAX) * 3,
        moves: 1,
        moved: 40,
        holders: 2,
        issued: 1000,
        retired: 5,
    };
    assert_eq!(
        Event::from_data(event.index(), &event.data()),
        Some(event.clone())
    );
    l.check(t);
}
