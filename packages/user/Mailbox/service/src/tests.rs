#![allow(non_snake_case)]

use crate::tables::*;
use crate::{Handled, Wrapper, MAX_LIFE};
use psibase::*;

const MAILBOX: AccountNumber = Wrapper::SERVICE;
const ALICE: AccountNumber = account!("alice");
const BOB: AccountNumber = account!("bob");
const CAROL: AccountNumber = account!("carol");
const DAVE: AccountNumber = account!("dave");
const CHAIN: AccountNumber = AccountNumber::new(0);

macro_rules! error {
    ($result:expr) => {
        $result.trace.error_text().unwrap_or_default()
    };
}

fn people(chain: &Chain) {
    for who in [ALICE, BOB, CAROL, DAVE] {
        chain.new_account(who).unwrap();
    }
}

fn root(n: u8) -> [u8; 36] {
    let mut id = [n; 36];
    id[..4].copy_from_slice(&[1, 0x70, 0x12, 0x20]);
    id
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// The answer to a query asked by `user` (None: nobody signed in).
fn ask(chain: &Chain, user: Option<AccountNumber>, query: &str) -> serde_json::Value {
    let session = user
        .map(|user| chain.login(user, MAILBOX).unwrap())
        .unwrap_or_default();
    let reply: serde_json::Value = chain.graphql_auth(MAILBOX, query, &session).unwrap();
    assert!(reply.get("errors").is_none(), "{reply}");
    reply["data"].clone()
}

/// What a refused question is answered with.
fn refused(chain: &Chain, user: Option<AccountNumber>, query: &str) -> String {
    let session = user
        .map(|user| chain.login(user, MAILBOX).unwrap())
        .unwrap_or_default();
    let reply: serde_json::Value = chain.graphql_auth(MAILBOX, query, &session).unwrap();
    assert!(reply.get("errors").is_some(), "it was answered: {reply}");
    reply["errors"].to_string()
}

fn link_of(account: AccountNumber) -> Option<Link> {
    LinkTable::with_service(MAILBOX)
        .get_index_pk()
        .get(&account)
}

fn slot(to: AccountNumber, from: AccountNumber) -> Option<Slot> {
    SlotTable::with_service(MAILBOX)
        .get_index_pk()
        .get(&(to, from))
}

fn slots() -> Vec<(AccountNumber, AccountNumber)> {
    SlotTable::with_service(MAILBOX)
        .get_index_pk()
        .iter()
        .map(|slot| (slot.to, slot.from))
        .collect()
}

/// The tests keep their own clock: a block is started AT a time they name (seconds), well after the
/// chain's first blocks.
const T0: u32 = 2_000_000_000;
fn at(chain: &Chain, seconds: u32) {
    chain.start_block_at(TimePointUSec::from_ticks(seconds as i64 * 1_000_000));
}

/// THE PACKED BYTES ARE PINNED: the page, the terminal and any second implementation write exactly
/// these. A fixed-size struct is one byte (the size of its fields) and then its fields.
#[test]
fn the_actions_pack_to_these_bytes() {
    let alice = "00b82a1b83aedf04";
    let bob = "0029a41b0b345e05";
    assert_eq!(
        (
            hex(&ALICE.value.to_le_bytes()),
            hex(&BOB.value.to_le_bytes())
        ),
        (alice.to_string(), bob.to_string())
    );
    let id = hex(&root(7));
    assert_eq!(id, format!("01701220{}", "07".repeat(32)));
    // link(root, at): 44 bytes of fields: the 36 of the id, then the host's account.
    assert_eq!(
        hex(&psio::to_pssz(&crate::action_structs::link {
            root: root(7),
            at: BOB
        })),
        format!("2c{id}{bob}")
    );
    // notify(to, expires): 12 bytes of fields.
    assert_eq!(
        hex(&psio::to_pssz(&crate::action_structs::notify {
            to: ALICE,
            expires: 0x01020304
        })),
        format!("0c{alice}04030201")
    );
    // clear(entries): one list; an entry is (from, version), 12 bytes of fields.
    let clear = psio::to_pssz(&crate::action_structs::clear {
        entries: vec![
            Handled {
                from: ALICE,
                version: 5,
            },
            Handled {
                from: BOB,
                version: 0x0a0b0c0d,
            },
        ],
    });
    assert_eq!(
        hex(&clear),
        format!("040000000400000008000000150000000c{alice}050000000c{bob}0d0c0b0a")
    );
    assert_eq!(
        hex(&psio::to_pssz(&crate::action_structs::clear {
            entries: vec![]
        })),
        "0400000004000000"
    );
    // sweep(n)
    assert_eq!(
        hex(&psio::to_pssz(&crate::action_structs::sweep { n: 64 })),
        "0440000000"
    );
    // The rows, as they are kept: 56 and 20 bytes of fields.
    assert_eq!(
        hex(&psio::to_pssz(&Link {
            account: ALICE,
            root: root(7),
            at: CHAIN,
            version: 9
        })),
        format!("38{alice}{id}000000000000000009000000")
    );
    assert_eq!(
        hex(&psio::to_pssz(&Slot {
            to: ALICE,
            from: BOB,
            expires: 9
        })),
        format!("14{alice}{bob}09000000")
    );
}

#[psibase::test_case(packages("Mailbox"))]
fn the_outbox_link(chain: psibase::Chain) -> Result<(), psibase::Error> {
    // (Blocks are started here, by the test's own clock: one block holds what is pushed between two `at`.)
    let mut chain = chain;
    chain.set_auto_block_start(false);
    people(&chain);
    let mut clock = T0;
    assert_eq!(link_of(ALICE), None);
    // Deleting a link that is not there is nothing.
    Wrapper::push_from(&chain, ALICE)
        .link([0; 36], CHAIN)
        .get()?;
    assert_eq!(link_of(ALICE), None);

    clock += 1;
    at(&chain, clock);
    Wrapper::push_from(&chain, ALICE).link(root(1), BOB).get()?;
    let first = link_of(ALICE).unwrap();
    assert_eq!((first.root, first.at), (root(1), BOB));
    assert!(first.version > 0, "the version is the block's number");
    // ONE LINK A BLOCK for an account: a second, and a delete, are refused in the same block.
    assert!(
        error!(Wrapper::push_from(&chain, ALICE).link(root(2), BOB)).contains("one link a block")
    );
    assert!(
        error!(Wrapper::push_from(&chain, ALICE).link([0; 36], CHAIN)).contains("one link a block")
    );
    // Another account's link in the same block is its own: the same version, its own row.
    Wrapper::push_from(&chain, BOB).link(root(9), CHAIN).get()?;
    assert_eq!(link_of(BOB).unwrap().version, first.version);
    assert_eq!(
        link_of(BOB).unwrap().at,
        CHAIN,
        "the zero account: the chain's own Files"
    );
    // `at` is not checked: an account that is no host, or no account at all, is taken.
    clock += 1;
    at(&chain, clock);
    Wrapper::push_from(&chain, ALICE)
        .link(root(2), account!("nobody"))
        .get()?;
    let second = link_of(ALICE).unwrap();
    assert_eq!(second.root, root(2));
    assert_eq!(second.version, first.version + 1, "the next block's number");

    // DELETED, AND LINKED AGAIN: the version does not start over. It is above every one before.
    clock += 1;
    at(&chain, clock);
    Wrapper::push_from(&chain, ALICE)
        .link([0; 36], CHAIN)
        .get()?;
    assert_eq!(link_of(ALICE), None, "a deleted link is deleted");
    // (In the block of the delete a new link is taken: the row that would refuse it is gone, and the number is still above.)
    Wrapper::push_from(&chain, ALICE).link(root(3), BOB).get()?;
    assert!(link_of(ALICE).unwrap().version > second.version);
    clock += 1;
    at(&chain, clock);
    Wrapper::push_from(&chain, ALICE)
        .link([0; 36], CHAIN)
        .get()?;
    clock += 1;
    at(&chain, clock);
    clock += 1;
    at(&chain, clock);
    Wrapper::push_from(&chain, ALICE).link(root(4), BOB).get()?;
    assert!(link_of(ALICE).unwrap().version > second.version + 2);
    Ok(())
}

#[psibase::test_case(packages("Mailbox"))]
fn the_inbox_slot(chain: psibase::Chain) -> Result<(), psibase::Error> {
    // (Blocks are started here, by the test's own clock: one block holds what is pushed between two `at`.)
    let mut chain = chain;
    chain.set_auto_block_start(false);
    people(&chain);
    let mut clock = T0;
    clock += 1;
    at(&chain, clock);
    let t = clock;
    // The refusals.
    assert!(
        error!(Wrapper::push_from(&chain, ALICE).notify(ALICE, t + 100))
            .contains("another account")
    );
    assert!(
        error!(Wrapper::push_from(&chain, ALICE).notify(account!("nobody"), t + 100))
            .contains("no such account")
    );
    assert!(error!(Wrapper::push_from(&chain, ALICE).notify(BOB, 0)).contains("after this block's"));
    assert!(
        error!(Wrapper::push_from(&chain, ALICE).notify(BOB, t.saturating_sub(5)))
            .contains("after this block's")
    );
    assert!(
        error!(Wrapper::push_from(&chain, ALICE).notify(BOB, t + 2 * MAX_LIFE))
            .contains("ninety days at most")
    );
    assert!(
        error!(Wrapper::push_from(&chain, ALICE).notify(BOB, u32::MAX))
            .contains("ninety days at most")
    );
    assert_eq!(slots(), vec![]);

    // One slot for the pair; the other direction is another slot; nobody writes one in another's name
    // (there is no argument for `from`: it is the transaction's sender).
    Wrapper::push_from(&chain, ALICE)
        .notify(BOB, t + 1000)
        .get()?;
    assert_eq!(
        slot(BOB, ALICE),
        Some(Slot {
            to: BOB,
            from: ALICE,
            expires: t + 1000
        })
    );
    assert_eq!(slot(ALICE, BOB), None);
    Wrapper::push_from(&chain, BOB)
        .notify(ALICE, t + 50)
        .get()?;
    assert_eq!(slots(), vec![(ALICE, BOB), (BOB, ALICE)]);

    // UPSERT: sent again it is the same one row with the new expiry, later or sooner; and so is the second index.
    Wrapper::push_from(&chain, ALICE)
        .notify(BOB, t + 5000)
        .get()?;
    assert_eq!(slot(BOB, ALICE).unwrap().expires, t + 5000);
    Wrapper::push_from(&chain, ALICE)
        .notify(BOB, t + 20)
        .get()?;
    assert_eq!(slot(BOB, ALICE).unwrap().expires, t + 20);
    assert_eq!(slots().len(), 2);
    let by_expiry: Vec<_> = SlotTable::with_service(MAILBOX)
        .get_index_by_expiry()
        .iter()
        .map(|slot| (slot.expires, slot.to, slot.from))
        .collect();
    assert_eq!(by_expiry, vec![(t + 20, BOB, ALICE), (t + 50, ALICE, BOB)]);

    // THE NINETY DAYS: exactly ninety is taken, a second more is not; the bound moves with the block.
    clock += 1;
    at(&chain, clock);
    let t = clock;
    Wrapper::push_from(&chain, CAROL)
        .notify(BOB, t + MAX_LIFE)
        .get()?;
    assert!(
        error!(Wrapper::push_from(&chain, CAROL).notify(ALICE, t + MAX_LIFE + 1))
            .contains("ninety days at most")
    );
    assert!(
        error!(Wrapper::push_from(&chain, CAROL).notify(ALICE, t)).contains("after this block's")
    );
    Wrapper::push_from(&chain, CAROL)
        .notify(ALICE, t + 1)
        .get()?;

    // RENEWAL OF AN EXPIRED SLOT that nobody swept: the same upsert.
    clock += 60;
    at(&chain, clock);
    let t = clock;
    assert!(
        slot(BOB, ALICE).unwrap().expires <= t,
        "it has expired and is still a row"
    );
    Wrapper::push_from(&chain, ALICE)
        .notify(BOB, t + 300)
        .get()?;
    assert_eq!(slot(BOB, ALICE).unwrap().expires, t + 300);
    Ok(())
}

#[psibase::test_case(packages("Mailbox"))]
fn a_clear_never_loses_mail(chain: psibase::Chain) -> Result<(), psibase::Error> {
    // (Blocks are started here, by the test's own clock: one block holds what is pushed between two `at`.)
    let mut chain = chain;
    chain.set_auto_block_start(false);
    people(&chain);
    let mut clock = T0;
    clock += 1;
    at(&chain, clock);
    let t = clock;
    let far = t + 100_000;
    let handled = |from, version| vec![Handled { from, version }];

    // More than 200 entries: refused. Entries that name no slot: nothing happens.
    let many: Vec<Handled> = (0..201)
        .map(|i| Handled {
            from: ALICE,
            version: i,
        })
        .collect();
    assert!(error!(Wrapper::push_from(&chain, BOB).clear(many.clone())).contains("at most 200"));
    Wrapper::push_from(&chain, BOB)
        .clear(many[..200].to_vec())
        .get()?;
    Wrapper::push_from(&chain, BOB).clear(vec![]).get()?;

    // A SENDER WITH NO LINK (its mail was told at a host, or it deleted the link): the slot is cleared.
    Wrapper::push_from(&chain, ALICE).notify(BOB, far).get()?;
    Wrapper::push_from(&chain, BOB)
        .clear(handled(ALICE, 0))
        .get()?;
    assert_eq!(slot(BOB, ALICE), None);

    clock += 1;
    at(&chain, clock);
    // ONLY THE RECEIVER CLEARS ITS SLOTS: the sender's, and a third account's, clear names slots at THEMSELVES.
    Wrapper::push_from(&chain, ALICE)
        .link(root(1), CHAIN)
        .get()?;
    let v1 = link_of(ALICE).unwrap().version;
    Wrapper::push_from(&chain, ALICE).notify(BOB, far).get()?;
    Wrapper::push_from(&chain, ALICE)
        .clear(handled(ALICE, u32::MAX))
        .get()?;
    Wrapper::push_from(&chain, ALICE)
        .clear(handled(BOB, u32::MAX))
        .get()?;
    Wrapper::push_from(&chain, CAROL)
        .clear(handled(ALICE, u32::MAX))
        .get()?;
    assert!(slot(BOB, ALICE).is_some());

    // THE LINK MOVED PAST WHAT THE RECEIVER HANDLED: the slot stays, silently.
    Wrapper::push_from(&chain, BOB)
        .clear(handled(ALICE, v1 - 1))
        .get()?;
    assert!(
        slot(BOB, ALICE).is_some(),
        "below the link's version: something new is under it"
    );
    clock += 1;
    at(&chain, clock);
    Wrapper::push_from(&chain, ALICE)
        .link(root(2), CHAIN)
        .get()?;
    let v2 = link_of(ALICE).unwrap().version;
    assert!(v2 > v1);
    Wrapper::push_from(&chain, BOB)
        .clear(handled(ALICE, v1))
        .get()?;
    assert!(
        slot(BOB, ALICE).is_some(),
        "bob handled v1; alice is at v2: the clear does nothing"
    );
    // AT the link's version, and above it: cleared.
    Wrapper::push_from(&chain, BOB)
        .clear(handled(ALICE, v2))
        .get()?;
    assert_eq!(slot(BOB, ALICE), None);
    Wrapper::push_from(&chain, ALICE).notify(BOB, far).get()?;
    Wrapper::push_from(&chain, BOB)
        .clear(handled(ALICE, v2 + 1000))
        .get()?;
    assert_eq!(slot(BOB, ALICE), None);

    // THE ORDER THAT LOST MAIL WHEN A VERSION COULD START OVER, exactly: alice's link is at v; bob reads it
    // and sends clear(alice, v); BEFORE IT LANDS alice deletes her link, links again with new mail, and
    // notifies. Then bob's clear lands. The new link's version is the block's number, above v, so the slot
    // stays and bob looks again.
    clock += 1;
    at(&chain, clock);
    Wrapper::push_from(&chain, ALICE)
        .link(root(3), CHAIN)
        .get()?;
    Wrapper::push_from(&chain, ALICE).notify(BOB, far).get()?;
    let v = link_of(ALICE).unwrap().version;
    clock += 1;
    at(&chain, clock);
    Wrapper::push_from(&chain, ALICE)
        .link([0; 36], CHAIN)
        .get()?;
    assert_eq!(link_of(ALICE), None);
    Wrapper::push_from(&chain, ALICE)
        .link(root(4), CHAIN)
        .get()?;
    Wrapper::push_from(&chain, ALICE).notify(BOB, far).get()?;
    let again = link_of(ALICE).unwrap().version;
    assert!(
        again > v,
        "a link written after a delete is above every version before it ({again} > {v})"
    );
    Wrapper::push_from(&chain, BOB)
        .clear(handled(ALICE, v))
        .get()?;
    assert!(
        slot(BOB, ALICE).is_some(),
        "the notice for the new mail is still there"
    );
    // A delete alone (no new link): what bob handled is all there was, and the slot goes.
    clock += 1;
    at(&chain, clock);
    Wrapper::push_from(&chain, ALICE)
        .link([0; 36], CHAIN)
        .get()?;
    Wrapper::push_from(&chain, BOB)
        .clear(handled(ALICE, v))
        .get()?;
    assert_eq!(slot(BOB, ALICE), None);

    // ONE CLEAR, SEVERAL SENDERS: each entry by its own rule, none stops the others.
    clock += 1;
    at(&chain, clock);
    Wrapper::push_from(&chain, ALICE)
        .link(root(5), CHAIN)
        .get()?;
    Wrapper::push_from(&chain, CAROL)
        .link(root(6), CHAIN)
        .get()?;
    let v = link_of(ALICE).unwrap().version;
    for from in [ALICE, CAROL, DAVE] {
        Wrapper::push_from(&chain, from).notify(BOB, far).get()?;
    }
    Wrapper::push_from(&chain, BOB)
        .clear(vec![
            Handled {
                from: ALICE,
                version: v,
            },
            Handled {
                from: CAROL,
                version: v - 1,
            },
            Handled {
                from: DAVE,
                version: 0,
            },
            Handled {
                from: MAILBOX,
                version: 0,
            },
        ])
        .get()?;
    assert_eq!(slots(), vec![(BOB, CAROL)]);
    Ok(())
}

#[psibase::test_case(packages("Mailbox"))]
fn the_sweep(chain: psibase::Chain) -> Result<(), psibase::Error> {
    // (Blocks are started here, by the test's own clock: one block holds what is pushed between two `at`.)
    let mut chain = chain;
    chain.set_auto_block_start(false);
    people(&chain);
    let mut clock = T0;
    clock += 1;
    at(&chain, clock);
    let t = clock;
    assert!(error!(Wrapper::push_from(&chain, DAVE).sweep(65)).contains("at most 64"));
    Wrapper::push_from(&chain, DAVE).sweep(64).get()?;
    // Four slots, expiring in this order: (bob, alice) +10, (carol, alice) +20, (alice, bob) +30, (alice, carol) +5000.
    Wrapper::push_from(&chain, ALICE)
        .notify(BOB, t + 10)
        .get()?;
    Wrapper::push_from(&chain, ALICE)
        .notify(CAROL, t + 20)
        .get()?;
    Wrapper::push_from(&chain, BOB)
        .notify(ALICE, t + 30)
        .get()?;
    Wrapper::push_from(&chain, CAROL)
        .notify(ALICE, t + 5000)
        .get()?;
    // None has expired: a sweep by anybody deletes nothing.
    Wrapper::push_from(&chain, DAVE).sweep(63).get()?;
    assert_eq!(slots().len(), 4);

    // Three have expired. THE OLDEST FIRST, AND NO MORE THAN n; an account that is neither party sweeps.
    clock += 100;
    at(&chain, clock);
    Wrapper::push_from(&chain, DAVE).sweep(0).get()?;
    assert_eq!(slots().len(), 4);
    Wrapper::push_from(&chain, DAVE).sweep(1).get()?;
    assert_eq!(
        slots(),
        vec![(ALICE, BOB), (ALICE, CAROL), (CAROL, ALICE)],
        "the one that expired first went"
    );
    clock += 1;
    at(&chain, clock);
    Wrapper::push_from(&chain, DAVE).sweep(1).get()?;
    assert_eq!(slots(), vec![(ALICE, BOB), (ALICE, CAROL)]);
    // The one that has not expired is never swept, however many are asked for.
    Wrapper::push_from(&chain, DAVE).sweep(64).get()?;
    assert_eq!(slots(), vec![(ALICE, CAROL)]);
    // A slot that expires exactly at the block's time has expired.
    clock += 1;
    at(&chain, clock);
    let t = clock;
    Wrapper::push_from(&chain, BOB).notify(CAROL, t + 1).get()?;
    clock += 1;
    at(&chain, clock);
    Wrapper::push_from(&chain, DAVE).sweep(64).get()?;
    assert_eq!(slots(), vec![(ALICE, CAROL)]);
    Ok(())
}

#[psibase::test_case(packages("Mailbox"))]
fn who_is_answered_what(chain: psibase::Chain) -> Result<(), psibase::Error> {
    // (Blocks are started here, by the test's own clock: one block holds what is pushed between two `at`.)
    let mut chain = chain;
    chain.set_auto_block_start(false);
    people(&chain);
    let mut clock = T0;
    clock += 1;
    at(&chain, clock);
    let t = clock;
    Wrapper::push_from(&chain, ALICE).link(root(1), BOB).get()?;
    Wrapper::push_from(&chain, CAROL)
        .link(root(2), CHAIN)
        .get()?;
    let v = link_of(ALICE).unwrap().version;
    Wrapper::push_from(&chain, ALICE)
        .notify(BOB, t + 1000)
        .get()?;
    Wrapper::push_from(&chain, CAROL)
        .notify(BOB, t + 30)
        .get()?;
    Wrapper::push_from(&chain, BOB)
        .notify(DAVE, t + 1000)
        .get()?;
    clock += 1;
    at(&chain, clock);

    // mySlots: the asker's own, by `from`. Nobody signed in: none. Another account sees only its own.
    let mine = r#"query { mySlots { slots { from expires } hasNextPage endCursor } }"#;
    assert_eq!(
        ask(&chain, Some(BOB), mine)["mySlots"],
        serde_json::json!({ "slots": [{ "from": "alice", "expires": t + 1000 }, { "from": "carol", "expires": t + 30 }], "hasNextPage": false, "endCursor": "carol" })
    );
    assert_eq!(
        ask(&chain, Some(DAVE), mine)["mySlots"]["slots"],
        serde_json::json!([{ "from": "bob", "expires": t + 1000 }])
    );
    assert_eq!(
        ask(&chain, Some(ALICE), mine)["mySlots"]["slots"],
        serde_json::json!([])
    );
    assert_eq!(
        ask(&chain, None, mine)["mySlots"],
        serde_json::json!({ "slots": [], "hasNextPage": false, "endCursor": "" })
    );
    // By pages.
    let page = ask(
        &chain,
        Some(BOB),
        r#"query { mySlots(first: 1) { slots { from } hasNextPage endCursor } }"#,
    );
    assert_eq!(
        page["mySlots"],
        serde_json::json!({ "slots": [{ "from": "alice" }], "hasNextPage": true, "endCursor": "alice" })
    );
    let page = ask(
        &chain,
        Some(BOB),
        r#"query { mySlots(first: 1, after: "alice") { slots { from } hasNextPage endCursor } }"#,
    );
    assert_eq!(
        page["mySlots"],
        serde_json::json!({ "slots": [{ "from": "carol" }], "hasNextPage": false, "endCursor": "carol" })
    );
    assert!(refused(
        &chain,
        Some(BOB),
        r#"query { mySlots(after: "Not A Name") { hasNextPage } }"#
    )
    .contains("not a page's end"));

    // sentSlot: the asker's own slot AT another. Nobody else's is to be had: there is no argument for it.
    let sent = |to: &str| format!(r#"query {{ sentSlot(to: "{to}") {{ to expires }} }}"#);
    assert_eq!(
        ask(&chain, Some(ALICE), &sent("bob"))["sentSlot"],
        serde_json::json!({ "to": "bob", "expires": t + 1000 })
    );
    assert_eq!(
        ask(&chain, Some(ALICE), &sent("carol"))["sentSlot"],
        serde_json::Value::Null
    );
    assert_eq!(
        ask(&chain, Some(DAVE), &sent("bob"))["sentSlot"],
        serde_json::Value::Null,
        "dave holds none at bob; alice's is not his to see"
    );
    assert_eq!(
        ask(&chain, None, &sent("bob"))["sentSlot"],
        serde_json::Value::Null
    );

    // link: to the account itself, and to an account holding a slot FROM it that has not expired.
    let link = |account: &str| {
        format!(r#"query {{ link(account: "{account}") {{ account root at version }} }}"#)
    };
    let alices =
        serde_json::json!({ "account": "alice", "root": hex(&root(1)), "at": "bob", "version": v });
    assert_eq!(ask(&chain, Some(ALICE), &link("alice"))["link"], alices);
    assert_eq!(
        ask(&chain, Some(BOB), &link("alice"))["link"],
        alices,
        "bob holds a slot from alice"
    );
    assert_eq!(
        ask(&chain, Some(BOB), &link("carol"))["link"],
        serde_json::json!({ "account": "carol", "root": hex(&root(2)), "at": "", "version": v })
    );
    // A THIRD ACCOUNT CANNOT READ A LINK; nor can the one the owner RECEIVES from (the slot runs the other
    // way); nor anybody not signed in. "No link" and "not yours to read" are answered alike.
    assert_eq!(
        ask(&chain, Some(DAVE), &link("alice"))["link"],
        serde_json::Value::Null
    );
    assert_eq!(
        ask(&chain, Some(CAROL), &link("alice"))["link"],
        serde_json::Value::Null
    );
    assert_eq!(
        ask(&chain, Some(ALICE), &link("carol"))["link"],
        serde_json::Value::Null
    );
    assert_eq!(
        ask(&chain, None, &link("alice"))["link"],
        serde_json::Value::Null
    );
    assert_eq!(
        ask(&chain, Some(DAVE), &link("bob"))["link"],
        serde_json::Value::Null,
        "dave holds a slot from bob, who has no link"
    );
    assert_eq!(
        ask(&chain, Some(BOB), &link("bob"))["link"],
        serde_json::Value::Null
    );

    // links: those of the list the asker may read, in the order asked; at most 64.
    let links =
        r#"query { links(accounts: ["carol", "dave", "alice", "bob", "Not A Name"]) { account } }"#;
    assert_eq!(
        ask(&chain, Some(BOB), links)["links"],
        serde_json::json!([{ "account": "carol" }, { "account": "alice" }])
    );
    assert_eq!(
        ask(&chain, Some(DAVE), links)["links"],
        serde_json::json!([])
    );
    assert_eq!(
        ask(&chain, Some(ALICE), links)["links"],
        serde_json::json!([{ "account": "alice" }])
    );
    assert_eq!(ask(&chain, None, links)["links"], serde_json::json!([]));
    let many = format!(
        r#"query {{ links(accounts: [{}]) {{ account }} }}"#,
        vec![r#""alice""#; 65].join(", ")
    );
    assert!(refused(&chain, Some(BOB), &many).contains("at most 64"));
    assert!(refused(&chain, None, &many).contains("at most 64"));

    // PAST ITS EXPIRY A SLOT IS ANSWERED BY NO QUERY, swept or not, and it no longer opens the link.
    clock += 60;
    at(&chain, clock);
    assert!(
        slot(BOB, CAROL).is_some(),
        "carol's slot at bob has expired and is still a row"
    );
    assert_eq!(
        ask(&chain, Some(BOB), mine)["mySlots"]["slots"],
        serde_json::json!([{ "from": "alice", "expires": t + 1000 }])
    );
    assert_eq!(
        ask(&chain, Some(CAROL), &sent("bob"))["sentSlot"],
        serde_json::Value::Null
    );
    assert_eq!(
        ask(&chain, Some(BOB), &link("carol"))["link"],
        serde_json::Value::Null
    );
    assert_eq!(
        ask(&chain, Some(CAROL), &link("carol"))["link"]["account"],
        "carol",
        "her own she always reads"
    );
    // CLEARED: the receiver no longer reads the sender's link.
    Wrapper::push_from(&chain, BOB)
        .clear(vec![Handled {
            from: ALICE,
            version: v,
        }])
        .get()?;
    clock += 1;
    at(&chain, clock);
    assert_eq!(
        ask(&chain, Some(BOB), &link("alice"))["link"],
        serde_json::Value::Null
    );
    assert_eq!(
        ask(&chain, Some(ALICE), &sent("bob"))["sentSlot"],
        serde_json::Value::Null,
        "what tells alice to notify again"
    );
    Ok(())
}
