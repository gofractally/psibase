//! A REDEMPTION THE BOOKS CANNOT CARRY IS HELD BACK, AND IT SHOWS.
//!
//! WHAT A REDEMPTION IS. Bytes removed in a transaction whose payer had
//! not paid for them go to the pool and accrue to the accounts that have
//! paid for disk. At the start of an account's next billed transaction
//! what has accrued to it becomes its reserved disk (`redeem_at_start`).
//! No transaction asks for that, and it runs at the start of every
//! transaction the account pays for.
//!
//! THE BOOKS OF DISK AGREE on every chain this service wrote: by reading,
//! no sequence of actions makes them disagree, and `tests/disk.rs` holds
//! the agreements after each movement (`sound`). These tests are of what
//! the service does IF THEY DO NOT, and so the test makes them disagree
//! WITH ITS OWN HAND: it writes the disk's pricing row in the chain's
//! state directly, between two blocks (`write_books`), with the pool one
//! byte short of what has accrued to an account.
//!
//! WHAT THEY HOLD. The account's billed transactions go through. Nothing
//! is redeemed and nothing of the books is written: the pool, the bytes
//! reserved in all and the account's own figures are what they were, so
//! the claim stays. That a redemption was held back is kept in a row of
//! the service's own, the account and the block where it was first seen,
//! written once and never again, and the service's query answers it
//! (`heldRedemption`). And where the transaction itself frees bytes, the
//! free goes through, and the claim the account then has beyond its bytes
//! paid for, which would return to the curve, stays as well.
//!
//! WHAT A TRANSACTION ASKS FOR STILL FAILS IN WORDS on such books
//! (`buy_disk`, `sell_disk`, the bytes its own actions store or remove):
//! not shown here.

use super::disk::{
    disk_of, per, pool, pricing, put, remove, row, run, setup, sound, transacts, ALICE, BOB,
};
use crate::tables::tables::{CapacityPricing, CapacityPricingTable};
use crate::Wrapper;
use psibase::{AccountNumber, Chain, DbId, Table};
use serde_json::Value;

/// The number of the service's table of a redemption held back, and the
/// row as it is stored: written out here and not read from the service,
/// so that a change there fails here.
const HELD_TABLE: u16 = 14;

#[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack)]
struct Held {
    account: AccountNumber,
    block: u32,
}

/// The row, read from the chain's state as it is stored; nothing: there
/// is none.
fn held_row(chain: &Chain) -> Option<Held> {
    // The table's prefix, then the primary index; the row's own key is
    // empty.
    let mut key = psio::to_key(&(Wrapper::SERVICE, HELD_TABLE));
    key.push(0);
    chain
        .kv_get_bytes(DbId::Service, &key)
        .map(|bytes| psio::from_pssz::<Held>(&bytes).expect("the row of a held redemption"))
}

/// What the service's query answers of it: the account's name and the
/// block.
fn held_told(chain: &Chain) -> Option<(String, u32)> {
    let reply: Value = chain
        .graphql(
            Wrapper::SERVICE,
            "query { heldRedemption { account block } }",
        )
        .unwrap();
    assert!(reply["errors"].is_null(), "{}", reply["errors"]);
    let held = &reply["data"]["heldRedemption"];
    (!held.is_null()).then(|| {
        (
            held["account"].as_str().expect("an account").to_string(),
            held["block"].as_u64().expect("a block") as u32,
        )
    })
}

/// Writes the disk's pricing row (the curve, the pool, the bytes reserved
/// in all) as no action would: in the chain's state directly, between two
/// blocks, and kept (`Chain::commit_state`). The test then reads the row
/// back as the service does, so that a key that is not the row's fails
/// here and not later, as something else.
fn write_books(chain: &mut Chain, books: &CapacityPricing) {
    // The table's prefix, the primary index, the resource's number.
    let mut key = psio::to_key(&(
        CapacityPricingTable::SERVICE,
        CapacityPricingTable::TABLE_INDEX,
    ));
    key.push(0);
    key.extend(psio::to_key(&books.resource_id));
    chain.finish_block();
    chain.kv_put_bytes(DbId::Service, &key, &psio::to_pssz(books));
    chain.commit_state();
    chain.start_block();
    let read = pricing(chain);
    assert_eq!(
        (read.pool, read.reserved),
        (books.pool.clone(), books.reserved),
        "the service reads the row the test wrote"
    );
}

/// The books as they are, with the pool holding `bytes`.
fn with_pool(chain: &Chain, bytes: u64) -> CapacityPricing {
    let mut books = pricing(chain);
    books.pool.bytes = bytes;
    books
}

// A HELD REDEMPTION. A pays for n bytes and B, which has paid for nothing,
// removes them: n bytes are in the pool and all of them have accrued to A.
// The test then leaves the pool n - 1 bytes: one fewer than A's next
// transaction would take out of it.
//
// | Step                              | A: P, E, R | Pool B | Held        |
// | B removed A's n                   | n, n, 0    | n      | none        |
// | the test: the pool is one short   | n, n, 0    | n - 1  | none        |
// | A transacts                       | n, n, 0    | n - 1  | A, block k  |
// | A transacts again, a block later  | n, n, 0    | n - 1  | A, block k  |
// | the test: the pool is n again     | n, n, 0    | n      | A, block k  |
// | A transacts                       | 0, 0, n    | 0      | A, block k  |
//
// The two transactions on the books that disagree go through, and the
// row of the first is not written again by the second. Once the books
// agree the claim is redeemed whole: it stayed. Nothing removes the row.
// FAULT THIS CATCHES: a redemption that fails its transaction where the
// pool cannot give the bytes (`disk accounting underflow`, at the start of
// everything the account sends); one held at what the pool has, which
// would give A reserved bytes the pool did not hold; a held redemption
// that is silent, or told at another block or of another account, or
// written again each time; a claim that is lost with it.
#[psibase::test_case(packages("VirtualServer", "StagedTx", "TestStorage"))]
fn a_redemption_the_books_cannot_carry_is_held_back_and_shows(
    mut chain: Chain,
) -> Result<(), psibase::Error> {
    let token = setup(&chain);
    let n = row(10_000);
    let (a, b) = (ALICE, BOB);
    run(&chain, vec![put(a, 1, 10_000)]);
    run(&chain, vec![remove(b, 1)]);
    assert_eq!((per(&chain, a), pool(&chain).bytes), ((n, n, 0), n));
    assert_eq!(held_row(&chain), None, "nothing was held back yet");

    let short = with_pool(&chain, n - 1);
    write_books(&mut chain, &short);
    let claim = disk_of(&chain, a);

    // (`transacts` fails the test where the transaction did not go
    // through.)
    let first = transacts(&chain, a);
    let unmoved = |chain: &Chain, label: &str| {
        let books = pricing(chain);
        assert_eq!(
            (books.pool.clone(), books.reserved),
            (short.pool.clone(), short.reserved),
            "{label}: the pool and the bytes reserved in all"
        );
        assert_eq!(disk_of(chain, a), claim, "{label}: the account's disk");
        assert_eq!(per(chain, a), (n, n, 0), "{label}");
    };
    unmoved(&chain, "the first");
    let held = held_row(&chain).expect("a held redemption has a row");
    assert_eq!(
        (held.account, held.block),
        (a, first.after.0.surge.block),
        "the account, and the block its redemption was first held back in"
    );
    assert_eq!(held_told(&chain), Some((a.to_string(), held.block)));

    let second = transacts(&chain, a);
    assert!(second.after.0.surge.block > held.block);
    unmoved(&chain, "the second");
    assert_eq!(
        held_row(&chain),
        Some(held.clone()),
        "written once: the first block stays"
    );

    // The books agree again: the claim is redeemed, all of it.
    let right = with_pool(&chain, n);
    write_books(&mut chain, &right);
    transacts(&chain, a);
    assert_eq!((per(&chain, a), pool(&chain).bytes), ((0, 0, n), 0));
    assert_eq!(held_row(&chain), Some(held), "nothing removes the row");
    sound("held, then redeemed", &chain, token);
    Ok(())
}

// AN EXCESS CLAIM THAT CANNOT RETURN TO THE CURVE STAYS, AND THE FREE GOES
// THROUGH. A is the only account that has paid for bytes; n have accrued to
// it and the pool is one byte short, as above. A's transaction now frees n
// bytes itself: it empties the spare row of the tests' setup (number 250,
// a large row nobody paid for), and of the bytes that removes, as many as A
// has paid for are A's own free. So its start holds the redemption back,
// and its settlement frees n: A has paid for nothing then and still has n
// accrued. With no other account that has paid for a byte that excess
// would return to the curve, out of the pool, which cannot give it.
//
// | Step                              | A: P, E, R  | Pool B | Reserved in all |
// | the test: the pool is one short   | n, n, 0     | n - 1  | r               |
// | A empties the spare row           | 0, n, n     | n - 1  | r + n           |
// | the test: the pool is n again     | 0, n, n     | n      | r + n           |
// | A stores k, from its reservation  | k, k, n - k | k      | r               |
// | A transacts                       | 0, 0, n     | 0      | r               |
//
// The free is the transaction's own and is done: n reserved, nothing paid
// for. The excess is not returned: the pool and A's accrued bytes are what
// they were, and the row of the held redemption is there. Once the books
// agree, the next movement of A's bytes paid for returns what is then
// beyond them, and its next start redeems the rest; the books balance.
// THE ROW HERE IS THE START'S: that transaction's start held the
// redemption back and wrote it, and the hold at settlement found it there.
// NO TEST HOLDS THE WRITE OF THE ROW AT SETTLEMENT (`held_back` in
// `Disk::deposit_again`): this test is green without it. By reading, that
// write is the first only for an account row with a claim and no bytes
// paid for, which the service leaves only after a hold.
// FAULT THIS CATCHES: a free that fails its transaction because bytes the
// transaction did not ask to move cannot move (`disk accounting
// underflow`, at settlement); an excess written off, or returned to the
// curve out of bytes the pool does not hold.
#[psibase::test_case(packages("VirtualServer", "StagedTx", "TestStorage"))]
fn an_excess_claim_that_cannot_return_to_the_curve_stays_and_the_free_goes_through(
    mut chain: Chain,
) -> Result<(), psibase::Error> {
    const SPARE: u8 = 250;
    let token = setup(&chain);
    let n = row(10_000);
    let (a, b) = (ALICE, BOB);
    run(&chain, vec![put(a, 1, 10_000)]);
    run(&chain, vec![remove(b, 1)]);
    let held = pool(&chain);
    assert_eq!(
        (per(&chain, a), held.bytes, held.sum_paid),
        ((n, n, 0), n, n)
    );

    let short = with_pool(&chain, n - 1);
    write_books(&mut chain, &short);

    let freed = run(&chain, vec![put(a, SPARE, 0)]);
    assert!(
        freed.billed.disk_bytes < -(n as i64),
        "the spare row held more than A had paid for: {}",
        freed.billed.disk_bytes
    );
    assert_eq!(per(&chain, a), (0, n, n), "freed, and the claim stays");
    let after = pool(&chain);
    assert_eq!((after.bytes, after.sum_paid), (n - 1, 0));
    assert_eq!(
        freed.after.0.reserved,
        freed.before.0.reserved + n,
        "the free's own bytes, and nothing taken off for the excess"
    );
    let row_held = held_row(&chain).expect("a held redemption has a row");
    assert_eq!(
        (row_held.account, row_held.block),
        (a, freed.after.0.surge.block)
    );

    // The books agree again. A pays for k bytes, out of its reservation:
    // what has accrued to it beyond them returns to the curve. Its next
    // start redeems the k.
    let right = with_pool(&chain, n);
    write_books(&mut chain, &right);
    let k = row(100);
    run(&chain, vec![put(a, 2, 100)]);
    assert_eq!((per(&chain, a), pool(&chain).bytes), ((k, k, n - k), k));
    transacts(&chain, a);
    assert_eq!((per(&chain, a), pool(&chain).bytes), ((0, 0, n), 0));
    sound("excess held, then returned", &chain, token);
    Ok(())
}

// THE LOOK BEFORE A REDEMPTION, on figures alone (no chain). A redemption
// is made exactly where every figure it moves can move exactly
// (`redemption_moves_exactly`), and held back where one cannot. An account
// with 1000 bytes paid for and 100 accrued redeems 100: the pool must hold
// them and so must the sum of all bytes paid for. One with 40 paid for and
// 100 accrued redeems 40 and has 60 beyond its bytes paid for: with no
// other account that has paid for a byte the 60 return to the curve, out
// of the pool and out of the bytes reserved in all, which must both hold
// them; with another account they are divided, and move no figure that is
// checked. And the account's own two sums, its reserved bytes and its cost
// basis, must not pass 64 bits. Each bound is held at the figure and one
// off it.
// The row a held redemption is kept in is what the two tests above read
// by its number and its bytes: 14, and the account and the block, which
// are stored as 13 bytes.
// FAULT THIS CATCHES: a look that misses one of the lines the redemption
// checks (the transaction would fail there, as before); one that holds a
// redemption back on books that can carry it; a row of another shape than
// the tests read.
#[test]
fn a_redemption_is_held_back_exactly_where_a_figure_could_not_move() {
    use crate::tables::disk::redemption_moves_exactly as moves;
    use crate::tables::tables::{DiskAccountRow, DiskPool, HeldRedemption, HeldRedemptionTable};
    let books = |pool_bytes: u64, sum_paid: u64, reserved: u64| CapacityPricing {
        reserved,
        pool: DiskPool {
            bytes: pool_bytes,
            sum_paid,
            figure: 0,
        },
        ..Default::default()
    };
    let account = |paid: u64, accrued: u64| DiskAccountRow {
        paid,
        accrued,
        cost_in_use: 5000,
        ..Default::default()
    };

    // 100 of 1000: the pool and the sum of bytes paid for hold them.
    let whole = account(1000, 100);
    assert!(moves(&books(100, 1000, 100), &whole));
    assert!(!moves(&books(99, 1000, 100), &whole), "the pool is short");
    assert!(moves(&books(100, 100, 100), &whole));
    assert!(
        !moves(&books(100, 99, 100), &whole),
        "the sum of bytes paid for is short"
    );
    // (The bytes reserved in all are not moved by a redemption alone.)
    assert!(moves(&books(100, 1000, 0), &whole));

    // 40 of 40, and 60 beyond them that return to the curve.
    let beyond = account(40, 100);
    assert!(moves(&books(100, 40, 60), &beyond));
    assert!(
        !moves(&books(99, 40, 60), &beyond),
        "the pool is short of the excess"
    );
    assert!(
        !moves(&books(100, 40, 59), &beyond),
        "the bytes reserved in all are short of the excess"
    );
    // With another account that has paid for a byte the 60 are divided.
    assert!(moves(&books(40, 41, 0), &beyond));
    assert!(!moves(&books(39, 41, 0), &beyond));

    // The account's own sums.
    let full = |reserved: u64, cost_basis: u64| DiskAccountRow {
        reserved,
        cost_basis,
        ..account(100, 100)
    };
    let agreed = books(100, 100, 100);
    assert!(moves(&agreed, &full(u64::MAX - 100, 0)));
    assert!(!moves(&agreed, &full(u64::MAX - 99, 0)), "reserved bytes");
    // (All of the bytes paid for: all of the cost in use, 5000.)
    assert!(moves(&agreed, &full(0, u64::MAX - 5000)));
    assert!(!moves(&agreed, &full(0, u64::MAX - 4999)), "cost basis");

    let row = HeldRedemption {
        account: ALICE,
        block: 7,
    };
    assert_eq!(HeldRedemptionTable::TABLE_INDEX, HELD_TABLE);
    let stored = psio::to_pssz(&row);
    assert_eq!(stored.len(), 13);
    assert_eq!(
        psio::from_pssz::<Held>(&stored).unwrap(),
        Held {
            account: ALICE,
            block: 7
        }
    );
}
