// Included in the Tickets service tests. Relies on their native funding,
// ticket, pass and transaction helpers, so changed SDKs re-run the same logic.
use super::*;
use std::collections::{BTreeMap, BTreeSet};
use tickets_client_plugin::pass::Presentation;
use tickets_core::Scan;
type Rows = BTreeMap<(u32, String), String>;
const SERVICES: &[AccountNumber] = &[
    TICKETS,
    account!("tokens"),
    account!("nft"),
    account!("accounts"),
];
fn hx(x: &[u8]) -> String {
    psio::to_hex(x).to_ascii_lowercase()
}
fn rows(chain: &Chain, seed: bool) -> Rows {
    let mut out = Rows::new();
    for (k, _) in chain.database_rows(DbId::Service) {
        if (seed
            && [0u16, 2]
                .iter()
                .any(|n| k.starts_with(&psio::to_key(&(account!("transact"), *n)))))
            || SERVICES
                .iter()
                .any(|a| (seed || *a != account!("accounts")) && k.starts_with(&psio::to_key(a)))
        {
            out.insert(
                (DbId::Service as u32, hx(&k)),
                hx(&chain.kv_get_bytes(DbId::Service, &k).unwrap()),
            );
        }
    }
    if seed {
        let k = psio::to_key(&status_key());
        out.insert(
            (DbId::Native as u32, hx(&k)),
            hx(&chain.kv_get_bytes(DbId::Native, &k).unwrap()),
        );
    }
    out
}
fn action(a: &Action) -> Value {
    json!({"sender":a.sender.to_string(),"service":a.service.to_string(),"method":a.method.to_string(),"bytes":hx(&a.rawData)})
}
/// Execute the actual query service, exercising the HTTP service's read-only
/// boundary directly. This is also what a local RPC dispatcher can replay.
fn rpc_query(chain: &Chain, actor: AccountNumber, name: &str, text: &str) -> Value {
    let schema_response = chain.get(TICKETS, "/pql-schema").unwrap();
    assert_eq!(schema_response.status, 200);
    let schema = psio::graphql::service::Published::from_bytes(&schema_response.body)
        .unwrap()
        .schema;
    let handlers = psibase::schema_handlers();
    let compiled = psio::graphql::Query::new(
        &schema,
        text,
        None,
        &psio::graphql::Variables::default(),
        Some(&handlers),
    )
    .unwrap_or_else(|e| panic!("failed to compile {text}: {}", e.message));
    let req = HttpRequest {
        host: "tickets.psibase.io".into(),
        method: "POST".into(),
        target: "/pql".into(),
        contentType: "application/octet-stream".into(),
        headers: vec![],
        body: psio::graphql::service::request(&compiled).unwrap(),
    };
    let a = ServerWrapper::pack_from_to(
        psibase::services::http_server::SERVICE,
        account!("tickets+1"),
    )
    .serveSys(req, None, Some(actor));
    let trace = chain.run_action(RunMode::RPC, false, a.clone());
    assert!(trace.error.is_none(), "{:?}", trace.error_text());
    let raw = &trace.action_traces[0].raw_retval;
    let reply = psio::from_pssz::<Option<HttpReply>>(raw).unwrap().unwrap();
    assert_eq!(reply.status, 200);
    let decoded = compiled
        .response_json(&schema, Some(&handlers), &reply.body)
        .unwrap();
    let answer: Value = serde_json::from_str(&decoded).unwrap();
    assert!(answer.get("errors").is_none(), "{decoded}");
    json!({"name":name,"actor":actor.to_string(),"action":action(&a),"expect":hx(raw),"query":text,"answer":answer})
}

// Native test boots can produce different block IDs. Compare block metadata
// by value except the head-derived hashes. Check the identity and the exact
// reference used by Transact in each run before comparing app results.
#[derive(psio::PsszPack, psio::PsszUnpack)]
struct Summary {
    number: u32,
}
fn checked_metadata(status_hex: &str, summary_hex: &str) -> StatusRow {
    let mut st: StatusRow = psio::from_pssz(&psio::from_hex(status_hex).unwrap()).unwrap();
    let summary: Summary = psio::from_pssz(&psio::from_hex(summary_hex).unwrap()).unwrap();
    let head = st.head.as_mut().unwrap();
    let num = head.header.blockNum;
    assert!(num >= 2);
    assert_eq!(num + 1, st.current.blockNum);
    assert_eq!(summary.number, st.current.blockNum);
    assert_eq!(head.blockId, st.current.previous);
    assert_eq!(head.blockId[..4], num.to_be_bytes());
    st.current.previous = [0; 32];
    head.blockId = [0; 32];
    head.header.previous = [0; 32];
    head.header.trxHash = [0; 32];
    if let Some(d) = &mut head.header.previousDelta {
        d.id = [0; 32];
        d.size = 0; // Compressed length varies with the boot hashes.
    }
    if let Some(d) = &mut st.current.previousDelta {
        d.id = [0; 32];
        d.size = 0; // Compressed length varies with the boot hashes.
    }
    st
}
fn check_replay_header(chain: &Chain) {
    let Some(path) = std::env::var_os("PSIDE_TEST_HEADER") else {
        return;
    };
    let bytes = std::fs::read(path).unwrap();
    let (pinned_status, pinned_summary): (String, String) = serde_json::from_slice(&bytes).unwrap();
    let summary = chain
        .kv_get_bytes(
            DbId::Service,
            &psio::to_key(&(account!("transact"), 2u16, 0u8)),
        )
        .unwrap();
    let a = checked_metadata(&pinned_status, &pinned_summary);
    let b = checked_metadata(&hx(&psio::to_pssz(&status(chain))), &hx(&summary));
    assert_eq!(a, b, "different test chain status");
    println!("PSIDE_CHECKED_HEADER");
}

fn step(
    chain: &Chain,
    name: &str,
    actions: Vec<Action>,
    evidence: Option<(Claim, Vec<u8>)>,
    error: Option<&str>,
) -> Value {
    let (claims, proofs): (Vec<Claim>, Vec<Vec<u8>>) = evidence.into_iter().unzip();
    let mut tx = Transaction {
        tapos: Default::default(),
        actions,
        claims,
    };
    chain.fill_tapos(&mut tx, 2);
    tx.tapos.claimBudget = chain.signature_budget(tx.claims.len());
    let head = status(chain).head.unwrap();
    assert_eq!(
        tx.tapos.refBlockIndex,
        psibase::recent_block_slots(head.header.blockNum).0
    );
    let transaction = psio::to_pssz(&tx);
    let proof_data = proofs.iter().map(|p| hx(p)).collect::<Vec<_>>();
    let before = rows(chain, false);
    let trace = chain.push(&SignedTransaction {
        transaction: psio::pssz::Nested::new(&tx).unwrap(),
        proofs,
        subjectiveData: None,
    });
    let after = rows(chain, false);
    if let Some(err) = error {
        assert!(
            trace
                .error_text()
                .as_deref()
                .is_some_and(|e| e.contains(err)),
            "{name} expected {err}, got {:?}",
            trace.error_text()
        );
        assert_eq!(before, after);
    } else {
        trace.ok().unwrap();
    }
    let expect = before
        .keys()
        .chain(after.keys())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .filter(|k| before.get(k) != after.get(k))
        .map(|k| json!([k.0, k.1, after.get(k)]))
        .collect::<Vec<_>>();
    let mut result = json!({
       "name":name,
       "actor":tx.actions[0].sender.to_string(),
       "actions":tx.actions.iter().map(action).collect::<Vec<_>>(),
       "transaction":hx(&transaction),"proofs":proof_data,"expect":expect
    });
    if let Some(err) = error {
        result["error"] = json!(err);
    }
    result
}
#[psibase::test_case]
fn pside_scenario() -> Result<(), psibase::Error> {
    // Use only the network's prepared package registry. Cargo's ad-hoc local
    // test build can differ from the published .psi even for the same tag.
    let chain = Chain::test_chain();
    chain.install(
        &Chain::default_registry(),
        &[
            "TestDefault".into(),
            "Tokens".into(),
            "Nft".into(),
            "Tickets".into(),
        ],
    )?;
    let token = funded(&chain)?;
    chain.start_block();
    chain.take_events();
    check_replay_header(&chain);
    let start = now(&chain);
    let st = status(&chain);
    let seed = rows(&chain, true)
        .into_iter()
        .map(|((db, k), v)| json!([db, k, v]))
        .collect::<Vec<_>>();
    let mut accounts = BTreeMap::new();
    for a in [
        HOST,
        BUYER,
        SECOND,
        DOOR,
        OTHER,
        ISSUER,
        account!("transact"),
        account!("tickets+1"),
        psibase::services::http_server::SERVICE,
        account!("accounts"),
        TICKETS,
        account!("tokens"),
        account!("nft"),
        VERIFY_TKT,
        account!("verify-r1"),
    ] {
        accounts.insert(a.to_string(), a.value.to_string());
    }
    accounts.insert(
        account!("auth-any").to_string(),
        account!("auth-any").value.to_string(),
    );
    accounts.insert(account!("db").to_string(), account!("db").value.to_string());
    accounts.insert(
        account!("terms").to_string(),
        account!("terms").value.to_string(),
    );
    let mut services = BTreeMap::new();
    let mut stored = BTreeMap::new();
    for a in [
        TICKETS,
        account!("tickets+1"),
        account!("accounts"),
        account!("tokens"),
        account!("nft"),
        VERIFY_TKT,
        account!("verify-r1"),
        account!("transact"),
        account!("auth-any"),
        account!("db"),
        account!("terms"),
    ] {
        let code = chain
            .kv_get::<CodeRow, _>(DbId::Native, &code_key(a))?
            .unwrap();
        // The ledger commits to the Brotli stream. The package mirror and
        // the interpreter commit to the original, inflated Wasm module.
        let key = code_by_hash_key(&code.codeHash, code.vmType, code.vmVersion);
        let row = chain
            .kv_get::<CodeByHashRow, _>(DbId::Native, &key)?
            .expect("missing native code");
        assert_eq!(row.key(), key);
        assert_eq!(sha256(&row.code), code.codeHash);
        let module = row.module().expect("invalid stored module");
        services.insert(a.to_string(), hx(&sha256(&module)));
        stored.insert(a.to_string(), hx(&code.codeHash));
    }
    let mut steps = Vec::new();
    let host = Wrapper::pack_from(HOST);
    let user = Wrapper::pack_from(BUYER);
    let next = Wrapper::pack_from(SECOND);
    let owner = nft::Wrapper::pack_from(BUYER);
    let resale = nft::Wrapper::pack_from(SECOND);
    let create = host.create(
        "Winter market".into(),
        "Clocktower".into(),
        "UTC".into(),
        start,
        start + 86400,
        start - 1,
        1,
        vec![Price { token, amount: 100 }],
        "# Main hall".into(),
    );
    steps.push(step(
        &chain,
        "Create a one-seat event",
        vec![create],
        None,
        None,
    ));
    steps.push(step(
        &chain,
        "Assign an usher",
        vec![host.assign(1, DOOR, true)],
        None,
        None,
    ));
    steps.push(step(
        &chain,
        "Reject self-appointment",
        vec![Wrapper::pack_from(OTHER).assign(1, OTHER, true)],
        None,
        Some("only the organizer"),
    ));
    let mut incomplete = buy(BUYER, 1, NFT, token, 1, false, 100);
    incomplete.remove(3);
    steps.push(step(
        &chain,
        "Roll back a checkout missing NFT acceptance",
        incomplete,
        None,
        Some("NFT acceptance"),
    ));
    steps.push(step(
        &chain,
        "Roll back underpayment",
        buy(BUYER, 1, NFT, token, 1, false, 90),
        None,
        Some("sale terms changed"),
    ));
    steps.push(step(
        &chain,
        "Buy the final seat",
        buy(BUYER, 1, NFT, token, 1, false, 100),
        None,
        None,
    ));
    let desk="{ desk { events { id issued } tickets { id owner revision used } listings { id revision } stats { event admitted } } }";
    let roster = "{ roster(event:1) { account } }";
    let scan_read=format!("{{ scan(event:1,id:{NFT}) {{ id key context used eligible }} receipt(event:1,id:{NFT}) {{ id usher scan used block }} }}");
    steps.last_mut().unwrap()["queries"] = json!([
        rpc_query(&chain, BUYER, "Holder sees their ticket", desk),
        rpc_query(&chain, SECOND, "Other accounts cannot see the ticket", desk),
        rpc_query(&chain, HOST, "Organizer can read the roster", roster),
        rpc_query(&chain, DOOR, "Usher cannot read the roster", roster),
        rpc_query(
            &chain,
            SECOND,
            "Read the pinned brochure",
            "{ brochure(id:1,revision:1) }"
        )
    ]);
    let original = ticket(&chain);
    assert_eq!(original.owner, BUYER);
    steps.push(step(
        &chain,
        "Reject overselling and refund the deposit",
        buy(SECOND, 1, NFT + 1, token, 1, false, 100),
        None,
        Some("sold out"),
    ));
    steps.push(step(
        &chain,
        "Offer the NFT for resale",
        vec![
            owner.credit(NFT, TICKETS, Memo::default()),
            user.list(NFT, vec![Price { token, amount: 173 }]),
        ],
        None,
        None,
    ));
    steps.last_mut().unwrap()["queries"] =
        json!([rpc_query(&chain, SECOND, "Listing is public", desk)]);
    let rev = ticket(&chain).revision;
    steps.push(step(
        &chain,
        "Reject an outdated listing price revision",
        buy(SECOND, 1, NFT, token, rev - 1, true, 173),
        None,
        Some("resale terms changed"),
    ));
    steps.push(step(
        &chain,
        "Settle the resale and rebind the ticket",
        buy(SECOND, 1, NFT, token, rev, true, 173),
        None,
        None,
    ));
    assert_eq!(ticket(&chain).owner, SECOND);
    steps.push(step(
        &chain,
        "Offer the NFT back to Bob",
        vec![resale.credit(NFT, BUYER, Memo::default())],
        None,
        None,
    ));
    steps.push(step(
        &chain,
        "Accept the transfer and bind a fresh pass",
        vec![owner.debit(NFT, Memo::default()), user.bind(NFT, 0, hash())],
        None,
        None,
    ));
    steps.last_mut().unwrap()["queries"] = json!([
        rpc_query(&chain, DOOR, "Usher can check the binding", &scan_read),
        rpc_query(
            &chain,
            OTHER,
            "Stranger cannot check the binding",
            &scan_read
        ),
    ]);
    let current = ticket(&chain);
    assert_eq!(current.owner, BUYER);
    assert_ne!(current.context, original.context);
    steps.push(step(
        &chain,
        "Deny a previous owner access",
        vec![next.bind(NFT, current.revision, hash())],
        None,
        Some("not the ticket owner"),
    ));
    let issued = now(&chain);
    let (claim, proof) = evidence(&current, issued);
    let code = [&NFT.to_le_bytes()[..], &issued.to_le_bytes(), &proof[33..]].concat();
    assert_eq!(code.len(), 72);
    let decoded = Presentation::decode(&code)
        .unwrap()
        .evidence(
            1,
            &Scan {
                event: 1,
                id: NFT,
                key: current.key.clone(),
                context: current.context.clone(),
                revision: current.revision,
                used: current.used,
                eligible: true,
            },
        )
        .unwrap();
    assert_eq!(decoded.claim, claim.rawData);
    assert_eq!(decoded.proof, proof);
    let valid = (claim, decoded.proof);
    let scan = |who, when, n| vec![Wrapper::pack_from(who).consume(1, NFT, when, n)];
    steps.push(step(
        &chain,
        "Reject a scan without a proof",
        scan(DOOR, issued, 1),
        None,
        Some("invalid entry code"),
    ));
    steps.push(step(
        &chain,
        "Reject a pass from the old binding",
        scan(DOOR, issued, 2),
        Some(evidence(&original, issued)),
        Some("invalid entry code"),
    ));
    steps.push(step(
        &chain,
        "Reject an unassigned usher",
        scan(OTHER, issued, 3),
        Some(valid.clone()),
        Some("usher not assigned"),
    ));
    steps.push(step(
        &chain,
        "Reject a pass at its 60 second expiry",
        scan(DOOR, issued - 60, 4),
        Some(evidence(&current, issued - 60)),
        Some("expired"),
    ));
    let mut tampered = valid.clone();
    tampered.1[73] ^= 1;
    steps.push(step(
        &chain,
        "Reject an altered signature",
        scan(DOOR, issued, 5),
        Some(tampered),
        Some("signature invalid"),
    ));
    steps.push(step(
        &chain,
        "Reject a changed timestamp",
        scan(DOOR, issued + 1, 6),
        Some(valid.clone()),
        Some("invalid entry code"),
    ));
    steps.push(step(
        &chain,
        "Admit once with the 72-byte pass",
        scan(DOOR, issued, 7),
        Some(valid.clone()),
        None,
    ));
    steps.push(step(
        &chain,
        "Refuse a replay",
        scan(DOOR, issued, 8),
        Some(valid),
        Some("already used"),
    ));
    steps.push(step(
        &chain,
        "Prevent transfer after admission",
        vec![owner.transfer(NFT, SECOND, Memo::default())],
        None,
        Some("used tickets cannot move"),
    ));
    steps.last_mut().unwrap()["queries"] = json!([
        rpc_query(
            &chain,
            DOOR,
            "Winning usher can read the receipt",
            &scan_read
        ),
        rpc_query(
            &chain,
            OTHER,
            "Stranger cannot read the receipt",
            &scan_read
        ),
        rpc_query(&chain, HOST, "Organizer counts one admission", desk),
        rpc_query(&chain, BUYER, "Holder sees the consumed ticket", desk)
    ]);
    let receipt = chain
        .open::<_, ReceiptTable>()
        .get_index_pk()
        .get(&NFT)
        .unwrap()
        .data;
    assert_eq!(
        (receipt.usher, receipt.scan, receipt.used),
        (DOOR, 7, issued)
    );
    let event = chain
        .open::<_, EventTable>()
        .get_index_pk()
        .get(&1)
        .unwrap();
    assert_eq!((event.admitted, event.data.issued), (1, 1));
    let consumed = ticket(&chain);
    assert!(consumed.key.is_empty());
    assert_eq!(consumed.owner, BUYER);
    assert_eq!(balance(&chain, HOST, token), 10100);
    assert_eq!(balance(&chain, BUYER, token), 10073);
    assert_eq!(balance(&chain, SECOND, token), 9827);
    chain.finish_block();
    let events = chain
        .take_events()
        .into_iter()
        .filter(|e| {
            e.blockNum == st.current.blockNum
                && [TICKETS, account!("tokens"), account!("nft")].contains(&e.service)
        })
        .map(|e| json!({"service":e.service.to_string(),"kind":e.kind,"bytes":hx(&e.event)}))
        .collect::<Vec<_>>();
    let result = json!({"transactionFormat":"SignedHead","seed":seed,"steps":steps,"accounts":accounts,"clock":start,"chainId":hx(&st.chainId),"block":st.current.blockNum,"token":token,"nft":NFT,"codeHashes":services,"storedCodeHashes":stored,"pass":hx(&code),"events":events});
    println!("PSIDE_JSON_START{}PSIDE_JSON_END", result);
    Ok(())
}
