//! A PRICE OF DISK, OR THE FEES OF ONE TRANSACTION, THAT PASS 64 BITS FAIL
//! IN WORDS, AND NOTHING OF IT IS KEPT.
//!
//! The service held these sums at the largest 64-bit number once. They are
//! money: the two here are the ones a caller reaches with amounts of its
//! own, on a chain whose settings let a price be that large.
//!
//! * `Price::total` (the curve's price and the two surge fees together):
//!   by `get_disk_cost`, on a chain that has not named its billing token
//!   yet. Until `init_billing` the curve's budget is the largest 64-bit
//!   amount, and so are its prices.
//! * `add_fee` (what one transaction's disk movements collect for the fee
//!   receiver): by two reservations in one transaction, on a chain whose
//!   own setting of the account surge is the steepest factor there is.
//!
//! NOT HERE, AND WHY: the sum of a payer's disk charges over the root
//! actions of a transaction (`billing::settle_storage`) fails in the same
//! words as a price does (`billed cost overflow`), and no test reaches
//! it. THAT SUM IS OF THE BYTES A TRANSACTION'S ROOT ACTIONS STORED, NOT
//! OF ITS RESERVATIONS: a reservation is charged where it is made
//! (`disk::buy`). Each charge in the sum is the curve's price and the
//! fees of a root action, and the fees are added to `add_fee`'s sum
//! BEFORE the charge joins its own; the curve's prices of one transaction
//! cannot pass 64 bits together (each is held to the room under the
//! budget, itself a 64-bit amount). So the sum of charges is the first to
//! fail only where the fees fit 64 bits and the fees with the curve's
//! prices do not. That is no knife's edge, the window is wide; but to
//! be in it a transaction's actions would have to STORE bytes priced
//! near 2^64, which on the second test's chain is of the order of 170
//! GB (that test prints its own figure, for two reservations). No test
//! stores that. And no payer can pay such a charge: the check decides
//! the words of a refusal, not who is refused.
//!
//! Every expectation is worked out with the service's own arithmetic
//! (`Curve`, `network_surge`, `account_surge`) from the rows as they are
//! read in the block the call is made in.

use super::disk::{ask, block_being_built, buy, curve, disk_of, pricing, set_params, setup, ALICE};
use super::helpers::push_actions;
use crate::tables::capacity_limit_pricing::Curve;
use crate::tables::disk::{account_surge, network_surge};
use crate::tables::tables::CapacityPricing;
use crate::Wrapper;
use psibase::services::token_types::Quantity;
use psibase::services::virtual_server::DiskParams;
use psibase::{tester::PRODUCER_ACCOUNT, Chain, RunMode, ServiceWrapper};

/// The three parts of what `bytes` from the market cost, at the curve
/// `at`, an account whose average of bytes taken stands at `average`:
/// the curve's price, the network surge fee, the account's own.
fn parts(p: &CapacityPricing, at: &Curve, bytes: u64, average: u64) -> (u64, u64, u64) {
    let curve = at.cost_of(bytes);
    (
        curve,
        network_surge(curve, p.surge.multiplier),
        account_surge(
            curve,
            bytes,
            average,
            p.surge.acct_allowance,
            p.surge.acct_factor_ppm,
        ),
    )
}

/// The three together, in 128 bits.
fn sum(parts: (u64, u64, u64)) -> u128 {
    parts.0 as u128 + parts.1 as u128 + parts.2 as u128
}

/// Two neighbours between `low`, where `fits` holds, and `high`, where it
/// does not: the first still fits and the second, one more, does not.
fn boundary(mut low: u64, mut high: u64, fits: impl Fn(u64) -> bool) -> (u64, u64) {
    assert!(fits(low), "{low}");
    assert!(!fits(high), "{high}");
    while high - low > 1 {
        let middle = low + (high - low) / 2;
        if fits(middle) {
            low = middle;
        } else {
            high = middle;
        }
    }
    (low, high)
}

// A PRICE OF DISK THAT PASSES 64 BITS IS REFUSED, NOT TOLD AS THE LARGEST
// NUMBER. On a chain that has not named its billing token the curve's
// budget is the largest 64-bit amount. `get_disk_cost` is asked for the
// most bytes whose price (the curve's and the sender's own surge fee on
// it) still fits 64 bits, and answers that price to the unit; asked for
// one byte more, it fails with `billed cost overflow`. Nothing changes
// by either: the pricing row is what it was and the first answer comes
// again.
// FAULT THIS CATCHES: the total held at the largest 64-bit number (the
// second call would answer 2^64 - 1); a total that wraps (it would answer
// a small figure); a refusal in other words.
#[psibase::test_case(packages("VirtualServer", "StagedTx"))]
fn a_disk_price_that_passes_64_bits_is_refused_not_told_as_the_largest_number(
    chain: Chain,
) -> Result<(), psibase::Error> {
    chain.start_block();
    let p = pricing(&chain);
    assert!(p.surge.acct_allowance > 0 && p.surge.acct_factor_ppm > 0);
    let who = PRODUCER_ACCOUNT;
    assert_eq!(disk_of(&chain, who).taken, 0);
    let total = |bytes: u64| sum(parts(&p, &curve(&p), bytes, 0));
    let (most, over) = boundary(1, p.remaining_capacity, |bytes| {
        total(bytes) <= u64::MAX as u128
    });
    let cost = |bytes: u64| Wrapper::pack_from(who).get_disk_cost(bytes);

    let told = ask::<Quantity>(&chain, cost(most)).value;
    assert_eq!(told as u128, total(most));

    let refused = chain.run_action(RunMode::RPC, false, cost(over));
    let words = refused
        .error_text()
        .expect("a price over 64 bits is refused");
    assert!(words.contains("billed cost overflow"), "{words}");

    assert!(pricing(&chain) == p, "the pricing row changed");
    assert_eq!(ask::<Quantity>(&chain, cost(most)).value, told);
    println!(
        "{most} bytes are priced {told}; {over} bytes would be {}, which is over 64 bits",
        total(over)
    );
    Ok(())
}

// THE FEES ONE TRANSACTION COLLECTS FOR THE FEE RECEIVER ARE A SUM THAT IS
// NEVER HELD AT THE LARGEST NUMBER. The account surge is set to the
// steepest factor by the chain's own setting (the largest 32-bit number
// of parts per million; the allowance stays what it is, a gigabyte, so
// nobody who takes less pays a surge of its own, the setting transaction
// among them). Alice then reserves the same number of bytes twice in one
// transaction: the most for which the price of the second reservation
// still fits 64 bits. Each price fits, and the two fees together do not.
// The transaction fails with `fees owed overflow`, at the second
// reservation's fee, before anything is charged; the pricing row and
// Alice's row are what they were.
// FAULT THIS CATCHES: the sum held at the largest number, or wrapped: the
// transaction would then fail a few lines later and in other words, at
// the payer's own tally of the surge fees it paid in the transaction,
// which passes 64 bits too (`disk accounting overflow`, in
// `Disk::reserve`). The test is red either way: by the words.
#[psibase::test_case(packages("VirtualServer", "StagedTx", "TestStorage"))]
fn the_fees_of_one_transaction_that_pass_64_bits_fail_it_and_nothing_is_kept(
    chain: Chain,
) -> Result<(), psibase::Error> {
    setup(&chain);
    set_params(
        &chain,
        DiskParams {
            acct_factor_ppm: u32::MAX,
            ..DiskParams::default()
        },
    );
    chain.start_block();
    let p = pricing(&chain);
    let row = disk_of(&chain, ALICE);
    // (Her average in the block being built, where the transaction runs:
    // the row's own block is the last that had a billed transaction.)
    let average = row.taken_at(block_being_built(&chain), p.surge.acct_window_blocks);

    // Two reservations of `bytes` each, the second at the curve and the
    // average the first leaves.
    let two = |bytes: u64| {
        let first = parts(&p, &curve(&p), bytes, average);
        let mut then = p.clone();
        then.collateral += first.0;
        then.remaining_capacity -= bytes;
        let second = parts(&p, &curve(&then), bytes, average + bytes);
        (first, second)
    };
    let (bytes, _) = boundary(1, p.remaining_capacity / 2, |bytes| {
        sum(two(bytes).1) <= u64::MAX as u128
    });
    let (first, second) = two(bytes);
    assert!(sum(first) <= u64::MAX as u128 && sum(second) <= u64::MAX as u128);
    // (What the first reservation costs also fits the signed 64 bits a
    // payer's cost is kept in: nothing but the fees is over.)
    assert!(sum(first) <= i64::MAX as u128, "{first:?}");
    let fees = first.1 as u128 + first.2 as u128 + second.1 as u128 + second.2 as u128;
    assert!(
        fees > u64::MAX as u128,
        "{bytes} bytes twice: fees of {first:?} and {second:?}"
    );

    let trace = push_actions(&chain, vec![buy(ALICE, bytes), buy(ALICE, bytes)]);
    let words = trace
        .error_text()
        .expect("fees that pass 64 bits fail the transaction");
    assert!(words.contains("fees owed overflow"), "{words}");

    assert!(pricing(&chain) == p, "the pricing row changed");
    assert!(disk_of(&chain, ALICE) == row, "the account's row changed");
    println!("{bytes} bytes twice: {first:?} then {second:?}; the fees together {fees}");
    Ok(())
}
