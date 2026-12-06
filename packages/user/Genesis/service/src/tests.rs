use crate::{Wrapper, ACCOUNTS_FUEL, MAX_ISSUED, PRODUCER_FUEL, PSI, ROOT_FUEL, SPONSOR_FUEL, SYMBOL, TREASURY, WELCOME_BALANCE};
use psibase::services::accounts::{NewAccountMode, Wrapper as Accounts};
use psibase::services::producers;
use psibase::services::symbol::Wrapper as Symbol;
use psibase::services::token_types::Quantity;
use psibase::services::tokens2::{Address, Wrapper as Tokens2};
use psibase::services::virtual_server::{fuel_address, Wrapper as VirtualServer};
use psibase::tester::PRODUCER_ACCOUNT;
use psibase::*;

/// What `account` can spend, asked by the account itself (a query: not billed).
fn balance(chain: &Chain, token: u32, account: AccountNumber) -> u64 {
    let trace = chain.run_action(
        RunMode::RPC,
        false,
        Tokens2::pack_from(account).getBalance(token, account),
    );
    assert!(trace.error.is_none(), "{:?}", trace.error_text());
    psio::from_pssz::<Quantity>(&trace.action_traces[0].raw_retval)
        .unwrap()
        .value
}

/// The account's fuel, asked of the billing service by the account
/// itself: its credit and what waits in its fuel escrow
/// (gofractally/psibase#2408).
fn fuel(chain: &Chain, _token: u32, account: AccountNumber) -> u64 {
    let trace = chain.run_action(
        RunMode::RPC,
        false,
        VirtualServer::pack_from(account).get_resources(account),
    );
    assert!(trace.error.is_none(), "{:?}", trace.error_text());
    psio::from_pssz::<Quantity>(&trace.action_traces[0].raw_retval)
        .unwrap()
        .value
}

/// With billing on, a transaction is sent by an account that has fuel: the
/// producer creates the accounts the tests need.
fn new_account(chain: &Chain, account: AccountNumber) -> Result<(), Error> {
    Accounts::push_from(chain, PRODUCER_ACCOUNT)
        .newAccount(account, account!("auth-any"), NewAccountMode::KeepExisting)
        .get()?;
    Ok(())
}

/// A test chain is booted without this package, which is then installed on
/// it: the package's postboot script, which a boot that includes the package
/// runs last, has not run. This runs its `start`, as `vserver`, as the boot
/// does. (The other postboot action, pointing the bare network name at the
/// landing page, needs the pages, which a test chain does not carry.)
fn start(chain: &Chain) -> Result<(), Error> {
    chain
        .propose::<Wrapper>(PRODUCER_ACCOUNT, VirtualServer::SERVICE)
        .start()
        .get()?;
    Ok(())
}

// A chain booted with this package has the default token, with its symbol,
// all of it issued; billing in it, switched on; and the accounts that act
// from the first block funded.
#[psibase::test_case(packages("Genesis", "StagedTx"))]
fn a_booted_network_has_its_token_and_billing(chain: Chain) -> Result<(), Error> {
    // Before the network is started, the token is there and billing is set
    // to take it, but is not on.
    assert!(!VirtualServer::push_from(&chain, PRODUCER_ACCOUNT)
        .is_billing_enabled()
        .get()?);
    start(&chain)?;
    // It starts once.
    assert!(start(&chain).is_err());

    let token = Wrapper::push_from(&chain, PRODUCER_ACCOUNT)
        .get_token()
        .get()?
        .expect("no default token");

    let row = Tokens2::push_from(&chain, PRODUCER_ACCOUNT)
        .getToken(token)
        .get()?
        .expect("the token does not exist");
    assert_eq!(row.precision, 4);
    assert_eq!(row.max_issued, MAX_ISSUED);
    assert_eq!(row.issued, MAX_ISSUED);
    assert_eq!(row.symbol, SYMBOL);
    assert_eq!(
        Symbol::push_from(&chain, PRODUCER_ACCOUNT).getTokenOf(SYMBOL).get()?,
        Some(token)
    );
    assert_eq!(
        Symbol::push_from(&chain, PRODUCER_ACCOUNT).getSaleToken().get()?,
        token
    );
    // The shop is open from the boot: every length is on sale at its price,
    // and the symbol service was never billed for opening it.
    for length in crate::SYMBOL_SALE_LENGTHS {
        assert_eq!(
            Symbol::push_from(&chain, PRODUCER_ACCOUNT).getPrice(length).get()?.value,
            crate::SYMBOL_SALE_PRICE,
            "length {length}"
        );
    }
    assert_eq!(fuel(&chain, token, Symbol::SERVICE), 0);

    let vserver = VirtualServer::push_from(&chain, PRODUCER_ACCOUNT);
    assert!(vserver.is_billing_enabled().get()?);
    assert_eq!(vserver.get_billing_token().get()?, Some(token));
    assert_eq!(vserver.get_fee_receiver().get()?, Some(PRODUCER_ACCOUNT));

    // The producer has been billed for the transactions above, and no more.
    let producer_fuel = fuel(&chain, token, PRODUCER_ACCOUNT);
    assert!(producer_fuel < PRODUCER_FUEL && producer_fuel > PRODUCER_FUEL - 100 * PSI);
    assert_eq!(balance(&chain, token, PRODUCER_ACCOUNT), TREASURY);
    assert_eq!(fuel(&chain, token, producers::ROOT), ROOT_FUEL);

    // Everything else is held to fund new accounts.
    assert_eq!(
        Wrapper::push_from(&chain, PRODUCER_ACCOUNT).get_remaining().get()?.value,
        MAX_ISSUED - TREASURY - PRODUCER_FUEL - ROOT_FUEL - ACCOUNTS_FUEL
    );

    // An account nobody has funded cannot send a transaction.
    let nobody = account!("nobodyhere");
    new_account(&chain, nobody)?;
    let refused = Wrapper::push_from(&chain, nobody).get_token();
    assert!(
        refused
            .trace
            .error_text()
            .is_some_and(|e| e.contains("nobodyhere has insufficient resource balance")),
        "{:?}",
        refused.trace.error_text()
    );
    Ok(())
}

// The sign-up sponsor creates an account and has it funded: 100 PSI that
// land in its balance with nothing for its owner to do, and one standard
// resource buffer of fuel, which is more than the fifth of a buffer under
// which a page would refill it from the balance.
// The account can then send a transaction, which is billed.
#[psibase::test_case(packages("Genesis", "StagedTx"))]
fn a_new_account_is_funded_and_can_act(chain: Chain) -> Result<(), Error> {
    start(&chain)?;
    let token = Wrapper::push_from(&chain, PRODUCER_ACCOUNT)
        .get_token()
        .get()?
        .unwrap();
    let sponsor = account!("signupsvc");
    let carol = account!("carolcarol");
    new_account(&chain, sponsor)?;

    // Only a producer names a sponsor, and only a sponsor funds accounts.
    assert!(Wrapper::push_from(&chain, PRODUCER_ACCOUNT)
        .welcome(PRODUCER_ACCOUNT)
        .trace
        .error_text()
        .is_some_and(|e| e.contains("only a sign-up sponsor funds new accounts")));
    Wrapper::push_from(&chain, PRODUCER_ACCOUNT)
        .set_sponsor(sponsor, true)
        .get()?;
    assert_eq!(fuel(&chain, token, sponsor), SPONSOR_FUEL);
    assert!(Wrapper::push_from(&chain, sponsor)
        .set_sponsor(carol, true)
        .trace
        .error_text()
        .is_some_and(|e| e.contains("only a producer names a sign-up sponsor")));

    // The sponsor creates the account and welcomes it.
    let before = Wrapper::push_from(&chain, PRODUCER_ACCOUNT).get_remaining().get()?.value;
    Accounts::push_from(&chain, sponsor)
        .newAccount(carol, account!("auth-any"), NewAccountMode::KeepExisting)
        .get()?;
    let welcome_fuel = VirtualServer::push_from(&chain, PRODUCER_ACCOUNT)
        .std_buffer_cost()
        .get()?
        .value;
    assert!(welcome_fuel > 0);
    Wrapper::push_from(&chain, sponsor).welcome(carol).get()?;
    assert_eq!(balance(&chain, token, carol), WELCOME_BALANCE);
    // (The price of a buffer moves a little with every block.)
    let given = fuel(&chain, token, carol);
    assert!(given >= welcome_fuel * 9 / 10 && given <= welcome_fuel * 11 / 10, "{given} {welcome_fuel}");
    println!("a standard buffer of fuel at boot prices: {given} (1/10000 PSI)");
    // The sponsor's fuel was topped back up before its own transaction was
    // billed, and the funds for new accounts paid for all of it.
    let sponsor_fuel = fuel(&chain, token, sponsor);
    assert!(sponsor_fuel <= SPONSOR_FUEL && sponsor_fuel > SPONSOR_FUEL - 20 * PSI);
    let after = Wrapper::push_from(&chain, PRODUCER_ACCOUNT).get_remaining().get()?.value;
    assert!(before - after >= WELCOME_BALANCE + given);
    assert!(before - after < WELCOME_BALANCE + given + 20 * PSI);

    // THE NETWORK TOKEN'S ISSUER (this service) HAS GIVEN UP BOTH RIGHTS:
    // the token says so, for good, and nobody freezes an address of it.
    let psi = Tokens2::push_from(&chain, PRODUCER_ACCOUNT).getToken(token).get()?.unwrap();
    assert_eq!(psi.flags & 3, 3, "PSI is not unrecallable and unfreezable");
    assert_eq!(psi.issuer, Wrapper::SERVICE);
    for (who, address) in [
        (PRODUCER_ACCOUNT, Address::own(account!("vserver"))),
        (carol, fuel_address(carol, None)),
        (sponsor, Address::own(carol)),
    ] {
        assert!(Tokens2::push_from(&chain, who).freeze(token, address, true).trace.error.is_some());
    }

    // Carol pays the producer one PSI: it lands (the producer accepts PSI),
    // and her fuel pays for the transaction.
    Tokens2::push_from(&chain, carol)
        .transfer(
            token,
            Address::own(carol),
            Address::own(PRODUCER_ACCOUNT),
            Quantity::new(PSI),
            "".into(),
            vec![],
            0,
            0,
        )
        .get()?;
    assert_eq!(balance(&chain, token, carol), WELCOME_BALANCE - PSI);
    let carol_fuel = fuel(&chain, token, carol);
    assert!(carol_fuel < given && carol_fuel > 0, "{carol_fuel}");

    // A sponsor that is no longer one funds nobody.
    Wrapper::push_from(&chain, PRODUCER_ACCOUNT)
        .set_sponsor(sponsor, false)
        .get()?;
    assert!(Wrapper::push_from(&chain, sponsor)
        .welcome(carol)
        .trace
        .error_text()
        .is_some_and(|e| e.contains("only a sign-up sponsor funds new accounts")));
    Ok(())
}
