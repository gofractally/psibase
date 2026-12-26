//! End-to-end tests on a tester chain with the production token, NFT,
//! verification and query services.
use super::tables::*;
use super::Wrapper;
use p256::ecdsa::{signature::hazmat::PrehashSigner, Signature, SigningKey};
use psibase::services::{
    nft,
    token_types::Precision,
    tokens::{self, Address},
};
use psibase::*;
use serde_json::{json, Value};
use tickets_core::{Price, Ticket, TicketsUi, TICKETS, VERIFY_TKT};

const HOST: AccountNumber = account!("alice");
const BUYER: AccountNumber = account!("bob");
const SECOND: AccountNumber = account!("carol");
const DOOR: AccountNumber = account!("door");
const OTHER: AccountNumber = account!("other");
const ISSUER: AccountNumber = account!("mint");
const NFT: u32 = 98655463;

fn status(chain: &Chain) -> StatusRow {
    chain
        .kv_get::<StatusRow, _>(StatusRow::DB, &status_key())
        .unwrap()
        .unwrap()
}
fn now(chain: &Chain) -> u32 {
    status(chain).current.time.ticks()
}
fn send(
    chain: &Chain,
    actions: Vec<Action>,
    evidence: Option<(Claim, Vec<u8>)>,
) -> TransactionTrace {
    let (claims, proofs) = evidence.into_iter().unzip();
    let mut tx = Transaction {
        tapos: Default::default(),
        actions,
        claims,
    };
    tx.tapos.claimBudget = chain.signature_budget(tx.claims.len());
    chain.fill_tapos(&mut tx, 2);
    chain.push(&SignedTransaction {
        transaction: psio::pssz::Nested::new(&tx).unwrap(),
        proofs,
        subjectiveData: None,
    })
}
fn funded(chain: &Chain) -> Result<u32, psibase::Error> {
    for a in [HOST, BUYER, SECOND, DOOR, OTHER, ISSUER] {
        chain.new_account(a)?;
    }
    chain.start_block_after(MicroSeconds::from_ticks(1_700_000_000_000_000));
    currency(chain)
}
fn currency(chain: &Chain) -> Result<u32, psibase::Error> {
    let issuer = tokens::Wrapper::push_from(chain, ISSUER);
    let token = issuer
        .create(Precision::new(2).unwrap(), 1_000_000_u64.into())
        .get()?;
    issuer
        .mint(token, 100_000_u64.into(), Memo::default())
        .get()?;
    for a in [HOST, BUYER, SECOND] {
        let wallet = tokens::Wrapper::push_from(chain, a);
        wallet.accept(token).get()?;
        wallet.setState(token, 1).get()?;
        nft::Wrapper::push_from(chain, a)
            .setAutoDebit(Some(false))
            .get()?;
        issuer
            .transfer(
                token,
                Address::own(ISSUER),
                Address::own(a),
                10_000_u64.into(),
                Memo::default(),
                vec![],
                tokens::TransferFlags::NONE,
                tokens::Terms::NONE,
            )
            .get()?;
    }
    Ok(token)
}
fn make(chain: &Chain, token: u32, capacity: u32) -> Result<u64, psibase::Error> {
    let start = now(chain);
    Ok(Wrapper::push_from(chain, HOST)
        .create(
            "Winter market".into(),
            "Clocktower".into(),
            "UTC".into(),
            start,
            start + 86400,
            start - 1,
            capacity,
            vec![Price { token, amount: 100 }],
            "# Main hall".into(),
        )
        .get()?)
}
fn key() -> SigningKey {
    SigningKey::from_slice(&[31; 32]).unwrap()
}
fn hash() -> Vec<u8> {
    sha256(key().verifying_key().to_encoded_point(true).as_bytes()).to_vec()
}
fn buy(
    buyer: AccountNumber,
    event: u64,
    id: u32,
    token: u32,
    revision: u64,
    resale: bool,
    amount: u64,
) -> Vec<Action> {
    let app = Wrapper::pack_from(buyer);
    vec![
        app.open(token),
        tokens::Wrapper::pack_from(buyer).transfer(
            token,
            Address::own(buyer),
            Address::held(TICKETS, buyer, 16u8),
            amount.into(),
            Memo::default(),
            vec![],
            tokens::TransferFlags::NONE,
            tokens::Terms::NONE,
        ),
        app.buy(event, id, revision, resale, token, amount),
        nft::Wrapper::pack_from(buyer).debit(id, Memo::default()),
        app.bind(id, 0, hash()),
    ]
}
fn balance(chain: &Chain, account: AccountNumber, token: u32) -> u64 {
    tokens::Wrapper::push_from(chain, account)
        .getBalance(token, account)
        .get()
        .unwrap()
        .value
}
fn ticket(chain: &Chain) -> Ticket {
    chain
        .open::<_, TicketTable>()
        .get_index_pk()
        .get(&NFT)
        .unwrap()
        .data
}
fn evidence(t: &Ticket, issued: u32) -> (Claim, Vec<u8>) {
    let ctx = t.context.as_slice().try_into().unwrap();
    let digest = tickets_core::statement(ctx, issued);
    let sig: Signature = key().sign_prehash(&digest).unwrap();
    let low = sig.normalize_s().unwrap_or(sig);
    let mut proof = key()
        .verifying_key()
        .to_encoded_point(true)
        .as_bytes()
        .to_vec();
    proof.extend_from_slice(&low.to_bytes());
    (
        Claim {
            service: VERIFY_TKT,
            rawData: [&t.key[..], &digest[..]].concat(),
        },
        proof,
    )
}
fn ask(chain: &Chain, user: AccountNumber, query: &str) -> Value {
    // HTTP reads the finished head, not the block a direct push just changed.
    chain.start_block();
    let login = chain.login(user, TICKETS).unwrap();
    let reply: Value = chain.graphql_auth(TICKETS, query, &login).unwrap();
    assert!(reply.get("errors").is_none(), "{reply}");
    reply["data"].clone()
}

#[psibase::test_case(packages("Tokens", "Nft", "Tickets"))]
fn sale_resale_and_direct_nft_actions(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let token = funded(&chain)?;
    let event = make(&chain, token, 1)?;
    let order = || buy(BUYER, event, NFT, token, 1, false, 100);
    let mut incomplete = order();
    incomplete.remove(3);
    assert!(send(&chain, incomplete, None)
        .error_text()
        .unwrap()
        .contains("NFT acceptance"));
    assert!(
        send(&chain, buy(BUYER, event, NFT, token, 1, false, 90), None)
            .error_text()
            .unwrap()
            .contains("sale terms")
    );
    tokens::Wrapper::push_from(&chain, HOST)
        .setState(token, 0)
        .get()?;
    assert!(send(&chain, order(), None)
        .error_text()
        .unwrap()
        .contains("immediate payment"));
    assert_eq!(balance(&chain, BUYER, token), 10_000);
    tokens::Wrapper::push_from(&chain, HOST)
        .setState(token, 1)
        .get()?;
    chain.take_events();
    send(&chain, order(), None).ok()?;
    chain.start_block();
    let events = chain.take_events();
    let mut updated = false;
    let mut issues = Vec::new();
    for item in events
        .iter()
        .filter(|e| e.service == TICKETS && e.kind == 0)
    {
        let wire = unpack_event(&item.event).unwrap();
        assert!(wire.data.len() <= 2048);
        let event = TicketsUi::decode(wire.r#type, &wire.data).unwrap();
        match event {
            TicketsUi::Ticket { ticket } => {
                assert_eq!(wire.readers, Some(vec![BUYER]));
                if ticket.owner == BUYER && ticket.key == hash() {
                    updated = true;
                }
            }
            TicketsUi::Issued {
                event,
                revision,
                issued,
            } => {
                assert!(wire.readers.is_none());
                assert_eq!(wire.data.len(), 21);
                issues.push((event, revision, issued));
            }
            TicketsUi::Changed { .. } => assert!(wire.readers.is_none()),
            _ => panic!("unexpected UI event"),
        }
    }
    assert!(updated);
    assert_eq!(issues, vec![(event, 1, 1)]);
    let original = ticket(&chain);
    assert_eq!((original.owner, original.serial), (BUYER, 1));
    assert_eq!(original.context.len(), 32);
    assert_eq!(balance(&chain, BUYER, token), 9_900);
    assert_eq!(balance(&chain, HOST, token), 10_100);
    assert!(send(
        &chain,
        buy(SECOND, event, NFT + 1, token, 1, false, 100),
        None
    )
    .error_text()
    .unwrap()
    .contains("sold out"));
    assert_eq!(balance(&chain, SECOND, token), 10_000);
    let nft = nft::Wrapper::push_from(&chain, BUYER);
    nft.credit(NFT, SECOND, Memo::default()).get()?;
    let q = "query { desk { tickets { id key context } } }";
    let incoming = ask(&chain, SECOND, q);
    let incoming = &incoming["desk"]["tickets"][0];
    assert_eq!(incoming["id"], json!(NFT));
    assert_eq!(incoming["key"], json!([]));
    assert_eq!(incoming["context"], json!([]));
    assert_eq!(ask(&chain, HOST, q)["desk"]["tickets"], json!([]));
    assert!(Wrapper::push_from(&chain, BUYER)
        .bind(NFT, ticket(&chain).revision, hash())
        .get()
        .is_err());
    nft.uncredit(NFT, Memo::default()).get()?;
    assert_eq!(ask(&chain, SECOND, q)["desk"]["tickets"], json!([]));
    assert_ne!(original.context, ticket(&chain).context);
    nft.credit(NFT, TICKETS, Memo::default()).get()?;
    Wrapper::push_from(&chain, BUYER)
        .list(NFT, vec![Price { token, amount: 173 }])
        .get()?;
    let revision = ticket(&chain).revision;
    assert!(send(
        &chain,
        buy(SECOND, event, NFT, token, revision - 1, true, 173),
        None
    )
    .error_text()
    .unwrap()
    .contains("resale terms"));
    send(
        &chain,
        buy(SECOND, event, NFT, token, revision, true, 173),
        None,
    )
    .ok()?;
    assert_eq!(balance(&chain, BUYER, token), 10_073);
    assert_eq!(balance(&chain, SECOND, token), 9_827);
    assert_eq!(ticket(&chain).owner, SECOND);
    assert_eq!(
        chain
            .open::<_, EventTable>()
            .get_index_pk()
            .get(&event)
            .unwrap()
            .data
            .issued,
        1
    );
    assert!(chain
        .open::<_, ListingTable>()
        .get_index_pk()
        .get(&NFT)
        .is_none());
    nft::Wrapper::push_from(&chain, SECOND)
        .credit(NFT, BUYER, Memo::default())
        .get()?;
    nft.debit(NFT, Memo::default()).get()?;
    assert_eq!(ticket(&chain).owner, BUYER);
    assert!(ticket(&chain).key.is_empty());
    assert!(ticket(&chain).revision > original.revision);
    nft.burn(NFT).get()?;
    assert!(chain
        .open::<_, TicketTable>()
        .get_index_pk()
        .get(&NFT)
        .is_none());
    Ok(())
}

#[psibase::test_case(packages("Tokens", "Nft", "Tickets"))]
fn admission_uses_the_signed_second_and_winning_usher_only(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let token = funded(&chain)?;
    let event = make(&chain, token, 2)?;
    send(&chain, buy(BUYER, event, NFT, token, 1, false, 100), None).ok()?;
    let host = Wrapper::push_from(&chain, HOST);
    let user = Wrapper::push_from(&chain, BUYER);
    let old = ticket(&chain);
    assert!(Wrapper::push_from(&chain, DOOR)
        .assign(event, DOOR, true)
        .get()
        .is_err());
    assert!(Wrapper::push_from(&chain, OTHER)
        .bind(NFT, old.revision, hash())
        .get()
        .is_err());
    assert!(user
        .nftMoved(NFT, nft::notify::BURNED, BUYER, OTHER)
        .get()
        .is_err());
    host.assign(event, DOOR, true).get()?;
    host.assign(event, OTHER, true).get()?;
    let assignments = "query { desk { ushers { account } } }";
    assert_eq!(ask(&chain, HOST, assignments)["desk"]["ushers"], json!([]));
    assert_eq!(
        ask(&chain, DOOR, assignments)["desk"]["ushers"],
        json!([{ "account": "door" }])
    );
    let roles = format!("query {{ roster(event:{event}) {{ account }} }}");
    let roster = ask(&chain, HOST, &roles);
    assert_eq!(roster["roster"].as_array().unwrap().len(), 2);
    assert_eq!(ask(&chain, DOOR, &roles)["roster"], json!([]));
    let q=format!("query {{ scan(event:{event},id:{NFT}) {{ id eligible }} receipt(event:{event},id:{NFT}) {{ id }} }}");
    assert_eq!(ask(&chain, DOOR, &q)["scan"]["eligible"], json!(true));
    assert!(ask(&chain, BUYER, &q)["scan"].is_null());
    let issued = now(&chain);
    let scan = |usher, id, when, proof| {
        send(
            &chain,
            vec![Wrapper::pack_from(usher).consume(event, NFT, when, id)],
            proof,
        )
    };
    assert!(scan(DOOR, 1, issued, None)
        .error_text()
        .unwrap()
        .contains("invalid entry code"));
    let stale = evidence(&old, issued);
    user.bind(NFT, old.revision, hash()).get()?;
    assert!(scan(DOOR, 2, issued, Some(stale))
        .error_text()
        .unwrap()
        .contains("invalid entry code"));
    let current = ticket(&chain);
    let mut bad = evidence(&current, issued);
    bad.1[73] ^= 1;
    assert!(scan(DOOR, 3, issued, Some(bad)).error_text().is_some());
    host.assign(event, OTHER, false).get()?;
    assert!(ask(&chain, OTHER, &q)["scan"].is_null());
    assert!(scan(OTHER, 4, issued, Some(evidence(&current, issued)))
        .error_text()
        .unwrap()
        .contains("usher not assigned"));
    let expired = now(&chain) - 60;
    assert!(scan(DOOR, 5, expired, Some(evidence(&current, expired)))
        .error_text()
        .unwrap()
        .contains("expired"));
    let issued = now(&chain);
    assert!(scan(DOOR, 6, issued + 1, Some(evidence(&current, issued)))
        .error_text()
        .unwrap()
        .contains("invalid entry code"));
    scan(DOOR, 7, issued, Some(evidence(&current, issued))).ok()?;
    assert!(scan(DOOR, 8, issued, Some(evidence(&current, issued)))
        .error_text()
        .unwrap()
        .contains("already used"));
    assert_eq!(ask(&chain, DOOR, &q)["receipt"]["id"], json!(NFT));
    assert!(ask(&chain, OTHER, &q)["receipt"].is_null());
    let receipt = chain
        .open::<_, ReceiptTable>()
        .get_index_pk()
        .get(&NFT)
        .unwrap()
        .data;
    assert_eq!((receipt.scan, receipt.usher), (7, DOOR));
    assert!(ticket(&chain).key.is_empty());
    assert!(nft::Wrapper::push_from(&chain, BUYER)
        .transfer(NFT, SECOND, Memo::default())
        .get()
        .is_err());
    assert_eq!(
        chain
            .open::<_, EventTable>()
            .get_index_pk()
            .get(&event)
            .unwrap()
            .admitted,
        1
    );
    Ok(())
}

#[psibase::test_case(packages("Tokens", "Nft", "Tickets"))]
fn alternative_currencies_share_capacity_and_collisions_are_atomic(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let first = funded(&chain)?;
    let second = currency(&chain)?;
    let host = Wrapper::push_from(&chain, HOST);
    let start = now(&chain) + 90;
    let publish = |prices| {
        host.create(
            "Two quotes".into(),
            "Main stage".into(),
            "UTC".into(),
            start,
            start + 3600,
            start,
            1,
            prices,
            "**All ages**".into(),
        )
        .get()
    };
    let quote = Price {
        token: first,
        amount: 117,
    };
    assert!(publish(vec![quote.clone(), quote.clone()]).is_err());
    tokens::Wrapper::push_from(&chain, HOST)
        .setState(first, 0)
        .get()?;
    assert!(publish(vec![quote.clone()]).is_err());
    tokens::Wrapper::push_from(&chain, HOST)
        .setState(first, 1)
        .get()?;
    let event = publish(vec![
        quote,
        Price {
            token: second,
            amount: 333,
        },
    ])?;
    let order = |id| buy(BUYER, event, id, second, 1, false, 333);
    assert!(send(&chain, order(NFT), None)
        .error_text()
        .unwrap()
        .contains("sales are closed"));
    let body = format!("query {{ brochure(id:{event},revision:1) }}");
    assert_eq!(
        ask(&chain, SECOND, &body)["brochure"],
        json!("**All ages**")
    );
    let old = format!("query {{ brochure(id:{event},revision:2) }}");
    assert!(ask(&chain, SECOND, &old)["brochure"].is_null());
    chain.start_block_after(MicroSeconds::from_ticks(100_000_000));
    nft::Wrapper::push_from(&chain, SECOND)
        .mint(Some(NFT + 1))
        .get()?;
    assert!(send(&chain, order(NFT + 1), None)
        .error_text()
        .unwrap()
        .contains("NFT ID already taken"));
    assert_eq!(balance(&chain, BUYER, second), 10_000);
    assert_eq!(balance(&chain, HOST, second), 10_000);
    send(&chain, order(NFT), None).ok()?;
    assert_eq!(balance(&chain, BUYER, second), 9_667);
    assert_eq!(balance(&chain, HOST, second), 10_333);
    assert!(send(
        &chain,
        buy(SECOND, event, NFT + 2, first, 1, false, 117),
        None
    )
    .error_text()
    .unwrap()
    .contains("sold out"));
    assert_eq!(balance(&chain, SECOND, first), 10_000);
    assert_eq!(balance(&chain, HOST, first), 10_000);
    // Direct transfers outside Tickets can also deliver immediately if
    // the recipient accepts NFTs by default. Neither party retains a key.
    let recipient = nft::Wrapper::push_from(&chain, SECOND);
    recipient.setAutoDebit(Some(true)).get()?;
    nft::Wrapper::push_from(&chain, BUYER)
        .transfer(NFT, SECOND, Memo::default())
        .get()?;
    let changed = ticket(&chain);
    assert_eq!(changed.owner, SECOND);
    assert!(changed.key.is_empty() && changed.context.is_empty());
    assert!(Wrapper::push_from(&chain, BUYER)
        .bind(NFT, changed.revision, hash())
        .get()
        .is_err());
    Wrapper::push_from(&chain, SECOND)
        .bind(NFT, changed.revision, hash())
        .get()?;
    assert_eq!(ticket(&chain).context.len(), 32);
    Ok(())
}

#[path = "audit.rs"]
mod audit;
