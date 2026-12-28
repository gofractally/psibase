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
    accept, account_row, account_row_bytes, all_writes, assert_error, billing_events, buy_fuel,
    called_in, credit_of, escrow_balance, own_balance, records, stored_after, system_writes,
    token_calls, Tokens, ISSUER,
};
use crate::Wrapper;
use psibase::services::token_types::TID;
use psibase::services::tokens::{Address, STATE_ASK, STATE_REJECT};
use psibase::services::virtual_server::{
    commission_address, fuel_address, DiskParams, BILLING_HISTORY, BILLING_QUIET,
};
use psibase::{account, tester::PRODUCER_ACCOUNT, AccountNumber, Chain, Push, ServiceWrapper};

/// What a row of the token service's escrows is billed as: a key of 40
/// bytes and a value of 40 (the tag is one fixed 64-bit word, whatever it
/// is), which the node counts as 80 + 12 + 25 = 117.
const ESCROW_ROW: i64 = psibase::storage_cost(40, 40) as i64;

const INVITE: AccountNumber = account!("invite");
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

/// `invite` records that `account` was invited by `inviter`.
pub(super) fn invited(chain: &Chain, token: TID, account: AccountNumber, inviter: AccountNumber) {
    invite_account(chain, token);
    Wrapper::push_from(chain, INVITE)
        .set_inviter(account, inviter)
        .get()
        .unwrap();
    billing_events(chain);
}

fn inviter_of(chain: &Chain, account: AccountNumber) -> Option<AccountNumber> {
    ask::<Option<AccountNumber>>(chain, Wrapper::pack_from(ALICE).get_inviter(account))
}

/// The commission due from `account` to its inviter.
pub(super) fn due(chain: &Chain, account: AccountNumber) -> u64 {
    account_row(chain, account).map_or(0, |row| row.commission)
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
    ran.after.1.commission - ran.before.1.commission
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
/// commission it added, and what it added to the fees owed.
fn measured(chain: &Chain, who: AccountNumber) -> (u64, u64, u64) {
    chain.start_block();
    let before = (
        credit_of(chain, who, None),
        due(chain, who),
        fees_owed(chain),
    );
    Wrapper::push_from(chain, who)
        .conf_buffer(None)
        .get()
        .unwrap();
    (
        before.0 - credit_of(chain, who, None),
        due(chain, who) - before.1,
        fees_owed(chain) - before.2,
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
            Wrapper::push_from(&chain, sender).set_inviter(BOB, ALICE),
            "Unauthorized",
        );
    }
    // Not the service itself either (a transaction the producers stage).
    assert!(chain
        .propose::<Wrapper>(PRODUCER_ACCOUNT, Wrapper::SERVICE)
        .set_inviter(BOB, ALICE)
        .get()
        .is_err());
    assert_eq!(inviter_of(&chain, BOB), None);

    // An inviter is an account that exists, and not this service.
    assert_error(
        Wrapper::push_from(&chain, INVITE).set_inviter(BOB, account!("nobody")),
        "the inviter is not an account",
    );
    assert_error(
        Wrapper::push_from(&chain, INVITE).set_inviter(BOB, Wrapper::SERVICE),
        "the inviter is not an account",
    );

    Wrapper::push_from(&chain, INVITE)
        .set_inviter(BOB, ALICE)
        .get()?;
    assert_eq!(inviter_of(&chain, BOB), Some(ALICE));
    assert_eq!(account_row(&chain, BOB).unwrap().inviter, ALICE);

    // Once: never changed, by anyone.
    chain.start_block();
    assert_error(
        Wrapper::push_from(&chain, INVITE).set_inviter(BOB, CAROL),
        "the account has an inviter",
    );
    assert_error(
        Wrapper::push_from(&chain, INVITE).set_inviter(BOB, ALICE),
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
        vec![Wrapper::pack_from(INVITE).set_inviter(DAVE, ALICE)],
    );
    let row = account_row(&chain, DAVE).expect("the row is made");
    assert_eq!(
        (row.inviter, row.inviter2, row.commission, row.fuel),
        (ALICE, AccountNumber::new(0), 0, 0)
    );
    // (The row is written inside `invite`'s action: `transact` tells
    // its bytes with that action's, and the service, which measured its
    // own write, takes them off that figure: `all_writes`.)
    assert_eq!(
        all_writes(&before, &chain, &set.trace),
        vec![account_row_bytes(&chain, &row)]
    );
    // (110 bytes of value and 19 of key: 129 + 12 + 65. Charged to
    // nobody.)
    assert_eq!(account_row_bytes(&chain, &row), 206);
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

    // Bob has: a tenth of what he pays, rounded down, is counted in his
    // own row, and the fee receiver is owed the rest. He pays no more.
    let mut total = 0;
    for i in 0..5 {
        let before = records(&chain);
        let his = plain(&chain, BOB);
        let fees = his.billed.net_cost + his.billed.cpu_cost;
        assert_eq!(his.paid as u64, fees, "transaction {i}");
        let commission = share(fees, RATE);
        assert!(
            commission >= 1 && fees % 10 != 0 || commission * 10 == fees,
            "{fees}"
        );
        assert_eq!(accrued(&his), commission, "transaction {i}");
        assert_eq!(his.fees, fees - commission, "transaction {i}");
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
        assert_eq!(stored_after(&chain), 0, "transaction {i}");
        total += commission;
        println!(
            "COMMISSION transaction {i}: fees {fees} (net {}, cpu {}), commission {commission}",
            his.billed.net_cost, his.billed.cpu_cost
        );
    }
    assert_eq!(due(&chain, BOB), total);
    assert_eq!(own_balance(&chain, token, Wrapper::SERVICE), held);
    assert_eq!(
        holdings(&chain, token, ALICE, true),
        alice_has,
        "nothing is paid until a refill"
    );
    assert!(holds_what_it_owes(&chain, token));
    Ok(())
}

// VS-R38, the rounding and the rate; and the other fees that count: less
// what an account that is sent no event is let off.
#[psibase::test_case(packages("VirtualServer", "StagedTx", "TestStorage"))]
fn the_commission_is_the_rate_of_the_fees_rounded_down(chain: Chain) -> Result<(), psibase::Error> {
    let token = setup_with(&chain, &[ALICE, BOB], 1000_0000);
    invited(&chain, token, BOB, ALICE);

    // ROUNDED DOWN, EACH TRANSACTION BY ITSELF.
    let small = plain(&chain, BOB);
    let fees = small.billed.net_cost + small.billed.cpu_cost;
    println!(
        "COMMISSION a plain transaction on an idle chain pays {fees} in fees: commission {}",
        share(fees, RATE)
    );
    assert_eq!(accrued(&small), share(fees, RATE));
    assert_eq!(small.fees, fees - share(fees, RATE));
    let mut rounded = fees % 10 != 0;
    for rate in [333_333u32, 999_999, 1_000_000, 0, 1, 100_000] {
        set_commission(&chain, rate);
        let ran = plain(&chain, BOB);
        let fees = ran.billed.net_cost + ran.billed.cpu_cost;
        assert_eq!(accrued(&ran), share(fees, rate as u128), "rate {rate}");
        assert_eq!(ran.fees, fees - accrued(&ran), "rate {rate}");
        rounded |= (fees as u128 * rate as u128) % 1_000_000 != 0;
    }
    assert!(rounded, "no case was rounded");

    // THE PRICE OF A RECORD IN THE HISTORY COUNTS.
    for (price, rate) in [(1009u64, 100_000u32), (1009, 333_333), (7, 999_999)] {
        set_commission(&chain, rate);
        set_billing_params(&chain, price, 0);
        Wrapper::push_from(&chain, BOB)
            .set_billing_events(BILLING_HISTORY)
            .get()?;
        let (paid, commission, to_receiver) = measured(&chain, BOB);
        assert!(paid > price);
        assert_eq!(
            commission,
            share(paid, rate as u128),
            "price {price}, rate {rate}"
        );
        assert_eq!(to_receiver, paid - commission, "price {price}, rate {rate}");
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
    set_commission(&chain, 500_000);
    set_billing_params(&chain, 0, 500_000);
    Wrapper::push_from(&chain, BOB)
        .set_billing_events(BILLING_QUIET)
        .get()?;
    let (paid, commission, to_receiver) = measured(&chain, BOB);
    assert!(paid > 0);
    assert_eq!(commission, paid / 2);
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
    assert_eq!(
        accrued(&stored),
        share(fees, 250_000),
        "the surge fee counts, the curve's price does not"
    );
    assert_eq!(stored.fees, fees - accrued(&stored));
    println!("COMMISSION storing: curve {curve} (no commission), surge {surge}, bandwidth and CPU {}: commission {}", fees - surge, accrued(&stored));

    // Reserved: the same.
    let bought = run(&chain, vec![buy(BOB, 40_000)]);
    let (curve, surge) = (bought.billed.disk_curve, bought.billed.disk_surge);
    assert!(curve > 0 && surge > 0, "curve {curve}, surge {surge}");
    let fees = bought.billed.net_cost + bought.billed.cpu_cost + surge;
    assert_eq!(accrued(&bought), share(fees, 250_000));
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
    assert_eq!(accrued(&bought), share(fees, 250_000));
    assert_eq!(bought.fees, fees - accrued(&bought));
    let gave = run(&chain, vec![sell(BOB, 200_000_000)]);
    let fees = gave.billed.net_cost + gave.billed.cpu_cost;
    assert_eq!(accrued(&gave), share(fees, 250_000));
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
        // (What the transaction stored besides its record: the escrow
        // row, 80 bytes of key and value in the token service and so 117.
        // Stored inside the payer's own action, `refresh_res`, and taken
        // off that action's figure by the service: `all_writes`.)
        assert_eq!(
            all_writes(&records_before, &chain, &refill.trace),
            // (and the log entries of the refill's three transfers)
            vec![ESCROW_ROW, 3 * super::helpers::TRANSFER_LOG],
            "{why}"
        );
        assert!(holds_what_it_owes(&chain, token), "{why}");

        // A second payment makes no row more.
        let owed_again = accrue(&chain, payer, 12);
        buy_fuel(&chain, token, ISSUER, payer, 10_0000).get()?;
        let records_before = records(&chain);
        let refill = run(&chain, vec![Wrapper::pack_from(payer).refresh_res()]);
        // (Its three transfers' log entries, as before, and no row; and
        // the payer is charged for none of them, as before.)
        assert_eq!(
            all_writes(&records_before, &chain, &refill.trace),
            vec![3 * super::helpers::TRANSFER_LOG],
            "{why}"
        );
        assert_eq!(
            (refill.billed.disk_added, refill.billed.disk_cost),
            (0, 0),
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
            psibase::services::tokens::TransferFlags::NONE,
            psibase::services::tokens::Terms::NONE,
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
            psibase::services::tokens::TransferFlags::NONE,
            psibase::services::tokens::Terms::NONE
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
    assert_eq!(called_in(&ran.trace, "endTransaction", "transfer"), 3);
    assert_eq!(called_in(&ran.trace, "endTransaction", "canreceive"), 1);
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
    // storage was read: they wait for the next settlement, which is told
    // of them as the system's, and are no part of what Bob stored.
    // (With them, the log entries of the three transfers settlement
    // made: the take of his escrow and the two that pay the commission.)
    assert_eq!(
        stored_after(&chain),
        2 * ESCROW_ROW + 3 * super::helpers::TRANSFER_LOG
    );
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
    assert_eq!(called_in(&ran.trace, "startTransaction", "transfer"), 3);
    assert_eq!(called_in(&ran.trace, "startTransaction", "canreceive"), 1);
    assert_eq!(token_calls(&ran.trace).len(), 4);
    let after = holdings(&chain, token, erin, false);
    assert_eq!(
        (after.1 - before.1, after.2 - before.2),
        (owed - owed / 2, owed / 2)
    );
    assert_eq!(stored_after(&chain), 0);
    // (The log entries of the three transfers the refill made, and
    // nothing else.)
    assert_eq!(
        system_writes(&records_before, &chain, &ran.trace),
        vec![3 * super::helpers::TRANSFER_LOG]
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
            psibase::services::tokens::TransferFlags::NONE,
            psibase::services::tokens::Terms::NONE,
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
