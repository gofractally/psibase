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
    let action = ethrelay::Wrapper::pack_from(account!("alice")).update(fact(&f, "deposit_update"));
    chain.new_account(account!("alice"))?;
    let unknown = chain.fork();
    at(&unknown, 16394);
    let untrusted = ethrelay::Wrapper::pack_from(account!("alice")).update(fact(&f, "rotation"));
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
    let action = ethrelay::Wrapper::pack_from(account!("alice")).update(fact(&f, "rotation"));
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
/// A GraphQL query of the bridge's query service on `host`'s host, with
/// `token` (a session) or with none.
fn ask(chain: &Chain, host: AccountNumber, token: Option<&str>, query: &str) -> Value {
    chain
        .graphql_auth(host, query, token.unwrap_or(""))
        .expect("a GraphQL reply")
}
fn refused(reply: &Value) -> bool {
    reply["errors"].as_array().is_some_and(|e| !e.is_empty())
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

/// The privacy rule, on a chain where alice has one credited deposit
/// (the vault's id 1) and one withdrawal request (`request`, to `address`,
/// in batch 0): what is an account's own is answered to that account on
/// the bridge's own host, and to nobody else by any door; there is no
/// list of everybody's; what is public says nothing of whose a payment is.
fn an_accounts_rows_are_answered_to_that_account_and_nobody_else(
    chain: &Chain,
    request: u64,
    address: &str,
) -> Result<(), Error> {
    let (alice, other) = (account!("alice"), account!("publisher"));
    let hers = chain.login(alice, SERVICE)?;
    let theirs = chain.login(other, SERVICE)?;
    const PAGE: &str = "first: 5) { edges { node { id owner amount } } pageInfo { hasNextPage } }";
    let lists = |owner: &str| {
        [
            format!("{{ deposits(owner: \"{owner}\", {PAGE} }}"),
            format!("{{ withdrawals(owner: \"{owner}\", {PAGE} }}"),
        ]
    };
    let points = [
        "{ deposit(id: \"1\") { id owner amount credited } }".to_string(),
        format!("{{ withdrawal(id: \"{request}\") {{ id owner address amount batch }} }}"),
        "{ heldFor(owner: \"alice\") }".to_string(),
    ];
    let of_alice: Vec<String> = lists("alice").into_iter().chain(points.clone()).collect();

    // The owner, signed in on the bridge's own host, gets her own.
    for query in &of_alice {
        let reply = ask(chain, SERVICE, Some(&hers), query);
        assert!(!refused(&reply), "{query}: {reply}");
    }
    let reply = ask(chain, SERVICE, Some(&hers), &lists("alice")[0]);
    assert_eq!(
        reply["data"]["deposits"]["edges"].as_array().unwrap().len(),
        1
    );
    assert_eq!(
        reply["data"]["deposits"]["edges"][0]["node"]["owner"],
        "alice"
    );
    let reply = ask(chain, SERVICE, Some(&hers), &points[1]);
    assert_eq!(
        reply["data"]["withdrawal"],
        json!({"id":request.to_string(),"owner":"alice","address":address,"amount":"800000","batch":"0"})
    );
    assert_eq!(
        ask(chain, SERVICE, Some(&hers), &points[2])["data"]["heldFor"],
        "198000"
    );
    // A row that does not exist is nothing, to an account that asks.
    let none = ask(
        chain,
        SERVICE,
        Some(&hers),
        "{ deposit(id: \"77\") { id } withdrawal(id: \"77\") { id } }",
    );
    assert!(
        !refused(&none)
            && none["data"]["deposit"].is_null()
            && none["data"]["withdrawal"].is_null(),
        "{none}"
    );

    // ANOTHER account (signed in on the bridge's own host) and a caller
    // with no session are refused each list and each point lookup, and
    // nothing of hers is in the reply.
    let nothing_of_hers = |who: &str, query: &str, reply: &Value| {
        assert!(refused(reply), "{who} was answered {query}: {reply}");
        let data = reply["data"].to_string();
        assert!(
            !data.contains(address) && !data.contains("800000") && !data.contains("999000"),
            "{who}, {query}: {data}"
        );
    };
    for query in &of_alice {
        nothing_of_hers(
            "another account",
            query,
            &ask(chain, SERVICE, Some(&theirs), query),
        );
        nothing_of_hers("nobody", query, &ask(chain, SERVICE, None, query));
    }
    // The other account's own lists are its own: empty (that it PUBLISHED
    // her deposit's proof does not make the deposit its row).
    for query in lists("publisher") {
        let reply = ask(chain, SERVICE, Some(&theirs), &query);
        assert!(!refused(&reply), "{query}: {reply}");
        assert_eq!(
            reply["data"].as_object().unwrap().values().next().unwrap()["edges"],
            json!([]),
            "{query}"
        );
        // ... and are not hers to read.
        assert!(
            refused(&ask(chain, SERVICE, Some(&hers), &query)),
            "{query}"
        );
    }
    // There is no list of everybody's, for anybody (the owner is required).
    for list in ["deposits", "withdrawals"] {
        let everybody = format!("{{ {list}({PAGE} }}");
        for token in [Some(hers.as_str()), Some(theirs.as_str()), None] {
            assert!(
                refused(&ask(chain, SERVICE, token, &everybody)),
                "{everybody}"
            );
        }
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
    let at_alias = chain.login(alice, alias)?;
    for query in &of_alice {
        nothing_of_hers(
            "another host",
            query,
            &ask(chain, alias, Some(&at_alias), query),
        );
        nothing_of_hers(
            "another host, the bridge's session",
            query,
            &ask(chain, alias, Some(&hers), query),
        );
        nothing_of_hers(
            "through another app",
            query,
            &ask_through(chain, alias, &at_alias, query),
        );
        nothing_of_hers(
            "through another app, the bridge's session",
            query,
            &ask_through(chain, alias, &hers, query),
        );
    }
    // What is public IS answered through another app (the door works; it
    // is the account's own that it does not open).
    let public = ask_through(chain, alias, &at_alias, "{ depositCredited(id: \"1\") }");
    assert_eq!(public["data"]["depositCredited"], true, "{public}");

    // The REST lists and rows are gone, whoever asks.
    for path in [
        "/deposits",
        "/deposits?limit=100",
        "/withdrawals",
        "/withdrawals?limit=100",
        "/batches",
        "/batches?limit=100",
        "/deposit?id=1",
    ] {
        for token in [hers.as_str(), theirs.as_str(), ""] {
            let status = chain.get_auth(SERVICE, path, token)?.status;
            assert_ne!(status, 200, "{path} still answers");
        }
    }
    // `/held` is the session's own account's and nobody's without one.
    assert_eq!(chain.get_auth(SERVICE, "/held", "")?.status, 401);
    let held: Value = chain.get_auth(SERVICE, "/held", &hers)?.json()?;
    assert_eq!(
        (held["owner"].as_str(), held["units"].as_str()),
        (Some("alice"), Some("198000"))
    );
    let held: Value = chain.get_auth(SERVICE, "/held", &theirs)?.json()?;
    assert_eq!(
        (held["owner"].as_str(), held["units"].as_str()),
        (Some("publisher"), Some("500"))
    );
    assert_eq!(chain.get_auth(alias, "/held", &at_alias)?.status, 401);

    // What anybody is answered: the batch as Ethereum will see it (the
    // signers sign it, anybody may execute it), and whether a deposit of
    // the vault's was proved here. Neither says an account, and a batch
    // does not say which request a payment is of.
    let batch = ask(
        chain,
        SERVICE,
        None,
        "{ batch(nonce: \"0\") { nonce total status digest payments { address amount } } batches(first: 5) { edges { node { nonce } } } depositCredited(id: \"1\") no: depositCredited(id: \"2\") }",
    );
    assert!(!refused(&batch), "{batch}");
    assert_eq!(
        batch["data"]["batch"]["payments"],
        json!([{"address":address,"amount":"800000"}])
    );
    assert_eq!(
        (&batch["data"]["depositCredited"], &batch["data"]["no"]),
        (&json!(true), &json!(false))
    );
    assert!(!batch["data"].to_string().contains("alice"), "{batch}");
    for hidden in [
        "{ batch(nonce: \"0\") { requests } }",
        "{ batch(nonce: \"0\") { payments { request } } }",
        "{ batches(first: 1) { edges { node { requests } } } }",
    ] {
        for token in [Some(hers.as_str()), None] {
            assert!(refused(&ask(chain, SERVICE, token, hidden)), "{hidden}");
        }
    }
    let snapshot = String::from_utf8(chain.get(SERVICE, "/snapshot")?.body.to_vec())?;
    assert!(
        !snapshot.contains("alice") && !snapshot.contains(address),
        "{snapshot}"
    );

    // The service's own read of what it holds for an account is for its
    // query service: no account can ask it in a transaction, not even for
    // itself (it asks the query service, which knows who is signed in).
    for who in [alice, other, SERVICE] {
        assert!(Wrapper::push_from(chain, who)
            .heldFor(alice)
            .trace
            .error_text()
            .is_some_and(|e| e.contains("For the bridge's query service")));
    }
    // Nobody may call the query service's handler but the node.
    assert!(
        ethbridge_pkg::ethbridge_query::Wrapper::push_from(chain, alice)
            .serveSys(
                HttpRequest {
                    method: "GET".into(),
                    target: "/held".into(),
                    host: "eth.psibase.io".into(),
                    ..Default::default()
                },
                None,
                Some(alice),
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
    boot(&chain, &f)?;
    let owner = account!("alice");
    let treasury = account!("treasury");
    let publisher = account!("publisher");
    let providers = vec![account!("sigone"), account!("sigtwo"), account!("sigtri")];
    for user in [
        owner,
        treasury,
        publisher,
        providers[0],
        providers[1],
        providers[2],
    ] {
        chain.new_account(user)?;
    }
    signing::Wrapper::push_from(&chain, signing::SERVICE)
        .init("11".repeat(32), providers.clone())
        .get()?;
    let keys = Wrapper::push_from(&chain, SERVICE)
        .requestKeys(providers.clone())
        .get()?;
    assert_eq!(keys, vec![1, 2, 3]);
    chain.start_block();
    chain.start_block();
    for (i, key) in keys.iter().enumerate() {
        let root = signing_core::public_key(&format!("{:02x}", i + 1).repeat(32), *key).unwrap();
        signing::Wrapper::push_from(&chain, providers[i])
            .publishKey(*key, root)
            .get()?;
    }
    let config_block = f["evm"]["config"]["block"]["hash"]
        .as_str()
        .unwrap()
        .to_string();
    let action = Wrapper::pack_from(SERVICE).init(
        1337,
        f["evm"]["deployment"].as_str().unwrap().into(),
        f["evm"]["vault"].as_str().unwrap().into(),
        config_block,
        fact(&f, "account"),
        fact(&f, "config"),
        treasury,
        1,
        1000,
    );
    push(
        &chain,
        vec![action],
        &[
            f["proofs"]["account"].clone(),
            f["proofs"]["config"].clone(),
        ],
    )
    .ok()?;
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
