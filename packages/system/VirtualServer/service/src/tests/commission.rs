//! A COMMISSION TO THE INVITER (the design book's
//! `services/virtual-server.md`, "A commission to the inviter", VS-R37 to
//! VS-R42; the guide to paying, PAY-5, PAY-6 and PAY-12).
//!
//! An account created through an invite has an inviter. The commission
//! rate (a tenth) of the fees it pays is counted in its own row as it is
//! charged, and no token moves; a refill of its fuel pays all that is
//! due, half into the inviter's fuel escrow and half into the inviter's
//! balance, or, where that would wait or fail, into an escrow held for
//! the inviter.

use super::credit::holds_what_it_owes;
use super::disk::{ask, buy, put, run, sell, set_params, setup_with, Ran, ALICE, BOB};
use super::helpers::{
    accept, account_row, account_row_bytes, assert_error, billing_events, buy_fuel, called_in,
    credit_of, escrow_balance, own_balance, records, stored_after, system_writes, token_calls,
    Tokens, ISSUER,
};
use crate::tables::tables::DiskAccountRow;
use crate::Wrapper;
use psibase::services::token_types::TID;
use psibase::services::tokens::{Address, STATE_ASK, STATE_REJECT};
use psibase::services::virtual_server::{
    commission_address, fuel_address, DiskParams, BILLING_HISTORY, BILLING_QUIET,
};
use psibase::{account, tester::PRODUCER_ACCOUNT, AccountNumber, Chain, Push, ServiceWrapper};

/// What a row of the token service's escrows is billed as: a key of 48
/// bytes and a value of 48 (the tag is two fixed words, whatever it is),
/// 96 + 12 + 36.
const ESCROW_ROW: i64 = 144;

const INVITE: AccountNumber = psibase::services::invite::SERVICE;
const CAROL: AccountNumber = account!("carol");
const DAVE: AccountNumber = account!("dave");
const RATE: u128 = 100_000;

/// The account `invite`, with fuel to send a transaction. (The service
/// itself is not installed in these chains: only its account's name
/// matters to `set_inviter`.)
pub(super) fn invite_account(chain: &Chain, token: TID) {
    if account_row(chain, INVITE).is_none() {
        new_account(chain, token, INVITE);
        buy_fuel(chain, token, ISSUER, INVITE, 1000_0000)
            .get()
            .unwrap();
        Wrapper::push_from(chain, INVITE)
            .conf_buffer(None)
            .get()
            .unwrap();
    }
}

/// A new account, while billing is on: the `accounts` service sends the
/// transaction that makes it, and is given the fuel for it.
pub(super) fn new_account(chain: &Chain, token: TID, account: AccountNumber) {
    buy_fuel(
        chain,
        token,
        ISSUER,
        psibase::services::accounts::SERVICE,
        10_0000,
    )
    .get()
    .unwrap();
    chain.new_account(account).unwrap();
}

/// `invite` records that `account` was invited by `inviter` (through
/// its invite 1).
pub(super) fn invited(chain: &Chain, token: TID, account: AccountNumber, inviter: AccountNumber) {
    invited_through(chain, token, account, inviter, 1)
}

/// `invite` records that `account` was invited by `inviter` through its
/// invite `invite`.
fn invited_through(
    chain: &Chain,
    token: TID,
    account: AccountNumber,
    inviter: AccountNumber,
    invite: u32,
) {
    invite_account(chain, token);
    Wrapper::push_from(chain, INVITE)
        .set_inviter(account, inviter, invite)
        .get()
        .unwrap();
    billing_events(chain);
}

fn inviter_of(chain: &Chain, account: AccountNumber) -> Option<AccountNumber> {
    ask::<Option<AccountNumber>>(chain, Wrapper::pack_from(ALICE).get_inviter(account))
}

/// The commission due on the fees a row counts: the rate the count
/// began at, of the whole count, rounded down.
fn due_of(row: &DiskAccountRow) -> u64 {
    share(row.fees, row.commission_ppm as u128)
}

/// The commission due from `account` to its inviter.
pub(super) fn due(chain: &Chain, account: AccountNumber) -> u64 {
    account_row(chain, account).map_or(0, |row| due_of(&row))
}

/// All the commission ever paid to the inviter of `account`.
fn paid_to_inviter(chain: &Chain, account: AccountNumber) -> u64 {
    account_row(chain, account).map_or(0, |row| row.commission_paid)
}

fn set_commission(chain: &Chain, rate_ppm: u32) {
    chain
        .propose::<Wrapper>(PRODUCER_ACCOUNT, Wrapper::SERVICE)
        .set_commission(rate_ppm)
        .get()
        .unwrap();
    billing_events(chain);
}

fn set_billing_params(chain: &Chain, history_price: u64, quiet_discount_ppm: u32) {
    chain
        .propose::<Wrapper>(PRODUCER_ACCOUNT, Wrapper::SERVICE)
        .set_billing_params(history_price.into(), quiet_discount_ppm)
        .get()
        .unwrap();
    billing_events(chain);
}

/// A transaction of `who` that stores nothing.
fn plain(chain: &Chain, who: AccountNumber) -> Ran {
    run(chain, vec![Wrapper::pack_from(who).conf_buffer(None)])
}

/// The commission a transaction added to what its payer owes its inviter.
fn accrued(ran: &Ran) -> u64 {
    due_of(&ran.after.1) - due_of(&ran.before.1)
}

/// The fees a transaction added to its payer's count.
fn counted(ran: &Ran) -> u64 {
    ran.after.1.fees - ran.before.1.fees
}

fn share(fees: u64, rate: u128) -> u64 {
    (fees as u128 * rate / 1_000_000) as u64
}

/// What an inviter holds: (its balance, its fuel escrow, its commission escrow).
fn holdings(chain: &Chain, token: TID, inviter: AccountNumber, accepted: bool) -> (u64, u64, u64) {
    (
        if accepted {
            own_balance(chain, token, inviter)
        } else {
            0
        },
        escrow_balance(chain, token, fuel_address(inviter, None)),
        escrow_balance(chain, token, commission_address(inviter)),
    )
}

/// `who` sends plain transactions until it owes its inviter at least
/// `least`.
fn accrue(chain: &Chain, who: AccountNumber, least: u64) -> u64 {
    while due(chain, who) < least {
        plain(chain, who);
    }
    due(chain, who)
}

fn fees_owed(chain: &Chain) -> u64 {
    use psibase::Table;
    (&chain
        .open::<_, crate::tables::tables::FeesOwedTable>()
        .get_index_pk())
        .into_iter()
        .map(|row| row.amount)
        .sum()
}

/// A plain transaction of `who`, measured from the rows (for a payer
/// whose billing event is not the plain one): what its fuel fell by, the
/// commission it added, what it added to the fees owed, and what it
/// added to its count of fees.
fn measured(chain: &Chain, who: AccountNumber) -> (u64, u64, u64, u64) {
    let count = |chain: &Chain| account_row(chain, who).map_or(0, |row| row.fees);
    chain.start_block();
    let before = (
        credit_of(chain, who, None),
        due(chain, who),
        fees_owed(chain),
        count(chain),
    );
    Wrapper::push_from(chain, who)
        .conf_buffer(None)
        .get()
        .unwrap();
    (
        before.0 - credit_of(chain, who, None),
        due(chain, who) - before.1,
        fees_owed(chain) - before.2,
        count(chain) - before.3,
    )
}

// VS-R37. THE INVITER IS SET BY `invite` ALONE, ONCE.
#[psibase::test_case(packages("VirtualServer", "StagedTx", "TestStorage"))]
fn the_inviter_is_set_by_invite_alone_and_once(chain: Chain) -> Result<(), psibase::Error> {
    let token = setup_with(&chain, &[ALICE, BOB, CAROL], 1000_0000);
    invite_account(&chain, token);
    assert_eq!(inviter_of(&chain, BOB), None);

    // Nobody else: not the account, not the inviter, not the producer.
    for sender in [BOB, ALICE, PRODUCER_ACCOUNT] {
        assert_error(
            Wrapper::push_from(&chain, sender).set_inviter(BOB, ALICE, 1),
            "Unauthorized",
        );
    }
    // Not the service itself either (a transaction the producers stage).
    assert!(chain
        .propose::<Wrapper>(PRODUCER_ACCOUNT, Wrapper::SERVICE)
        .set_inviter(BOB, ALICE, 1)
        .get()
        .is_err());
    assert_eq!(inviter_of(&chain, BOB), None);

    // An inviter is an account that exists, and not this service.
    assert_error(
        Wrapper::push_from(&chain, INVITE).set_inviter(BOB, account!("nobody"), 1),
        "the inviter is not an account",
    );
    assert_error(
        Wrapper::push_from(&chain, INVITE).set_inviter(BOB, Wrapper::SERVICE, 1),
        "the inviter is not an account",
    );

    Wrapper::push_from(&chain, INVITE)
        .set_inviter(BOB, ALICE, 1)
        .get()?;
    assert_eq!(inviter_of(&chain, BOB), Some(ALICE));
    assert_eq!(account_row(&chain, BOB).unwrap().inviter, ALICE);

    // Once: never changed, by anyone.
    chain.start_block();
    assert_error(
        Wrapper::push_from(&chain, INVITE).set_inviter(BOB, CAROL, 1),
        "the account has an inviter",
    );
    assert_error(
        Wrapper::push_from(&chain, INVITE).set_inviter(BOB, ALICE, 1),
        "the account has an inviter",
    );
    assert_eq!(inviter_of(&chain, BOB), Some(ALICE));

    // AN ACCOUNT WITH NO ROW (a new account: it has no fuel yet): the row
    // is made, as the system's own. `invite`, which pays for this
    // transaction, is not charged for it.
    new_account(&chain, token, DAVE);
    assert!(account_row(&chain, DAVE).is_none());
    billing_events(&chain);
    let before = records(&chain);
    let set = run(
        &chain,
        vec![Wrapper::pack_from(INVITE).set_inviter(DAVE, ALICE, 5)],
    );
    let row = account_row(&chain, DAVE).expect("the row is made");
    assert_eq!(
        (row.inviter, row.inviter2, row.invite, row.fees, row.fuel),
        (ALICE, AccountNumber::new(0), 5, 0, 0)
    );
    assert_eq!(row.commission_paid, 0);
    // The account's row and its one row of the inviter's list (a key of
    // 32 bytes and a value of 20: 52 + 12 + 10). Charged to nobody.
    assert_eq!(
        system_writes(&before, &chain, &set.trace),
        vec![
            account_row_bytes(&chain, &row),
            psibase::storage_cost(32, 20) as i64
        ]
    );
    assert_eq!(
        (set.billed.disk_added, set.billed.disk_cost),
        (0, 0),
        "`invite` paid for no row"
    );
    assert_eq!(inviter_of(&chain, DAVE), Some(ALICE));
    assert_eq!(inviter_of(&chain, ALICE), None);
    assert!(holds_what_it_owes(&chain, token));
    Ok(())
}

// VS-R38, VS-R40. A COMMISSION ACCRUES ONLY FOR A PAYER WITH AN INVITER,
// as a figure in the payer's own row: the fee receiver is owed the fees
// less the commission, and no token moves.
#[psibase::test_case(packages("VirtualServer", "StagedTx", "TestStorage"))]
fn a_commission_accrues_only_for_a_payer_with_an_inviter(
    chain: Chain,
) -> Result<(), psibase::Error> {
    let token = setup_with(&chain, &[ALICE, BOB], 1000_0000);
    invited(&chain, token, BOB, ALICE);
    let held = own_balance(&chain, token, Wrapper::SERVICE);
    let alice_has = holdings(&chain, token, ALICE, true);

    // Alice has no inviter: everything she pays is the fee receiver's.
    let hers = plain(&chain, ALICE);
    let fees = hers.billed.net_cost + hers.billed.cpu_cost;
    assert_eq!(hers.paid as u64, fees);
    assert_eq!(hers.fees, fees);
    assert_eq!((accrued(&hers), due(&chain, ALICE)), (0, 0));

    // Bob has: ALL he pays in fees is added to the count in his own row,
    // and the fee receiver is owed it less what the commission on the
    // whole count grew by. He pays no more.
    let mut total = 0;
    for i in 0..5 {
        let before = records(&chain);
        let his = plain(&chain, BOB);
        let fees = his.billed.net_cost + his.billed.cpu_cost;
        assert_eq!(his.paid as u64, fees, "transaction {i}");
        assert_eq!(counted(&his), fees, "transaction {i}");
        total += fees;
        assert_eq!(due_of(&his.after.1), share(total, RATE), "transaction {i}");
        assert_eq!(his.fees, fees - accrued(&his), "transaction {i}");
        // NO TOKEN MOVES AND THE TOKEN SERVICE IS NOT ENTERED.
        assert_eq!(
            token_calls(&his.trace),
            Vec::<String>::new(),
            "transaction {i}"
        );
        // Nothing is written on the system's account: his row exists.
        assert_eq!(
            system_writes(&before, &chain, &his.trace),
            Vec::<i64>::new(),
            "transaction {i}"
        );
        assert_eq!(stored_after(&his.trace), 0, "transaction {i}");
        println!(
            "COMMISSION transaction {i}: fees {fees} (net {}, cpu {}), counted {total}",
            his.billed.net_cost, his.billed.cpu_cost
        );
    }
    assert_eq!(due(&chain, BOB), share(total, RATE));
    assert_eq!(own_balance(&chain, token, Wrapper::SERVICE), held);
    assert_eq!(
        holdings(&chain, token, ALICE, true),
        alice_has,
        "nothing is paid until a refill"
    );
    assert!(holds_what_it_owes(&chain, token));
    Ok(())
}

// VS-R38, the rate; and the other fees that count: less what an account
// that is sent no event is let off.
#[psibase::test_case(packages("VirtualServer", "StagedTx", "TestStorage"))]
fn a_count_takes_the_rate_in_force_when_it_begins_and_every_fee_counts(
    chain: Chain,
) -> Result<(), psibase::Error> {
    let token = setup_with(&chain, &[ALICE, BOB], 1000_0000);
    invited(&chain, token, BOB, ALICE);

    // A COUNT TAKES THE RATE IN FORCE WHEN IT BEGINS: each rate is set,
    // then a refill pays the count before it and a new one begins.
    let mut rounded = false;
    for rate in [333_333u32, 999_999, 1_000_000, 0, 1, 100_000] {
        set_commission(&chain, rate);
        buy_fuel(&chain, token, ISSUER, BOB, 1_0000).get()?;
        run(&chain, vec![Wrapper::pack_from(BOB).refresh_res()]);
        let ran = plain(&chain, BOB);
        let fees = ran.billed.net_cost + ran.billed.cpu_cost;
        let row = &ran.after.1;
        if rate == 0 {
            // No commission: nothing is counted.
            assert_eq!((row.fees, counted(&ran)), (0, 0));
            assert_eq!(ran.fees, fees);
            continue;
        }
        assert_eq!(row.commission_ppm, rate);
        assert_eq!(counted(&ran), fees, "rate {rate}");
        assert_eq!(due_of(row), share(row.fees, rate as u128), "rate {rate}");
        assert_eq!(ran.fees, fees - accrued(&ran), "rate {rate}");
        rounded |= (row.fees as u128 * rate as u128) % 1_000_000 != 0;
        assert!(holds_what_it_owes(&chain, token), "rate {rate}");
    }
    assert!(rounded, "no case was rounded");

    // THE PRICE OF A RECORD IN THE HISTORY COUNTS.
    for price in [1009u64, 7] {
        set_billing_params(&chain, price, 0);
        Wrapper::push_from(&chain, BOB)
            .set_billing_events(BILLING_HISTORY)
            .get()?;
        let (paid, commission, to_receiver, counted) = measured(&chain, BOB);
        assert!(paid > price);
        assert_eq!(counted, paid, "price {price}");
        assert_eq!(to_receiver, paid - commission, "price {price}");
    }
    assert!(due(&chain, BOB) > 0);

    // The rate is the service's own to set, and is a rate.
    assert_error(
        Wrapper::push_from(&chain, ALICE).set_commission(5),
        "Unauthorized",
    );
    assert!(chain
        .propose::<Wrapper>(PRODUCER_ACCOUNT, Wrapper::SERVICE)
        .set_commission(1_000_001)
        .get()
        .is_err());

    // LESS ANY DISCOUNT: an account that is sent no event pays half its
    // bandwidth and CPU here, and the commission is on what it paid. (It
    // is told nothing, so the figures are taken from the rows: what its
    // fuel fell by is the fees, and they went to the two counts.)
    set_billing_params(&chain, 0, 500_000);
    Wrapper::push_from(&chain, BOB)
        .set_billing_events(BILLING_QUIET)
        .get()?;
    let (paid, commission, to_receiver, counted) = measured(&chain, BOB);
    assert!(paid > 0);
    assert_eq!(counted, paid);
    assert_eq!(to_receiver, paid - commission);
    assert!(holds_what_it_owes(&chain, token));
    Ok(())
}

// VS-R41. NO COMMISSION ON WHAT BACKS DISK: the curve's price is
// collateral, and a give-back returns it. The surge fee is a fee, and
// counts.
#[psibase::test_case(packages("VirtualServer", "StagedTx", "TestStorage"))]
fn the_curves_price_for_disk_earns_no_commission_and_the_surge_fee_does(
    chain: Chain,
) -> Result<(), psibase::Error> {
    let token = setup_with(&chain, &[ALICE, BOB], 2_000_000_0000);
    // An allowance an account passes at once: its own surge fee is paid
    // on what it takes beyond it.
    set_params(
        &chain,
        DiskParams {
            acct_window_blocks: 20,
            acct_allowance: 30_000,
            ..DiskParams::default()
        },
    );
    invited(&chain, token, BOB, ALICE);
    set_commission(&chain, 250_000);

    // Stored beyond his reservation: bought from the market.
    let stored = run(&chain, vec![put(BOB, 1, 400_000)]);
    let (curve, surge) = (stored.billed.disk_curve, stored.billed.disk_surge);
    assert!(curve > 0 && surge > 0, "curve {curve}, surge {surge}");
    assert_eq!(stored.billed.disk_cost as u64, curve + surge);
    let fees = stored.billed.net_cost + stored.billed.cpu_cost + surge;
    assert_eq!(stored.after.1.commission_ppm, 250_000);
    assert_eq!(
        counted(&stored),
        fees,
        "the surge fee counts, the curve's price does not"
    );
    assert_eq!(stored.fees, fees - accrued(&stored));
    println!("COMMISSION storing: curve {curve} (no commission), surge {surge}, bandwidth and CPU {}: commission {}", fees - surge, accrued(&stored));

    // Reserved: the same.
    let bought = run(&chain, vec![buy(BOB, 40_000)]);
    let (curve, surge) = (bought.billed.disk_curve, bought.billed.disk_surge);
    assert!(curve > 0 && surge > 0, "curve {curve}, surge {surge}");
    let fees = bought.billed.net_cost + bought.billed.cpu_cost + surge;
    assert_eq!(counted(&bought), fees);
    assert_eq!(bought.fees, fees - accrued(&bought));

    // TAKING AND GIVING BACK EARNS NOTHING but on the fees paid each
    // time: with the surge fee off, a great deal of disk
    // bought and given back leave the commission of two transactions'
    // bandwidth and CPU. (The fee on giving back is the fee receiver's,
    // whole.)
    set_params(
        &chain,
        DiskParams {
            surge_target_rate: 1 << 50,
            acct_factor_ppm: 0,
            ..DiskParams::default()
        },
    );
    let bought = run(&chain, vec![buy(BOB, 200_000_000)]);
    assert_eq!(bought.billed.disk_surge, 0);
    assert!(
        bought.billed.disk_curve > 1000,
        "{}",
        bought.billed.disk_curve
    );
    println!(
        "COMMISSION reserving 200 MB: curve {} (no commission)",
        bought.billed.disk_curve
    );
    let fees = bought.billed.net_cost + bought.billed.cpu_cost;
    assert_eq!(counted(&bought), fees);
    assert_eq!(bought.fees, fees - accrued(&bought));
    let gave = run(&chain, vec![sell(BOB, 200_000_000)]);
    let fees = gave.billed.net_cost + gave.billed.cpu_cost;
    assert_eq!(counted(&gave), fees);
    let kept_back = gave.fees + accrued(&gave) - fees;
    assert!(kept_back > 100, "the fee on giving back: {kept_back}");
    assert!(holds_what_it_owes(&chain, token));
    Ok(())
}

// VS-R39, VS-R40. A REFILL PAYS ALL THAT IS DUE: half as fuel for the
// inviter, half into its balance; the odd unit is fuel.
#[psibase::test_case(packages("VirtualServer", "StagedTx", "TestStorage"))]
fn a_refill_pays_all_that_is_due_half_as_fuel_and_half_as_tokens(
    chain: Chain,
) -> Result<(), psibase::Error> {
    let token = setup_with(&chain, &[ALICE, BOB], 1000_0000);
    invited(&chain, token, BOB, ALICE);
    // Until what is due is odd, so that the halves differ (the fees of a
    // transaction vary by a unit or two with the time it ran).
    accrue(&chain, BOB, 30);
    for _ in 0..40 {
        if due(&chain, BOB) % 2 == 1 {
            break;
        }
        plain(&chain, BOB);
    }
    let owed = due(&chain, BOB);
    assert!(holds_what_it_owes(&chain, token));

    // NOTHING WAITS IN HIS ESCROW: asking for a refill moves nothing, and
    // what is due stays due.
    let asked = run(&chain, vec![Wrapper::pack_from(BOB).refresh_res()]);
    assert_eq!(token_calls(&asked.trace), Vec::<String>::new());
    let owed = owed + accrued(&asked);
    assert_eq!(due(&chain, BOB), owed);

    // Fuel is bought for him, and he is refilled.
    let bought = 50_0000u64;
    buy_fuel(&chain, token, ISSUER, BOB, bought).get()?;
    assert_eq!(due(&chain, BOB), owed, "buying fuel calls nobody");
    let held = own_balance(&chain, token, Wrapper::SERVICE);
    let before = holdings(&chain, token, ALICE, true);
    let refill = run(&chain, vec![Wrapper::pack_from(BOB).refresh_res()]);

    // One read of the token service and two transfers more than a refill.
    assert_eq!(
        token_calls(&refill.trace),
        vec!["transfer", "transfer", "canreceive", "transfer"]
    );
    let (liquid, fuel) = (owed / 2, owed - owed / 2);
    assert!(fuel == liquid + owed % 2);
    println!(
        "COMMISSION {owed} due at the refill: {fuel} as fuel, {liquid} to the inviter's balance"
    );
    let after = holdings(&chain, token, ALICE, true);
    assert_eq!(after.0 - before.0, liquid, "her balance");
    assert_eq!(after.1 - before.1, fuel, "her fuel escrow");
    assert_eq!(
        (before.2, after.2),
        (0, 0),
        "nothing in an escrow for her: it landed"
    );
    // All of it, and the figure is zero: what he owes now is this
    // transaction's own commission, counted after the refill.
    assert_eq!(due(&chain, BOB), share(refill.billed.cost as u64, RATE));
    assert!(due(&chain, BOB) < owed);
    assert_eq!(
        own_balance(&chain, token, Wrapper::SERVICE),
        held + bought - owed
    );
    // Bob paid for the transaction and nothing of the commission, and for
    // none of the rows.
    assert_eq!(refill.billed.disk_cost, 0);
    assert!(holds_what_it_owes(&chain, token));

    // The fuel half is fuel paid for her like any other: taken in at her
    // next refill.
    let her_fuel = credit_of(&chain, ALICE, None);
    let hers = run(&chain, vec![Wrapper::pack_from(ALICE).refresh_res()]);
    assert_eq!(
        credit_of(&chain, ALICE, None) as i64,
        her_fuel as i64 + after.1 as i64 - hers.billed.cost
    );
    assert_eq!(escrow_balance(&chain, token, fuel_address(ALICE, None)), 0);

    // A refill with nothing due asks nothing and moves nothing more.
    set_commission(&chain, 0);
    plain(&chain, BOB);
    let nothing_due = due(&chain, BOB);
    buy_fuel(&chain, token, ISSUER, BOB, bought).get()?;
    let paid_out = run(&chain, vec![Wrapper::pack_from(BOB).refresh_res()]);
    assert_eq!(
        token_calls(&paid_out.trace).len(),
        if nothing_due > 0 { 4 } else { 1 }
    );
    assert_eq!(due(&chain, BOB), 0);
    buy_fuel(&chain, token, ISSUER, BOB, bought).get()?;
    let again = run(&chain, vec![Wrapper::pack_from(BOB).refresh_res()]);
    assert_eq!(token_calls(&again.trace), vec!["transfer"]);
    assert!(holds_what_it_owes(&chain, token));
    Ok(())
}

// VS-R42. PAYING NEVER FAILS AND NEVER WAITS: where the inviter's balance
// would not take the payment at once, the half in tokens goes into an
// escrow this service holds for the inviter, which it withdraws from.
#[psibase::test_case(packages("VirtualServer", "StagedTx", "TestStorage"))]
fn the_half_in_tokens_goes_to_an_escrow_where_the_inviters_balance_would_not_take_it(
    chain: Chain,
) -> Result<(), psibase::Error> {
    let (erin, frank, gina) = (account!("erin"), account!("frank"), account!("gina"));
    let token = setup_with(&chain, &[ALICE, BOB, CAROL, DAVE], 1000_0000);
    // Erin has not accepted the token. Frank has, and strangers' deposits
    // wait for him. Gina rejects it.
    for account in [erin, frank, gina] {
        new_account(&chain, token, account);
        buy_fuel(&chain, token, ISSUER, account, 100_0000).get()?;
    }
    for account in [frank, gina] {
        Tokens::push_from(&chain, account).accept(token).get()?;
    }
    Tokens::push_from(&chain, frank)
        .setState(token, STATE_ASK)
        .get()?;
    Tokens::push_from(&chain, gina)
        .setState(token, STATE_REJECT)
        .get()?;
    let pairs = [
        (BOB, erin, false, "has not accepted the token"),
        (CAROL, frank, true, "lets strangers' deposits wait"),
        (DAVE, gina, true, "rejects the token"),
    ];
    for (payer, inviter, _, _) in pairs {
        invited(&chain, token, payer, inviter);
    }
    billing_events(&chain);

    for (payer, inviter, accepted, why) in pairs {
        let owed = accrue(&chain, payer, 21);
        let before = holdings(&chain, token, inviter, accepted);
        buy_fuel(&chain, token, ISSUER, payer, 10_0000).get()?;
        let held = own_balance(&chain, token, Wrapper::SERVICE);
        let records_before = records(&chain);
        let refill = run(&chain, vec![Wrapper::pack_from(payer).refresh_res()]);
        assert_eq!(
            token_calls(&refill.trace),
            vec!["transfer", "transfer", "canreceive", "transfer"],
            "{why}"
        );
        let after = holdings(&chain, token, inviter, accepted);
        assert_eq!(after.0, before.0, "{why}: nothing reached the balance");
        assert_eq!(after.1 - before.1, owed - owed / 2, "{why}: the fuel half");
        assert_eq!(
            after.2 - before.2,
            owed / 2,
            "{why}: the half in tokens is in the escrow"
        );
        // NOTHING WAITS: every token that left the service is in one of
        // the inviter's two escrows.
        assert_eq!(
            own_balance(&chain, token, Wrapper::SERVICE),
            held + 10_0000 - owed,
            "{why}"
        );
        // The rows the payment made (the inviter's commission escrow) are
        // the system's own: the payer is charged for none.
        assert_eq!(
            (refill.billed.disk_added, refill.billed.disk_cost),
            (0, 0),
            "{why}"
        );
        // (The system's net besides the transaction's record: the escrow
        // row, 96 bytes of key and value in the token service and so 144.)
        assert_eq!(
            system_writes(&records_before, &chain, &refill.trace),
            vec![ESCROW_ROW],
            "{why}"
        );
        assert!(holds_what_it_owes(&chain, token), "{why}");

        // A second payment makes no row more.
        let owed_again = accrue(&chain, payer, 12);
        buy_fuel(&chain, token, ISSUER, payer, 10_0000).get()?;
        let records_before = records(&chain);
        let refill = run(&chain, vec![Wrapper::pack_from(payer).refresh_res()]);
        assert_eq!(
            system_writes(&records_before, &chain, &refill.trace),
            Vec::<i64>::new(),
            "{why}"
        );
        let again = holdings(&chain, token, inviter, accepted);
        assert_eq!(again.2 - after.2, owed_again / 2, "{why}");
        println!("COMMISSION to an inviter that {why}: {owed} then {owed_again} due; its escrow holds {}", again.2);
    }

    // THE INVITER WITHDRAWS WITH AN ORDINARY TRANSFER, in part: no action
    // of this service. Erin accepts the token first.
    accept(&chain, token, erin);
    let escrow = commission_address(erin);
    let there = escrow_balance(&chain, token, escrow.clone());
    assert!(there > 5, "{there}");
    let her_balance = own_balance(&chain, token, erin);
    Tokens::push_from(&chain, erin)
        .transfer(
            token,
            escrow.clone(),
            Address::own(erin),
            5u64.into(),
            "".into(),
            vec![],
            0,
            0,
        )
        .get()?;
    assert_eq!(own_balance(&chain, token, erin), her_balance + 5);
    assert_eq!(escrow_balance(&chain, token, escrow.clone()), there - 5);
    // Nobody else takes from it, and this service does not take it back.
    assert!(Tokens::push_from(&chain, ALICE)
        .transfer(
            token,
            escrow.clone(),
            Address::own(ALICE),
            1u64.into(),
            "".into(),
            vec![],
            0,
            0
        )
        .get()
        .is_err());
    // Now that her balance takes it, the next payment lands there.
    let owed = accrue(&chain, BOB, 12);
    buy_fuel(&chain, token, ISSUER, BOB, 10_0000).get()?;
    let her_balance = own_balance(&chain, token, erin);
    run(&chain, vec![Wrapper::pack_from(BOB).refresh_res()]);
    assert_eq!(own_balance(&chain, token, erin), her_balance + owed / 2);
    assert_eq!(escrow_balance(&chain, token, escrow), there - 5);
    assert!(holds_what_it_owes(&chain, token));
    Ok(())
}

// THE REFILLS OF SETTLEMENT AND OF A TRANSACTION'S START pay as well: a
// payer whose fuel does not cover its transaction is refilled while it is
// settled, and the two transfers more are made there; the rows they make
// are counted with what the system stored after settlement, and charged
// to nobody.
#[psibase::test_case(packages("VirtualServer", "StagedTx", "TestStorage"))]
fn a_refill_at_settlement_and_at_a_transactions_start_pays_the_commission(
    chain: Chain,
) -> Result<(), psibase::Error> {
    let erin = account!("erin");
    let token = setup_with(&chain, &[ALICE, BOB], 20_0000);
    new_account(&chain, token, erin);
    invited(&chain, token, BOB, erin);
    let owed = accrue(&chain, BOB, 21);

    // AT SETTLEMENT. He reserves disk that costs more than his fuel; the
    // rest waits in his escrow.
    let fuel = credit_of(&chain, BOB, None);
    let mut bytes = 1_000_000u64;
    while super::disk::quote_cost(&chain, BOB, bytes) < fuel + 1000 {
        bytes *= 2;
    }
    let cost = super::disk::quote_cost(&chain, BOB, bytes);
    buy_fuel(&chain, token, ISSUER, BOB, cost).get()?;
    let held = own_balance(&chain, token, Wrapper::SERVICE);
    let ran = run(&chain, vec![buy(BOB, bytes)]);
    assert_eq!(called_in(&ran.trace, "finishtx", "transfer"), 3);
    assert_eq!(called_in(&ran.trace, "finishtx", "canreceive"), 1);
    assert_eq!(token_calls(&ran.trace).len(), 4);
    assert_eq!(
        escrow_balance(&chain, token, fuel_address(erin, None)),
        owed - owed / 2
    );
    assert_eq!(
        escrow_balance(&chain, token, commission_address(erin)),
        owed / 2
    );
    assert_eq!(
        own_balance(&chain, token, Wrapper::SERVICE),
        held + cost - owed
    );
    // Erin's two escrows are new rows, made after the transaction's
    // storage was read: told with what the system stored after
    // settlement, and no part of what Bob stored.
    assert_eq!(stored_after(&ran.trace), 2 * ESCROW_ROW);
    assert_eq!(ran.billed.disk_added, 0);
    assert_eq!(
        due(&chain, BOB),
        share(
            ran.billed.net_cost + ran.billed.cpu_cost + ran.billed.disk_surge,
            RATE
        )
    );
    assert!(holds_what_it_owes(&chain, token));

    // AT THE START. He reserves disk until his fuel is under what a
    // block's CPU costs: his next transaction is refilled when it is
    // named the payer, before anything of it runs.
    let block = super::helpers::block_cpu_cost(&chain);
    for _ in 0..60 {
        let fuel = credit_of(&chain, BOB, None);
        if fuel < block {
            break;
        }
        // (What he can spend on disk and still pay for the transaction.)
        let spend = fuel.saturating_sub(block / 2 + 80);
        let per_kb = super::disk::quote_cost(&chain, BOB, 1000).max(1);
        let mut bytes = (spend as u128 * 1000 / per_kb as u128) as u64;
        while bytes > 1 && super::disk::quote_cost(&chain, BOB, bytes) > spend {
            bytes -= (bytes / 50).max(1);
        }
        run(&chain, vec![buy(BOB, bytes.max(1))]);
    }
    let low = credit_of(&chain, BOB, None);
    assert!(
        low < block,
        "his fuel is {low}; a block's CPU costs {block}"
    );
    let owed = due(&chain, BOB);
    assert!(owed > 0);
    let before = holdings(&chain, token, erin, false);
    buy_fuel(&chain, token, ISSUER, BOB, 10_0000).get()?;
    let records_before = records(&chain);
    let ran = plain(&chain, BOB);
    assert_eq!(called_in(&ran.trace, "setbillableacc", "transfer"), 3);
    assert_eq!(called_in(&ran.trace, "setbillableacc", "canreceive"), 1);
    assert_eq!(token_calls(&ran.trace).len(), 4);
    let after = holdings(&chain, token, erin, false);
    assert_eq!(
        (after.1 - before.1, after.2 - before.2),
        (owed - owed / 2, owed / 2)
    );
    assert_eq!(stored_after(&ran.trace), 0);
    assert_eq!(
        system_writes(&records_before, &chain, &ran.trace),
        Vec::<i64>::new()
    );
    assert!(holds_what_it_owes(&chain, token));
    Ok(())
}

// A RESERVE HAS ITS ACCOUNT'S INVITER: what a transaction billed to a
// named reserve pays in fees earns for the account's inviter, counted in
// the account's row, and a refill of the reserve pays it.
#[psibase::test_case(packages("VirtualServer", "StagedTx", "TestStorage"))]
fn a_reserve_has_its_accounts_inviter(chain: Chain) -> Result<(), psibase::Error> {
    let token = setup_with(&chain, &[ALICE, BOB], 1000_0000);
    invited(&chain, token, BOB, ALICE);
    accrue(&chain, BOB, 12);
    let reserve = fuel_address(BOB, Some("spare"));
    Tokens::push_from(&chain, ISSUER)
        .transfer(
            token,
            Address::own(ISSUER),
            reserve.clone(),
            50_0000u64.into(),
            "".into(),
            vec![],
            0,
            0,
        )
        .get()?;
    let before = (due(&chain, BOB), holdings(&chain, token, ALICE, true));
    chain.start_block();
    let trace = super::helpers::push_actions(
        &chain,
        vec![
            Wrapper::pack_from(BOB).bill_to_sub("spare".into()),
            Wrapper::pack_from(BOB).conf_buffer(None),
        ],
    );
    assert!(trace.error.is_none(), "{:?}", trace.error_text());
    // (The reserve's first transaction refilled it: what was due before
    // was paid, and this transaction's commission is due now.)
    let after = holdings(&chain, token, ALICE, true);
    assert_eq!(after.0 - before.1 .0, before.0 / 2);
    assert_eq!(after.1 - before.1 .1, before.0 - before.0 / 2);
    assert!(due(&chain, BOB) >= 1, "{}", due(&chain, BOB));
    assert!(super::helpers::reserve_row(&chain, BOB, "spare").is_some());
    assert!(holds_what_it_owes(&chain, token));
    Ok(())
}

/// A refill of `who`: fuel is bought for it and it asks for it.
fn refill(chain: &Chain, token: TID, who: AccountNumber) -> Ran {
    buy_fuel(chain, token, ISSUER, who, 1_0000).get().unwrap();
    run(chain, vec![Wrapper::pack_from(who).refresh_res()])
}

/// All that `inviter` holds, wherever a commission may have been paid.
fn held_by(chain: &Chain, token: TID, inviter: AccountNumber, accepted: bool) -> u64 {
    let (balance, fuel, escrow) = holdings(chain, token, inviter, accepted);
    balance + fuel + escrow
}

// THE COMMISSION IS EXACT: the rate of ALL the fees paid since the last
// refill, rounded down ONCE, at the refill. At a rate under which no
// single transaction's fees earn a unit, many of them still earn the rate
// of their sum; and the fee receiver is owed the rest, to the unit.
#[psibase::test_case(packages("VirtualServer", "StagedTx", "TestStorage"))]
fn many_small_fees_earn_the_rate_of_their_sum_rounded_down_once(
    chain: Chain,
) -> Result<(), psibase::Error> {
    const LOW: u32 = 9_999;
    let token = setup_with(&chain, &[ALICE, BOB], 1000_0000);
    invited(&chain, token, BOB, ALICE);
    set_commission(&chain, LOW);
    let owed_before = fees_owed(&chain);
    let had = held_by(&chain, token, ALICE, true);

    let (mut sum, mut each_rounded, mut to_receiver) = (0u64, 0u64, 0u64);
    for _ in 0..24 {
        let ran = plain(&chain, BOB);
        let fees = ran.billed.net_cost + ran.billed.cpu_cost;
        assert!(share(fees, LOW as u128) == 0, "fees of {fees} earn a unit");
        sum += fees;
        each_rounded += share(fees, LOW as u128);
        to_receiver += ran.fees;
    }
    let exact = share(sum, LOW as u128);
    assert!(
        exact >= 10 && each_rounded == 0,
        "{sum} in fees: {exact} exact, {each_rounded} rounded one by one"
    );
    assert_eq!(account_row(&chain, BOB).unwrap().fees, sum);
    // The fee receiver was owed everything but that, as the count grew.
    assert_eq!(to_receiver, sum - exact);
    assert_eq!(fees_owed(&chain) - owed_before, sum - exact);
    assert!(holds_what_it_owes(&chain, token));

    // The refill pays exactly that, and the count starts again.
    let service_held = own_balance(&chain, token, Wrapper::SERVICE);
    let paid = refill(&chain, token, BOB);
    assert_eq!(held_by(&chain, token, ALICE, true) - had, exact);
    assert_eq!(
        own_balance(&chain, token, Wrapper::SERVICE),
        service_held + 1_0000 - exact
    );
    assert_eq!(paid_to_inviter(&chain, BOB), exact);
    assert_eq!(
        account_row(&chain, BOB).unwrap().fees,
        paid.billed.net_cost + paid.billed.cpu_cost,
        "the count is the fees since the refill"
    );
    assert!(holds_what_it_owes(&chain, token));
    println!("COMMISSION at {LOW} ppm: 24 transactions paid {sum} in fees; {exact} paid at the refill, where rounding each would have paid {each_rounded}");
    Ok(())
}

// A COUNT KEEPS THE RATE IT BEGAN AT until the refill that pays it: what
// was held back from the fee receiver as it grew is what is paid, whatever
// the rate was set to in between. The next count has the new rate.
#[psibase::test_case(packages("VirtualServer", "StagedTx", "TestStorage"))]
fn a_change_of_rate_reaches_an_account_at_its_next_refill(
    chain: Chain,
) -> Result<(), psibase::Error> {
    let token = setup_with(&chain, &[ALICE, BOB], 1000_0000);
    invited(&chain, token, BOB, ALICE);
    let owed = accrue(&chain, BOB, 30);
    for rate in [900_000u32, 0] {
        set_commission(&chain, rate);
        let ran = plain(&chain, BOB);
        let fees = ran.billed.net_cost + ran.billed.cpu_cost;
        assert_eq!(ran.after.1.commission_ppm, RATE as u32, "set to {rate}");
        assert_eq!(counted(&ran), fees, "set to {rate}");
        assert_eq!(ran.fees, fees - accrued(&ran), "set to {rate}");
        assert!(holds_what_it_owes(&chain, token), "set to {rate}");
    }
    let count = account_row(&chain, BOB).unwrap().fees;
    let due_now = due(&chain, BOB);
    assert_eq!(due_now, share(count, RATE));
    assert!(due_now > owed);

    set_commission(&chain, 500_000);
    let had = held_by(&chain, token, ALICE, true);
    let paid = refill(&chain, token, BOB);
    assert_eq!(held_by(&chain, token, ALICE, true) - had, due_now);
    let row = account_row(&chain, BOB).unwrap();
    assert_eq!(row.commission_ppm, 500_000);
    assert_eq!(row.fees, paid.billed.net_cost + paid.billed.cpu_cost);
    assert!(holds_what_it_owes(&chain, token));
    Ok(())
}

// VS-R44, VS-R45. WHAT AN ACCOUNT HAS EVER PAID ITS INVITER is a figure in
// the INVITED account's own row: each refill adds the inviter's own share
// of what it pays (not the share of the inviter's inviter), and nothing
// is written to the inviter's row.
#[psibase::test_case(packages("VirtualServer", "StagedTx", "TestStorage"))]
fn what_an_account_has_paid_its_inviter_is_kept_in_its_own_row(
    chain: Chain,
) -> Result<(), psibase::Error> {
    let token = setup_with(&chain, &[ALICE, BOB, CAROL], 1000_0000);
    // Carol invited Alice, and Alice invited Bob (through her invite 7).
    invited_through(&chain, token, ALICE, CAROL, 3);
    invited_through(&chain, token, BOB, ALICE, 7);
    let row = account_row(&chain, BOB).unwrap();
    assert_eq!(
        (row.inviter, row.inviter2, row.invite, row.commission_paid),
        (ALICE, CAROL, 7, 0)
    );
    let alices_before = account_row(&chain, ALICE).unwrap();

    let mut total = 0;
    for round in 0..2 {
        let owed = accrue(&chain, BOB, 40 + 30 * round);
        let second = share(owed, RATE);
        assert!(second > 0);
        let (alice_had, carol_had) = (
            held_by(&chain, token, ALICE, true),
            held_by(&chain, token, CAROL, true),
        );
        // Nothing is added before the refill pays.
        assert_eq!(paid_to_inviter(&chain, BOB), total, "round {round}");
        refill(&chain, token, BOB);
        let alice_got = held_by(&chain, token, ALICE, true) - alice_had;
        assert_eq!(alice_got, owed - second, "round {round}");
        assert_eq!(
            held_by(&chain, token, CAROL, true) - carol_had,
            second,
            "round {round}"
        );
        total += alice_got;
        assert_eq!(paid_to_inviter(&chain, BOB), total, "round {round}");
    }
    assert!(total > 100, "{total}");
    // Alice's row: not written. (She sent nothing; what she was paid is
    // in her balance and her fuel escrow, and Bob's row says how much.)
    assert_eq!(account_row(&chain, ALICE).unwrap(), alices_before);
    assert_eq!(paid_to_inviter(&chain, ALICE), 0);
    assert_eq!(paid_to_inviter(&chain, CAROL), 0);
    assert!(holds_what_it_owes(&chain, token));
    Ok(())
}

fn gql(chain: &Chain, query: &str, token: &str) -> serde_json::Value {
    let reply: serde_json::Value = chain.graphql_auth(Wrapper::SERVICE, query, token).unwrap();
    assert!(reply["errors"].is_null(), "{query}: {}", reply["errors"]);
    reply["data"].clone()
}

fn refused(chain: &Chain, query: &str, token: &str) -> bool {
    let reply: serde_json::Value = chain.graphql_auth(Wrapper::SERVICE, query, token).unwrap();
    // An error, and nothing told with it.
    !reply["errors"].is_null()
        && reply["data"]
            .as_object()
            .is_none_or(|data| data.values().all(|value| value.is_null()))
}

/// A page of the accounts `inviter` invited, as `token` asks: each
/// (account, invite, commission in units), the last cursor, and whether
/// the page says there is more.
fn page(
    chain: &Chain,
    inviter: AccountNumber,
    args: &str,
    token: &str,
) -> (Vec<(String, u64, u64)>, Option<String>, bool) {
    let data = gql(
        chain,
        &format!(
            r#"query {{ invited(inviter: "{inviter}"{args}) {{
                pageInfo {{ hasNextPage endCursor }}
                edges {{ node {{ account inviter invite commissionUnits }} }} }} }}"#
        ),
        token,
    );
    let rows = data["invited"]["edges"]
        .as_array()
        .unwrap()
        .iter()
        .map(|edge| {
            let node = &edge["node"];
            assert_eq!(node["inviter"].as_str().unwrap(), inviter.to_string());
            (
                node["account"].as_str().unwrap().to_string(),
                node["invite"].as_u64().unwrap(),
                node["commissionUnits"].as_str().unwrap().parse().unwrap(),
            )
        })
        .collect();
    let info = &data["invited"]["pageInfo"];
    (
        rows,
        info["endCursor"].as_str().map(str::to_string),
        info["hasNextPage"].as_bool().unwrap(),
    )
}

// VS-R46. AN INVITER'S LIST IS READ A PAGE AT A TIME, in the order of
// invite and account, each account with its invite and what it has paid;
// a page holds the inviter's own accounts and never another inviter's,
// whichever side of it in the table the other's rows are.
#[psibase::test_case(packages("VirtualServer", "StagedTx", "TestStorage"))]
fn an_inviters_accounts_are_listed_a_page_at_a_time(chain: Chain) -> Result<(), psibase::Error> {
    let token = setup_with(&chain, &[ALICE, BOB, CAROL, DAVE], 1000_0000);
    // Three inviters, in the order of the table's key.
    let mut inviters = [ALICE, CAROL, DAVE];
    inviters.sort_by_key(|account| account.value);
    let [below, middle, above] = inviters;
    invite_account(&chain, token);
    // The middle one invites Bob (who pays fees) and five more, through
    // three invites; the others an account each, through invites whose
    // ids are among the middle one's.
    let name = |text: &str| text.parse::<AccountNumber>().unwrap();
    let mine = [
        (9u32, name("zed")),
        (2, name("yan")),
        (9, BOB),
        (2, name("ann")),
        (4, name("moe")),
        (9, name("abe")),
    ];
    let mut actions: Vec<_> = mine
        .iter()
        .map(|(invite, account)| Wrapper::pack_from(INVITE).set_inviter(*account, middle, *invite))
        .collect();
    actions.push(Wrapper::pack_from(INVITE).set_inviter(name("low"), below, 4));
    actions.push(Wrapper::pack_from(INVITE).set_inviter(name("high"), above, 4));
    run(&chain, actions);
    billing_events(&chain);
    // Bob has paid her a commission.
    accrue(&chain, BOB, 40);
    refill(&chain, token, BOB);
    let bobs = paid_to_inviter(&chain, BOB);
    assert!(bobs >= 40);

    let mut expected: Vec<(u32, AccountNumber)> = mine.to_vec();
    expected.sort_by_key(|(invite, account)| (*invite, account.value));
    let expected: Vec<(String, u64, u64)> = expected
        .into_iter()
        .map(|(invite, account)| {
            (
                account.to_string(),
                invite as u64,
                if account == BOB { bobs } else { 0 },
            )
        })
        .collect();

    let hers = chain.login(middle, Wrapper::SERVICE)?;
    // All of it in one page: her six and nobody else's.
    let (all, _, more) = page(&chain, middle, "", &hers);
    assert_eq!(all, expected);
    assert!(!more);
    // Two at a time: each page starts after the one before, and the
    // page after the last is empty.
    let mut read = Vec::new();
    let mut after = String::new();
    for turn in 0..3 {
        let (rows, cursor, more) = page(&chain, middle, &format!(", first: 2{after}"), &hers);
        assert_eq!(rows.len(), 2, "page {turn}");
        assert!(more, "a full page says there may be more");
        after = format!(r#", after: "{}""#, cursor.unwrap());
        read.extend(rows);
    }
    assert_eq!(read, expected);
    let (rows, _, more) = page(&chain, middle, &format!(", first: 2{after}"), &hers);
    assert_eq!((rows, more), (Vec::new(), false));
    // A page of four, then the two that are left of a page of four.
    let (first, cursor, _) = page(&chain, middle, ", first: 4", &hers);
    let (rest, _, more) = page(
        &chain,
        middle,
        &format!(r#", first: 4, after: "{}""#, cursor.unwrap()),
        &hers,
    );
    assert_eq!((first.as_slice(), rest.as_slice()), expected.split_at(4));
    assert!(!more);
    assert!(refused(
        &chain,
        &format!(
            r#"query {{ invited(inviter: "{middle}", after: "x") {{ edges {{ node {{ account }} }} }} }}"#
        ),
        &hers
    ));

    // The others' lists are their own.
    for (inviter, account) in [(below, "low"), (above, "high")] {
        let theirs = chain.login(inviter, Wrapper::SERVICE)?;
        let (rows, _, _) = page(&chain, inviter, "", &theirs);
        assert_eq!(rows, vec![(account.to_string(), 4, 0)]);
    }

    // AT MOST 100 A PAGE, asked for or not.
    let many: Vec<_> = (0..105u64)
        .map(|i| {
            Wrapper::pack_from(INVITE).set_inviter(AccountNumber::new(1_000_000 + i), below, 1)
        })
        .collect();
    run(&chain, many);
    billing_events(&chain);
    let theirs = chain.login(below, Wrapper::SERVICE)?;
    for args in ["", ", first: 500"] {
        let (rows, cursor, more) = page(&chain, below, args, &theirs);
        assert_eq!(rows.len(), 100, "{args}");
        assert!(more);
        let (rows, _, _) = page(
            &chain,
            below,
            &format!(r#"{args}, after: "{}""#, cursor.unwrap()),
            &theirs,
        );
        // (The 105 of invite 1 come first; `low`, of invite 4, is last.)
        assert_eq!(rows.len(), 6, "{args}");
        assert_eq!(rows[5], ("low".to_string(), 4, 0));
    }
    Ok(())
}

// WHO MAY ASK. An inviter's list is told to the inviter alone; an
// account's own row (its inviter, its invite, what it has paid) to the
// account alone: not to its inviter, and not to anybody signed out.
#[psibase::test_case(packages("VirtualServer", "StagedTx", "TestStorage"))]
fn the_list_is_the_inviters_and_the_row_is_the_accounts(
    chain: Chain,
) -> Result<(), psibase::Error> {
    let token = setup_with(&chain, &[ALICE, BOB, CAROL], 1000_0000);
    invited_through(&chain, token, BOB, ALICE, 7);
    accrue(&chain, BOB, 40);
    refill(&chain, token, BOB);
    let paid = paid_to_inviter(&chain, BOB);
    assert!(paid >= 40);
    let alice = chain.login(ALICE, Wrapper::SERVICE)?;
    let bob = chain.login(BOB, Wrapper::SERVICE)?;
    let carol = chain.login(CAROL, Wrapper::SERVICE)?;

    let list = r#"query { invited(inviter: "alice") { edges { node { account invite commissionUnits } } } }"#;
    let (rows, _, _) = page(&chain, ALICE, "", &alice);
    assert_eq!(rows, vec![("bob".to_string(), 7, paid)]);
    // Not the invited account, not a third, not somebody signed out.
    for (who, token) in [("bob", bob.as_str()), ("carol", &carol), ("nobody", "")] {
        assert!(refused(&chain, list, token), "{who} read alice's list");
    }

    let own = r#"query { invitedBy(account: "bob") { account inviter invite commissionUnits } }"#;
    let row = gql(&chain, own, &bob);
    assert_eq!(
        row["invitedBy"],
        serde_json::json!({
            "account": "bob", "inviter": "alice", "invite": 7, "commissionUnits": paid.to_string()
        })
    );
    // Not his inviter, not a third, not somebody signed out.
    for (who, token) in [("alice", alice.as_str()), ("carol", &carol), ("nobody", "")] {
        assert!(refused(&chain, own, token), "{who} read bob's row");
    }
    // An account nobody invited is told so, and only itself.
    let none = r#"query { invitedBy(account: "carol") { inviter invite } }"#;
    assert!(gql(&chain, none, &carol)["invitedBy"].is_null());
    assert!(refused(&chain, none, &bob));
    Ok(())
}

// VS-R47. ANY ACCOUNT THAT EXISTS MAY BE AN INVITER, A SERVICE'S ACCOUNT
// INCLUDED: `accounts`, a service, is recorded as an inviter and paid
// like any other (it has not accepted the token: the half in tokens is
// in the escrow held for it).
#[psibase::test_case(packages("VirtualServer", "StagedTx", "TestStorage"))]
fn a_services_account_is_an_inviter_and_is_paid(chain: Chain) -> Result<(), psibase::Error> {
    const SERVICE: AccountNumber = psibase::services::accounts::SERVICE;
    let token = setup_with(&chain, &[ALICE, BOB], 1000_0000);
    invited(&chain, token, BOB, SERVICE);
    assert_eq!(inviter_of(&chain, BOB), Some(SERVICE));
    let owed = accrue(&chain, BOB, 41);
    let before = holdings(&chain, token, SERVICE, false);
    refill(&chain, token, BOB);
    let after = holdings(&chain, token, SERVICE, false);
    assert_eq!(
        (after.1 - before.1, after.2 - before.2),
        (owed - owed / 2, owed / 2)
    );
    assert_eq!(paid_to_inviter(&chain, BOB), owed);
    assert!(holds_what_it_owes(&chain, token));
    Ok(())
}

// WHETHER ROWS WRITTEN BEFORE THE FIELDS WERE ADDED STILL DECODE (there
// are no chains to carry over, and nothing in the service migrates a
// row: this records what the encoding does, for whoever asks).
#[test]
fn what_an_account_row_and_the_billing_configuration_of_before_decode_as() {
    use crate::tables::tables::{BillingConfig, DiskAccountRow};
    #[derive(psio::PsszPack, psio::PsszUnpack)]
    struct AccountRowBefore {
        account: AccountNumber,
        fuel: u64,
        events: u8,
        reserved: u64,
        paid: u64,
        cost_basis: u64,
        cost_in_use: u64,
        reading: u128,
        accrued: u64,
        taken: u64,
        last_block: u32,
    }
    #[derive(psio::PsszPack, psio::PsszUnpack)]
    struct BillingConfigBefore {
        token: TID,
        fee_receiver: AccountNumber,
        enabled: bool,
        history_price: u64,
        quiet_discount_ppm: u32,
    }
    let row = psio::to_pssz(&AccountRowBefore {
        account: ALICE,
        fuel: 7,
        events: 1,
        reserved: 2,
        paid: 3,
        cost_basis: 4,
        cost_in_use: 5,
        reading: 6,
        accrued: 8,
        taken: 9,
        last_block: 10,
    });
    let config = psio::to_pssz(&BillingConfigBefore {
        token: 1,
        fee_receiver: ALICE,
        enabled: true,
        history_price: 0,
        quiet_discount_ppm: 0,
    });
    // NEITHER DECODES: a record of fixed-size fields has no missing
    // fields. A chain that had such rows would need them rewritten.
    assert!(psio::from_pssz::<DiskAccountRow>(&row).is_err());
    assert!(psio::from_pssz::<BillingConfig>(&config).is_err());
}
