use super::*;

use serde_json::{json, Value};
fn fixture() -> Value {
    serde_json::from_str(include_str!(
        "../../../eth-relay/core/fixtures/relay-fixture.json"
    ))
    .unwrap()
}
fn fact(f: &Value, name: &str) -> String {
    serde_json::to_string(&f["proofs"][name]["fact"]).unwrap()
}
fn push(chain: &Chain, actions: Vec<Action>, proofs: &[Value]) -> TransactionTrace {
    let mut trx = Transaction {
        actions,
        ..Default::default()
    };
    let mut witnesses = vec![];
    for p in proofs {
        trx.claims.push(Claim {
            service: ethrelay::validator(),
            rawData: eth::bytes::<32>(p["claim"].as_str().unwrap())
                .unwrap()
                .to_vec()
                .into(),
        });
        witnesses.push(serde_json::to_vec(&p["witness"]).unwrap().into());
    }
    // Distinct transactions must reach the application's permanent replay guards.
    // Reusing the same TAPOS would only exercise Transact's duplicate cache.
    // SEQUENCED (gofractally/psibase#2512): each has the next sequence of
    // its first action's sender, so no two are the same bytes. (An
    // expiration of its own for each, as before, does not fit the ten
    // seconds a transaction that is not sequenced may have.)
    let sequence = chain.next_sequence(trx.actions[0].sender);
    chain.fill_tapos_sequenced(&mut trx, sequence);
    let trace = chain.push(&SignedTransaction {
        transaction: psio::pssz::Nested::new(&trx).unwrap(),
        proofs: witnesses,
        subjectiveData: None,
    });
    let proof_ns: i64 = trace
        .action_traces
        .iter()
        .filter(|a| a.action.service == ethrelay::validator())
        .map(|a| a.total_time.ticks())
        .sum();
    let objective_ns: i64 = trace
        .action_traces
        .iter()
        .filter(|a| a.action.service != ethrelay::validator())
        .map(|a| a.total_time.ticks())
        .sum();
    println!(
        "ETH_BRIDGE_METRIC {}",
        json!({"proof_ns":proof_ns,"objective_ns":objective_ns,"error":trace.error})
    );
    trace
}
fn at(chain: &Chain, slot: u64) {
    chain.start_block_at(
        psibase::block_time_from_seconds((1_700_000_000 + slot * 12) as i64).unwrap(),
    );
}
fn boot(chain: &Chain, f: &Value) -> Result<(), Error> {
    at(chain, 9001);
    let action = ethrelay::Wrapper::pack_from(ethrelay::SERVICE).init(
        serde_json::to_string(&f["network"]).unwrap(),
        f["proofs"]["bootstrap"]["fact"]["fact"]["beacon"]
            .as_str()
            .unwrap()
            .into(),
        fact(f, "bootstrap"),
        32,
        57344,
        256,
    );
    push(chain, vec![action], &[f["proofs"]["bootstrap"].clone()]).ok()?;
    Ok(())
}
#[psibase::test_case(packages("EthBridge", "EthRelay", "Signing"))]
fn proof_rejection_and_objective_commitment_binding(chain: Chain) -> Result<(), Error> {
    let f = fixture();
    at(&chain, 9001);
    let init = || {
        ethrelay::Wrapper::pack_from(ethrelay::SERVICE).init(
            serde_json::to_string(&f["network"]).unwrap(),
            f["proofs"]["bootstrap"]["fact"]["fact"]["beacon"]
                .as_str()
                .unwrap()
                .into(),
            fact(&f, "bootstrap"),
            32,
            57344,
            256,
        )
    };
    assert!(push(&chain, vec![init()], &[]).error.is_some());
    assert!(chain
        .open::<_, ethrelay::RelayTable>()
        .get_index_pk()
        .get(&())
        .is_none());
    let mut bad = f["proofs"]["bootstrap"].clone();
    bad["witness"]["witness"]["committee_branch"][0] = json!("ff".repeat(32));
    assert!(push(&chain, vec![init()], &[bad]).error.is_some());
    assert!(chain
        .open::<_, ethrelay::RelayTable>()
        .get_index_pk()
        .get(&())
        .is_none());
    push(&chain, vec![init()], &[f["proofs"]["bootstrap"].clone()]).ok()?;
    at(&chain, 9014);
    let action =
        ethrelay::Wrapper::pack_from(account!("alicesmith")).update(fact(&f, "deposit_update"));
    chain.new_account(account!("alicesmith"))?;
    let unknown = chain.fork();
    at(&unknown, 16394);
    let untrusted =
        ethrelay::Wrapper::pack_from(account!("alicesmith")).update(fact(&f, "rotation"));
    assert!(push(
        &unknown,
        vec![untrusted],
        &[f["proofs"]["rotation"].clone()]
    )
    .error_text()
    .unwrap()
    .contains("Unauthenticated signing committee"));
    assert_eq!(
        unknown
            .open::<_, ethrelay::RelayTable>()
            .get_index_pk()
            .get(&())
            .unwrap()
            .finalized_slot,
        9000
    );

    // A valid unrelated proof cannot authorize this finality update.
    assert!(push(
        &chain,
        vec![action.clone()],
        &[f["proofs"]["deposit"].clone()]
    )
    .error
    .is_some());
    let mut bad = f["proofs"]["deposit_update"].clone();
    bad["witness"]["witness"]["signature"] = json!("ff".repeat(96));
    assert!(push(&chain, vec![action.clone()], &[bad]).error.is_some());
    push(
        &chain,
        vec![action],
        &[f["proofs"]["deposit_update"].clone()],
    )
    .ok()?;
    assert_eq!(
        chain
            .open::<_, ethrelay::RelayTable>()
            .get_index_pk()
            .get(&())
            .unwrap()
            .finalized_slot,
        9010
    );
    at(&chain, 16394);
    let action = ethrelay::Wrapper::pack_from(account!("alicesmith")).update(fact(&f, "rotation"));
    push(&chain, vec![action], &[f["proofs"]["rotation"].clone()]).ok()?;
    let state = chain
        .open::<_, ethrelay::RelayTable>()
        .get_index_pk()
        .get(&())
        .unwrap();
    assert_eq!(state.period, 2);
    assert_eq!(
        chain
            .open::<_, ethrelay::HeaderTable>()
            .get_index_pk()
            .iter()
            .count(),
        3
    );
    Ok(())
}
/// The bridge's UI events of the blocks finished since last asked (the
/// block being built is finished first): each with who it was sent to
/// (`None`: everybody).
fn ui_events(chain: &Chain) -> Vec<(Option<Vec<AccountNumber>>, BridgeUi)> {
    chain.finish_block();
    chain.start_block();
    chain
        .take_events()
        .iter()
        .filter(|e| e.service == SERVICE && e.kind == 0)
        .map(|e| {
            let event = psibase::unpack_event(&e.event).expect("a UI event");
            (
                event.readers,
                BridgeUi::decode(event.r#type, &event.data).expect("a declared event"),
            )
        })
        .collect()
}

fn text<const N: usize>(value: &Value) -> psio::pssz::BoundedString<N> {
    psio::pssz::BoundedString::try_from_string(value.as_str().unwrap().to_string()).unwrap()
}

/// The scenario's ground: the relay at the fixture's checkpoint, the
/// accounts (alicesmith, treasury, publisher and the three providers, which are
/// answered), the signing app naming the providers, and the bridge's three
/// keys asked for and published.
fn set_up(chain: &Chain, f: &Value) -> Result<Vec<AccountNumber>, Error> {
    boot(chain, f)?;
    let providers = vec![account!("sigone"), account!("sigtwo"), account!("sigtri")];
    for user in [
        account!("alicesmith"),
        account!("treasury"),
        account!("publisher"),
        providers[0],
        providers[1],
        providers[2],
    ] {
        chain.new_account(user)?;
    }
    signing::Wrapper::push_from(chain, signing::SERVICE)
        .init("11".repeat(32), providers.clone())
        .get()?;
    let keys = Wrapper::push_from(chain, SERVICE)
        .requestKeys(providers.clone())
        .get()?;
    assert_eq!(keys, vec![1, 2, 3]);
    chain.start_block();
    chain.start_block();
    for (i, key) in keys.iter().enumerate() {
        let root = signing_core::public_key(&format!("{:02x}", i + 1).repeat(32), *key).unwrap();
        signing::Wrapper::push_from(chain, providers[i])
            .publishKey(*key, root)
            .get()?;
    }
    Ok(providers)
}

/// The bridge is bound to the fixture's vault (`init`): a batch of one,
/// a withdrawal fee of 1000 units, the treasury `treasury`.
fn bind(chain: &Chain, f: &Value) -> TransactionTrace {
    let action = Wrapper::pack_from(SERVICE).init(
        1337,
        f["evm"]["deployment"].as_str().unwrap().into(),
        f["evm"]["vault"].as_str().unwrap().into(),
        f["evm"]["config"]["block"]["hash"]
            .as_str()
            .unwrap()
            .to_string(),
        fact(f, "account"),
        fact(f, "config"),
        account!("treasury"),
        1,
        1000,
    );
    push(
        chain,
        vec![action],
        &[
            f["proofs"]["account"].clone(),
            f["proofs"]["config"].clone(),
        ],
    )
}

/// Provider `i` publishes its signature of batch 0's digest, as its daemon
/// does.
fn sign(chain: &Chain, providers: &[AccountNumber], i: usize) -> Result<(), Error> {
    let b = chain
        .open::<_, BatchTable>()
        .get_index_pk()
        .get(&0)
        .unwrap();
    let sig = signing_core::sign(
        &format!("{:02x}", i + 1).repeat(32),
        (i + 1) as u32,
        &[0, 0],
        &b.digest,
    )
    .unwrap();
    signing::Wrapper::push_from(chain, providers[i])
        .publishSig(b.signing_requests[i], sig)
        .get()?;
    Ok(())
}

/// EVERY CHANGE A CLIENT SHOWS IS SAID ONCE, WHOLE, TO WHOM IT CONCERNS,
/// IN THE ORDER IT HAPPENED: for each action of the bridge, the UI events
/// it emits are exactly these, each to exactly this audience.
///
/// The faults this catches: an event left out, said twice, said to the
/// wrong audience (a deposit or a withdrawal to everybody; a batch to its
/// owners only), the order turned, a member mapped from the wrong column,
/// the totals said by an action that changed none (`gather`), and anything
/// said by an action that was refused.
#[psibase::test_case(packages("EthBridge", "EthRelay", "Signing"))]
fn every_change_is_said_once_to_whom_it_concerns(chain: Chain) -> Result<(), Error> {
    let f = fixture();
    let (alicesmith, treasury, publisher) = (
        account!("alicesmith"),
        account!("treasury"),
        account!("publisher"),
    );
    let providers = set_up(&chain, &f)?;
    // (Nothing of the bridge's was said yet: asking for its keys says
    // nothing a client shows.)
    assert_eq!(ui_events(&chain), vec![]);
    let everybody: Option<Vec<AccountNumber>> = None;
    let hers = Some(vec![alicesmith]);
    let address = &f["evm"]["payments"][0]["address"];
    let totals = |reserve: u64, locked: u64, batch: Option<u64>| {
        (
            None,
            BridgeUi::Totals {
                reserve,
                locked,
                batch,
            },
        )
    };

    // init: the terms, then the totals; to everybody.
    bind(&chain, &f).ok()?;
    let custody = |i: u8| {
        chain
            .open::<_, CustodyTable>()
            .get_index_pk()
            .get(&i)
            .unwrap()
            .address
    };
    let signer = |i: u8| psio::pssz::BoundedString::try_from_string(custody(i)).unwrap();
    let token = chain
        .open::<_, ConfigTable>()
        .get_index_pk()
        .get(&())
        .unwrap()
        .token;
    assert_eq!(
        ui_events(&chain),
        vec![
            (
                everybody.clone(),
                BridgeUi::Terms {
                    token,
                    chain_id: 1337,
                    vault: text(&f["evm"]["vault"]),
                    paused: false,
                    fee_bps: 10,
                    publisher_bps: 5000,
                    withdrawal_fee: 1000,
                    batch_size: 1,
                    treasury,
                    provider_0: providers[0],
                    signer_0: signer(0),
                    provider_1: providers[1],
                    signer_1: signer(1),
                    provider_2: providers[2],
                    signer_2: signer(2),
                }
            ),
            totals(0, 0, None),
        ]
    );
    // (The three signers are three different addresses, of 40 digits.)
    assert!(custody(0).len() == 40 && custody(0) != custody(1) && custody(1) != custody(2));

    // deposit: the deposit to its owner, then the totals to everybody.
    at(&chain, 9014);
    push(
        &chain,
        vec![ethrelay::Wrapper::pack_from(publisher).update(fact(&f, "deposit_update"))],
        &[f["proofs"]["deposit_update"].clone()],
    )
    .ok()?;
    assert_eq!(ui_events(&chain), vec![], "the relay's are the relay's");
    let block = &f["evm"]["deposit"]["block"]["hash"];
    let deposit =
        Wrapper::pack_from(publisher).deposit(block.as_str().unwrap().into(), fact(&f, "deposit"));
    push(
        &chain,
        vec![deposit.clone()],
        &[f["proofs"]["deposit"].clone()],
    )
    .ok()?;
    assert_eq!(
        ui_events(&chain),
        vec![
            (
                hers.clone(),
                BridgeUi::Credited {
                    owner: alicesmith,
                    id: 1,
                    amount: 1_000_000,
                    credited: 999_000,
                    fee: 1000,
                    bounty: 500,
                    publisher,
                    block: text(block),
                }
            ),
            totals(1_000_000, 0, None),
        ]
    );
    // The same deposit proven again is refused: nothing is said.
    assert!(
        push(&chain, vec![deposit], &[f["proofs"]["deposit"].clone()])
            .error
            .is_some()
    );
    assert_eq!(ui_events(&chain), vec![]);

    // withdraw: the request to its owner, then the totals.
    let created = |id: u64| {
        chain
            .open::<_, RequestTable>()
            .get_index_pk()
            .get(&id)
            .unwrap()
            .created
    };
    let request = |id: u64, amount: u64, status: u8, batch: Option<u64>| {
        (
            hers.clone(),
            BridgeUi::Request {
                owner: alicesmith,
                id,
                address: text(address),
                amount,
                fee: 1000,
                created: created(id),
                status,
                batch,
            },
        )
    };
    let first = Wrapper::push_from(&chain, alicesmith)
        .withdraw(address.as_str().unwrap().into(), 100_000)
        .get()?;
    assert_eq!(first, 1);
    assert!(created(1) > 1_700_000_000);
    assert_eq!(
        ui_events(&chain),
        vec![
            request(1, 100_000, ui::status::QUEUED, None),
            totals(1_000_000, 101_000, None),
        ]
    );
    // A withdrawal of more than is held is refused: nothing is said.
    assert!(Wrapper::push_from(&chain, alicesmith)
        .withdraw(address.as_str().unwrap().into(), 999_000)
        .trace
        .error
        .is_some());
    assert_eq!(ui_events(&chain), vec![]);

    // cancel: the request as it is now, then the totals.
    Wrapper::push_from(&chain, alicesmith).cancel(1).get()?;
    assert_eq!(
        ui_events(&chain),
        vec![
            request(1, 100_000, ui::status::CANCELLED, None),
            totals(1_000_000, 0, None),
        ]
    );

    // makeBatch: each request put into it, the batch, then the totals.
    let second = Wrapper::push_from(&chain, alicesmith)
        .withdraw(address.as_str().unwrap().into(), 800_000)
        .get()?;
    assert_eq!(second, 2);
    assert_eq!(
        ui_events(&chain),
        vec![
            request(2, 800_000, ui::status::QUEUED, None),
            totals(1_000_000, 801_000, None),
        ]
    );
    let batch = |status: u8, gathered: u8, ready: bool, block: &str| {
        (
            everybody.clone(),
            BridgeUi::Batch {
                nonce: 0,
                status,
                gathered,
                ready,
                count: 1,
                total: 800_000,
                block: psio::pssz::BoundedString::try_from_string(block.to_string()).unwrap(),
            },
        )
    };
    assert_eq!(Wrapper::push_from(&chain, publisher).makeBatch().get()?, 0);
    assert_eq!(
        ui_events(&chain),
        vec![
            request(2, 800_000, ui::status::IN_BATCH, Some(0)),
            batch(ui::batch_status::OUTSTANDING, 0, false, ""),
            totals(1_000_000, 801_000, Some(0)),
        ]
    );

    // gather: the batch, and nothing else (no total changed). The first
    // signature leaves it unready; the second makes its call.
    chain.start_block();
    sign(&chain, &providers, 1)?;
    Wrapper::push_from(&chain, publisher).gather(0, 1).get()?;
    assert_eq!(
        ui_events(&chain),
        vec![batch(ui::batch_status::OUTSTANDING, 0b010, false, "")]
    );
    sign(&chain, &providers, 0)?;
    Wrapper::push_from(&chain, publisher).gather(0, 0).get()?;
    assert_eq!(
        ui_events(&chain),
        vec![batch(ui::batch_status::OUTSTANDING, 0b011, true, "")]
    );
    // A signature that was not published is not gathered: nothing is said.
    assert!(Wrapper::push_from(&chain, publisher)
        .gather(0, 2)
        .trace
        .error
        .is_some());
    assert_eq!(ui_events(&chain), vec![]);

    // complete: each request paid, the batch settled, then the totals.
    at(&chain, 9024);
    push(
        &chain,
        vec![ethrelay::Wrapper::pack_from(publisher).update(fact(&f, "completed_update"))],
        &[f["proofs"]["completed_update"].clone()],
    )
    .ok()?;
    assert_eq!(ui_events(&chain), vec![]);
    let settled_in = &f["evm"]["completed"]["block"]["hash"];
    let complete = Wrapper::pack_from(publisher).complete(
        0,
        settled_in.as_str().unwrap().into(),
        fact(&f, "completed"),
    );
    push(
        &chain,
        vec![complete.clone()],
        &[f["proofs"]["completed"].clone()],
    )
    .ok()?;
    assert_eq!(
        ui_events(&chain),
        vec![
            request(2, 800_000, ui::status::PAID, Some(0)),
            batch(
                ui::batch_status::SETTLED,
                0b011,
                true,
                settled_in.as_str().unwrap()
            ),
            totals(200_000, 0, None),
        ]
    );
    assert!(
        push(&chain, vec![complete], &[f["proofs"]["completed"].clone()])
            .error
            .is_some()
    );
    assert_eq!(ui_events(&chain), vec![]);
    Ok(())
}

/// The client plugin's own query texts, its readers of the answers and
/// its fold of the service's events (see that file's head): the replay
/// test below asks the real query service with them, and applies the
/// events the service really emitted with them.
#[allow(dead_code)]
#[path = "../../client-plugin/src/queries.rs"]
mod plugin;

/// One account's client, as its plugin holds the bridge: what it read
/// once, and from then on every event it was sent, folded.
struct Client {
    account: AccountNumber,
    public: plugin::Public,
    mine: plugin::Mine,
    /// How many of the events it was sent are one account's own.
    own: usize,
}

/// What a NEW client of `account` reads of the query service now: the
/// plugin's two queries, asked signed in on the bridge's own host, and
/// read as the plugin reads them.
fn read_as(chain: &Chain, account: AccountNumber) -> (plugin::Public, plugin::Mine) {
    let session = chain.login(account, SERVICE).expect("a session");
    let public = ask(chain, SERVICE, Some(&session), plugin::PUBLIC_QUERY);
    let mine = ask(
        chain,
        SERVICE,
        Some(&session),
        &plugin::mine_query(&account.to_string()),
    );
    (
        plugin::public_of(&public.to_string()).unwrap_or_else(|e| panic!("{account}: {e}")),
        plugin::mine_of(&mine.to_string()).unwrap_or_else(|e| panic!("{account}: {e}")),
    )
}

/// THE EVENTS ARE ENOUGH: a client that read the bridge ONCE (before it
/// was even set up) and from then on only applied the events it was sent,
/// with the client plugin's own fold, holds after every action exactly
/// what a new client reads from the query service then. For the depositor
/// who withdraws, a publisher, the treasury and an outsider; and nobody
/// but the depositor is sent anything that is one account's.
///
/// The faults this catches: a change no event says (the open view would
/// be wrong until it is opened anew), an event that says less than the
/// row (a member the query service answers and the event lacks, or maps
/// otherwise), the fold putting a member in the wrong place or a row in
/// the wrong order, the query service and the plugin disagreeing on a
/// field's name or a number's form, and an account's deposit or
/// withdrawal sent to somebody else.
#[psibase::test_case(packages("EthBridge", "EthRelay", "Signing"))]
fn a_client_that_folds_the_events_it_is_sent_holds_what_a_new_client_reads(
    chain: Chain,
) -> Result<(), Error> {
    let f = fixture();
    let (alicesmith, treasury, publisher, outsider) = (
        account!("alicesmith"),
        account!("treasury"),
        account!("publisher"),
        account!("outsider"),
    );
    let providers = set_up(&chain, &f)?;
    chain.new_account(outsider)?;
    assert_eq!(ui_events(&chain), vec![]);

    // Each opens its client before the bridge is set up: ONE read.
    let mut clients: Vec<Client> = [alicesmith, publisher, treasury, outsider]
        .into_iter()
        .map(|account| {
            let (public, mine) = read_as(&chain, account);
            assert_eq!(public, plugin::Public::default(), "not set up: nothing");
            assert_eq!(mine, plugin::Mine::default());
            Client {
                account,
                public,
                mine,
                own: 0,
            }
        })
        .collect();

    // After an action: every client applies the events it was sent, and
    // holds what a new client of the same account reads now.
    let step = |what: &str, clients: &mut Vec<Client>| {
        let events = ui_events(&chain);
        assert!(!events.is_empty(), "{what}: something was said");
        for (readers, event) in &events {
            for client in clients.iter_mut() {
                // (To everybody, or to these accounts.)
                if readers
                    .as_ref()
                    .is_some_and(|to| !to.contains(&client.account))
                {
                    continue;
                }
                if matches!(event, BridgeUi::Credited { .. } | BridgeUi::Request { .. }) {
                    client.own += 1;
                }
                client.public.take(event);
                client.mine.take(client.account, event);
            }
        }
        for client in clients.iter_mut() {
            let (public, mine) = read_as(&chain, client.account);
            // (What the bridge holds for an account is a row of the token
            // service, which the wallet's plugin says: no event of the
            // bridge's carries it, and the fold leaves it as it was.)
            client.mine.held = mine.held;
            assert_eq!(client.public, public, "{what}: {}", client.account);
            assert_eq!(client.mine, mine, "{what}: {}", client.account);
        }
    };

    bind(&chain, &f).ok()?;
    step("init", &mut clients);
    assert!(
        clients[3].public.bridge.is_some(),
        "an outsider sees the bridge"
    );

    at(&chain, 9014);
    push(
        &chain,
        vec![ethrelay::Wrapper::pack_from(publisher).update(fact(&f, "deposit_update"))],
        &[f["proofs"]["deposit_update"].clone()],
    )
    .ok()?;
    let block = f["evm"]["deposit"]["block"]["hash"].as_str().unwrap();
    push(
        &chain,
        vec![Wrapper::pack_from(publisher).deposit(block.into(), fact(&f, "deposit"))],
        &[f["proofs"]["deposit"].clone()],
    )
    .ok()?;
    step("deposit", &mut clients);

    let address = f["evm"]["payments"][0]["address"].as_str().unwrap();
    Wrapper::push_from(&chain, alicesmith)
        .withdraw(address.into(), 100_000)
        .get()?;
    step("withdraw", &mut clients);
    Wrapper::push_from(&chain, alicesmith).cancel(1).get()?;
    step("cancel", &mut clients);
    Wrapper::push_from(&chain, alicesmith)
        .withdraw(address.into(), 800_000)
        .get()?;
    step("withdraw again", &mut clients);
    Wrapper::push_from(&chain, publisher).makeBatch().get()?;
    step("makeBatch", &mut clients);
    chain.start_block();
    sign(&chain, &providers, 1)?;
    Wrapper::push_from(&chain, publisher).gather(0, 1).get()?;
    step("gather", &mut clients);
    sign(&chain, &providers, 0)?;
    Wrapper::push_from(&chain, publisher).gather(0, 0).get()?;
    step("gather, the second", &mut clients);
    at(&chain, 9024);
    push(
        &chain,
        vec![ethrelay::Wrapper::pack_from(publisher).update(fact(&f, "completed_update"))],
        &[f["proofs"]["completed_update"].clone()],
    )
    .ok()?;
    push(
        &chain,
        vec![Wrapper::pack_from(publisher).complete(
            0,
            f["evm"]["completed"]["block"]["hash"]
                .as_str()
                .unwrap()
                .into(),
            fact(&f, "completed"),
        )],
        &[f["proofs"]["completed"].clone()],
    )
    .ok()?;
    step("complete", &mut clients);

    // What the depositor holds at the end is the whole story: the deposit,
    // and both withdrawals, the newest first, as they ended.
    let hers = &clients[0];
    assert_eq!(hers.mine.deposits.len(), 1);
    assert_eq!(
        hers.mine
            .withdrawals
            .iter()
            .map(|w| (w.id, w.status, w.batch))
            .collect::<Vec<_>>(),
        vec![
            (2, ui::status::PAID, Some(0)),
            (1, ui::status::CANCELLED, None)
        ]
    );
    // (The deposit; and a withdrawal asked for, cancelled, another asked
    // for, put into a batch, paid.)
    assert_eq!(hers.own, 6);
    let settled = hers.public.clone();
    assert_eq!(
        (
            settled
                .bridge
                .as_ref()
                .map(|b| (b.reserve, b.locked, b.batch)),
            settled
                .batches
                .iter()
                .map(|b| (b.nonce, b.status, b.gathered, b.ready))
                .collect::<Vec<_>>()
        ),
        (
            Some((200_000, 0, None)),
            vec![(0, ui::batch_status::SETTLED, 0b011, true)]
        )
    );
    // Everybody else holds the same of what is everybody's, and was sent
    // NOTHING that is one account's: the publisher who proved her deposit
    // and made her batch, the treasury that was paid her fees, an outsider.
    for other in &clients[1..] {
        assert_eq!(other.public, settled, "{}", other.account);
        assert_eq!(
            other.own, 0,
            "{} was sent what is one account's",
            other.account
        );
        assert!(
            other.mine.deposits.is_empty() && other.mine.withdrawals.is_empty(),
            "{}",
            other.account
        );
    }
    Ok(())
}

/// AN EVENT'S DATA IS BOUNDED BY ITS TYPE: each text member has its most
/// bytes, so the largest of each event is this, and all are far below the
/// 2,048 bytes an event's data may be (`psibase/UiEvent.hpp`).
///
/// The fault this catches: a member added or widened without the bound
/// being looked at again.
#[test]
fn the_largest_event_is_as_large_as_its_declaration_says() {
    use crate::ui::{
        ADDRESS, BLOCK, MAX_BATCH_DATA, MAX_CREDITED_DATA, MAX_REQUEST_DATA, MAX_TERMS_DATA,
        MAX_TOTALS_DATA,
    };
    fn full<const N: usize>() -> psio::pssz::BoundedString<N> {
        psio::pssz::BoundedString::try_from_string("f".repeat(N)).unwrap()
    }
    // (A text one byte longer than its bound is not a value of its type.)
    assert!(
        psio::pssz::BoundedString::<ADDRESS>::try_from_string("f".repeat(ADDRESS + 1)).is_err()
    );
    assert!(psio::pssz::BoundedString::<BLOCK>::try_from_string("f".repeat(BLOCK + 1)).is_err());
    let account = AccountNumber::new(u64::MAX);
    let terms = BridgeUi::Terms {
        token: u32::MAX,
        chain_id: u64::MAX,
        vault: full(),
        paused: true,
        fee_bps: u16::MAX,
        publisher_bps: u16::MAX,
        withdrawal_fee: u64::MAX,
        batch_size: u32::MAX,
        treasury: account,
        provider_0: account,
        signer_0: full(),
        provider_1: account,
        signer_1: full(),
        provider_2: account,
        signer_2: full(),
    };
    let totals = BridgeUi::Totals {
        reserve: u64::MAX,
        locked: u64::MAX,
        batch: Some(u64::MAX),
    };
    let credited = BridgeUi::Credited {
        owner: account,
        id: u64::MAX,
        amount: u64::MAX,
        credited: u64::MAX,
        fee: u64::MAX,
        bounty: u64::MAX,
        publisher: account,
        block: full(),
    };
    let request = BridgeUi::Request {
        owner: account,
        id: u64::MAX,
        address: full(),
        amount: u64::MAX,
        fee: u64::MAX,
        created: u64::MAX,
        status: u8::MAX,
        batch: Some(u64::MAX),
    };
    let batch = BridgeUi::Batch {
        nonce: u64::MAX,
        status: u8::MAX,
        gathered: u8::MAX,
        ready: true,
        count: u32::MAX,
        total: u64::MAX,
        block: full(),
    };
    assert_eq!(
        (
            terms.into_data().len(),
            totals.into_data().len(),
            credited.into_data().len(),
            request.into_data().len(),
            batch.into_data().len()
        ),
        (
            MAX_TERMS_DATA,
            MAX_TOTALS_DATA,
            MAX_CREDITED_DATA,
            MAX_REQUEST_DATA,
            MAX_BATCH_DATA
        )
    );
    for bound in [
        MAX_TERMS_DATA,
        MAX_TOTALS_DATA,
        MAX_CREDITED_DATA,
        MAX_REQUEST_DATA,
        MAX_BATCH_DATA,
    ] {
        assert!(bound <= 2048);
    }
}

/// A GraphQL query of the bridge's query service on `host`'s host, with
/// `token` (a session) or with none: the door the bridge's client plugin
/// asks at (query/src/graphql.rs).
fn ask(chain: &Chain, host: AccountNumber, token: Option<&str>, query: &str) -> Value {
    chain
        .graphql_auth(host, query, token.unwrap_or(""))
        .expect("a GraphQL reply")
}
fn refused(reply: &Value) -> bool {
    reply["errors"].as_array().is_some_and(|e| !e.is_empty())
}
/// A 64-bit number of an answer: written as a number or as its digits.
fn number(value: &Value) -> u64 {
    value
        .as_u64()
        .or_else(|| value.as_str().and_then(|digits| digits.parse().ok()))
        .unwrap_or_else(|| panic!("not a number: {value}"))
}
/// The same query asked from another app's page, through the node
/// (`https://<app>/proxy/eth/graphql`), with that app's session.
fn ask_through(chain: &Chain, app: AccountNumber, token: &str, query: &str) -> Value {
    let body = HttpBody::graphql(query);
    chain
        .http(&HttpRequest {
            host: format!("{app}.psibase.io"),
            method: "POST".into(),
            target: "/proxy/eth/graphql".into(),
            contentType: body.contentType,
            body: body.body,
            headers: vec![HttpHeader::new("Authorization", &format!("Bearer {token}"))],
        })
        .expect("a reply")
        .json()
        .expect("a GraphQL reply")
}

/// The privacy rule, on a chain where alicesmith has one credited deposit
/// (the vault's id 1) and one withdrawal request (`request`, to `address`,
/// in batch 0): what is an account's own is answered to that account on
/// the bridge's own host, and to nobody else by any door, in the same
/// words whoever else asks; there is no list of everybody's; what is
/// public says nothing of whose a payment is.
fn an_accounts_rows_are_answered_to_that_account_and_nobody_else(
    chain: &Chain,
    request: u64,
    address: &str,
) -> Result<(), Error> {
    let (alicesmith, other) = (account!("alicesmith"), account!("publisher"));
    let hers = chain.login(alicesmith, SERVICE)?;
    let theirs = chain.login(other, SERVICE)?;
    const MINE: &str =
        "{ held deposits { id amount credited fee bounty publisher block } withdrawals { id address amount fee created status batch } }";
    let mine = |owner: &str| format!("{{ mine(owner: \"{owner}\") {MINE} }}");
    let of_alicesmith = mine("alicesmith");

    // The owner, signed in on the bridge's own host, gets her own.
    let reply = ask(chain, SERVICE, Some(&hers), &of_alicesmith);
    assert!(!refused(&reply), "{reply}");
    let own = &reply["data"]["mine"];
    assert_eq!(number(&own["held"]), 198000, "{own}");
    let deposits = own["deposits"].as_array().unwrap();
    assert_eq!(deposits.len(), 1, "{own}");
    assert_eq!(
        (
            number(&deposits[0]["id"]),
            number(&deposits[0]["amount"]),
            number(&deposits[0]["credited"]),
            number(&deposits[0]["fee"]),
            number(&deposits[0]["bounty"]),
            deposits[0]["publisher"].as_str(),
        ),
        (1, 1_000_000, 999_000, 1000, 500, Some("publisher")),
        "{own}"
    );
    let withdrawals = own["withdrawals"].as_array().unwrap();
    assert_eq!(withdrawals.len(), 1, "{own}");
    assert_eq!(
        (
            number(&withdrawals[0]["id"]),
            withdrawals[0]["address"].as_str(),
            number(&withdrawals[0]["amount"]),
            number(&withdrawals[0]["fee"]),
            number(&withdrawals[0]["status"]),
            number(&withdrawals[0]["batch"]),
        ),
        (request, Some(address), 800_000, 1000, 1, 0),
        "{own}"
    );

    // ANOTHER account (signed in on the bridge's own host) and a caller
    // with no session are refused, in the same words, and nothing of hers
    // is in the reply.
    let nothing_of_hers = |who: &str, reply: &Value| -> String {
        assert!(refused(reply), "{who} was answered: {reply}");
        let data = reply["data"].to_string();
        assert!(
            !data.contains(address) && !data.contains("800000") && !data.contains("999000"),
            "{who}: {data}"
        );
        reply["errors"][0]["message"]
            .as_str()
            .unwrap_or_default()
            .to_string()
    };
    let another = nothing_of_hers(
        "another account",
        &ask(chain, SERVICE, Some(&theirs), &of_alicesmith),
    );
    let nobody = nothing_of_hers("nobody", &ask(chain, SERVICE, None, &of_alicesmith));
    assert!(
        another.contains("only that account may read it"),
        "{another}"
    );
    assert_eq!(another, nobody);
    // The other account's own is its own: no rows (that it PUBLISHED her
    // deposit's proof does not make the deposit its row), and the bounty
    // it was paid is held for it.
    let reply = ask(chain, SERVICE, Some(&theirs), &mine("publisher"));
    assert!(!refused(&reply), "{reply}");
    assert_eq!(
        (
            number(&reply["data"]["mine"]["held"]),
            &reply["data"]["mine"]["deposits"],
            &reply["data"]["mine"]["withdrawals"]
        ),
        (500, &json!([]), &json!([]))
    );
    // ... and is not hers to read.
    assert!(refused(&ask(
        chain,
        SERVICE,
        Some(&hers),
        &mine("publisher")
    )));
    // There is no list of everybody's, for anybody (the owner is required).
    for token in [Some(hers.as_str()), Some(theirs.as_str()), None] {
        assert!(refused(&ask(
            chain,
            SERVICE,
            token,
            &format!("{{ mine {MINE} }}")
        )));
    }

    // Not by another door: the same query service on another host, with
    // her session of THAT host; and another app's page asking through the
    // node (`/proxy/eth/...`, which the node marks X-Psibase-Via),
    // with her session of that app.
    let alias = account!("ethalias");
    chain.new_account(alias)?;
    psibase::services::http_server::Wrapper::push_from(chain, alias)
        .registerServer(AccountNumber::from_exact("eth+1").unwrap())
        .get()?;
    let at_alias = chain.login(alicesmith, alias)?;
    for (who, reply) in [
        (
            "another host",
            ask(chain, alias, Some(&at_alias), &of_alicesmith),
        ),
        (
            "another host, the bridge's session",
            ask(chain, alias, Some(&hers), &of_alicesmith),
        ),
        (
            "through another app",
            ask_through(chain, alias, &at_alias, &of_alicesmith),
        ),
        (
            "through another app, the bridge's session",
            ask_through(chain, alias, &hers, &of_alicesmith),
        ),
    ] {
        nothing_of_hers(who, &reply);
    }
    // What is public IS answered through another app (the door works; it
    // is the account's own that it does not open).
    let public = ask_through(chain, alias, &at_alias, "{ credited(ids: [1, 2]) }");
    assert_eq!(public["data"]["credited"], json!([true, false]), "{public}");

    // There is no REST path: the lists and rows the legacy page read, and
    // what the page before this one read, are gone, whoever asks.
    for path in [
        "/deposits",
        "/withdrawals",
        "/batches",
        "/deposit?id=1",
        "/held",
        "/snapshot",
    ] {
        for token in [hers.as_str(), theirs.as_str(), ""] {
            let status = chain.get_auth(SERVICE, path, token)?.status;
            assert_ne!(status, 200, "{path} still answers");
        }
    }

    // What anybody is answered: the bridge's terms and totals, the batch
    // as Ethereum will see it (the signers sign it, anybody may execute
    // it), and whether a deposit of the vault's was proved here. None says
    // an account's rows, and a batch does not say which request a payment
    // is of.
    let batch = ask(
        chain,
        SERVICE,
        None,
        "{ bridge { reserve locked batch signers { index provider address } } batch(nonce: 0) { nonce digest payments { address amount } published call } batches { nonce status gathered ready count total block } credited(ids: [1, 2]) }",
    );
    assert!(!refused(&batch), "{batch}");
    let data = &batch["data"];
    assert_eq!(
        (
            number(&data["bridge"]["reserve"]),
            number(&data["bridge"]["locked"]),
            number(&data["bridge"]["batch"]),
            data["bridge"]["signers"].as_array().unwrap().len(),
        ),
        (1_000_000, 801_000, 0, 3),
        "{batch}"
    );
    let payments = data["batch"]["payments"].as_array().unwrap();
    assert_eq!(payments.len(), 1, "{batch}");
    assert_eq!(
        (
            payments[0]["address"].as_str(),
            number(&payments[0]["amount"])
        ),
        (Some(address), 800_000)
    );
    assert_eq!(
        (&data["batch"]["published"], &data["batch"]["call"]),
        (&json!([false, false, false]), &json!("")),
        "{batch}"
    );
    let listed = data["batches"].as_array().unwrap();
    assert_eq!(listed.len(), 1, "{batch}");
    assert_eq!(
        (
            number(&listed[0]["nonce"]),
            number(&listed[0]["status"]),
            number(&listed[0]["gathered"]),
            &listed[0]["ready"],
            number(&listed[0]["count"]),
            number(&listed[0]["total"]),
            &listed[0]["block"],
        ),
        (0, 0, 0, &json!(false), 1, 800_000, &json!("")),
        "{batch}"
    );
    assert_eq!(data["credited"], json!([true, false]));
    assert!(!data.to_string().contains("alicesmith"), "{batch}");
    // (No batch: null. More deposits than 32 at a time: refused.)
    let none = ask(chain, SERVICE, None, "{ batch(nonce: 7) { nonce } }");
    assert!(!refused(&none) && none["data"]["batch"].is_null(), "{none}");
    let many = (1..=33).map(|id| id.to_string()).collect::<Vec<_>>();
    assert!(refused(&ask(
        chain,
        SERVICE,
        None,
        &format!("{{ credited(ids: [{}]) }}", many.join(", "))
    )));
    for hidden in [
        "{ batch(nonce: 0) { requests } }",
        "{ batch(nonce: 0) { payments { request } } }",
        "{ batches { requests } }",
        "{ batches { owner } }",
    ] {
        for token in [Some(hers.as_str()), None] {
            assert!(refused(&ask(chain, SERVICE, token, hidden)), "{hidden}");
        }
    }

    // The service's own read of what it holds for an account is for its
    // query service: no account can ask it in a transaction, not even for
    // itself (it asks the query service, which knows who is signed in).
    for who in [alicesmith, other, SERVICE] {
        assert!(Wrapper::push_from(chain, who)
            .heldFor(alicesmith)
            .trace
            .error_text()
            .is_some_and(|e| e.contains("For the bridge's query service")));
    }
    // Nobody may call the query service's handler but the node.
    assert!(
        ethbridge_pkg::ethbridge_query::Wrapper::push_from(chain, alicesmith)
            .serveSys(
                HttpRequest {
                    method: "POST".into(),
                    target: "/pql".into(),
                    host: "eth.psibase.io".into(),
                    ..Default::default()
                },
                None,
                Some(alicesmith),
            )
            .trace
            .error
            .is_some()
    );
    Ok(())
}

#[psibase::test_case(packages("EthBridge", "EthRelay", "Signing"))]
fn backed_deposit_deterministic_signing_and_finalized_withdrawal(
    chain: Chain,
) -> Result<(), Error> {
    let f = fixture();
    let owner = account!("alicesmith");
    let treasury = account!("treasury");
    let publisher = account!("publisher");
    let providers = set_up(&chain, &f)?;
    bind(&chain, &f).ok()?;
    // The token `init` made is the bridge's, with the bridge's own account
    // name as its name, so that it is called `eth` and nothing longer; and
    // the bridge gave up taking funds back by its right as issuer.
    let token = chain
        .open::<_, ConfigTable>()
        .get_index_pk()
        .get(&())
        .unwrap()
        .token;
    let named = Tokens::push_from(&chain, owner)
        .getName(token)
        .get()?
        .expect("the token's name");
    assert_eq!(
        (named.issuer, named.name.text().as_deref()),
        (account!("eth"), Some("eth"))
    );
    let row = Tokens::push_from(&chain, owner)
        .getToken(token)
        .get()?
        .expect("the bridge's token");
    assert_eq!((row.issuer, row.precision), (account!("eth"), 8));
    assert!(row.flags.has(tokens::TokenSettings::UNRECALLABLE));
    at(&chain, 9014);
    push(
        &chain,
        vec![ethrelay::Wrapper::pack_from(publisher).update(fact(&f, "deposit_update"))],
        &[f["proofs"]["deposit_update"].clone()],
    )
    .ok()?;
    let block = f["evm"]["deposit"]["block"]["hash"]
        .as_str()
        .unwrap()
        .to_string();
    let deposit = Wrapper::pack_from(publisher).deposit(block, fact(&f, "deposit"));
    push(
        &chain,
        vec![deposit.clone()],
        &[f["proofs"]["deposit"].clone()],
    )
    .ok()?;
    assert!(
        push(&chain, vec![deposit], &[f["proofs"]["deposit"].clone()])
            .error_text()
            .unwrap()
            .contains("ETH deposit already credited")
    );
    let c = chain
        .open::<_, ConfigTable>()
        .get_index_pk()
        .get(&())
        .unwrap();
    assert_eq!((c.reserve, c.liability), (1000000, 1000000));
    let p = chain
        .open::<_, DepositTable>()
        .get_index_pk()
        .get(&1)
        .unwrap();
    assert_eq!((p.credited, p.fee, p.bounty), (999000, 1000, 500));
    // Everybody was paid into what the bridge holds for them: nothing
    // waits to be accepted, whatever each account says about the token.
    let held = |who: AccountNumber| {
        Tokens::push_from(&chain, who)
            .getEscrow(c.token, held_for(who))
            .get()
            .map(|q| q.amount.value)
    };
    assert_eq!(held(owner)?, 999000);
    assert_eq!((held(treasury)?, held(publisher)?), (500, 500));
    let own = |who: AccountNumber| {
        Tokens::push_from(&chain, who)
            .getBalance(c.token, who)
            .get()
            .map(|q| q.value)
    };
    assert_eq!(own(SERVICE)?, 0, "what was minted left in the same action");
    // To take it into their own balance an account accepts the token
    // first (the ledger's rule: a balance is opened by its owner's act).
    Tokens::push_from(&chain, owner).accept(c.token).get()?;
    // Nobody but the bridge puts the token into the bridge's own balance.
    Tokens::push_from(&chain, owner)
        .transfer(
            c.token,
            held_for(owner),
            Address::own(owner),
            1000u64.into(),
            "mine to take".into(),
            vec![],
            tokens::TransferFlags::NONE,
            tokens::Terms::NONE,
        )
        .get()?;
    assert!(Tokens::push_from(&chain, owner)
        .transfer(
            c.token,
            Address::own(owner),
            Address::own(SERVICE),
            1000u64.into(),
            "stray".into(),
            vec![],
            tokens::TransferFlags::NONE,
            tokens::Terms::NONE,
        )
        .trace
        .error
        .is_some());
    // Put back by the one transfer a user makes: a deposit into the escrow.
    Tokens::push_from(&chain, owner)
        .transfer(
            c.token,
            Address::own(owner),
            held_for(owner),
            1000u64.into(),
            "Authorize withdrawal".into(),
            vec![],
            tokens::TransferFlags::NONE,
            tokens::Terms::NONE,
        )
        .get()?;
    // More than was put up: refused, and nothing is locked.
    assert!(Wrapper::push_from(&chain, owner)
        .withdraw(
            f["evm"]["payments"][0]["address"].as_str().unwrap().into(),
            999000,
        )
        .trace
        .error
        .is_some());
    let request = Wrapper::push_from(&chain, owner)
        .withdraw(
            f["evm"]["payments"][0]["address"].as_str().unwrap().into(),
            800000,
        )
        .get()?;
    let committed = Wrapper::push_from(&chain, publisher).makeBatch();
    println!(
        "ETH_BRIDGE_DIRECT_METRIC {}",
        json!({"operation":"makeBatch","objective_ns":committed.trace.action_traces.iter().map(|a|a.total_time.ticks()).sum::<i64>()})
    );
    let batch = committed.get()?;
    assert_eq!(batch, 0);
    an_accounts_rows_are_answered_to_that_account_and_nobody_else(
        &chain,
        request,
        f["evm"]["payments"][0]["address"].as_str().unwrap(),
    )?;
    assert!(Wrapper::push_from(&chain, owner)
        .cancel(request)
        .trace
        .error
        .is_some());
    let b = chain
        .open::<_, BatchTable>()
        .get_index_pk()
        .get(&0)
        .unwrap();
    assert_eq!(b.digest, f["evm"]["digest"]);
    chain.start_block();
    chain.start_block();
    for i in 0..2 {
        let sig = signing_core::sign(
            &format!("{:02x}", i + 1).repeat(32),
            (i + 1) as u32,
            &[0, 0],
            &b.digest,
        )
        .unwrap();
        signing::Wrapper::push_from(&chain, providers[i])
            .publishSig(b.signing_requests[i], sig)
            .get()?;
        let gathered = Wrapper::push_from(&chain, publisher).gather(0, i as u8);
        println!(
            "ETH_BRIDGE_DIRECT_METRIC {}",
            json!({"operation":"gather","objective_ns":gathered.trace.action_traces.iter().map(|a|a.total_time.ticks()).sum::<i64>()})
        );
        gathered.get()?;
    }
    let b = chain
        .open::<_, BatchTable>()
        .get_index_pk()
        .get(&0)
        .unwrap();
    assert_eq!(b.calldata, f["evm"]["calldata"]);
    assert_eq!(b.signatures.iter().filter(|s| !s.is_empty()).count(), 2);
    at(&chain, 9024);
    push(
        &chain,
        vec![ethrelay::Wrapper::pack_from(publisher).update(fact(&f, "completed_update"))],
        &[f["proofs"]["completed_update"].clone()],
    )
    .ok()?;
    let complete = Wrapper::pack_from(publisher).complete(
        0,
        f["evm"]["completed"]["block"]["hash"]
            .as_str()
            .unwrap()
            .into(),
        fact(&f, "completed"),
    );
    push(
        &chain,
        vec![complete.clone()],
        &[f["proofs"]["completed"].clone()],
    )
    .ok()?;
    assert!(
        push(&chain, vec![complete], &[f["proofs"]["completed"].clone()])
            .error_text()
            .unwrap()
            .contains("ETH batch already completed")
    );
    let c = chain
        .open::<_, ConfigTable>()
        .get_index_pk()
        .get(&())
        .unwrap();
    assert_eq!(
        (c.reserve, c.liability, c.escrow, c.active, c.next_batch),
        (200000, 200000, 0, None, 1)
    );
    Ok(())
}
