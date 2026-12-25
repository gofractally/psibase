//! On a simulated chain: every change is told to the accounts it is to or
//! from and to nobody else, and an account that applies what it is sent
//! to what it last read has what it would read now.

#![allow(non_snake_case)]

use crate::tables::{AutoDebitTable, CreditTable, NftTable};
use crate::Wrapper;
use nft_core::ui::NftUi;
use psibase::*;
use std::collections::{BTreeMap, BTreeSet};

/// One account's picture of the nft service: what it owns, the offers it
/// is either side of, and the issuers whose NFTs it accepts at once.
/// Started by a read and kept current by applying the events the account
/// is sent, and by nothing else.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
struct View {
    me: AccountNumber,
    /// The NFTs the account owns, including ones it has on offer: each
    /// with its issuer.
    owned: BTreeMap<u32, AccountNumber>,
    /// Offers the account is either side of: NFT to (issuer, creditor,
    /// debitor).
    offers: BTreeMap<u32, (AccountNumber, AccountNumber, AccountNumber)>,
    /// The issuers whose NFTs the account accepts at once.
    auto: BTreeSet<AccountNumber>,
}

impl View {
    fn apply(&mut self, event: &NftUi) {
        let me = self.me;
        match event {
            NftUi::Minted { nft, issuer } => {
                if *issuer == me {
                    self.owned.insert(*nft, *issuer);
                }
            }
            NftUi::Burned { nft, owner, .. } => {
                if *owner == me {
                    self.owned.remove(nft);
                }
            }
            NftUi::Offered {
                nft,
                issuer,
                creditor,
                debitor,
                ..
            } => {
                if *creditor == me || *debitor == me {
                    self.offers.insert(*nft, (*issuer, *creditor, *debitor));
                }
            }
            NftUi::Accepted {
                nft,
                issuer,
                creditor,
                debitor,
                ..
            } => {
                if *creditor == me {
                    self.offers.remove(nft);
                    self.owned.remove(nft);
                }
                if *debitor == me {
                    self.offers.remove(nft);
                    self.owned.insert(*nft, *issuer);
                }
            }
            NftUi::TakenBack {
                nft,
                creditor,
                debitor,
                ..
            } => {
                if *creditor == me || *debitor == me {
                    self.offers.remove(nft);
                }
            }
            NftUi::AutoDebitSet {
                account,
                issuer,
                autodebit,
            } => {
                if *account == me {
                    if *autodebit {
                        self.auto.insert(*issuer);
                    } else {
                        self.auto.remove(issuer);
                    }
                }
            }
        }
    }
}

/// What `me` would read now.
fn query(chain: &Chain, me: AccountNumber) -> View {
    let lo = AccountNumber::new(0);
    let hi = AccountNumber::new(u64::MAX);
    let mut view = View {
        me,
        ..View::default()
    };
    let nfts = chain.open::<_, NftTable>();
    for nft in nfts
        .get_index_by_owner()
        .range((me, lo, 0)..=(me, hi, u32::MAX))
    {
        view.owned.insert(nft.id, nft.issuer);
    }
    let credits = chain.open::<_, CreditTable>();
    let by_creditor = credits.get_index_by_creditor();
    let by_debitor = credits.get_index_by_debitor();
    let mut offers: Vec<_> = by_creditor.range((me, 0)..=(me, u32::MAX)).collect();
    offers.extend(by_debitor.range((me, 0)..=(me, u32::MAX)));
    for offer in offers {
        let issuer = nfts.get_index_pk().get(&offer.nftId).unwrap().issuer;
        view.offers
            .insert(offer.nftId, (issuer, offer.creditor, offer.debitor));
    }
    view.auto = chain
        .open::<_, AutoDebitTable>()
        .get_index_pk()
        .range((me, lo)..=(me, hi))
        .map(|row| row.issuer)
        .collect();
    view
}

/// Who an event is for: the accounts whose picture of the service it
/// changes, and the issuer where what it may list of its own NFTs (who
/// holds each) changes.
fn readers_of(event: &NftUi) -> BTreeSet<AccountNumber> {
    match event {
        NftUi::Minted { issuer, .. } => BTreeSet::from([*issuer]),
        NftUi::Burned { issuer, owner, .. } => BTreeSet::from([*owner, *issuer]),
        NftUi::Offered {
            creditor, debitor, ..
        }
        | NftUi::TakenBack {
            creditor, debitor, ..
        } => BTreeSet::from([*creditor, *debitor]),
        NftUi::Accepted {
            issuer,
            creditor,
            debitor,
            ..
        } => BTreeSet::from([*creditor, *debitor, *issuer]),
        NftUi::AutoDebitSet { account, .. } => BTreeSet::from([*account]),
    }
}

/// The nft service's UI events of the blocks finished since the last
/// call, each with its readers. Every one is to somebody, to each reader
/// once, and to exactly the accounts [`readers_of`] says.
fn emitted(chain: &Chain) -> Vec<(BTreeSet<AccountNumber>, NftUi)> {
    chain.finish_block();
    chain
        .take_events()
        .into_iter()
        // What the service streams goes out as UI events. The block also
        // holds its history events, which the node stores and streams to
        // nobody.
        .filter(|e| e.service == Wrapper::SERVICE && e.kind == 0)
        .map(|e| {
            let packed = psibase::unpack_event(&e.event).expect("a UI event");
            let event = NftUi::decode(packed.r#type, &packed.data).expect("a declared event");
            assert!(packed.data.len() <= nft_core::MAX_MOVE_DATA, "{event:?}");
            let listed = packed
                .readers
                .unwrap_or_else(|| panic!("{event:?} is public"));
            let readers: BTreeSet<AccountNumber> = listed.iter().copied().collect();
            assert!(!readers.is_empty(), "{event:?} is to nobody");
            assert_eq!(
                readers.len(),
                listed.len(),
                "{event:?} names a reader twice"
            );
            assert_eq!(readers, readers_of(&event), "{event:?}");
            (readers, event)
        })
        .collect()
}

#[psibase::test_case(packages("Nft"))]
fn what_an_account_is_sent_keeps_its_view_current(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let alice = account!("alice");
    let bob = account!("bob");
    let carol = account!("carol");
    let dave = account!("dave");
    for account in [alice, bob, carol, dave] {
        chain.new_account(account)?;
    }
    emitted(&chain);
    let people = [alice, bob, carol, dave];
    let mut views: Vec<View> = people.iter().map(|p| query(&chain, *p)).collect();
    let mut kinds_seen = BTreeSet::new();

    // After each step: deliver what was emitted to whoever may read it,
    // and compare with a fresh query.
    let mut settle = |views: &mut Vec<View>, step: &str| {
        for (readers, event) in emitted(&chain) {
            kinds_seen.insert(event.ui_event_bit());
            for view in views.iter_mut() {
                if readers.contains(&view.me) {
                    view.apply(&event);
                }
            }
        }
        for (view, person) in views.iter().zip(people) {
            assert_eq!(*view, query(&chain, person), "{person} after {step}");
        }
    };

    let a = Wrapper::push_from(&chain, alice);
    let b = Wrapper::push_from(&chain, bob);
    let c = Wrapper::push_from(&chain, carol);

    let n1 = a.mint(None).get()?;
    settle(&mut views, "mint");
    a.credit(n1, bob, "for you".into()).get()?;
    settle(&mut views, "credit");
    b.debit(n1, "thanks".into()).get()?;
    settle(&mut views, "debit");
    assert!(views[1].owned.contains_key(&n1) && !views[0].owned.contains_key(&n1));

    // An NFT that changes hands between two accounts that did not issue
    // it: its issuer is told, and nothing of the issuer's own changes.
    b.credit(n1, carol, "on".into()).get()?;
    settle(&mut views, "credit on");
    c.debit(n1, "".into()).get()?;
    settle(&mut views, "debit by a third account");
    assert_eq!(views[2].owned.get(&n1), Some(&alice));

    c.credit(n1, bob, "back".into()).get()?;
    settle(&mut views, "credit back");
    c.uncredit(n1, "changed my mind".into()).get()?;
    settle(&mut views, "uncredit");
    c.burn(n1).get()?;
    settle(&mut views, "burn");
    assert!(views[2].owned.is_empty());

    // `transfer` is an offer. An account that has said nothing accepts
    // nothing by itself: the NFT waits for it.
    let n2 = a.mint(None).get()?;
    a.transfer(n2, bob, "".into()).get()?;
    settle(&mut views, "transfer, waiting");
    assert_eq!(views[1].offers.get(&n2), Some(&(alice, alice, bob)));
    assert!(views[0].owned.contains_key(&n2) && !views[1].owned.contains_key(&n2));
    b.debit(n2, "".into()).get()?;
    settle(&mut views, "debit");

    // Bob says he accepts alice's NFTs at once; the same action now
    // lands one of hers.
    b.setAutoDebit(alice, true).get()?;
    settle(&mut views, "setAutoDebit on, for alice");
    assert_eq!(views[1].auto, BTreeSet::from([alice]));
    let n3 = a.mint(None).get()?;
    a.transfer(n3, bob, "".into()).get()?;
    settle(&mut views, "transfer, accepted at once");
    assert!(views[1].owned.contains_key(&n3) && views[1].offers.is_empty());

    // It is said issuer by issuer: carol's NFT still waits for bob.
    let n4 = c.mint(None).get()?;
    c.transfer(n4, bob, "".into()).get()?;
    settle(&mut views, "another issuer's transfer, waiting");
    assert_eq!(views[1].offers.get(&n4), Some(&(carol, carol, bob)));
    // And it is the NFT's issuer that counts, not who sends it: alice's
    // NFT sent on by carol lands too.
    b.credit(n3, carol, "".into()).get()?;
    c.debit(n3, "".into()).get()?;
    settle(&mut views, "alice's NFT to carol");
    c.transfer(n3, bob, "".into()).get()?;
    settle(&mut views, "alice's NFT sent by carol, accepted at once");
    assert!(views[1].owned.contains_key(&n3));

    // Saying it again changes nothing and tells nobody.
    b.setAutoDebit(alice, true).get()?;
    assert!(
        emitted(&chain).is_empty(),
        "a choice already made was told again"
    );

    // Bob takes it back: alice's NFTs wait again.
    b.setAutoDebit(alice, false).get()?;
    settle(&mut views, "setAutoDebit off");
    assert!(views[1].auto.is_empty());
    let n5 = a.mint(None).get()?;
    a.transfer(n5, bob, "".into()).get()?;
    settle(&mut views, "transfer, waiting again");
    assert_eq!(views[1].offers.get(&n5), Some(&(alice, alice, bob)));

    // Dave was party to nothing and was told nothing.
    assert_eq!(
        views[3],
        View {
            me: dave,
            ..View::default()
        }
    );
    assert_eq!(
        kinds_seen.len(),
        6,
        "every kind of event was emitted: {kinds_seen:?}"
    );
    Ok(())
}

/// An account's choice is its own: it is told to that account and read
/// by that account, and it is no row at all while it is off.
#[psibase::test_case(packages("Nft"))]
fn accepting_at_once_is_off_until_an_account_says_so_for_an_issuer(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let (alice, bob, carol) = (account!("alice"), account!("bob"), account!("carol"));
    for account in [alice, bob, carol] {
        chain.new_account(account)?;
    }
    let a = Wrapper::push_from(&chain, alice);
    let b = Wrapper::push_from(&chain, bob);
    let rows = |chain: &Chain| {
        chain
            .open::<_, AutoDebitTable>()
            .get_index_pk()
            .iter()
            .count()
    };

    // Nobody has said anything: nothing is accepted at once, and nothing
    // is stored.
    assert_eq!(rows(&chain), 0);
    assert!(!b.getAutoDebit(bob, alice).get()?);
    let n = a.mint(None).get()?;
    a.transfer(n, bob, "".into()).get()?;
    assert_eq!(a.getNft(n).get()?.unwrap().owner, alice);
    b.debit(n, "".into()).get()?;
    assert_eq!(a.getNft(n).get()?.unwrap().owner, bob);

    // On for one issuer: one row, and only that issuer's NFTs land.
    b.setAutoDebit(alice, true).get()?;
    assert_eq!(rows(&chain), 1);
    assert!(b.getAutoDebit(bob, alice).get()?);
    assert!(!b.getAutoDebit(bob, carol).get()?);

    // Nobody else is told what an account chose.
    let refusal = a
        .getAutoDebit(bob, alice)
        .trace
        .error_text()
        .unwrap_or_default();
    assert!(refusal.contains("not authorized"), "{refusal}");

    // Off again: the row is gone.
    b.setAutoDebit(alice, false).get()?;
    assert_eq!(rows(&chain), 0);
    assert!(!b.getAutoDebit(bob, alice).get()?);
    // Turning off what is off writes nothing.
    b.setAutoDebit(carol, false).get()?;
    assert_eq!(rows(&chain), 0);
    Ok(())
}

/// Asks the query service as `asker` (nobody for `None`) and says whether
/// the answer was a refusal.
fn refused(
    chain: &Chain,
    asker: Option<AccountNumber>,
    query: &str,
) -> Result<bool, psibase::Error> {
    let token = match asker {
        Some(account) => chain.login(account, Wrapper::SERVICE)?,
        None => String::new(),
    };
    let reply: serde_json::Value = chain.graphql_auth(Wrapper::SERVICE, query, &token)?;
    Ok(reply["errors"][0]["message"]
        .as_str()
        .is_some_and(|m| m.starts_with("permission denied")))
}

// Looking one NFT up by its id is open to everybody; a list is given to
// the account it is about, and a list of every NFT to nobody.
#[psibase::test_case(packages("Nft"))]
fn an_nft_is_looked_up_by_anybody_and_listed_only_for_its_owner_or_issuer(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let (alice, bob, carol) = (account!("alice"), account!("bob"), account!("carol"));
    for account in [alice, bob, carol] {
        chain.new_account(account)?;
    }
    // Alice mints two and gives bob one: alice is the issuer of both.
    let a = Wrapper::push_from(&chain, alice);
    let kept = a.mint(None).get()?;
    let given = a.mint(None).get()?;
    a.credit(given, bob, "".into()).get()?;
    Wrapper::push_from(&chain, bob)
        .debit(given, "".into())
        .get()?;
    chain.finish_block();

    let by_owner = |who: AccountNumber| {
        format!(r#"{{ nfts(user: "{who}") {{ edges {{ node {{ id }} }} }} }}"#)
    };
    let by_issuer = |who: AccountNumber| {
        format!(r#"{{ nfts(issuer: "{who}") {{ edges {{ node {{ id owner }} }} }} }}"#)
    };
    let both = |issuer: AccountNumber, owner: AccountNumber| {
        format!(
            r#"{{ nfts(issuer: "{issuer}", user: "{owner}") {{ edges {{ node {{ id }} }} }} }}"#
        )
    };
    let everything = "{ nfts { edges { node { id } } } }".to_string();
    let ids = |asker: AccountNumber, query: &str| -> Result<Vec<u64>, psibase::Error> {
        let token = chain.login(asker, Wrapper::SERVICE)?;
        let reply: serde_json::Value = chain.graphql_auth(Wrapper::SERVICE, query, &token)?;
        Ok(reply["data"]["nfts"]["edges"]
            .as_array()
            .unwrap_or_else(|| panic!("{asker} was not answered: {reply}"))
            .iter()
            .map(|edge| edge["node"]["id"].as_u64().unwrap())
            .collect())
    };

    // What an account owns: that account, and nobody else.
    assert_eq!(ids(bob, &by_owner(bob))?, vec![given as u64]);
    assert_eq!(ids(alice, &by_owner(alice))?, vec![kept as u64]);
    for asker in [None, Some(alice), Some(carol)] {
        assert!(
            refused(&chain, asker, &by_owner(bob))?,
            "{asker:?} was given what bob owns"
        );
    }
    // What an issuer minted, with who holds each: that issuer.
    assert_eq!(
        ids(alice, &by_issuer(alice))?,
        vec![kept as u64, given as u64]
    );
    for asker in [None, Some(bob), Some(carol)] {
        assert!(
            refused(&chain, asker, &by_issuer(alice))?,
            "{asker:?} was given who holds what alice minted"
        );
    }
    // An issuer's NFTs that an account owns: either of the two.
    assert_eq!(ids(alice, &both(alice, bob))?, vec![given as u64]);
    assert_eq!(ids(bob, &both(alice, bob))?, vec![given as u64]);
    assert!(refused(&chain, Some(carol), &both(alice, bob))?);
    assert!(refused(&chain, None, &both(alice, bob))?);
    // Every NFT there is: nobody.
    for asker in [None, Some(alice), Some(bob)] {
        assert!(
            refused(&chain, asker, &everything)?,
            "{asker:?} was given every NFT"
        );
    }

    // One NFT, by its id: anybody, signed in or not, is told its owner.
    let one = format!(r#"{{ nftDetails(nftId: {given}) {{ id owner {{ account }} }} }}"#);
    for asker in [None, Some(carol)] {
        let token = match asker {
            Some(account) => chain.login(account, Wrapper::SERVICE)?,
            None => String::new(),
        };
        let reply: serde_json::Value = chain.graphql_auth(Wrapper::SERVICE, &one, &token)?;
        assert_eq!(
            reply["data"]["nftDetails"]["owner"]["account"], "bob",
            "{asker:?}: {reply}"
        );
    }
    assert_eq!(
        Wrapper::push_from(&chain, carol)
            .getNft(given)
            .get()?
            .map(|nft| nft.owner),
        Some(bob)
    );
    Ok(())
}

// Who has offered an NFT to whom is told to the NFT's owner, the account it
// is offered to and the NFT's issuer. Anybody else is refused, and in the
// same words whether or not an offer stands.
#[psibase::test_case(packages("Nft"))]
fn an_offer_is_told_to_its_two_accounts_and_the_issuer(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let (alice, bob, carol, dave) = (
        account!("alice"),
        account!("bob"),
        account!("carol"),
        account!("dave"),
    );
    for account in [alice, bob, carol, dave] {
        chain.new_account(account)?;
    }
    // Alice mints one and gives it to bob: alice is its issuer, bob its
    // owner. Bob offers it to carol, and the offer waits.
    let id = Wrapper::push_from(&chain, alice).mint(None).get()?;
    Wrapper::push_from(&chain, alice)
        .credit(id, bob, "".into())
        .get()?;
    Wrapper::push_from(&chain, bob).debit(id, "".into()).get()?;
    assert_eq!(
        Wrapper::push(&chain)
            .getNft(id)
            .get()?
            .map(|nft| (nft.issuer, nft.owner)),
        Some((alice, bob))
    );
    Wrapper::push_from(&chain, bob)
        .credit(id, carol, "".into())
        .get()?;

    let asked = |asker: AccountNumber| Wrapper::push_from(&chain, asker).getCredRecord(id);
    let refusal = |asker: AccountNumber| asked(asker).trace.error_text().unwrap_or_default();
    for asker in [alice, bob, carol] {
        let offer = asked(asker)
            .get()?
            .unwrap_or_else(|| panic!("{asker} was told of no offer"));
        assert_eq!(
            (offer.nftId, offer.creditor, offer.debitor),
            (id, bob, carol),
            "{asker}"
        );
    }
    let with_an_offer = refusal(dave);
    assert!(
        with_an_offer.contains("not authorized"),
        "dave was answered: {with_an_offer:?}"
    );
    // Nor somebody who signs nothing (the account a query is pushed as).
    assert!(Wrapper::push(&chain)
        .getCredRecord(id)
        .trace
        .error_text()
        .is_some_and(|e| e.contains("not authorized")));

    // Bob takes the offer back. The owner and the issuer are told there is
    // none; carol is nobody to this NFT now, and is refused as dave is, in
    // the words dave was refused in while the offer stood.
    Wrapper::push_from(&chain, bob)
        .uncredit(id, "".into())
        .get()?;
    assert_eq!(asked(alice).get()?.map(|offer| offer.debitor), None);
    assert_eq!(asked(bob).get()?.map(|offer| offer.debitor), None);
    assert_eq!(refusal(dave), with_an_offer);
    assert_eq!(refusal(carol), with_an_offer);

    // An NFT that does not exist is on offer to nobody, and anybody is told
    // so: that it does not exist is public.
    assert!(!Wrapper::push(&chain).exists(id + 1000).get()?);
    assert_eq!(
        Wrapper::push_from(&chain, dave)
            .getCredRecord(id + 1000)
            .get()?
            .map(|offer| offer.debitor),
        None
    );
    Ok(())
}

// One pending NFT asked for by its number is fetched by its key
// (gofractally/psibase#2402). The answer is the range query's, which a
// request that carries a cursor still runs: the same edge, the same cursor,
// no page on either side, and the same refusals. (`last` is left out: it
// goes down the range query either way.)
#[psibase::test_case(packages("Nft"))]
fn a_pending_nft_asked_for_by_its_number_is_answered_as_the_range_query_answers(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let (alice, bob) = (account!("alice"), account!("bob"));
    for account in [alice, bob] {
        chain.new_account(account)?;
    }
    // Alice offers bob two; both wait for him.
    let a = Wrapper::push_from(&chain, alice);
    let first = a.mint(None).get()?;
    let second = a.mint(None).get()?;
    let third = a.mint(None).get()?;
    a.credit(first, bob, "".into()).get()?;
    a.credit(second, bob, "".into()).get()?;
    chain.finish_block();

    let token = chain.login(bob, Wrapper::SERVICE)?;
    let ask = |args: &str| -> Result<serde_json::Value, psibase::Error> {
        let query = format!(
            r#"{{ userPending(user: "bob"{args}) {{ pageInfo {{ hasPreviousPage hasNextPage startCursor endCursor }} edges {{ cursor node {{ user nftId }} }} }} }}"#
        );
        Ok(chain.graphql_auth(Wrapper::SERVICE, &query, &token)?)
    };

    // By its number: the one row, and no page before or after it.
    let one = ask(&format!(", nftId: {first}"))?;
    let page = &one["data"]["userPending"];
    assert_eq!(
        page["edges"].as_array().map(|edges| edges.len()),
        Some(1),
        "{one}"
    );
    assert_eq!(
        page["edges"][0]["node"],
        serde_json::json!({"user": "bob", "nftId": first}),
        "{one}"
    );
    assert_eq!(page["pageInfo"]["hasPreviousPage"], false, "{one}");
    assert_eq!(page["pageInfo"]["hasNextPage"], false, "{one}");
    let cursor = page["edges"][0]["cursor"]
        .as_str()
        .expect("a cursor")
        .to_string();
    assert_eq!(page["pageInfo"]["startCursor"], cursor.as_str());
    assert_eq!(page["pageInfo"]["endCursor"], cursor.as_str());

    // The list of all of bob's holds the same edge, under the same cursor.
    let all = ask("")?;
    let edges = all["data"]["userPending"]["edges"]
        .as_array()
        .expect("edges")
        .clone();
    assert_eq!(edges.len(), 2, "{all}");
    assert!(edges.contains(&page["edges"][0]), "{all}");

    // A cursor just past the row leaves it in range, and sends the request
    // down the range query: every answer is the same with and without it.
    let past = format!(r#", before: "{cursor}00""#);
    for id in [first, second, third, third + 1000] {
        for limit in ["", ", first: 1", ", first: 5", ", first: 0", ", first: -1"] {
            let args = format!(", nftId: {id}{limit}");
            let by_key = ask(&args)?;
            let by_range = ask(&format!("{args}{past}"))?;
            if id == first {
                assert_eq!(by_key, by_range, "{args}");
            } else {
                // The cursor is of another row; these have none of their own
                // to compare cursors by, or a different one.
                assert_eq!(by_key["errors"], by_range["errors"], "{args}");
            }
            let found = by_key["data"]["userPending"]["edges"]
                .as_array()
                .map(|edges| edges.len());
            let refused = !by_key["errors"].is_null();
            let none_wanted = limit.ends_with(": 0");
            let pending = id == first || id == second;
            assert_eq!(
                found,
                if refused {
                    None
                } else {
                    Some((pending && !none_wanted) as usize)
                },
                "{args}: {by_key}"
            );
        }
    }
    // The second, the same way, against a cursor just past it
    let two = ask(&format!(", nftId: {second}"))?;
    let cursor = two["data"]["userPending"]["edges"][0]["cursor"]
        .as_str()
        .expect("a cursor")
        .to_string();
    assert_eq!(
        two,
        ask(&format!(r#", nftId: {second}, before: "{cursor}00""#))?
    );
    assert_eq!(
        two["data"]["userPending"]["edges"][0]["node"]["nftId"],
        second
    );
    Ok(())
}

/// One request of the query service's pql doors, with `login` (empty: as
/// nobody): the reply's bytes.
fn pql_door(chain: &Chain, login: &str, post: psio::graphql::Post) -> Result<Vec<u8>, String> {
    let reply = match post {
        psio::graphql::Post::Schema => chain.get_auth(Wrapper::SERVICE, "/pql-schema", login),
        psio::graphql::Post::Query(body) => chain.post_auth(
            Wrapper::SERVICE,
            "/pql",
            HttpBody {
                contentType: "application/octet-stream".into(),
                body: body.to_vec().into(),
            },
            login,
        ),
    }
    .map_err(|error| error.to_string())?;
    if reply.status != 200 {
        return Err(format!(
            "status {}: {}",
            reply.status,
            String::from_utf8_lossy(&reply.body)
        ));
    }
    Ok(reply.body.to_vec())
}

/// A query as `user` (nobody, for `None`), sent as pql, the only form the
/// query service takes (psio's client compiles the text against the schema
/// the service publishes and reads the pssz answer); and the same text
/// POSTed to `/graphql`, which the node's virtual door answers by asking
/// `/pql`. The two replies must be the same, word for word.
fn asked_both_ways(chain: &Chain, user: Option<AccountNumber>, query: &str) -> serde_json::Value {
    let login = user
        .map(|user| chain.login(user, Wrapper::SERVICE).unwrap())
        .unwrap_or_default();
    let handlers = psibase::schema_handlers();
    let answer = psio::graphql::Client::plain_json()
        .graphql::<String>(
            query,
            &psio::graphql::Variables::new(),
            Some(&handlers),
            |post| pql_door(chain, &login, post),
        )
        .unwrap_or_else(|error| panic!("{query}: {error}"));
    let compiled: serde_json::Value =
        serde_json::from_str(&answer).unwrap_or_else(|error| panic!("{query}: {error}: {answer}"));
    let as_text: serde_json::Value = chain
        .graphql_auth(Wrapper::SERVICE, query, &login)
        .unwrap_or_else(|error| panic!("{query}: {error}"));
    assert_eq!(as_text, compiled, "{query}");
    compiled
}

/// The query service answers pql and nothing else: every query its plugin
/// and other tools ask is answered from `/pql`, and the same text sent to
/// `/graphql` gets the same answer through the node's virtual door. The
/// service has no GraphQL code of its own.
#[psibase::test_case(packages("Nft"))]
fn every_query_is_answered_as_pql_and_as_text_through_the_node(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let (alice, bob) = (account!("alice"), account!("bob"));
    for account in [alice, bob] {
        chain.new_account(account)?;
    }
    let a = Wrapper::push_from(&chain, alice);
    let b = Wrapper::push_from(&chain, bob);
    b.setAutoDebit(account!("carol"), true).get()?;
    let first = a.mint(None).get()?;
    let second = a.mint(None).get()?;
    let third = a.mint(None).get()?;
    let gone = a.mint(None).get()?;
    a.credit(first, bob, "for you".into()).get()?;
    a.credit(second, bob, "".into()).get()?;
    a.burn(gone).get()?;
    chain.finish_block();
    chain.start_block();

    assert!(
        chain
            .kv_get::<CodeRow, _>(CodeRow::DB, &psibase::code_key(account!("http+2")))
            .unwrap()
            .is_some_and(|row| row.codeHash != [0u8; 32]),
        "this test needs an http package with the virtual /graphql (http+2)"
    );
    let data = |user: Option<AccountNumber>, query: &str| {
        let reply = asked_both_ways(&chain, user, query);
        assert!(reply.get("errors").is_none(), "{query}: {reply}");
        reply["data"].clone()
    };
    let json = |value: serde_json::Value| value;

    // The plugin's queries, as it writes them.
    let next = data(None, "query { firstAvailableId(begin: 1) }");
    assert!(
        next["firstAvailableId"].as_u64().is_some_and(|id| id > 0),
        "{next}"
    );
    let details = data(
        None,
        &format!(
            "query {{ nftDetails(nftId: {third}) {{ issuer {{ account }} owner {{ account }} }} }}"
        ),
    );
    assert_eq!(
        details["nftDetails"],
        json(
            serde_json::json!({ "issuer": { "account": "alice" }, "owner": { "account": "alice" } })
        )
    );
    let pending = data(
        Some(bob),
        r#"query { userPending(user: "bob", first: 100) { edges { node { nftId credit { creditor debitor } } cursor } pageInfo { hasNextPage hasPreviousPage } } }"#,
    );
    let edges = pending["userPending"]["edges"].as_array().unwrap();
    assert_eq!(edges.len(), 2, "{pending}");
    assert_eq!(
        edges[0]["node"],
        json(
            serde_json::json!({ "nftId": first, "credit": { "creditor": "alice", "debitor": "bob" } })
        )
    );
    assert_eq!(
        pending["userPending"]["pageInfo"],
        json(serde_json::json!({ "hasNextPage": false, "hasPreviousPage": false }))
    );
    let cursor = edges[0]["cursor"].as_str().unwrap();
    assert!(
        !cursor.is_empty() && cursor.bytes().all(|b| b.is_ascii_hexdigit()),
        "{cursor}"
    );

    // Pages of a list: forward, after a cursor, back from the end, and one
    // row by its number (the same edge, under the same cursor).
    let page = data(Some(bob), r#"{ userPending(user: "bob", first: 1) { edges { cursor node { user nftId } } pageInfo { hasNextPage hasPreviousPage startCursor endCursor } } }"#)["userPending"].clone();
    assert_eq!(
        page["pageInfo"],
        json(
            serde_json::json!({ "hasNextPage": true, "hasPreviousPage": false, "startCursor": cursor, "endCursor": cursor })
        )
    );
    let rest = data(Some(bob), &format!(r#"{{ userPending(user: "bob", after: "{cursor}") {{ edges {{ node {{ nftId }} }} pageInfo {{ hasNextPage hasPreviousPage }} }} }}"#))["userPending"].clone();
    assert_eq!(
        rest,
        json(
            serde_json::json!({ "edges": [{ "node": { "nftId": second } }], "pageInfo": { "hasNextPage": false, "hasPreviousPage": true } })
        )
    );
    let last = data(Some(bob), r#"{ userPending(user: "bob", last: 1) { edges { node { nftId } } pageInfo { hasNextPage hasPreviousPage } } }"#)["userPending"].clone();
    assert_eq!(last, rest);
    let one = data(Some(bob), &format!(r#"{{ userPending(user: "bob", nftId: {first}) {{ edges {{ cursor node {{ user nftId }} }} pageInfo {{ hasNextPage hasPreviousPage startCursor endCursor }} }} }}"#))["userPending"].clone();
    assert_eq!(one["edges"], page["edges"]);
    assert_eq!(
        one["pageInfo"],
        json(
            serde_json::json!({ "hasNextPage": false, "hasPreviousPage": false, "startCursor": cursor, "endCursor": cursor })
        )
    );
    assert!(data(
        Some(bob),
        &format!(
            r#"{{ userPending(user: "bob", nftId: {first}, first: 0) {{ edges {{ cursor }} }} }}"#
        )
    )["userPending"]["edges"]
        .as_array()
        .unwrap()
        .is_empty());
    for bad in [
        r#"{ userPending(user: "bob", after: "nope") { edges { cursor } } }"#.to_string(),
        r#"{ userPending(user: "bob", first: -1) { edges { cursor } } }"#.to_string(),
        format!(
            r#"{{ userPending(user: "bob", nftId: {first}, first: -1) {{ edges {{ cursor }} }} }}"#
        ),
        r#"{ userPending(user: "alice") { edges { cursor } } }"#.to_string(),
        r#"{ nfts(user: "alice") { edges { cursor } } }"#.to_string(),
    ] {
        let refused = asked_both_ways(&chain, Some(bob), &bad);
        assert!(
            refused["errors"][0]["message"].is_string() && refused["data"].to_string().len() < 40,
            "{bad}: {refused}"
        );
    }

    // The other lists: what an account owns, what an issuer minted, both.
    let owned = data(
        Some(alice),
        r#"{ nfts(user: "alice") { edges { cursor node { id issuer owner } } pageInfo { hasNextPage hasPreviousPage } } }"#,
    );
    assert_eq!(
        owned["nfts"]["edges"].as_array().unwrap().len(),
        3,
        "{owned}"
    );
    assert_eq!(
        owned["nfts"]["edges"][0]["node"],
        json(serde_json::json!({ "id": first, "issuer": "alice", "owner": "alice" }))
    );
    for args in [
        r#"issuer: "alice", first: 2"#,
        r#"issuer: "alice", user: "alice", last: 2"#,
    ] {
        let listed = data(Some(alice), &format!("{{ nfts({args}) {{ edges {{ node {{ id }} }} pageInfo {{ hasNextPage hasPreviousPage }} }} }}"));
        assert_eq!(
            listed["nfts"]["edges"].as_array().unwrap().len(),
            2,
            "{listed}"
        );
    }
    let credits = data(
        Some(alice),
        r#"{ userCredits(user: "alice") { edges { cursor node { nftId creditor debitor } } } userDebits(user: "alice") { edges { cursor } } }"#,
    );
    assert_eq!(
        credits["userCredits"]["edges"].as_array().unwrap().len(),
        2,
        "{credits}"
    );
    assert_eq!(
        credits["userCredits"]["edges"][0]["node"],
        json(serde_json::json!({ "nftId": first, "creditor": "alice", "debitor": "bob" }))
    );
    assert!(credits["userDebits"]["edges"]
        .as_array()
        .unwrap()
        .is_empty());
    let debits = data(
        Some(bob),
        r#"{ userDebits(user: "bob", first: 1) { edges { node { nftId } } pageInfo { hasNextPage } } }"#,
    );
    assert_eq!(
        debits["userDebits"],
        json(
            serde_json::json!({ "edges": [{ "node": { "nftId": first } }], "pageInfo": { "hasNextPage": true } })
        )
    );

    // One account's whole view, its setting, and one NFT's state.
    let view = data(
        Some(bob),
        r#"{ accountView(user: "bob") { owned { nftId issuer } offers { nftId issuer creditor debitor } autoAccept more } }"#,
    );
    assert_eq!(view["accountView"]["owned"], json(serde_json::json!([])));
    assert_eq!(
        view["accountView"]["offers"],
        json(serde_json::json!([
            { "nftId": first, "issuer": "alice", "creditor": "alice", "debitor": "bob" },
            { "nftId": second, "issuer": "alice", "creditor": "alice", "debitor": "bob" },
        ])),
        "{view}"
    );
    assert_eq!(
        view["accountView"]["autoAccept"],
        json(serde_json::json!(["carol"])),
        "{view}"
    );
    assert_eq!(view["accountView"]["more"], false, "{view}");
    let hers = data(
        Some(alice),
        r#"{ accountView(user: "alice") { autoAccept owned { nftId issuer } } }"#,
    );
    assert_eq!(
        hers["accountView"]["autoAccept"],
        json(serde_json::json!([]))
    );
    assert_eq!(
        hers["accountView"]["owned"],
        json(serde_json::json!([
            { "nftId": first, "issuer": "alice" },
            { "nftId": second, "issuer": "alice" },
            { "nftId": third, "issuer": "alice" },
        ]))
    );
    let status = |id: u32| {
        data(None, &format!("{{ nftStatus(nftId: {id}) {{ state nftDetail {{ id owner {{ account authService }} issuer {{ account authService }} }} }} }}"))["nftStatus"].clone()
    };
    assert_eq!(status(third)["state"], "active");
    assert_eq!(status(third)["nftDetail"]["id"], third);
    assert!(status(third)["nftDetail"]["owner"]["authService"].is_string());
    assert_eq!(
        status(gone),
        json(serde_json::json!({ "state": "burned", "nftDetail": null }))
    );
    assert_eq!(
        status(4_000_000),
        json(serde_json::json!({ "state": "available", "nftDetail": null }))
    );
    assert!(
        data(None, &format!("{{ nftDetails(nftId: {gone}) {{ id }} }}"))["nftDetails"].is_null()
    );

    // The stored history of an account's NFTs: an event's own fields
    // beside its block, a cursor that is the event's row number.
    let history = data(
        Some(alice),
        r#"{ ownerChanges(account: "alice", last: 20) { edges { cursor node { block { blockNum blockTime } nftId action account counterParty memo } } pageInfo { hasPreviousPage hasNextPage } } }"#,
    );
    let rows = history["ownerChanges"]["edges"].as_array().unwrap();
    assert!(rows.len() >= 4, "{history}");
    assert!(
        rows.iter().all(|row| row["cursor"]
            .as_str()
            .is_some_and(|cursor| cursor.parse::<u64>().is_ok())
            && row["node"]["block"]["blockTime"].is_string()
            && row["node"]["account"] == "alice"),
        "{history}"
    );
    assert!(
        rows.iter().any(|row| row["node"]["action"] == "minted")
            && rows.iter().any(|row| row["node"]["action"] == "burned"),
        "{history}"
    );
    let credited = data(
        Some(alice),
        r#"{ ownerChanges(account: "alice", counterParty: "bob", first: 1) { edges { node { nftId action counterParty memo } } pageInfo { hasNextPage } } }"#,
    );
    assert_eq!(
        credited["ownerChanges"]["edges"],
        json(
            serde_json::json!([{ "node": { "nftId": first, "action": "credited", "counterParty": "bob", "memo": "for you" } }])
        ),
        "{credited}"
    );
    assert_eq!(
        credited["ownerChanges"]["pageInfo"]["hasNextPage"], true,
        "{credited}"
    );
    // (Narrowed by `nftId` the answer is the same through both doors; on
    // this chain it is empty, as it was before this service answered pql:
    // the filter is the events reader's, not looked at here.)
    data(
        Some(alice),
        &format!(
            r#"{{ ownerChanges(account: "alice", nftId: {first}) {{ edges {{ node {{ nftId action }} }} }} }}"#
        ),
    );

    // The doors: the schema and pql, and nothing of GraphQL of its own.
    let schema = chain.get(Wrapper::SERVICE, "/pql-schema")?;
    assert_eq!(
        (schema.status, schema.contentType.as_str()),
        (200, "application/octet-stream")
    );
    let sdl = String::from_utf8_lossy(&chain.get(Wrapper::SERVICE, "/graphql")?.body).to_string();
    for field in [
        "ownerChanges(",
        "accountView(",
        "nfts(",
        "userPending(",
        "firstAvailableId(",
        "nftDetails(",
        "nftStatus(",
        "userCredits(",
        "userDebits(",
        "type NftConnection",
        "type UserPendingConnection",
        "type CreditRecordConnection",
        "type OwnerChangeEventWithBlockContextConnection",
    ] {
        assert!(sdl.contains(field), "{field}: {sdl}");
    }
    let graphiql = chain.get(Wrapper::SERVICE, "/graphiql.html")?;
    assert!(
        graphiql.status != 200 || !String::from_utf8_lossy(&graphiql.body).contains("GraphiQL"),
        "no GraphiQL page is served"
    );
    Ok(())
}
