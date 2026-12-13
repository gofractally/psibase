use crate::{
    Wrapper, ACCOUNTS_FUEL, MAX_ISSUED, PRODUCER_FUEL, PSI, ROOT_FUEL, SPONSOR_FUEL, SYMBOL,
    TREASURY, WELCOME_BALANCE,
};
use psibase::services::accounts::{NewAccountMode, Wrapper as Accounts};
use psibase::services::producers;
use psibase::services::symbol::Wrapper as Symbol;
use psibase::services::token_types::Quantity;
use psibase::services::tokens::{self, Address, AddressRow, Wrapper as Tokens, KIND_PENDING};
use psibase::services::virtual_server::{fuel_address, Wrapper as VirtualServer};
use psibase::tester::PRODUCER_ACCOUNT;
use psibase::*;

/// What `account` can spend, asked by the account itself (a query: not billed).
fn balance(chain: &Chain, token: u32, account: AccountNumber) -> u64 {
    let trace = chain.run_action(
        RunMode::RPC,
        false,
        Tokens::pack_from(account).getBalance(token, account),
    );
    assert!(trace.error.is_none(), "{:?}", trace.error_text());
    psio::from_pssz::<Quantity>(&trace.action_traces[0].raw_retval)
        .unwrap()
        .value
}

/// The account's fuel, asked of the billing service by the account
/// itself: its fuel and what waits in its fuel escrow
/// (gofractally/psibase#2408).
fn fuel(chain: &Chain, _token: u32, account: AccountNumber) -> u64 {
    let trace = chain.run_action(
        RunMode::RPC,
        false,
        VirtualServer::pack_from(account).get_resources(account),
    );
    assert!(trace.error.is_none(), "{:?}", trace.error_text());
    let has = psio::from_pssz::<psibase::services::virtual_server::Fuel>(
        &trace.action_traces[0].raw_retval,
    )
    .unwrap();
    has.fuel + has.escrow
}

/// The transfers of `token` that wait for `account`, held by this service:
/// the rows `{genesis, account, waiting, tag}`, read from the token
/// service's table of addresses as the tester may (a waiting transfer's tag
/// is made by the chain, so the rows are found by their range).
fn waiting(chain: &Chain, token: u32, account: AccountNumber) -> Vec<AddressRow> {
    chain.select_chain();
    let mut range = psio::to_key(&(tokens::SERVICE, tokens::ADDRESS_TABLE));
    range.extend_from_slice(&psio::to_key(&0u8));
    range.extend_from_slice(&psio::to_key(&(
        account,
        token,
        Wrapper::SERVICE,
        KIND_PENDING,
    )));
    // The handle is the range: a key is what follows it, and the handle's
    // end is the range's end.
    let handle = KvHandle::new(DbId::Service, &range, KvMode::Read);
    let mut from = Vec::new();
    let mut rows = Vec::new();
    while let Some((key, value)) = psibase::kv_first(&handle, &from, &[]) {
        rows.push(psio::from_pssz::<AddressRow>(&value).unwrap());
        from = key;
        from.push(0);
    }
    rows
}

/// The address of a transfer that waits.
fn waiting_address(row: &AddressRow) -> Address {
    Address {
        trustee: row.trustee,
        beneficiary: row.beneficiary,
        kind: row.kind,
        tag: format!("{:016x}{:016x}", row.tag_hi, row.tag_lo),
    }
}

/// Whether `account` has accepted `token`: it has a balance row of it
/// (asked by the account itself).
fn accepted(chain: &Chain, token: u32, account: AccountNumber) -> bool {
    let trace = chain.run_action(
        RunMode::RPC,
        false,
        Tokens::pack_from(account).getEscrow(token, Address::own(account)),
    );
    assert!(trace.error.is_none(), "{:?}", trace.error_text());
    psio::from_pssz::<tokens::Escrow>(&trace.action_traces[0].raw_retval)
        .unwrap()
        .exists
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

    let row = Tokens::push_from(&chain, PRODUCER_ACCOUNT)
        .getToken(token)
        .get()?
        .expect("the token does not exist");
    assert_eq!(row.precision, 4);
    assert_eq!(row.max_issued, MAX_ISSUED);
    assert_eq!(row.issued, MAX_ISSUED);
    assert_eq!(row.symbol, SYMBOL);
    assert_eq!(
        Symbol::push_from(&chain, PRODUCER_ACCOUNT)
            .getTokenOf(SYMBOL)
            .get()?,
        Some(token)
    );
    assert_eq!(
        Symbol::push_from(&chain, PRODUCER_ACCOUNT)
            .getSaleToken()
            .get()?,
        token
    );
    // The shop is open from the boot: every length is on sale at its price,
    // and the symbol service was never billed for opening it.
    for length in crate::SYMBOL_SALE_LENGTHS {
        assert_eq!(
            Symbol::push_from(&chain, PRODUCER_ACCOUNT)
                .getPrice(length)
                .get()?
                .value,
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
        Wrapper::push_from(&chain, PRODUCER_ACCOUNT)
            .get_remaining()
            .get()?
            .value,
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

// The sign-up sponsor creates an account and has it funded
// (gofractally/psibase#2404: nothing lands in an account's own balance
// without that account's act, and holding a token means having accepted
// its issuer's terms):
//
// * 100 PSI that WAIT for it, held by this service (`{genesis, account,
//   waiting}`): the account has not accepted PSI and its own balance is 0;
// * one standard resource buffer of fuel, held by `vserver` for it, which
//   needs no acceptance: the account can send a transaction, which is
//   billed, before it has accepted anything;
// * once the account accepts PSI (its own act) and claims the payment (its
//   own transfer), it holds 100 PSI.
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
    let before = Wrapper::push_from(&chain, PRODUCER_ACCOUNT)
        .get_remaining()
        .get()?
        .value;
    Accounts::push_from(&chain, sponsor)
        .newAccount(carol, account!("auth-any"), NewAccountMode::KeepExisting)
        .get()?;
    let welcome_fuel = VirtualServer::push_from(&chain, PRODUCER_ACCOUNT)
        .std_buffer_cost()
        .get()?
        .value;
    assert!(welcome_fuel > 0);
    Wrapper::push_from(&chain, sponsor).welcome(carol).get()?;

    // NOTHING WAS ACCEPTED FOR HER AND NOTHING LANDED: she has no balance
    // row of PSI, and what she can spend is 0.
    assert!(
        !accepted(&chain, token, carol),
        "the sign-up accepted PSI for the account"
    );
    assert_eq!(balance(&chain, token, carol), 0);
    // The 100 PSI wait for her, held by this service on the waiting terms:
    // either party takes the whole of it, nobody a part.
    let held = waiting(&chain, token, carol);
    assert_eq!(held.len(), 1, "{held:?}");
    assert_eq!(
        (held[0].trustee, held[0].beneficiary, held[0].kind),
        (Wrapper::SERVICE, carol, KIND_PENDING)
    );
    assert_eq!(held[0].amount, WELCOME_BALANCE);
    assert_eq!(
        held[0].terms,
        tokens::TRUSTEE_WITHDRAWS | tokens::BENEFICIARY_WITHDRAWS | tokens::ALL_OR_NOTHING
    );
    let welcome = waiting_address(&held[0]);
    // Her fuel is held by `vserver` for her, which needed no acceptance.
    // (The price of a buffer moves a little with every block.)
    let given = fuel(&chain, token, carol);
    assert!(
        given >= welcome_fuel * 9 / 10 && given <= welcome_fuel * 11 / 10,
        "{given} {welcome_fuel}"
    );
    println!("a standard buffer of fuel at boot prices: {given} (1/10000 PSI)");
    // The sponsor's fuel was topped back up before its own transaction was
    // billed, and the funds for new accounts paid for all of it: the
    // payment that waits has left what this service holds to fund accounts.
    let sponsor_fuel = fuel(&chain, token, sponsor);
    assert!(sponsor_fuel <= SPONSOR_FUEL && sponsor_fuel > SPONSOR_FUEL - 20 * PSI);
    let after = Wrapper::push_from(&chain, PRODUCER_ACCOUNT)
        .get_remaining()
        .get()?
        .value;
    assert!(before - after >= WELCOME_BALANCE + given);
    assert!(before - after < WELCOME_BALANCE + given + 20 * PSI);

    // SHE CAN ACT FROM HER FIRST MINUTE, without having accepted PSI: a
    // transaction of hers goes through and her fuel pays for it.
    Wrapper::push_from(&chain, carol).get_token().get()?;
    let after_first = fuel(&chain, token, carol);
    assert!(
        after_first < given && after_first > 0,
        "{after_first} {given}"
    );
    assert!(!accepted(&chain, token, carol));

    // She cannot take the payment before she accepts PSI: a claim does not
    // accept by itself. Nor has she anything to send.
    let claim = |chain: &Chain| {
        Tokens::push_from(chain, carol).transfer(
            token,
            welcome.clone(),
            Address::own(carol),
            Quantity::new(WELCOME_BALANCE),
            "".into(),
            vec![],
            0,
            0,
        )
    };
    assert!(
        claim(&chain)
            .trace
            .error_text()
            .is_some_and(|e| e.contains("has not accepted this token")),
        "a claim before the acceptance went through"
    );
    assert!(Tokens::push_from(&chain, carol)
        .transfer(
            token,
            Address::own(carol),
            Address::own(PRODUCER_ACCOUNT),
            Quantity::new(PSI),
            "".into(),
            vec![],
            0,
            0
        )
        .trace
        .error
        .is_some());
    assert_eq!(waiting(&chain, token, carol).len(), 1);

    // HER OWN TWO ACTS: she accepts PSI, and still holds none; she claims
    // the payment, and holds 100. Nothing waits any more.
    Tokens::push_from(&chain, carol).accept(token).get()?;
    assert!(accepted(&chain, token, carol));
    assert_eq!(balance(&chain, token, carol), 0);
    claim(&chain).get()?;
    assert_eq!(balance(&chain, token, carol), WELCOME_BALANCE);
    assert!(waiting(&chain, token, carol).is_empty());
    // The claim moved nothing of what is left to fund accounts.
    assert_eq!(
        Wrapper::push_from(&chain, PRODUCER_ACCOUNT)
            .get_remaining()
            .get()?
            .value,
        after
    );

    // THE NETWORK TOKEN'S ISSUER (this service) HAS GIVEN UP BOTH RIGHTS:
    // the token says so, for good, and nobody freezes an address of it.
    let psi = Tokens::push_from(&chain, PRODUCER_ACCOUNT)
        .getToken(token)
        .get()?
        .unwrap();
    assert_eq!(psi.flags & 3, 3, "PSI is not unrecallable and unfreezable");
    assert_eq!(psi.issuer, Wrapper::SERVICE);
    for (who, address) in [
        (PRODUCER_ACCOUNT, Address::own(account!("vserver"))),
        (carol, fuel_address(carol, None)),
        (sponsor, Address::own(carol)),
    ] {
        assert!(Tokens::push_from(&chain, who)
            .freeze(token, address, true)
            .trace
            .error
            .is_some());
    }

    // Carol pays the producer one PSI: it lands (the producer accepts PSI),
    // and her fuel pays for the transaction.
    Tokens::push_from(&chain, carol)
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
    assert!(carol_fuel < after_first && carol_fuel > 0, "{carol_fuel}");

    // A SECOND WELCOME is as it was: `welcome` is paid each time a sponsor
    // asks (the sign-up asks once, in the transaction that creates the
    // account). It waits too, although she now accepts PSI: nothing of a
    // welcome lands by itself.
    Tokens::push_from(&chain, carol)
        .setState(token, tokens::STATE_ACCEPT)
        .get()?;
    Wrapper::push_from(&chain, sponsor).welcome(carol).get()?;
    assert_eq!(balance(&chain, token, carol), WELCOME_BALANCE - PSI);
    let again = waiting(&chain, token, carol);
    assert_eq!(again.len(), 1);
    assert_eq!(again[0].amount, WELCOME_BALANCE);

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

// The issuer of the network's token serves its terms at the address every
// issuer does (gofractally/psibase#2404, decision 33):
// `/token/psi/terms` and `/token/<number>/terms` on the genesis host. The
// page says what this service actually set: every power given up, never
// proxied, all of it minted.
#[psibase::test_case(packages("Genesis", "StagedTx"))]
fn the_network_tokens_terms_are_served_on_the_issuers_host(chain: Chain) -> Result<(), Error> {
    start(&chain)?;
    let token = Wrapper::push_from(&chain, PRODUCER_ACCOUNT)
        .get_token()
        .get()?
        .expect("no default token");
    let mut pages = Vec::new();
    for target in [
        "/token/psi/terms".to_string(),
        "/token/PSI/terms".to_string(),
        format!("/token/{token}/terms"),
    ] {
        let reply = chain.get(Wrapper::SERVICE, &target)?;
        let page = String::from_utf8(reply.body.to_vec())?;
        assert_eq!(
            (reply.status, reply.contentType.as_str()),
            (200, "text/html"),
            "{target}: {page}"
        );
        assert!(
            page.contains("<h1 data-testid=\"terms-title\">PSI</h1>"),
            "{target}: {page}"
        );
        assert!(page.contains(&format!("Token #{token}, issued by <b>genesis</b>")));
        // Every right of an issuer: given up, for good.
        for key in ["proxies", "take", "freeze", "cancel", "holders", "sees"] {
            assert!(
                page.contains(&format!("<li data-right=\"{key}\" data-held=\"false\">")),
                "{key}: {page}"
            );
        }
        assert!(page.contains("its issuer&#39;s contract is never asked"));
        assert!(page.contains("it can never take this token from any address"));
        assert!(page.contains("it can never freeze an address of this token"));
        assert!(page.contains("it can never cancel this token"));
        // All of it issued at boot.
        assert!(page.contains("<dt>Ever minted</dt><dd>1,000,000,000.0000</dd>"));
        assert!(page.contains("<dt>Most that can ever be minted</dt><dd>1,000,000,000.0000</dd>"));
        assert!(page.contains("All that can ever be minted has been minted."));
        // This service's own text, from its site.
        assert!(
            page.contains("<div data-testid=\"terms-text\"><p>PSI is the token of this network."),
            "{page}"
        );
        assert!(page.contains("adds no promise of its own"));
        // The two buttons, and the page's one script.
        assert!(page.contains("id=\"accept\"") && page.contains("id=\"reject\""));
        assert_eq!(page.matches("<script").count(), 1);
        let policy = reply
            .headers
            .iter()
            .find(|h| h.matches("Content-Security-Policy"))
            .expect("a content policy");
        assert!(policy
            .value
            .to_string_lossy()
            .starts_with("default-src 'none';script-src 'self';"));
        pages.push(page);
    }
    // One page, by whichever name.
    assert!(pages.windows(2).all(|pair| pair[0] == pair[1]));

    // The page's script and style are served here too.
    for path in [
        "/token/terms.js",
        "/token/terms-logic.js",
        "/token/terms.css",
    ] {
        assert_eq!(chain.get(Wrapper::SERVICE, path)?.status, 200, "{path}");
    }
    // A number that is no token, and a symbol that is on none.
    for target in ["/token/9999/terms", "/token/nosuch/terms"] {
        let reply = chain.get(Wrapper::SERVICE, target)?;
        assert_eq!(reply.status, 404, "{target}");
        assert!(String::from_utf8(reply.body.to_vec())?.contains("No such token"));
    }
    // Serving the page is a read: the service's actions are as they were.
    assert_eq!(
        Wrapper::push_from(&chain, PRODUCER_ACCOUNT)
            .get_token()
            .get()?,
        Some(token)
    );
    Ok(())
}
