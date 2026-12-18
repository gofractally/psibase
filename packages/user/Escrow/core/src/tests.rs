//! The escrow over THE REAL TOKEN RULE: `tokens-core`'s in-memory
//! ledger runs every transfer, offer and acceptance these tests make.

use crate::envelope::{self, Envelope};
use crate::*;
use std::collections::{BTreeMap, BTreeSet};
use tokens_core::actions::Action as T;
use tokens_core::model::MemLedger;
use tokens_core::{proxy, terms};

const EC: Account = 50;
const ISSUER: Account = 10;
const M: Account = 11; // the buyer
const N: Account = 12; // the seller
const EA: Account = 13; // the agent
const X: Account = 14; // a stranger
const TOKENS: Account = tokens_core::model::SERVICE;

struct World {
    l: MemLedger,
    tickets: BTreeMap<u64, Ticket>,
    index: BTreeSet<(Account, u64)>,
    /// The display index by creator and seed, as the service writes it.
    by_seed: BTreeSet<(Account, u32, u64)>,
    /// The escrow's count of the tickets it ever opened.
    count: u64,
    agents: BTreeMap<Account, String>,
    events: Vec<Event>,
}

impl Chain for World {
    fn escrow(&self) -> Account {
        EC
    }
    fn now(&self) -> u32 {
        self.l.time
    }
    fn count(&self) -> u64 {
        self.count
    }
    fn set_count(&mut self, count: u64) {
        self.count = count;
    }
    fn ticket(&self, id: u64) -> Option<Ticket> {
        self.tickets.get(&id).cloned()
    }
    fn put_ticket(&mut self, t: &Ticket, opened: bool) {
        assert_eq!(opened, !self.tickets.contains_key(&t.id));
        self.tickets.insert(t.id, t.clone());
        if opened {
            self.index.extend(t.parties().map(|a| (a, t.id)));
            self.by_seed.insert((t.buyer, t.seed, t.id));
        }
    }
    fn remove_ticket(&mut self, t: &Ticket) {
        assert!(self.tickets.remove(&t.id).is_some());
        for a in t.parties() {
            self.index.remove(&(a, t.id));
        }
        assert!(self.by_seed.remove(&(t.buyer, t.seed, t.id)));
    }
    fn is_agent(&self, account: Account) -> bool {
        self.agents.contains_key(&account)
    }
    fn set_agent(&mut self, account: Account, description: Option<&str>) {
        match description {
            Some(d) => self.agents.insert(account, d.to_string()),
            None => self.agents.remove(&account),
        };
    }
    fn emit(&mut self, event: Event) {
        self.events.push(event);
    }
    fn token_live(&mut self, token: Tid) -> bool {
        use tokens_core::ledger::Ledger;
        self.l.token(token).is_some_and(|t| t.cancelled == 0)
    }
    fn accept(&mut self, token: Tid) -> Result<()> {
        self.l
            .push(EC, &T::Accept { token })
            .map(drop)
            .map_err(Error::Token)
    }
    fn look(&mut self, token: Tid, addr: &Addr) -> Result<Look> {
        use tokens_core::ledger::Ledger;
        let amount = self.l.read(EC, token, addr).map_err(Error::Token)?;
        let row = self.l.row(token, addr);
        Ok(Look {
            amount,
            terms: row.map_or(0, |r| r.terms),
            exists: row.is_some(),
        })
    }
    fn transfer(
        &mut self,
        token: Tid,
        from: &Addr,
        to: &Addr,
        amount: Amount,
        memo: &str,
        data: &[u8],
        terms: u8,
    ) -> Result<()> {
        let action = T::Transfer {
            token,
            from: *from,
            to: *to,
            amount,
            memo: memo.into(),
            data: data.to_vec(),
            flags: 0,
            terms,
        };
        self.l.push(EC, &action).map(drop).map_err(Error::Token)
    }
}

impl World {
    /// Runs an escrow action; on a refusal NOTHING is kept, as on chain.
    fn act(&mut self, sender: Account, action: Action) -> Result<()> {
        self.run(sender, action).map(drop)
    }
    fn run(&mut self, sender: Account, action: Action) -> Result<Option<u64>> {
        let before = (
            self.l.clone(),
            self.tickets.clone(),
            self.index.clone(),
            self.agents.clone(),
            self.events.len(),
            self.by_seed.clone(),
            self.count,
        );
        let done = execute(self, sender, &action);
        if done.is_err() {
            (self.l, self.tickets, self.index, self.agents) =
                (before.0, before.1, before.2, before.3);
            self.events.truncate(before.4);
            (self.by_seed, self.count) = (before.5, before.6);
        }
        done
    }
    /// The open tickets `creator` opened under `seed`, oldest first: how
    /// an opener that has no answer to read finds its ticket.
    fn mine(&self, creator: Account, seed: u32) -> Vec<u64> {
        self.by_seed
            .range((creator, seed, 0)..=(creator, seed, u64::MAX))
            .map(|(_, _, id)| *id)
            .collect()
    }
    fn at(&self, token: Tid, addr: &Addr) -> Amount {
        self.l.at(token, addr)
    }
    fn held(&self, token: Tid, id: u64) -> Amount {
        self.at(token, &Addr::tagged(EC, N, KIND_HELD, id))
    }
    fn paid(&self, token: Tid, party: Account, id: u64) -> Amount {
        self.at(token, &Addr::tagged(EC, party, KIND_RELEASED, id))
    }
    /// The buyer sets `amount` aside for the escrow, in its own namespace, under a seed.
    fn fund(
        &mut self,
        token: Tid,
        seed: u64,
        amount: Amount,
    ) -> tokens_core::Result<tokens_core::actions::Done> {
        let to = funding(M, EC, seed as u32);
        self.l.push(
            M,
            &T::Transfer {
                token,
                from: Addr::own(M),
                to,
                amount,
                memo: "set aside".into(),
                data: vec![],
                flags: 0,
                terms: 0,
            },
        )
    }
    fn open(&mut self, token: Tid, seed: u64, amount: Amount, term: u32) -> Result<u64> {
        let open = Action::Open {
            seed: seed as u32,
            agent: EA,
            seller: N,
            token,
            amount,
            term,
            memo: "a bicycle".into(),
            data: vec![],
        };
        self.run(M, open).map(|id| id.unwrap())
    }
    /// The buyer's two actions of an opening; the ticket's id.
    fn deal(&mut self, token: Tid, seed: u64, amount: Amount, term: u32) -> u64 {
        self.fund(token, seed, amount).unwrap();
        self.open(token, seed, amount, term).unwrap()
    }
    /// A party takes what was released to it into its own balance.
    fn collect(&mut self, party: Account, token: Tid, id: u64) -> Amount {
        let from = Addr::tagged(EC, party, KIND_RELEASED, id);
        let amount = self.at(token, &from);
        let _ = self.l.push(party, &T::Accept { token });
        if amount > 0 {
            self.l
                .push(
                    party,
                    &T::Transfer {
                        token,
                        from,
                        to: Addr::own(party),
                        amount,
                        memo: String::new(),
                        data: vec![],
                        flags: 0,
                        terms: 0,
                    },
                )
                .unwrap();
        }
        amount
    }
    /// The transfers the token ledger recorded since `from`, as (by,
    /// from, to, amount, memo, data).
    fn transfers(&self) -> Vec<(Account, Addr, Addr, Amount, String, Vec<u8>)> {
        use tokens_core::events::Event as E;
        let mut out = Vec::new();
        for (_, e) in &self.l.events {
            if let E::Transferred {
                from,
                to,
                amount,
                memo,
                data,
                by,
                ..
            } = e
            {
                out.push((*by, *from, *to, *amount, memo.clone(), data.clone()));
            }
        }
        out
    }
    fn steps(&self) -> Vec<(Envelope, Amount, String)> {
        self.transfers()
            .into_iter()
            .filter_map(|(by, from, to, amount, memo, data)| {
                envelope::step_of(EC, by, &from, &to, &data).map(|e| (e, amount, memo))
            })
            .collect()
    }
}

fn s(text: &str) -> String {
    text.to_string()
}

fn world() -> (World, Tid) {
    let mut l = MemLedger::default();
    l.accounts.extend([TOKENS, EC, ISSUER, M, N, EA, X]);
    l.valid_data = |data| psio::pjson::lazy::validate(data).is_ok();
    let token = l
        .push(
            ISSUER,
            &T::Create {
                precision: 2,
                max_issued: 1_000_000,
                flags: 0,
                may_proxy: 0,
            },
        )
        .unwrap()
        .token()
        .unwrap();
    l.push(
        ISSUER,
        &T::Mint {
            token,
            amount: 100_000,
            memo: s(""),
        },
    )
    .unwrap();
    for a in [M, X] {
        l.push(a, &T::Accept { token }).unwrap();
        l.push(
            a,
            &T::SetState {
                token,
                state: tokens_core::State::Accept,
            },
        )
        .unwrap();
        l.push(
            ISSUER,
            &T::Transfer {
                token,
                from: Addr::own(ISSUER),
                to: Addr::own(a),
                amount: 10_000,
                memo: s(""),
                data: vec![],
                flags: 0,
                terms: 0,
            },
        )
        .unwrap();
    }
    let mut w = World {
        l,
        tickets: BTreeMap::new(),
        index: BTreeSet::new(),
        by_seed: BTreeSet::new(),
        count: 0,
        agents: BTreeMap::new(),
        events: vec![],
    };
    w.act(
        EA,
        Action::Register {
            description: s("fair and slow"),
        },
    )
    .unwrap();
    (w, token)
}

fn none() -> (String, Vec<u8>) {
    (String::new(), Vec::new())
}

fn release(id: u64, amount: Amount) -> Action {
    Action::Release {
        ticket: id,
        amount,
        memo: s("thanks"),
        data: vec![7],
    }
}
fn refund(id: u64, amount: Amount) -> Action {
    Action::Refund {
        ticket: id,
        amount,
        memo: s("sorry"),
        data: vec![],
    }
}
fn dispute(id: u64) -> Action {
    Action::Dispute {
        ticket: id,
        memo: s("it never came"),
        data: vec![],
    }
}
fn resolve(id: u64, a: Amount, b: Amount) -> Action {
    Action::Resolve {
        ticket: id,
        to_seller: a,
        to_buyer: b,
        memo: s("half each"),
        data: vec![],
    }
}
fn propose(id: u64, a: Amount, b: Amount) -> Action {
    Action::Propose {
        ticket: id,
        to_seller: a,
        to_buyer: b,
        memo: s("how about"),
        data: vec![],
    }
}
fn accept(id: u64, a: Amount, b: Amount) -> Action {
    Action::Accept {
        ticket: id,
        to_seller: a,
        to_buyer: b,
        memo: s("ok"),
        data: vec![],
    }
}
fn claim(id: u64) -> Action {
    let (memo, data) = none();
    Action::Claim {
        ticket: id,
        memo,
        data,
    }
}
fn reclaim(id: u64) -> Action {
    Action::Reclaim {
        ticket: id,
        memo: s("never collected"),
        data: vec![],
    }
}
fn withdraw(id: u64) -> Action {
    let (memo, data) = none();
    Action::Withdraw {
        ticket: id,
        memo,
        data,
    }
}

const TERM: u32 = DEFAULT_EXPIRY;

/// Nothing of a ticket is left in the escrow's state, nothing is held,
/// and every unit that was funded is in a RELEASED row or was collected.
fn gone(w: &World, token: Tid, id: u64) {
    assert!(
        !w.tickets.contains_key(&id)
            && !w.index.iter().any(|(_, t)| *t == id)
            && !w.by_seed.iter().any(|(_, _, t)| *t == id),
        "a finished ticket leaves nothing"
    );
    assert_eq!(w.held(token, id), 0);
    assert_eq!(
        w.l.own(EC, token),
        0,
        "the escrow's own balance never holds anything"
    );
    w.l.check(token);
}

// ---- the mapping ----

#[test]
fn opening_pulls_the_amount_from_the_buyers_own_row_into_a_row_only_the_escrow_withdraws() {
    let (mut w, token) = world();
    use tokens_core::ledger::Ledger;
    // The first ticket's number: an opening that is refused takes none.
    let id = 1;
    let funding = funding(M, EC, 1);
    let held = Addr::tagged(EC, N, KIND_HELD, id);
    // REVERSIBLE until the escrow pulls: the buyer takes it back.
    w.fund(token, 1, 1000).unwrap();
    assert_eq!(w.l.row(token, &funding).unwrap().terms, terms::DEFAULT);
    let back = T::Transfer {
        token,
        from: funding,
        to: Addr::own(M),
        amount: 1000,
        memo: s(""),
        data: vec![],
        flags: 0,
        terms: 0,
    };
    w.l.push(M, &back).unwrap();
    assert_eq!(
        w.open(token, 1, 1000, 0),
        Err(Error::Token(tokens_core::Error::Insufficient))
    );
    assert!(
        w.tickets.is_empty() && w.l.row(token, &held).is_none(),
        "a failed opening leaves nothing"
    );
    // Funded with more than the deal: the escrow takes the amount, the rest stays the buyer's.
    w.fund(token, 1, 1200).unwrap();
    assert_eq!(
        w.open(token, 1, 1201, 0),
        Err(Error::Token(tokens_core::Error::Insufficient))
    );
    assert_eq!(w.open(token, 1, 0, 0), Err(Error::ZeroAmount));
    assert_eq!(w.open(token, 1, 1000, 0), Ok(id));
    assert_eq!((w.at(token, &funding), w.at(token, &held)), (200, 1000));
    let row = w.l.row(token, &held).unwrap();
    assert_eq!(
        (row.terms, row.orders),
        (terms::TRUSTEE_WITHDRAWS, 0),
        "only the trustee withdraws; no standing order is left"
    );
    assert!(
        w.l.row(token, &Addr::own(EC)).is_some(),
        "the escrow accepted the token"
    );
    w.l.push(
        M,
        &T::Transfer {
            token,
            from: funding,
            to: Addr::own(M),
            amount: 200,
            memo: s(""),
            data: vec![],
            flags: 0,
            terms: 0,
        },
    )
    .unwrap();
    // Nobody but the escrow takes from HELD.
    w.l.push(N, &T::Accept { token }).unwrap();
    for who in [N, M, X, EA] {
        let take = T::Transfer {
            token,
            from: held,
            to: Addr::own(who),
            amount: 1,
            memo: s(""),
            data: vec![],
            flags: 0,
            terms: 0,
        };
        assert!(w.l.push(who, &take).is_err(), "{who}");
    }
    // THERE IS NO OFFER: nobody opens a row in the escrow's namespace, and a stranger cannot deposit into one.
    assert_eq!(w.l.offer(EC, token, KIND_HELD), None);
    assert_eq!(w.l.offer(EC, token, KIND_RELEASED), None);
    let put = |who: Account, to: Addr| T::Transfer {
        token,
        from: Addr::own(who),
        to,
        amount: 1,
        memo: s(""),
        data: vec![],
        flags: 0,
        terms: 0,
    };
    for to in [
        held,
        Addr::tagged(EC, N, KIND_HELD, 77),
        Addr::tagged(EC, X, KIND_HELD, 77),
        Addr::tagged(EC, X, KIND_RELEASED, id),
    ] {
        assert!(w.l.push(X, &put(X, to)).is_err(), "{to:?}");
    }
    assert!(
        w.l.push(M, &put(M, held)).is_err(),
        "the buyer is no party of HELD either"
    );
    // (The seller, its beneficiary, can add to its own HELD row: it is split like the rest.)
    w.l.check(token);
}

#[test]
fn opening_checks_the_agent_the_parties_the_term_and_the_token_and_makes_the_id() {
    let (mut w, token) = world();
    let open = |agent, seller, seed: u32, term| Action::Open {
        seed,
        agent,
        seller,
        token,
        amount: 10,
        term,
        memo: s(""),
        data: vec![],
    };
    assert_eq!(w.act(M, open(X, N, 1, 0)), Err(Error::NotAgent));
    assert_eq!(w.act(M, open(EA, M, 1, 0)), Err(Error::SameParty));
    assert_eq!(w.act(M, open(M, N, 1, 0)), Err(Error::SameParty));
    assert_eq!(w.act(M, open(EA, EA, 1, 0)), Err(Error::SameParty));
    assert_eq!(
        w.act(M, open(EA, N, 1, MAX_EXPIRY + 1)),
        Err(Error::BadExpiry)
    );
    assert_eq!(
        w.act(
            M,
            Action::Open {
                seed: 1,
                agent: EA,
                seller: N,
                token: 99,
                amount: 10,
                term: 0,
                memo: s(""),
                data: vec![]
            }
        ),
        Err(Error::Token(tokens_core::Error::TokenNotFound))
    );
    let id = w.deal(token, 1, 10, 0);
    let t = w.tickets[&id].clone();
    assert_eq!(
        (
            t.buyer,
            t.seller,
            t.agent,
            t.expires,
            t.window,
            t.released_at
        ),
        (M, N, EA, w.l.time + DEFAULT_EXPIRY, DEFAULT_EXPIRY, 0)
    );
    assert_eq!(w.index.len(), 3);

    // THE NUMBER is the escrow's count, and what the opening answers;
    // who created the ticket and under what seed are its members.
    assert_eq!((id, w.count), (1, 1));
    assert_eq!((t.id, t.buyer, t.seed), (id, M, 1));
    assert_eq!(w.mine(M, 1), vec![id]);
    // The same creator, the same second, the same seed: another ticket
    // (no opening is refused for its number), paid out of the same
    // funding address if the buyer funded it again.
    assert_eq!(
        w.act(M, open(EA, N, 1, 0)),
        Err(Error::Token(tokens_core::Error::Insufficient)),
        "the first opening took what was set aside under seed 1"
    );
    assert_eq!(w.count, 1, "a refused opening takes no number");
    w.fund(token, 1, 10).unwrap();
    let again = w.run(M, open(EA, N, 1, 0)).unwrap().unwrap();
    assert_eq!(w.at(token, &funding(M, EC, 1)), 0);
    assert_eq!(w.mine(M, 1), vec![id, again]);
    // Another seed in the same second, and the same seed a second later, are other tickets.
    w.fund(token, 2, 10).unwrap();
    let second = w.run(M, open(EA, N, 2, 0)).unwrap().unwrap();
    w.l.time += 1;
    w.fund(token, 1, 10).unwrap();
    let later = w.run(M, open(EA, N, 1, 0)).unwrap().unwrap();
    assert_eq!((again, second, later), (2, 3, 4));
    // Nobody opens a deal out of another buyer's funding: the escrow pulls from the SENDER's own row.
    w.fund(token, 7, 10).unwrap();
    assert_eq!(
        w.act(X, open(EA, N, 7, 0)),
        Err(Error::Token(tokens_core::Error::Insufficient))
    );
    assert_eq!(w.at(token, &funding(M, EC, 7)), 10);
    // Seed 0 is the funding address with no tag.
    w.l.push(
        M,
        &T::Transfer {
            token,
            from: Addr::own(M),
            to: Addr::escrow(M, EC, KIND_FUNDING),
            amount: 10,
            memo: s(""),
            data: vec![],
            flags: 0,
            terms: 0,
        },
    )
    .unwrap();
    w.act(M, open(EA, N, 0, 0)).unwrap();
    // An agent that unregisters takes no new ticket.
    w.act(EA, Action::Unregister).unwrap();
    assert_eq!(w.act(M, open(EA, N, 3, 0)), Err(Error::NotAgent));
}

#[test]
fn a_released_row_is_the_partys_to_collect_even_before_it_accepted_the_token() {
    let (mut w, token) = world();
    use tokens_core::ledger::Ledger;
    assert!(
        w.l.row(token, &Addr::own(N)).is_none(),
        "the seller has not accepted the token"
    );
    let id = w.deal(token, 1, 1000, 0);
    w.act(M, release(id, 400)).unwrap();
    let released = Addr::tagged(EC, N, KIND_RELEASED, id);
    assert_eq!(
        w.l.row(token, &released).unwrap().terms,
        terms::DEFAULT,
        "either the seller or the escrow can withdraw"
    );
    assert_eq!((w.held(token, id), w.paid(token, N, id)), (600, 400));
    let collect = T::Transfer {
        token,
        from: released,
        to: Addr::own(N),
        amount: 400,
        memo: s(""),
        data: vec![],
        flags: 0,
        terms: 0,
    };
    assert_eq!(w.l.push(N, &collect), Err(tokens_core::Error::NotAccepted));
    for who in [M, X, EA] {
        assert!(w
            .l
            .push(
                who,
                &T::Transfer {
                    token,
                    from: released,
                    to: Addr::own(who),
                    amount: 1,
                    memo: s(""),
                    data: vec![],
                    flags: 0,
                    terms: 0
                }
            )
            .is_err());
    }
    assert_eq!(w.collect(N, token, id), 400);
    assert_eq!(w.l.own(N, token), 400);
    // One whose balance REJECTS the token is still paid.
    w.l.push(
        N,
        &T::SetState {
            token,
            state: tokens_core::State::Reject,
        },
    )
    .unwrap();
    w.act(M, release(id, 0)).unwrap();
    assert_eq!(w.paid(token, N, id), 600);
}

// ---- every step, and every refusal ----

#[test]
fn release_by_the_buyer_only_in_part_or_whole_and_the_ticket_is_complete_when_collected() {
    let (mut w, token) = world();
    let id = w.deal(token, 1, 1000, 0);
    for who in [N, EA, X, EC] {
        assert_eq!(w.act(who, release(id, 1)), Err(Error::NotBuyer), "{who}");
    }
    assert_eq!(w.act(M, release(id, 1001)), Err(Error::MoreThanHeld));
    assert_eq!(w.act(M, release(id + 1, 1)), Err(Error::NoTicket));
    w.act(M, release(id, 300)).unwrap();
    w.act(M, release(id, 300)).unwrap();
    assert_eq!((w.held(token, id), w.paid(token, N, id)), (400, 600));
    w.act(M, release(id, 400)).unwrap();
    assert_eq!(
        (w.held(token, id), w.paid(token, N, id)),
        (0, 1000),
        "partial releases sum to the whole"
    );
    assert_eq!(w.act(M, release(id, 0)), Err(Error::NothingHeld));
    // Not complete until the seller collects.
    assert!(w.tickets.contains_key(&id));
    assert_eq!(
        w.act(X, Action::Finish { ticket: id }),
        Err(Error::NotFinished)
    );
    assert_eq!(w.collect(N, token, id), 1000);
    w.act(X, Action::Finish { ticket: id }).unwrap();
    gone(&w, token, id);
    assert_eq!(w.l.own(N, token), 1000);
    assert_eq!(
        w.act(X, Action::Finish { ticket: id }),
        Err(Error::NoTicket)
    );
}

#[test]
fn refund_by_the_seller_only_in_part_or_whole() {
    let (mut w, token) = world();
    let id = w.deal(token, 1, 1000, 0);
    for who in [M, EA, X] {
        assert_eq!(w.act(who, refund(id, 1)), Err(Error::NotSeller), "{who}");
    }
    w.act(N, refund(id, 250)).unwrap();
    assert_eq!((w.held(token, id), w.paid(token, M, id)), (750, 250));
    assert_eq!(
        w.act(X, Action::Finish { ticket: id }),
        Err(Error::NotFinished)
    );
    // The whole refund closes the ticket at once: the seller has nothing to collect.
    w.act(N, refund(id, 0)).unwrap();
    gone(&w, token, id);
    assert_eq!(w.paid(token, M, id), 1000);
    assert_eq!(w.collect(M, token, id), 1000);
}

#[test]
fn the_agent_moves_funds_only_by_resolving_a_disputed_ticket() {
    let (mut w, token) = world();
    let id = w.deal(token, 1, 1000, 0);
    assert_eq!(w.act(EA, resolve(id, 500, 500)), Err(Error::NotDisputed));
    assert_eq!(w.act(EA, release(id, 0)), Err(Error::NotBuyer));
    assert_eq!(w.act(EA, refund(id, 0)), Err(Error::NotSeller));
    assert_eq!(w.act(EA, claim(id)), Err(Error::NotSeller));
    assert_eq!(w.act(EA, reclaim(id)), Err(Error::NotBuyer));
    assert_eq!(w.act(EA, dispute(id)), Err(Error::NotParty));
    assert_eq!(w.act(EA, propose(id, 1, 999)), Err(Error::NotParty));
    assert_eq!(w.act(X, dispute(id)), Err(Error::NotParty));
    w.act(N, dispute(id)).unwrap();
    assert_eq!(w.act(M, dispute(id)), Err(Error::Disputed));
    for who in [M, N, X] {
        assert_eq!(
            w.act(who, resolve(id, 500, 500)),
            Err(Error::NotTheAgent),
            "{who}"
        );
    }
    assert_eq!(w.act(EA, resolve(id, 500, 499)), Err(Error::PartsDiffer));
    assert_eq!(w.act(EA, resolve(id, 500, 501)), Err(Error::PartsDiffer));
    assert_eq!(
        w.act(EA, resolve(id, u64::MAX, 1001)),
        Err(Error::PartsDiffer)
    );
    w.act(EA, resolve(id, 700, 300)).unwrap();
    assert_eq!(
        (
            w.held(token, id),
            w.paid(token, N, id),
            w.paid(token, M, id)
        ),
        (0, 700, 300)
    );
    assert_eq!(w.act(EA, resolve(id, 0, 0)), Err(Error::NothingHeld));
    w.collect(N, token, id);
    w.act(EA, Action::Finish { ticket: id }).unwrap();
    gone(&w, token, id);
    // All to the buyer closes at once; all to the seller waits for the seller.
    let id = w.deal(token, 2, 1000, 0);
    w.act(M, dispute(id)).unwrap();
    w.act(EA, resolve(id, 0, 1000)).unwrap();
    gone(&w, token, id);
    let id = w.deal(token, 3, 1000, 0);
    w.act(M, dispute(id)).unwrap();
    w.act(EA, resolve(id, 1000, 0)).unwrap();
    assert!(w.tickets.contains_key(&id) && w.paid(token, N, id) == 1000);
}

#[test]
fn the_seller_claims_after_the_expiry_unless_a_dispute_was_filed_before_it() {
    let (mut w, token) = world();
    let id = w.deal(token, 1, 1000, 60);
    assert_eq!(w.act(N, claim(id)), Err(Error::NotExpired));
    w.l.time += 59;
    assert_eq!(w.act(N, claim(id)), Err(Error::NotExpired));
    w.l.time += 1;
    for who in [M, EA, X] {
        assert_eq!(w.act(who, claim(id)), Err(Error::NotSeller), "{who}");
    }
    assert_eq!(
        w.act(M, dispute(id)),
        Err(Error::Expired),
        "after the expiry the buyer can no longer dispute"
    );
    w.act(N, claim(id)).unwrap();
    assert_eq!((w.held(token, id), w.paid(token, N, id)), (0, 1000));

    // A dispute filed before the expiry stops the claim, for good.
    let id = w.deal(token, 2, 1000, 60);
    w.l.time += 59;
    w.act(M, dispute(id)).unwrap();
    w.l.time += 1000;
    assert_eq!(w.act(N, claim(id)), Err(Error::Disputed));
    w.act(EA, resolve(id, 0, 1000)).unwrap();
    gone(&w, token, id);

    // The seller's own dispute, even after the expiry, stops its claim too.
    let id = w.deal(token, 3, 10, 60);
    w.l.time += 100;
    w.act(N, dispute(id)).unwrap();
    assert_eq!(w.act(N, claim(id)), Err(Error::Disputed));
    // A claim takes what is STILL held after partial steps.
    let id = w.deal(token, 4, 1000, 60);
    w.act(M, release(id, 100)).unwrap();
    w.act(N, refund(id, 200)).unwrap();
    w.l.time += 60;
    w.act(N, claim(id)).unwrap();
    assert_eq!(
        (
            w.paid(token, N, id),
            w.paid(token, M, id),
            w.held(token, id)
        ),
        (800, 200, 0)
    );
}

#[test]
fn a_settlement_is_proposed_by_one_party_and_accepted_by_the_other() {
    let (mut w, token) = world();
    let id = w.deal(token, 1, 1000, 0);
    assert_eq!(w.act(M, accept(id, 1, 999)), Err(Error::NoProposal));
    assert_eq!(w.act(M, withdraw(id)), Err(Error::NoProposal));
    w.act(M, propose(id, 600, 400)).unwrap();
    assert_eq!(w.act(M, accept(id, 600, 400)), Err(Error::OwnProposal));
    assert_eq!(w.act(EA, accept(id, 600, 400)), Err(Error::NotParty));
    assert_eq!(w.act(X, accept(id, 600, 400)), Err(Error::NotParty));
    assert_eq!(w.act(N, withdraw(id)), Err(Error::NotProposer));
    assert_eq!(
        w.act(N, accept(id, 700, 300)),
        Err(Error::ProposalDiffers),
        "a party accepts what it was shown"
    );
    w.act(N, propose(id, 900, 100)).unwrap();
    assert_eq!(w.act(N, accept(id, 900, 100)), Err(Error::OwnProposal));
    w.act(N, withdraw(id)).unwrap();
    assert_eq!(w.act(M, accept(id, 900, 100)), Err(Error::NoProposal));
    w.act(N, propose(id, 900, 200)).unwrap();
    assert_eq!(w.act(M, accept(id, 900, 200)), Err(Error::PartsDiffer));
    w.act(N, propose(id, 800, 200)).unwrap();
    // A partial release after the proposal: it no longer adds up.
    w.act(M, release(id, 100)).unwrap();
    assert_eq!(w.act(M, accept(id, 800, 200)), Err(Error::PartsDiffer));
    w.act(N, propose(id, 700, 200)).unwrap();
    w.act(M, accept(id, 700, 200)).unwrap();
    assert_eq!(
        (
            w.held(token, id),
            w.paid(token, N, id),
            w.paid(token, M, id)
        ),
        (0, 800, 200)
    );
    assert_eq!(
        w.tickets[&id].proposer, 0,
        "an accepted proposal is used up"
    );
    // A dispute keeps a pending proposal; settling is possible while disputed.
    let id = w.deal(token, 2, 100, 0);
    w.act(M, propose(id, 60, 40)).unwrap();
    w.act(N, dispute(id)).unwrap();
    let t = &w.tickets[&id];
    assert!(t.disputed && (t.proposer, t.to_seller, t.to_buyer) == (M, 60, 40));
    w.act(M, release(id, 10)).unwrap();
    w.act(N, refund(id, 10)).unwrap();
    w.act(M, propose(id, 0, 80)).unwrap();
    w.act(N, accept(id, 0, 80)).unwrap();
    assert!(
        w.tickets.contains_key(&id),
        "the seller still has 10 to collect"
    );
    assert_eq!((w.paid(token, N, id), w.paid(token, M, id)), (10, 90));
}

// ---- the claim deadline: the one withdrawal the escrow makes from a RELEASED row ----

#[test]
fn the_buyer_takes_back_what_the_seller_did_not_collect_in_time_and_only_then() {
    let (mut w, token) = world();
    let id = w.deal(token, 1, 1000, 100);
    assert_eq!(w.act(M, reclaim(id)), Err(Error::NothingReleased));
    w.act(M, release(id, 300)).unwrap();
    w.l.time += 60;
    // Each payment to the seller starts its time again.
    w.act(M, release(id, 100)).unwrap();
    w.l.time += 99;
    assert_eq!(w.act(M, reclaim(id)), Err(Error::NotYetReclaimable));
    w.l.time += 1;
    for who in [N, EA, X] {
        assert_eq!(w.act(who, reclaim(id)), Err(Error::NotBuyer), "{who}");
    }
    w.act(M, reclaim(id)).unwrap();
    assert_eq!(
        (
            w.held(token, id),
            w.paid(token, N, id),
            w.paid(token, M, id)
        ),
        (600, 0, 400)
    );
    assert!(w.tickets.contains_key(&id), "what is held is still held");
    assert_eq!(w.act(M, reclaim(id)), Err(Error::NothingReleased));
    // The seller that collected in time loses nothing.
    w.act(M, release(id, 0)).unwrap();
    assert_eq!(w.collect(N, token, id), 600);
    w.l.time += 1000;
    assert_eq!(w.act(M, reclaim(id)), Err(Error::NothingReleased));
    w.act(M, Action::Finish { ticket: id }).unwrap();
    gone(&w, token, id);
    // A reclaim that leaves nothing held closes the ticket.
    let id = w.deal(token, 2, 50, 100);
    w.act(M, release(id, 0)).unwrap();
    w.l.time += 100;
    w.act(M, reclaim(id)).unwrap();
    gone(&w, token, id);
    assert_eq!(w.paid(token, M, id), 50);
    // What was refunded or reclaimed to the buyer is never taken back: no action does.
    w.l.time += 100_000;
    assert_eq!(w.paid(token, M, id), 50);
}

#[test]
fn random_sequences_conserve_and_the_escrow_takes_released_funds_only_by_a_reclaim_after_the_deadline(
) {
    let mut seed = 0x9e3779b97f4a7c15u64;
    let mut next = move |n: u64| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed % n
    };
    let mut finished = 0;
    for round in 0..300 {
        let (mut w, token) = world();
        let funded = 1 + next(2000);
        let id = w.deal(token, round, funded, 100);
        let (mut collected_n, mut collected_m) = (0, 0);
        for _ in 0..50 {
            let Some(t) = w.tickets.get(&id).cloned() else {
                break;
            };
            let held = w.held(token, id);
            let who = [M, N, EA, X][next(4) as usize];
            let part = next(held + 2);
            let (before_n, before_m) = (w.paid(token, N, id), w.paid(token, M, id));
            let action = match next(13) {
                0 => release(id, part),
                1 => refund(id, part),
                2 => dispute(id),
                3 => resolve(id, part.min(held), held - part.min(held)),
                4 => propose(id, part.min(held), held - part.min(held)),
                5 => accept(id, t.to_seller, t.to_buyer),
                6 => withdraw(id),
                7 => claim(id),
                8 => reclaim(id),
                9 => Action::Finish { ticket: id },
                10 => {
                    w.l.time += 40;
                    continue;
                }
                11 => {
                    collected_n += w.collect(N, token, id);
                    continue;
                }
                _ => {
                    collected_m += w.collect(M, token, id);
                    continue;
                }
            };
            let reclaimable = matches!(action, Action::Reclaim { .. })
                && who == M
                && t.released_at != 0
                && w.l.time >= t.released_at + t.window;
            let done = w.act(who, action.clone());
            let (after_n, after_m) = (w.paid(token, N, id), w.paid(token, M, id));
            // THE PROPERTY: a RELEASED row only ever loses funds to the
            // escrow by the buyer's reclaim after the seller's deadline.
            if after_n < before_n {
                assert!(
                    reclaimable && done.is_ok(),
                    "{action:?} by {who} took released funds"
                );
                assert_eq!((after_n, after_m), (0, before_m + before_n));
            }
            assert!(
                after_m >= before_m,
                "{action:?} took the buyer's released funds"
            );
            assert_eq!(
                w.held(token, id) + after_n + after_m + collected_n + collected_m,
                funded,
                "conservation"
            );
            assert_eq!(w.l.own(EC, token), 0);
            w.l.check(token);
        }
        if !w.tickets.contains_key(&id) {
            finished += 1;
            gone(&w, token, id);
            assert_eq!(
                w.paid(token, N, id),
                0,
                "a finished ticket has nothing waiting for the seller"
            );
        }
    }
    assert!(finished > 30, "{finished}");
}

// ---- edges ----

#[test]
fn a_frozen_held_row_stops_every_movement_and_nothing_else() {
    let (mut w, token) = world();
    let id = w.deal(token, 1, 1000, 60);
    let held = Addr::tagged(EC, N, KIND_HELD, id);
    w.l.push(
        ISSUER,
        &T::Freeze {
            token,
            addr: held,
            frozen: true,
        },
    )
    .unwrap();
    let frozen = Err(Error::Token(tokens_core::Error::Frozen));
    assert_eq!(w.act(M, release(id, 1)), frozen);
    assert_eq!(w.act(N, refund(id, 0)), frozen);
    w.act(M, propose(id, 500, 500)).unwrap();
    assert_eq!(w.act(N, accept(id, 500, 500)), frozen);
    w.act(M, dispute(id)).unwrap();
    assert_eq!(w.act(EA, resolve(id, 1, 999)), frozen);
    assert_eq!(
        w.act(
            M,
            Action::Abandon {
                ticket: id,
                memo: s(""),
                data: vec![]
            }
        ),
        Err(Error::TokenLive)
    );
    let t = w.tickets[&id].clone();
    assert!(
        t.disputed && t.proposer == M,
        "a refused step keeps nothing; the others were kept"
    );
    w.l.push(
        ISSUER,
        &T::Freeze {
            token,
            addr: held,
            frozen: false,
        },
    )
    .unwrap();
    w.act(EA, resolve(id, 0, 1000)).unwrap();
    gone(&w, token, id);
}

#[test]
fn a_cancelled_token_leaves_only_abandoning_which_removes_the_ticket() {
    let (mut w, token) = world();
    let id = w.deal(token, 1, 1000, 60);
    let abandon = || Action::Abandon {
        ticket: id,
        memo: s("gone"),
        data: vec![],
    };
    assert_eq!(w.act(M, abandon()), Err(Error::TokenLive));
    w.l.push(ISSUER, &T::Cancel { token, days: 0 }).unwrap();
    assert_eq!(
        w.act(M, release(id, 0)),
        Err(Error::Token(tokens_core::Error::Cancelled))
    );
    assert_eq!(w.act(X, abandon()), Err(Error::NotParty));
    w.act(EA, abandon()).unwrap();
    assert!(w.tickets.is_empty() && w.index.is_empty());
    assert!(matches!(
        w.events.last(),
        Some(Event::Stepped {
            step: step::ABANDON,
            closed: true,
            ..
        })
    ));
}

#[test]
fn the_issuer_taking_the_funds_leaves_a_ticket_that_anyone_finishes() {
    let (mut w, token) = world();
    let id = w.deal(token, 1, 1000, 60);
    let held = Addr::tagged(EC, N, KIND_HELD, id);
    w.l.push(
        ISSUER,
        &T::Transfer {
            token,
            from: held,
            to: Addr::own(ISSUER),
            amount: 1000,
            memo: s(""),
            data: vec![],
            flags: 0,
            terms: 0,
        },
    )
    .unwrap();
    assert_eq!(w.act(M, release(id, 10)), Err(Error::NothingHeld));
    w.act(X, Action::Finish { ticket: id }).unwrap();
    assert!(w.tickets.is_empty());
}

#[test]
fn a_token_whose_issuer_takes_a_fee_out_of_every_address_funds_leave_still_adds_up() {
    let mut l = MemLedger::default();
    l.accounts.extend([TOKENS, EC, ISSUER, M, N, EA, X]);
    l.valid_data = |data| psio::pjson::lazy::validate(data).is_ok();
    let flags = tokens_core::token_flag::ISSUER_SEES_ALL;
    let token = l
        .push(
            ISSUER,
            &T::Create {
                precision: 2,
                max_issued: 1_000_000,
                flags,
                may_proxy: proxy::TRANSFER,
            },
        )
        .unwrap()
        .token()
        .unwrap();
    l.push(
        ISSUER,
        &T::Mint {
            token,
            amount: 100_000,
            memo: s(""),
        },
    )
    .unwrap();
    l.push(M, &T::Accept { token }).unwrap();
    l.push(
        M,
        &T::SetState {
            token,
            state: tokens_core::State::Accept,
        },
    )
    .unwrap();
    l.push(
        ISSUER,
        &T::Transfer {
            token,
            from: Addr::own(ISSUER),
            to: Addr::own(M),
            amount: 10_000,
            memo: s(""),
            data: vec![],
            flags: 0,
            terms: 0,
        },
    )
    .unwrap();
    l.issuer_services.insert(
        ISSUER,
        tokens_core::model::Handler::new(|l, token, ask| {
            if let tokens_core::ledger::Ask::Transfer { from, .. } = ask {
                let fee = T::BaseTransfer {
                    token,
                    from: *from,
                    to: Addr::own(ISSUER),
                    amount: 1,
                    memo: "fee".into(),
                    data: vec![],
                    flags: 0,
                    terms: 0,
                };
                l.reenter(ISSUER, &fee)?;
            }
            Ok(tokens_core::ledger::Reply::Continue)
        }),
    );
    l.push(
        ISSUER,
        &T::SetProxies {
            token,
            proxies: proxy::TRANSFER,
        },
    )
    .unwrap();
    let mut w = World {
        l,
        tickets: BTreeMap::new(),
        index: BTreeSet::new(),
        by_seed: BTreeSet::new(),
        count: 0,
        agents: BTreeMap::new(),
        events: vec![],
    };
    w.act(EA, Action::Register { description: s("") }).unwrap();

    // The buyer sets aside the amount and the fee the pull will cost.
    w.fund(token, 1, 1001).unwrap();
    let id = w.open(token, 1, 1000, 0).unwrap();
    assert_eq!(w.held(token, id), 1000);
    // "All that is held" cannot leave: the fee comes out of HELD first.
    // The token refuses, and nothing is kept.
    assert_eq!(
        w.act(M, release(id, 0)),
        Err(Error::Token(tokens_core::Error::Insufficient))
    );
    w.act(M, release(id, 400)).unwrap();
    assert_eq!((w.held(token, id), w.paid(token, N, id)), (599, 400));
    // A split pays the seller's part and then WHAT IS LEFT to the buyer.
    w.act(M, dispute(id)).unwrap();
    assert!(w.act(EA, resolve(id, 300, 299)).is_err());
    // What works with such a token: leave the fee in the row.
    w.act(M, release(id, 598)).unwrap();
    assert_eq!((w.held(token, id), w.paid(token, N, id)), (0, 998));
    w.l.check(token);
}

// ---- memo, data, events ----

#[test]
fn the_envelope_round_trips_fits_the_token_ledgers_limit_and_is_valid_pjson() {
    for (step, closed, disputed, len) in [
        (step::RELEASE, false, false, 0),
        (step::RESOLVE, true, true, 1),
        (step::CLAIM, true, false, MAX_USER_DATA),
    ] {
        let e = Envelope {
            step,
            closed,
            disputed,
            by: u64::MAX - 3,
            held: u64::MAX,
            buyer: u64::MAX - 1,
            agent: u64::MAX - 2,
            expires: u32::MAX,
            data: (0..len).map(|i| i as u8).collect(),
        };
        let packed = envelope::pack(&e);
        assert!(
            packed.len() <= tokens_core::MAX_DATA,
            "{} bytes",
            packed.len()
        );
        assert!(psio::pjson::lazy::validate(&packed).is_ok());
        assert_eq!(envelope::unpack(&packed), Some(e));
    }
    assert_eq!(envelope::unpack(&[]), None);
    assert_eq!(envelope::unpack(&psio::pjson::to_pjson(&7u32)), None);
    assert_eq!(
        envelope::unpack(&psio::pjson::to_pjson(&b"EC".to_vec())),
        None
    );
    let mut other_version = b"EC".to_vec();
    other_version.extend([2u8; 39]);
    assert_eq!(
        envelope::unpack(&psio::pjson::to_pjson(&other_version)),
        None
    );
}

#[test]
fn user_data_and_memo_beyond_the_limits_are_refused_at_every_step() {
    let (mut w, token) = world();
    let id = w.deal(token, 1, 1000, 0);
    let long = vec![1u8; MAX_USER_DATA + 1];
    let memo = "m".repeat(MAX_MEMO + 1);
    let with = |memo: &str, data: &[u8]| {
        let (memo, data) = (memo.to_string(), data.to_vec());
        vec![
            (
                M,
                Action::Open {
                    seed: 9,
                    agent: EA,
                    seller: N,
                    token,
                    amount: 1,
                    term: 0,
                    memo: memo.clone(),
                    data: data.clone(),
                },
            ),
            (
                M,
                Action::Release {
                    ticket: id,
                    amount: 1,
                    memo: memo.clone(),
                    data: data.clone(),
                },
            ),
            (
                N,
                Action::Refund {
                    ticket: id,
                    amount: 1,
                    memo: memo.clone(),
                    data: data.clone(),
                },
            ),
            (
                M,
                Action::Dispute {
                    ticket: id,
                    memo: memo.clone(),
                    data: data.clone(),
                },
            ),
            (
                M,
                Action::Propose {
                    ticket: id,
                    to_seller: 1,
                    to_buyer: 999,
                    memo: memo.clone(),
                    data: data.clone(),
                },
            ),
            (
                M,
                Action::Withdraw {
                    ticket: id,
                    memo: memo.clone(),
                    data: data.clone(),
                },
            ),
            (
                N,
                Action::Accept {
                    ticket: id,
                    to_seller: 1,
                    to_buyer: 999,
                    memo: memo.clone(),
                    data: data.clone(),
                },
            ),
            (
                N,
                Action::Claim {
                    ticket: id,
                    memo: memo.clone(),
                    data: data.clone(),
                },
            ),
            (
                M,
                Action::Reclaim {
                    ticket: id,
                    memo: memo.clone(),
                    data: data.clone(),
                },
            ),
            (
                EA,
                Action::Resolve {
                    ticket: id,
                    to_seller: 1,
                    to_buyer: 999,
                    memo: memo.clone(),
                    data: data.clone(),
                },
            ),
            (
                M,
                Action::Abandon {
                    ticket: id,
                    memo,
                    data,
                },
            ),
        ]
    };
    for (who, action) in with("", &long) {
        assert_eq!(
            w.act(who, action.clone()),
            Err(Error::DataTooLong),
            "{action:?}"
        );
    }
    for (who, action) in with(&memo, &[]) {
        assert_eq!(
            w.act(who, action.clone()),
            Err(Error::MemoTooLong),
            "{action:?}"
        );
    }
    // The most that is allowed goes through the token ledger's own check.
    w.act(
        M,
        Action::Release {
            ticket: id,
            amount: 1,
            memo: "m".repeat(MAX_MEMO),
            data: vec![1u8; MAX_USER_DATA],
        },
    )
    .unwrap();
    assert_eq!(
        w.act(
            X,
            Action::Register {
                description: "d".repeat(MAX_DESCRIPTION + 1)
            }
        ),
        Err(Error::DescriptionTooLong)
    );
}

#[test]
fn a_funded_step_is_one_event_the_token_ledgers_transfer_with_the_memo_and_the_envelope() {
    let (mut w, token) = world();
    let (transfers, own) = (w.transfers().len(), w.events.len());
    let id = w.deal(token, 1, 1000, 0);
    let expires = w.tickets[&id].expires;
    // The opening: the buyer's funding transfer, and ONE more, the escrow's pull.
    assert_eq!(w.transfers().len(), transfers + 2);
    assert_eq!(
        &w.events[own..],
        &[Event::Changed {
            ticket: id,
            readers: vec![M, N]
        }]
    );
    let (by, from, to, amount, memo, data) = w.transfers().pop().unwrap();
    assert_eq!(
        (by, from, to, amount),
        (
            EC,
            funding(M, EC, 1),
            Addr::tagged(EC, N, KIND_HELD, id),
            1000
        )
    );
    assert_eq!(memo, "a bicycle");
    let envelope = |step, closed, disputed, by, held, data: Vec<u8>| Envelope {
        step,
        closed,
        disputed,
        by,
        held,
        buyer: M,
        agent: EA,
        expires,
        data,
    };
    assert_eq!(
        envelope::step_of(EC, by, &from, &to, &data),
        Some(envelope(step::OPEN, false, false, M, 1000, vec![]))
    );

    let (transfers, own) = (w.transfers().len(), w.events.len());
    w.act(M, release(id, 400)).unwrap();
    // ONE stored event for the movement: the token ledger's. The escrow
    // adds no history event of its own, only the small live notice.
    assert_eq!(w.transfers().len(), transfers + 1);
    assert_eq!(
        &w.events[own..],
        &[Event::Changed {
            ticket: id,
            readers: vec![M, N]
        }]
    );
    let (by, from, to, amount, memo, data) = w.transfers().pop().unwrap();
    assert_eq!(
        (by, from, to, amount),
        (
            EC,
            Addr::tagged(EC, N, KIND_HELD, id),
            Addr::tagged(EC, N, KIND_RELEASED, id),
            400
        )
    );
    assert_eq!(memo, "thanks");
    assert_eq!(
        envelope::step_of(EC, by, &from, &to, &data),
        Some(envelope(step::RELEASE, false, false, M, 600, vec![7]))
    );

    // A split is two movements, so two events.
    w.act(N, dispute(id)).unwrap();
    let transfers = w.transfers().len();
    w.act(EA, resolve(id, 100, 500)).unwrap();
    assert_eq!(w.transfers().len(), transfers + 2);
    let steps = w.steps();
    let [.., (first, a, m1), (second, b, m2)] = &steps[..] else {
        panic!()
    };
    assert_eq!(
        (first, *a),
        (&envelope(step::RESOLVE, false, true, EA, 500, vec![]), 100)
    );
    assert_eq!(
        (second, *b),
        (&envelope(step::RESOLVE, false, true, EA, 0, vec![]), 500)
    );
    assert_eq!((m1.as_str(), m2.as_str()), ("half each", "half each"));
    // The live notice of a disputed ticket reaches the agent too.
    assert_eq!(
        w.events.last(),
        Some(&Event::Changed {
            ticket: id,
            readers: vec![M, N, EA]
        })
    );
    // The step that removes the ticket says so.
    w.l.time += TERM;
    w.act(M, reclaim(id)).unwrap();
    let (last, amount, _) = w.steps().pop().unwrap();
    assert_eq!(
        (last, amount),
        (envelope(step::RECLAIM, true, true, M, 0, vec![]), 500)
    );
    gone(&w, token, id);
    // Every step of the ticket, counted: open, release, two of the split, reclaim.
    assert_eq!(w.steps().len(), 5);
}

#[test]
fn steps_that_move_nothing_are_the_escrows_own_events_and_the_agent_reads_from_the_dispute_on() {
    let (mut w, token) = world();
    let id = w.deal(token, 1, 1000, 0);
    let (before, steps) = (w.events.len(), w.steps().len());
    w.act(M, propose(id, 1, 999)).unwrap();
    w.act(M, withdraw(id)).unwrap();
    w.act(N, dispute(id)).unwrap();
    w.act(N, propose(id, 2, 998)).unwrap();
    let got: Vec<_> = w.events[before..]
        .iter()
        .map(|e| match e {
            Event::Stepped {
                ticket,
                by,
                step,
                closed,
                memo,
                ..
            } => (
                *step,
                *by,
                *closed,
                memo.clone(),
                ticket.readers(),
                ticket.proposer,
                ticket.to_seller,
            ),
            other => panic!("{other:?}"),
        })
        .collect();
    assert_eq!(
        got,
        vec![
            (step::PROPOSE, M, false, s("how about"), vec![M, N], M, 1),
            (step::WITHDRAW, M, false, s(""), vec![M, N], 0, 0),
            (
                step::DISPUTE,
                N,
                false,
                s("it never came"),
                vec![M, N, EA],
                0,
                0
            ),
            (
                step::PROPOSE,
                N,
                false,
                s("how about"),
                vec![M, N, EA],
                N,
                2
            ),
        ]
    );
    assert_eq!(w.steps().len(), steps, "none of these made a transfer");
}

#[test]
fn a_forged_envelope_in_somebody_elses_transfer_is_not_a_step() {
    let (mut w, token) = world();
    let id = w.deal(token, 1, 1000, 0);
    let steps = w.steps().len();
    let forged = envelope::pack(&Envelope {
        step: step::RELEASE,
        closed: true,
        disputed: false,
        by: M,
        held: 0,
        buyer: M,
        agent: EA,
        expires: 0,
        data: vec![],
    });
    let held = Addr::tagged(EC, N, KIND_HELD, id);
    // The seller's own deposit INTO the ticket's row, and a stranger's
    // transfers between addresses of its own that look like the
    // escrow's, all carrying a well-formed envelope.
    w.l.push(N, &T::Accept { token }).unwrap();
    w.l.push(
        X,
        &T::Transfer {
            token,
            from: Addr::own(X),
            to: Addr::own(N),
            amount: 5,
            memo: s(""),
            data: forged.clone(),
            flags: 0,
            terms: 0,
        },
    )
    .unwrap();
    let waiting = w.transfers().pop().unwrap().2;
    w.l.push(
        N,
        &T::Transfer {
            token,
            from: waiting,
            to: Addr::own(N),
            amount: 5,
            memo: s(""),
            data: forged.clone(),
            flags: 0,
            terms: 0,
        },
    )
    .unwrap();
    w.l.push(
        N,
        &T::Transfer {
            token,
            from: Addr::own(N),
            to: held,
            amount: 5,
            memo: s("release"),
            data: forged.clone(),
            flags: 0,
            terms: 0,
        },
    )
    .unwrap();
    let mine = Addr::tagged(X, X, KIND_HELD, id);
    w.l.push(
        X,
        &T::Transfer {
            token,
            from: Addr::own(X),
            to: mine,
            amount: 1,
            memo: s(""),
            data: forged.clone(),
            flags: 0,
            terms: 0,
        },
    )
    .unwrap();
    w.l.push(
        X,
        &T::Transfer {
            token,
            from: mine,
            to: Addr::own(X),
            amount: 1,
            memo: s(""),
            data: forged.clone(),
            flags: 0,
            terms: 0,
        },
    )
    .unwrap();
    assert!(
        envelope::unpack(&forged).is_some(),
        "by its form it is an envelope"
    );
    assert_eq!(
        w.steps().len(),
        steps,
        "but no transfer the escrow did not send is a step"
    );
    assert_eq!(
        envelope::step_of(EC, N, &Addr::own(N), &held, &forged),
        None
    );
    assert_eq!(
        envelope::step_of(EC, EC, &mine, &Addr::own(X), &forged),
        None
    );
    // The escrow's own is; and the seller's deposit is part of what is held.
    assert_eq!(w.held(token, id), 1005);
    w.act(M, release(id, 0)).unwrap();
    assert_eq!(w.steps().len(), steps + 1);
    assert_eq!(w.paid(token, N, id), 1005);
}

#[test]
fn memo_and_data_are_in_no_row() {
    let (mut w, token) = world();
    w.fund(token, 1, 1000).unwrap();
    let id = w
        .run(
            M,
            Action::Open {
                seed: 1,
                agent: EA,
                seller: N,
                token,
                amount: 1000,
                term: 0,
                memo: s("SECRETMEMO"),
                data: b"SECRETDATA".to_vec(),
            },
        )
        .unwrap()
        .unwrap();
    w.act(
        M,
        Action::Propose {
            ticket: id,
            to_seller: 1,
            to_buyer: 2,
            memo: s("SECRETMEMO"),
            data: b"SECRETDATA".to_vec(),
        },
    )
    .unwrap();
    w.act(
        M,
        Action::Release {
            ticket: id,
            amount: 10,
            memo: s("SECRETMEMO"),
            data: b"SECRETDATA".to_vec(),
        },
    )
    .unwrap();
    let state = format!(
        "{:?} {:?} {:?} {:?}",
        w.tickets,
        w.index,
        w.agents.keys(),
        // (The token ledger's rows but its history log, which is where a
        // transfer's memo and data are kept, by the token service.)
        w.l.state.without_log()
    );
    assert!(
        !state.contains("SECRET") && !state.contains(&format!("{:?}", b"SECRETDATA")),
        "{state}"
    );
    // They are in the token ledger's log entries of the two transfers
    // that carried them, and in the events.
    assert_eq!(
        w.l.state
            .log
            .values()
            .filter(|entry| matches!(
                entry,
                tokens_core::log::Entry::Transfer { memo, .. } if memo == "SECRETMEMO"
            ))
            .count(),
        2
    );
    assert!(format!("{:?}", w.events).contains("SECRETMEMO"));
    assert_eq!(
        w.transfers().iter().filter(|t| t.4 == "SECRETMEMO").count(),
        2
    );
}

#[test]
fn agents_register_once_and_unregister() {
    let (mut w, _) = world();
    assert_eq!(
        w.act(EA, Action::Register { description: s("") }),
        Err(Error::AlreadyAgent)
    );
    assert_eq!(w.act(X, Action::Unregister), Err(Error::NotAgent));
    w.act(
        X,
        Action::Register {
            description: s("x"),
        },
    )
    .unwrap();
    assert_eq!(
        w.events.last(),
        Some(&Event::AgentSet {
            agent: X,
            registered: true,
            description: s("x")
        })
    );
    w.act(X, Action::Unregister).unwrap();
    assert!(!w.is_agent(X));
}

/// X funds `{X, escrow, FUNDING, seed}` and opens a deal with `seller`.
fn open_as_x(
    w: &mut World,
    token: Tid,
    seed: u32,
    seller: Account,
    amount: Amount,
    term: u32,
) -> u64 {
    w.l.push(
        X,
        &T::Transfer {
            token,
            from: Addr::own(X),
            to: funding(X, EC, seed),
            amount,
            memo: s(""),
            data: vec![],
            flags: 0,
            terms: 0,
        },
    )
    .unwrap();
    w.run(
        X,
        Action::Open {
            seed,
            agent: EA,
            seller,
            token,
            amount,
            term,
            memo: s(""),
            data: vec![],
        },
    )
    .unwrap()
    .unwrap()
}

#[test]
fn two_buyers_with_one_seller_one_second_and_one_seed_get_two_tickets_and_each_finds_its_own() {
    // WHAT A NUMBER MADE OF THE TIME AND THE SEED WOULD GET WRONG: the
    // buyer is no party of `{escrow, seller, HELD, tag}`, so two buyers
    // of one seller in one block under one seed would share one row.
    let (mut w, token) = world();
    let time = w.l.time;
    let mine = w.deal(token, 7, 1000, 0);
    let theirs = open_as_x(&mut w, token, 7, N, 300, 0);
    assert_eq!(w.l.time, time, "the same second");
    assert_ne!(mine, theirs);
    let (a, b) = (w.tickets[&mine].clone(), w.tickets[&theirs].clone());
    assert_eq!((a.seller, a.seed, b.seller, b.seed), (N, 7, N, 7));
    assert_ne!(a.held(EC), b.held(EC), "two HELD addresses");
    assert_ne!(a.released(EC, N), b.released(EC, N));
    assert_eq!((w.held(token, mine), w.held(token, theirs)), (1000, 300));
    // Each was paid out of its OWN buyer's funding address under the seed.
    assert_eq!(
        (a.funding(EC), b.funding(EC)),
        (funding(M, EC, 7), funding(X, EC, 7))
    );
    assert_eq!(
        (
            w.at(token, &funding(M, EC, 7)),
            w.at(token, &funding(X, EC, 7))
        ),
        (0, 0)
    );
    // EACH FINDS ITS OWN, by who created it and under what seed.
    assert_eq!((w.mine(M, 7), w.mine(X, 7)), (vec![mine], vec![theirs]));
    assert_eq!((a.buyer, b.buyer), (M, X));
    assert!(w.mine(M, 8).is_empty() && w.mine(N, 7).is_empty());
    // A step of one is no step of the other.
    w.act(M, release(mine, 0)).unwrap();
    assert_eq!(w.act(M, release(theirs, 0)), Err(Error::NotBuyer));
    assert_eq!(
        (w.paid(token, N, mine), w.paid(token, N, theirs)),
        (1000, 0)
    );
    assert_eq!(w.held(token, theirs), 300);
    w.l.check(token);
}

#[test]
fn a_tickets_number_is_never_zero_and_never_given_twice() {
    // THE THEFT A NUMBER GIVEN TWICE WOULD ALLOW: the buyer's refund
    // waits uncollected in its RELEASED row and the ticket's row is gone;
    // somebody opens a new deal under the same number with the old buyer
    // as SELLER and a short term, releases one unit, and reclaims the
    // whole row.
    let (mut w, token) = world();
    assert_eq!(w.count, 0);
    let id = w.deal(token, 1, 1000, 0);
    assert_ne!(id, 0, "0 is the address with no tag");
    w.act(N, refund(id, 0)).unwrap();
    assert!(w.tickets.is_empty(), "the ticket is gone");
    assert_eq!(w.paid(token, M, id), 1000, "and its refund waits");
    // The next opening, with the old buyer as its seller, has another
    // number although no ticket is left: it reclaims its own row only.
    let other = open_as_x(&mut w, token, 1, M, 1, 1);
    assert!(other != id && other != 0);
    w.act(X, release(other, 0)).unwrap();
    w.l.time += 1;
    w.act(X, reclaim(other)).unwrap();
    assert_eq!(w.paid(token, X, other), 1);
    assert_eq!(
        w.paid(token, M, id),
        1000,
        "the earlier deal's refund is untouched"
    );
    // Every opening, whoever makes it and whatever was removed before:
    // a number that was never given.
    let mut given = BTreeSet::from([id, other]);
    for round in 0..20u32 {
        let id = if round % 2 == 0 {
            w.deal(token, u64::from(round % 3), 10, 0)
        } else {
            open_as_x(&mut w, token, round % 3, N, 10, 0)
        };
        assert!(id != 0 && given.insert(id), "{id} was given before");
        if round % 3 != 0 {
            w.act(N, refund(id, 0)).unwrap();
            assert!(!w.tickets.contains_key(&id));
        }
    }
    assert_eq!(w.count, 22);
    w.l.check(token);
}

#[test]
fn opening_verifies_what_it_holds_and_refuses_a_token_whose_issuer_did_otherwise() {
    // The issuer's service answers every transfer "handled" and moves
    // nothing: the ledger then has no HELD row on the escrow's terms.
    let mut l = MemLedger::default();
    l.accounts.extend([TOKENS, EC, ISSUER, M, N, EA, X]);
    let flags = tokens_core::token_flag::ISSUER_SEES_ALL;
    let token = l
        .push(
            ISSUER,
            &T::Create {
                precision: 2,
                max_issued: 1_000_000,
                flags,
                may_proxy: proxy::TRANSFER,
            },
        )
        .unwrap()
        .token()
        .unwrap();
    l.push(
        ISSUER,
        &T::Mint {
            token,
            amount: 100_000,
            memo: s(""),
        },
    )
    .unwrap();
    l.push(M, &T::Accept { token }).unwrap();
    l.push(
        M,
        &T::SetState {
            token,
            state: tokens_core::State::Accept,
        },
    )
    .unwrap();
    l.push(
        ISSUER,
        &T::Transfer {
            token,
            from: Addr::own(ISSUER),
            to: Addr::own(M),
            amount: 10_000,
            memo: s(""),
            data: vec![],
            flags: 0,
            terms: 0,
        },
    )
    .unwrap();
    let mut w = World {
        l,
        tickets: BTreeMap::new(),
        index: BTreeSet::new(),
        by_seed: BTreeSet::new(),
        count: 0,
        agents: BTreeMap::new(),
        events: vec![],
    };
    w.act(EA, Action::Register { description: s("") }).unwrap();
    w.fund(token, 1, 1000).unwrap();
    w.l.issuer_services.insert(
        ISSUER,
        tokens_core::model::Handler::new(|_, _, _| Ok(tokens_core::ledger::Reply::Handled(0))),
    );
    w.l.push(
        ISSUER,
        &T::SetProxies {
            token,
            proxies: proxy::TRANSFER,
        },
    )
    .unwrap();
    assert_eq!(w.open(token, 1, 1000, 0), Err(Error::WrongTerms));
    assert!(w.tickets.is_empty());
    assert_eq!(
        w.at(token, &funding(M, EC, 1)),
        1000,
        "the buyer's funds are where they were"
    );
}
