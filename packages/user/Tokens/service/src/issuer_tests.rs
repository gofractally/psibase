//! ISSUER OVERRIDES AND CANCELLING AN ISSUANCE, ON A CHAIN, with issuers
//! that are real services (`packages/user/Tokens/test-issuers`): an
//! issuer that approves its holders, a fee token, an allow-listed token,
//! a token that keeps its own books, and a hostile issuer.
//!
//! The rules are the core's and are held there against a model of an
//! issuer (`core/src/proxies.rs`, `core/src/cancel.rs`). These hold what
//! only a chain shows: that the token service calls an issuer's account
//! and is called back by it in the middle of an action; that every
//! outcome an issuer's contract chooses is what the caller gets; and
//! that whatever a contract does, nothing of another token changes.

#![allow(non_snake_case)]

use crate::tables::tables::*;
use crate::{Address, OfferKey, Wrapper};
use psibase::services::token_types::{Precision, Quantity};
use psibase::services::tokens::{
    Kind, Orders, Proxies, Seq, Tag, Terms, TokenSettings, TransferFlags,
};
use psibase::*;
use tokens_core::{kind, terms};

const ALL: Proxies = Proxies::TRANSFER
    .with(Proxies::ACCEPT)
    .with(Proxies::SET_UP)
    .with(Proxies::READ);

fn held(trustee: AccountNumber, beneficiary: AccountNumber, kind: u8) -> Address {
    Address {
        trustee,
        beneficiary,
        kind: Kind(kind),
        tag: Tag::NONE,
    }
}

/// The transaction failed, and its error has these words.
#[track_caller]
fn failed(error: Option<String>, words: &str) {
    assert!(
        error.as_deref().is_some_and(|e| e.contains(words)),
        "{error:?}, expected: {words}"
    );
}

fn pay(
    chain: &Chain,
    token: u32,
    from: AccountNumber,
    to: AccountNumber,
    amount: u64,
) -> Option<String> {
    Wrapper::push_from(chain, from)
        .transfer(
            token,
            Address::own(from),
            Address::own(to),
            amount.into(),
            "".into(),
            vec![],
            TransferFlags::NONE,
            Terms::NONE,
        )
        .trace
        .error_text()
}

/// What `account` reads as its own balance, through the ordinary action.
fn balance(chain: &Chain, token: u32, account: AccountNumber) -> u64 {
    Wrapper::push_from(chain, account)
        .getBalance(token, account)
        .get()
        .unwrap()
        .value
}

/// What the token service's own table has at an address.
fn row(chain: &Chain, token: u32, address: &Address) -> Option<AddressRow> {
    chain
        .open::<_, AddressTable>()
        .get_index_pk()
        .iter()
        .find(|r| {
            r.token == token
                && r.trustee == address.trustee
                && r.beneficiary == address.beneficiary
                && r.kind == address.kind.0
        })
}

/// `account` accepts a token and lets payments of it land.
fn open(chain: &Chain, token: u32, account: AccountNumber) {
    let w = Wrapper::push_from(chain, account);
    w.accept(token).get().unwrap();
    w.setState(token, 1).get().unwrap();
}

/// EVERYTHING THE TOKEN SERVICE STORES OF ONE TOKEN, in objective state
/// and in its display indexes: what "nothing of the other token changed"
/// is compared by.
fn everything_of(chain: &Chain, token: u32) -> Vec<String> {
    let mut all = Vec::new();
    all.extend(
        chain
            .open::<_, TokenTable>()
            .get_index_pk()
            .iter()
            .filter(|r| r.id == token)
            .map(|r| format!("{r:?}")),
    );
    all.extend(
        chain
            .open::<_, TotalsTable>()
            .get_index_pk()
            .iter()
            .filter(|r| r.token == token)
            .map(|r| format!("{r:?}")),
    );
    all.extend(
        chain
            .open::<_, IconTable>()
            .get_index_pk()
            .iter()
            .filter(|r| r.token == token)
            .map(|r| format!("{r:?}")),
    );
    all.extend(
        chain
            .open::<_, AddressTable>()
            .get_index_pk()
            .iter()
            .filter(|r| r.token == token)
            .map(|r| format!("{r:?}")),
    );
    all.extend(
        chain
            .open::<_, OfferTable>()
            .get_index_pk()
            .iter()
            .filter(|r| r.token == token)
            .map(|r| format!("{r:?}")),
    );
    all.extend(
        chain
            .open::<_, HolderTable>()
            .get_index_pk()
            .iter()
            .filter(|r| r.token == token)
            .map(|r| format!("{r:?}")),
    );
    all.extend(
        chain
            .open::<_, ByTrusteeTable>()
            .get_index_pk()
            .iter()
            .filter(|r| r.token == token)
            .map(|r| format!("{r:?}")),
    );
    all.extend(
        chain
            .open::<_, IssuedTable>()
            .get_index_pk()
            .iter()
            .filter(|r| r.token == token)
            .map(|r| format!("{r:?}")),
    );
    all.extend(
        chain
            .open::<_, AcceptedTable>()
            .get_index_pk()
            .iter()
            .filter(|r| r.token == token)
            .map(|r| format!("{r:?}")),
    );
    all
}

fn totals(chain: &Chain, token: u32) -> (u64, u64) {
    let t = chain
        .open::<_, TotalsTable>()
        .get_index_pk()
        .get(&token)
        .unwrap();
    (t.issued, t.retired)
}

fn accounts(chain: &Chain, names: &[&str]) -> Vec<AccountNumber> {
    names
        .iter()
        .map(|name| {
            let account = AccountNumber::from_exact(name).unwrap();
            chain.new_account(account).unwrap();
            account
        })
        .collect()
}

fn graphql(chain: &Chain, user: AccountNumber, query: &str) -> serde_json::Value {
    try_graphql(chain, user, query).unwrap()
}

/// `Err`: the request itself failed (a service the query called aborted).
fn try_graphql(
    chain: &Chain,
    user: AccountNumber,
    query: &str,
) -> Result<serde_json::Value, String> {
    let login = chain.login(user, Wrapper::SERVICE).unwrap();
    // A query that fails is answered 500 with the refusal as JSON
    // (doc/consensus/host-api.md, section 16): its words are in the body,
    // which `graphql_auth` does not give for a reply that is not 200.
    let reply = chain
        .post_auth(
            Wrapper::SERVICE,
            "/graphql",
            HttpBody::graphql(&format!("query {{ {query} }}")),
            &login,
        )
        .map_err(|e| format!("{e:#}"))?;
    if reply.status != 200 {
        return Err(format!(
            "Request returned {} {}",
            reply.status,
            String::from_utf8_lossy(&reply.body)
        ));
    }
    serde_json::from_slice(&reply.body).map_err(|e| format!("{e:#}"))
}

/// AN ISSUER THAT IS A SERVICE ANSWERS WHO MAY HOLD ITS TOKEN: the ACCEPT
/// proxy, with a real contract on the issuer's account. Abort and
/// continue; what is recorded in advance is not asked; the token's number
/// is honoured; and who accepted is read from state (the balance rows).
#[psibase::test_case(packages("Tokens", "TestIssuers"))]
fn an_issuers_service_approves_who_holds_its_token(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let issuer = account!("ti-approve");
    let [alice, bob, carol, dave] = accounts(&chain, &["alice", "bob", "carol", "dave"])[..] else {
        unreachable!()
    };
    let approve = ti_approve::Wrapper::push_from(&chain, issuer);
    let listed = approve.newToken(0).get()?;
    let anyone = approve.newToken(1).get()?;
    let record = Wrapper::push(&chain).getToken(listed).get()?.unwrap();
    assert_eq!(
        (
            record.issuer,
            record.proxies,
            record.may_proxy,
            record.flags
        ),
        (
            issuer,
            Proxies::ACCEPT,
            Proxies::ACCEPT,
            TokenSettings::ISSUER_SEES_ALL
        )
    );
    // (Only its own account sets it up.)
    failed(
        ti_approve::Wrapper::push_from(&chain, alice)
            .newToken(0)
            .trace
            .error_text(),
        "only this service's own account",
    );

    // ABORT: alice is not on the list. The message is the issuer's, and
    // no balance was opened.
    let a = Wrapper::push_from(&chain, alice);
    failed(
        a.accept(listed).trace.error_text(),
        "ti-approve: this account is not on the issuer's list",
    );
    assert!(row(&chain, listed, &Address::own(alice)).is_none());
    // CONTINUE: once listed, the token service opens her balance.
    approve.allow(listed, alice, true).get()?;
    a.accept(listed).get()?;
    assert_eq!(
        row(&chain, listed, &Address::own(alice)).map(|r| r.amount),
        Some(0)
    );
    // Accepting again asks nobody and changes nothing.
    approve.allow(listed, alice, false).get()?;
    a.accept(listed).get()?;

    // THE TOKEN'S NUMBER IS HONOURED: the same contract approves anybody
    // for its other token, and bob for that one only.
    let b = Wrapper::push_from(&chain, bob);
    b.accept(anyone).get()?;
    failed(
        b.accept(listed).trace.error_text(),
        "not on the issuer's list",
    );

    // WHAT THE ISSUER RECORDED IN ADVANCE IS NOT ASKED ABOUT: carol,
    // approved in the token service's own record, accepts though the
    // contract's list does not have her; dave, rejected there, is refused
    // by the token service though the contract would take him.
    let as_issuer = Wrapper::push_from(&chain, issuer);
    as_issuer.allowHolder(listed, carol).get()?;
    Wrapper::push_from(&chain, carol).accept(listed).get()?;
    as_issuer.denyHolder(anyone, dave).get()?;
    failed(
        Wrapper::push_from(&chain, dave)
            .accept(anyone)
            .trace
            .error_text(),
        "the issuer has rejected this account",
    );

    // A HANDLER ANSWERS ONLY THE TOKEN SERVICE.
    failed(
        ti_approve::Wrapper::push_from(&chain, alice)
            .onAccept(listed, alice)
            .trace
            .error_text(),
        "only the token service asks an issuer",
    );

    // WHO ACCEPTED IS STATE, NOT HISTORY: an account that accepted has
    // its own balance row, which the account reads (`address`) and, for
    // a token whose issuer sees all, the issuer lists (`holders`). The
    // stored `accepted` event and its query are gone.
    chain.finish_block();
    let all = graphql(
        &chain,
        issuer,
        &format!(
            "holders(user: \"ti-approve\", tokenId: {listed}) {{ edges {{ node {{ trustee }} }} }}"
        ),
    );
    let mut who: Vec<&str> = all["data"]["holders"]["edges"]
        .as_array()
        .unwrap_or_else(|| panic!("{all}"))
        .iter()
        .filter_map(|e| e["node"]["trustee"].as_str())
        .collect();
    who.sort();
    assert_eq!(who, ["alice", "carol", "ti-approve"], "{all}");
    let own = |user: AccountNumber| {
        graphql(
            &chain,
            user,
            &format!("address(tokenId: {listed}, trustee: \"{user}\", beneficiary: \"{user}\", kind: 0, tag: \"0\") {{ kind }}"),
        )
    };
    assert_eq!(own(alice)["data"]["address"]["kind"], 0, "alice accepted");
    assert!(own(bob)["data"]["address"].is_null(), "bob did not");
    let gone = try_graphql(
        &chain,
        alice,
        &format!(
            "accepted(user: \"alice\", tokenId: {listed}) {{ edges {{ node {{ account }} }} }}"
        ),
    );
    assert!(
        gone.as_ref()
            .map_or(true, |reply| reply["errors"][0]["message"].is_string()),
        "there is no `accepted` to ask: {gone:?}"
    );
    Ok(())
}

/// A FEE TOKEN, used with the ordinary transfer: the TRANSFER proxy whose
/// handler moves funds itself by the base transfer and then lets the
/// built-in run ("continue").
#[psibase::test_case(packages("Tokens", "TestIssuers"))]
fn a_fee_token_charges_its_fee_through_the_ordinary_transfer(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let issuer = account!("fee-issuer");
    let [alice, bob, carol, dave] = accounts(&chain, &["alice", "bob", "carol", "dave"])[..] else {
        unreachable!()
    };
    let fees = fee_issuer::Wrapper::push_from(&chain, issuer);
    let token = fees.newToken().get()?;
    assert_eq!(fees.getToken().get()?, token);
    for account in [alice, bob, dave] {
        open(&chain, token, account);
    }
    // Carol accepts and leaves her balance on "ask": what is sent waits.
    Wrapper::push_from(&chain, carol).accept(token).get()?;
    fees.fund(alice, Quantity::new(100_0000)).get()?;
    assert_eq!(balance(&chain, token, alice), 100_0000);
    let treasury = balance(&chain, token, issuer);

    // 10 to bob: 1% on top, to the issuer, and the transfer as asked.
    assert_eq!(pay(&chain, token, alice, bob, 10_0000), None);
    assert_eq!(balance(&chain, token, alice), 89_9000);
    assert_eq!(balance(&chain, token, bob), 10_0000);
    assert_eq!(balance(&chain, token, issuer), treasury + 1000);
    assert_eq!(fees.collected(token).get()?, 1000);
    // At least one unit.
    assert_eq!(pay(&chain, token, alice, bob, 5), None);
    assert_eq!(balance(&chain, token, alice), 89_9000 - 6);
    // Nothing is made or lost by it.
    let sum: u64 = chain
        .open::<_, AddressTable>()
        .get_index_pk()
        .iter()
        .filter(|r| r.token == token)
        .map(|r| r.amount)
        .sum();
    let (issued, retired) = totals(&chain, token);
    assert_eq!(sum, issued - retired);

    // WHO NEEDS THE AMOUNT AND THE FEE AND HAS LESS FAILS WHOLE: the fee
    // taken inside the call is not kept.
    fees.fund(dave, Quantity::new(1000)).get()?;
    let before = balance(&chain, token, issuer);
    failed(pay(&chain, token, dave, bob, 1000), "insufficient balance");
    assert_eq!(
        (balance(&chain, token, dave), balance(&chain, token, issuer)),
        (1000, before)
    );

    // NO FEE: a burn; a transfer to the issuer; the issuer's own
    // transfer (which is proxied like anyone's); and what leaves an
    // escrow (the claim of a payment that waited: the fee was charged
    // when it left alice's balance).
    let a = Wrapper::push_from(&chain, alice);
    let had = balance(&chain, token, alice);
    a.burn(token, 1000.into(), "".into()).get()?;
    assert_eq!(pay(&chain, token, alice, issuer, 1000), None);
    assert_eq!(balance(&chain, token, alice), had - 2000);
    assert_eq!(pay(&chain, token, issuer, bob, 1_0000), None);
    assert_eq!(fees.collected(token).get()?, 1000 + 1);
    assert_eq!(pay(&chain, token, alice, carol, 1_0000), None);
    assert_eq!(fees.collected(token).get()?, 1000 + 1 + 100);
    let waiting = chain
        .open::<_, AddressTable>()
        .get_index_pk()
        .iter()
        .find(|r| r.token == token && r.beneficiary == carol && r.kind == kind::WAITING)
        .expect("the payment to carol waits");
    let escrow = Address {
        trustee: alice,
        beneficiary: carol,
        kind: Kind(kind::WAITING),
        tag: Tag(waiting.tag),
    };
    Wrapper::push_from(&chain, carol)
        .transfer(
            token,
            escrow,
            Address::own(carol),
            1_0000.into(),
            "".into(),
            vec![],
            TransferFlags::NONE,
            Terms::NONE,
        )
        .get()?;
    assert_eq!(balance(&chain, token, carol), 1_0000);
    assert_eq!(fees.collected(token).get()?, 1000 + 1 + 100);

    // THE BASE TRANSFER IS THE ISSUER'S ALONE, and a handler answers
    // only the token service.
    failed(
        a.baseTransfer(
            token,
            Address::own(bob),
            Address::own(alice),
            1.into(),
            "".into(),
            vec![],
            TransferFlags::NONE,
            Terms::NONE,
        )
        .trace
        .error_text(),
        "only the token's owner",
    );
    failed(
        fee_issuer::Wrapper::push_from(&chain, alice)
            .onTransfer(
                token,
                alice,
                Address::own(bob).into(),
                Address::own(alice).into(),
                1.into(),
                "".into(),
                vec![],
                TransferFlags::NONE,
                Terms::NONE,
            )
            .trace
            .error_text(),
        "only the token service asks an issuer",
    );
    Ok(())
}

/// A NON-TRANSFERABLE TOKEN AND AN ALLOW-LISTED ONE, of one issuer: the
/// TRANSFER proxy whose handler aborts unless its rule holds.
#[psibase::test_case(packages("Tokens", "TestIssuers"))]
fn a_token_moves_only_where_its_issuers_contract_allows(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let issuer = account!("ti-allow");
    let [alice, bob, carol] = accounts(&chain, &["alice", "bob", "carol"])[..] else {
        unreachable!()
    };
    let allow = ti_allow::Wrapper::push_from(&chain, issuer);
    let badge = allow.newToken(0).get()?;
    let listed = allow.newToken(1).get()?;
    for token in [badge, listed] {
        for account in [alice, bob, carol] {
            open(&chain, token, account);
        }
        // The issuer hands them out with the ordinary transfer.
        assert_eq!(pay(&chain, token, issuer, alice, 10), None);
    }
    // The badge goes nowhere but back to its issuer.
    failed(
        pay(&chain, badge, alice, bob, 1),
        "ti-allow: this token is not transferable",
    );
    assert_eq!(pay(&chain, badge, alice, issuer, 1), None);
    Wrapper::push_from(&chain, alice)
        .burn(badge, 1.into(), "".into())
        .get()?;
    assert_eq!(
        (balance(&chain, badge, alice), balance(&chain, badge, bob)),
        (8, 0)
    );
    // The other token: to the accounts on its list. The list is that
    // token's: being on it does nothing for the badge.
    failed(
        pay(&chain, listed, alice, bob, 1),
        "ti-allow: the receiver is not on this token's list",
    );
    allow.allow(listed, bob, true).get()?;
    assert_eq!(pay(&chain, listed, alice, bob, 1), None);
    failed(
        pay(&chain, listed, alice, carol, 1),
        "not on this token's list",
    );
    failed(pay(&chain, badge, alice, bob, 1), "not transferable");
    assert_eq!(
        (balance(&chain, listed, alice), balance(&chain, listed, bob)),
        (9, 1)
    );
    Ok(())
}

/// A TOKEN THAT KEEPS ITS OWN BOOKS: every group proxied and handled.
/// The same client calls work (accept, transfer, getBalance, the query
/// of an address, history), and the token service's own ledger holds
/// none of it.
#[psibase::test_case(packages("Tokens", "TestIssuers"))]
fn a_token_whose_books_are_its_issuers_answers_the_same_calls(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let issuer = account!("bk-issuer");
    let [alice, bob, carol] = accounts(&chain, &["alice", "bob", "carol"])[..] else {
        unreachable!()
    };
    let books = bk_issuer::Wrapper::push_from(&chain, issuer);
    let token = books.newToken().get()?;
    let record = Wrapper::push(&chain).getToken(token).get()?.unwrap();
    assert_eq!((record.proxies, record.may_proxy), (ALL, ALL));
    let stored = everything_of(&chain, token);

    // ACCEPT, handled: the holder is in the issuer's table; the token
    // service opened no balance.
    let a = Wrapper::push_from(&chain, alice);
    let b = Wrapper::push_from(&chain, bob);
    a.accept(token).get()?;
    b.accept(token).get()?;
    assert!(row(&chain, token, &Address::own(alice)).is_none());
    assert_eq!(
        chain
            .open::<_, bk_issuer::tables::BalanceTable>()
            .get_index_pk()
            .iter()
            .count(),
        3
    );

    // TRANSFER, handled: the issuer pays alice with the ordinary
    // transfer (its own call is proxied like anyone's), alice pays bob.
    assert_eq!(pay(&chain, token, issuer, alice, 100_0000), None);
    assert_eq!(pay(&chain, token, alice, bob, 30_0000), None);
    // READ, handled: the ordinary read answers from the issuer's books.
    assert_eq!(
        (balance(&chain, token, alice), balance(&chain, token, bob)),
        (70_0000, 30_0000)
    );
    // (And refuses in the issuer's words what its books do not allow.)
    failed(
        b.getBalance(token, alice).trace.error_text(),
        "bk-issuer: not authorized",
    );
    failed(
        pay(&chain, token, alice, bob, 71_0000),
        "bk-issuer: insufficient balance",
    );
    failed(
        pay(&chain, token, alice, carol, 1),
        "bk-issuer: the receiver has not accepted this token",
    );
    failed(
        a.transfer(
            token,
            Address::own(bob),
            Address::own(alice),
            1.into(),
            "".into(),
            vec![],
            TransferFlags::NONE,
            Terms::NONE,
        )
        .trace
        .error_text(),
        "bk-issuer: an account spends its own balance",
    );
    // (The token service still holds every call to the interface's
    // shape before it asks: no amount of zero, no unknown flag.)
    failed(
        pay(&chain, token, alice, bob, 0),
        "amount must be more than zero",
    );
    failed(
        a.transfer(
            token,
            Address::own(alice),
            Address::own(bob),
            1.into(),
            "".into(),
            vec![],
            TransferFlags::BY_ISSUER,
            Terms::NONE,
        )
        .trace
        .error_text(),
        "no such transfer flags",
    );
    // SET-UP, refused by the issuer: this token has no escrows.
    failed(
        a.setOffer(token, Kind(kind::FIRST_FREE), Some(Terms(terms::DEFAULT)))
            .trace
            .error_text(),
        "bk-issuer: this token has no escrows",
    );
    failed(
        a.setOrder(token, held(alice, bob, kind::FIRST_FREE), true, None)
            .trace
            .error_text(),
        "bk-issuer: this token has no escrows",
    );
    // A burn lowers the supply the issuer keeps.
    a.burn(token, 10_0000.into(), "".into()).get()?;
    assert_eq!(books.supply(token).get()?, 1_000_000_0000 - 10_0000);
    assert_eq!(balance(&chain, token, alice), 60_0000);

    // THE TOKEN SERVICE'S OWN LEDGER HOLDS NONE OF IT: what it stores of
    // the token is what it stored when the token was created.
    assert_eq!(everything_of(&chain, token), stored);
    assert_eq!(totals(&chain, token), (0, 0));

    // THE QUERY OF ONE ADDRESS is answered through the issuer.
    let asked = graphql(
        &chain,
        alice,
        &format!("address(tokenId: {token}, trustee: \"alice\", beneficiary: \"alice\", kind: 0, tag: \"0\") {{ amount }}"),
    );
    assert_eq!(
        crate::tests::digits(&asked["data"]["address"]["amount"]),
        "600000",
        "{asked}"
    );
    let peeked = try_graphql(
        &chain,
        bob,
        &format!("address(tokenId: {token}, trustee: \"alice\", beneficiary: \"alice\", kind: 0, tag: \"0\") {{ amount }}"),
    );
    let told = match &peeked {
        Ok(reply) => reply
            .get("errors")
            .map(|e| e.to_string())
            .unwrap_or_default(),
        Err(error) => error.clone(),
    };
    assert!(told.contains("bk-issuer: not authorized"), "{peeked:?}");

    // HISTORY has the movements, as the issuer reported them: the token
    // service's own transfer events, each with the flag "by the issuer's
    // override" (128), which none of its own movements has.
    chain.finish_block();
    let history = graphql(
        &chain,
        alice,
        &format!(
            "history(user: \"alice\", tokenId: {token}, last: 10) {{ edges {{ node {{ {} }} }} }}",
            crate::tests::MOVES
        ),
    );
    let history = crate::tests::flat(history);
    let entries: Vec<(String, String, String, u64, String)> = history["data"]["history"]["edges"]
        .as_array()
        .unwrap_or_else(|| panic!("{history}"))
        .iter()
        .map(|e| {
            let n = &e["node"];
            let text = |v: &serde_json::Value| v.as_str().unwrap().to_string();
            (
                text(&n["a"]),
                text(&n["c"]),
                crate::tests::digits(&n["amount"]),
                n["flags"].as_u64().unwrap(),
                text(&n["by"]),
            )
        })
        .collect();
    let by_issuer = u64::from(TransferFlags::BY_ISSUER.0);
    let me = |s: &str| s.to_string();
    assert_eq!(
        entries,
        [
            (
                me("bk-issuer"),
                me("alice"),
                me("1000000"),
                by_issuer,
                me("bk-issuer")
            ),
            (
                me("alice"),
                me("bob"),
                me("300000"),
                by_issuer,
                me("bk-issuer")
            ),
            (
                me("alice"),
                me("bk-issuer"),
                me("100000"),
                by_issuer,
                me("bk-issuer")
            ),
        ],
        "{history}"
    );

    // ONLY THE ISSUER REPORTS A MOVEMENT OF ITS TOKEN, and a handler
    // answers only the token service.
    failed(
        a.issuerEvent(
            token,
            Address::own(bob),
            Address::own(alice),
            5.into(),
            "".into(),
            vec![],
        )
        .trace
        .error_text(),
        "only the token's owner",
    );
    failed(
        bk_issuer::Wrapper::push_from(&chain, alice)
            .onRead(token, alice, Address::own(bob).into())
            .trace
            .error_text(),
        "only the token service asks an issuer",
    );
    Ok(())
}

/// A token of alice's with holders, an escrow, an offer and a holder
/// record: what a hostile issuer of ANOTHER token must not be able to
/// change. Bob holds 50 of it.
fn another_issuers_token(
    chain: &Chain,
    alice: AccountNumber,
    bob: AccountNumber,
    carol: AccountNumber,
    dave: AccountNumber,
) -> u32 {
    let a = Wrapper::push_from(chain, alice);
    let token = a
        .createWith(
            Precision::new(2).unwrap(),
            1_000.into(),
            TokenSettings::ISSUER_SEES_ALL,
            Proxies::ACCEPT,
        )
        .get()
        .unwrap();
    a.mint(token, 500.into(), "".into()).get().unwrap();
    open(chain, token, bob);
    open(chain, token, carol);
    assert_eq!(pay(chain, token, alice, bob, 50), None);
    a.setOffer(
        token,
        Kind(kind::FIRST_FREE),
        Some(Terms(terms::DEFAULT | terms::KEEP_ZERO)),
    )
    .get()
    .unwrap();
    Wrapper::push_from(chain, bob)
        .transfer(
            token,
            Address::own(bob),
            held(alice, bob, kind::FIRST_FREE),
            5.into(),
            "".into(),
            vec![],
            TransferFlags::NONE,
            Terms::NONE,
        )
        .get()
        .unwrap();
    a.denyHolder(token, dave).get().unwrap();
    token
}

/// A HANDLER THAT CALLS THE PROXIED ACTION WITHOUT END (ti-hostile, mode
/// 9) must be ended by the node, cleanly: the transaction fails and
/// nothing of it is kept. NOT RUN BY DEFAULT: today the tester dies
/// packing the trace of calls nested that deep ("pssz: max depth
/// exceeded"), which is gofractally/psibase#2409. Enable it when that is
/// fixed (remove the `cfg`); until then the bounded form (mode 3, which
/// stops itself at the fourth question) is what the test below runs.
/// To reproduce #2409: build this test with
/// `--cfg tokens_deep_recursion_2409` in RUSTFLAGS and run it by name.
#[cfg(tokens_deep_recursion_2409)]
#[psibase::test_case(packages("Tokens", "TestIssuers"))]
fn a_handler_that_recurses_without_end_is_ended_by_the_node(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let issuer = account!("ti-hostile");
    let [bob, carol] = accounts(&chain, &["bob", "carol"])[..] else {
        unreachable!()
    };
    let hostile = ti_hostile::Wrapper::push_from(&chain, issuer);
    let token = hostile.newToken().get()?;
    for account in [bob, carol] {
        open(&chain, token, account);
    }
    assert_eq!(pay(&chain, token, issuer, bob, 100), None);
    hostile.setMode(9, 0, bob).get().unwrap();
    assert!(
        pay(&chain, token, bob, carol, 10).is_some(),
        "the transaction must fail"
    );
    assert_eq!(
        (balance(&chain, token, bob), balance(&chain, token, carol)),
        (100, 0)
    );
    assert_eq!(
        hostile.asked().get()?,
        0,
        "a failed transaction's calls are not kept"
    );
    Ok(())
}

/// THE HOSTILE ISSUER. Whatever its contract does while it is asked, the
/// built-in then judges the state as it is, nothing of a failed
/// transaction is kept, and NOTHING OF ANOTHER ISSUER'S TOKEN CHANGES.
#[psibase::test_case(packages("Tokens", "TestIssuers"))]
fn a_hostile_issuers_damage_stays_in_its_own_token(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let issuer = account!("ti-hostile");
    let [alice, bob, carol, dave] = accounts(&chain, &["alice", "bob", "carol", "dave"])[..] else {
        unreachable!()
    };
    let hostile = ti_hostile::Wrapper::push_from(&chain, issuer);
    let as_issuer = Wrapper::push_from(&chain, issuer);
    let theirs = another_issuers_token(&chain, alice, bob, carol, dave);
    let untouched = everything_of(&chain, theirs);
    assert!(untouched.len() >= 9, "{untouched:#?}");

    let token = hostile.newToken().get()?;
    for account in [bob, carol] {
        open(&chain, token, account);
    }
    assert_eq!(pay(&chain, token, issuer, bob, 100), None);
    let sum = |chain: &Chain| -> u64 {
        chain
            .open::<_, AddressTable>()
            .get_index_pk()
            .iter()
            .filter(|r| r.token == token)
            .map(|r| r.amount)
            .sum()
    };
    let mode = |m: u8| hostile.setMode(m, theirs, bob).get().unwrap();
    let holds = |chain: &Chain| {
        (
            balance(chain, token, bob),
            balance(chain, token, carol),
            balance(chain, token, issuer),
        )
    };
    assert_eq!(holds(&chain), (100, 0, 900));

    // (i) IT TAKES THE FUNDS BY THE BASE TRANSFER, THEN "CONTINUE": the
    // built-in runs on what is there now. With more left it moves what
    // was asked (two movements, each by the rule); with nothing left it
    // fails, and then the taking is not kept either.
    mode(1);
    assert_eq!(pay(&chain, token, bob, carol, 10), None);
    assert_eq!(holds(&chain), (80, 10, 910));
    failed(pay(&chain, token, bob, carol, 80), "insufficient balance");
    assert_eq!(holds(&chain), (80, 10, 910));
    assert_eq!(
        hostile.asked().get()?,
        1,
        "a failed transaction's call is not kept"
    );

    // (ii) IT FREEZES THE SOURCE, THEN "CONTINUE": refused, frozen; and
    // the freeze went with the transaction.
    mode(2);
    failed(pay(&chain, token, bob, carol, 10), "this address is frozen");
    assert_eq!(row(&chain, token, &Address::own(bob)).unwrap().orders, 0);

    // (iii) IT CALLS THE PROXIED TRANSFER AGAIN FROM INSIDE THE HANDLER:
    // that call is proxied like any other, so it is asked again, and
    // again. Twice deep and then "continue": three questions, and every
    // one of the three transfers ran, each by the built-in on what was
    // there. Without an end of its own (here: it aborts the fourth
    // time) the transaction fails and nothing of it is kept.
    mode(8);
    assert_eq!(pay(&chain, token, bob, carol, 10), None);
    assert_eq!(hostile.asked().get()?, 3);
    assert_eq!(holds(&chain), (70, 22, 908));
    mode(3);
    failed(
        pay(&chain, token, bob, carol, 10),
        "ti-hostile: deep enough",
    );
    assert_eq!(holds(&chain), (70, 22, 908));
    assert_eq!(hostile.asked().get()?, 0);

    // (iv) IT CLEARS ITS PROXY BIT, THEN "CONTINUE": the built-in runs,
    // once, and it is not asked again.
    mode(4);
    assert_eq!(pay(&chain, token, bob, carol, 10), None);
    assert_eq!(holds(&chain), (60, 32, 908));
    assert_eq!(hostile.asked().get()?, 1);
    assert_eq!(
        Wrapper::push(&chain)
            .getToken(token)
            .get()?
            .unwrap()
            .proxies,
        Proxies::NONE
    );
    // (Not proxied: nobody is asked, and the base transfer is refused
    // though the token MAY proxy transfers.)
    assert_eq!(pay(&chain, token, bob, carol, 1), None);
    assert_eq!(hostile.asked().get()?, 1);
    failed(
        as_issuer
            .baseTransfer(
                token,
                Address::own(bob),
                Address::own(issuer),
                1.into(),
                "".into(),
                vec![],
                TransferFlags::NONE,
                Terms::NONE,
            )
            .trace
            .error_text(),
        "this action of the token is not proxied",
    );
    as_issuer.setProxies(token, Proxies::TRANSFER).get()?;

    // "HANDLED" having done nothing: the caller is told it succeeded and
    // nothing moved. ABORT: its message. THE ISSUER'S OWN TOP-LEVEL
    // TRANSFER IS PROXIED like anyone's.
    mode(5);
    assert_eq!(pay(&chain, token, bob, carol, 10), None);
    assert_eq!(holds(&chain), (59, 33, 908));
    mode(6);
    failed(pay(&chain, token, bob, carol, 10), "ti-hostile: refused");
    failed(pay(&chain, token, issuer, carol, 10), "ti-hostile: refused");

    // THE BASE ACTIONS, outside a handler: the issuer's alone; only for
    // the groups the token proxies NOW; and with the issuer's whole
    // authority over its own token (it takes from a frozen balance, and
    // from an escrow it is no party of).
    mode(0);
    failed(
        Wrapper::push_from(&chain, bob)
            .baseTransfer(
                token,
                Address::own(carol),
                Address::own(bob),
                1.into(),
                "".into(),
                vec![],
                TransferFlags::NONE,
                Terms::NONE,
            )
            .trace
            .error_text(),
        "only the token's owner",
    );
    failed(
        as_issuer
            .baseSetOffer(token, Kind(kind::FIRST_FREE), Some(Terms(terms::DEFAULT)))
            .trace
            .error_text(),
        "not proxied",
    );
    failed(
        as_issuer
            .baseSetOrder(token, Address::own(issuer), true, None)
            .trace
            .error_text(),
        "not proxied",
    );
    failed(
        as_issuer
            .baseGetEscrow(token, Address::own(bob))
            .trace
            .error_text(),
        "not proxied",
    );
    as_issuer.freeze(token, Address::own(bob), true).get()?;
    as_issuer
        .baseTransfer(
            token,
            Address::own(bob),
            Address::own(issuer),
            9.into(),
            "".into(),
            vec![],
            TransferFlags::NONE,
            Terms::NONE,
        )
        .get()?;
    as_issuer.freeze(token, Address::own(bob), false).get()?;
    assert_eq!(holds(&chain), (50, 33, 917));
    as_issuer
        .setProxies(token, Proxies::TRANSFER | Proxies::SET_UP | Proxies::READ)
        .get()?;
    assert_eq!(
        as_issuer
            .baseGetEscrow(token, Address::own(bob))
            .get()?
            .amount
            .value,
        50
    );
    as_issuer
        .baseSetOffer(token, Kind(kind::FIRST_FREE), Some(Terms(terms::DEFAULT)))
        .get()?;
    as_issuer.setProxies(token, Proxies::TRANSFER).get()?;

    // (v) EVERY ATTEMPT ON ANOTHER ISSUER'S TOKEN FAILS, from inside the
    // handler (the transfer that asked fails with it) and as an action of
    // its own; each in its own transaction. A base action, an event, a
    // freeze, the proxy bits, a cancellation, a sweep, a set-up, a read:
    // each is that token's issuer's alone.
    let refusals = [
        "only the token's owner",      // baseTransfer
        "only the token's owner",      // issuerEvent
        "only the token's owner",      // freeze
        "only the token's owner",      // setProxies
        "only the token's owner",      // cancel
        "this token is not cancelled", // sweep
        "only the token's owner",      // baseSetOrder
        "only the token's owner",      // baseSetOffer
        "only the token's owner",      // baseGetEscrow
        "not authorized",              // the ordinary transfer, as a stranger
    ];
    for (attack, words) in refusals.iter().enumerate() {
        failed(
            hostile.attack(attack as u8, theirs, bob).trace.error_text(),
            words,
        );
        mode(10 + attack as u8);
        failed(pay(&chain, token, bob, carol, 1), words);
        assert_eq!(
            everything_of(&chain, theirs),
            untouched,
            "after attack {attack}"
        );
    }
    assert_eq!(holds(&chain), (50, 33, 917));

    // The invariant of its own token held through all of it.
    let (issued, retired) = totals(&chain, token);
    assert_eq!(sum(&chain), issued - retired);

    // AND THE WORST IT CAN DO TO ITS OWN: cancel the issuance and sweep
    // its holders' rows. The other token is as it was, to the byte.
    mode(0);
    as_issuer.cancel(token, 0).get()?;
    as_issuer
        .sweep(
            token,
            vec![Address::own(bob), Address::own(carol), Address::own(issuer)],
            vec![OfferKey {
                trustee: issuer,
                kind: Kind(kind::FIRST_FREE),
            }],
            vec![],
            true,
        )
        .get()?;
    assert!(Wrapper::push(&chain).getToken(token).get()?.is_none());
    assert!(
        everything_of(&chain, token).is_empty(),
        "{:#?}",
        everything_of(&chain, token)
    );
    assert_eq!(everything_of(&chain, theirs), untouched);
    assert_eq!(balance(&chain, theirs, bob), 45);
    Ok(())
}

/// EVERY GROUP, EVERY OUTCOME, on a chain: an account whose service
/// answers by the question (the code of `ti-fuzz`: a transfer by its
/// amount modulo 3, an acceptance by the account's number, a set-up by
/// whether it sets or clears, a read by whether it is of a balance).
#[psibase::test_case(packages("Tokens", "TestIssuers"))]
fn every_group_of_actions_is_proxied_with_every_outcome(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let names = ["alice", "bob", "carol", "dave", "erin", "frank"];
    let all = accounts(&chain, &names);
    let alice = all[0];
    chain.deploy_service(alice, &super::tests::wasm_of(&chain, account!("ti-fuzz")))?;
    let a = Wrapper::push_from(&chain, alice);
    let token = a
        .createWith(
            Precision::new(0).unwrap(),
            1_000_000.into(),
            TokenSettings::ISSUER_SEES_ALL,
            Proxies(ALL.0),
        )
        .get()?;
    a.mint(token, 1_000.into(), "".into()).get()?;

    // ACCEPT. Asked only while proxied; continue for an account with an
    // even number.
    a.setProxies(token, Proxies::ACCEPT).get()?;
    // (An account's number is even for every name tried, so this
    // contract's refusal of an odd one is not reached here: an issuer's
    // refusal of an acceptance is in
    // `an_issuers_service_approves_who_holds_its_token`.)
    let even: Vec<AccountNumber> = all[1..]
        .iter()
        .copied()
        .filter(|account| account.value % 2 == 0)
        .collect();
    assert!(even.len() >= 2);
    for account in &even {
        Wrapper::push_from(&chain, *account).accept(token).get()?;
        Wrapper::push_from(&chain, *account)
            .setState(token, 1)
            .get()?;
    }
    let (bob, carol) = (even[0], even[1]);

    // TRANSFER. The issuer's own transfer is proxied too.
    a.setProxies(token, Proxies::TRANSFER).get()?;
    assert_eq!(pay(&chain, token, alice, bob, 303), None); // 303 % 3 == 0: continue
    assert_eq!(balance(&chain, token, bob), 303);
    assert_eq!(pay(&chain, token, bob, carol, 7), None); // 7 % 3 == 1: handled, nothing moves
    assert_eq!(
        (balance(&chain, token, bob), balance(&chain, token, carol)),
        (303, 0)
    );
    failed(
        pay(&chain, token, bob, carol, 8),
        "the issuer's service refused",
    ); // 8 % 3 == 2: abort
    assert_eq!(pay(&chain, token, bob, carol, 15), None); // continue, and a fee of 1 by the base transfer from inside the call
    assert_eq!(
        (
            balance(&chain, token, bob),
            balance(&chain, token, carol),
            balance(&chain, token, alice)
        ),
        (287, 15, 698)
    );
    // A burn is a transfer: proxied (9 % 3 == 0 continue; 8 abort).
    Wrapper::push_from(&chain, bob)
        .burn(token, 9.into(), "".into())
        .get()?;
    failed(
        Wrapper::push_from(&chain, bob)
            .burn(token, 8.into(), "".into())
            .trace
            .error_text(),
        "the issuer's service refused",
    );
    assert_eq!(totals(&chain, token), (1_000, 9));
    // A mint is the issuer's own act: never proxied (8 would abort).
    a.mint(token, 8.into(), "".into()).get()?;

    // SET-UP. Setting continues (the built-in runs); clearing is handled
    // (nothing happens: the order stays).
    a.setProxies(token, Proxies::SET_UP).get()?;
    let b = Wrapper::push_from(&chain, bob);
    b.setOrder(token, Address::own(bob), true, None).get()?;
    assert_eq!(
        row(&chain, token, &Address::own(bob)).unwrap().orders,
        tokens_core::orders::BENEFICIARY_PROVES | tokens_core::orders::TRUSTEE_PROVES
    );
    b.setOrder(token, Address::own(bob), false, None).get()?;
    assert_ne!(
        row(&chain, token, &Address::own(bob)).unwrap().orders,
        0,
        "a clearing the issuer handled changed the row"
    );
    b.setOffer(token, Kind(kind::FIRST_FREE), Some(Terms(terms::DEFAULT)))
        .get()?;
    b.setOffer(token, Kind(kind::FIRST_FREE), None).get()?;
    assert_eq!(
        chain
            .open::<_, OfferTable>()
            .get_index_pk()
            .iter()
            .filter(|r| r.token == token)
            .count(),
        1
    );
    // (Not proxied any more, the clearing is the built-in's.)
    a.setProxies(token, Proxies::NONE).get()?;
    b.setOrder(token, Address::own(bob), false, None).get()?;
    assert_eq!(row(&chain, token, &Address::own(bob)).unwrap().orders, 0);
    let pocket = held(bob, carol, kind::FIRST_FREE);
    b.transfer(
        token,
        Address::own(bob),
        pocket.clone(),
        20.into(),
        "".into(),
        vec![],
        TransferFlags::NONE,
        Terms::NONE,
    )
    .get()?;

    // READ. A balance: continue (the built-in answers, by its own rule
    // of who may know). An escrow: handled, the issuer's answer.
    a.setProxies(token, Proxies::READ).get()?;
    assert_eq!(b.getBalance(token, bob).get()?.value, 278 - 20);
    failed(
        b.getBalance(token, carol).trace.error_text(),
        "not authorized",
    );
    assert_eq!(b.getEscrow(token, pocket.clone()).get()?.amount.value, 42);
    // The base read is of the built-in's rows, whatever the handler says.
    assert_eq!(
        a.baseGetEscrow(token, pocket.clone()).get()?.amount.value,
        20
    );
    a.setProxies(token, Proxies::NONE).get()?;
    assert_eq!(b.getEscrow(token, pocket).get()?.amount.value, 20);

    // THE RIGHT, GIVEN UP FOR GOOD, group by group; and what a proxied
    // token may not be.
    failed(
        a.setTokenConf(token, TokenSettings::UNRECALLABLE)
            .trace
            .error_text(),
        "give up every proxy right first",
    );
    failed(
        a.setTokenConf(token, TokenSettings::UNFREEZABLE)
            .trace
            .error_text(),
        "give up every proxy right first",
    );
    failed(
        a.setTokenConf(token, TokenSettings::UNCANCELLABLE)
            .trace
            .error_text(),
        "give up every proxy right first",
    );
    a.giveUpProxy(token, Proxies::TRANSFER | Proxies::READ)
        .get()?;
    failed(
        a.setProxies(token, Proxies::TRANSFER).trace.error_text(),
        "the token may not proxy this",
    );
    failed(
        a.setTokenConf(token, TokenSettings::UNRECALLABLE)
            .trace
            .error_text(),
        "give up every proxy right first",
    );
    a.giveUpProxy(token, ALL).get()?;
    for setting in [
        TokenSettings::UNRECALLABLE,
        TokenSettings::UNFREEZABLE,
        TokenSettings::UNCANCELLABLE,
    ] {
        a.setTokenConf(token, setting).get()?;
    }
    let record = Wrapper::push(&chain).getToken(token).get()?.unwrap();
    assert_eq!(
        (record.proxies, record.may_proxy, record.flags),
        (
            Proxies::NONE,
            Proxies::NONE,
            TokenSettings::ISSUER_SEES_ALL
                | TokenSettings::UNRECALLABLE
                | TokenSettings::UNFREEZABLE
                | TokenSettings::UNCANCELLABLE
        )
    );
    for settings in [
        TokenSettings::UNRECALLABLE,
        TokenSettings::UNFREEZABLE,
        TokenSettings::UNCANCELLABLE,
        TokenSettings::NONE,
    ] {
        let created = a.createWith(
            Precision::new(0).unwrap(),
            1.into(),
            settings
                | if settings == TokenSettings::NONE {
                    TokenSettings::NONE
                } else {
                    TokenSettings::ISSUER_SEES_ALL
                },
            Proxies::TRANSFER,
        );
        failed(
            created.trace.error_text(),
            "a proxied token keeps take, freeze, cancel and issuer-sees-all",
        );
    }
    let created = a.createWith(
        Precision::new(0).unwrap(),
        1.into(),
        TokenSettings::ISSUER_SEES_ALL,
        Proxies(16),
    );
    failed(created.trace.error_text(), "the token may not proxy this");
    Ok(())
}

/// A FREEZE, THE CONTENT OF A MERKLE EVENT, AND A TRANSFER THAT STATES
/// THE TERMS IT EXPECTS, each directed, on a chain.
#[psibase::test_case(packages("Tokens"))]
fn a_freeze_a_proof_and_stated_terms_on_a_chain(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let [alice, bob, carol, shop] = accounts(&chain, &["alice", "bob", "carol", "shop"])[..] else {
        unreachable!()
    };
    let a = Wrapper::push_from(&chain, alice);
    let b = Wrapper::push_from(&chain, bob);
    let token = a.create(Precision::new(0).unwrap(), 1_000.into()).get()?;
    a.mint(token, 500.into(), "".into()).get()?;
    for account in [bob, carol, shop] {
        open(&chain, token, account);
    }
    assert_eq!(pay(&chain, token, alice, bob, 50), None);
    assert_eq!(pay(&chain, token, alice, carol, 50), None);

    // A FREEZE binds everybody but the issuer, both ways; the issuer
    // takes from the frozen balance by its right; unfrozen, it moves.
    failed(
        b.freeze(token, Address::own(carol), true)
            .trace
            .error_text(),
        "only the token's owner",
    );
    a.freeze(token, Address::own(bob), true).get()?;
    failed(pay(&chain, token, bob, carol, 1), "this address is frozen");
    failed(pay(&chain, token, carol, bob, 1), "this address is frozen");
    a.transfer(
        token,
        Address::own(bob),
        Address::own(alice),
        10.into(),
        "".into(),
        vec![],
        TransferFlags::NONE,
        Terms::NONE,
    )
    .get()?;
    assert_eq!(balance(&chain, token, bob), 40);
    a.freeze(token, Address::own(bob), false).get()?;
    assert_eq!(pay(&chain, token, bob, carol, 1), None);
    // A token whose issuer gave freezing up: refused; unfreezing is not.
    a.setTokenConf(token, TokenSettings::UNFREEZABLE).get()?;
    failed(
        a.freeze(token, Address::own(bob), true).trace.error_text(),
        "token is unfreezable",
    );
    a.freeze(token, Address::own(bob), false).get()?;

    // THE MERKLE EVENT of a transfer that asks for one carries the
    // movement: both addresses' accounts, the amount, the memo, the data.
    let data = psio::pjson::to_pjson(&7u32);
    let proven = b.transfer(
        token,
        Address::own(bob),
        Address::own(carol),
        3.into(),
        "for the bridge".into(),
        data.clone(),
        TransferFlags::PROVE,
        Terms::NONE,
    );
    assert!(proven.trace.error_text().is_none());
    fn events(action: &ActionTrace, found: &mut Vec<Vec<u8>>) {
        if action.action.service == account!("merkle")
            && action.action.method == MethodNumber::from("emit")
        {
            found.push(action.action.rawData.to_vec());
        }
        for inner in &action.inner_traces {
            if let InnerTraceEnum::ActionTrace(inner) = &inner.inner {
                events(inner, found);
            }
        }
    }
    let mut found = Vec::new();
    proven
        .trace
        .action_traces
        .iter()
        .for_each(|action| events(action, &mut found));
    assert_eq!(found.len(), 1, "one merkle event");
    let has = |needle: &[u8]| found[0].windows(needle.len()).any(|w| w == needle);
    assert!(
        has(b"for the bridge") && has(&data),
        "the memo and the data"
    );
    assert!(
        has(&bob.value.to_le_bytes()) && has(&carol.value.to_le_bytes()),
        "the two accounts"
    );
    assert!(
        has(&3u64.to_le_bytes()) && has(&token.to_le_bytes()),
        "the amount and the token"
    );
    // Its key is the token and the two accounts: what either of them
    // asks the merkle service for the proof by.
    assert!(
        has(&crate::proof_key(token, bob.value, carol.value)),
        "the key"
    );

    // A TRANSFER THAT STATES THE TERMS IT EXPECTS. The shop offers
    // pockets either party withdraws from. Stated right, it lands;
    // stated wrong, it is refused; 0 states nothing.
    let s = Wrapper::push_from(&chain, shop);
    let offered = terms::DEFAULT | terms::KEEP_ZERO;
    s.setOffer(token, Kind(kind::FIRST_FREE), Some(Terms(offered)))
        .get()?;
    let pocket = |of: AccountNumber| held(shop, of, kind::FIRST_FREE);
    let deposit = |who: AccountNumber, stated: u8| {
        Wrapper::push_from(&chain, who)
            .transfer(
                token,
                Address::own(who),
                pocket(who),
                1.into(),
                "".into(),
                vec![],
                TransferFlags::NONE,
                Terms(stated),
            )
            .trace
            .error_text()
    };
    assert_eq!(deposit(bob, offered), None);
    failed(
        deposit(bob, terms::DEFAULT),
        "not the terms the depositor expects",
    );
    assert_eq!(deposit(bob, 0), None);
    // THE SEQUENCE THE STATEMENT IS FOR: the shop withdraws its offer,
    // opens carol's pocket on terms that let only the shop withdraw, and
    // publishes the offer again. A deposit for carol that states what
    // the offer shows is refused; one that states nothing lands, on the
    // row's terms.
    s.setOffer(token, Kind(kind::FIRST_FREE), None).get()?;
    s.setOrder(
        token,
        pocket(carol),
        true,
        Some(Terms(terms::TRUSTEE_WITHDRAWS)),
    )
    .get()?;
    s.setOffer(token, Kind(kind::FIRST_FREE), Some(Terms(offered)))
        .get()?;
    failed(
        deposit(carol, offered),
        "not the terms the depositor expects",
    );
    assert_eq!(deposit(carol, 0), None);
    assert_eq!(
        row(&chain, token, &pocket(carol)).map(|r| (r.amount, r.terms)),
        Some((1, terms::TRUSTEE_WITHDRAWS))
    );
    // No stored row has the terms 0, so 0 can only mean "not stated".
    assert!(chain
        .open::<_, AddressTable>()
        .get_index_pk()
        .iter()
        .all(|r| r.terms != 0));
    Ok(())
}

/// CANCELLING AN ISSUANCE AND SWEEPING IT, end to end.
#[psibase::test_case(packages("Tokens"))]
fn a_cancelled_token_moves_no_more_and_is_swept(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let [alice, bob, carol, dave, erin] =
        accounts(&chain, &["alice", "bob", "carol", "dave", "erin"])[..]
    else {
        unreachable!()
    };
    let a = Wrapper::push_from(&chain, alice);
    let b = Wrapper::push_from(&chain, bob);
    let e = Wrapper::push_from(&chain, erin);
    let zero = Precision::new(0).unwrap();

    // The right is the issuer's, unless it gave it up; 0 to 30 days.
    let kept = a
        .createWith(
            zero,
            1_000.into(),
            TokenSettings::UNCANCELLABLE,
            Proxies::NONE,
        )
        .get()?;
    failed(
        a.cancel(kept, 0).trace.error_text(),
        "token is uncancellable",
    );
    let token = another_issuers_token(&chain, alice, bob, carol, dave);
    failed(
        b.cancel(token, 0).trace.error_text(),
        "only the token's owner",
    );
    failed(a.cancel(token, 31).trace.error_text(), "at most 30 days");
    failed(
        a.sweep(token, vec![Address::own(bob)], vec![], vec![], false)
            .trace
            .error_text(),
        "this token is not cancelled",
    );
    let before = Wrapper::push(&chain).getToken(token).get()?.unwrap();
    assert_eq!(before.cancelled, 0);
    a.cancel(token, 1).get()?;
    let record = Wrapper::push(&chain).getToken(token).get()?.unwrap();
    assert!(record.cancelled > 86_400, "{record:?}");

    // FROM NOW ON EVERY ACTION OF THE TOKEN IS REFUSED, for a holder,
    // for a stranger and for the issuer.
    let pocket = held(alice, bob, kind::FIRST_FREE);
    let cancelled = "this token is cancelled";
    failed(pay(&chain, token, bob, carol, 1), cancelled);
    failed(pay(&chain, token, alice, bob, 1), cancelled);
    failed(
        a.transfer(
            token,
            Address::own(bob),
            Address::own(alice),
            1.into(),
            "".into(),
            vec![],
            TransferFlags::NONE,
            Terms::NONE,
        )
        .trace
        .error_text(),
        cancelled,
    );
    failed(
        b.transfer(
            token,
            pocket.clone(),
            Address::own(bob),
            1.into(),
            "".into(),
            vec![],
            TransferFlags::NONE,
            Terms::NONE,
        )
        .trace
        .error_text(),
        cancelled,
    );
    failed(
        a.mint(token, 1.into(), "".into()).trace.error_text(),
        cancelled,
    );
    failed(
        b.burn(token, 1.into(), "".into()).trace.error_text(),
        cancelled,
    );
    failed(e.accept(token).trace.error_text(), cancelled);
    failed(b.setState(token, 0).trace.error_text(), cancelled);
    failed(
        b.setOffer(token, Kind(kind::FIRST_FREE), Some(Terms(terms::DEFAULT)))
            .trace
            .error_text(),
        cancelled,
    );
    failed(
        b.setOrder(token, Address::own(bob), true, None)
            .trace
            .error_text(),
        cancelled,
    );
    failed(
        a.freeze(token, Address::own(bob), true).trace.error_text(),
        cancelled,
    );
    failed(
        a.setTokenConf(token, TokenSettings::UNRECALLABLE)
            .trace
            .error_text(),
        cancelled,
    );
    failed(a.allowHolder(token, erin).trace.error_text(), cancelled);
    failed(
        a.setProxies(token, Proxies::ACCEPT).trace.error_text(),
        cancelled,
    );
    failed(
        a.giveUpProxy(token, Proxies::ACCEPT).trace.error_text(),
        cancelled,
    );
    failed(a.cancel(token, 0).trace.error_text(), cancelled);
    failed(
        a.baseTransfer(
            token,
            Address::own(bob),
            Address::own(alice),
            1.into(),
            "".into(),
            vec![],
            TransferFlags::NONE,
            Terms::NONE,
        )
        .trace
        .error_text(),
        cancelled,
    );
    failed(
        a.baseSetOffer(token, Kind(kind::FIRST_FREE), None)
            .trace
            .error_text(),
        cancelled,
    );
    failed(
        a.baseSetOrder(token, Address::own(alice), true, None)
            .trace
            .error_text(),
        cancelled,
    );
    failed(
        a.issuerEvent(
            token,
            Address::own(bob),
            Address::own(alice),
            1.into(),
            "".into(),
            vec![],
        )
        .trace
        .error_text(),
        cancelled,
    );
    // What is there is still read.
    assert_eq!(balance(&chain, token, bob), 45);
    assert_eq!(b.getEscrow(token, pocket.clone()).get()?.amount.value, 5);

    // SWEEPING. Until the deadline only the issuer; an item that is not
    // there is nothing; a row swept takes what it held out of `issued`.
    failed(
        e.sweep(token, vec![Address::own(bob)], vec![], vec![], false)
            .trace
            .error_text(),
        "only the issuer sweeps before the deadline",
    );
    assert_eq!(totals(&chain, token), (500, 0));
    a.sweep(
        token,
        vec![Address::own(bob), Address::own(erin)],
        vec![],
        vec![],
        false,
    )
    .get()?;
    assert_eq!(totals(&chain, token), (455, 0));
    assert!(row(&chain, token, &Address::own(bob)).is_none());
    failed(
        a.sweep(token, vec![], vec![], vec![], true)
            .trace
            .error_text(),
        "funds of this token are left",
    );
    let many: Vec<Address> = (0..33).map(|_| Address::own(carol)).collect();
    failed(
        a.sweep(token, many, vec![], vec![], false)
            .trace
            .error_text(),
        "too many rows in one sweep",
    );

    // AFTER THE DEADLINE, ANYBODY. Erin, who is nothing to the token,
    // removes the escrow, the issuer's own balance, the offer and the
    // holder record; then the record, now that no funds are left.
    chain.start_block_after(MicroSeconds::from_ticks(2 * 86_400 * 1_000_000));
    e.sweep(
        token,
        vec![pocket.clone(), Address::own(alice)],
        vec![OfferKey {
            trustee: alice,
            kind: Kind(kind::FIRST_FREE),
        }],
        vec![dave],
        false,
    )
    .get()?;
    assert_eq!(totals(&chain, token), (0, 0));
    assert_eq!(
        chain
            .open::<_, OfferTable>()
            .get_index_pk()
            .iter()
            .filter(|r| r.token == token)
            .count(),
        0
    );
    assert_eq!(
        chain
            .open::<_, HolderTable>()
            .get_index_pk()
            .iter()
            .filter(|r| r.token == token)
            .count(),
        0
    );
    e.sweep(token, vec![], vec![], vec![], true).get()?;
    assert!(
        Wrapper::push(&chain).getToken(token).get()?.is_none(),
        "there is no such token any more"
    );
    assert!(chain
        .open::<_, TotalsTable>()
        .get_index_pk()
        .get(&token)
        .is_none());
    failed(
        e.sweep(token, vec![], vec![], vec![], true)
            .trace
            .error_text(),
        "token not found",
    );

    // WHAT IS LEFT UNDER A NUMBER THAT HAS NO RECORD (carol's empty
    // balance) is swept by anybody, at once; a number that never was a
    // token is not.
    assert_eq!(
        everything_of(&chain, token).len(),
        2,
        "{:#?}",
        everything_of(&chain, token)
    );
    b.sweep(token, vec![Address::own(carol)], vec![], vec![], false)
        .get()?;
    assert!(
        everything_of(&chain, token).is_empty(),
        "{:#?}",
        everything_of(&chain, token)
    );
    failed(
        b.sweep(9_999, vec![Address::own(carol)], vec![], vec![], false)
            .trace
            .error_text(),
        "token not found",
    );
    failed(
        b.sweep(0, vec![Address::own(carol)], vec![], vec![], false)
            .trace
            .error_text(),
        "token not found",
    );
    failed(pay(&chain, token, carol, bob, 1), "token not found");

    // THE NUMBER IS NEVER A TOKEN AGAIN.
    let next = a.create(zero, 1.into()).get()?;
    assert!(next > token && next > kept, "{next}");
    Ok(())
}

/// A TRUSTEE'S OWN QUERY SERVICE READS WHAT ITS TRUSTEE HOLDS, AND ITS
/// TRANSFERS (gofractally/psibase#2410, #2582). A service that holds funds
/// for others (`ti-hold`, an escrow service in small) has a query service
/// at its sub-account (`ti-hold+1`), which must serve the rows and the
/// transfers, memo and data included, of every address its parent is a
/// party of. Only an account creates its sub-accounts, so a sender whose
/// parent is the party asks as the party: `getEscrow`, and the query
/// service's `heldBy` (the display index), `transfersOf` (transfers by
/// their numbers) and `transfersIn` (a range of the party's own list in
/// the history log, newest first from a number). Here they
/// are called by `ti-hold+1` answering an HTTP request. Anybody else is
/// refused: the same query service asked about another party, another
/// account's sub-account, a plain account, a beneficiary's sub-account.
#[psibase::test_case(packages("Tokens", "TestIssuers"))]
fn transfers_of_and_transfers_in_answer_a_party_and_its_sub_accounts_only(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    use psibase::services::accounts::{NewAccountMode, Wrapper as Accounts};
    let hold = account!("ti-hold");
    let [alice, escrow, bob, carol, other] =
        accounts(&chain, &["alice", "escrow", "bob", "carol", "other"])[..]
    else {
        unreachable!()
    };
    // Sub-accounts are made by their parents, and by nobody else.
    let sub = |parent: AccountNumber| AccountNumber::new(parent.value + 1);
    let make = |by: AccountNumber, name: AccountNumber| {
        Accounts::push_from(&chain, by)
            .newAccount(name, account!("auth-any"), NewAccountMode::RequireNew)
            .get()
    };
    let refused = format!("{:#}", make(other, sub(escrow)).unwrap_err());
    assert!(refused.to_lowercase().contains("subaccount"), "{refused}");
    for parent in [bob, other] {
        make(parent, sub(parent)).unwrap();
    }

    // alice issues a token. `ti-hold` holds some of it for bob and for
    // carol, under two kinds and a tag, each funded by a transfer with a
    // memo and data; `escrow`, another trustee, holds some for bob too.
    let a = Wrapper::push_from(&chain, alice);
    let token = a
        .create(Precision::new(0).unwrap(), 1_000_000.into())
        .get()?;
    a.mint(token, 1000.into(), "".into()).get()?;
    for trustee in [hold, escrow] {
        open(&chain, token, trustee);
        let t = Wrapper::push_from(&chain, trustee);
        t.setOffer(
            token,
            Kind(kind::FIRST_FREE),
            Some(Terms(terms::DEFAULT | terms::ANYONE_DEPOSITS)),
        )
        .get()?;
        t.setOffer(
            token,
            Kind(kind::FIRST_FREE + 1),
            Some(Terms(terms::TRUSTEE_WITHDRAWS | terms::ANYONE_DEPOSITS)),
        )
        .get()?;
    }
    let data = psio::pjson::to_pjson(&vec![7u32, 11]);
    // (A tag above what a signed 64-bit number holds, as half of all are.)
    let tag = Tag(0xa100_0000_0000_00a1);
    let for_bob = held(hold, bob, kind::FIRST_FREE);
    let for_carol = Address {
        trustee: hold,
        beneficiary: carol,
        kind: Kind(kind::FIRST_FREE + 1),
        tag,
    };
    let elsewhere = held(escrow, bob, kind::FIRST_FREE);
    a.transfer(
        token,
        Address::own(alice),
        for_bob.clone(),
        30.into(),
        "for bob".into(),
        data.clone(),
        TransferFlags::NONE,
        Terms::NONE,
    )
    .get()?;
    a.transfer(
        token,
        Address::own(alice),
        for_carol.clone(),
        12.into(),
        "ticket 7".into(),
        data.clone(),
        TransferFlags::NONE,
        Terms::NONE,
    )
    .get()?;
    a.transfer(
        token,
        Address::own(alice),
        for_bob.clone(),
        5.into(),
        "more".into(),
        vec![],
        TransferFlags::NONE,
        Terms::NONE,
    )
    .get()?;
    // (What `ti-hold` is no party of.)
    a.transfer(
        token,
        Address::own(alice),
        elsewhere.clone(),
        8.into(),
        "escrow's".into(),
        vec![],
        TransferFlags::NONE,
        Terms::NONE,
    )
    .get()?;
    let nobodys = a
        .transfer(
            token,
            Address::own(alice),
            Address::own(bob),
            9.into(),
            "nobody's".into(),
            vec![],
            TransferFlags::NONE,
            Terms::NONE,
        )
        .get()?;
    chain.finish_block();

    // THE ONE READ RULE, as an action: a trustee's sub-account asks as
    // the trustee; nobody else's does.
    let read = |who: AccountNumber, address: &Address| {
        Wrapper::push_from(&chain, who)
            .getEscrow(token, address.clone())
            .get()
    };
    assert_eq!(read(sub(hold), &for_bob).unwrap().amount.value, 35);
    assert_eq!(read(sub(hold), &for_carol).unwrap().amount.value, 12);
    for nobody in [sub(other), other, sub(bob)] {
        let refused = format!("{:#}", read(nobody, &for_bob).unwrap_err());
        assert!(refused.contains("not authorized"), "{nobody}: {refused}");
    }
    let refused = format!("{:#}", read(sub(hold), &elsewhere).unwrap_err());
    assert!(
        refused.contains("not authorized"),
        "another trustee's address: {refused}"
    );
    assert_eq!(
        read(bob, &for_bob).unwrap().amount.value,
        35,
        "the beneficiary itself still reads"
    );

    // THE TRUSTEE'S QUERY SERVICE, serving a request, asks tokens.
    let ask = |target: &str| -> Result<serde_json::Value, String> {
        let reply = chain.get(hold, target).map_err(|e| format!("{e:#}"))?;
        if reply.status != 200 {
            return Err(String::from_utf8_lossy(&reply.body).into_owned());
        }
        serde_json::from_slice(&reply.body)
            .map_err(|e| format!("{e}: {}", String::from_utf8_lossy(&reply.body)))
    };
    let k = kind::FIRST_FREE;
    assert_eq!(
        ask(&format!(
            "/escrow?token={token}&trustee=ti-hold&beneficiary=bob&kind={k}"
        ))
        .unwrap(),
        35
    );

    // The rows, a page at a time, IN THE ORDER OF THE LIST'S KEY: the
    // token, then the beneficiary's NUMBER (not its name's letters), the
    // kind, the tag. carol's number is below bob's (0x4af8ec0000000000
    // and 0x5c5dc00000000000: programs/psinode/tests/name.py, and bob's
    // in doc/consensus/vectors/account-names.json), so carol's row is the
    // first and bob's is what follows it.
    let first = ask("/held?trustee=ti-hold&limit=1").unwrap();
    assert_eq!(first["more"], true, "{first}");
    assert_eq!(first["rows"].as_array().unwrap().len(), 1);
    let row = &first["rows"][0];
    assert_eq!(
        (
            row["token"].as_u64(),
            row["beneficiary"].as_str(),
            row["kind"].as_u64(),
            row["tag"].as_str(),
            row["amount"].as_u64()
        ),
        (
            Some(token as u64),
            Some("carol"),
            Some(k as u64 + 1),
            // (`tag` above, 0xa100_0000_0000_00a1, in decimal digits.)
            Some("11601272640106397857"),
            Some(12)
        ),
        "{row}"
    );
    assert_eq!(
        row["terms"].as_u64(),
        Some((terms::TRUSTEE_WITHDRAWS | terms::ANYONE_DEPOSITS) as u64)
    );
    // After carol's row (its whole key: the tag too).
    let rest = ask(&format!(
        "/held?trustee=ti-hold&limit=10&token={token}&beneficiary=carol&kind={}&tag={}",
        k + 1,
        tag.0
    ))
    .unwrap();
    assert_eq!(rest["more"], false, "{rest}");
    assert_eq!(rest["rows"].as_array().unwrap().len(), 1, "{rest}");
    let row = &rest["rows"][0];
    assert_eq!(
        (
            row["beneficiary"].as_str(),
            row["kind"].as_u64(),
            row["tag"].as_str(),
            row["amount"].as_u64()
        ),
        (Some("bob"), Some(k as u64), Some("0"), Some(35)),
        "{row}"
    );
    assert_eq!(
        row["terms"].as_u64(),
        Some((terms::DEFAULT | terms::ANYONE_DEPOSITS) as u64)
    );
    // After bob's row, the last: nothing.
    let none = ask(&format!(
        "/held?trustee=ti-hold&limit=10&token={token}&beneficiary=bob&kind={k}"
    ))
    .unwrap();
    assert_eq!(none["more"], false, "{none}");
    assert_eq!(none["rows"].as_array().unwrap().len(), 0, "{none}");

    // A RANGE OF THE PARTY'S OWN TRANSFERS (`transfersIn`): memo and data
    // intact, both addresses whole, NEWEST FIRST from a number, paged by
    // the number of the last entry read; only those `ti-hold` is a party
    // of.
    let range = |more: &str| ask(&format!("/transfers?trustee=ti-hold{more}"));
    let memos = |page: &serde_json::Value| {
        page["transfers"]
            .as_array()
            .unwrap()
            .iter()
            .map(|row| row["memo"].as_str().unwrap().to_string())
            .collect::<Vec<_>>()
    };
    let seq = |row: &serde_json::Value| -> u64 { row["seq"].as_str().unwrap().parse().unwrap() };
    let all = range("&limit=100").unwrap();
    assert_eq!(memos(&all), ["more", "ticket 7", "for bob"], "{all:#}");
    assert_eq!(all["more"], false, "{all}");
    let rows = all["transfers"].as_array().unwrap().clone();
    // (`numbers`: oldest first, as they were made.)
    let numbers: Vec<u64> = rows.iter().rev().map(seq).collect();
    assert!(
        numbers.windows(2).all(|pair| pair[0] < pair[1]),
        "{numbers:?}"
    );
    assert_eq!(all["last"].as_str(), Some(numbers[0].to_string().as_str()));
    // Both addresses, with kind and tag (a tag above 2^63 exactly).
    assert_eq!(
        rows[1]["from"],
        serde_json::json!({"trustee": "alice", "beneficiary": "alice", "kind": 0, "tag": "0"}),
        "{}",
        rows[1]
    );
    assert_eq!(
        rows[1]["to"],
        serde_json::json!({"trustee": "ti-hold", "beneficiary": "carol", "kind": k + 1, "tag": tag.0.to_string()}),
        "{}",
        rows[1]
    );
    assert_eq!(
        (
            rows[1]["amount"].as_u64(),
            rows[1]["by"].as_str(),
            rows[1]["token"].as_u64()
        ),
        (Some(12), Some("alice"), Some(token as u64))
    );
    assert_eq!(
        crate::tests::bytes_of(&rows[1]["data"]),
        data,
        "the data comes back as it was sent: {}",
        rows[1]
    );
    // A page of one is the newest, and the next goes on before it.
    let page = range("&limit=1").unwrap();
    assert_eq!(memos(&page), ["more"]);
    assert_eq!(page["more"], true, "{page}");
    let last = page["last"].as_str().unwrap();
    assert_eq!(last, numbers[2].to_string());
    assert_eq!(
        memos(&range(&format!("&before={last}&limit=100")).unwrap()),
        ["ticket 7", "for bob"]
    );
    assert_eq!(
        memos(&range(&format!("&before={}&limit=100", numbers[0])).unwrap()),
        Vec::<String>::new()
    );
    // One token (read from the index of that token).
    assert_eq!(
        memos(&range(&format!("&token={token}")).unwrap()),
        ["more", "ticket 7", "for bob"]
    );
    assert_eq!(
        memos(&range(&format!("&token={}", token + 1)).unwrap()),
        Vec::<String>::new()
    );
    // WITH A COUNTERPARTY: the chain of the two accounts. None of these
    // rows is linked (their terms have not the bit 8), so the pair has no
    // chain: an empty page, and nothing is gone through in its place.
    // (The chain itself: `history_tests`.)
    let page = range("&counterparty=carol").unwrap();
    assert_eq!(memos(&page), Vec::<String>::new());
    assert_eq!(
        (page["more"].as_bool(), page["last"].as_str()),
        (Some(false), Some("0"))
    );

    // TRANSFERS BY THEIR NUMBERS (`transfersOf`), in the order asked: a
    // number of a transfer the party is no party of, and a number that is
    // no entry's, are answered null in place.
    let by_number = ask(&format!(
        "/transfer?trustee=ti-hold&seqs={},{},{},12345",
        numbers[2], nobodys.0, numbers[0]
    ))
    .unwrap();
    let found: Vec<Option<&str>> = by_number
        .as_array()
        .unwrap()
        .iter()
        .map(|row| row["memo"].as_str())
        .collect();
    assert_eq!(
        found,
        [Some("more"), None, Some("for bob"), None],
        "{by_number}"
    );

    // REFUSED: the same query service asked about a party that is not
    // its parent (rows, transfers, and the one address).
    for target in [
        "/held?trustee=escrow&limit=10".to_string(),
        "/transfers?trustee=escrow&limit=10".to_string(),
        format!("/transfer?trustee=escrow&seqs={}", numbers[0]),
        format!("/escrow?token={token}&trustee=escrow&beneficiary=bob&kind={k}"),
    ] {
        let refused = ask(&target).unwrap_err();
        assert!(
            refused.contains("permission denied") || refused.contains("not authorized"),
            "{target}: {refused}"
        );
    }
    // And, called directly: a plain account, another account's
    // sub-account, a beneficiary's sub-account, the beneficiary.
    const NOT_THE_PARTY: &str =
        "permission denied: a party's transfers are read by the party and its own sub-accounts";
    for nobody in [sub(other), other, sub(bob), bob] {
        let rows = r_tokens::Wrapper::push_from(&chain, nobody)
            .heldBy(hold, None, 10)
            .get();
        let refused = format!("{:#}", rows.unwrap_err());
        assert!(refused.contains("permission denied"), "{nobody}: {refused}");
        let found = r_tokens::Wrapper::push_from(&chain, nobody)
            .transfersOf(hold, vec![Seq(numbers[0])])
            .get();
        let refused = format!("{:#}", found.unwrap_err());
        assert!(refused.contains(NOT_THE_PARTY), "{nobody}: {refused}");
        let page = r_tokens::Wrapper::push_from(&chain, nobody)
            .transfersIn(hold, None, None, Seq::NONE, 10)
            .get();
        let refused = format!("{:#}", page.unwrap_err());
        assert!(refused.contains(NOT_THE_PARTY), "{nobody}: {refused}");
    }
    // A PARTY READS ITS OWN, and its sub-account reads as it: bob, of
    // every transfer that names him, whoever holds for him.
    for asker in [bob, sub(bob)] {
        let page = r_tokens::Wrapper::push_from(&chain, asker)
            .transfersIn(bob, Some(token), None, Seq::NONE, 100)
            .get()?;
        let memos: Vec<&str> = page.transfers.iter().map(|t| t.memo.as_str()).collect();
        assert_eq!(
            memos,
            ["nobody's", "escrow's", "more", "for bob"],
            "{asker}"
        );
        assert!(!page.more);
        assert_eq!(page.last, Seq(numbers[0]));
        let none = r_tokens::Wrapper::push_from(&chain, asker)
            .transfersIn(bob, None, Some(alice), Seq::NONE, 10)
            .get()?;
        assert!(none.transfers.is_empty() && !none.more, "{asker}");
        let found = r_tokens::Wrapper::push_from(&chain, asker)
            .transfersOf(bob, vec![nobodys, Seq(numbers[1])])
            .get()?;
        assert_eq!(
            found
                .iter()
                .map(|t| t.as_ref().map(|t| t.amount))
                .collect::<Vec<_>>(),
            [Some(9), None],
            "{asker}"
        );
    }
    Ok(())
}

/// ON A CHAIN (owner, gofractally/psibase#2410): a trustee's one transfer
/// opens an escrow on the terms it states; and `getEscrow` answers the
/// row (amount, terms, orders, whether there is one), so that a contract
/// checks in its transaction what it set up. An issuer that keeps its own
/// books answers in the same shape.
#[psibase::test_case(packages("Tokens", "TestIssuers"))]
fn a_trustee_opens_an_escrow_on_stated_terms_and_reads_back_the_row(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let [alice, escrow, bob] = accounts(&chain, &["alice", "escrow", "bob"])[..] else {
        unreachable!()
    };
    let a = Wrapper::push_from(&chain, alice);
    let token = a
        .create(Precision::new(0).unwrap(), 1_000_000.into())
        .get()?;
    a.mint(token, 1000.into(), "".into()).get()?;
    open(&chain, token, escrow);
    assert_eq!(pay(&chain, token, alice, escrow, 100), None);
    let e = Wrapper::push_from(&chain, escrow);
    let only_trustee = terms::TRUSTEE_WITHDRAWS;
    let row = held(escrow, bob, kind::FIRST_FREE + 3);
    let send = |terms: u8| {
        e.transfer(
            token,
            Address::own(escrow),
            row.clone(),
            10.into(),
            "".into(),
            vec![],
            TransferFlags::NONE,
            Terms(terms),
        )
        .trace
        .error_text()
    };

    // Nothing there yet: no row, which is not a row kept at zero.
    let nothing = e.getEscrow(token, row.clone()).get()?;
    assert_eq!(
        (
            nothing.amount.value,
            nothing.terms,
            nothing.orders,
            nothing.exists
        ),
        (0, Terms::NONE, Orders::NONE, false)
    );
    // One transfer opens it on the terms stated.
    failed(send(terms::ANYONE_DEPOSITS), "no such escrow terms");
    assert_eq!(send(only_trustee), None);
    let there = e.getEscrow(token, row.clone()).get()?;
    assert_eq!(
        (there.amount.value, there.terms, there.orders, there.exists),
        (10, Terms(only_trustee), Orders::NONE, true)
    );
    // On the row that exists, stated terms are an expectation.
    failed(send(terms::DEFAULT), "not the terms");
    assert_eq!(send(only_trustee), None);
    assert_eq!(send(0), None);
    // The orders are answered too; the beneficiary reads the same row.
    e.setOrder(token, row.clone(), true, None).get()?;
    let seen = Wrapper::push_from(&chain, bob)
        .getEscrow(token, row.clone())
        .get()?;
    assert_eq!(
        (seen.amount.value, seen.terms, seen.orders, seen.exists),
        (30, Terms(only_trustee), Orders::TRUSTEE_PROVES, true)
    );
    // Where the trustee offers the kind, its transfer does not open a
    // row on terms its public offer denies.
    let offered = kind::FIRST_FREE + 4;
    e.setOffer(
        token,
        Kind(offered),
        Some(Terms(terms::DEFAULT | terms::ANYONE_DEPOSITS)),
    )
    .get()?;
    let public = held(escrow, bob, offered);
    let open_with = |terms: u8| {
        e.transfer(
            token,
            Address::own(escrow),
            public.clone(),
            1.into(),
            "".into(),
            vec![],
            TransferFlags::NONE,
            Terms(terms),
        )
        .trace
        .error_text()
    };
    failed(open_with(only_trustee), "not the terms");
    assert_eq!(open_with(terms::DEFAULT | terms::ANYONE_DEPOSITS), None);

    // AN ISSUER THAT KEEPS ITS OWN BOOKS answers in the same shape.
    let issuer = account!("bk-issuer");
    let books = bk_issuer::Wrapper::push_from(&chain, issuer)
        .newToken()
        .get()?;
    Wrapper::push_from(&chain, bob).accept(books).get()?;
    bk_issuer::Wrapper::push_from(&chain, alice)
        .fund(bob, 7.into())
        .get()?;
    let kept = Wrapper::push_from(&chain, bob)
        .getEscrow(books, Address::own(bob))
        .get()?;
    assert_eq!(
        (kept.amount.value, kept.orders, kept.exists),
        (7, Orders::NONE, true)
    );
    assert_eq!(
        Wrapper::push_from(&chain, bob)
            .getBalance(books, bob)
            .get()?
            .value,
        7
    );
    Ok(())
}

/// EVERY ISSUER SERVES ITS TOKEN'S TERMS AT ONE ADDRESS
/// (gofractally/psibase#2404, decision 33; `../../TERMS-PAGE.md`):
/// `/token/<number>/terms` on the issuer's own host, the same page from
/// every issuer (`tokens-terms`), with the token's settings in words as
/// the token service has them, the issuer's own text from its site, and
/// the two buttons. A token of another issuer is answered with that
/// issuer's address. Asked as a browser asks: an HTTP request to the
/// issuer's host.
#[psibase::test_case(packages("Tokens", "TestIssuers"))]
fn example_issuers_serve_their_tokens_terms_at_the_one_address(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let (fee_issuer, books, approver) = (
        account!("fee-issuer"),
        account!("bk-issuer"),
        account!("ti-approve"),
    );
    let fee = fee_issuer::Wrapper::push_from(&chain, fee_issuer)
        .newToken()
        .get()?;
    let own_books = bk_issuer::Wrapper::push_from(&chain, books)
        .newToken()
        .get()?;
    let listed = ti_approve::Wrapper::push_from(&chain, approver)
        .newToken(0)
        .get()?;

    let page =
        |host: AccountNumber, token: u32| -> Result<(u16, String, HttpReply), psibase::Error> {
            let reply = chain.get(host, &format!("/token/{token}/terms"))?;
            Ok((reply.status, String::from_utf8(reply.body.to_vec())?, reply))
        };
    let right = |page: &str, key: &str, held: bool| {
        assert!(
            page.contains(&format!("<li data-right=\"{key}\" data-held=\"{held}\">")),
            "{key} held {held} in {page}"
        );
    };

    // A FEE TOKEN (transfers run by the issuer's contract): every right
    // held, said so, with the issuer's own text from its site.
    let (status, text, reply) = page(fee_issuer, fee)?;
    assert_eq!(
        (status, reply.contentType.as_str()),
        (200, "text/html"),
        "{text}"
    );
    // (Called by its issuer's name of it: not named, so issuer.#number.)
    assert!(
        text.contains(&format!(
            "<h1 data-testid=\"terms-title\">fee-issuer.#{fee}</h1>"
        )),
        "{text}"
    );
    assert!(text.contains(&format!("Token #{fee}, issued by <b>fee-issuer</b>")));
    for key in ["proxies", "take", "freeze", "cancel", "sees"] {
        right(&text, key, true);
    }
    assert!(text.contains("Asked now about: transfers."), "{text}");
    assert!(text.contains("The issuer can see your balance and transfers of this token."));
    assert!(text.contains("<div data-testid=\"terms-text\"><p>This is an example token for trying out a token whose transfers are run by its issuer&#39;s contract.</p>"), "{text}");
    assert!(text.contains("pays a fee of 1% of the amount"));
    assert!(
        text.contains("id=\"accept\"")
            && text.contains("id=\"reject\"")
            && text.contains("<script type=\"module\" src=\"/token/terms.js\"></script>")
    );
    // Under the page's own strict policy, and never kept.
    let header = |name: &str| {
        reply
            .headers
            .iter()
            .find(|h| h.matches(name))
            .map(|h| h.value.to_string_lossy().into_owned())
            .unwrap_or_default()
    };
    let policy = header("Content-Security-Policy");
    assert!(
        policy.starts_with("default-src 'none';script-src 'self';")
            && policy.contains("frame-ancestors 'none';")
            && policy.contains("frame-src supervisor.psibase.io vault.psibase.io;"),
        "{policy}"
    );
    assert_eq!(header("Cache-Control"), "no-store");

    // A TOKEN THAT KEEPS ITS OWN BOOKS: all four groups asked.
    let (status, text, _) = page(books, own_books)?;
    assert_eq!(status, 200, "{text}");
    assert!(
        text.contains(
            "Asked now about: transfers, who may hold it, setting up escrows and offers, balances."
        ),
        "{text}"
    );
    assert!(text.contains("The balances are rows of that contract&#39;s own table"));
    assert!(text.contains("data-approves=\"true\""));

    // AN ISSUER THAT CHOOSES ITS HOLDERS, and sees all.
    let (status, text, _) = page(approver, listed)?;
    assert_eq!(status, 200, "{text}");
    right(&text, "holders", true);
    right(&text, "sees", true);
    assert!(text.contains("The issuer chooses who may hold it"));
    assert!(text.contains("Asked now about: who may hold it."));
    assert!(text.contains("held only by accounts on the issuer&#39;s own list"));

    // The supply is the token's own, read as the page is made.
    let record = Wrapper::push(&chain).getToken(fee).get()?.unwrap();
    assert!(text.contains("<dt>Decimal places</dt><dd>4</dd>"));
    let (_, text, _) = page(fee_issuer, fee)?;
    assert!(
        text.contains(&format!(
            "<dt>Ever minted</dt><dd>{}</dd>",
            tokens_terms::amount(record.issued, record.precision)
        )),
        "{text}"
    );

    // NOT THIS ISSUER'S TOKEN: the answer names the issuer and links to
    // the token's terms on that issuer's host. No buttons there.
    let (status, text, _) = page(fee_issuer, own_books)?;
    assert_eq!(status, 404);
    assert!(text.contains(&format!("bk-issuer.#{own_books} (token #{own_books}) is issued by <b>bk-issuer</b>, not by <b>fee-issuer</b>.")), "{text}");
    assert!(text.contains(&format!("<a data-testid=\"terms-right-issuer\" href=\"//bk-issuer.psibase.io/token/{own_books}/terms\">")), "{text}");
    assert!(!text.contains("<button") && !text.contains("<script"));
    // No such token: a number no token has; a name this issuer gave no
    // token; and text that is neither a number nor a name.
    let (status, text, _) = page(fee_issuer, 9_999)?;
    assert!(
        status == 404 && text.contains("There is no token with that number."),
        "{text}"
    );
    let reply = chain.get(fee_issuer, "/token/nosuch/terms")?;
    assert_eq!(reply.status, 404);
    let text = String::from_utf8(reply.body.to_vec())?;
    assert!(
        text.contains("This issuer has no token of that name."),
        "{text}"
    );
    let reply = chain.get(fee_issuer, "/token/No-Such/terms")?;
    assert_eq!(reply.status, 404);
    let text = String::from_utf8(reply.body.to_vec())?;
    assert!(
        text.contains("That is neither a token&#39;s number nor a token&#39;s name."),
        "{text}"
    );

    // The page's files, from every issuer the same.
    let file = |host: AccountNumber, path: &str| -> Result<Vec<u8>, psibase::Error> {
        let reply = chain.get(host, path)?;
        assert_eq!(reply.status, 200, "{path} on {host}");
        Ok(reply.body.to_vec())
    };
    for path in [
        tokens_terms::SCRIPT_PATH,
        tokens_terms::LOGIC_PATH,
        tokens_terms::STYLE_PATH,
    ] {
        let from_fee = file(fee_issuer, path)?;
        assert!(!from_fee.is_empty());
        assert_eq!(from_fee, file(books, path)?, "{path}");
        assert_eq!(from_fee, file(approver, path)?, "{path}");
    }
    // What is not the page's goes on to the issuer's site: its text file
    // is served there, as the site serves any file.
    assert_eq!(chain.get(fee_issuer, tokens_terms::TEXT_PATH)?.status, 200);

    // AN ISSUER THAT IS A PLAIN ACCOUNT has no code to answer with: it
    // names `terms` the server of its host, once, and its host
    // answers the terms of its tokens (and of no other's).
    let [carol] = accounts(&chain, &["carol"])[..] else {
        unreachable!()
    };
    let plain = Wrapper::push_from(&chain, carol)
        .create(Precision::new(2).unwrap(), 1_000_000.into())
        .get()?;
    Wrapper::push_from(&chain, carol)
        .setTokenConf(plain, TokenSettings::UNRECALLABLE)
        .get()?;
    // (Before: nothing answers there but the account's empty site.)
    assert_ne!(
        chain.get(carol, &format!("/token/{plain}/terms"))?.status,
        200
    );
    psibase::services::http_server::Wrapper::push_from(&chain, carol)
        .registerServer(account!("terms"))
        .get()?;
    let (status, text, _) = page(carol, plain)?;
    assert_eq!(status, 200, "{text}");
    assert!(text.contains(&format!("Token #{plain}, issued by <b>carol</b>")));
    right(&text, "take", false);
    right(&text, "freeze", true);
    right(&text, "proxies", false);
    assert!(text.contains("carol has published no text of its own for this token."));
    let (status, text, _) = page(carol, fee)?;
    assert!(
        status == 404 && text.contains("is issued by <b>fee-issuer</b>, not by <b>carol</b>"),
        "{text}"
    );
    // The service's own host is no issuer's.
    assert_eq!(
        chain
            .get(account!("terms"), &format!("/token/{plain}/terms"))?
            .status,
        404
    );

    // The handlers still answer: adding the page changed nothing of the
    // contract's (a transfer of the fee token still pays its fee).
    let [alice, bob] = accounts(&chain, &["alice", "bob"])[..] else {
        unreachable!()
    };
    for who in [alice, bob] {
        open(&chain, fee, who);
    }
    fee_issuer::Wrapper::push_from(&chain, fee_issuer)
        .fund(alice, Quantity::new(100_0000))
        .get()?;
    assert_eq!(pay(&chain, fee, alice, bob, 10_0000), None);
    assert_eq!(
        (balance(&chain, fee, alice), balance(&chain, fee, bob)),
        (89_9000, 10_0000)
    );
    Ok(())
}
