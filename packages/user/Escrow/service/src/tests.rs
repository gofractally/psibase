//! The escrow on a simulated chain, with the real token service: every
//! path of a deal, the refusals, what is left in the tables, and the
//! token service's stored history of a ticket.

#![allow(non_snake_case)]

use crate::tables::*;
use crate::Wrapper;
use escrow_core::envelope;
use escrow_core::{step, KIND_FUNDING, KIND_HELD, KIND_RELEASED, TERMS_HELD};
use psibase::services::token_types::Precision;
use psibase::services::tokens::{Kind, Tag, Terms, TransferFlags};
use psibase::*;
use tokens::Address;

const ESCROW: AccountNumber = Wrapper::SERVICE;
const T1: &str = "000102030405060708090a0b0c0d0e0f";
const T2: &str = "100102030405060708090a0b0c0d0e0f";
const T3: &str = "200102030405060708090a0b0c0d0e0f";
const T4: &str = "300102030405060708090a0b0c0d0e0f";

fn memo(text: &str) -> Memo {
    Memo::new(text.to_string()).unwrap()
}

struct Deal<'a> {
    /// The numbers the escrow gave the tickets a test opened, by the
    /// name (`T1` ..) the test knows each by. A name never opened is a
    /// number no ticket has.
    ids: std::cell::RefCell<std::collections::HashMap<String, u64>>,
    chain: &'a Chain,
    token: u32,
    buyer: AccountNumber,
    seller: AccountNumber,
    agent: AccountNumber,
}

impl Deal<'_> {
    fn addr(
        &self,
        trustee: AccountNumber,
        beneficiary: AccountNumber,
        kind: u8,
        ticket: &str,
    ) -> Address {
        Address {
            trustee,
            beneficiary,
            kind: Kind(kind),
            tag: Tag(self.id(ticket)),
        }
    }
    fn id(&self, name: &str) -> u64 {
        self.ids
            .borrow()
            .get(name)
            .copied()
            .unwrap_or(1_000_000 + u64::from(Self::seed(name)))
    }
    /// The seed a test's ticket name stands for, and the buyer's funding address under it.
    fn seed(name: &str) -> u32 {
        u32::from_str_radix(&name[..2], 16).unwrap() / 16 + 1
    }
    fn funding(&self, name: &str) -> Address {
        Address {
            trustee: self.buyer,
            beneficiary: ESCROW,
            kind: Kind(KIND_FUNDING),
            tag: Tag(u64::from(Self::seed(name))),
        }
    }
    /// What is at an address, asked by one of its parties.
    fn at(&self, asker: AccountNumber, address: Address) -> u64 {
        tokens::Wrapper::push_from(self.chain, asker)
            .getEscrow(self.token, address)
            .get()
            .unwrap()
            .amount
            .value
    }
    fn held(&self, ticket: &str) -> u64 {
        self.at(
            self.seller,
            self.addr(ESCROW, self.seller, KIND_HELD, ticket),
        )
    }
    fn released(&self, party: AccountNumber, ticket: &str) -> u64 {
        self.at(party, self.addr(ESCROW, party, KIND_RELEASED, ticket))
    }
    fn balance(&self, account: AccountNumber) -> u64 {
        tokens::Wrapper::push_from(self.chain, account)
            .getBalance(self.token, account)
            .get()
            .unwrap()
            .value
    }
    /// The buyer's two actions of an opening.
    fn open(&self, ticket: &str, amount: u64, term: u32) -> Option<String> {
        tokens::Wrapper::push_from(self.chain, self.buyer)
            .transfer(
                self.token,
                Address::own(self.buyer),
                self.funding(ticket),
                amount.into(),
                memo("set aside"),
                vec![],
                TransferFlags(0),
                Terms(0),
            )
            .get()
            .unwrap();
        let opened = Wrapper::push_from(self.chain, self.buyer).open(
            Self::seed(ticket),
            self.agent,
            self.seller,
            self.token,
            amount.into(),
            term,
            memo("a bicycle"),
            vec![],
        );
        if let Some(error) = opened.trace.error_text() {
            return Some(error);
        }
        // THE NUMBER IS THE ACTION'S RESULT: the escrow counted it.
        self.ids
            .borrow_mut()
            .insert(ticket.to_string(), opened.get().unwrap());
        None
    }
    /// A party takes what was released to it into its balance.
    fn collect(&self, party: AccountNumber, ticket: &str) -> u64 {
        let amount = self.released(party, ticket);
        let t = tokens::Wrapper::push_from(self.chain, party);
        let _ = t.accept(self.token).trace.error_text();
        t.transfer(
            self.token,
            self.addr(ESCROW, party, KIND_RELEASED, ticket),
            Address::own(party),
            amount.into(),
            memo(""),
            vec![],
            TransferFlags(0),
            Terms(0),
        )
        .get()
        .unwrap();
        amount
    }
    fn tickets(&self) -> Vec<TicketRow> {
        self.chain
            .open::<_, TicketTable>()
            .get_index_pk()
            .iter()
            .collect()
    }
    /// The escrow's count of the tickets it ever opened.
    fn count(&self) -> u64 {
        self.chain
            .open::<_, CountTable>()
            .get_index_pk()
            .get(&())
            .map_or(0, |row| row.count)
    }
    /// The open tickets `creator` opened under `seed`: the display index
    /// the query `opened` reads.
    fn by_seed(&self, creator: AccountNumber, seed: u32) -> Vec<u64> {
        self.chain
            .open::<_, BySeedTable>()
            .get_index_pk()
            .range((creator, seed, 0)..=(creator, seed, u64::MAX))
            .map(|row| row.id)
            .collect()
    }
    fn seeds(&self) -> usize {
        self.chain
            .open::<_, BySeedTable>()
            .get_index_pk()
            .iter()
            .count()
    }
    fn index(&self) -> usize {
        self.chain
            .open::<_, ByPartyTable>()
            .get_index_pk()
            .iter()
            .count()
    }
}

fn err(r: ChainEmptyResult) -> String {
    r.trace.error_text().unwrap_or_default()
}

fn setup(chain: &Chain) -> Result<Deal<'_>, psibase::Error> {
    let (alice, bob, carol, dave, issuer) = (
        account!("alice"),
        account!("bob"),
        account!("carol"),
        account!("dave"),
        account!("mint"),
    );
    for account in [alice, bob, carol, dave, issuer] {
        chain.new_account(account)?;
    }
    let t = tokens::Wrapper::push_from(chain, issuer);
    let token = t
        .create(Precision::new(2).unwrap(), 1_000_000.into())
        .get()?;
    t.mint(token, 100_000.into(), memo("")).get()?;
    for account in [alice, dave] {
        let a = tokens::Wrapper::push_from(chain, account);
        a.accept(token).get()?;
        a.setState(token, 1).get()?;
        t.transfer(
            token,
            Address::own(issuer),
            Address::own(account),
            10_000.into(),
            memo(""),
            vec![],
            TransferFlags(0),
            Terms(0),
        )
        .get()?;
    }
    Wrapper::push_from(chain, carol)
        .register("fair and slow".to_string())
        .get()?;
    Ok(Deal {
        ids: Default::default(),
        chain,
        token,
        buyer: alice,
        seller: bob,
        agent: carol,
    })
}

#[psibase::test_case(packages("Tokens", "Escrow"))]
fn a_deal_released_in_parts_collected_and_finished(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let d = setup(&chain)?;
    let (alice, bob, carol, dave) = (d.buyer, d.seller, d.agent, account!("dave"));
    let e = |who| Wrapper::push_from(&chain, who);

    assert_eq!(d.open(T1, 1000, 0), None);
    #[allow(unused_variables)]
    let t1 = d.id(T1);
    assert_eq!((d.held(T1), d.balance(alice)), (1000, 9000));
    assert_eq!(
        d.at(alice, d.funding(T1)),
        0,
        "the escrow took what was set aside"
    );
    let rows = d.tickets();
    assert_eq!(rows.len(), 1);
    assert_eq!(
        (
            rows[0].buyer,
            rows[0].seller,
            rows[0].agent,
            rows[0].token,
            rows[0].disputed
        ),
        (alice, bob, carol, d.token, false)
    );
    assert_eq!(d.index(), 3);

    // The row is only the escrow's to withdraw: not the seller's, the buyer's, a stranger's.
    let held = d.addr(ESCROW, bob, KIND_HELD, T1);
    tokens::Wrapper::push_from(&chain, bob)
        .accept(d.token)
        .get()?;
    for who in [bob, alice, dave] {
        let take = tokens::Wrapper::push_from(&chain, who).transfer(
            d.token,
            held.clone(),
            Address::own(who),
            1.into(),
            memo(""),
            vec![],
            TransferFlags(0),
            Terms(0),
        );
        assert!(take.trace.error_text().is_some(), "{who}");
    }
    // THE NUMBER: the escrow's count, never 0, the row's key; who created
    // the ticket and under what seed are members of the row.
    assert!(t1 != 0);
    assert_eq!(
        (rows[0].id, rows[0].buyer, rows[0].seed),
        (t1, alice, Deal::seed(T1))
    );
    assert_eq!(d.count(), t1);
    assert_eq!(d.by_seed(alice, Deal::seed(T1)), vec![t1]);

    // The wrong sender, at every step.
    assert!(err(e(bob).release(d.id(T1), 1.into(), memo(""), vec![])).contains("only the buyer"));
    assert!(err(e(carol).release(d.id(T1), 1.into(), memo(""), vec![])).contains("only the buyer"));
    assert!(err(e(alice).refund(d.id(T1), 1.into(), memo(""), vec![])).contains("only the seller"));
    assert!(err(e(alice).claim(d.id(T1), memo(""), vec![])).contains("only the seller"));
    assert!(err(e(bob).claim(d.id(T1), memo(""), vec![])).contains("has not expired"));
    assert!(
        err(e(carol).resolve(d.id(T1), 500.into(), 500.into(), memo(""), vec![]))
            .contains("not disputed")
    );
    assert!(
        err(e(dave).dispute(d.id(T1), memo(""), vec![])).contains("only the buyer or the seller")
    );
    assert!(err(e(bob).reclaim(d.id(T1), memo(""), vec![])).contains("only the buyer"));
    assert!(err(e(alice).reclaim(d.id(T1), memo(""), vec![])).contains("nothing was released"));
    assert!(
        err(e(alice).release(d.id(T1), 1001.into(), memo(""), vec![]))
            .contains("more than is held")
    );
    assert!(err(e(alice).release(d.id(T2), 1.into(), memo(""), vec![])).contains("no such ticket"));
    assert!(err(e(alice).release(0, 1.into(), memo(""), vec![])).contains("no such ticket"));
    assert!(
        err(e(alice).release(d.id(T1), 1.into(), memo(""), vec![1; 201]))
            .contains("data is too long")
    );
    assert!(err(e(dave).finish(d.id(T1))).contains("still held"));

    // Released in parts; the seller collects; anyone finishes.
    e(alice)
        .release(d.id(T1), 300.into(), memo("first half"), vec![1, 2, 3])
        .get()?;
    assert_eq!((d.held(T1), d.released(bob, T1)), (700, 300));
    e(alice)
        .release(d.id(T1), 0.into(), memo("the rest"), vec![])
        .get()?;
    assert_eq!((d.held(T1), d.released(bob, T1)), (0, 1000));
    assert_eq!(d.tickets().len(), 1, "not complete until collected");
    assert!(err(e(dave).finish(d.id(T1))).contains("uncollected"));
    assert_eq!(d.collect(bob, T1), 1000);
    assert_eq!(d.balance(bob), 1000);
    e(dave).finish(d.id(T1)).get()?;
    // NOTHING OF A FINISHED TICKET IS LEFT.
    assert_eq!((d.tickets().len(), d.index(), d.seeds()), (0, 0, 0));
    assert_eq!(d.balance(ESCROW), 0);
    // (But its number: the count stays, so the number is not given again.)
    assert_eq!(d.count(), t1);
    Ok(())
}

#[psibase::test_case(packages("Tokens", "Escrow"))]
fn refund_dispute_resolution_settlement_and_the_two_deadlines(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let d = setup(&chain)?;
    let (alice, bob, carol) = (d.buyer, d.seller, d.agent);
    let e = |who| Wrapper::push_from(&chain, who);

    // A refund, whole: closed at once (the seller has nothing to collect).
    assert_eq!(d.open(T1, 1000, 0), None);
    #[allow(unused_variables)]
    let t1 = d.id(T1);
    e(bob)
        .refund(d.id(T1), 250.into(), memo("part"), vec![])
        .get()?;
    e(bob)
        .refund(d.id(T1), 0.into(), memo("all"), vec![])
        .get()?;
    assert_eq!(
        (d.released(alice, T1), d.tickets().len(), d.index()),
        (1000, 0, 0)
    );
    assert_eq!(d.collect(alice, T1), 1000);

    // A dispute, resolved by the agent.
    assert_eq!(d.open(T2, 1000, 0), None);
    e(alice)
        .dispute(d.id(T2), memo("it never came"), vec![])
        .get()?;
    assert!(d.tickets()[0].disputed);
    assert!(err(e(bob).dispute(d.id(T2), memo(""), vec![])).contains("is disputed"));
    assert!(
        err(e(alice).resolve(d.id(T2), 500.into(), 500.into(), memo(""), vec![]))
            .contains("only the ticket's agent")
    );
    assert!(
        err(e(carol).resolve(d.id(T2), 500.into(), 501.into(), memo(""), vec![]))
            .contains("add up")
    );
    e(carol)
        .resolve(
            d.id(T2),
            700.into(),
            300.into(),
            memo("mostly delivered"),
            vec![],
        )
        .get()?;
    assert_eq!(
        (d.held(T2), d.released(bob, T2), d.released(alice, T2)),
        (0, 700, 300)
    );
    // The party that has NOT accepted the token (bob) is paid all the same, and collects after accepting.
    assert_eq!(d.collect(bob, T2), 700);
    e(carol).finish(d.id(T2)).get()?;
    assert_eq!(d.tickets().len(), 0);

    // A settlement: one proposes, the other accepts.
    assert_eq!(d.open(T3, 1000, 0), None);
    e(bob)
        .propose(d.id(T3), 600.into(), 400.into(), memo("how about"), vec![])
        .get()?;
    assert!(
        err(e(bob).accept(d.id(T3), 600.into(), 400.into(), memo(""), vec![]))
            .contains("the other party")
    );
    assert!(
        err(e(alice).accept(d.id(T3), 500.into(), 500.into(), memo(""), vec![]))
            .contains("not the settlement proposed")
    );
    assert!(err(e(alice).withdraw(d.id(T3), memo(""), vec![])).contains("only its proposer"));
    e(bob).withdraw(d.id(T3), memo(""), vec![]).get()?;
    assert!(
        err(e(alice).accept(d.id(T3), 600.into(), 400.into(), memo(""), vec![]))
            .contains("no settlement")
    );
    e(alice)
        .propose(d.id(T3), 0.into(), 1000.into(), memo("all back"), vec![])
        .get()?;
    e(bob)
        .accept(d.id(T3), 0.into(), 1000.into(), memo("fine"), vec![])
        .get()?;
    assert_eq!((d.released(alice, T3), d.tickets().len()), (1000, 0));

    // The expiry: the seller claims what is held; then its time to
    // collect runs, and the buyer takes back what it did not collect.
    assert_eq!(d.open(T4, 1000, 30), None);
    assert!(err(e(bob).claim(d.id(T4), memo(""), vec![])).contains("has not expired"));
    chain.start_block_after(MicroSeconds::from_ticks(31_000_000));
    assert!(err(e(alice).dispute(d.id(T4), memo(""), vec![])).contains("has expired"));
    e(bob).claim(d.id(T4), memo("mine now"), vec![]).get()?;
    assert_eq!((d.held(T4), d.released(bob, T4)), (0, 1000));
    assert!(err(e(alice).reclaim(d.id(T4), memo(""), vec![])).contains("may still collect"));
    chain.start_block_after(MicroSeconds::from_ticks(31_000_000));
    e(alice)
        .reclaim(d.id(T4), memo("never collected"), vec![])
        .get()?;
    assert_eq!(
        (
            d.released(bob, T4),
            d.released(alice, T4),
            d.tickets().len(),
            d.index()
        ),
        (0, 1000, 0, 0)
    );
    assert_eq!(d.balance(ESCROW), 0);
    Ok(())
}

#[psibase::test_case(packages("Tokens", "Escrow"))]
fn the_stored_history_of_a_ticket_is_one_transfer_per_funded_step_with_its_envelope(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let d = setup(&chain)?;
    let (alice, bob, carol) = (d.buyer, d.seller, d.agent);
    let e = |who| Wrapper::push_from(&chain, who);
    assert_eq!(d.open(T1, 1000, 0), None);
    #[allow(unused_variables)]
    let t1 = d.id(T1);
    e(alice)
        .release(d.id(T1), 300.into(), memo("first half"), vec![1, 2, 3])
        .get()?;
    d.collect(bob, T1);
    e(bob)
        .dispute(d.id(T1), memo("where is the rest"), vec![])
        .get()?;
    e(carol)
        .resolve(d.id(T1), 200.into(), 500.into(), memo("split"), vec![])
        .get()?;
    // A forgery: the seller deposits into its own released row (which
    // exists: a beneficiary cannot open one) with a well-formed envelope.
    let forged = envelope::pack(&envelope::Envelope {
        step: step::RELEASE,
        closed: true,
        disputed: false,
        by: alice.value,
        held: 0,
        buyer: alice.value,
        agent: carol.value,
        expires: 0,
        data: vec![],
    });
    tokens::Wrapper::push_from(&chain, bob)
        .transfer(
            d.token,
            Address::own(bob),
            d.addr(ESCROW, bob, KIND_RELEASED, T1),
            1.into(),
            memo("forged"),
            forged,
            TransferFlags(0),
            Terms(0),
        )
        .get()?;
    chain.finish_block();

    // The seller reads its own history of the token from the token service
    // (which takes no filter) and keeps the movements into the ticket's
    // rows, of which it is the beneficiary.
    let login = chain.login(bob, tokens::Wrapper::SERVICE)?;
    let mut steps = Vec::new();
    let mut all = 0;
    for kind in [KIND_HELD, KIND_RELEASED] {
        let query = format!(
            "query {{ history(user: \"bob\", tokenId: {}, last: 50) {{ edges {{ node {{ seq transfer {{ from to amount memo data by }} }} }} }} }}",
            d.token
        );
        let reply: serde_json::Value =
            chain.graphql_auth(tokens::Wrapper::SERVICE, &query, &login)?;
        assert!(reply.get("errors").is_none(), "{reply}");
        // (The token service answers a page newest first: read here in
        // the order things happened.)
        for edge in reply["data"]["history"]["edges"]
            .as_array()
            .unwrap()
            .iter()
            .rev()
        {
            let node = &edge["node"]["transfer"];
            // Each movement out of HELD is listed under both rows: count it once, where the funds arrive.
            if node["to"]["kind"].as_u64() != Some(u64::from(kind))
                || node["to"]["trustee"] != "escrow"
                || node["to"]["beneficiary"] != "bob"
                || node["to"]["tag"].as_str() != Some(t1.to_string().as_str())
            {
                continue;
            }
            all += 1;
            let account = |name: &serde_json::Value| {
                AccountNumber::from_exact(name.as_str().unwrap())
                    .unwrap()
                    .value
            };
            let addr = |side: &str| {
                escrow_core::Addr::tagged(
                    account(&node[side]["trustee"]),
                    account(&node[side]["beneficiary"]),
                    node[side]["kind"].as_u64().unwrap() as u8,
                    1,
                )
            };
            // (The token service's `TransferData` in an answer written
            // as text: the list of the bytes' numbers.)
            let data: Vec<u8> = node["data"]
                .as_array()
                .unwrap()
                .iter()
                .map(|b| u8::try_from(b.as_u64().unwrap()).unwrap())
                .collect();
            if let Some(found) = envelope::step_of(
                ESCROW.value,
                account(&node["by"]),
                &addr("from"),
                &addr("to"),
                &data,
            ) {
                steps.push((
                    found.step,
                    found.by,
                    node["amount"]
                        .as_str()
                        .map(|s| s.to_string())
                        .unwrap_or_else(|| node["amount"].to_string()),
                    node["memo"].as_str().unwrap().to_string(),
                    found.data,
                ));
            }
        }
    }
    // ONE EVENT PER FUNDED STEP that the seller is a party of: the pull,
    // the release, the seller's part of the split. The forgery is there
    // as a transfer and is not a step.
    assert_eq!(all, 4, "{steps:?}");
    let got: Vec<(u8, u64, &str)> = steps.iter().map(|s| (s.0, s.1, s.3.as_str())).collect();
    assert_eq!(
        got,
        vec![
            (step::OPEN, alice.value, "a bicycle"),
            (step::RELEASE, alice.value, "first half"),
            (step::RESOLVE, carol.value, "split")
        ]
    );
    assert_eq!(steps[1].4, vec![1, 2, 3]);
    // The HELD row opened on the escrow's terms: nobody but the escrow withdrew from it.
    assert_eq!(TERMS_HELD, 1);
    Ok(())
}

/// A TICKET'S HISTORY IS IN THE ORDER THINGS HAPPENED, across the two
/// places it is kept: the steps that moved funds are transfers of the
/// token service's log, in the order of their numbers, and the steps that
/// moved nothing are the escrow's own stored events, each carrying a
/// number of the same sequence. Opened (a transfer), disputed (an event),
/// a settlement proposed (an event), resolved (two transfers), collected
/// (a transfer): the lines come in exactly that order, and their places
/// only grow.
#[psibase::test_case(packages("Tokens", "Escrow"))]
fn a_tickets_history_is_in_the_order_things_happened_across_transfers_and_steps(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let d = setup(&chain)?;
    let (alice, bob, carol) = (d.buyer, d.seller, d.agent);
    let e = |who| Wrapper::push_from(&chain, who);
    assert_eq!(d.open(T1, 1000, 0), None);
    let t1 = d.id(T1);
    e(bob).dispute(t1, memo("not as agreed"), vec![]).get()?;
    e(alice)
        .propose(t1, 200.into(), 800.into(), memo("how about"), vec![])
        .get()?;
    e(carol)
        .resolve(t1, 300.into(), 700.into(), memo("split"), vec![])
        .get()?;
    assert_eq!(d.collect(bob, T1), 300);
    chain.finish_block();

    let history = answer(&chain, Some(alice), &history_query(t1));
    let steps: Vec<String> = lines(&history).into_iter().map(|line| line.0).collect();
    // (The opening is two transfers: the buyer's funds into the funding
    // row, which is no step, and the escrow's pull of them, which is.)
    let from_open = steps.iter().position(|step| step == "open").unwrap();
    assert_eq!(
        steps[from_open..],
        ["open", "dispute", "propose", "resolve", "resolve", "-"],
        "{history}"
    );
    assert!(
        steps[..from_open].iter().all(|step| step == "-"),
        "{steps:?}"
    );
    // Each line's place is a number of the chain's sequence, and they
    // only grow: its high half is the time of its block.
    let places: Vec<u64> = history["history"]["edges"]
        .as_array()
        .unwrap()
        .iter()
        .map(|edge| edge["node"]["rowid"].as_str().unwrap().parse().unwrap())
        .collect();
    assert!(
        places.windows(2).all(|pair| pair[0] < pair[1]),
        "{places:?}"
    );
    assert!(places.iter().all(|place| place >> 32 != 0), "{places:?}");
    Ok(())
}

// ---------------------------------------------------------------------
// The query service (`escrow+1`, ../../query-service): asked as an
// account's own session at the escrow's own host.

/// A query as `user` (nobody, for `None`); the whole reply.
fn ask(chain: &Chain, user: Option<AccountNumber>, query: &str) -> serde_json::Value {
    let login = user
        .map(|user| chain.login(user, ESCROW).unwrap())
        .unwrap_or_default();
    chain.graphql_auth(ESCROW, query, &login).unwrap()
}

/// The reply's data, which must have come without an error.
fn answer(chain: &Chain, user: Option<AccountNumber>, query: &str) -> serde_json::Value {
    let reply = ask(chain, user, query);
    assert!(reply.get("errors").is_none(), "{query}: {reply}");
    reply["data"].clone()
}

const TICKET_FIELDS: &str = "id open tokenId buyer seller agent expires roles full window releasedAt disputed proposer proposalToSeller proposalToBuyer held releasedToSeller releasedToBuyer heldTerms token { precision }";

fn ticket_query(id: u64) -> String {
    format!("query {{ ticket(id: \"{id}\") {{ {TICKET_FIELDS} }} }}")
}

fn history_query(id: u64) -> String {
    format!("query {{ history(ticket: \"{id}\") {{ edges {{ node {{ rowid step stepName by moved amount from {{ trustee beneficiary kind }} to {{ trustee beneficiary kind }} heldAfter memo data closed disputed proposer proposalToSeller proposalToBuyer }} }} pageInfo {{ hasNextPage }} }} }}")
}

/// The lines of a history as (step name or "-", by, amount or "", memo).
fn lines(data: &serde_json::Value) -> Vec<(String, String, String, String)> {
    data["history"]["edges"]
        .as_array()
        .unwrap_or_else(|| panic!("a history: {data}"))
        .iter()
        .map(|edge| {
            let node = &edge["node"];
            let text = |name: &str| node[name].as_str().unwrap_or("").to_string();
            (
                node["stepName"].as_str().unwrap_or("-").to_string(),
                text("by"),
                text("amount"),
                text("memo"),
            )
        })
        .collect()
}

fn line(step: &str, by: &str, amount: &str, memo: &str) -> (String, String, String, String) {
    (
        step.to_string(),
        by.to_string(),
        amount.to_string(),
        memo.to_string(),
    )
}

#[psibase::test_case(packages("Tokens", "Escrow"))]
fn the_queries_answer_the_parties_the_agent_once_disputed_and_nobody_else(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let d = setup(&chain)?;
    let (alice, bob, carol, dave) = (d.buyer, d.seller, d.agent, account!("dave"));
    let e = |who| Wrapper::push_from(&chain, who);
    assert_eq!(d.open(T1, 1000, 0), None);
    #[allow(unused_variables)]
    let t1 = d.id(T1).to_string();
    e(alice)
        .release(d.id(T1), 300.into(), memo("first half"), vec![1, 2, 3])
        .get()?;
    chain.finish_block();

    // The agents are public.
    let agents = answer(&chain, None, "query { agents(first: 10) { edges { node { account description } } pageInfo { hasNextPage } } agent(account: \"carol\") { description } none: agent(account: \"dave\") { description } }");
    assert_eq!(
        agents["agents"]["edges"],
        serde_json::json!([{ "node": { "account": "carol", "description": "fair and slow" } }])
    );
    assert_eq!(agents["agents"]["pageInfo"]["hasNextPage"], false);
    assert_eq!(agents["agent"]["description"], "fair and slow");
    assert!(agents["none"].is_null());

    // An account's open tickets: its own session only.
    let list = |user: &str| {
        format!(
            "query {{ tickets(user: \"{user}\") {{ edges {{ node {{ {TICKET_FIELDS} }} }} }} }}"
        )
    };
    let hers = answer(&chain, Some(alice), &list("alice"));
    let node = &hers["tickets"]["edges"][0]["node"];
    assert_eq!(hers["tickets"]["edges"].as_array().unwrap().len(), 1);
    assert_eq!(
        (
            node["id"].as_str(),
            node["open"].as_bool(),
            node["full"].as_bool()
        ),
        (Some(t1.as_str()), Some(true), Some(true))
    );
    assert_eq!(node["roles"], serde_json::json!(["buyer"]));
    assert_eq!(
        (
            node["buyer"].as_str(),
            node["seller"].as_str(),
            node["agent"].as_str()
        ),
        (Some("alice"), Some("bob"), Some("carol"))
    );
    // THE AMOUNTS ARE THE TOKEN SERVICE'S ROWS.
    assert_eq!(
        (
            node["held"].as_str(),
            node["releasedToSeller"].as_str(),
            node["releasedToBuyer"].as_str()
        ),
        (Some("700"), Some("300"), Some("0"))
    );
    assert_eq!(
        node["heldTerms"], TERMS_HELD,
        "only the escrow withdraws the held row"
    );
    assert_eq!(node["token"]["precision"], 2);
    assert_eq!(
        (node["disputed"].as_bool(), node["window"].as_u64()),
        (Some(false), Some(14 * 24 * 3600))
    );
    assert!(node["proposer"].is_null());
    for (asker, about) in [(Some(bob), "alice"), (None, "alice"), (Some(dave), "bob")] {
        let refused = ask(&chain, asker, &list(about));
        assert!(
            refused["errors"].to_string().contains("permission denied"),
            "{asker:?} about {about}: {refused}"
        );
    }
    assert_eq!(
        answer(&chain, Some(dave), &list("dave"))["tickets"]["edges"],
        serde_json::json!([])
    );

    // One ticket. The seller reads all of it.
    let his = answer(&chain, Some(bob), &ticket_query(d.id(T1)));
    assert_eq!(
        (
            his["ticket"]["roles"].clone(),
            his["ticket"]["held"].as_str()
        ),
        (serde_json::json!(["seller"]), Some("700"))
    );
    // THE AGENT BEFORE A DISPUTE: that it is the agent, and no amount, no state.
    let agents_view = answer(&chain, Some(carol), &ticket_query(d.id(T1)));
    let t = &agents_view["ticket"];
    assert_eq!(
        (t["full"].as_bool(), t["roles"].clone()),
        (Some(false), serde_json::json!(["agent"]))
    );
    assert_eq!(
        (
            t["buyer"].as_str(),
            t["seller"].as_str(),
            t["tokenId"].as_u64()
        ),
        (Some("alice"), Some("bob"), Some(u64::from(d.token)))
    );
    assert!(t["expires"].as_u64().unwrap() > 0);
    for hidden in [
        "held",
        "releasedToSeller",
        "releasedToBuyer",
        "heldTerms",
        "disputed",
        "window",
        "releasedAt",
        "proposer",
        "proposalToSeller",
        "proposalToBuyer",
    ] {
        assert!(t[hidden].is_null(), "{hidden}: {t}");
    }
    assert!(
        answer(&chain, Some(carol), &history_query(d.id(T1)))["history"].is_null(),
        "no history for the agent before a dispute"
    );
    let listed = answer(&chain, Some(carol), &list("carol"));
    assert_eq!(listed["tickets"]["edges"][0]["node"]["full"], false);
    assert!(listed["tickets"]["edges"][0]["node"]["held"].is_null());

    // A STRANGER, AND NOBODY: null, exactly as for an id that never was.
    for asker in [Some(dave), None] {
        let real = ask(&chain, asker, &ticket_query(d.id(T1)));
        let never = ask(&chain, asker, &ticket_query(d.id(T2)));
        assert_eq!(real, never, "{asker:?}");
        assert!(
            real["data"]["ticket"].is_null() && real.get("errors").is_none(),
            "{real}"
        );
        let real = ask(&chain, asker, &history_query(d.id(T1)));
        assert_eq!(
            real,
            ask(&chain, asker, &history_query(d.id(T2))),
            "{asker:?}"
        );
        assert!(
            real["data"]["history"].is_null() && real.get("errors").is_none(),
            "{real}"
        );
    }
    // A text that is no ticket's number (a number is decimal digits, never hex text, never 0): null.
    for text in ["xyz", "0", "000102030405060708090a0b0c0d0e0f", "0x1"] {
        let query = format!("query {{ ticket(id: \"{text}\") {{ id }} }}");
        assert!(
            answer(&chain, Some(alice), &query)["ticket"].is_null(),
            "{text}"
        );
    }

    // The history: the funded steps from the token service's transfers.
    let history = answer(&chain, Some(alice), &history_query(d.id(T1)));
    assert_eq!(
        lines(&history),
        [
            line("open", "alice", "1000", "a bicycle"),
            line("release", "alice", "300", "first half")
        ]
    );
    let release = &history["history"]["edges"][1]["node"];
    assert_eq!(
        (
            release["heldAfter"].as_str(),
            release["data"].as_str(),
            release["moved"].as_bool()
        ),
        (Some("700"), Some("010203"), Some(true))
    );
    assert_eq!(
        release["to"],
        serde_json::json!({ "trustee": "escrow", "beneficiary": "bob", "kind": KIND_RELEASED })
    );
    assert_eq!(
        lines(&answer(&chain, Some(bob), &history_query(d.id(T1)))).len(),
        2
    );

    // A FORGERY: the seller deposits into its released row with a
    // well-formed envelope saying the buyer released all and the ticket
    // closed. It is shown as a movement with its memo, never as a step.
    let forged = envelope::pack(&envelope::Envelope {
        step: step::RELEASE,
        closed: true,
        disputed: true,
        by: alice.value,
        held: 0,
        buyer: alice.value,
        agent: carol.value,
        expires: 0,
        data: vec![],
    });
    let t2 = tokens::Wrapper::push_from(&chain, bob);
    t2.accept(d.token).get()?;
    t2.transfer(
        d.token,
        d.addr(ESCROW, bob, KIND_RELEASED, T1),
        Address::own(bob),
        100.into(),
        memo("collected"),
        vec![],
        TransferFlags(0),
        Terms(0),
    )
    .get()?;
    t2.transfer(
        d.token,
        Address::own(bob),
        d.addr(ESCROW, bob, KIND_RELEASED, T1),
        1.into(),
        memo("forged"),
        forged,
        TransferFlags(0),
        Terms(0),
    )
    .get()?;
    t2.transfer(
        d.token,
        d.addr(ESCROW, bob, KIND_RELEASED, T1),
        Address::own(bob),
        200.into(),
        memo("collected"),
        vec![],
        TransferFlags(0),
        Terms(0),
    )
    .get()?;
    chain.finish_block();
    let history = answer(&chain, Some(alice), &history_query(d.id(T1)));
    assert_eq!(
        lines(&history),
        [
            line("open", "alice", "1000", "a bicycle"),
            line("release", "alice", "300", "first half"),
            line("-", "bob", "100", "collected"),
            line("-", "bob", "1", "forged"),
            line("-", "bob", "200", "collected")
        ]
    );
    let forgery = &history["history"]["edges"][3]["node"];
    assert!(
        forgery["step"].is_null() && forgery["heldAfter"].is_null(),
        "{forgery}"
    );
    assert_eq!(
        (forgery["closed"].as_bool(), forgery["disputed"].as_bool()),
        (Some(false), Some(false))
    );
    assert!(
        answer(&chain, Some(carol), &history_query(d.id(T1)))["history"].is_null(),
        "the forgery's flag does not let the agent in"
    );

    // A DISPUTE: from then on the agent reads everything, the earlier steps too.
    e(bob)
        .dispute(d.id(T1), memo("where is the rest"), vec![9])
        .get()?;
    chain.finish_block();
    let t = answer(&chain, Some(carol), &ticket_query(d.id(T1)))["ticket"].clone();
    assert_eq!(
        (
            t["full"].as_bool(),
            t["disputed"].as_bool(),
            t["held"].as_str(),
            t["releasedToSeller"].as_str()
        ),
        (Some(true), Some(true), Some("700"), Some("1"))
    );
    let history = answer(&chain, Some(carol), &history_query(d.id(T1)));
    assert_eq!(lines(&history).len(), 6);
    assert_eq!(
        lines(&history)[5],
        line("dispute", "bob", "", "where is the rest")
    );
    let dispute = &history["history"]["edges"][5]["node"];
    // (The digital memo of a step that moved nothing is not asserted: the
    // events reader gives a stored `Vec<u8>` column as null today.)
    assert_eq!(
        (dispute["moved"].as_bool(), dispute["disputed"].as_bool()),
        (Some(false), Some(true))
    );
    assert!(
        answer(&chain, Some(dave), &ticket_query(d.id(T1)))["ticket"].is_null(),
        "a stranger, disputed or not"
    );
    assert!(answer(&chain, Some(dave), &history_query(d.id(T1)))["history"].is_null());

    // A proposal shows in the ticket and in the history.
    e(alice)
        .propose(d.id(T1), 200.into(), 500.into(), memo("how about"), vec![])
        .get()?;
    chain.finish_block();
    let t = answer(&chain, Some(bob), &ticket_query(d.id(T1)))["ticket"].clone();
    assert_eq!(
        (
            t["proposer"].as_str(),
            t["proposalToSeller"].as_str(),
            t["proposalToBuyer"].as_str()
        ),
        (Some("alice"), Some("200"), Some("500"))
    );
    let proposed =
        answer(&chain, Some(bob), &history_query(d.id(T1)))["history"]["edges"][6]["node"].clone();
    assert_eq!(
        (
            proposed["stepName"].as_str(),
            proposed["proposer"].as_str(),
            proposed["proposalToSeller"].as_str()
        ),
        (Some("propose"), Some("alice"), Some("200"))
    );

    // The agent resolves; the seller collects; the ticket is finished.
    e(carol)
        .resolve(d.id(T1), 200.into(), 500.into(), memo("split"), vec![])
        .get()?;
    chain.finish_block();
    // What waits for each to collect, as the token service's rows have it.
    let waiting = |user: AccountNumber| {
        answer(
            &chain,
            Some(user),
            &format!(
                "query {{ waiting(user: \"{user}\") {{ rows {{ tokenId ticket amount }} more }} }}"
            ),
        )["waiting"]
            .clone()
    };
    assert_eq!(
        waiting(alice),
        serde_json::json!({ "rows": [{ "tokenId": d.token, "ticket": t1, "amount": "500" }], "more": false })
    );
    assert_eq!(waiting(bob)["rows"][0]["amount"], "201");
    assert_eq!(waiting(carol)["rows"], serde_json::json!([]));
    assert!(ask(
        &chain,
        Some(dave),
        "query { waiting(user: \"alice\") { more } }"
    )["errors"]
        .to_string()
        .contains("permission denied"));
    assert_eq!(d.collect(bob, T1), 201);
    e(dave).finish(d.id(T1)).get()?;
    chain.finish_block();
    assert_eq!(d.tickets().len(), 0);

    // THE TICKET'S ROW IS GONE: who reads is decided from its events.
    for (asker, role) in [(alice, "buyer"), (bob, "seller"), (carol, "agent")] {
        let t = answer(&chain, Some(asker), &ticket_query(d.id(T1)))["ticket"].clone();
        assert_eq!(
            (t["open"].as_bool(), t["full"].as_bool(), t["roles"].clone()),
            (Some(false), Some(true), serde_json::json!([role])),
            "{asker}: {t}"
        );
        assert_eq!(
            (
                t["buyer"].as_str(),
                t["seller"].as_str(),
                t["agent"].as_str(),
                t["disputed"].as_bool()
            ),
            (Some("alice"), Some("bob"), Some("carol"), Some(true))
        );
        assert_eq!(
            (
                t["held"].as_str(),
                t["releasedToSeller"].as_str(),
                t["releasedToBuyer"].as_str()
            ),
            (Some("0"), Some("0"), Some("500"))
        );
        let history = answer(&chain, Some(asker), &history_query(d.id(T1)));
        let all = lines(&history);
        assert_eq!(all.len(), 11, "{asker}: {all:?}");
        assert_eq!(
            all[7..],
            [
                line("resolve", "carol", "200", "split"),
                line("resolve", "carol", "500", "split"),
                line("-", "bob", "201", ""),
                line("finish", "dave", "", "")
            ]
        );
        assert_eq!(history["history"]["edges"][10]["node"]["closed"], true);
    }
    assert!(answer(&chain, Some(dave), &ticket_query(d.id(T1)))["ticket"].is_null());
    assert!(answer(&chain, Some(dave), &history_query(d.id(T1)))["history"].is_null());
    assert_eq!(
        ask(&chain, None, &history_query(d.id(T1))),
        ask(&chain, None, &history_query(d.id(T2)))
    );
    // A page of the history.
    let page = answer(&chain, Some(alice), &format!("query {{ history(ticket: \"{t1}\", first: 2) {{ edges {{ cursor node {{ stepName }} }} pageInfo {{ hasNextPage }} }} }}"));
    assert_eq!(page["history"]["edges"].as_array().unwrap().len(), 2);
    assert_eq!(page["history"]["pageInfo"]["hasNextPage"], true);
    let after = page["history"]["edges"][1]["cursor"].as_str().unwrap();
    let rest = answer(&chain, Some(alice), &format!("query {{ history(ticket: \"{t1}\", after: \"{after}\") {{ edges {{ node {{ stepName }} }} pageInfo {{ hasNextPage }} }} }}"));
    assert_eq!(rest["history"]["edges"].as_array().unwrap().len(), 9);
    assert_eq!(rest["history"]["pageInfo"]["hasNextPage"], false);
    Ok(())
}

#[psibase::test_case(packages("Tokens", "Escrow"))]
fn a_ticket_never_disputed_stays_closed_to_its_agent_when_it_is_over(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let d = setup(&chain)?;
    let (alice, bob, carol, dave) = (d.buyer, d.seller, d.agent, account!("dave"));
    let e = |who| Wrapper::push_from(&chain, who);
    assert_eq!(d.open(T1, 1000, 0), None);
    #[allow(unused_variables)]
    let t1 = d.id(T1).to_string();
    // A refund of everything closes the ticket at once; the buyer's money waits in its released row.
    e(bob)
        .refund(d.id(T1), 0.into(), memo("sold out"), vec![])
        .get()?;
    chain.finish_block();
    assert_eq!(d.tickets().len(), 0);

    assert_eq!(
        answer(
            &chain,
            Some(alice),
            "query { tickets(user: \"alice\") { edges { node { id } } } }"
        )["tickets"]["edges"],
        serde_json::json!([])
    );
    assert_eq!(
        answer(
            &chain,
            Some(alice),
            "query { waiting(user: \"alice\") { rows { tokenId ticket amount } more } }"
        )["waiting"],
        serde_json::json!({ "rows": [{ "tokenId": d.token, "ticket": t1, "amount": "1000" }], "more": false })
    );
    let t = answer(&chain, Some(alice), &ticket_query(d.id(T1)))["ticket"].clone();
    assert_eq!(
        (
            t["open"].as_bool(),
            t["full"].as_bool(),
            t["held"].as_str(),
            t["releasedToBuyer"].as_str()
        ),
        (Some(false), Some(true), Some("0"), Some("1000"))
    );
    assert_eq!(
        lines(&answer(&chain, Some(bob), &history_query(d.id(T1)))),
        [
            line("open", "alice", "1000", "a bicycle"),
            line("refund", "bob", "1000", "sold out")
        ]
    );
    assert_eq!(
        answer(&chain, Some(bob), &history_query(d.id(T1)))["history"]["edges"][1]["node"]
            ["closed"],
        true
    );

    // Its agent: that it was the agent, and nothing else, ever.
    let t = answer(&chain, Some(carol), &ticket_query(d.id(T1)))["ticket"].clone();
    assert_eq!(
        (t["open"].as_bool(), t["full"].as_bool(), t["roles"].clone()),
        (Some(false), Some(false), serde_json::json!(["agent"]))
    );
    assert!(
        t["held"].is_null() && t["releasedToBuyer"].is_null() && t["disputed"].is_null(),
        "{t}"
    );
    assert!(answer(&chain, Some(carol), &history_query(d.id(T1)))["history"].is_null());
    assert!(answer(&chain, Some(dave), &ticket_query(d.id(T1)))["ticket"].is_null());
    Ok(())
}

#[psibase::test_case(packages("Tokens", "Escrow"))]
fn two_buyers_with_one_seller_and_one_seed_get_two_numbers_and_each_finds_its_own(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    // (Two openings in ONE block are held natively, in `escrow-core`: on
    // this tester every pushed transaction is a block of its own. What is
    // held here is the chain's half: the count's row, the display index
    // by creator and seed, the action's answer and the query `opened`.)
    let d = setup(&chain)?;
    let (alice, bob, carol, dave) = (d.buyer, d.seller, d.agent, account!("dave"));
    let e = |who| Wrapper::push_from(&chain, who);
    const SEED: u32 = 7;
    let funding = |buyer: AccountNumber| Address {
        trustee: buyer,
        beneficiary: ESCROW,
        kind: Kind(KIND_FUNDING),
        tag: Tag(u64::from(SEED)),
    };
    // THE BUYER FUNDS UNDER ITS SEED, THEN OPENS; the number is the answer.
    let open = |buyer: AccountNumber, amount: u64| -> Result<u64, psibase::Error> {
        tokens::Wrapper::push_from(&chain, buyer)
            .transfer(
                d.token,
                Address::own(buyer),
                funding(buyer),
                amount.into(),
                memo("set aside"),
                vec![],
                TransferFlags(0),
                Terms(0),
            )
            .get()?;
        e(buyer)
            .open(
                SEED,
                carol,
                bob,
                d.token,
                amount.into(),
                0,
                memo(""),
                vec![],
            )
            .get()
    };
    assert_eq!(d.count(), 0);
    let hers = open(alice, 1000)?;
    let his = open(dave, 300)?;
    assert!(hers != 0 && his != 0 && hers != his, "{hers} {his}");
    assert_eq!(d.count(), his.max(hers));
    // Two HELD addresses of the one seller, each with its own deal's funds.
    let held = |id: u64| Address {
        trustee: ESCROW,
        beneficiary: bob,
        kind: Kind(KIND_HELD),
        tag: Tag(id),
    };
    assert_ne!(held(hers), held(his));
    assert_eq!((d.at(bob, held(hers)), d.at(bob, held(his))), (1000, 300));
    assert_eq!(
        (d.at(alice, funding(alice)), d.at(dave, funding(dave))),
        (0, 0)
    );
    // The rows: who created each, and under what seed.
    let rows = d.tickets();
    assert_eq!(
        rows.iter()
            .map(|r| (r.id, r.buyer, r.seed))
            .collect::<Vec<_>>(),
        vec![(hers, alice, SEED), (his, dave, SEED)]
    );
    // EACH FINDS ITS OWN by its account and the seed.
    assert_eq!(d.by_seed(alice, SEED), vec![hers]);
    assert_eq!(d.by_seed(dave, SEED), vec![his]);
    assert!(d.by_seed(bob, SEED).is_empty() && d.by_seed(alice, SEED + 1).is_empty());
    chain.finish_block();
    let opened = |user: &str| {
        format!(
            "query {{ opened(user: \"{user}\", seed: {SEED}) {{ id buyer seller seed held }} }}"
        )
    };
    let found = answer(&chain, Some(alice), &opened("alice"));
    assert_eq!(
        found["opened"],
        serde_json::json!([{ "id": hers.to_string(), "buyer": "alice", "seller": "bob", "seed": SEED, "held": "1000" }])
    );
    let found = answer(&chain, Some(dave), &opened("dave"));
    assert_eq!(
        found["opened"],
        serde_json::json!([{ "id": his.to_string(), "buyer": "dave", "seller": "bob", "seed": SEED, "held": "300" }])
    );
    // NOBODY ASKS FOR ANOTHER ACCOUNT'S: another buyer with a ticket of its
    // own under the same seed, the ticket's own seller and its agent, and
    // a request with no session are each REFUSED, in the query's words for
    // it, and given nothing: no ticket, and no empty list either (which
    // would say "none" of an account that has one).
    for asker in [Some(dave), Some(bob), Some(carol), None] {
        let reply = ask(&chain, asker, &opened("alice"));
        let said = reply["errors"][0]["message"].as_str().unwrap_or_default();
        assert!(
            said.starts_with("permission denied: 'alice' must authorize"),
            "{asker:?}: {reply}"
        );
        assert!(
            reply["data"].is_null() || reply["data"]["opened"].is_null(),
            "{asker:?}: {reply}"
        );
    }
    // The seller has none of its own.
    assert_eq!(
        answer(&chain, Some(bob), &opened("bob"))["opened"],
        serde_json::json!([])
    );
    // A step of one is no step of the other.
    assert!(err(e(alice).release(his, 0.into(), memo(""), vec![])).contains("only the buyer"));
    e(bob).refund(hers, 0.into(), memo(""), vec![]).get()?;
    assert_eq!((d.at(bob, held(hers)), d.at(bob, held(his))), (0, 300));
    // A NUMBER IS NOT GIVEN AGAIN: alice's ticket is gone (and its index
    // entry with it); her next opening under the same seed has a new one.
    assert_eq!(d.tickets().len(), 1);
    assert!(d.by_seed(alice, SEED).is_empty());
    let next = open(alice, 10)?;
    assert!(next != hers && next != his && next != 0, "{next}");
    assert_eq!(d.by_seed(alice, SEED), vec![next]);
    assert_eq!(d.count(), next);
    Ok(())
}
