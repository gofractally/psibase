use crate::{
    Wrapper, ACCOUNTS_FUEL, ISSUER, MAX_ISSUED, PRODUCER_FUEL, PSI, ROOT_FUEL, TOKEN_NAME, TREASURY,
};
use psibase::services::accounts::{NewAccountMode, Wrapper as Accounts};
use psibase::services::producers;
use psibase::services::token_types::Quantity;
use psibase::services::tokens::{
    self, Address, AddressRow, Kind, Proxies, Tag, Terms, TokenSettings, TransferFlags,
    Wrapper as Tokens,
};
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
        Kind::WAITING.0,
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
        kind: Kind(row.kind),
        tag: Tag(row.tag),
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

// A chain booted with this package has the default token, all of it
// issued; billing in it, switched on; and the accounts that act from the
// first block funded.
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
    // THE ACCOUNT `psi` ISSUES IT, not this service; and it is named as
    // its issuer's account, so that it is called `psi` and nothing else.
    // (The faults: the token created as this service; a name that is not
    // the issuer's own.)
    assert_eq!(row.issuer, ISSUER);
    assert_eq!(ISSUER, account!("psi"));
    let named = Tokens::push_from(&chain, PRODUCER_ACCOUNT)
        .getName(token)
        .get()?
        .expect("the token is named");
    assert_eq!(
        (named.issuer, named.name.text().as_deref()),
        (ISSUER, Some("psi"))
    );
    assert_eq!(
        psibase::services::token_types::label(named.issuer, Some(named.name), token),
        "psi"
    );
    assert_eq!(
        Tokens::push_from(&chain, PRODUCER_ACCOUNT)
            .getNamed(ISSUER, named.name)
            .get()?,
        Some(token)
    );
    // The issuer is a plain account of the network: it exists, has no
    // code, and holds none of the token (all of it was issued to this
    // service). Its rights over other accounts' addresses are given up.
    assert!(Accounts::push_from(&chain, PRODUCER_ACCOUNT)
        .exists(ISSUER)
        .get()?);
    let firm =
        TokenSettings::UNRECALLABLE | TokenSettings::UNFREEZABLE | TokenSettings::UNCANCELLABLE;
    assert!(row.flags.has(firm));
    assert_eq!((row.proxies, row.may_proxy), (Proxies::NONE, Proxies::NONE));

    let vserver = VirtualServer::push_from(&chain, PRODUCER_ACCOUNT);
    assert!(vserver.is_billing_enabled().get()?);
    assert_eq!(vserver.get_billing_token().get()?, Some(token));
    assert_eq!(vserver.get_fee_receiver().get()?, Some(PRODUCER_ACCOUNT));

    // The producer has been billed for the transactions above, and no more.
    let producer_fuel = fuel(&chain, token, PRODUCER_ACCOUNT);
    assert!(producer_fuel < PRODUCER_FUEL && producer_fuel > PRODUCER_FUEL - 100 * PSI);
    // THE FIRST PRODUCER'S ACCOUNT HOLDS HALF OF ALL THE PSI THERE WILL EVER
    // BE: 500,000,000 of 1,000,000,000, said here in figures and not by the
    // service's own constant. The fuel (each producer's, root's, accounts')
    // is beside it, not out of it.
    // (The faults: a treasury that is not half the supply; fuel taken out
    // of the half.)
    assert_eq!(MAX_ISSUED, 1_000_000_000 * PSI);
    assert_eq!(balance(&chain, token, PRODUCER_ACCOUNT), 500_000_000 * PSI);
    assert_eq!(TREASURY, MAX_ISSUED / 2);
    assert_eq!(fuel(&chain, token, producers::ROOT), ROOT_FUEL);

    // Everything else stays with this service until a producer releases it.
    assert_eq!(
        Wrapper::push_from(&chain, PRODUCER_ACCOUNT)
            .get_remaining()
            .get()?
            .value,
        MAX_ISSUED - TREASURY - PRODUCER_FUEL - ROOT_FUEL - ACCOUNTS_FUEL
    );
    // With one producer: 500,000,000 less 100,000 + 1,000,000 + 100,000 of fuel.
    assert_eq!(
        Wrapper::push_from(&chain, PRODUCER_ACCOUNT)
            .get_remaining()
            .get()?
            .value,
        498_800_000 * PSI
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

// WHAT IS LEFT IS RELEASED BY A PRODUCER, AND BY NOBODY ELSE
// (gofractally/psibase#2532). Nothing of what this service holds after the
// boot moves by itself: no sign-up draws on it (a new account is given what
// its invite carries, at its inviter's cost). `release(to, amount)` is the
// one action that moves it: an ordinary payment of PSI to `to`.
#[psibase::test_case(packages("Genesis", "StagedTx"))]
fn what_is_left_is_released_by_a_producer_only(chain: Chain) -> Result<(), Error> {
    start(&chain)?;
    let token = Wrapper::push_from(&chain, PRODUCER_ACCOUNT)
        .get_token()
        .get()?
        .unwrap();
    let operator = account!("signupsvc");
    let carol = account!("carolcarol");
    new_account(&chain, operator)?;
    new_account(&chain, carol)?;
    // (Fuel, from the producer's treasury: an account acts on its own fuel.)
    for account in [operator, carol] {
        Tokens::push_from(&chain, PRODUCER_ACCOUNT)
            .transfer(
                token,
                Address::own(PRODUCER_ACCOUNT),
                fuel_address(account, None),
                Quantity::new(100 * PSI),
                "".into(),
                vec![],
                TransferFlags::NONE,
                Terms::NONE,
            )
            .get()?;
    }
    let left = |chain: &Chain| -> Result<u64, Error> {
        Ok(Wrapper::push_from(chain, PRODUCER_ACCOUNT)
            .get_remaining()
            .get()?
            .value)
    };
    let before = left(&chain)?;
    assert_eq!(
        before,
        MAX_ISSUED - TREASURY - PRODUCER_FUEL - ROOT_FUEL - ACCOUNTS_FUEL
    );

    // NOBODY BUT A PRODUCER: not the account it would go to, not another.
    for sender in [operator, carol] {
        let refused =
            Wrapper::push_from(&chain, sender).release(operator, Quantity::new(1000 * PSI));
        assert!(
            refused.trace.error_text().is_some_and(
                |e| e.contains("only a producer releases what the genesis service holds")
            ),
            "{sender}: {:?}",
            refused.trace.error_text()
        );
    }
    assert_eq!(left(&chain)?, before);
    assert_eq!(balance(&chain, token, operator), 0);

    // A PRODUCER RELEASES: to an account that accepts PSI it is an ordinary
    // payment, in its balance at once.
    Tokens::push_from(&chain, operator).accept(token).get()?;
    Tokens::push_from(&chain, operator)
        .setState(token, tokens::STATE_ACCEPT)
        .get()?;
    Wrapper::push_from(&chain, PRODUCER_ACCOUNT)
        .release(operator, Quantity::new(1000 * PSI))
        .get()?;
    assert_eq!(balance(&chain, token, operator), 1000 * PSI);
    assert_eq!(left(&chain)?, before - 1000 * PSI);

    // Nothing is accepted FOR an account: to one that has not accepted PSI
    // the payment waits, as any payment to it does, until its own two acts.
    Wrapper::push_from(&chain, PRODUCER_ACCOUNT)
        .release(carol, Quantity::new(5 * PSI))
        .get()?;
    assert!(!accepted(&chain, token, carol));
    assert_eq!(balance(&chain, token, carol), 0);
    let held = waiting(&chain, token, carol);
    assert_eq!(held.len(), 1, "{held:?}");
    assert_eq!(
        (
            held[0].trustee,
            held[0].beneficiary,
            held[0].kind,
            held[0].amount
        ),
        (Wrapper::SERVICE, carol, Kind::WAITING.0, 5 * PSI)
    );
    Tokens::push_from(&chain, carol).accept(token).get()?;
    Tokens::push_from(&chain, carol)
        .transfer(
            token,
            waiting_address(&held[0]),
            Address::own(carol),
            Quantity::new(5 * PSI),
            "".into(),
            vec![],
            TransferFlags::NONE,
            Terms::NONE,
        )
        .get()?;
    assert_eq!(balance(&chain, token, carol), 5 * PSI);
    assert_eq!(left(&chain)?, before - 1005 * PSI);

    // Not more than is held, not nothing, and not to an account that is none.
    for (to, amount, why) in [
        (operator, MAX_ISSUED, "more than the genesis service holds"),
        (operator, 0, "nothing to release"),
        (account!("nosuchacct"), PSI, "no such account"),
    ] {
        let refused =
            Wrapper::push_from(&chain, PRODUCER_ACCOUNT).release(to, Quantity::new(amount));
        assert!(
            refused.trace.error_text().is_some_and(|e| e.contains(why)),
            "{why}: {:?}",
            refused.trace.error_text()
        );
    }
    assert_eq!(left(&chain)?, before - 1005 * PSI);

    // THE NETWORK TOKEN'S ISSUER (this service) HAS GIVEN UP BOTH RIGHTS:
    // the token says so, for good, and nobody freezes an address of it.
    let psi = Tokens::push_from(&chain, PRODUCER_ACCOUNT)
        .getToken(token)
        .get()?
        .unwrap();
    assert!(
        psi.flags
            .has(TokenSettings::UNRECALLABLE | TokenSettings::UNFREEZABLE),
        "PSI is not unrecallable and unfreezable"
    );
    assert_eq!(psi.issuer, Wrapper::SERVICE);
    for (who, address) in [
        (PRODUCER_ACCOUNT, Address::own(account!("vserver"))),
        (carol, fuel_address(carol, None)),
        (operator, Address::own(carol)),
    ] {
        assert!(Tokens::push_from(&chain, who)
            .freeze(token, address, true)
            .trace
            .error
            .is_some());
    }
    Ok(())
}

// The issuer of the network's token serves its terms at the address every
// issuer does (gofractally/psibase#2404, decision 33):
// `/token/<name or number>/terms` on the host of the issuer, `psi`. The
// page says what this service actually set: every power given up, never
// proxied, all of it minted.
#[psibase::test_case(packages("Genesis", "StagedTx"))]
fn the_network_tokens_terms_are_served_on_the_issuers_host(chain: Chain) -> Result<(), Error> {
    start(&chain)?;
    let token = Wrapper::push_from(&chain, PRODUCER_ACCOUNT)
        .get_token()
        .get()?
        .expect("no default token");
    // The token is called by its name alone: it is its issuer's.
    let label = TOKEN_NAME;
    assert_eq!(label, "psi");
    for target in [
        format!("/token/{token}/terms"),
        "/token/psi/terms".to_string(),
    ] {
        let reply = chain.get(ISSUER, &target)?;
        let page = String::from_utf8(reply.body.to_vec())?;
        assert_eq!(
            (reply.status, reply.contentType.as_str()),
            (200, "text/html"),
            "{target}: {page}"
        );
        assert!(
            page.contains(&format!("<h1 data-testid=\"terms-title\">{label}</h1>")),
            "{target}: {page}"
        );
        assert!(page.contains(&format!("Token #{token}, issued by <b>psi</b>")));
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
        // The issuer's own text, from its site.
        assert!(
            page.contains("<div data-testid=\"terms-text\"><p>psi is the token of this network."),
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
    }

    // The page's script and style are served here too.
    for path in [
        "/token/terms.js",
        "/token/terms-logic.js",
        "/token/terms.css",
    ] {
        assert_eq!(chain.get(ISSUER, path)?.status, 200, "{path}");
    }
    // A number that is no token.
    let reply = chain.get(ISSUER, "/token/9999/terms")?;
    assert_eq!(reply.status, 404);
    assert!(String::from_utf8(reply.body.to_vec())?.contains("No such token"));
    // Serving the page is a read: the service's actions are as they were.
    assert_eq!(
        Wrapper::push_from(&chain, PRODUCER_ACCOUNT)
            .get_token()
            .get()?,
        Some(token)
    );
    Ok(())
}
