//! The escrow over THE REAL TOKEN RULE: `tokens2-core`'s in-memory
//! ledger runs every transfer, offer and acceptance these tests make.

use crate::envelope::{self, Envelope};
use crate::*;
use std::collections::{BTreeMap, BTreeSet};
use tokens2_core::actions::Action as T;
use tokens2_core::model::MemLedger;
use tokens2_core::{proxy, terms};

const EC: Account = 50;
const ISSUER: Account = 10;
const M: Account = 11; // the buyer
const N: Account = 12; // the seller
const EA: Account = 13; // the agent
const X: Account = 14; // a stranger
const TOKENS: Account = tokens2_core::model::SERVICE;

struct World {
    l: MemLedger,
    tickets: BTreeMap<u128, Ticket>,
    index: BTreeSet<(Account, u128)>,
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
    fn sha256(&self, bytes: &[u8]) -> [u8; 32] {
        // Not sha-256: a stand-in that depends on every byte.
        let mut out = [0u8; 32];
        let mut h: u64 = 0xcbf29ce484222325;
        for round in 0..4u64 {
            for b in bytes {
                h = (h ^ u64::from(*b) ^ round).wrapping_mul(0x100000001b3);
            }
            out[round as usize * 8..][..8].copy_from_slice(&h.to_le_bytes());
        }
        out
    }
    fn ticket(&self, id: u128) -> Option<Ticket> {
        self.tickets.get(&id).cloned()
    }
    fn put_ticket(&mut self, t: &Ticket, opened: bool) {
        assert_eq!(opened, !self.tickets.contains_key(&t.id));
        self.tickets.insert(t.id, t.clone());
        if opened {
            self.index.extend(t.parties().map(|a| (a, t.id)));
        }
    }
    fn remove_ticket(&mut self, t: &Ticket) {
        assert!(self.tickets.remove(&t.id).is_some());
        for a in t.parties() {
            self.index.remove(&(a, t.id));
        }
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
    fn accept(&mut self, token: Tid) -> Result<()> {
        self.l.push(EC, &T::Accept { token }).map(drop).map_err(Error::Token)
    }
    fn set_offer(&mut self, token: Tid, kind: u8, terms: u8) -> Result<()> {
        self.l.push(EC, &T::SetOffer { token, kind, terms: Some(terms) }).map(drop).map_err(Error::Token)
    }
    fn held(&mut self, token: Tid, addr: &Addr) -> Result<Amount> {
        self.l.read(EC, token, addr).map_err(Error::Token)
    }
    fn transfer(&mut self, token: Tid, from: &Addr, to: &Addr, amount: Amount, memo: &str, data: &[u8]) -> Result<()> {
        let action = T::Transfer { token, from: *from, to: *to, amount, memo: memo.into(), data: data.to_vec(), flags: 0, terms: 0 };
        self.l.push(EC, &action).map(drop).map_err(Error::Token)
    }
    fn token_state(&mut self, token: Tid) -> TokenState {
        use tokens2_core::ledger::Ledger;
        match self.l.token(token) {
            Some(t) if t.cancelled == 0 => TokenState::Live,
            _ => TokenState::Dead,
        }
    }
}

impl World {
    /// Runs an escrow action; on a refusal NOTHING is kept, as on chain.
    fn act(&mut self, sender: Account, action: Action) -> Result<()> {
        let before = (self.l.clone(), self.tickets.clone(), self.index.clone(), self.agents.clone(), self.events.len());
        let done = execute(self, sender, &action);
        if done.is_err() {
            (self.l, self.tickets, self.index, self.agents) = (before.0, before.1, before.2, before.3);
            self.events.truncate(before.4);
        }
        done
    }
    fn at(&self, token: Tid, addr: &Addr) -> Amount {
        self.l.at(token, addr)
    }
    fn held(&self, token: Tid, id: u128) -> Amount {
        self.at(token, &Addr::tagged(EC, N, KIND_HELD, id))
    }
    fn paid(&self, token: Tid, party: Account, id: u128) -> Amount {
        self.at(token, &Addr::tagged(EC, party, KIND_PAYOUT, id))
    }
    fn id(&self, nonce: u64, token: Tid) -> u128 {
        id_of(&self.sha256(&id_material(EA, M, N, token, nonce)))
    }
    /// The buyer's two actions of an opening.
    fn deal(&mut self, token: Tid, nonce: u64, amount: Amount, expires_in: u32) -> u128 {
        let open = Action::Open { agent: EA, seller: N, token, nonce, expires_in, memo: "a bicycle".into(), data: vec![] };
        self.act(M, open).unwrap();
        let id = self.id(nonce, token);
        if amount > 0 {
            self.fund(M, token, id, amount).unwrap();
        }
        id
    }
    fn fund(&mut self, from: Account, token: Tid, id: u128, amount: Amount) -> tokens2_core::Result<Option<Tid>> {
        let to = Addr::tagged(EC, N, KIND_HELD, id);
        self.l.push(from, &T::Transfer { token, from: Addr::own(from), to, amount, memo: "pay".into(), data: vec![], flags: 0, terms: TERMS_HELD })
    }
    /// The transfers the token ledger recorded since `from`, as (by,
    /// from, to, amount, memo, data).
    fn transfers(&self) -> Vec<(Account, Addr, Addr, Amount, String, Vec<u8>)> {
        use tokens2_core::events::Event as E;
        let mut out = Vec::new();
        for (_, e) in &self.l.events {
            if let E::Transferred { from, to, amount, memo, data, by, .. } = e {
                if e.kind() == tokens2_core::events::Kind::History {
                    out.push((*by, *from, *to, *amount, memo.clone(), data.clone()));
                }
            }
        }
        out
    }
    fn steps(&self) -> Vec<(Envelope, Amount, String)> {
        self.transfers()
            .into_iter()
            .filter_map(|(by, from, _, amount, memo, data)| envelope::step_of(EC, by, &from, &data).map(|e| (e, amount, memo)))
            .collect()
    }
}

fn s(text: &str) -> String {
    text.to_string()
}

fn world() -> (World, Tid) {
    let mut l = MemLedger::default();
    l.accounts.extend([TOKENS, tokens2_core::model::SYMBOLS, EC, ISSUER, M, N, EA, X]);
    l.valid_data = |data| psio::pjson::lazy::validate(data).is_ok();
    let token = l.push(ISSUER, &T::Create { precision: 2, max_issued: 1_000_000, flags: 0, may_proxy: 0 }).unwrap().unwrap();
    l.push(ISSUER, &T::Mint { token, amount: 100_000, memo: s("") }).unwrap();
    for a in [M, X] {
        l.push(a, &T::Accept { token }).unwrap();
        l.push(a, &T::SetState { token, state: tokens2_core::State::Accept }).unwrap();
        l.push(ISSUER, &T::Transfer { token, from: Addr::own(ISSUER), to: Addr::own(a), amount: 10_000, memo: s(""), data: vec![], flags: 0, terms: 0 }).unwrap();
    }
    let mut w = World { l, tickets: BTreeMap::new(), index: BTreeSet::new(), agents: BTreeMap::new(), events: vec![] };
    w.act(X, Action::Enable { token }).unwrap();
    w.act(EA, Action::Register { description: s("fair and slow") }).unwrap();
    (w, token)
}

fn none() -> (String, Vec<u8>) {
    (String::new(), Vec::new())
}

fn release(id: u128, amount: Amount) -> Action {
    Action::Release { ticket: id, amount, memo: s("thanks"), data: vec![7] }
}
fn refund(id: u128, amount: Amount) -> Action {
    Action::Refund { ticket: id, amount, memo: s("sorry"), data: vec![] }
}
fn dispute(id: u128) -> Action {
    Action::Dispute { ticket: id, memo: s("it never came"), data: vec![] }
}
fn resolve(id: u128, a: Amount, b: Amount) -> Action {
    Action::Resolve { ticket: id, to_seller: a, to_buyer: b, memo: s("half each"), data: vec![] }
}
fn propose(id: u128, a: Amount, b: Amount) -> Action {
    Action::Propose { ticket: id, to_seller: a, to_buyer: b, memo: s("how about"), data: vec![] }
}
fn accept(id: u128, a: Amount, b: Amount) -> Action {
    Action::Accept { ticket: id, to_seller: a, to_buyer: b, memo: s("ok"), data: vec![] }
}
fn claim(id: u128) -> Action {
    let (memo, data) = none();
    Action::Claim { ticket: id, memo, data }
}
fn withdraw(id: u128) -> Action {
    let (memo, data) = none();
    Action::Withdraw { ticket: id, memo, data }
}

/// Nothing of a closed ticket is left in the escrow's state, and what
/// the HELD address held is what the PAYOUT addresses got.
fn closed(w: &World, token: Tid, id: u128, funded: Amount) {
    assert!(w.tickets.is_empty() && w.index.is_empty(), "a closed ticket leaves nothing");
    assert_eq!(w.held(token, id), 0);
    assert_eq!(w.paid(token, N, id) + w.paid(token, M, id), funded, "conservation");
    w.l.check(token);
}

// ---- the mapping ----

#[test]
fn enabling_a_token_is_an_acceptance_and_two_offers_and_can_be_repeated() {
    let (mut w, token) = world();
    use tokens2_core::ledger::Ledger;
    assert_eq!(w.l.offer(EC, token, KIND_HELD), Some(terms::TRUSTEE_WITHDRAWS | terms::ANYONE_DEPOSITS));
    assert_eq!(w.l.offer(EC, token, KIND_PAYOUT), Some(terms::BENEFICIARY_WITHDRAWS));
    assert!(w.l.row(token, &Addr::own(EC)).is_some(), "the escrow accepted the token");
    w.act(N, Action::Enable { token }).unwrap();
    assert_eq!(w.act(N, Action::Enable { token: 99 }), Err(Error::Token(tokens2_core::Error::TokenNotFound)));
}

#[test]
fn a_deposit_into_a_token_that_is_not_enabled_fails_and_the_stated_terms_are_enforced() {
    let (mut w, token) = world();
    let other = w.l.push(M, &T::Create { precision: 0, max_issued: 100, flags: 0, may_proxy: 0 }).unwrap().unwrap();
    w.l.push(M, &T::Mint { token: other, amount: 100, memo: s("") }).unwrap();
    let id = w.deal(other, 1, 0, 0);
    assert!(w.fund(M, other, id, 10).is_err(), "no offer: the row cannot open");
    // A deposit that states other terms than the escrow's is refused.
    let id = w.deal(token, 2, 0, 0);
    let to = Addr::tagged(EC, N, KIND_HELD, id);
    let wrong = T::Transfer { token, from: Addr::own(M), to, amount: 5, memo: s(""), data: vec![], flags: 0, terms: terms::DEFAULT };
    assert_eq!(w.l.push(M, &wrong), Err(tokens2_core::Error::TermsDiffer));
}

#[test]
fn the_held_row_is_the_escrows_alone_to_withdraw_and_the_payout_row_the_partys_alone() {
    let (mut w, token) = world();
    let id = w.deal(token, 1, 1000, 0);
    let held = Addr::tagged(EC, N, KIND_HELD, id);
    let t = |from: Addr, to: Addr, amount| T::Transfer { token, from, to, amount, memo: s(""), data: vec![], flags: 0, terms: 0 };
    // Neither the seller (its beneficiary), the buyer, nor a stranger takes from HELD.
    w.l.push(N, &T::Accept { token }).unwrap();
    for who in [N, M, X, EA] {
        assert!(w.l.push(who, &t(held, Addr::own(who), 1000)).is_err(), "{who}");
    }
    w.act(M, release(id, 400)).unwrap();
    let payout = Addr::tagged(EC, N, KIND_PAYOUT, id);
    assert_eq!((w.at(token, &held), w.at(token, &payout)), (600, 400));
    // THE ESCROW CAN NEVER WITHDRAW FROM A PAYOUT ROW: not to itself,
    // not back to HELD, not to anybody.
    for to in [Addr::own(EC), held, Addr::own(M), Addr::tagged(EC, M, KIND_PAYOUT, id)] {
        assert_eq!(w.l.push(EC, &t(payout, to, 400)), Err(tokens2_core::Error::MayNotWithdraw));
        assert_eq!(w.l.push(EC, &t(payout, to, 1)), Err(tokens2_core::Error::MayNotWithdraw));
    }
    // Nor can a stranger deposit into one, or anyone but its party take.
    assert!(w.l.push(X, &t(Addr::own(X), payout, 1)).is_err());
    assert!(w.l.push(M, &t(payout, Addr::own(M), 1)).is_err());
    // The party collects.
    w.l.push(N, &t(payout, Addr::own(N), 400)).unwrap();
    assert_eq!(w.l.own(N, token), 400);
    w.l.check(token);
}

#[test]
fn a_party_that_has_not_accepted_the_token_still_gets_its_payout_and_collects_after_accepting() {
    let (mut w, token) = world();
    use tokens2_core::ledger::Ledger;
    assert!(w.l.row(token, &Addr::own(N)).is_none(), "the seller has not accepted the token");
    let id = w.deal(token, 1, 1000, 0);
    w.act(M, release(id, 0)).unwrap();
    closed(&w, token, id, 1000);
    let payout = Addr::tagged(EC, N, KIND_PAYOUT, id);
    assert_eq!(w.at(token, &payout), 1000);
    let collect = T::Transfer { token, from: payout, to: Addr::own(N), amount: 1000, memo: s(""), data: vec![], flags: 0, terms: 0 };
    assert_eq!(w.l.push(N, &collect), Err(tokens2_core::Error::NotAccepted));
    w.l.push(N, &T::Accept { token }).unwrap();
    w.l.push(N, &collect).unwrap();
    assert_eq!(w.l.own(N, token), 1000);
    // And one whose balance REJECTS the token is still paid.
    w.l.push(N, &T::SetState { token, state: tokens2_core::State::Reject }).unwrap();
    let id = w.deal(token, 2, 50, 0);
    w.act(M, release(id, 0)).unwrap();
    assert_eq!(w.paid(token, N, id), 50);
}

// ---- every step, and every refusal ----

#[test]
fn opening_checks_the_agent_the_parties_the_expiry_and_the_id() {
    let (mut w, token) = world();
    let open = |agent, seller, nonce, expires_in| Action::Open { agent, seller, token, nonce, expires_in, memo: s(""), data: vec![] };
    assert_eq!(w.act(M, open(X, N, 1, 0)), Err(Error::NotAgent));
    assert_eq!(w.act(M, open(EA, M, 1, 0)), Err(Error::SameParty));
    assert_eq!(w.act(M, open(M, N, 1, 0)), Err(Error::SameParty));
    assert_eq!(w.act(M, open(EA, EA, 1, 0)), Err(Error::SameParty));
    assert_eq!(w.act(M, open(EA, N, 1, MAX_EXPIRY + 1)), Err(Error::BadExpiry));
    w.act(M, open(EA, N, 1, 0)).unwrap();
    assert_eq!(w.act(M, open(EA, N, 1, 0)), Err(Error::TicketExists));
    let t = w.tickets[&w.id(1, token)].clone();
    assert_eq!((t.buyer, t.seller, t.agent, t.expires), (M, N, EA, w.l.time + DEFAULT_EXPIRY));
    assert_eq!(w.index.len(), 3);
    // The id commits to the agent, the parties, the token and the nonce.
    let base = id_material(EA, M, N, token, 1);
    for other in [id_material(X, M, N, token, 1), id_material(EA, X, N, token, 1), id_material(EA, M, X, token, 1), id_material(EA, M, N, token + 1, 1), id_material(EA, M, N, token, 2)] {
        assert_ne!(id_of(&w.sha256(&base)), id_of(&w.sha256(&other)));
    }
    // An agent that unregisters takes no new ticket.
    w.act(EA, Action::Unregister).unwrap();
    assert_eq!(w.act(M, open(EA, N, 2, 0)), Err(Error::NotAgent));
}

#[test]
fn release_by_the_buyer_only_in_part_or_whole() {
    let (mut w, token) = world();
    let id = w.deal(token, 1, 1000, 0);
    for who in [N, EA, X, EC] {
        assert_eq!(w.act(who, release(id, 1)), Err(Error::NotBuyer), "{who}");
    }
    assert_eq!(w.act(M, release(id, 1001)), Err(Error::MoreThanHeld));
    assert_eq!(w.act(M, release(id + 1, 1)), Err(Error::NoTicket));
    w.act(M, release(id, 300)).unwrap();
    w.act(M, release(id, 300)).unwrap();
    assert!(w.tickets.contains_key(&id), "open while anything is held");
    assert_eq!((w.held(token, id), w.paid(token, N, id)), (400, 600));
    w.act(M, release(id, 400)).unwrap();
    closed(&w, token, id, 1000);
    assert_eq!(w.paid(token, N, id), 1000, "partial releases summing to the whole close the ticket");
    assert_eq!(w.act(M, release(id, 0)), Err(Error::NoTicket));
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
    w.act(N, refund(id, 0)).unwrap();
    closed(&w, token, id, 1000);
    assert_eq!(w.paid(token, M, id), 1000);
}

#[test]
fn the_agent_moves_funds_only_by_resolving_a_disputed_ticket() {
    let (mut w, token) = world();
    let id = w.deal(token, 1, 1000, 0);
    // Not disputed: the agent can do nothing.
    assert_eq!(w.act(EA, resolve(id, 500, 500)), Err(Error::NotDisputed));
    assert_eq!(w.act(EA, release(id, 0)), Err(Error::NotBuyer));
    assert_eq!(w.act(EA, refund(id, 0)), Err(Error::NotSeller));
    assert_eq!(w.act(EA, claim(id)), Err(Error::NotSeller));
    assert_eq!(w.act(EA, dispute(id)), Err(Error::NotParty));
    assert_eq!(w.act(EA, propose(id, 1, 999)), Err(Error::NotParty));
    assert_eq!(w.act(X, dispute(id)), Err(Error::NotParty));
    w.act(N, dispute(id)).unwrap();
    assert_eq!(w.act(M, dispute(id)), Err(Error::Disputed));
    // Disputed: only the ticket's agent, and only all that is held.
    for who in [M, N, X] {
        assert_eq!(w.act(who, resolve(id, 500, 500)), Err(Error::NotTheAgent), "{who}");
    }
    assert_eq!(w.act(EA, resolve(id, 500, 499)), Err(Error::PartsDiffer));
    assert_eq!(w.act(EA, resolve(id, 500, 501)), Err(Error::PartsDiffer));
    assert_eq!(w.act(EA, resolve(id, u64::MAX, 1001)), Err(Error::PartsDiffer));
    w.act(EA, resolve(id, 700, 300)).unwrap();
    closed(&w, token, id, 1000);
    assert_eq!((w.paid(token, N, id), w.paid(token, M, id)), (700, 300));
    // All to one side is a split too.
    for (nonce, a, b) in [(2, 1000, 0), (3, 0, 1000)] {
        let id = w.deal(token, nonce, 1000, 0);
        w.act(M, dispute(id)).unwrap();
        w.act(EA, resolve(id, a, b)).unwrap();
        closed(&w, token, id, 1000);
        assert_eq!((w.paid(token, N, id), w.paid(token, M, id)), (a, b));
    }
}

#[test]
fn a_disputed_ticket_can_still_be_released_refunded_and_settled() {
    let (mut w, token) = world();
    let id = w.deal(token, 1, 1000, 0);
    w.act(M, dispute(id)).unwrap();
    w.act(M, release(id, 100)).unwrap();
    w.act(N, refund(id, 100)).unwrap();
    w.act(N, propose(id, 400, 400)).unwrap();
    w.act(M, accept(id, 400, 400)).unwrap();
    closed(&w, token, id, 1000);
    assert_eq!((w.paid(token, N, id), w.paid(token, M, id)), (500, 500));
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
    // After the expiry the buyer can no longer dispute; it may still release.
    assert_eq!(w.act(M, dispute(id)), Err(Error::Expired));
    w.act(N, claim(id)).unwrap();
    closed(&w, token, id, 1000);
    assert_eq!(w.paid(token, N, id), 1000);

    // A dispute filed before the expiry stops the claim, for good.
    let id = w.deal(token, 2, 1000, 60);
    w.l.time += 59;
    w.act(M, dispute(id)).unwrap();
    w.l.time += 1000;
    assert_eq!(w.act(N, claim(id)), Err(Error::Disputed));
    w.act(EA, resolve(id, 0, 1000)).unwrap();
    closed(&w, token, id, 1000);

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
    assert_eq!((w.paid(token, N, id), w.paid(token, M, id), w.held(token, id)), (800, 200, 0));
    assert!(!w.tickets.contains_key(&id));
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
    // The other party accepts what it was shown, not what replaced it.
    assert_eq!(w.act(N, accept(id, 700, 300)), Err(Error::ProposalDiffers));
    // Replaced by the other party's own proposal; then withdrawn; then made again.
    w.act(N, propose(id, 900, 100)).unwrap();
    assert_eq!(w.act(N, accept(id, 900, 100)), Err(Error::OwnProposal));
    w.act(N, withdraw(id)).unwrap();
    assert_eq!(w.act(M, accept(id, 900, 100)), Err(Error::NoProposal));
    // A proposal that does not add up to what is held cannot be accepted.
    w.act(N, propose(id, 900, 200)).unwrap();
    assert_eq!(w.act(M, accept(id, 900, 200)), Err(Error::PartsDiffer));
    w.act(N, propose(id, 800, 200)).unwrap();
    // A partial release after the proposal: it no longer adds up.
    w.act(M, release(id, 100)).unwrap();
    assert_eq!(w.act(M, accept(id, 800, 200)), Err(Error::PartsDiffer));
    w.act(N, propose(id, 700, 200)).unwrap();
    w.act(M, accept(id, 700, 200)).unwrap();
    closed(&w, token, id, 1000);
    assert_eq!((w.paid(token, N, id), w.paid(token, M, id)), (800, 200));
}

#[test]
fn a_dispute_keeps_a_pending_proposal_and_a_proposal_does_not_end_a_dispute() {
    let (mut w, token) = world();
    let id = w.deal(token, 1, 100, 0);
    w.act(M, propose(id, 60, 40)).unwrap();
    w.act(N, dispute(id)).unwrap();
    let t = &w.tickets[&id];
    assert!(t.disputed && (t.proposer, t.to_seller, t.to_buyer) == (M, 60, 40));
    w.act(M, withdraw(id)).unwrap();
    assert!(w.tickets[&id].disputed);
    w.act(EA, resolve(id, 10, 90)).unwrap();
    closed(&w, token, id, 100);
}

// ---- conservation ----

#[test]
fn what_was_held_is_what_the_payout_rows_received_over_mixed_steps_and_a_third_partys_deposit() {
    let (mut w, token) = world();
    let id = w.deal(token, 1, 1000, 0);
    w.act(M, release(id, 150)).unwrap();
    w.act(N, refund(id, 50)).unwrap();
    // A third party tops the deal up: it is split like the rest.
    w.fund(X, token, id, 500).unwrap();
    assert_eq!(w.held(token, id), 1300);
    w.act(M, release(id, 300)).unwrap();
    w.act(M, dispute(id)).unwrap();
    assert_eq!(w.act(EA, resolve(id, 500, 300)), Err(Error::PartsDiffer), "a split is of what is held NOW");
    w.act(EA, resolve(id, 600, 400)).unwrap();
    closed(&w, token, id, 1500);
    assert_eq!((w.paid(token, N, id), w.paid(token, M, id)), (1050, 450));
    // The escrow's own balance never held anything.
    assert_eq!(w.l.own(EC, token), 0);
}

#[test]
fn random_sequences_conserve_and_leave_nothing_of_a_closed_ticket() {
    let mut seed = 0x9e3779b97f4a7c15u64;
    let mut next = move |n: u64| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed % n
    };
    for round in 0..200 {
        let (mut w, token) = world();
        let id = w.deal(token, round, 1 + next(2000), 100);
        let mut funded = w.held(token, id);
        for _ in 0..40 {
            if !w.tickets.contains_key(&id) {
                break;
            }
            let held = w.held(token, id);
            let who = [M, N, EA, X][next(4) as usize];
            let part = next(held + 2);
            let action = match next(10) {
                0 => release(id, part),
                1 => refund(id, part),
                2 => dispute(id),
                3 => resolve(id, part.min(held), held - part.min(held)),
                4 => propose(id, part.min(held), held - part.min(held)),
                5 => {
                    let t = &w.tickets[&id];
                    accept(id, t.to_seller, t.to_buyer)
                }
                6 => withdraw(id),
                7 => claim(id),
                8 => {
                    w.l.time += 30;
                    continue;
                }
                _ => {
                    let extra = 1 + next(50);
                    if w.fund(X, token, id, extra).is_ok() {
                        funded += extra;
                    }
                    continue;
                }
            };
            let _ = w.act(who, action);
            assert_eq!(w.held(token, id) + w.paid(token, N, id) + w.paid(token, M, id), funded);
            assert_eq!(w.l.own(EC, token), 0);
            w.l.check(token);
        }
        if !w.tickets.contains_key(&id) {
            closed(&w, token, id, funded);
        }
    }
}

// ---- edges ----

#[test]
fn a_ticket_that_was_never_funded_is_closed_by_a_whole_release_or_refund_without_a_transfer() {
    let (mut w, token) = world();
    let id = w.deal(token, 1, 0, 0);
    assert_eq!(w.act(M, release(id, 5)), Err(Error::MoreThanHeld));
    let before = w.transfers().len();
    w.act(M, release(id, 0)).unwrap();
    closed(&w, token, id, 0);
    assert_eq!(w.transfers().len(), before);
    assert!(matches!(w.events.last(), Some(Event::Stepped { step: step::RELEASE, closed: true, by: M, .. })));
    let id = w.deal(token, 2, 0, 0);
    w.act(N, refund(id, 0)).unwrap();
    closed(&w, token, id, 0);
    let id = w.deal(token, 3, 0, 0);
    w.act(N, dispute(id)).unwrap();
    w.act(EA, resolve(id, 0, 0)).unwrap();
    closed(&w, token, id, 0);
}

#[test]
fn funds_no_ticket_covers_go_to_the_beneficiary_the_address_names_and_a_tickets_funds_do_not() {
    let (mut w, token) = world();
    let id = w.deal(token, 1, 1000, 0);
    let stray = |beneficiary, tag| Action::SweepStray { token, beneficiary, tag };
    assert_eq!(w.act(X, stray(N, id)), Err(Error::NotStray));
    assert_eq!(w.act(N, stray(N, id)), Err(Error::NotStray));
    assert_eq!(w.act(X, stray(N, 0)), Err(Error::NothingThere));
    assert_eq!(w.act(X, stray(N, 77)), Err(Error::NothingThere));
    // A deposit under the ticket's tag for ANOTHER beneficiary, and one to a tag nobody opened.
    let t = |to| T::Transfer { token, from: Addr::own(X), to, amount: 30, memo: s(""), data: vec![], flags: 0, terms: 0 };
    w.l.push(X, &t(Addr::tagged(EC, EA, KIND_HELD, id))).unwrap();
    w.l.push(X, &t(Addr::tagged(EC, M, KIND_HELD, 77))).unwrap();
    w.act(M, stray(EA, id)).unwrap();
    w.act(N, stray(M, 77)).unwrap();
    assert_eq!(w.at(token, &Addr::tagged(EC, EA, KIND_PAYOUT, id)), 30);
    assert_eq!(w.at(token, &Addr::tagged(EC, M, KIND_PAYOUT, 77)), 30);
    assert_eq!(w.held(token, id), 1000, "the ticket's own funds are untouched");
    // A deposit after the ticket closed is stray, and is the seller's.
    w.act(M, release(id, 0)).unwrap();
    w.fund(X, token, id, 5).unwrap();
    w.act(X, stray(N, id)).unwrap();
    assert_eq!(w.paid(token, N, id), 1005);
    assert_eq!(w.l.own(EC, token), 0);
    w.l.check(token);
}

#[test]
fn a_frozen_held_row_stops_every_movement_and_nothing_else() {
    let (mut w, token) = world();
    let id = w.deal(token, 1, 1000, 60);
    let held = Addr::tagged(EC, N, KIND_HELD, id);
    w.l.push(ISSUER, &T::Freeze { token, addr: held, frozen: true }).unwrap();
    let frozen = Err(Error::Token(tokens2_core::Error::Frozen));
    assert_eq!(w.act(M, release(id, 1)), frozen);
    assert_eq!(w.act(N, refund(id, 0)), frozen);
    w.act(M, propose(id, 500, 500)).unwrap();
    assert_eq!(w.act(N, accept(id, 500, 500)), frozen);
    w.act(M, dispute(id)).unwrap();
    assert_eq!(w.act(EA, resolve(id, 1, 999)), frozen);
    assert_eq!(w.act(M, Action::Abandon { ticket: id, memo: s(""), data: vec![] }), Err(Error::TokenLive));
    let t = w.tickets[&id].clone();
    assert!(t.disputed && t.proposer == M, "a refused step keeps nothing; the others were kept");
    w.l.push(ISSUER, &T::Freeze { token, addr: held, frozen: false }).unwrap();
    w.act(EA, resolve(id, 1, 999)).unwrap();
    closed(&w, token, id, 1000);
}

#[test]
fn a_cancelled_token_leaves_only_abandoning_which_removes_the_ticket() {
    let (mut w, token) = world();
    let id = w.deal(token, 1, 1000, 60);
    let abandon = || Action::Abandon { ticket: id, memo: s("gone"), data: vec![] };
    assert_eq!(w.act(M, abandon()), Err(Error::TokenLive));
    w.l.push(ISSUER, &T::Cancel { token, days: 0 }).unwrap();
    assert_eq!(w.act(M, release(id, 0)), Err(Error::Token(tokens2_core::Error::Cancelled)));
    assert_eq!(w.act(X, abandon()), Err(Error::NotParty));
    w.act(EA, abandon()).unwrap();
    assert!(w.tickets.is_empty() && w.index.is_empty());
    assert!(matches!(w.events.last(), Some(Event::Stepped { step: step::ABANDON, closed: true, .. })));
}

#[test]
fn the_issuer_taking_the_funds_leaves_a_ticket_that_closes_empty() {
    let (mut w, token) = world();
    let id = w.deal(token, 1, 1000, 60);
    let held = Addr::tagged(EC, N, KIND_HELD, id);
    w.l.push(ISSUER, &T::Transfer { token, from: held, to: Addr::own(ISSUER), amount: 1000, memo: s(""), data: vec![], flags: 0, terms: 0 }).unwrap();
    assert_eq!(w.act(M, release(id, 10)), Err(Error::MoreThanHeld));
    w.act(N, refund(id, 0)).unwrap();
    closed(&w, token, id, 0);
}

#[test]
fn a_token_whose_issuer_takes_a_fee_on_every_transfer_still_adds_up() {
    // The issuer's service takes one unit from the address the funds
    // leave, on every transfer, before letting it through. The escrow
    // reads the row and never trusts an amount.
    let mut l = MemLedger::default();
    l.accounts.extend([TOKENS, tokens2_core::model::SYMBOLS, EC, ISSUER, M, N, EA, X]);
    l.valid_data = |data| psio::pjson::lazy::validate(data).is_ok();
    let flags = tokens2_core::token_flag::ISSUER_SEES_ALL;
    let token = l.push(ISSUER, &T::Create { precision: 2, max_issued: 1_000_000, flags, may_proxy: proxy::TRANSFER }).unwrap().unwrap();
    l.push(ISSUER, &T::Mint { token, amount: 100_000, memo: s("") }).unwrap();
    l.push(M, &T::Accept { token }).unwrap();
    l.push(M, &T::SetState { token, state: tokens2_core::State::Accept }).unwrap();
    l.push(ISSUER, &T::Transfer { token, from: Addr::own(ISSUER), to: Addr::own(M), amount: 10_000, memo: s(""), data: vec![], flags: 0, terms: 0 }).unwrap();
    l.issuer_services.insert(
        ISSUER,
        tokens2_core::model::Handler::new(|l, token, ask| {
            if let tokens2_core::ledger::Ask::Transfer { from, .. } = ask {
                let fee = T::BaseTransfer { token, from: *from, to: Addr::own(ISSUER), amount: 1, memo: "fee".into(), data: vec![], flags: 0, terms: 0 };
                l.reenter(ISSUER, &fee)?;
            }
            Ok(tokens2_core::ledger::Reply::Continue)
        }),
    );
    l.push(ISSUER, &T::SetProxies { token, proxies: proxy::TRANSFER }).unwrap();
    let mut w = World { l, tickets: BTreeMap::new(), index: BTreeSet::new(), agents: BTreeMap::new(), events: vec![] };
    w.act(X, Action::Enable { token }).unwrap();
    w.act(EA, Action::Register { description: s("") }).unwrap();

    let id = w.deal(token, 1, 1000, 0);
    assert_eq!(w.held(token, id), 1000, "the fee came out of the buyer's balance");
    // A whole release: the fee comes out of the HELD row first, so
    // "all that is held" is no longer there; the token refuses, and
    // nothing is kept.
    assert_eq!(w.act(M, release(id, 0)), Err(Error::Token(tokens2_core::Error::Insufficient)));
    // A part leaves room for the fee.
    w.act(M, release(id, 400)).unwrap();
    assert_eq!((w.held(token, id), w.paid(token, N, id)), (599, 400));
    // A split: the seller's part, then WHAT IS LEFT to the buyer.
    w.act(M, dispute(id)).unwrap();
    assert_eq!(w.act(EA, resolve(id, 300, 299)), Err(Error::Token(tokens2_core::Error::Insufficient)));
    w.act(EA, resolve(id, 299, 300)).unwrap_err();
    // What works with this token: leave the fees in the row. The ticket
    // closes; what the issuer left behind is stray, and is the seller's.
    w.act(M, release(id, 598)).unwrap();
    assert!(w.tickets.contains_key(&id) && w.held(token, id) == 0);
    w.act(M, release(id, 0)).unwrap();
    assert!(w.tickets.is_empty());
    assert_eq!(w.paid(token, N, id), 998);
    w.l.check(token);
}

// ---- memo, data, events ----

#[test]
fn the_envelope_round_trips_fits_the_token_ledgers_limit_and_is_valid_pjson() {
    for (step, closed, disputed, len) in [(step::RELEASE, false, false, 0), (step::RESOLVE, true, true, 1), (step::CLAIM, true, false, MAX_USER_DATA)] {
        let e = Envelope { step, closed, disputed, by: u64::MAX - 3, held: u64::MAX, data: (0..len).map(|i| i as u8).collect() };
        let packed = envelope::pack(&e);
        assert!(packed.len() <= tokens2_core::MAX_DATA, "{} bytes", packed.len());
        assert!(psio::pjson::lazy::validate(&packed).is_ok());
        assert_eq!(envelope::unpack(&packed), Some(e));
    }
    // Not envelopes.
    assert_eq!(envelope::unpack(&[]), None);
    assert_eq!(envelope::unpack(&psio::pjson::to_pjson(&7u32)), None);
    assert_eq!(envelope::unpack(&psio::pjson::to_pjson(&b"EC".to_vec())), None);
    let mut other_version = b"EC".to_vec();
    other_version.extend([2u8; 19]);
    assert_eq!(envelope::unpack(&psio::pjson::to_pjson(&other_version)), None);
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
            (M, Action::Open { agent: EA, seller: N, token, nonce: 9, expires_in: 0, memo: memo.clone(), data: data.clone() }),
            (M, Action::Release { ticket: id, amount: 1, memo: memo.clone(), data: data.clone() }),
            (N, Action::Refund { ticket: id, amount: 1, memo: memo.clone(), data: data.clone() }),
            (M, Action::Dispute { ticket: id, memo: memo.clone(), data: data.clone() }),
            (M, Action::Propose { ticket: id, to_seller: 1, to_buyer: 999, memo: memo.clone(), data: data.clone() }),
            (M, Action::Withdraw { ticket: id, memo: memo.clone(), data: data.clone() }),
            (N, Action::Accept { ticket: id, to_seller: 1, to_buyer: 999, memo: memo.clone(), data: data.clone() }),
            (N, Action::Claim { ticket: id, memo: memo.clone(), data: data.clone() }),
            (EA, Action::Resolve { ticket: id, to_seller: 1, to_buyer: 999, memo: memo.clone(), data: data.clone() }),
            (M, Action::Abandon { ticket: id, memo, data }),
        ]
    };
    for (who, action) in with("", &long) {
        assert_eq!(w.act(who, action.clone()), Err(Error::DataTooLong), "{action:?}");
    }
    for (who, action) in with(&memo, &[]) {
        assert_eq!(w.act(who, action.clone()), Err(Error::MemoTooLong), "{action:?}");
    }
    // The most that is allowed goes through the token ledger's own check.
    w.act(M, Action::Release { ticket: id, amount: 1, memo: "m".repeat(MAX_MEMO), data: vec![1u8; MAX_USER_DATA] }).unwrap();
    assert_eq!(w.act(X, Action::Register { description: "d".repeat(MAX_DESCRIPTION + 1) }), Err(Error::DescriptionTooLong));
}

#[test]
fn a_funded_step_is_one_event_the_token_ledgers_transfer_with_the_memo_and_the_envelope() {
    let (mut w, token) = world();
    let id = w.deal(token, 1, 1000, 0);
    let (transfers, own) = (w.transfers().len(), w.events.len());
    w.act(M, release(id, 400)).unwrap();
    // ONE stored event for the movement: the token ledger's. The escrow
    // adds no history event of its own, only the small live notice.
    assert_eq!(w.transfers().len(), transfers + 1);
    assert_eq!(&w.events[own..], &[Event::Changed { ticket: id, readers: vec![M, N] }]);
    let (by, from, to, amount, memo, data) = w.transfers().pop().unwrap();
    assert_eq!((by, from, to, amount), (EC, Addr::tagged(EC, N, KIND_HELD, id), Addr::tagged(EC, N, KIND_PAYOUT, id), 400));
    assert_eq!(memo, "thanks");
    let e = envelope::step_of(EC, by, &from, &data).unwrap();
    assert_eq!(e, Envelope { step: step::RELEASE, closed: false, disputed: false, by: M, held: 600, data: vec![7] });

    // A split is two movements, so two events; the last one closes.
    w.act(N, dispute(id)).unwrap();
    let transfers = w.transfers().len();
    w.act(EA, resolve(id, 100, 500)).unwrap();
    assert_eq!(w.transfers().len(), transfers + 2);
    let steps = w.steps();
    let [.., (first, a, m1), (second, b, m2)] = &steps[..] else { panic!() };
    assert_eq!((first.step, first.closed, first.disputed, first.by, first.held, *a), (step::RESOLVE, false, true, EA, 500, 100));
    assert_eq!((second.step, second.closed, second.by, second.held, *b), (step::RESOLVE, true, EA, 0, 500));
    assert_eq!((m1.as_str(), m2.as_str()), ("half each", "half each"));
    // The live notice of a disputed ticket reaches the agent too.
    assert_eq!(w.events.last(), Some(&Event::Changed { ticket: id, readers: vec![M, N, EA] }));
}

#[test]
fn steps_that_move_nothing_are_the_escrows_own_events_and_the_agent_reads_from_the_dispute_on() {
    let (mut w, token) = world();
    let before = w.events.len();
    let id = w.deal(token, 1, 1000, 0);
    w.act(M, propose(id, 1, 999)).unwrap();
    w.act(M, withdraw(id)).unwrap();
    w.act(N, dispute(id)).unwrap();
    w.act(N, propose(id, 2, 998)).unwrap();
    let got: Vec<_> = w.events[before..]
        .iter()
        .map(|e| match e {
            Event::Stepped { ticket, by, step, closed, memo, .. } => (*step, *by, *closed, memo.clone(), ticket.readers(), ticket.proposer, ticket.to_seller),
            other => panic!("{other:?}"),
        })
        .collect();
    assert_eq!(
        got,
        vec![
            (step::OPEN, M, false, s("a bicycle"), vec![M, N], 0, 0),
            (step::PROPOSE, M, false, s("how about"), vec![M, N], M, 1),
            (step::WITHDRAW, M, false, s(""), vec![M, N], 0, 0),
            (step::DISPUTE, N, false, s("it never came"), vec![M, N, EA], 0, 0),
            (step::PROPOSE, N, false, s("how about"), vec![M, N, EA], N, 2),
        ]
    );
    // None of these made a transfer.
    assert_eq!(w.steps().len(), 0);
}

#[test]
fn a_forged_envelope_in_somebody_elses_transfer_is_not_a_step() {
    let (mut w, token) = world();
    let id = w.deal(token, 1, 1000, 0);
    let forged = envelope::pack(&Envelope { step: step::RELEASE, closed: true, disputed: false, by: M, held: 0, data: vec![] });
    let held = Addr::tagged(EC, N, KIND_HELD, id);
    // A stranger's deposit INTO the ticket's row, and a transfer between
    // its own addresses, both carrying a well-formed envelope.
    w.l.push(X, &T::Transfer { token, from: Addr::own(X), to: held, amount: 1, memo: s("release"), data: forged.clone(), flags: 0, terms: 0 }).unwrap();
    w.l.push(X, &T::Accept { token }).unwrap();
    let mine = Addr::tagged(X, X, KIND_HELD, id);
    w.l.push(X, &T::Transfer { token, from: Addr::own(X), to: mine, amount: 1, memo: s(""), data: forged.clone(), flags: 0, terms: 0 }).unwrap();
    w.l.push(X, &T::Transfer { token, from: mine, to: Addr::own(X), amount: 1, memo: s(""), data: forged.clone(), flags: 0, terms: 0 }).unwrap();
    assert!(envelope::unpack(&forged).is_some(), "by its form it is an envelope");
    assert_eq!(w.steps().len(), 0, "but no transfer the escrow did not send out of its HELD row is a step");
    assert_eq!(envelope::step_of(EC, X, &held, &forged), None);
    assert_eq!(envelope::step_of(EC, EC, &mine, &forged), None);
    assert_eq!(envelope::step_of(EC, EC, &Addr::tagged(EC, N, KIND_PAYOUT, id), &forged), None);
    // The escrow's own is.
    w.act(M, release(id, 0)).unwrap();
    assert_eq!(w.steps().len(), 1);
}

#[test]
fn memo_and_data_are_in_no_row() {
    let (mut w, token) = world();
    let id = w.deal(token, 1, 1000, 0);
    w.act(M, Action::Propose { ticket: id, to_seller: 1, to_buyer: 2, memo: s("SECRETMEMO"), data: b"SECRETDATA".to_vec() }).unwrap();
    w.act(M, Action::Release { ticket: id, amount: 10, memo: s("SECRETMEMO"), data: b"SECRETDATA".to_vec() }).unwrap();
    let state = format!("{:?} {:?} {:?} {:?}", w.tickets, w.index, w.agents.keys(), w.l.state);
    assert!(!state.contains("SECRET") && !state.contains(&format!("{:?}", b"SECRETDATA")), "{state}");
    // (They are in the events.)
    assert!(format!("{:?}", w.events).contains("SECRETMEMO"));
    assert!(w.transfers().iter().any(|t| t.4 == "SECRETMEMO"));
}

#[test]
fn agents_register_once_and_unregister() {
    let (mut w, _) = world();
    assert_eq!(w.act(EA, Action::Register { description: s("") }), Err(Error::AlreadyAgent));
    assert_eq!(w.act(X, Action::Unregister), Err(Error::NotAgent));
    w.act(X, Action::Register { description: s("x") }).unwrap();
    assert_eq!(w.events.last(), Some(&Event::AgentSet { agent: X, registered: true, description: s("x") }));
    w.act(X, Action::Unregister).unwrap();
    assert!(!w.is_agent(X));
}
