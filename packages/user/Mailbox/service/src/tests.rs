#![allow(non_snake_case)]

use crate::tables::*;
use crate::{Handled, Wrapper, MAX_LIFE, MAX_OWN_EXPIRED};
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

/// The same question ASKED THROUGH ANOTHER APP'S HOST (`/proxy/mailbox/...` at `through`, where `user`
/// is signed in): what another app's page can do with its user's session. The node hands it on as a
/// request from nobody and marks it (`X-Psibase-Via`); the query service answers such a request as
/// nobody. `forged`: the client also writes that header itself. The whole reply's `data`.
fn passed_on(
    chain: &Chain,
    through: AccountNumber,
    user: AccountNumber,
    query: &str,
) -> serde_json::Value {
    let session = chain.login(user, through).unwrap();
    let body = HttpBody::graphql(query);
    let reply = chain
        .http(&HttpRequest {
            host: format!("{through}.psibase.io"),
            method: "POST".into(),
            target: format!("/proxy/{MAILBOX}/graphql").into(),
            contentType: body.contentType,
            body: body.body,
            headers: vec![HttpHeader::new(
                "Authorization",
                &format!("Bearer {session}"),
            )],
        })
        .unwrap();
    assert_eq!(
        reply.status,
        200,
        "{}",
        String::from_utf8_lossy(&reply.body)
    );
    let reply: serde_json::Value = serde_json::from_slice(&reply.body).unwrap();
    assert!(reply.get("errors").is_none(), "{reply}");
    reply["data"].clone()
}

/// A question asked of the service's own host by a client that WRITES THE NODE'S MARK ITSELF: the node
/// takes the header off whatever a client sent, so it changes nothing (a client can neither forge the
/// mark nor be made nobody by it). The whole reply's `data`.
fn with_a_forged_mark(chain: &Chain, user: AccountNumber, query: &str) -> serde_json::Value {
    let session = chain.login(user, MAILBOX).unwrap();
    let body = HttpBody::graphql(query);
    let reply = chain
        .http(&HttpRequest {
            host: format!("{MAILBOX}.psibase.io"),
            method: "POST".into(),
            target: "/graphql".into(),
            contentType: body.contentType,
            body: body.body,
            headers: vec![
                HttpHeader::new("Authorization", &format!("Bearer {session}")),
                HttpHeader::new("X-Psibase-Via", "another"),
            ],
        })
        .unwrap();
    assert_eq!(reply.status, 200);
    let reply: serde_json::Value = serde_json::from_slice(&reply.body).unwrap();
    reply["data"].clone()
}

/// What this service's rows are billed as, in all: each row of the chain's state under the service's
/// own prefix, by the node's rule for a row (`psibase::storage_cost` of its key and value).
fn billed(chain: &Chain) -> u64 {
    let prefix = psio::to_key(&MAILBOX);
    chain
        .database_rows(DbId::Service)
        .iter()
        .filter(|(key, _)| key.starts_with(&prefix))
        .map(|(key, value)| psibase::storage_cost(key.len() as u64, *value as u64))
        .sum()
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

/// Every slot there is, as (to, from), IN THE ORDER OF THE NAMES. The table keeps them by the accounts'
/// numbers, which is not the order of the alphabet (carol's number is below bob's); the tests that read
/// this ask WHICH slots there are, and say it in an order a reader can check without the numbers. The
/// tests of the table's own order read the index or the query (`the_limits_of_a_page_of_slots`).
fn slots() -> Vec<(AccountNumber, AccountNumber)> {
    let mut all: Vec<(AccountNumber, AccountNumber)> = SlotTable::with_service(MAILBOX)
        .get_index_pk()
        .iter()
        .map(|slot| (slot.to, slot.from))
        .collect();
    all.sort_by_key(|(to, from)| (to.to_string(), from.to_string()));
    all
}

/// The tests keep their own clock: a block is started AT a time they name (seconds), well after the
/// chain's first blocks.
const T0: u32 = 2_000_000_000;
fn at(chain: &Chain, seconds: u32) {
    chain.start_block_at(psibase::BlockTime::from_ticks(seconds));
}

/// THE PACKED BYTES ARE PINNED: the page, the terminal and any second implementation write exactly
/// these. A fixed-size struct is one byte (the size of its fields) and then its fields.
#[test]
fn the_actions_pack_to_these_bytes() {
    // The two accounts' numbers, least significant byte first. From doc/consensus/vectors/account-names.json
    // (alice 0x09178f0000000000, bob 0x5c5dc00000000000), which the tree's Python coder
    // (programs/psinode/tests/name.py) gives too; not from the code that packs them here.
    let alice = "00000000008f1709";
    let bob = "0000000000c05d5c";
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

    // THE ORDER IS BY THE NUMBER, NOT BY ITS LOW BYTE: two expiries on either side of a byte's edge
    // (…ff and …00 above it). The earlier one is first in the index, and it alone has expired between them.
    clock += 1;
    at(&chain, clock);
    let edge = (clock | 0xff) + 0x100;
    assert_eq!((edge & 0xff, (edge + 1) & 0xff), (0xff, 0));
    Wrapper::push_from(&chain, DAVE)
        .notify(BOB, edge + 1)
        .get()?;
    Wrapper::push_from(&chain, DAVE).notify(CAROL, edge).get()?;
    let by_expiry: Vec<_> = SlotTable::with_service(MAILBOX)
        .get_index_by_expiry()
        .iter()
        .map(|slot| (slot.expires, slot.to))
        .collect();
    assert_eq!(by_expiry[..2], [(edge, CAROL), (edge + 1, BOB)]);
    at(&chain, edge);
    Wrapper::push_from(&chain, ALICE).sweep(64).get()?;
    assert_eq!(slots(), vec![(ALICE, CAROL), (BOB, DAVE)]);
    Ok(())
}

/// EXPIRY HAS OWNERS WITH A REASON: a clear, the receiver's own transaction, also takes away up to 8
/// expired slots at the receiver, and nothing of anybody else's or anything that has not expired.
#[psibase::test_case(packages("Mailbox"))]
fn a_clear_takes_the_receivers_own_expired_slots(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let mut chain = chain;
    chain.set_auto_block_start(false);
    people(&chain);
    // Eleven senders, in the order of the key (an account's number, not its name's letters): which eight
    // a clear takes is said below by their places in this order, whatever numbers the names have.
    let mut senders: Vec<AccountNumber> = (0..11)
        .map(|i| AccountNumber::from_exact(&format!("sender{}", (b'a' + i as u8) as char)).unwrap())
        .collect();
    senders.sort_by_key(|sender| sender.value);
    for sender in &senders {
        chain.new_account(*sender).unwrap();
    }
    assert_eq!(MAX_OWN_EXPIRED, 8);
    let mut clock = T0;
    clock += 1;
    at(&chain, clock);
    let t = clock;
    // Eleven slots at bob that will have expired; one at bob that will not (alice's); one expired at carol.
    for sender in &senders {
        Wrapper::push_from(&chain, *sender)
            .notify(BOB, t + 10)
            .get()?;
    }
    Wrapper::push_from(&chain, ALICE)
        .notify(BOB, t + 5000)
        .get()?;
    Wrapper::push_from(&chain, ALICE)
        .notify(CAROL, t + 10)
        .get()?;
    assert_eq!(slots().len(), 13);
    // Before they expire a clear of nothing deletes nothing.
    Wrapper::push_from(&chain, BOB).clear(vec![]).get()?;
    assert_eq!(slots().len(), 13);

    clock += 100;
    at(&chain, clock);
    // Another account's clear takes none of bob's.
    Wrapper::push_from(&chain, DAVE).clear(vec![]).get()?;
    assert_eq!(slots().len(), 13);
    // Bob's clear, naming nothing: EIGHT of his expired ones go, the first by `from` (the eight lowest
    // numbers of the eleven); the rest wait.
    Wrapper::push_from(&chain, BOB).clear(vec![]).get()?;
    let mut left = vec![(BOB, ALICE)];
    left.extend(senders[8..].iter().map(|sender| (BOB, *sender)));
    left.push((CAROL, ALICE));
    left.sort_by_key(|(to, from)| (to.to_string(), from.to_string()));
    assert_eq!(slots(), left, "eight went; carol's and the live one stay");
    // The next clear (in the next block: the same transaction twice in one is a duplicate) takes the
    // other three, and the entry it names by the ordinary rule. The live slot is never taken this way.
    clock += 1;
    at(&chain, clock);
    Wrapper::push_from(&chain, BOB).clear(vec![]).get()?;
    assert_eq!(slots(), vec![(BOB, ALICE), (CAROL, ALICE)]);
    clock += 1;
    at(&chain, clock);
    Wrapper::push_from(&chain, BOB).clear(vec![]).get()?;
    assert_eq!(slots(), vec![(BOB, ALICE), (CAROL, ALICE)]);
    // An expired slot is replaced by its sender's next notify: the same rows, nothing added.
    let before = billed(&chain);
    Wrapper::push_from(&chain, ALICE)
        .notify(CAROL, clock + 50)
        .get()?;
    assert_eq!(billed(&chain), before);
    assert_eq!(slot(CAROL, ALICE).unwrap().expires, clock + 50);
    Ok(())
}

/// One action sent straight to the service with `data` as its packed arguments, whatever they are: the
/// error it ended with ("" for none).
fn raw(chain: &Chain, sender: AccountNumber, method: &str, data: Vec<u8>) -> String {
    let mut transaction = Transaction {
        tapos: Default::default(),
        actions: vec![Action {
            sender,
            service: MAILBOX,
            method: MethodNumber::from(method),
            rawData: data.into(),
        }],
        claims: vec![],
    };
    chain.fill_tapos(&mut transaction, 2);
    let trace = chain.push(&SignedTransaction {
        transaction: psio::pssz::Nested::new(&transaction).unwrap(),
        proofs: Default::default(),
        subjectiveData: None,
    });
    trace
        .error
        .map(|error| error.to_string())
        .unwrap_or_default()
}

/// What the page and the plugin never send, sent straight to the service.
#[psibase::test_case(packages("Mailbox"))]
fn what_only_a_script_would_send(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let mut chain = chain;
    chain.set_auto_block_start(false);
    people(&chain);
    let mut clock = T0;
    clock += 1;
    at(&chain, clock);
    // NO EVENTS. The service declares none (so it has no way to emit one), and after everything below
    // it has no row in the database events are written to.
    let schema = <Wrapper as psibase::ToServiceSchema>::schema();
    assert!(schema.history.is_empty() && schema.merkle.is_empty());
    assert_eq!(schema.actions.len(), 4, "link, notify, clear, sweep");
    let written = |chain: &Chain| {
        let prefix = psio::to_key(&MAILBOX);
        chain
            .database_rows(DbId::WriteOnly)
            .iter()
            .filter(|(key, _)| key.starts_with(&prefix))
            .count()
    };
    assert_eq!(written(&chain), 0);

    // A ROOT OF ANOTHER LENGTH THAN 36 BYTES is no `link`: 35 and 37 bytes, each packed as the 36 are (a
    // byte of size, the root, the host's account), are refused and write nothing. The 36 so packed are taken.
    let packed = |length: usize| {
        let mut data = vec![(length + 8) as u8];
        data.extend(std::iter::repeat(7u8).take(length));
        data.extend(BOB.value.to_le_bytes());
        data
    };
    assert_eq!(
        packed(36),
        psio::to_pssz(&crate::action_structs::link {
            root: [7; 36],
            at: BOB
        })
    );
    for length in [0, 35, 37, 72] {
        assert_ne!(
            raw(&chain, ALICE, "link", packed(length)),
            "",
            "{length} bytes"
        );
        assert_eq!(link_of(ALICE), None, "{length} bytes");
    }
    assert_ne!(raw(&chain, ALICE, "link", vec![]), "");
    assert_eq!(raw(&chain, ALICE, "link", packed(36)), "");
    assert_eq!(link_of(ALICE).unwrap().root, [7; 36]);
    let v = link_of(ALICE).unwrap().version;

    // THE SAME SLOT NAMED TWICE IN ONE CLEAR: deleted once, and the second naming is of a slot that is
    // not there (nothing happens). So is one named with a version that clears and one that does not.
    let far = clock + 100_000;
    Wrapper::push_from(&chain, ALICE).notify(BOB, far).get()?;
    Wrapper::push_from(&chain, CAROL).notify(BOB, far).get()?;
    let named = |from, version| Handled { from, version };
    Wrapper::push_from(&chain, BOB)
        .clear(vec![named(ALICE, v), named(ALICE, v), named(ALICE, 0)])
        .get()?;
    assert_eq!(slots(), vec![(BOB, CAROL)]);
    clock += 1;
    at(&chain, clock);
    Wrapper::push_from(&chain, ALICE).notify(BOB, far).get()?;
    // Below the link's version first, then at it: the first does nothing, the second clears.
    Wrapper::push_from(&chain, BOB)
        .clear(vec![
            named(ALICE, v - 1),
            named(ALICE, v),
            named(CAROL, 0),
            named(CAROL, 0),
        ])
        .get()?;
    assert_eq!(slots(), vec![]);

    // After a link, notifies, clears and a sweep: still nothing written where events go.
    Wrapper::push_from(&chain, DAVE).sweep(64).get()?;
    assert_eq!(written(&chain), 0);
    Ok(())
}

/// `mySlots` BY PAGES, AT ITS LIMITS: a page is 100 slots at most whatever is asked for, and ends after
/// 400 rows read, expired ones among them (they are read and not given).
#[psibase::test_case(packages("Mailbox"))]
fn the_limits_of_a_page_of_slots(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let mut chain = chain;
    chain.set_auto_block_start(false);
    people(&chain);
    let mut clock = T0;
    clock += 1;
    at(&chain, clock);
    // 415 senders, in the order of the key (an account's number, not its name's letters).
    let mut senders: Vec<AccountNumber> = (0..415)
        .map(|i| {
            let letter = |n: usize| (b'a' + (n % 26) as u8) as char;
            AccountNumber::from_exact(&format!(
                "u{}{}{}",
                letter(i / 676),
                letter(i / 26),
                letter(i)
            ))
            .unwrap()
        })
        .collect();
    senders.sort_by_key(|sender| sender.value);
    for (i, sender) in senders.iter().enumerate() {
        if i % 40 == 0 {
            clock += 1;
            at(&chain, clock);
        }
        chain.new_account(*sender).unwrap();
    }
    clock += 1;
    at(&chain, clock);
    let t = clock;
    for (i, sender) in senders.iter().enumerate() {
        if i % 40 == 0 {
            clock += 1;
            at(&chain, clock);
        }
        Wrapper::push_from(&chain, *sender)
            .notify(BOB, t + 1000)
            .get()?;
    }
    let names = |page: &serde_json::Value| -> Vec<String> {
        page["slots"]
            .as_array()
            .unwrap()
            .iter()
            .map(|slot| slot["from"].as_str().unwrap().to_string())
            .collect()
    };
    let name = |i: usize| senders[i].to_string();

    // ALL LIVE: 500 asked for, 100 given, the first hundred by the key; and the page after it.
    let page = ask(
        &chain,
        Some(BOB),
        r#"query { mySlots(first: 500) { slots { from } hasNextPage endCursor } }"#,
    )["mySlots"]
        .clone();
    assert_eq!(names(&page), (0..100).map(name).collect::<Vec<_>>());
    assert_eq!(
        (page["hasNextPage"].clone(), page["endCursor"].clone()),
        (true.into(), name(99).into())
    );
    let page = ask(&chain, Some(BOB), &format!(r#"query {{ mySlots(first: 4000000000, after: "{}") {{ slots {{ from }} hasNextPage }} }}"#, name(99)))["mySlots"].clone();
    assert_eq!(names(&page), (100..200).map(name).collect::<Vec<_>>());
    // None asked for is the same hundred; `first: 0` is one.
    let page = ask(&chain, Some(BOB), r#"query { mySlots { slots { from } } }"#)["mySlots"].clone();
    assert_eq!(names(&page).len(), 100);
    let page = ask(
        &chain,
        Some(BOB),
        r#"query { mySlots(first: 0) { slots { from } hasNextPage } }"#,
    )["mySlots"]
        .clone();
    assert_eq!(
        (names(&page), page["hasNextPage"].clone()),
        (vec![name(0)], true.into())
    );

    // THE LAST FIVE STAY LIVE; THE 410 BEFORE THEM EXPIRE and nobody sweeps. A page reads 400 rows, gives
    // none of them, and says where it stopped; the page after it reads the other ten and gives the five.
    for sender in &senders[410..] {
        Wrapper::push_from(&chain, *sender)
            .notify(BOB, t + 100_000)
            .get()?;
    }
    clock = t + 2000;
    at(&chain, clock);
    assert_eq!(slots().len(), 415, "expired and still rows");
    let page = ask(
        &chain,
        Some(BOB),
        r#"query { mySlots { slots { from } hasNextPage endCursor } }"#,
    )["mySlots"]
        .clone();
    assert_eq!(
        page,
        serde_json::json!({ "slots": [], "hasNextPage": true, "endCursor": name(399) })
    );
    let page = ask(
        &chain,
        Some(BOB),
        &format!(
            r#"query {{ mySlots(after: "{}") {{ slots {{ from }} hasNextPage endCursor }} }}"#,
            name(399)
        ),
    )["mySlots"]
        .clone();
    assert_eq!(names(&page), (410..415).map(name).collect::<Vec<_>>());
    assert_eq!(
        (page["hasNextPage"].clone(), page["endCursor"].clone()),
        (false.into(), name(414).into())
    );
    Ok(())
}

/// WHAT THE ROWS ARE BILLED AS, measured (the node's count, `psibase::storage_cost`): the figure the
/// consent words say. A slot is two rows: the row and its entry in the index by expiry.
#[psibase::test_case(packages("Mailbox"))]
fn what_a_slot_and_a_link_are_billed_as(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let mut chain = chain;
    chain.set_auto_block_start(false);
    people(&chain);
    let mut clock = T0;
    clock += 1;
    at(&chain, clock);
    let empty = billed(&chain);
    Wrapper::push_from(&chain, ALICE)
        .notify(BOB, clock + 1000)
        .get()?;
    let slot = billed(&chain) - empty;
    Wrapper::push_from(&chain, ALICE)
        .link(root(1), CHAIN)
        .get()?;
    let link = billed(&chain) - empty - slot;
    println!("billed bytes: a slot {slot}, a link {link}");
    assert_eq!((slot, link), (SLOT_BILLED, LINK_BILLED));
    // Renewed: the same; cleared, and the link deleted: all of it is gone.
    clock += 1;
    at(&chain, clock);
    Wrapper::push_from(&chain, ALICE)
        .notify(BOB, clock + 2000)
        .get()?;
    assert_eq!(billed(&chain), empty + slot + link);
    Wrapper::push_from(&chain, BOB)
        .clear(vec![Handled {
            from: ALICE,
            version: u32::MAX,
        }])
        .get()?;
    Wrapper::push_from(&chain, ALICE)
        .link([0; 36], CHAIN)
        .get()?;
    assert_eq!(billed(&chain), empty);
    Ok(())
}
/// A slot: the row (a key of 27 bytes, 21 of value) and its entry in the index (a key of 31, 17 of
/// value): 48 bytes each, each billed as 69. A link: one row (a key of 19, 57 of value), 76 bytes.
const SLOT_BILLED: u64 = 138;
const LINK_BILLED: u64 = 110;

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

    // A REQUEST ANOTHER APP'S PAGE PASSED ON IS ANSWERED AS NOBODY, whoever is signed in at that app:
    // each of the four questions that was just answered to bob and to alice says nothing when it comes
    // through another app's host. (Otherwise any app could read its user's slots, and so who writes to
    // them, without the user being asked.)
    let other = account!("accounts");
    assert_eq!(
        ask(&chain, Some(BOB), mine)["mySlots"]["slots"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    assert_eq!(
        passed_on(&chain, other, BOB, mine)["mySlots"],
        serde_json::json!({ "slots": [], "hasNextPage": false, "endCursor": "" })
    );
    assert_eq!(
        ask(&chain, Some(ALICE), &sent("bob"))["sentSlot"]["to"],
        "bob"
    );
    assert_eq!(
        passed_on(&chain, other, ALICE, &sent("bob"))["sentSlot"],
        serde_json::Value::Null
    );
    assert_eq!(
        passed_on(&chain, other, BOB, &link("alice"))["link"],
        serde_json::Value::Null
    );
    assert_eq!(
        passed_on(&chain, other, ALICE, &link("alice"))["link"],
        serde_json::Value::Null,
        "not even her own"
    );
    assert_eq!(
        passed_on(&chain, other, BOB, links)["links"],
        serde_json::json!([])
    );
    // The mark is the node's: one a client writes itself is taken off, and bob is still bob.
    assert_eq!(
        with_a_forged_mark(&chain, BOB, mine)["mySlots"],
        ask(&chain, Some(BOB), mine)["mySlots"]
    );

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
