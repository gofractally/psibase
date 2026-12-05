//! The escrow on a simulated chain, with the real token service: every
//! path of a deal, the refusals, what is left in the tables, and the
//! token service's stored history of a ticket.

#![allow(non_snake_case)]

use crate::tables::*;
use crate::Wrapper;
use escrow_core::envelope;
use escrow_core::{step, KIND_FUNDING, KIND_HELD, KIND_RELEASED, TERMS_HELD};
use psibase::services::token_types::Precision;
use psibase::*;
use tokens2::Address;

const ESCROW: AccountNumber = Wrapper::SERVICE;
const T1: &str = "000102030405060708090a0b0c0d0e0f";
const T2: &str = "100102030405060708090a0b0c0d0e0f";
const T3: &str = "200102030405060708090a0b0c0d0e0f";
const T4: &str = "300102030405060708090a0b0c0d0e0f";

fn memo(text: &str) -> Memo {
    Memo::new(text.to_string()).unwrap()
}

struct Deal<'a> {
    chain: &'a Chain,
    token: u32,
    buyer: AccountNumber,
    seller: AccountNumber,
    agent: AccountNumber,
}

impl Deal<'_> {
    fn addr(&self, trustee: AccountNumber, beneficiary: AccountNumber, kind: u8, ticket: &str) -> Address {
        Address { trustee, beneficiary, kind, tag: ticket.to_string() }
    }
    /// What is at an address, asked by one of its parties.
    fn at(&self, asker: AccountNumber, address: Address) -> u64 {
        tokens2::Wrapper::push_from(self.chain, asker).getEscrow(self.token, address).get().unwrap().value
    }
    fn held(&self, ticket: &str) -> u64 {
        self.at(self.seller, self.addr(ESCROW, self.seller, KIND_HELD, ticket))
    }
    fn released(&self, party: AccountNumber, ticket: &str) -> u64 {
        self.at(party, self.addr(ESCROW, party, KIND_RELEASED, ticket))
    }
    fn balance(&self, account: AccountNumber) -> u64 {
        tokens2::Wrapper::push_from(self.chain, account).getBalance(self.token, account).get().unwrap().value
    }
    /// The buyer's two actions of an opening.
    fn open(&self, ticket: &str, amount: u64, term: u32) -> Option<String> {
        let funding = self.addr(self.buyer, ESCROW, KIND_FUNDING, ticket);
        tokens2::Wrapper::push_from(self.chain, self.buyer)
            .transfer(self.token, Address::own(self.buyer), funding, amount.into(), memo("set aside"), vec![], 0, 0)
            .get()
            .unwrap();
        Wrapper::push_from(self.chain, self.buyer)
            .open(ticket.to_string(), self.agent, self.seller, self.token, amount.into(), term, memo("a bicycle"), vec![])
            .trace
            .error_text()
    }
    /// A party takes what was released to it into its balance.
    fn collect(&self, party: AccountNumber, ticket: &str) -> u64 {
        let amount = self.released(party, ticket);
        let t = tokens2::Wrapper::push_from(self.chain, party);
        let _ = t.accept(self.token).trace.error_text();
        t.transfer(self.token, self.addr(ESCROW, party, KIND_RELEASED, ticket), Address::own(party), amount.into(), memo(""), vec![], 0, 0).get().unwrap();
        amount
    }
    fn tickets(&self) -> Vec<TicketRow> {
        self.chain.open::<_, TicketTable>().get_index_pk().iter().collect()
    }
    fn index(&self) -> usize {
        self.chain.open::<_, ByPartyTable>().get_index_pk().iter().count()
    }
}

fn err(r: ChainEmptyResult) -> String {
    r.trace.error_text().unwrap_or_default()
}

fn setup(chain: &Chain) -> Result<Deal<'_>, psibase::Error> {
    let (alice, bob, carol, dave, issuer) = (account!("alice"), account!("bob"), account!("carol"), account!("dave"), account!("mint"));
    for account in [alice, bob, carol, dave, issuer] {
        chain.new_account(account)?;
    }
    let t = tokens2::Wrapper::push_from(chain, issuer);
    let token = t.create(Precision::new(2).unwrap(), 1_000_000.into()).get()?;
    t.mint(token, 100_000.into(), memo("")).get()?;
    for account in [alice, dave] {
        let a = tokens2::Wrapper::push_from(chain, account);
        a.accept(token).get()?;
        a.setState(token, 1).get()?;
        t.transfer(token, Address::own(issuer), Address::own(account), 10_000.into(), memo(""), vec![], 0, 0).get()?;
    }
    Wrapper::push_from(chain, carol).register("fair and slow".to_string()).get()?;
    Ok(Deal { chain, token, buyer: alice, seller: bob, agent: carol })
}

#[psibase::test_case(packages("Tokens2", "Escrow"))]
fn a_deal_released_in_parts_collected_and_finished(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let d = setup(&chain)?;
    let (alice, bob, carol, dave) = (d.buyer, d.seller, d.agent, account!("dave"));
    let e = |who| Wrapper::push_from(&chain, who);

    assert_eq!(d.open(T1, 1000, 0), None);
    assert_eq!((d.held(T1), d.balance(alice)), (1000, 9000));
    assert_eq!(d.at(alice, d.addr(alice, ESCROW, KIND_FUNDING, T1)), 0, "the escrow took what was set aside");
    let rows = d.tickets();
    assert_eq!(rows.len(), 1);
    assert_eq!((rows[0].buyer, rows[0].seller, rows[0].agent, rows[0].token, rows[0].disputed), (alice, bob, carol, d.token, false));
    assert_eq!(d.index(), 3);

    // The row is only the escrow's to withdraw: not the seller's, the buyer's, a stranger's.
    let held = d.addr(ESCROW, bob, KIND_HELD, T1);
    tokens2::Wrapper::push_from(&chain, bob).accept(d.token).get()?;
    for who in [bob, alice, dave] {
        let take = tokens2::Wrapper::push_from(&chain, who).transfer(d.token, held.clone(), Address::own(who), 1.into(), memo(""), vec![], 0, 0);
        assert!(take.trace.error_text().is_some(), "{who}");
    }
    // An id that is taken is refused, and the funds set aside stay the buyer's.
    assert!(d.open(T1, 5, 0).unwrap().contains("this ticket exists"));
    assert_eq!(d.at(alice, d.addr(alice, ESCROW, KIND_FUNDING, T1)), 5);

    // The wrong sender, at every step.
    assert!(err(e(bob).release(T1.into(), 1.into(), memo(""), vec![])).contains("only the buyer"));
    assert!(err(e(carol).release(T1.into(), 1.into(), memo(""), vec![])).contains("only the buyer"));
    assert!(err(e(alice).refund(T1.into(), 1.into(), memo(""), vec![])).contains("only the seller"));
    assert!(err(e(alice).claim(T1.into(), memo(""), vec![])).contains("only the seller"));
    assert!(err(e(bob).claim(T1.into(), memo(""), vec![])).contains("has not expired"));
    assert!(err(e(carol).resolve(T1.into(), 500.into(), 500.into(), memo(""), vec![])).contains("not disputed"));
    assert!(err(e(dave).dispute(T1.into(), memo(""), vec![])).contains("only the buyer or the seller"));
    assert!(err(e(bob).reclaim(T1.into(), memo(""), vec![])).contains("only the buyer"));
    assert!(err(e(alice).reclaim(T1.into(), memo(""), vec![])).contains("nothing was released"));
    assert!(err(e(alice).release(T1.into(), 1001.into(), memo(""), vec![])).contains("more than is held"));
    assert!(err(e(alice).release(T2.into(), 1.into(), memo(""), vec![])).contains("no such ticket"));
    assert!(err(e(alice).release("xyz".into(), 1.into(), memo(""), vec![])).contains("no such ticket"));
    assert!(err(e(alice).release(T1.into(), 1.into(), memo(""), vec![1; 201])).contains("data is too long"));
    assert!(err(e(dave).finish(T1.into())).contains("still held"));

    // Released in parts; the seller collects; anyone finishes.
    e(alice).release(T1.into(), 300.into(), memo("first half"), vec![1, 2, 3]).get()?;
    assert_eq!((d.held(T1), d.released(bob, T1)), (700, 300));
    e(alice).release(T1.into(), 0.into(), memo("the rest"), vec![]).get()?;
    assert_eq!((d.held(T1), d.released(bob, T1)), (0, 1000));
    assert_eq!(d.tickets().len(), 1, "not complete until collected");
    assert!(err(e(dave).finish(T1.into())).contains("uncollected"));
    assert_eq!(d.collect(bob, T1), 1000);
    assert_eq!(d.balance(bob), 1000);
    e(dave).finish(T1.into()).get()?;
    // NOTHING OF A FINISHED TICKET IS LEFT.
    assert_eq!((d.tickets().len(), d.index()), (0, 0));
    assert_eq!(d.balance(ESCROW), 0);
    Ok(())
}

#[psibase::test_case(packages("Tokens2", "Escrow"))]
fn refund_dispute_resolution_settlement_and_the_two_deadlines(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let d = setup(&chain)?;
    let (alice, bob, carol) = (d.buyer, d.seller, d.agent);
    let e = |who| Wrapper::push_from(&chain, who);

    // A refund, whole: closed at once (the seller has nothing to collect).
    assert_eq!(d.open(T1, 1000, 0), None);
    e(bob).refund(T1.into(), 250.into(), memo("part"), vec![]).get()?;
    e(bob).refund(T1.into(), 0.into(), memo("all"), vec![]).get()?;
    assert_eq!((d.released(alice, T1), d.tickets().len(), d.index()), (1000, 0, 0));
    assert_eq!(d.collect(alice, T1), 1000);

    // A dispute, resolved by the agent.
    assert_eq!(d.open(T2, 1000, 0), None);
    e(alice).dispute(T2.into(), memo("it never came"), vec![]).get()?;
    assert!(d.tickets()[0].disputed);
    assert!(err(e(bob).dispute(T2.into(), memo(""), vec![])).contains("is disputed"));
    assert!(err(e(alice).resolve(T2.into(), 500.into(), 500.into(), memo(""), vec![])).contains("only the ticket's agent"));
    assert!(err(e(carol).resolve(T2.into(), 500.into(), 501.into(), memo(""), vec![])).contains("add up"));
    e(carol).resolve(T2.into(), 700.into(), 300.into(), memo("mostly delivered"), vec![]).get()?;
    assert_eq!((d.held(T2), d.released(bob, T2), d.released(alice, T2)), (0, 700, 300));
    // The party that has NOT accepted the token (bob) is paid all the same, and collects after accepting.
    assert_eq!(d.collect(bob, T2), 700);
    e(carol).finish(T2.into()).get()?;
    assert_eq!(d.tickets().len(), 0);

    // A settlement: one proposes, the other accepts.
    assert_eq!(d.open(T3, 1000, 0), None);
    e(bob).propose(T3.into(), 600.into(), 400.into(), memo("how about"), vec![]).get()?;
    assert!(err(e(bob).accept(T3.into(), 600.into(), 400.into(), memo(""), vec![])).contains("the other party"));
    assert!(err(e(alice).accept(T3.into(), 500.into(), 500.into(), memo(""), vec![])).contains("not the settlement proposed"));
    assert!(err(e(alice).withdraw(T3.into(), memo(""), vec![])).contains("only its proposer"));
    e(bob).withdraw(T3.into(), memo(""), vec![]).get()?;
    assert!(err(e(alice).accept(T3.into(), 600.into(), 400.into(), memo(""), vec![])).contains("no settlement"));
    e(alice).propose(T3.into(), 0.into(), 1000.into(), memo("all back"), vec![]).get()?;
    e(bob).accept(T3.into(), 0.into(), 1000.into(), memo("fine"), vec![]).get()?;
    assert_eq!((d.released(alice, T3), d.tickets().len()), (1000, 0));

    // The expiry: the seller claims what is held; then its time to
    // collect runs, and the buyer takes back what it did not collect.
    assert_eq!(d.open(T4, 1000, 30), None);
    assert!(err(e(bob).claim(T4.into(), memo(""), vec![])).contains("has not expired"));
    chain.start_block_after(MicroSeconds::from_ticks(31_000_000));
    assert!(err(e(alice).dispute(T4.into(), memo(""), vec![])).contains("has expired"));
    e(bob).claim(T4.into(), memo("mine now"), vec![]).get()?;
    assert_eq!((d.held(T4), d.released(bob, T4)), (0, 1000));
    assert!(err(e(alice).reclaim(T4.into(), memo(""), vec![])).contains("may still collect"));
    chain.start_block_after(MicroSeconds::from_ticks(31_000_000));
    e(alice).reclaim(T4.into(), memo("never collected"), vec![]).get()?;
    assert_eq!((d.released(bob, T4), d.released(alice, T4), d.tickets().len(), d.index()), (0, 1000, 0, 0));
    assert_eq!(d.balance(ESCROW), 0);
    Ok(())
}

#[psibase::test_case(packages("Tokens2", "Escrow"))]
fn the_stored_history_of_a_ticket_is_one_transfer_per_funded_step_with_its_envelope(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let d = setup(&chain)?;
    let (alice, bob, carol) = (d.buyer, d.seller, d.agent);
    let e = |who| Wrapper::push_from(&chain, who);
    assert_eq!(d.open(T1, 1000, 0), None);
    e(alice).release(T1.into(), 300.into(), memo("first half"), vec![1, 2, 3]).get()?;
    e(bob).dispute(T1.into(), memo("where is the rest"), vec![]).get()?;
    e(carol).resolve(T1.into(), 200.into(), 500.into(), memo("split"), vec![]).get()?;
    // A forgery: the seller deposits into its own released row with a well-formed envelope.
    let forged = envelope::pack(&envelope::Envelope { step: step::RELEASE, closed: true, disputed: false, by: alice.value, held: 0, buyer: alice.value, agent: carol.value, expires: 0, data: vec![] });
    d.collect(bob, T1);
    tokens2::Wrapper::push_from(&chain, bob)
        .transfer(d.token, Address::own(bob), d.addr(ESCROW, bob, KIND_RELEASED, T1), 1.into(), memo("forged"), forged, 0, 0)
        .get()?;
    chain.finish_block();

    // The seller reads the token service's history of the ticket's rows (it is their beneficiary).
    let login = chain.login(bob, tokens2::Wrapper::SERVICE)?;
    let mut steps = Vec::new();
    let mut all = 0;
    for kind in [KIND_HELD, KIND_RELEASED] {
        let query = format!(
            "query {{ history(user: \"bob\", tokenId: {}, trustee: \"escrow\", kind: {kind}, tag: \"{T1}\", last: 50) {{ edges {{ node {{ a b c d fromKind toKind amount memo data by }} }} }} }}",
            d.token
        );
        let reply: serde_json::Value = chain.graphql_auth(tokens2::Wrapper::SERVICE, &query, &login)?;
        assert!(reply.get("errors").is_none(), "{reply}");
        for edge in reply["data"]["history"]["edges"].as_array().unwrap() {
            let node = &edge["node"];
            // Each movement out of HELD is listed under both rows: count it once, where the funds arrive.
            if node["toKind"].as_u64() != Some(u64::from(kind)) || node["c"] != "escrow" {
                continue;
            }
            all += 1;
            let account = |f: &str| AccountNumber::from_exact(node[f].as_str().unwrap()).unwrap().value;
            let addr = |t: &str, b: &str, k: &str| escrow_core::Addr::tagged(account(t), account(b), node[k].as_u64().unwrap() as u8, 1);
            let hex = node["data"].as_str().unwrap();
            let data: Vec<u8> = (0..hex.len() / 2).map(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).unwrap()).collect();
            if let Some(found) = envelope::step_of(ESCROW.value, account("by"), &addr("a", "b", "fromKind"), &addr("c", "d", "toKind"), &data) {
                steps.push((found.step, found.by, node["amount"].as_str().map(|s| s.to_string()).unwrap_or_else(|| node["amount"].to_string()), node["memo"].as_str().unwrap().to_string(), found.data));
            }
        }
    }
    // ONE EVENT PER FUNDED STEP that the seller is a party of: the pull,
    // the release, the seller's part of the split. The forgery is there
    // as a transfer and is not a step.
    assert_eq!(all, 4, "{steps:?}");
    let got: Vec<(u8, u64, &str)> = steps.iter().map(|s| (s.0, s.1, s.3.as_str())).collect();
    assert_eq!(got, vec![(step::OPEN, alice.value, "a bicycle"), (step::RELEASE, alice.value, "first half"), (step::RESOLVE, carol.value, "split")]);
    assert_eq!(steps[1].4, vec![1, 2, 3]);
    // The HELD row opened on the escrow's terms: nobody but the escrow withdrew from it.
    assert_eq!(TERMS_HELD, 1);
    Ok(())
}
