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

fn bytes20(value: &Value) -> EthAddress {
    eth::bytes::<20>(value.as_str().unwrap()).unwrap()
}
fn bytes32(value: &Value) -> Hash {
    eth::bytes::<32>(value.as_str().unwrap()).unwrap()
}
/// The hash of the Ethereum block the fixture's evidence `name` is in.
fn block(f: &Value, name: &str) -> String {
    f["evm"][name]["block"]["hash"]
        .as_str()
        .unwrap()
        .to_string()
}
/// An action pushed with the proof of the fixture's evidence `name`.
fn proved(chain: &Chain, action: Action, f: &Value, name: &str) -> TransactionTrace {
    push(chain, vec![action], &[f["proofs"][name].clone()])
}
/// The relay is told of the next final block (`deposit_update`: block 2;
/// `completed_update`: block 3).
fn update(chain: &Chain, f: &Value, name: &str) {
    let action = ethrelay::Wrapper::pack_from(account!("publisher")).update(fact(f, name));
    proved(chain, action, f, name).ok().unwrap();
}
fn register(chain: &Chain, f: &Value, who: AccountNumber, name: &str) -> TransactionTrace {
    let action = Wrapper::pack_from(who).register(block(f, name), fact(f, name));
    proved(chain, action, f, name)
}
fn deposit(chain: &Chain, f: &Value, who: AccountNumber, name: &str) -> TransactionTrace {
    let action = Wrapper::pack_from(who).deposit(block(f, name), fact(f, name));
    proved(chain, action, f, name)
}
fn complete(chain: &Chain, f: &Value, batch: u64, name: &str) -> TransactionTrace {
    let action =
        Wrapper::pack_from(account!("publisher")).complete(batch, block(f, name), fact(f, name));
    proved(chain, action, f, name)
}
/// The words a transaction was refused with (none: it went through).
fn words(trace: &TransactionTrace) -> String {
    trace
        .error_text()
        .map(|said| said.to_string())
        .unwrap_or_default()
}
/// The transaction was refused, in words that have `said` in them.
#[track_caller]
fn refused_with(trace: &TransactionTrace, said: &str) {
    assert!(
        trace.error.is_some() && words(trace).contains(said),
        "refused with {:?}, not with {said:?}",
        trace.error.as_ref().map(|_| words(trace))
    );
}

/// The bridge is bound to the fixture's vault (`init`): a batch of
/// `batch_size`, a withdrawal fee of 1000 units of ETH, the treasury
/// `treasury`.
fn bind(chain: &Chain, f: &Value, batch_size: u32) -> TransactionTrace {
    bind_as(chain, f, SERVICE, batch_size)
}
fn bind_as(chain: &Chain, f: &Value, sender: AccountNumber, batch_size: u32) -> TransactionTrace {
    let action = Wrapper::pack_from(sender).init(
        1337,
        bytes32(&f["evm"]["deployment"]),
        bytes20(&f["evm"]["vault"]),
        block(f, "config"),
        fact(f, "account"),
        fact(f, "config"),
        account!("treasury"),
        batch_size,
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

fn config_row(chain: &Chain) -> Config {
    chain
        .open::<_, ConfigTable>()
        .get_index_pk()
        .get(&())
        .unwrap()
}
fn coin_row(chain: &Chain, token: u32) -> Coin {
    chain
        .open::<_, CoinTable>()
        .get_index_pk()
        .get(&token)
        .expect("the coin")
}
/// The coin of a contract (`ETH`: ETH), if the bridge has it.
fn coin_at(chain: &Chain, contract: &EthAddress) -> Option<Coin> {
    chain
        .open::<_, CoinTable>()
        .get_index_by_contract()
        .get(contract)
}
fn deposit_row(chain: &Chain, id: u64) -> Option<Deposit> {
    chain.open::<_, DepositTable>().get_index_pk().get(&id)
}
fn request_row(chain: &Chain, id: u64) -> Request {
    chain
        .open::<_, RequestTable>()
        .get_index_pk()
        .get(&id)
        .expect("the request")
}
fn batch_row(chain: &Chain, nonce: u64) -> Batch {
    chain
        .open::<_, BatchTable>()
        .get_index_pk()
        .get(&nonce)
        .expect("the batch")
}
fn signer_addresses(chain: &Chain) -> [EthAddress; 3] {
    [0u8, 1, 2].map(|index| {
        chain
            .open::<_, CustodyTable>()
            .get_index_pk()
            .get(&index)
            .unwrap()
            .address
    })
}
/// What the bridge holds for `who` of a coin's token.
fn held(chain: &Chain, token: u32, who: AccountNumber) -> u64 {
    Tokens::push_from(chain, who)
        .getEscrow(token, held_for(who))
        .get()
        .unwrap()
        .amount
        .value
}
/// What `who` has of a coin's token in its own balance.
fn own(chain: &Chain, token: u32, who: AccountNumber) -> u64 {
    Tokens::push_from(chain, who)
        .getBalance(token, who)
        .get()
        .unwrap()
        .value
}
/// How much of a coin's token exists.
fn supply(chain: &Chain, token: u32) -> u64 {
    let row = Tokens::push_from(chain, account!("alicesmith"))
        .getToken(token)
        .get()
        .unwrap()
        .expect("the token");
    row.issued - row.retired
}

/// Provider `i` publishes its signature of a batch's digest, as its daemon
/// does, and anybody has the bridge gather it.
fn sign_and_gather(
    chain: &Chain,
    providers: &[AccountNumber],
    batch: u64,
    i: usize,
) -> Result<(), Error> {
    let b = batch_row(chain, batch);
    let sig = signing_core::sign(
        &format!("{:02x}", i + 1).repeat(32),
        (i + 1) as u32,
        &[0, 0],
        &eth::hex(b.digest),
    )
    .unwrap();
    signing::Wrapper::push_from(chain, providers[i])
        .publishSig(b.signing_requests[i], sig)
        .get()?;
    Wrapper::push_from(chain, account!("publisher"))
        .gather(batch, i as u8)
        .get()?;
    Ok(())
}

/// A GraphQL query of the bridge's query service on `host`'s host, with
/// `token` (a session) or with none: the door the bridge's client plugin
/// asks at (query/src/graphql.rs).
fn ask(chain: &Chain, host: AccountNumber, token: Option<&str>, query: &str) -> Value {
    settle(chain);
    chain
        .graphql_auth(host, query, token.unwrap_or(""))
        .expect("a GraphQL reply")
}
/// WHAT THE RELAY HOLDS, AS THE BRIDGE'S QUERY SERVICE SAYS IT (`relay`): a
/// person's own proof of finality is made to agree with it on their
/// device, so it is the relay's row and nothing else. Null before the
/// relay is set up; then its network as it was set up with it, its period
/// and that period's committee; the next committee once an update named
/// it; and the finalized block as each update moves it.
///
/// The faults this catches: the current committee said in place of the
/// next (a client would then offer an update the relay refuses, or refuse
/// one it takes); the network said in another form than the relay hashes;
/// a query service that opens the relay's tables itself (it cannot).
#[psibase::test_case(packages("EthBridge", "EthRelay", "Signing"))]
fn the_relay_is_said_as_the_relay_holds_it(chain: Chain) -> Result<(), Error> {
    let f = fixture();
    let said = |chain: &Chain| {
        let reply = ask(
            chain,
            SERVICE,
            None,
            "{ relay { network period current next slot root } }",
        );
        assert!(!refused(&reply), "{reply}");
        reply["data"]["relay"].clone()
    };
    assert_eq!(said(&chain), Value::Null);
    boot(&chain, &f)?;
    let checkpoint = &f["proofs"]["bootstrap"]["fact"]["fact"];
    let relay = said(&chain);
    // (The very text the relay keeps: the same network, and the hash of
    // it is the one every fact of this network carries.)
    let network: eth::Network = serde_json::from_str(relay["network"].as_str().unwrap()).unwrap();
    assert_eq!(serde_json::to_value(&network).unwrap(), f["network"]);
    assert_eq!(json!(network.root()), checkpoint["network"]);
    assert_eq!(
        (number(&relay["period"]), number(&relay["slot"])),
        (9000 / eth::PERIOD, 9000)
    );
    // (A root is the `Hash` scalar here: bytes, whatever the relay keeps
    // it as. `hex_of` reads either way a door writes bytes.)
    assert_eq!(json!(hex_of(&relay["current"])), checkpoint["committee"]);
    assert_eq!(json!(hex_of(&relay["root"])), checkpoint["beacon"]);
    assert_eq!(relay["next"], Value::Null);
    // An update moves the finalized block and names the next committee.
    at(&chain, 9014);
    push(
        &chain,
        vec![ethrelay::Wrapper::pack_from(ethrelay::SERVICE).update(fact(&f, "deposit_update"))],
        &[f["proofs"]["deposit_update"].clone()],
    )
    .ok()?;
    let update = &f["proofs"]["deposit_update"]["fact"]["fact"];
    let relay = said(&chain);
    assert_eq!(number(&relay["slot"]), 9010);
    assert_eq!(json!(hex_of(&relay["root"])), update["finalized_root"]);
    assert_eq!(json!(hex_of(&relay["current"])), checkpoint["committee"]);
    assert_eq!(json!(hex_of(&relay["next"])), update["next_committee"]);
    assert_ne!(relay["next"], relay["current"]);
    // The client plugin's own text of this question and its own reading of
    // the answer say the same (a field renamed here alone fails here).
    let reply = ask(&chain, SERVICE, None, &plugin::proving_query(&[7, 8]));
    assert_eq!(
        plugin::credited_of(&reply.to_string()),
        Ok(vec![false, false]),
        "{reply}"
    );
    let held = plugin::relay_of(&reply.to_string())
        .unwrap_or_else(|e| panic!("{e}: {reply}"))
        .expect("the relay is set up");
    assert_eq!(json!(held.network), relay["network"]);
    assert_eq!((held.period, held.slot), (9000 / eth::PERIOD, 9010));
    assert_eq!(held.current, hex_of(&relay["current"]));
    assert_eq!(held.next, Some(hex_of(&relay["next"])));
    assert_eq!(held.root, hex_of(&relay["root"]));
    Ok(())
}
/// The time of the block being built (seconds since 1970): what an action
/// pushed now is told the time is.
fn time_of(chain: &Chain) -> u64 {
    let status = chain
        .kv_get::<psibase::StatusRow, _>(psibase::StatusRow::DB, &psibase::status_key())
        .expect("the chain's status")
        .expect("the chain's status");
    u64::from(status.current.time.ticks())
}
/// The block being built is finished and the next begun. (The tester
/// answers a query from the last block the chain FINISHED: what the
/// actions pushed since did is not in it until then. Each block is a
/// second of the chain's time, and so is each action pushed through the
/// service's wrapper, which begins a block after it: the slots the tests
/// move to leave minutes for these.)
fn settle(chain: &Chain) {
    chain.finish_block();
    chain.start_block();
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
/// Bytes of an answer (an address, a hash, a signature, a call), as their
/// hex digits. JSON has no bytes: a door writes them as a list of numbers
/// or as their hex digits, and either is read.
fn hex_of(value: &Value) -> String {
    match value {
        Value::String(digits) => digits.clone(),
        Value::Array(bytes) => eth::hex(
            bytes
                .iter()
                .map(|byte| u8::try_from(byte.as_u64().expect("a byte")).expect("a byte"))
                .collect::<Vec<u8>>(),
        ),
        other => panic!("not bytes: {other}"),
    }
}
/// A text of the fixture.
fn text(value: &Value) -> String {
    value.as_str().expect("a text").to_string()
}
/// The same query asked from another app's page, through the node
/// (`https://<app>/proxy/eth/graphql`), with that app's session.
fn ask_through(chain: &Chain, app: AccountNumber, token: &str, query: &str) -> Value {
    let body = HttpBody::graphql(query);
    settle(chain);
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

/// What the client plugin asks the query service, how it reads it, and
/// its fold of the service's events (see that file's head): the replay
/// test below asks the real query service with them, and applies the
/// events the service really emitted with them.
#[allow(dead_code)]
#[path = "../../client-plugin/src/queries.rs"]
mod plugin;

/// ONE THING THE SCENARIO DID that the bridge says something of.
#[derive(Clone, Copy, Debug)]
enum Step {
    /// `init`.
    Init,
    /// `register`: the coin's token.
    Registered(u32),
    /// `deposit`: the vault's number of the deposit.
    Deposited(u64),
    /// `withdraw` and `cancel`: the request.
    Asked(u64),
    Cancelled(u64),
    /// `makeBatch`, `gather` and `complete`: the batch.
    Made(u64),
    Gathered(u64),
    Completed(u64),
}

/// What the scenario leaves: the tokens of ETH, of TestCoin (18 decimals,
/// 8 places) and of TetherLike (6 and 6).
struct Scene {
    eth: u32,
    coin: u32,
    tether: u32,
}

/// THE WHOLE LIFE OF ETH AND OF EACH COIN, against the generator's
/// evidence (the vault's three blocks): the bridge is set up, both coins
/// are registered, alicesmith's three deposits are credited, and her
/// withdrawals leave in the vault's three batches: batch 0 (ETH alone,
/// made of one request after five minutes), batch 1 (ETH and both coins,
/// made at once of three requests) and batch 2 (its first payment is one
/// the vault KEPT). `after` is told each thing the bridge did, as it is
/// done; the rows and the token service's balances are held to their
/// figures here, in every test that runs this.
fn scenario(chain: &Chain, f: &Value, after: &mut dyn FnMut(Step)) -> Result<Scene, Error> {
    let (alice, treasury, publisher) = (
        account!("alicesmith"),
        account!("treasury"),
        account!("publisher"),
    );
    bind(chain, f, 3).ok()?;
    let eth = coin_at(chain, &ETH).expect("ETH's coin").token;
    after(Step::Init);
    // ETH's coin, and its token: the bridge's, named with the bridge's own
    // account name so that it is called `eth` and nothing longer, and not
    // to be taken back by its issuer.
    assert_eq!(
        coin_row(chain, eth),
        Coin {
            token: eth,
            contract: ETH,
            decimals: 18,
            places: 8,
            reserve: 0,
            liability: 0,
            locked: 0
        }
    );
    let named = Tokens::push_from(chain, alice)
        .getName(eth)
        .get()?
        .expect("the token's name");
    assert_eq!(
        (named.issuer, named.name.text().as_deref()),
        (account!("eth"), Some("eth"))
    );
    let token_row = |token: u32| {
        Tokens::push_from(chain, alice)
            .getToken(token)
            .get()
            .unwrap()
            .expect("the coin's token")
    };
    assert_eq!(
        (token_row(eth).issuer, token_row(eth).precision),
        (account!("eth"), 8)
    );
    // Not to be taken back, frozen or cancelled by the bridge.
    let every_issuer_right = tokens::TokenSettings::UNRECALLABLE
        .with(tokens::TokenSettings::UNFREEZABLE)
        .with(tokens::TokenSettings::UNCANCELLABLE);
    assert!(token_row(eth).flags.has(every_issuer_right));

    // Each coin's registration was proven in the vault's block 1, which
    // the relay holds from its checkpoint. Anyone proves it.
    let contracts = [0, 1].map(|index| bytes20(&f["evm"]["coins"][index]["contract"]));
    register(chain, f, publisher, "registered_coin").ok()?;
    let coin = coin_at(chain, &contracts[0])
        .expect("TestCoin's coin")
        .token;
    after(Step::Registered(coin));
    register(chain, f, alice, "registered_tether").ok()?;
    let tether = coin_at(chain, &contracts[1])
        .expect("TetherLike's coin")
        .token;
    after(Step::Registered(tether));
    assert!(eth != coin && eth != tether && coin != tether);
    for (token, contract, decimals, places) in
        [(coin, contracts[0], 18, 8), (tether, contracts[1], 6, 6)]
    {
        assert_eq!(
            coin_row(chain, token),
            Coin {
                token,
                contract,
                decimals,
                places,
                reserve: 0,
                liability: 0,
                locked: 0
            }
        );
        // The coin's token is the bridge's, with the coin's places, not to
        // be taken back, frozen or cancelled, and WITHOUT A NAME: the
        // bridge gave it none, and read none from the coin's contract.
        let row = token_row(token);
        assert_eq!((row.issuer, row.precision), (account!("eth"), places));
        assert!(row.flags.has(every_issuer_right));
        assert!(Tokens::push_from(chain, alice)
            .getName(token)
            .get()?
            .is_none());
    }
    // WHAT A WALLET SHOWS OF EACH, as the token service answers anybody
    // (the words spelled out here, not the bridge's own constants; the two
    // contracts as a second program wrote them in the checksum form): what
    // ETH is, each coin by the contract it stands for, none with a display
    // name or words for a coin's rim; and the name of what the bridge
    // holds for an account, its one kind.
    let shown = ask(
        chain,
        Tokens::SERVICE,
        Some(&chain.login(alice, Tokens::SERVICE)?),
        &format!(
            "query {{ tokensDisplay(ids: [{eth}, {coin}, {tether}]) {{ tokenId displayName description rim }} \
             kindNames(trustees: [\"eth\"]) {{ trustee kind name }} }}"
        ),
    );
    let words = |token: u32, description: &str| json!({ "tokenId": token, "displayName": "", "description": description, "rim": "" });
    assert_eq!(
        shown["data"],
        json!({
            "tokensDisplay": [
                words(eth, "Ether, kept 1 for 1 by the bridge"),
                words(coin, "Ethereum coin 0x5b1869D9A4C187F2EAa108f3062412ecf0526b24"),
                words(tether, "Ethereum coin 0xCfEB869F69431e42cdB54A4F4f105C19C080A601"),
            ],
            "kindNames": [{ "trustee": "eth", "kind": 16, "name": "Held for you" }],
        }),
        "{shown}"
    );

    // The deposits (the vault's block 2): 1,000,000 units of ETH, 5
    // TestCoin and 250 TetherLike, each for alicesmith, each proven by the
    // publisher. One percent is kept, half of it the publisher's.
    at(chain, 9014);
    update(chain, f, "deposit_update");
    let deposits = [
        ("deposit", 1, eth, 1_000_000u64),
        ("deposit_coin", 2, coin, 500_000_000),
        ("deposit_tether", 3, tether, 250_000_000),
    ];
    for (name, id, token, amount) in deposits {
        deposit(chain, f, publisher, name).ok()?;
        after(Step::Deposited(id));
        let (fee, bounty) = (amount / 100, amount / 200);
        let row = deposit_row(chain, id).expect("the deposit");
        assert_eq!(
            (
                row.owner,
                row.token,
                row.amount,
                row.credited,
                row.fee,
                row.bounty,
                row.publisher
            ),
            (alice, token, amount, amount - fee, fee, bounty, publisher),
            "{name}"
        );
        assert_eq!(eth::hex(row.block), block(f, name));
        let row = coin_row(chain, token);
        assert_eq!(
            (row.reserve, row.liability, row.locked),
            (amount, amount, 0)
        );
        // Everybody was paid into what the bridge holds for them, in the
        // coin's own token: nothing waits to be accepted.
        assert_eq!(held(chain, token, alice), amount - fee, "{name}");
        assert_eq!(held(chain, token, treasury), fee - bounty, "{name}");
        assert_eq!(held(chain, token, publisher), bounty, "{name}");
        assert_eq!(own(chain, token, SERVICE), 0, "what was minted left");
        assert_eq!(supply(chain, token), amount);
        // Credited once.
        refused_with(
            &deposit(chain, f, publisher, name),
            "ETH deposit already credited",
        );
    }

    // A withdrawal of ETH is asked for and cancelled; another is asked for.
    let to = bytes20(&f["evm"]["payments"][0]["address"]);
    let to_2 = bytes20(&f["evm"]["mixed"]["payments"][2]["address"]);
    let refuser = bytes20(&f["evm"]["refuser"]);
    let withdraw = |token: u32, receiver: EthAddress, amount: u64| {
        Wrapper::push_from(chain, alice)
            .withdraw(token, receiver, amount)
            .get()
    };
    assert_eq!(withdraw(eth, to, 100_000)?, 1);
    after(Step::Asked(1));
    assert_eq!(coin_row(chain, eth).locked, 101_000);
    Wrapper::push_from(chain, alice).cancel(1).get()?;
    after(Step::Cancelled(1));
    assert_eq!(coin_row(chain, eth).locked, 0);
    assert_eq!(held(chain, eth, alice), 990_000);
    assert_eq!(withdraw(eth, to, 800_000)?, 2);
    after(Step::Asked(2));
    assert_eq!(coin_row(chain, eth).locked, 801_000);
    assert_eq!(own(chain, eth, SERVICE), 801_000);
    assert_eq!(held(chain, eth, alice), 189_000);

    // Batch 0: one request is fewer than three, so it waits five minutes.
    refused_with(
        &Wrapper::push_from(chain, publisher).makeBatch().trace,
        "ETH batch waits five minutes or request threshold",
    );
    at(chain, 9070);
    assert_eq!(Wrapper::push_from(chain, publisher).makeBatch().get()?, 0);
    after(Step::Made(0));
    // What the bridge asks its signers to sign is what the vault itself
    // answers as the batch's digest.
    assert_eq!(eth::hex(batch_row(chain, 0).digest), f["evm"]["digest"]);
    refused_with(
        &Wrapper::push_from(chain, alice).cancel(2).trace,
        "Committed ETH withdrawal cannot be cancelled",
    );
    refused_with(
        &Wrapper::push_from(chain, publisher).makeBatch().trace,
        "Prior ETH batch must finalize first",
    );
    let providers = signing_providers();
    let call = |nonce: u64| {
        let reply = ask(
            chain,
            SERVICE,
            None,
            &format!("{{ batch(nonce: {nonce}) {{ call }} }}"),
        );
        hex_of(&reply["data"]["batch"]["call"])
    };
    chain.start_block();
    chain.start_block();
    sign_and_gather(chain, &providers, 0, 1)?;
    after(Step::Gathered(0));
    assert_eq!(call(0), "", "one signature is no call");
    sign_and_gather(chain, &providers, 0, 0)?;
    after(Step::Gathered(0));
    // The call the bridge gives for the batch is, byte for byte, the call
    // the vault took in the EVM.
    assert_eq!(call(0), f["evm"]["calldata"].as_str().unwrap());
    // Its execution is proven (the vault's block 3): the request is paid,
    // its units are burned, and its fee is the treasury's.
    update(chain, f, "completed_update");
    // (Not with another batch's proof.)
    refused_with(
        &complete(chain, f, 0, "completed_mixed"),
        "ETH vault executed different payments",
    );
    complete(chain, f, 0, "completed").ok()?;
    after(Step::Completed(0));
    refused_with(
        &complete(chain, f, 0, "completed"),
        "ETH batch already completed",
    );
    let row = coin_row(chain, eth);
    assert_eq!(
        (row.reserve, row.liability, row.locked),
        (200_000, 200_000, 0)
    );
    assert_eq!(supply(chain, eth), 200_000);
    assert_eq!(held(chain, eth, treasury), 5000 + 1000);
    let paid = request_row(chain, 2);
    assert_eq!(
        (paid.status, paid.batch, paid.fee),
        (ui::status::PAID, Some(0), 1000)
    );
    assert!(paid.finished >= paid.created + 300);

    // Batch 1: ETH and both coins. Three requests make a batch at once.
    assert_eq!(withdraw(eth, to, 100_000)?, 3);
    after(Step::Asked(3));
    assert_eq!(withdraw(coin, to, 300_000_000)?, 4);
    after(Step::Asked(4));
    assert_eq!(withdraw(tether, to_2, 200_000_000)?, 5);
    after(Step::Asked(5));
    // Each coin's own token was locked, and the fee, which is in ETH, was
    // charged on the withdrawal of ETH only.
    assert_eq!(
        [eth, coin, tether].map(|token| coin_row(chain, token).locked),
        [101_000, 300_000_000, 200_000_000]
    );
    assert_eq!([3, 4, 5].map(|id| request_row(chain, id).fee), [1000, 0, 0]);
    assert_eq!(Wrapper::push_from(chain, publisher).makeBatch().get()?, 1);
    after(Step::Made(1));
    let made = batch_row(chain, 1);
    assert_eq!(eth::hex(made.digest), f["evm"]["mixed"]["digest"]);
    assert_eq!(
        made.payments,
        vec![
            Paid {
                request: 3,
                token: eth,
                receiver: to,
                units: 100_000
            },
            Paid {
                request: 4,
                token: coin,
                receiver: to,
                units: 300_000_000
            },
            Paid {
                request: 5,
                token: tether,
                receiver: to_2,
                units: 200_000_000
            },
        ]
    );
    chain.start_block();
    chain.start_block();
    for i in [0, 1] {
        sign_and_gather(chain, &providers, 1, i)?;
        after(Step::Gathered(1));
    }
    assert_eq!(call(1), f["evm"]["mixed"]["calldata"].as_str().unwrap());
    // (Not with the proof of the batch before it, or after it.)
    refused_with(
        &complete(chain, f, 1, "completed"),
        "ETH vault executed different payments",
    );
    refused_with(
        &complete(chain, f, 1, "completed_kept"),
        "ETH vault executed different payments",
    );
    complete(chain, f, 1, "completed_mixed").ok()?;
    after(Step::Completed(1));
    // Each request's units were burned of its own coin, and no other.
    for (token, reserve) in [(eth, 100_000), (coin, 200_000_000), (tether, 50_000_000)] {
        let row = coin_row(chain, token);
        assert_eq!(
            (row.reserve, row.liability, row.locked),
            (reserve, reserve, 0)
        );
        assert_eq!(supply(chain, token), reserve);
        assert_eq!(own(chain, token, SERVICE), 0);
    }
    // The treasury has the fee of the second withdrawal of ETH too, and of
    // the coins what their deposits' fees were: a withdrawal of a coin
    // cost nothing.
    assert_eq!(held(chain, eth, treasury), 5000 + 1000 + 1000);
    assert_eq!(held(chain, coin, treasury), 2_500_000);
    assert_eq!(held(chain, tether, treasury), 1_250_000);

    // Batch 2: its first payment (ETH, to a contract that refuses it) is
    // one the vault KEPT for its receiver. Here it is paid all the same:
    // the vault no longer counts it as deposited, and the receiver
    // collects it from the vault.
    assert_eq!(withdraw(eth, refuser, 50_000)?, 6);
    after(Step::Asked(6));
    assert_eq!(withdraw(coin, to, 100_000_000)?, 7);
    after(Step::Asked(7));
    at(chain, 9150);
    assert_eq!(Wrapper::push_from(chain, publisher).makeBatch().get()?, 2);
    after(Step::Made(2));
    assert_eq!(
        eth::hex(batch_row(chain, 2).digest),
        f["evm"]["kept"]["digest"]
    );
    chain.start_block();
    chain.start_block();
    for i in [1, 0] {
        sign_and_gather(chain, &providers, 2, i)?;
        after(Step::Gathered(2));
    }
    assert_eq!(call(2), f["evm"]["kept"]["calldata"].as_str().unwrap());
    complete(chain, f, 2, "completed_kept").ok()?;
    after(Step::Completed(2));
    assert_eq!(
        [6, 7].map(|id| request_row(chain, id).status),
        [ui::status::PAID; 2]
    );
    for (token, reserve) in [(eth, 50_000), (coin, 100_000_000), (tether, 50_000_000)] {
        let row = coin_row(chain, token);
        assert_eq!(
            (row.reserve, row.liability, row.locked),
            (reserve, reserve, 0)
        );
        assert_eq!(supply(chain, token), reserve);
    }
    let c = config_row(chain);
    assert_eq!((c.active, c.next_batch, c.next_request), (None, 3, 8));
    // What is left of each coin is held for somebody: for alicesmith what
    // she did not withdraw, and the fees.
    assert_eq!(
        held(chain, eth, alice),
        990_000 - 801_000 - 101_000 - 51_000
    );
    assert_eq!(held(chain, coin, alice), 495_000_000 - 400_000_000);
    assert_eq!(held(chain, tether, alice), 247_500_000 - 200_000_000);
    Ok(Scene { eth, coin, tether })
}
fn signing_providers() -> Vec<AccountNumber> {
    vec![account!("sigone"), account!("sigtwo"), account!("sigtri")]
}

/// An event, with who it was sent to (`None`: everybody).
type Said = (Option<Vec<AccountNumber>>, BridgeUi);

// WHAT EACH ROW IS AS AN EVENT, as the test reads the rows (the service's
// own mapping is in its `say_*`): each member from the column of its name.
fn terms_said(chain: &Chain) -> Said {
    let c = config_row(chain);
    let custody = |index: u8| {
        chain
            .open::<_, CustodyTable>()
            .get_index_pk()
            .get(&index)
            .unwrap()
    };
    (
        None,
        BridgeUi::Terms {
            chain_id: c.chain_id,
            vault: c.vault,
            paused: c.paused,
            fee_bps: c.fee_bps,
            publisher_bps: c.publisher_bps,
            next_fee_bps: c.next_fee_bps,
            next_publisher_bps: c.next_publisher_bps,
            next_fee_at: c.next_fee_at,
            withdrawal_fee: c.withdrawal_fee,
            batch_size: c.batch_size,
            treasury: c.treasury,
            provider_0: custody(0).provider,
            signer_0: custody(0).address,
            provider_1: custody(1).provider,
            signer_1: custody(1).address,
            provider_2: custody(2).provider,
            signer_2: custody(2).address,
        },
    )
}
fn coin_said(chain: &Chain, token: u32) -> Said {
    let c = coin_row(chain, token);
    (
        None,
        BridgeUi::Coin {
            token: c.token,
            contract: c.contract,
            decimals: c.decimals,
            places: c.places,
            reserve: c.reserve,
            locked: c.locked,
        },
    )
}
fn credited_said(chain: &Chain, id: u64) -> Said {
    let d = deposit_row(chain, id).expect("the deposit");
    (
        Some(vec![d.owner]),
        BridgeUi::Credited {
            owner: d.owner,
            id: d.id,
            token: d.token,
            amount: d.amount,
            credited: d.credited,
            fee: d.fee,
            bounty: d.bounty,
            publisher: d.publisher,
            block: d.block,
            time: d.time,
        },
    )
}
fn request_said(chain: &Chain, id: u64) -> Said {
    let r = request_row(chain, id);
    (
        Some(vec![r.owner]),
        BridgeUi::Request {
            owner: r.owner,
            id: r.id,
            token: r.token,
            receiver: r.receiver,
            amount: r.amount,
            fee: r.fee,
            created: r.created,
            finished: r.finished,
            status: r.status,
            batch: r.batch,
        },
    )
}
fn batch_said(chain: &Chain, nonce: u64) -> Said {
    let b = batch_row(chain, nonce);
    let signers = signer_addresses(chain);
    let mut gathered = 0u8;
    let mut ready: Vec<(EthAddress, [u8; 65])> = vec![];
    for (i, signature) in b.signatures.iter().enumerate() {
        if !signature.is_empty() {
            gathered |= 1 << i;
            ready.push((
                signers[i],
                signature.as_slice().try_into().expect("65 bytes"),
            ));
        }
    }
    // Two of them, in the order the vault asks for: by the signer's address.
    ready.sort();
    let signatures = if ready.len() >= 2 {
        ready[..2].iter().map(|signed| signed.1).collect()
    } else {
        vec![]
    };
    (
        None,
        BridgeUi::Batch {
            nonce: b.nonce,
            status: b.status,
            gathered,
            made: b.made,
            settled: b.settled,
            block: b.block,
            digest: b.digest,
            payments: psio::pssz::BoundedList(
                b.payments
                    .iter()
                    .map(|p| ui::Payment {
                        token: p.token,
                        receiver: p.receiver,
                        units: p.units,
                    })
                    .collect(),
            ),
            signatures: psio::pssz::BoundedList(signatures),
        },
    )
}

/// EVERY CHANGE A CLIENT SHOWS IS SAID ONCE, WHOLE, TO WHOM IT CONCERNS,
/// IN THE ORDER IT HAPPENED: for each action of the scenario (the whole
/// life of ETH and of two coins), the UI events it emits are exactly
/// these, each to exactly this audience.
///
/// The faults this catches: an event left out, said twice, said to the
/// wrong audience (a deposit or a withdrawal to everybody; a batch or a
/// coin to its owners only), the order turned, a member mapped from the
/// wrong column, a coin said by an action that changed none of its counts
/// (`makeBatch`, `gather`), the wrong coin said, and anything said by an
/// action that was refused (the scenario's refusals are between its
/// steps: what one said would be found at the next).
#[psibase::test_case(packages("EthBridge", "EthRelay", "Signing"))]
fn every_change_is_said_once_to_whom_it_concerns(chain: Chain) -> Result<(), Error> {
    let f = fixture();
    let (alice, treasury, publisher) = (
        account!("alicesmith"),
        account!("treasury"),
        account!("publisher"),
    );
    set_up(&chain, &f)?;
    // (Nothing of the bridge's was said yet: asking for its keys says
    // nothing a client shows.)
    assert_eq!(ui_events(&chain), vec![]);
    let to = bytes20(&f["evm"]["payments"][0]["address"]);
    let to_2 = bytes20(&f["evm"]["mixed"]["payments"][2]["address"]);
    let mut gathers = 0;
    let mut steps = 0;
    let scene = scenario(&chain, &f, &mut |step| {
        steps += 1;
        let said = ui_events(&chain);
        let expected: Vec<Said> = match step {
            // The terms, then ETH's coin.
            Step::Init => {
                let eth = coin_at(&chain, &ETH).unwrap().token;
                vec![terms_said(&chain), coin_said(&chain, eth)]
            }
            Step::Registered(token) => vec![coin_said(&chain, token)],
            // The deposit to its owner, then its coin (the reserve grew).
            Step::Deposited(id) => {
                let token = deposit_row(&chain, id).unwrap().token;
                vec![credited_said(&chain, id), coin_said(&chain, token)]
            }
            // The request to its owner, then its coin (what is locked
            // changed).
            Step::Asked(id) | Step::Cancelled(id) => vec![
                request_said(&chain, id),
                coin_said(&chain, request_row(&chain, id).token),
            ],
            // Each request it took, then the batch. No coin: none of a
            // coin's counts changed.
            Step::Made(nonce) => {
                let mut all: Vec<Said> = batch_row(&chain, nonce)
                    .payments
                    .iter()
                    .map(|p| request_said(&chain, p.request))
                    .collect();
                all.push(batch_said(&chain, nonce));
                all
            }
            Step::Gathered(nonce) => vec![batch_said(&chain, nonce)],
            // Each request it paid, then the batch, then each coin it paid
            // of, once, in the order of the payments.
            Step::Completed(nonce) => {
                let batch = batch_row(&chain, nonce);
                let mut all: Vec<Said> = batch
                    .payments
                    .iter()
                    .map(|p| request_said(&chain, p.request))
                    .collect();
                all.push(batch_said(&chain, nonce));
                let mut tokens: Vec<u32> = vec![];
                for p in &batch.payments {
                    if !tokens.contains(&p.token) {
                        tokens.push(p.token);
                    }
                }
                all.extend(tokens.into_iter().map(|token| coin_said(&chain, token)));
                all
            }
        };
        assert_eq!(said, expected, "{step:?}");
        // A deposit and a withdrawal are their owner's and nobody else's;
        // the terms, a coin and a batch are everybody's.
        for (readers, event) in &said {
            match event {
                BridgeUi::Credited { .. } | BridgeUi::Request { .. } => {
                    assert_eq!(readers, &Some(vec![alice]), "{step:?}: {event:?}")
                }
                _ => assert_eq!(readers, &None, "{step:?}: {event:?}"),
            }
        }
        // And some of them as figures, written out.
        let events: Vec<&BridgeUi> = said.iter().map(|(_, event)| event).collect();
        match step {
            Step::Init => {
                let eth = coin_at(&chain, &ETH).unwrap().token;
                let signer = |index: usize| bytes20(&f["evm"]["signer_addresses"][index]);
                assert_eq!(
                    events,
                    [
                        &BridgeUi::Terms {
                            chain_id: 1337,
                            vault: bytes20(&f["evm"]["vault"]),
                            paused: false,
                            fee_bps: 100,
                            publisher_bps: 5000,
                            next_fee_bps: 100,
                            next_publisher_bps: 5000,
                            next_fee_at: 0,
                            withdrawal_fee: 1000,
                            batch_size: 3,
                            treasury,
                            provider_0: account!("sigone"),
                            signer_0: signer(0),
                            provider_1: account!("sigtwo"),
                            signer_1: signer(1),
                            provider_2: account!("sigtri"),
                            signer_2: signer(2),
                        },
                        &BridgeUi::Coin {
                            token: eth,
                            contract: ETH,
                            decimals: 18,
                            places: 8,
                            reserve: 0,
                            locked: 0,
                        },
                    ]
                );
            }
            Step::Deposited(2) => {
                let row = deposit_row(&chain, 2).unwrap();
                assert_eq!(
                    events,
                    [
                        &BridgeUi::Credited {
                            owner: alice,
                            id: 2,
                            token: row.token,
                            amount: 500_000_000,
                            credited: 495_000_000,
                            fee: 5_000_000,
                            bounty: 2_500_000,
                            publisher,
                            block: bytes32(&f["evm"]["deposit_coin"]["block"]["hash"]),
                            time: row.time,
                        },
                        &BridgeUi::Coin {
                            token: row.token,
                            contract: bytes20(&f["evm"]["coins"][0]["contract"]),
                            decimals: 18,
                            places: 8,
                            reserve: 500_000_000,
                            locked: 0,
                        },
                    ]
                );
                assert!(row.time > 1_700_000_000);
            }
            Step::Asked(5) => {
                let row = request_row(&chain, 5);
                assert_eq!(
                    events,
                    [
                        &BridgeUi::Request {
                            owner: alice,
                            id: 5,
                            token: row.token,
                            receiver: to_2,
                            amount: 200_000_000,
                            fee: 0,
                            created: row.created,
                            finished: 0,
                            status: ui::status::QUEUED,
                            batch: None,
                        },
                        &BridgeUi::Coin {
                            token: row.token,
                            contract: bytes20(&f["evm"]["coins"][1]["contract"]),
                            decimals: 6,
                            places: 6,
                            reserve: 250_000_000,
                            locked: 200_000_000,
                        },
                    ]
                );
            }
            Step::Made(1) => {
                let tokens: Vec<u32> = [3, 4, 5]
                    .iter()
                    .map(|id| request_row(&chain, *id).token)
                    .collect();
                assert_eq!(events.len(), 4);
                for (event, id) in events[..3].iter().zip([3u64, 4, 5]) {
                    assert!(
                        matches!(event, BridgeUi::Request { id: said, status: ui::status::IN_BATCH, batch: Some(1), finished: 0, .. } if *said == id),
                        "{event:?}"
                    );
                }
                assert_eq!(
                    events[3],
                    &BridgeUi::Batch {
                        nonce: 1,
                        status: ui::batch_status::OUTSTANDING,
                        gathered: 0,
                        made: batch_row(&chain, 1).made,
                        settled: 0,
                        block: [0; 32],
                        digest: bytes32(&f["evm"]["mixed"]["digest"]),
                        payments: psio::pssz::BoundedList(vec![
                            ui::Payment {
                                token: tokens[0],
                                receiver: to,
                                units: 100_000
                            },
                            ui::Payment {
                                token: tokens[1],
                                receiver: to,
                                units: 300_000_000
                            },
                            ui::Payment {
                                token: tokens[2],
                                receiver: to_2,
                                units: 200_000_000
                            },
                        ]),
                        signatures: psio::pssz::BoundedList(vec![]),
                    }
                );
            }
            Step::Gathered(1) => {
                gathers += 1;
                let BridgeUi::Batch {
                    gathered,
                    signatures,
                    status,
                    ..
                } = events[0]
                else {
                    panic!("{events:?}")
                };
                let standard: Vec<String> = signatures.0.iter().map(eth::hex).collect();
                if gathers == 1 {
                    // One signature: said gathered, and no call can be made.
                    assert_eq!((*gathered, standard.len()), (0b001, 0));
                } else {
                    // Two: the two the vault takes, in its order, byte for
                    // byte the two the generator signed with.
                    assert_eq!(*gathered, 0b011);
                    assert_eq!(
                        standard,
                        [0, 1].map(|i| f["evm"]["mixed"]["signatures"][i]["standard"]
                            .as_str()
                            .unwrap()
                            .to_string())
                    );
                }
                assert_eq!(*status, ui::batch_status::OUTSTANDING);
            }
            Step::Completed(1) => {
                assert_eq!(events.len(), 7, "three requests, the batch, three coins");
                for (event, id) in events[..3].iter().zip([3u64, 4, 5]) {
                    assert!(
                        matches!(event, BridgeUi::Request { id: said, status: ui::status::PAID, batch: Some(1), finished, .. } if *said == id && *finished > 0),
                        "{event:?}"
                    );
                }
                assert!(
                    matches!(events[3], BridgeUi::Batch { nonce: 1, status: ui::batch_status::SETTLED, gathered: 0b011, block, settled, .. }
                        if *block == bytes32(&f["evm"]["completed_mixed"]["block"]["hash"]) && *settled > 0),
                    "{:?}",
                    events[3]
                );
                let counts: Vec<(u64, u64)> = events[4..]
                    .iter()
                    .map(|event| match event {
                        BridgeUi::Coin {
                            reserve, locked, ..
                        } => (*reserve, *locked),
                        other => panic!("{other:?}"),
                    })
                    .collect();
                assert_eq!(
                    counts,
                    [(100_000, 0), (200_000_000, 0), (50_000_000, 0)],
                    "ETH, TestCoin, TetherLike"
                );
            }
            _ => {}
        }
    })?;
    // (`init`; two coins; three deposits; a request asked and cancelled;
    // seven asked; three batches made, each gathered twice and completed.)
    assert_eq!(steps, 1 + 2 + 3 + (7 + 1) + 3 * (1 + 2 + 1));
    assert_eq!(gathers, 2);
    // What says nothing: an action that was refused, `clean`, and a read.
    refused_with(
        &Wrapper::push_from(&chain, alice)
            .withdraw(scene.eth, [0; 20], 1)
            .trace,
        "Zero Ethereum recipient",
    );
    assert_eq!(Wrapper::push_from(&chain, alice).clean(64).get()?, 0);
    Wrapper::push_from(&chain, alice)
        .getCoin(scene.coin)
        .get()?;
    assert_eq!(ui_events(&chain), vec![]);
    Ok(())
}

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
        plugin::public_of(&public.to_string())
            .unwrap_or_else(|e| panic!("{account}: {e}: {public}")),
        plugin::mine_of(&mine.to_string()).unwrap_or_else(|e| panic!("{account}: {e}: {mine}")),
    )
}

/// THE EVENTS ARE ENOUGH: a client that read the bridge ONCE (before it
/// was even set up) and from then on only applied the events it was sent,
/// with the client plugin's own fold, holds after every action of the
/// scenario exactly what a new client reads from the query service then:
/// the terms, every coin, every batch with its payments and signatures,
/// and its own deposits and withdrawals with their coins. For the
/// depositor who withdraws, a publisher, the treasury and an outsider; and
/// nobody but the depositor is sent anything that is one account's.
///
/// And a batch's call is what a client makes of what it holds: the
/// payments with each coin's contract, and the two signatures.
///
/// The faults this catches: a change no event says (the open view would
/// be wrong until it is opened anew), an event that says less than the
/// row (a member the query service answers and the event lacks, or maps
/// otherwise), the fold putting a member in the wrong place or a row in
/// the wrong order, the query service and the plugin disagreeing on a
/// field's name or a value's form, and an account's deposit or withdrawal
/// sent to somebody else.
#[psibase::test_case(packages("EthBridge", "EthRelay", "Signing"))]
fn a_client_that_folds_the_events_it_is_sent_holds_what_a_new_client_reads(
    chain: Chain,
) -> Result<(), Error> {
    let f = fixture();
    let (alice, publisher, treasury, outsider) = (
        account!("alicesmith"),
        account!("publisher"),
        account!("treasury"),
        account!("outsider"),
    );
    set_up(&chain, &f)?;
    chain.new_account(outsider)?;
    assert_eq!(ui_events(&chain), vec![]);

    // Each opens its client before the bridge is set up: ONE read.
    let mut clients: Vec<Client> = [alice, publisher, treasury, outsider]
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
    let scene = scenario(&chain, &f, &mut |step| {
        let events = ui_events(&chain);
        assert!(!events.is_empty(), "{step:?}: something was said");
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
            assert_eq!(client.public, public, "{step:?}: {}", client.account);
            assert_eq!(client.mine, mine, "{step:?}: {}", client.account);
        }
        // Each batch's detail is the batch as it is held, and its call is
        // what the outsider's client makes of what it holds: no row is
        // read for it, and no request is known to it.
        let held = &clients[3].public;
        for batch in &held.batches {
            let reply = ask(&chain, SERVICE, None, &plugin::batch_query(batch.nonce));
            let detail = plugin::batch_of(&reply.to_string())
                .unwrap()
                .expect("the batch");
            assert_eq!(&detail.batch, batch, "{step:?}");
            let call = if batch.ready() {
                let payments: Vec<bridge::Payment> = batch
                    .payments
                    .iter()
                    .map(|p| bridge::Payment {
                        request: 0,
                        coin: eth::bytes::<20>(
                            &held
                                .coins
                                .iter()
                                .find(|coin| coin.token == p.token)
                                .expect("its coin is held")
                                .contract,
                        )
                        .unwrap(),
                        receiver: eth::bytes::<20>(&p.receiver).unwrap(),
                        units: p.units,
                    })
                    .collect();
                let signatures: Vec<[u8; 65]> = batch
                    .signatures
                    .iter()
                    .map(|signature| eth::bytes::<65>(signature).unwrap())
                    .collect();
                eth::hex(bridge::calldata(batch.nonce, &payments, &signatures).unwrap())
            } else {
                String::new()
            };
            assert_eq!(detail.call, call, "{step:?}: batch {}", batch.nonce);
        }
    })?;

    // What the depositor holds at the end, of what the scenario did.
    let hers = &clients[0];
    assert_eq!(
        hers.mine
            .deposits
            .iter()
            .map(|d| (d.id, d.token, d.credited))
            .collect::<Vec<_>>(),
        vec![
            (3, scene.tether, 247_500_000),
            (2, scene.coin, 495_000_000),
            (1, scene.eth, 990_000)
        ]
    );
    assert_eq!(
        hers.mine
            .withdrawals
            .iter()
            .map(|w| (w.id, w.token, w.status, w.batch))
            .collect::<Vec<_>>(),
        vec![
            (7, scene.coin, ui::status::PAID, Some(2)),
            (6, scene.eth, ui::status::PAID, Some(2)),
            (5, scene.tether, ui::status::PAID, Some(1)),
            (4, scene.coin, ui::status::PAID, Some(1)),
            (3, scene.eth, ui::status::PAID, Some(1)),
            (2, scene.eth, ui::status::PAID, Some(0)),
            (1, scene.eth, ui::status::CANCELLED, None)
        ]
    );
    // (Three deposits; a withdrawal asked for and cancelled; six asked
    // for, put into a batch, paid.)
    assert_eq!(hers.own, 3 + 2 + 6 * 3);
    let settled = hers.public.clone();
    assert_eq!(
        (
            settled.bridge.as_ref().map(|b| b.batch),
            settled
                .coins
                .iter()
                .map(|c| (c.token, c.reserve, c.locked))
                .collect::<Vec<_>>(),
            settled
                .batches
                .iter()
                .map(|b| (b.nonce, b.status, b.gathered, b.ready(), b.payments.len()))
                .collect::<Vec<_>>()
        ),
        (
            Some(None),
            vec![
                (scene.eth, 50_000, 0),
                (scene.coin, 100_000_000, 0),
                (scene.tether, 50_000_000, 0)
            ],
            vec![
                (2, ui::batch_status::SETTLED, 0b011, true, 2),
                (1, ui::batch_status::SETTLED, 0b011, true, 3),
                (0, ui::batch_status::SETTLED, 0b011, true, 1)
            ]
        )
    );
    // Everybody else holds the same of what is everybody's, and was sent
    // NOTHING that is one account's: the publisher who proved her deposits
    // and made her batches, the treasury that was paid her fees, an
    // outsider.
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

/// AN EVENT'S DATA IS BOUNDED BY ITS TYPE: every member has a fixed size
/// but a batch's payments (at most 32) and its signatures (at most two),
/// so the largest of each event is this, and all are below the 2,048
/// bytes an event's data may be (`psibase/UiEvent.hpp`). And each is sent
/// to one account or to everybody: never to more than 64.
///
/// The fault this catches: a member added or widened, or a list's bound
/// raised, without the bound being looked at again.
#[test]
fn the_largest_event_is_as_large_as_its_declaration_says() {
    use crate::ui::{
        MAX_BATCH_DATA, MAX_COIN_DATA, MAX_CREDITED_DATA, MAX_PAYMENTS, MAX_REQUEST_DATA,
        MAX_TERMS_DATA,
    };
    let account = AccountNumber::new(u64::MAX);
    let terms = BridgeUi::Terms {
        chain_id: u64::MAX,
        vault: [0xff; 20],
        paused: true,
        fee_bps: u16::MAX,
        publisher_bps: u16::MAX,
        next_fee_bps: u16::MAX,
        next_publisher_bps: u16::MAX,
        next_fee_at: u64::MAX,
        withdrawal_fee: u64::MAX,
        batch_size: u32::MAX,
        treasury: account,
        provider_0: account,
        signer_0: [0xff; 20],
        provider_1: account,
        signer_1: [0xff; 20],
        provider_2: account,
        signer_2: [0xff; 20],
    };
    let coin = BridgeUi::Coin {
        token: u32::MAX,
        contract: [0xff; 20],
        decimals: u8::MAX,
        places: u8::MAX,
        reserve: u64::MAX,
        locked: u64::MAX,
    };
    let credited = BridgeUi::Credited {
        owner: account,
        id: u64::MAX,
        token: u32::MAX,
        amount: u64::MAX,
        credited: u64::MAX,
        fee: u64::MAX,
        bounty: u64::MAX,
        publisher: account,
        block: [0xff; 32],
        time: u64::MAX,
    };
    let request = BridgeUi::Request {
        owner: account,
        id: u64::MAX,
        token: u32::MAX,
        receiver: [0xff; 20],
        amount: u64::MAX,
        fee: u64::MAX,
        created: u64::MAX,
        finished: u64::MAX,
        status: u8::MAX,
        batch: Some(u64::MAX),
    };
    let batch = |payments: usize, signatures: usize| BridgeUi::Batch {
        nonce: u64::MAX,
        status: u8::MAX,
        gathered: u8::MAX,
        made: u64::MAX,
        settled: u64::MAX,
        block: [0xff; 32],
        digest: [0xff; 32],
        payments: psio::pssz::BoundedList(vec![
            ui::Payment {
                token: u32::MAX,
                receiver: [0xff; 20],
                units: u64::MAX,
            };
            payments
        ]),
        signatures: psio::pssz::BoundedList(vec![[0xff; 65]; signatures]),
    };
    let sizes = (
        terms.into_data().len(),
        coin.into_data().len(),
        credited.into_data().len(),
        request.into_data().len(),
        batch(MAX_PAYMENTS, 2).into_data().len(),
    );
    println!("ETH_BRIDGE_EVENT_SIZES {sizes:?}");
    assert_eq!(
        sizes,
        (
            MAX_TERMS_DATA,
            MAX_COIN_DATA,
            MAX_CREDITED_DATA,
            MAX_REQUEST_DATA,
            MAX_BATCH_DATA
        )
    );
    for bound in [
        MAX_TERMS_DATA,
        MAX_COIN_DATA,
        MAX_CREDITED_DATA,
        MAX_REQUEST_DATA,
        MAX_BATCH_DATA,
    ] {
        assert!(bound <= 2048);
    }
    // The batch is the one event whose size depends on what it carries: a
    // payment is 35 bytes of it (its members are 32; the other three are
    // the packing's own, for each member of a list of records) and a
    // signature 65, and the bound is the most of each. (The service makes
    // no batch of more: `init` refuses a batch size above 32, which a test
    // below holds, and the bridge has three signers of whom it says two.)
    assert_eq!(MAX_PAYMENTS, bridge::MAX_PAYMENTS);
    assert_eq!(
        batch(MAX_PAYMENTS, 2).into_data().len() - batch(MAX_PAYMENTS - 1, 2).into_data().len(),
        35
    );
    assert_eq!(
        batch(0, 0).into_data().len() + 35 * MAX_PAYMENTS + 65 * 2,
        MAX_BATCH_DATA
    );
    assert_eq!(
        batch(MAX_PAYMENTS, 2).into_data().len() - batch(MAX_PAYMENTS, 1).into_data().len(),
        65
    );
}

/// THE PRIVACY RULE, on a chain where alicesmith has three credited
/// deposits (the vault's 1, 2 and 3: ETH and the two coins) and two
/// withdrawals (1 cancelled; 2 to `address`, in batch 0): what is an
/// account's own is answered to that account on the bridge's own host,
/// and to nobody else by any door, in the same words whoever else asks;
/// there is no list of everybody's; what is public says nothing of whose
/// a payment is.
fn an_accounts_rows_are_answered_to_that_account_and_nobody_else(
    chain: &Chain,
    f: &Value,
) -> Result<(), Error> {
    let (alicesmith, other) = (account!("alicesmith"), account!("publisher"));
    let address = f["evm"]["payments"][0]["address"].as_str().unwrap();
    let [eth, coin, tether] = [
        ETH,
        bytes20(&f["evm"]["coins"][0]["contract"]),
        bytes20(&f["evm"]["coins"][1]["contract"]),
    ]
    .map(|contract| coin_at(chain, &contract).expect("the coin").token);
    let hers = chain.login(alicesmith, SERVICE)?;
    let theirs = chain.login(other, SERVICE)?;
    const MINE: &str = "{ held deposits { id token amount credited fee bounty publisher block time } withdrawals { id token receiver amount fee created finished status batch } }";
    let mine = |owner: &str| format!("{{ mine(owner: \"{owner}\") {MINE} }}");
    let of_alicesmith = mine("alicesmith");
    let held_of =
        |owner: &str, tokens: &[u32]| format!("{{ held(owner: \"{owner}\", tokens: {tokens:?}) }}");

    // The owner, signed in on the bridge's own host, gets her own.
    let reply = ask(chain, SERVICE, Some(&hers), &of_alicesmith);
    assert!(!refused(&reply), "{reply}");
    let own = &reply["data"]["mine"];
    assert_eq!(number(&own["held"]), 189000, "{own}");
    let deposits = own["deposits"].as_array().unwrap();
    assert_eq!(
        deposits
            .iter()
            .map(|d| (
                number(&d["id"]),
                number(&d["token"]),
                number(&d["amount"]),
                number(&d["credited"]),
                number(&d["fee"]),
                number(&d["bounty"]),
                d["publisher"].as_str().unwrap(),
                hex_of(&d["block"]),
            ))
            .collect::<Vec<_>>(),
        [
            (3, tether, 250_000_000, 247_500_000, 2_500_000, 1_250_000),
            (2, coin, 500_000_000, 495_000_000, 5_000_000, 2_500_000),
            (1, eth, 1_000_000, 990_000, 10_000, 5000),
        ]
        .map(|(id, token, amount, credited, fee, bounty)| (
            id,
            u64::from(token),
            amount,
            credited,
            fee,
            bounty,
            "publisher",
            text(&f["evm"]["deposit"]["block"]["hash"]),
        )),
        "{own}"
    );
    assert!(deposits.iter().all(|d| number(&d["time"]) > 1_700_000_000));
    let withdrawals = own["withdrawals"].as_array().unwrap();
    assert_eq!(withdrawals.len(), 2, "{own}");
    assert_eq!(
        (
            number(&withdrawals[0]["id"]),
            number(&withdrawals[0]["token"]),
            hex_of(&withdrawals[0]["receiver"]),
            number(&withdrawals[0]["amount"]),
            number(&withdrawals[0]["fee"]),
            number(&withdrawals[0]["finished"]),
            number(&withdrawals[0]["status"]),
            number(&withdrawals[0]["batch"]),
        ),
        (
            2,
            u64::from(eth),
            address.to_string(),
            800_000,
            1000,
            0,
            1,
            0
        ),
        "{own}"
    );
    assert_eq!(
        (
            number(&withdrawals[1]["id"]),
            number(&withdrawals[1]["amount"]),
            number(&withdrawals[1]["status"]),
            withdrawals[1]["batch"].is_null(),
            number(&withdrawals[1]["finished"]) >= number(&withdrawals[1]["created"]),
        ),
        (1, 100_000, 3, true, true),
        "{own}"
    );
    // ... and what the bridge holds for her of each coin, in the order
    // she asks.
    let reply = ask(
        chain,
        SERVICE,
        Some(&hers),
        &held_of("alicesmith", &[tether, eth, coin]),
    );
    assert_eq!(
        reply["data"]["held"]
            .as_array()
            .unwrap_or_else(|| panic!("{reply}"))
            .iter()
            .map(number)
            .collect::<Vec<_>>(),
        [247_500_000, 189_000, 495_000_000],
        "{reply}"
    );
    // (Of a token that is no coin of the bridge's: refused, in words. Of
    // more than 50 at a time: refused.)
    let reply = ask(
        chain,
        SERVICE,
        Some(&hers),
        &held_of("alicesmith", &[eth, 9999]),
    );
    assert!(
        refused(&reply)
            && reply["errors"][0]["message"]
                .as_str()
                .is_some_and(|said| said.contains("the bridge has no coin with the token 9999")),
        "{reply}"
    );
    assert!(refused(&ask(
        chain,
        SERVICE,
        Some(&hers),
        &held_of("alicesmith", &[eth; 51])
    )));

    // ANOTHER account (signed in on the bridge's own host) and a caller
    // with no session are refused, in the same words, and nothing of hers
    // is in the reply.
    // (Her address, as a door that writes bytes as numbers writes it.)
    let as_numbers = json!(bytes20(&f["evm"]["payments"][0]["address"]).to_vec()).to_string();
    let nothing_of_hers = |who: &str, reply: &Value| -> String {
        assert!(refused(reply), "{who} was answered: {reply}");
        let data = reply["data"].to_string();
        assert!(
            !data.contains(address)
                && !data.contains(&as_numbers)
                && !data.contains("800000")
                && !data.contains("990000")
                && !data.contains("189000")
                && !data.contains("495000000"),
            "{who}: {data}"
        );
        reply["errors"][0]["message"]
            .as_str()
            .unwrap_or_default()
            .to_string()
    };
    for asked in [&of_alicesmith, &held_of("alicesmith", &[eth, coin])] {
        let another = nothing_of_hers(
            "another account",
            &ask(chain, SERVICE, Some(&theirs), asked),
        );
        let nobody = nothing_of_hers("nobody", &ask(chain, SERVICE, None, asked));
        assert!(
            another.contains("only that account may read it"),
            "{another}"
        );
        assert_eq!(another, nobody);
    }
    // The other account's own is its own: no rows (that it PUBLISHED her
    // deposits' proofs does not make them its rows), and the bounties it
    // was paid are held for it, each in its coin.
    let reply = ask(chain, SERVICE, Some(&theirs), &mine("publisher"));
    assert!(!refused(&reply), "{reply}");
    assert_eq!(
        (
            number(&reply["data"]["mine"]["held"]),
            &reply["data"]["mine"]["deposits"],
            &reply["data"]["mine"]["withdrawals"]
        ),
        (5000, &json!([]), &json!([]))
    );
    let reply = ask(
        chain,
        SERVICE,
        Some(&theirs),
        &held_of("publisher", &[eth, coin, tether]),
    );
    assert_eq!(
        reply["data"]["held"]
            .as_array()
            .unwrap_or_else(|| panic!("{reply}"))
            .iter()
            .map(number)
            .collect::<Vec<_>>(),
        [5000, 2_500_000, 1_250_000]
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
    let public = ask_through(chain, alias, &at_alias, "{ credited(ids: [1, 2, 3, 4]) }");
    assert_eq!(
        public["data"]["credited"],
        json!([true, true, true, false]),
        "{public}"
    );

    // There is no REST path: the lists and rows the legacy page read, and
    // what the page before this one read, are gone, whoever asks.
    for path in [
        "/deposits",
        "/withdrawals",
        "/batches",
        "/coins",
        "/deposit?id=1",
        "/held",
        "/snapshot",
    ] {
        for token in [hers.as_str(), theirs.as_str(), ""] {
            let status = chain.get_auth(SERVICE, path, token)?.status;
            assert_ne!(status, 200, "{path} still answers");
        }
    }

    // What anybody is answered: the bridge's terms, its coins, the batch
    // as Ethereum will see it (the signers sign it, anybody may execute
    // it), and whether a deposit of the vault's was proved here. None says
    // an account's rows, and a batch does not say which request a payment
    // is of.
    let batch = ask(
        chain,
        SERVICE,
        None,
        "{ bridge { chainId vault batch signers { index provider address } } coins { token contract decimals places reserve locked } batch(nonce: 0) { batch { nonce digest payments { token receiver units } signatures } published call } batches { nonce status gathered made settled block digest payments { token receiver units } signatures } credited(ids: [1, 2, 3, 4]) }",
    );
    // (The coins above one; one coin by its token; a token that is no
    // coin of the bridge's.)
    let after = ask(
        chain,
        SERVICE,
        None,
        &format!("{{ coins(after: {eth}) {{ token }} }}"),
    );
    let one = ask(
        chain,
        SERVICE,
        None,
        &format!("{{ coin(token: {tether}) {{ contract decimals places reserve locked }} }}"),
    );
    let none = ask(chain, SERVICE, None, "{ coin(token: 9999) { token } }");
    assert!(
        !refused(&after) && !refused(&one) && !refused(&none),
        "{after} {one} {none}"
    );
    assert!(!refused(&batch), "{batch}");
    let data = &batch["data"];
    assert_eq!(
        (
            number(&data["bridge"]["chainId"]),
            hex_of(&data["bridge"]["vault"]),
            number(&data["bridge"]["batch"]),
            data["bridge"]["signers"]
                .as_array()
                .unwrap()
                .iter()
                .map(|s| (
                    number(&s["index"]),
                    s["provider"].as_str().unwrap(),
                    hex_of(&s["address"])
                ))
                .collect::<Vec<_>>(),
        ),
        (
            1337,
            text(&f["evm"]["vault"]),
            0,
            vec![
                (0, "sigone", text(&f["evm"]["signer_addresses"][0])),
                (1, "sigtwo", text(&f["evm"]["signer_addresses"][1])),
                (2, "sigtri", text(&f["evm"]["signer_addresses"][2])),
            ]
        ),
        "{batch}"
    );
    // The coins, by their tokens: each with its contract and its own
    // counts.
    assert_eq!(
        data["coins"]
            .as_array()
            .unwrap()
            .iter()
            .map(|c| (
                number(&c["token"]),
                hex_of(&c["contract"]),
                number(&c["decimals"]),
                number(&c["places"]),
                number(&c["reserve"]),
                number(&c["locked"]),
            ))
            .collect::<Vec<_>>(),
        vec![
            (u64::from(eth), "00".repeat(20), 18, 8, 1_000_000, 801_000),
            (
                u64::from(coin),
                text(&f["evm"]["coins"][0]["contract"]),
                18,
                8,
                500_000_000,
                0
            ),
            (
                u64::from(tether),
                text(&f["evm"]["coins"][1]["contract"]),
                6,
                6,
                250_000_000,
                0
            ),
        ],
        "{batch}"
    );
    assert_eq!(
        after["data"]["coins"],
        json!([{ "token": coin }, { "token": tether }]),
        "{after}"
    );
    let said = &one["data"]["coin"];
    assert_eq!(
        (
            hex_of(&said["contract"]),
            number(&said["decimals"]),
            number(&said["places"]),
            number(&said["reserve"]),
            number(&said["locked"]),
            none["data"]["coin"].is_null(),
        ),
        (
            text(&f["evm"]["coins"][1]["contract"]),
            6,
            6,
            250_000_000,
            0,
            true
        ),
        "{one} {none}"
    );
    let payments = data["batch"]["batch"]["payments"].as_array().unwrap();
    assert_eq!(payments.len(), 1, "{batch}");
    assert_eq!(
        (
            number(&payments[0]["token"]),
            hex_of(&payments[0]["receiver"]),
            number(&payments[0]["units"])
        ),
        (u64::from(eth), address.to_string(), 800_000)
    );
    assert_eq!(
        (
            hex_of(&data["batch"]["batch"]["digest"]),
            &data["batch"]["batch"]["signatures"],
            &data["batch"]["published"],
            hex_of(&data["batch"]["call"])
        ),
        (
            text(&f["evm"]["digest"]),
            &json!([]),
            &json!([false, false, false]),
            String::new()
        ),
        "{batch}"
    );
    let listed = data["batches"].as_array().unwrap();
    assert_eq!(listed.len(), 1, "{batch}");
    assert_eq!(
        (
            number(&listed[0]["nonce"]),
            number(&listed[0]["status"]),
            number(&listed[0]["gathered"]),
            number(&listed[0]["settled"]),
            hex_of(&listed[0]["block"]),
            &listed[0]["payments"],
            &listed[0]["signatures"],
        ),
        (
            0,
            0,
            0,
            0,
            "00".repeat(32),
            &data["batch"]["batch"]["payments"],
            &json!([])
        ),
        "{batch}"
    );
    assert_eq!(data["credited"], json!([true, true, true, false]));
    assert!(!data.to_string().contains("alicesmith"), "{batch}");
    // (No batch: null. More deposits than 32 at a time: refused.)
    let none = ask(chain, SERVICE, None, "{ batch(nonce: 7) { published } }");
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
        "{ batch(nonce: 0) { batch { requests } } }",
        "{ batch(nonce: 0) { batch { payments { request } } } }",
        "{ batches { payments { request } } }",
        "{ batches { requests } }",
        "{ batches { owner } }",
        "{ coins { liability } }",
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
            .heldFor(eth, alicesmith)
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

/// THE WHOLE LIFE OF ETH AND OF EACH COIN (the scenario: its rows and the
/// token service's balances are held to their figures there), a batch of
/// three coins, a batch with a payment the vault kept; who is answered
/// what; and what an account does with what is held for it.
///
/// THE FEES: one percent of a deposit is kept, IN THE COIN
/// deposited, half of it the publisher's; a withdrawal of ETH costs the
/// flat fee, in ETH, which is the treasury's once it is paid and its
/// owner's again if it is cancelled; a withdrawal of another coin costs
/// nothing.
#[psibase::test_case(packages("EthBridge", "EthRelay", "Signing"))]
fn eth_and_each_coin_are_credited_withdrawn_and_settled_each_by_its_own_count(
    chain: Chain,
) -> Result<(), Error> {
    let f = fixture();
    let alice = account!("alicesmith");
    set_up(&chain, &f)?;
    let mut private = None;
    let scene = scenario(&chain, &f, &mut |step| {
        if let Step::Made(0) = step {
            private =
                Some(an_accounts_rows_are_answered_to_that_account_and_nobody_else(&chain, &f));
        }
    })?;
    private.expect("batch 0 was made")?;
    let Scene {
        eth, coin, tether, ..
    } = scene;
    let to = bytes20(&f["evm"]["payments"][0]["address"]);

    // What is held for an account is the account's to take: into its own
    // balance, once it accepts the token (the ledger's rule: a balance is
    // opened by its owner's act); and nobody but the bridge puts a coin's
    // token into the bridge's own balance.
    let transfer = |token: u32, from: Address, to: Address, amount: u64| {
        Tokens::push_from(&chain, alice).transfer(
            token,
            from,
            to,
            amount.into(),
            "mine".into(),
            vec![],
            tokens::TransferFlags::NONE,
            tokens::Terms::NONE,
        )
    };
    for (token, has) in [(eth, 37_000), (coin, 95_000_000), (tether, 47_500_000)] {
        assert_eq!(held(&chain, token, alice), has);
        Tokens::push_from(&chain, alice).accept(token).get()?;
        transfer(token, held_for(alice), Address::own(alice), 1000).get()?;
        assert_eq!(
            (own(&chain, token, alice), held(&chain, token, alice)),
            (1000, has - 1000)
        );
        assert!(
            transfer(token, Address::own(alice), Address::own(SERVICE), 1000)
                .trace
                .error
                .is_some(),
            "a stray transfer to the bridge"
        );
        // Put back by the one transfer a user makes: into the escrow.
        transfer(token, Address::own(alice), held_for(alice), 1000).get()?;
        assert_eq!(held(&chain, token, alice), has);
    }

    // MORE THAN IS HELD: refused, and nothing is locked. Of ETH the fee
    // counts (37,000 are held: 36,001 and the fee of 1,000 are more); of a
    // coin nothing is added, so all that is held can be asked for.
    let counts = |token: u32| {
        let row = coin_row(&chain, token);
        (row.reserve, row.liability, row.locked)
    };
    let before = [eth, coin, tether].map(counts);
    for (token, amount) in [(eth, 36_001), (coin, 95_000_001), (tether, 47_500_001)] {
        let refusal = Wrapper::push_from(&chain, alice)
            .withdraw(token, to, amount)
            .trace;
        println!("ETH_BRIDGE_REFUSAL more than held: {:?}", words(&refusal));
        refused_with(&refusal, MORE_THAN_HELD);
    }
    assert_eq!([eth, coin, tether].map(counts), before);
    let asked: Vec<u64> = [(eth, 36_000), (coin, 95_000_000), (tether, 47_500_000)]
        .into_iter()
        .map(|(token, amount)| {
            Wrapper::push_from(&chain, alice)
                .withdraw(token, to, amount)
                .get()
        })
        .collect::<Result<_, _>>()?;
    assert_eq!(asked, [8, 9, 10]);
    for token in [eth, coin, tether] {
        assert_eq!(held(&chain, token, alice), 0);
    }
    assert_eq!(
        [eth, coin, tether].map(|token| coin_row(&chain, token).locked),
        [37_000, 95_000_000, 47_500_000]
    );
    // Cancelled, each is hers again, whole: the fee of the withdrawal of
    // ETH with it.
    for id in asked {
        Wrapper::push_from(&chain, alice).cancel(id).get()?;
    }
    assert_eq!([eth, coin, tether].map(counts), before);
    assert_eq!(
        [eth, coin, tether].map(|token| held(&chain, token, alice)),
        [37_000, 95_000_000, 47_500_000]
    );
    // Each coin's token is all held for somebody, or locked: nothing else
    // of it exists.
    for token in [eth, coin, tether] {
        let everybody: u64 = [alice, account!("treasury"), account!("publisher")]
            .into_iter()
            .map(|who| held(&chain, token, who))
            .sum();
        assert_eq!(everybody, supply(&chain, token));
        assert_eq!(everybody, coin_row(&chain, token).liability);
    }
    Ok(())
}
/// What the token service says when more is asked out of what the bridge
/// holds for an account than is there.
const MORE_THAN_HELD: &str = "insufficient balance";

/// A ROW PUT INTO A TABLE OF THE BRIDGE'S BY THE TEST ITSELF, as the table
/// puts one (under its primary key, with each secondary key naming it):
/// a row no action makes here (a record from 1970), or a coin's row made
/// WRONG to see the audit catch it. The tester writes the chain's state.
fn plant<R: TableRecord, T: Table<R>>(chain: &mut Chain, row: &R) {
    // (Between two blocks: the tester refuses a write while one is built.)
    chain.finish_block();
    let table = psio::to_key(&(T::SERVICE, T::TABLE_INDEX));
    let mut primary = psio::to_key(&0u8);
    primary.extend_from_slice(&row.get_primary_key().data);
    for (index, key) in row.get_secondary_keys().iter().enumerate() {
        let mut at = table.clone();
        at.extend_from_slice(&psio::to_key(&(index as u8 + 1)));
        at.extend_from_slice(&key.data);
        chain.kv_put_bytes(DbId::Service, &at, &primary);
    }
    let mut at = table;
    at.extend_from_slice(&primary);
    chain.kv_put_bytes(DbId::Service, &at, &psio::to_pssz(row));
    // (What is written between blocks is dropped when the next block
    // starts, unless the tester is told to keep it as the chain's state.)
    chain.select_chain();
    unsafe { commitState(psibase::tester_raw::get_selected_chain()) };
    chain.start_block();
}

#[link(wasm_import_module = "psibase")]
extern "C" {
    /// psitest: makes what was written between blocks the chain's state.
    fn commitState(chain_handle: u32);
}

/// The scenario's first part and no more: the bridge bound (a batch of
/// `batch_size`), both coins registered, the relay told of the vault's
/// block 2. The tokens of ETH, TestCoin and TetherLike.
fn opened(chain: &Chain, f: &Value, batch_size: u32) -> Result<[u32; 3], Error> {
    set_up(chain, f)?;
    bind(chain, f, batch_size).ok()?;
    register(chain, f, account!("publisher"), "registered_coin").ok()?;
    register(chain, f, account!("publisher"), "registered_tether").ok()?;
    at(chain, 9014);
    update(chain, f, "deposit_update");
    Ok([
        ETH,
        bytes20(&f["evm"]["coins"][0]["contract"]),
        bytes20(&f["evm"]["coins"][1]["contract"]),
    ]
    .map(|contract| coin_at(chain, &contract).expect("the coin").token))
}

/// EACH REFUSAL, IN ITS WORDS, and nothing is changed or said by one.
///
/// The faults this catches: a check left out or moved behind a change, a
/// refusal that does not say what to do (an unregistered coin's deposit),
/// and a deposit, a registration or a batch taken on the wrong evidence.
#[psibase::test_case(packages("EthBridge", "EthRelay", "Signing"))]
fn each_refusal_is_said_in_words_and_changes_nothing(chain: Chain) -> Result<(), Error> {
    let f = fixture();
    let (alice, publisher) = (account!("alicesmith"), account!("publisher"));
    set_up(&chain, &f)?;
    let to = bytes20(&f["evm"]["payments"][0]["address"]);
    let vault = bytes20(&f["evm"]["vault"]);

    // Before the bridge is set up there is nothing to act on.
    refused_with(
        &register(&chain, &f, publisher, "registered_coin"),
        "ETH bridge not initialized",
    );
    // `init`: the bridge's own account only; a batch of 1 to 32.
    refused_with(
        &bind_as(&chain, &f, alice, 3),
        "ETH bridge initialization authority",
    );
    refused_with(&bind(&chain, &f, 33), "ETH initialization policy");
    refused_with(&bind(&chain, &f, 0), "ETH initialization policy");
    assert!(coin_at(&chain, &ETH).is_none());
    bind(&chain, &f, 3).ok()?;
    refused_with(&bind(&chain, &f, 3), "ETH bridge already initialized");
    let eth = coin_at(&chain, &ETH).expect("ETH's coin").token;
    assert_eq!(ui_events(&chain).len(), 2, "the terms and ETH's coin");

    // A DEPOSIT OF A COIN THE BRIDGE DOES NOT HAVE YET: refused in words
    // that say what to do. Nothing is credited: it is credited when it is
    // proven again after the coin's registration.
    at(&chain, 9014);
    update(&chain, &f, "deposit_update");
    let contract = bytes20(&f["evm"]["coins"][0]["contract"]);
    refused_with(
        &deposit(&chain, &f, publisher, "deposit_coin"),
        "ETH bridge coin not registered: prove its registration first",
    );
    assert!(coin_at(&chain, &contract).is_none() && deposit_row(&chain, 2).is_none());
    let credited = |ids: &str| {
        ask(
            &chain,
            SERVICE,
            None,
            &format!("{{ credited(ids: [{ids}]) }}"),
        )["data"]["credited"]
            .clone()
    };
    assert_eq!(credited("1, 2, 3"), json!([false, false, false]));

    // A REGISTRATION: of the vault's `Registered` event and no other; in
    // the block it is in; with its proof; and once.
    let block_1 = block(&f, "registered_coin");
    let block_2 = block(&f, "deposit");
    let on = |action: Action, name: &str| proved(&chain, action, &f, name);
    refused_with(
        &on(
            Wrapper::pack_from(publisher).register(block_2.clone(), fact(&f, "deposit")),
            "deposit",
        ),
        "Wrong vault event",
    );
    refused_with(
        &on(
            Wrapper::pack_from(publisher).register(block_1.clone(), fact(&f, "config")),
            "config",
        ),
        "Wrong vault event",
    );
    refused_with(
        &on(
            Wrapper::pack_from(publisher).register(block_2.clone(), fact(&f, "registered_coin")),
            "registered_coin",
        ),
        "Receipt does not belong to authenticated Ethereum block",
    );
    // (Without the proof the evidence is nobody's claim.)
    assert!(Wrapper::push_from(&chain, publisher)
        .register(block_1.clone(), fact(&f, "registered_coin"))
        .trace
        .error
        .is_some());
    assert!(coin_at(&chain, &contract).is_none());
    register(&chain, &f, alice, "registered_coin").ok()?;
    let coin = coin_at(&chain, &contract).expect("the coin").token;
    for who in [alice, publisher] {
        refused_with(
            &register(&chain, &f, who, "registered_coin"),
            "ETH bridge coin already registered",
        );
    }
    assert_eq!(ui_events(&chain).len(), 1, "the coin, once");

    // A DEPOSIT: of the vault's `Deposit` event and no other; in its
    // block; once.
    refused_with(
        &on(
            Wrapper::pack_from(publisher).deposit(block_1.clone(), fact(&f, "registered_coin")),
            "registered_coin",
        ),
        "Wrong vault event",
    );
    refused_with(
        &on(
            Wrapper::pack_from(publisher).deposit(block_1.clone(), fact(&f, "deposit_coin")),
            "deposit_coin",
        ),
        "Receipt does not belong to authenticated Ethereum block",
    );
    assert!(Wrapper::push_from(&chain, publisher)
        .deposit(block_2.clone(), fact(&f, "deposit_coin"))
        .trace
        .error
        .is_some());
    assert_eq!(credited("1, 2, 3"), json!([false, false, false]));
    assert_eq!(ui_events(&chain), vec![]);
    deposit(&chain, &f, publisher, "deposit_coin").ok()?;
    deposit(&chain, &f, publisher, "deposit").ok()?;
    for name in ["deposit", "deposit_coin"] {
        refused_with(
            &deposit(&chain, &f, alice, name),
            "ETH deposit already credited",
        );
    }
    assert_eq!(credited("1, 2, 3"), json!([true, true, false]));
    assert_eq!(
        (held(&chain, eth, alice), held(&chain, coin, alice)),
        (990_000, 495_000_000),
        "credited once"
    );
    assert_eq!(
        ui_events(&chain).len(),
        4,
        "two deposits, each with its coin"
    );

    // A WITHDRAWAL: of a coin the bridge has; to somebody else on
    // Ethereum; of something; of no more than is held (for ETH, with the
    // fee).
    let withdraw = |token: u32, receiver: EthAddress, amount: u64| {
        Wrapper::push_from(&chain, alice)
            .withdraw(token, receiver, amount)
            .trace
    };
    for (token, receiver, amount, said) in [
        // (No such token.)
        (9999, to, 1, "Unknown ETH bridge coin"),
        (coin + 1, to, 1, "Unknown ETH bridge coin"),
        (eth, [0; 20], 1, "Zero Ethereum recipient"),
        (coin, [0; 20], 1, "Zero Ethereum recipient"),
        (eth, vault, 1, "Use an external ETH recipient"),
        (coin, vault, 1, "Use an external ETH recipient"),
        (eth, to, 0, "Empty ETH withdrawal"),
        (coin, to, 0, "Empty ETH withdrawal"),
        (eth, to, 989_001, MORE_THAN_HELD),
        (coin, to, 495_000_001, MORE_THAN_HELD),
    ] {
        refused_with(&withdraw(token, receiver, amount), said);
    }
    assert!(coin_at(&chain, &bytes20(&f["evm"]["coins"][1]["contract"])).is_none());
    assert_eq!(
        (coin_row(&chain, eth).locked, coin_row(&chain, coin).locked),
        (0, 0)
    );
    assert_eq!(config_row(&chain).next_request, 1, "no request was made");

    // A REQUEST AND A BATCH: its owner's to cancel; a batch of something,
    // that exists, with a signature that was published, completed on the
    // proof of ITS execution.
    refused_with(
        &Wrapper::push_from(&chain, alice).cancel(1).trace,
        "Unknown ETH request",
    );
    refused_with(
        &Wrapper::push_from(&chain, publisher).makeBatch().trace,
        "No queued ETH withdrawals",
    );
    assert_eq!(
        Wrapper::push_from(&chain, alice)
            .withdraw(eth, to, 800_000)
            .get()?,
        1
    );
    refused_with(
        &Wrapper::push_from(&chain, publisher).cancel(1).trace,
        "ETH request owner required",
    );
    refused_with(
        &Wrapper::push_from(&chain, publisher).makeBatch().trace,
        "ETH batch waits five minutes or request threshold",
    );
    refused_with(
        &Wrapper::push_from(&chain, publisher).gather(0, 0).trace,
        "Unknown ETH batch",
    );
    refused_with(&complete(&chain, &f, 0, "deposit"), "Unknown ETH batch");
    assert_eq!(ui_events(&chain).len(), 2, "the request and its coin");
    at(&chain, 9070);
    assert_eq!(Wrapper::push_from(&chain, publisher).makeBatch().get()?, 0);
    refused_with(
        &Wrapper::push_from(&chain, publisher).gather(0, 3).trace,
        "ETH signer index",
    );
    refused_with(
        &Wrapper::push_from(&chain, publisher).gather(0, 0).trace,
        "ETH signature request binding",
    );
    update(&chain, &f, "completed_update");
    // (A deposit's proof; the proof of another batch's execution; the
    // right proof in the wrong block.)
    refused_with(
        &on(
            Wrapper::pack_from(publisher).complete(0, block_2.clone(), fact(&f, "deposit")),
            "deposit",
        ),
        "Wrong vault event",
    );
    refused_with(
        &complete(&chain, &f, 0, "completed_kept"),
        "ETH vault executed different payments",
    );
    refused_with(
        &on(
            Wrapper::pack_from(publisher).complete(0, block_2, fact(&f, "completed")),
            "completed",
        ),
        "Receipt does not belong to authenticated Ethereum block",
    );
    refused_with(
        &complete(&chain, &f, 1, "completed_mixed"),
        "Unknown ETH batch",
    );
    assert_eq!(
        (
            batch_row(&chain, 0).status,
            request_row(&chain, 1).status,
            config_row(&chain).active
        ),
        (ui::batch_status::OUTSTANDING, ui::status::IN_BATCH, Some(0))
    );
    assert_eq!(ui_events(&chain).len(), 2, "the request and the batch");
    // (The vault executes a batch on two signatures: completed on its
    // proof, whether or not they were gathered here.)
    complete(&chain, &f, 0, "completed").ok()?;
    refused_with(
        &Wrapper::push_from(&chain, publisher).gather(0, 0).trace,
        "ETH batch already finalized",
    );
    Ok(())
}

/// A COIN WHOSE COUNT IS WRONG STOPS EVERY ACTION THAT WOULD CHANGE IT,
/// AND NO OTHER COIN'S: the audit is each coin's own. A coin's row is made
/// wrong here by the test (the tester writes the chain's state), each way
/// its counts can disagree; `deposit`, `withdraw`, `cancel`, `makeBatch`
/// and `complete` on that coin stop in the audit's words, and the same
/// actions on another coin go on.
///
/// The faults this catches: the audit left out of an action, an action
/// auditing a coin it does not touch (one coin's fault would stop the
/// bridge), and a count of one coin checked against another's token.
#[psibase::test_case(packages("EthBridge", "EthRelay", "Signing"))]
fn a_coin_whose_count_is_wrong_stops_every_action_on_it_and_no_other(
    chain: Chain,
) -> Result<(), Error> {
    let mut chain = chain;
    let f = fixture();
    let (alice, publisher) = (account!("alicesmith"), account!("publisher"));
    let [eth, coin, tether] = opened(&chain, &f, 1)?;
    let to = bytes20(&f["evm"]["payments"][0]["address"]);
    let wrong = |good: &Coin, which: usize| {
        let mut row = good.clone();
        let said = match which {
            0 => {
                row.liability += 1;
                "ETH reserve/liability mismatch"
            }
            1 => {
                row.locked += 1;
                "ETH withdrawal escrow mismatch"
            }
            _ => {
                // (More of the token exists than the bridge would owe.)
                row.reserve -= 1;
                row.liability -= 1;
                "Unbacked ETH token supply"
            }
        };
        (row, said)
    };
    fn asks(chain: &Chain, token: u32, to: EthAddress, amount: u64) -> TransactionTrace {
        Wrapper::push_from(chain, account!("alicesmith"))
            .withdraw(token, to, amount)
            .trace
    }

    // `deposit`: the coin's row is wrong before its deposit is proven.
    let good = coin_row(&chain, coin);
    let (row, said) = wrong(&good, 0);
    plant::<Coin, CoinTable>(&mut chain, &row);
    assert_eq!(
        coin_row(&chain, coin),
        row,
        "the row the test put is the row"
    );
    assert_eq!(
        coin_at(&chain, &good.contract),
        Some(row),
        "and is found by its contract as before"
    );
    refused_with(&deposit(&chain, &f, publisher, "deposit_coin"), said);
    // (Another coin's deposit is credited all the same.)
    deposit(&chain, &f, publisher, "deposit").ok()?;
    deposit(&chain, &f, publisher, "deposit_tether").ok()?;
    plant::<Coin, CoinTable>(&mut chain, &good);
    deposit(&chain, &f, publisher, "deposit_coin").ok()?;

    // `makeBatch` and `complete`, on ETH (batch 0 is the vault's batch of
    // ETH alone), each way its counts can be wrong.
    assert_eq!(
        Wrapper::push_from(&chain, alice)
            .withdraw(eth, to, 800_000)
            .get()?,
        1
    );
    let good = coin_row(&chain, eth);
    for which in 0..3 {
        let (row, said) = wrong(&good, which);
        plant::<Coin, CoinTable>(&mut chain, &row);
        refused_with(
            &Wrapper::push_from(&chain, publisher).makeBatch().trace,
            said,
        );
    }
    plant::<Coin, CoinTable>(&mut chain, &good);
    assert_eq!(Wrapper::push_from(&chain, publisher).makeBatch().get()?, 0);
    chain.start_block();
    chain.start_block();
    // (`gather` changes no coin and audits none: a signature is gathered
    // whatever a coin's row says.)
    let (row, _) = wrong(&good, 1);
    plant::<Coin, CoinTable>(&mut chain, &row);
    sign_and_gather(&chain, &signing_providers(), 0, 0)?;
    plant::<Coin, CoinTable>(&mut chain, &good);
    sign_and_gather(&chain, &signing_providers(), 0, 1)?;
    at(&chain, 9030);
    update(&chain, &f, "completed_update");
    for which in 0..3 {
        let (row, said) = wrong(&good, which);
        plant::<Coin, CoinTable>(&mut chain, &row);
        refused_with(&complete(&chain, &f, 0, "completed"), said);
        // While ETH is wrong, the other coins go on.
        for (token, amount) in [(coin, 1_000_000), (tether, 1_000_000)] {
            let trace = asks(&chain, token, to, amount);
            assert!(trace.error.is_none(), "{:?}", words(&trace));
        }
    }
    assert_eq!(
        batch_row(&chain, 0).status,
        ui::batch_status::OUTSTANDING,
        "nothing was settled"
    );
    plant::<Coin, CoinTable>(&mut chain, &good);
    complete(&chain, &f, 0, "completed").ok()?;

    // `withdraw` and `cancel`, on the coin: requests 2, 4 and 6 are the
    // coin's, 3, 5 and 7 TetherLike's.
    let good = coin_row(&chain, coin);
    assert_eq!(good.locked, 3_000_000);
    for which in 0..3 {
        let (row, said) = wrong(&good, which);
        plant::<Coin, CoinTable>(&mut chain, &row);
        refused_with(&asks(&chain, coin, to, 1000), said);
        refused_with(&Wrapper::push_from(&chain, alice).cancel(2).trace, said);
        // (The first request waiting is the coin's: no batch is made of
        // it.)
        refused_with(
            &Wrapper::push_from(&chain, publisher).makeBatch().trace,
            said,
        );
        // ETH and TetherLike go on.
        assert!(asks(&chain, eth, to, 1000).error.is_none());
        Wrapper::push_from(&chain, alice)
            .cancel(3 + 2 * which as u64)
            .get()?;
    }
    plant::<Coin, CoinTable>(&mut chain, &good);
    Wrapper::push_from(&chain, alice).cancel(2).get()?;
    assert_eq!(coin_row(&chain, coin).locked, 2_000_000);
    Ok(())
}

fn ids<R: TableRecord, T: Table<R>>(chain: &Chain, id: impl Fn(&R) -> u64) -> Vec<u64> {
    chain
        .open::<R, T>()
        .get_index_pk()
        .iter()
        .map(|row| id(&row))
        .collect()
}
fn deposit_ids(chain: &Chain) -> Vec<u64> {
    ids::<Deposit, DepositTable>(chain, |row| row.id)
}
fn request_ids(chain: &Chain) -> Vec<u64> {
    ids::<Request, RequestTable>(chain, |row| row.id)
}
fn batch_ids(chain: &Chain) -> Vec<u64> {
    ids::<Batch, BatchTable>(chain, |row| row.nonce)
}

/// EACH NEW RECORD OF HISTORY REMOVES UP TO TWO EXPIRED RECORDS OF ITS
/// KIND, THE OLDEST FIRST: a credited deposit removes deposits, a finished
/// request (cancelled, or paid by a completed batch) removes requests, a
/// settled batch removes batches. And a record that is not history yet (a
/// request asked for, a batch made) removes nothing.
///
/// The expired records are put here by the test, with times in 1970: no
/// action can make one on this chain. (An action that credits or settles
/// needs the relay live, and the relay is not live 548 days after its
/// last evidence: its trust period is at most 57,344 slots. The test
/// below moves the time and removes records the bridge itself wrote.)
///
/// The faults this catches: a kind that is never removed by its new
/// records, more or fewer than two removed, the newest removed first, a
/// record of another kind removed, and an open record removed.
#[psibase::test_case(packages("EthBridge", "EthRelay", "Signing"))]
fn each_new_record_of_history_removes_two_expired_of_its_kind_oldest_first(
    chain: Chain,
) -> Result<(), Error> {
    let mut chain = chain;
    let f = fixture();
    let (alice, publisher) = (account!("alicesmith"), account!("publisher"));
    let [eth, coin, _] = opened(&chain, &f, 1)?;
    let to = bytes20(&f["evm"]["payments"][0]["address"]);

    // DEPOSITS: three from 1970 (out of order of their numbers: it is the
    // time that counts).
    for (id, time) in [(1001, 3), (1002, 1), (1003, 2)] {
        plant::<Deposit, DepositTable>(
            &mut chain,
            &Deposit {
                id,
                owner: alice,
                token: eth,
                amount: 1,
                credited: 1,
                fee: 0,
                bounty: 0,
                publisher,
                block: [0; 32],
                transaction_index: 0,
                log_index: 0,
                time,
            },
        );
    }
    assert_eq!(
        chain
            .open::<Deposit, DepositTable>()
            .get_index_by_time()
            .iter()
            .map(|row| row.id)
            .collect::<Vec<_>>(),
        [1002, 1003, 1001],
        "the rows the test put are the table's, by their time"
    );
    deposit(&chain, &f, publisher, "deposit").ok()?;
    assert_eq!(deposit_ids(&chain), [1, 1001], "the two oldest are gone");
    deposit(&chain, &f, publisher, "deposit_coin").ok()?;
    assert_eq!(deposit_ids(&chain), [1, 2], "and the one that was left");
    deposit(&chain, &f, publisher, "deposit_tether").ok()?;
    assert_eq!(
        deposit_ids(&chain),
        [1, 2, 3],
        "nothing of today is removed"
    );

    // REQUESTS AND BATCHES: seven requests and three batches from 1970.
    for (id, finished) in [
        (1001, 7),
        (1002, 6),
        (1003, 5),
        (1004, 4),
        (1005, 3),
        (1006, 2),
        (1007, 1),
    ] {
        plant::<Request, RequestTable>(
            &mut chain,
            &Request {
                id,
                owner: alice,
                token: eth,
                receiver: to,
                amount: 1,
                fee: 0,
                created: 1,
                finished,
                status: if id % 2 == 0 {
                    ui::status::PAID
                } else {
                    ui::status::CANCELLED
                },
                batch: None,
            },
        );
    }
    for (nonce, settled) in [(1001, 2), (1002, 3), (1003, 1)] {
        plant::<Batch, BatchTable>(
            &mut chain,
            &Batch {
                nonce,
                payments: vec![],
                payments_hash: [0; 32],
                digest: [0; 32],
                signing_requests: vec![],
                signatures: vec![vec![]; 3],
                status: ui::batch_status::SETTLED,
                block: [0; 32],
                made: 1,
                settled,
            },
        );
    }
    assert_eq!(
        (request_ids(&chain).len(), batch_ids(&chain)),
        (7, vec![1001, 1002, 1003])
    );
    let withdraw = |token: u32, amount: u64| {
        Wrapper::push_from(&chain, alice)
            .withdraw(token, to, amount)
            .get()
    };
    // A request asked for, and a batch made, are not history: nothing is
    // removed.
    assert_eq!(withdraw(eth, 800_000)?, 1);
    assert_eq!(Wrapper::push_from(&chain, publisher).makeBatch().get()?, 0);
    assert_eq!(
        (request_ids(&chain).len(), batch_ids(&chain)),
        (8, vec![0, 1001, 1002, 1003])
    );
    // A cancelled request removes the two that finished first.
    assert_eq!(withdraw(coin, 1000)?, 2);
    Wrapper::push_from(&chain, alice).cancel(2).get()?;
    assert_eq!(request_ids(&chain), [1, 2, 1001, 1002, 1003, 1004, 1005]);
    // A completed batch: its one request removes two requests, and the
    // batch two batches.
    chain.start_block();
    chain.start_block();
    for i in [0, 1] {
        sign_and_gather(&chain, &signing_providers(), 0, i)?;
    }
    at(&chain, 9030);
    update(&chain, &f, "completed_update");
    complete(&chain, &f, 0, "completed").ok()?;
    assert_eq!(request_ids(&chain), [1, 2, 1001, 1002, 1003]);
    assert_eq!(batch_ids(&chain), [0, 1002], "the two that settled first");
    // What `clean` removes is the rest, and nothing of today.
    assert_eq!(Wrapper::push_from(&chain, publisher).clean(2).get()?, 2);
    assert_eq!(request_ids(&chain), [1, 2, 1001]);
    assert_eq!(Wrapper::push_from(&chain, publisher).clean(64).get()?, 2);
    assert_eq!(
        (deposit_ids(&chain), request_ids(&chain), batch_ids(&chain)),
        (vec![1, 2, 3], vec![1, 2], vec![0])
    );
    assert_eq!(Wrapper::push_from(&chain, publisher).clean(64).get()?, 0);
    Ok(())
}

/// PAST 548 DAYS, HISTORY IS REMOVED, AND WHAT IS OPEN AND THE GUARD STAY.
/// The bridge credits two deposits, pays one request in a settled batch,
/// has 70 requests cancelled, and has a batch outstanding and requests
/// waiting. Then the time moves:
///
/// - one second short of 548 days after the first record, nothing is
///   removed; at 548 days to the second, exactly the records of that
///   second are;
/// - past 548 days after the last, a new record of history (a request
///   cancelled) removes exactly the two oldest of its kind, `clean`
///   removes at most 64 whatever it is asked (deposits, then requests,
///   then batches), and less when asked for less, until nothing expired
///   is left;
/// - the outstanding batch, its request and the waiting request are still
///   there, and still work;
/// - a deposit whose row is gone is still credited ONCE: its proof is
///   refused in the same words as before, and the guard's row is as it
///   was. Removing says nothing.
///
/// The faults this catches: a record removed early or kept late, more
/// than 64 removed by one call, an open record removed (its time is zero),
/// the guard kept on the history row, and an event for a removal.
#[psibase::test_case(packages("EthBridge", "EthRelay", "Signing"))]
fn past_548_days_history_is_removed_and_what_is_open_and_the_guard_stay(
    chain: Chain,
) -> Result<(), Error> {
    let f = fixture();
    let (alice, publisher) = (account!("alicesmith"), account!("publisher"));
    let [eth, coin, _] = opened(&chain, &f, 1)?;
    let to = bytes20(&f["evm"]["payments"][0]["address"]);
    let withdraw = |token: u32, amount: u64| {
        Wrapper::push_from(&chain, alice)
            .withdraw(token, to, amount)
            .get()
    };
    let clean = |n: u32| Wrapper::push_from(&chain, publisher).clean(n).get();
    let moved_to = |seconds: u64| {
        chain.start_block_at(psibase::block_time_from_seconds(seconds as i64).unwrap())
    };

    // Two deposits, a block apart; TetherLike's is not proven here.
    deposit(&chain, &f, publisher, "deposit").ok()?;
    chain.start_block();
    deposit(&chain, &f, publisher, "deposit_coin").ok()?;
    let first = deposit_row(&chain, 1).unwrap().time;
    assert!(deposit_row(&chain, 2).unwrap().time > first);
    // Request 1 is paid by batch 0, which is settled.
    assert_eq!(withdraw(eth, 800_000)?, 1);
    assert_eq!(Wrapper::push_from(&chain, publisher).makeBatch().get()?, 0);
    chain.start_block();
    chain.start_block();
    for i in [0, 1] {
        sign_and_gather(&chain, &signing_providers(), 0, i)?;
    }
    at(&chain, 9030);
    update(&chain, &f, "completed_update");
    complete(&chain, &f, 0, "completed").ok()?;
    // Requests 2 to 71 are asked for and cancelled.
    for id in 2..=71 {
        assert_eq!(withdraw(eth, 100)?, id);
        Wrapper::push_from(&chain, alice).cancel(id).get()?;
        if id % 10 == 0 {
            chain.start_block();
        }
    }
    // Request 72 (of the coin) is in batch 1, which is outstanding;
    // requests 73 and 74 wait.
    assert_eq!(withdraw(coin, 1000)?, 72);
    assert_eq!(Wrapper::push_from(&chain, publisher).makeBatch().get()?, 1);
    assert_eq!(withdraw(eth, 1000)?, 73);
    assert_eq!(withdraw(coin, 2000)?, 74);
    assert_eq!(
        (
            deposit_ids(&chain).len(),
            request_ids(&chain).len(),
            batch_ids(&chain)
        ),
        (2, 74, vec![0, 1])
    );
    // Nothing is old: nothing is removed.
    assert_eq!(clean(64)?, 0);
    let _ = ui_events(&chain);
    let last = request_row(&chain, 71)
        .finished
        .max(batch_row(&chain, 0).settled);
    let guard = chain
        .open::<Credited, CreditedTable>()
        .get_index_pk()
        .iter()
        .collect::<Vec<_>>();
    assert_eq!(guard.len(), 1, "one row for the vault's deposits 0 to 255");
    assert_eq!(
        (guard[0].page, guard[0].bits[0], &guard[0].bits[1..]),
        (0, 0b0000_0110, &[0u8; 31][..]),
        "deposits 1 and 2"
    );

    // 548 DAYS, TO THE SECOND. (An action pushed as these are is the last
    // of its block: the next is pushed a second later.)
    moved_to(first + RETENTION_SECONDS - 1);
    assert_eq!(time_of(&chain), first + RETENTION_SECONDS - 1);
    assert_eq!(clean(64)?, 0, "one second short of 548 days");
    assert_eq!(time_of(&chain), first + RETENTION_SECONDS);
    assert_eq!(clean(64)?, 1, "548 days: the first deposit, and it alone");
    assert_eq!(deposit_ids(&chain), [2]);
    assert_eq!(request_ids(&chain).len(), 74);

    // PAST 548 DAYS AFTER THE LAST RECORD. The relay is long stale, and
    // nothing that needs Ethereum can be done; what needs none still can.
    moved_to(last + RETENTION_SECONDS + 1);
    refused_with(
        &Wrapper::push_from(&chain, alice).withdraw(eth, to, 1).trace,
        "Ethereum finality is stale",
    );
    // A new record of history: the request 74 is cancelled. The two
    // requests that finished first are removed (1, paid; 2, cancelled),
    // and no other.
    Wrapper::push_from(&chain, alice).cancel(74).get()?;
    let mut left: Vec<u64> = (3..=74).collect();
    assert_eq!(request_ids(&chain), left);
    assert_eq!(
        (deposit_ids(&chain), batch_ids(&chain)),
        (vec![2], vec![0, 1]),
        "nothing of another kind"
    );
    let said = ui_events(&chain);
    assert_eq!(said.len(), 2, "the request and its coin: {said:?}");
    // `clean`: at most 64, whatever is asked; the deposit first, then the
    // requests that finished first.
    assert_eq!(clean(1000)?, 64);
    assert_eq!(deposit_ids(&chain), [] as [u64; 0]);
    left.drain(..63);
    assert_eq!(request_ids(&chain), left, "3 to 65 are gone");
    assert_eq!(batch_ids(&chain), [0, 1]);
    // Fewer when fewer are asked for; anybody may ask.
    assert_eq!(Wrapper::push_from(&chain, alice).clean(4).get()?, 4);
    left.drain(..4);
    assert_eq!(request_ids(&chain), left, "66 to 69 are gone");
    // The rest: the two requests left, and the settled batch.
    assert_eq!(clean(64)?, 3);
    assert_eq!(clean(64)?, 0);
    assert_eq!(clean(0)?, 0);
    // WHAT IS OPEN STAYS, however old: the outstanding batch and its
    // request, and the request that waits. And the request cancelled
    // today, which is history from today.
    assert_eq!(request_ids(&chain), [72, 73, 74]);
    assert_eq!(batch_ids(&chain), [1]);
    assert_eq!(
        [72, 73, 74].map(|id| request_row(&chain, id).status),
        [
            ui::status::IN_BATCH,
            ui::status::QUEUED,
            ui::status::CANCELLED
        ]
    );
    assert_eq!(
        (batch_row(&chain, 1).status, config_row(&chain).active),
        (ui::batch_status::OUTSTANDING, Some(1))
    );
    // Removing said nothing.
    assert_eq!(ui_events(&chain), vec![]);
    // The counts were never history: each coin's are as they were.
    assert_eq!(
        [eth, coin].map(|token| {
            let row = coin_row(&chain, token);
            (row.reserve, row.liability, row.locked)
        }),
        [(200_000, 200_000, 2000), (500_000_000, 500_000_000, 1000)]
    );

    // THE GUARD STAYS. The first deposit's row is gone, and its proof is
    // still refused as credited; so is the second's. (The guard is asked
    // before the relay is: TetherLike's deposit, never credited, is
    // refused for the relay's reason.)
    assert_eq!(
        chain
            .open::<Credited, CreditedTable>()
            .get_index_pk()
            .iter()
            .map(|row| (row.page, row.bits))
            .collect::<Vec<_>>(),
        guard
            .iter()
            .map(|row| (row.page, row.bits))
            .collect::<Vec<_>>()
    );
    for name in ["deposit", "deposit_coin"] {
        refused_with(
            &deposit(&chain, &f, publisher, name),
            "ETH deposit already credited",
        );
    }
    refused_with(
        &deposit(&chain, &f, publisher, "deposit_tether"),
        "Ethereum finality is stale",
    );
    let reply = ask(&chain, SERVICE, None, "{ credited(ids: [1, 2, 3]) }");
    assert_eq!(reply["data"]["credited"], json!([true, true, false]));
    // What she holds was not touched: what was credited is hers, and the
    // deposits a new reader is answered are none.
    let session = chain.login(alice, SERVICE)?;
    let mine = plugin::mine_of(
        &ask(
            &chain,
            SERVICE,
            Some(&session),
            &plugin::mine_query("alicesmith"),
        )
        .to_string(),
    )
    .unwrap();
    assert_eq!(mine.held, 990_000 - 801_000 - 2000);
    assert!(mine.deposits.is_empty());
    assert_eq!(
        mine.withdrawals.iter().map(|w| w.id).collect::<Vec<_>>(),
        [74, 73, 72]
    );
    // And the request that waited all that time is still hers to cancel.
    Wrapper::push_from(&chain, alice).cancel(73).get()?;
    assert_eq!(coin_row(&chain, eth).locked, 0);
    Ok(())
}

/// THE DEPOSIT FEE, AND HOW IT CHANGES. From the first day 1% of a deposit
/// is kept, half of it the prover's. The bridge's own account announces
/// another (`setDepFees`: 1% at most), which is the fee of a deposit
/// proven a day later and of none before; announced again before its time,
/// the day begins again. The terms say both fees and the time, as the row
/// has them: nothing changes because time passed. The first deposit proven
/// at the time or after makes the announced fee the fee and says so, once;
/// so does another announcement. A client that read the terms once and
/// from then on applied the events it was sent, with the plugin's own
/// fold, holds after each step what a new client reads.
///
/// The faults this catches: a fee anybody sets, or above 1%; one that
/// applies at once or never; a replaced announcement that applies after
/// all; a second announcement that forgets the fee whose time had come; a
/// change that is not said, or said twice; and terms answered by the
/// clock.
#[psibase::test_case(packages("EthBridge", "EthRelay", "Signing"))]
fn the_deposit_fee_is_one_percent_and_another_is_announced_a_day_ahead(
    chain: Chain,
) -> Result<(), Error> {
    let f = fixture();
    let (alice, treasury, publisher) = (
        account!("alicesmith"),
        account!("treasury"),
        account!("publisher"),
    );
    let [eth, coin, tether] = opened(&chain, &f, 3)?;
    ui_events(&chain);
    let seconds = |slot: u64| 1_700_000_000 + slot * 12;
    // The fee and the announced one: as the row has them, and as anybody
    // is answered.
    let row = || {
        let c = config_row(&chain);
        [
            u64::from(c.fee_bps),
            u64::from(c.publisher_bps),
            u64::from(c.next_fee_bps),
            u64::from(c.next_publisher_bps),
            c.next_fee_at,
        ]
    };
    let answered = || {
        let reply = ask(
            &chain,
            SERVICE,
            None,
            "{ bridge { feeBps publisherBps nextFeeBps nextPublisherBps nextFeeAt } }",
        );
        [
            "feeBps",
            "publisherBps",
            "nextFeeBps",
            "nextPublisherBps",
            "nextFeeAt",
        ]
        .map(|name| number(&reply["data"]["bridge"][name]))
    };
    let announce = |who: AccountNumber, fee: u16, publisher: u16| {
        Wrapper::push_from(&chain, who)
            .setDepFees(fee, publisher)
            .trace
    };
    // What a deposit was split into: credited, kept, and the prover's part.
    let split = |id: u64| {
        let d = deposit_row(&chain, id).expect("the deposit");
        (d.credited, d.fee, d.bounty)
    };
    // A client that read once, now, and is sent the events from here on:
    // what was said since is what `said` expects, and with it folded the
    // client holds what a new one reads.
    let mut client = read_as(&chain, alice).0;
    let mut said = |expected: Vec<Said>| {
        let events = ui_events(&chain);
        assert_eq!(events, expected);
        for (_, event) in &events {
            client.take(event);
        }
        assert_eq!(client, read_as(&chain, alice).0);
    };

    // FROM THE FIRST DAY: 1%, half of it the prover's, and none announced.
    assert_eq!(row(), [100, 5000, 100, 5000, 0]);
    assert_eq!(answered(), [100, 5000, 100, 5000, 0]);

    // NOBODY BUT THE BRIDGE'S OWN ACCOUNT, and never above 1% (nor a share
    // of the fee above the whole of it): refused, nothing changed or said.
    refused_with(&announce(alice, 50, 0), "ETH deposit fee authority");
    refused_with(&announce(treasury, 50, 0), "ETH deposit fee authority");
    refused_with(&announce(SERVICE, 101, 5000), "ETH deposit fee policy");
    refused_with(&announce(SERVICE, 100, 10001), "ETH deposit fee policy");
    assert_eq!(row(), [100, 5000, 100, 5000, 0]);
    said(vec![]);

    // ANNOUNCED: 0.1%. The fee stays 1%; the announced one and its time, a
    // day on, are in the terms, said once to everybody.
    at(&chain, 9020);
    announce(SERVICE, 10, 5000).ok()?;
    assert_eq!(row(), [100, 5000, 10, 5000, seconds(9020) + 86_400]);
    said(vec![terms_said(&chain)]);
    assert_eq!(answered(), row());

    // ANNOUNCED AGAIN later the same hour, 0.25% and all of it the
    // treasury's: the first announcement is gone, and the day begins again.
    at(&chain, 9200);
    announce(SERVICE, 25, 0).ok()?;
    let second = seconds(9200) + 86_400;
    assert_eq!(row(), [100, 5000, 25, 0, second]);
    said(vec![terms_said(&chain)]);

    // (Nearly a day on. The relay hears of Ethereum again: a deposit is
    // taken only while what the relay holds is recent.)
    at(&chain, 16394);
    update(&chain, &f, "rotation");

    // A DEPOSIT PROVEN A MINUTE BEFORE THAT TIME (and long after the first
    // announcement's): 1% is kept, half of it the prover's. Nothing is
    // said of the terms: they did not change.
    at(&chain, 16395);
    deposit(&chain, &f, publisher, "deposit").ok()?;
    assert_eq!(split(1), (990_000, 10_000, 5000));
    assert_eq!(row(), [100, 5000, 25, 0, second]);
    said(vec![credited_said(&chain, 1), coin_said(&chain, eth)]);

    // A DEPOSIT PROVEN AT THE VERY SECOND THE ANNOUNCED FEE BEGINS: 0.25%
    // is kept, none of it the prover's. That deposit made it the fee, and
    // the terms are said before the deposit is.
    at(&chain, 16400);
    deposit(&chain, &f, publisher, "deposit_coin").ok()?;
    assert_eq!(second, seconds(16400));
    assert_eq!(split(2), (498_750_000, 1_250_000, 0));
    assert_eq!(row(), [25, 0, 25, 0, 0]);
    said(vec![
        terms_said(&chain),
        credited_said(&chain, 2),
        coin_said(&chain, coin),
    ]);
    assert_eq!(answered(), [25, 0, 25, 0, 0]);
    // The next deposit is charged the same, and the terms are not said
    // again: they were said once, when they changed.
    deposit(&chain, &f, publisher, "deposit_tether").ok()?;
    assert_eq!(split(3), (249_375_000, 625_000, 0));
    assert_eq!(row(), [25, 0, 25, 0, 0]);
    said(vec![credited_said(&chain, 3), coin_said(&chain, tether)]);

    // ANOTHER IS ANNOUNCED, 0.5% and all of it the prover's.
    at(&chain, 16410);
    announce(SERVICE, 50, 10000).ok()?;
    let third = seconds(16410) + 86_400;
    assert_eq!(row(), [25, 0, 50, 10000, third]);
    said(vec![terms_said(&chain)]);

    // ITS TIME COMES, and nothing changes because it did: the terms are
    // answered as the row has them, and nothing is said.
    at(&chain, 16410 + 7205);
    assert_eq!(answered(), [25, 0, 50, 10000, third]);
    assert_eq!(row(), [25, 0, 50, 10000, third]);
    said(vec![]);

    // ONE MORE IS ANNOUNCED AFTER THAT TIME, 0.75% and a quarter of it the
    // prover's: the fee whose time had come is the fee now (0.5%), the new
    // one is a day on, and the terms are said once.
    at(&chain, 16410 + 7210);
    announce(SERVICE, 75, 2500).ok()?;
    let fourth = seconds(16410 + 7210) + 86_400;
    assert_eq!(row(), [50, 10000, 75, 2500, fourth]);
    said(vec![terms_said(&chain)]);
    assert_eq!(answered(), row());

    // Each was paid what its deposit's fee said, in the coin deposited.
    for (token, hers, kept, provers) in [
        (eth, 990_000, 5000, 5000),
        (coin, 498_750_000, 1_250_000, 0),
        (tether, 249_375_000, 625_000, 0),
    ] {
        assert_eq!(
            [alice, treasury, publisher].map(|who| held(&chain, token, who)),
            [hers, kept, provers]
        );
    }
    Ok(())
}
