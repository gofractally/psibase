//! The service on a simulated chain, held to the same rules as the model:
//! one sequence of random actions is played to both, and after every
//! action the outcomes must agree, and every so often the stored rows.

#![allow(non_snake_case)]

use crate::tables::tables::*;
use crate::Wrapper;
use psibase::services::nft;
use psibase::*;
use tokens2_core::actions::Action;
use tokens2_core::events::{self, Audience, Event, Source};
use tokens2_core::ledger::Ledger;
use tokens2_core::model::fuzz::{likely_action, random_action, Cast, Rng};
use tokens2_core::model::MemLedger;
use tokens2_core::{Account, Tid};

fn n(a: Account) -> AccountNumber {
    AccountNumber::new(a)
}

/// Makes sure `account` holds the NFT that carries a token's ownership:
/// it arrives directly unless the account has asked to accept NFTs by hand.
fn own(chain: &Chain, account: AccountNumber, nft_id: u32) -> Result<(), psibase::Error> {
    let holder = nft::Wrapper::push(chain).getNft(nft_id).get()?.unwrap().owner;
    if holder != account {
        nft::Wrapper::push_from(chain, account).debit(nft_id, "".into()).get()?;
    }
    Ok(())
}

/// Plays one action on the chain. `Ok(Some(id))` for a created token.
fn push(chain: &Chain, sender: Account, action: &Action) -> Result<Option<Tid>, String> {
    let w = Wrapper::push_from(chain, n(sender));
    let done = |r: ChainEmptyResult| match r.trace.error_text() {
        Some(error) => Err(error),
        None => Ok(None),
    };
    match action.clone() {
        Action::Create { precision, max_issued } => {
            let r = w.create(precision, max_issued);
            match r.trace.error_text() {
                Some(error) => Err(error),
                None => Ok(Some(r.get().unwrap())),
            }
        }
        Action::Mint { token, amount, memo } => done(w.mint(token, amount, memo)),
        Action::Burn { token, amount, memo } => done(w.burn(token, amount, memo)),
        Action::Recall { token, from, source, amount, memo } => match source {
            Source::Balance => done(w.recall(token, n(from), amount, memo)),
            Source::Sub(sub) => done(w.recallSub(token, n(from), sub, amount, memo)),
            Source::Pending(debitor) => done(w.recallPend(token, n(from), n(debitor), amount, memo)),
        },
        Action::Credit { token, to, amount, memo } => done(w.credit(token, n(to), amount, memo)),
        Action::Uncredit { token, to, amount, memo } => done(w.uncredit(token, n(to), amount, memo)),
        Action::Debit { token, from, amount, memo } => done(w.debit(token, n(from), amount, memo)),
        Action::Reject { token, from, memo } => done(w.reject(token, n(from), memo)),
        Action::ToSub { token, sub, amount } => done(w.toSub(token, sub, amount)),
        Action::FromSub { token, sub, amount } => done(w.fromSub(token, sub, amount)),
        Action::CreateSub { sub } => done(w.createSub(sub)),
        Action::DeleteSub { sub } => done(w.deleteSub(sub)),
        Action::SetUserConf { index, enabled } => done(w.setUserConf(index, enabled)),
        Action::SetBalConf { token, index, enabled } => done(w.setBalConf(token, index, enabled)),
        Action::DelBalConf { token } => done(w.delBalConf(token)),
        Action::SetTokenConf { token, index, enabled } => done(w.setTokenConf(token, index, enabled)),
        Action::SetIcon { token, hash, kind } => done(w.setIcon(token, hash, kind as u8)),
        Action::RemoveIcon { token } => done(w.removeIcon(token)),
        Action::SetSysToken { token } => done(w.setSysToken(token)),
        Action::SetPolicy { token, policy } => done(w.setPolicy(token, n(policy))),
        Action::PolicyMove { token, from, to, amount, memo } => {
            done(w.polMove(token, n(from), n(to), amount, memo))
        }
        Action::PolicyMint { token, to, amount, memo } => done(w.polMint(token, n(to), amount, memo)),
        Action::PolicyBurn { token, from, amount, memo } => done(w.polBurn(token, n(from), amount, memo)),
    }
}

/// The NFT numbers differ between the model and a chain that has other
/// NFTs, and nothing else may.
fn without_nft(event: Event) -> Event {
    match event {
        Event::TokenCreated { token, precision, max_issued, .. } => {
            Event::TokenCreated { token, precision, max_issued, nft: 0 }
        }
        other => other,
    }
}

/// The events the chain emitted since the last call are the model's: the
/// same events, in the same order, to the same readers, of the same kind.
fn assert_same_events(chain: &Chain, model: &mut MemLedger, at: usize) {
    chain.finish_block();
    let emitted: Vec<(Audience, Event)> = chain
        .take_events()
        .into_iter()
        .filter(|e| e.service == Wrapper::SERVICE)
        .map(|e| {
            let (audience, body) = events::unpack(&e.event).expect("a packed event");
            let (service, event) = events::unpack_body(body).expect("one of this service's events");
            assert_eq!(service, Wrapper::SERVICE.value);
            assert_eq!(e.kind, event.kind() as u32, "{event:?}");
            (audience, without_nft(event))
        })
        .collect();
    let expected: Vec<(Audience, Event)> =
        model.take_events().into_iter().map(|(a, e)| (a, without_nft(e))).collect();
    assert_eq!(emitted.len(), expected.len(), "number of events at {at}");
    for (i, (got, want)) in emitted.iter().zip(&expected).enumerate() {
        assert_eq!(got, want, "event {i} at {at}");
    }
}

/// Every row the model has is on the chain with the same value, and the
/// chain has no row the model lacks.
fn assert_same_rows(chain: &Chain, model: &MemLedger, at: usize) {
    let s = &model.state;

    let tokens: Vec<_> = chain.open::<_, TokenTable>().get_index_pk().iter().collect();
    assert_eq!(tokens.len(), s.tokens.len(), "tokens at {at}");
    for row in tokens {
        let t = &s.tokens[&row.id];
        assert_eq!(
            (row.precision, row.flags, row.issued, row.burned, row.max_issued, row.policy.value, row.hooks),
            (t.precision, t.flags, t.issued, t.burned, t.max_issued, t.policy, t.hooks),
            "token {} at {at}",
            row.id
        );
    }

    let balances: Vec<_> = chain.open::<_, BalanceTable>().get_index_pk().iter().collect();
    assert_eq!(balances.len(), s.balances.len(), "balance rows at {at}");
    for row in balances {
        assert_eq!(s.balances.get(&(row.account.value, row.token)), Some(&row.amount), "at {at}");
    }

    let pending: Vec<_> = chain.open::<_, PendingTable>().get_index_pk().iter().collect();
    assert_eq!(pending.len(), s.pending.len(), "pending rows at {at}");
    for row in &pending {
        let key = (row.creditor.value, row.debitor.value, row.token);
        assert_eq!(s.pending.get(&key), Some(&row.amount), "at {at}");
    }
    // The second index has the same rows.
    assert_eq!(chain.open::<_, PendingTable>().get_index_by_debitor().iter().count(), pending.len());

    let user: Vec<_> = chain.open::<_, UserConfTable>().get_index_pk().iter().collect();
    assert_eq!(user.len(), s.user_flags.len(), "user settings at {at}");
    for row in user {
        assert_eq!(s.user_flags.get(&row.account.value), Some(&row.flags), "at {at}");
    }

    let bal: Vec<_> = chain.open::<_, BalConfTable>().get_index_pk().iter().collect();
    assert_eq!(bal.len(), s.bal_flags.len(), "token settings at {at}");
    for row in bal {
        assert_eq!(s.bal_flags.get(&(row.account.value, row.token)), Some(&row.flags), "at {at}");
    }

    let subs: Vec<_> = chain.open::<_, SubTable>().get_index_pk().iter().collect();
    assert_eq!(subs.len(), s.subs.len(), "sub-accounts at {at}");
    for row in subs {
        assert!(s.subs.contains(&(row.account.value, row.sub.clone())), "at {at}");
    }

    let sub_balances: Vec<_> = chain.open::<_, SubBalanceTable>().get_index_pk().iter().collect();
    assert_eq!(sub_balances.len(), s.sub_balances.len(), "sub-account balances at {at}");
    for row in sub_balances {
        let key = (row.account.value, row.sub.clone(), row.token);
        assert_eq!(s.sub_balances.get(&key), Some(&row.amount), "at {at}");
    }

    let settings = chain.open::<_, SettingsTable>().get_index_pk().get(&()).unwrap();
    assert_eq!((settings.last_token, settings.sys_token), (s.config.last_token, s.config.sys_token));
}

#[psibase::test_case(packages("Tokens2"))]
fn the_chain_agrees_with_the_model(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let users = [account!("alice"), account!("bob"), account!("carol"), account!("dave")];
    let fee = account!("fee");
    let treasury = account!("treasury");
    for account in users.into_iter().chain([fee, treasury]) {
        chain.new_account(account)?;
    }
    let nobody = account!("nobody").value;
    let cast = Cast {
        users: users.map(|a| a.value),
        service: Wrapper::SERVICE.value,
        // A policy has to be a service that answers; none is installed
        // here, so only "none" and an account that does not exist.
        policies: [0, nobody, nobody, nobody, nobody],
        fee: fee.value,
        treasury: treasury.value,
        nobody,
    };

    let mut model = MemLedger::default();
    model.accounts.extend(cast.users);
    model.accounts.extend([cast.service, cast.fee, cast.treasury]);

    // Whatever setting the chain up emitted is not this test's.
    chain.finish_block();
    chain.take_events();

    let mut r = Rng(0x2545_F491_4F6C_DD1D);
    let mut tokens: Vec<Tid> = Vec::new();
    let mut agreed_ok = 0;
    for step in 0..800 {
        let (sender, action) = if tokens.len() < 3 {
            let owner = cast.users[tokens.len() % 2];
            if step % 2 == 0 || tokens.is_empty() {
                (owner, Action::Create { precision: 4, max_issued: 1_000_000 })
            } else {
                (owner, Action::Mint { token: *tokens.last().unwrap(), amount: 500, memo: String::new() })
            }
        } else {
            match (r.below(4) != 0).then(|| likely_action(&mut r, &cast, &model)).flatten() {
                Some(chosen) => chosen,
                None => random_action(&mut r, &cast, &tokens),
            }
        };

        let expected = model.push(sender, &action);
        let actual = push(&chain, sender, &action);
        match (&expected, &actual) {
            (Ok(a), Ok(b)) => {
                assert_eq!(a, b, "step {step}: {action:?}");
                agreed_ok += 1;
            }
            (Err(error), Err(text)) => {
                assert!(text.contains(error.message()), "step {step}: {action:?}: {text}");
            }
            _ => panic!("step {step}: {action:?} by {sender}: model {expected:?}, chain {actual:?}"),
        }
        if let Ok(Some(id)) = actual {
            // The creator accepts the NFT that makes it the owner; the
            // model hands it over at once.
            let nft_id = Wrapper::push(&chain).getToken(id).get()?.unwrap().nft;
            if sender != cast.service {
                own(&chain, n(sender), nft_id)?;
            }
            assert_eq!(model.nft_owner(model.token(id).unwrap().nft), Some(sender));
            if tokens.len() < 6 {
                tokens.push(id);
            }
        }
        if step % 50 == 49 {
            assert_same_rows(&chain, &model, step);
            assert_same_events(&chain, &mut model, step);
        }
    }
    assert_same_rows(&chain, &model, 800);
    assert_same_events(&chain, &mut model, 800);
    assert!(agreed_ok > 300, "only {agreed_ok} actions succeeded");
    Ok(())
}

#[psibase::test_case(packages("Tokens2"))]
fn reads_for_other_services(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let alice = account!("alice");
    let bob = account!("bob");
    chain.new_account(alice)?;
    chain.new_account(bob)?;
    let a = Wrapper::push_from(&chain, alice);
    let token = a.create(2, 1000).get()?;
    let nft_id = Wrapper::push(&chain).getToken(token).get()?.unwrap().nft;
    own(&chain, alice, nft_id)?;
    a.mint(token, 100, "".into()).get()?;
    a.credit(token, bob, 30, "rent".into()).get()?;
    a.toSub(token, "save".into(), 20).get()?;
    let read = Wrapper::push(&chain);
    assert_eq!(read.getBalance(token, alice).get()?, 50);
    assert_eq!(read.getBalance(token, bob).get()?, 0);
    assert_eq!(read.getPending(token, alice, bob).get()?, 30);
    assert_eq!(read.getSubBal(token, alice, "save".into()).get()?, 20);
    assert_eq!(read.getSysToken().get()?, 0);
    assert!(read.getToken(99).get()?.is_none());
    Ok(())
}
