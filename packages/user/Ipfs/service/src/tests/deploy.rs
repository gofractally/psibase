//! On a simulated chain: an app is a folder of its account's files, and
//! deploying it is one transaction (gofractally/psibase#2482; ../../../APP.md).
//!
//! `setcode.authCode` is the account's consent to exactly one `setCode`
//! of exactly that code by anybody, inside the transaction it is given
//! in; the Files action `deploy` reads the folder's code files and calls
//! `setCode` with them, and points the account's `/site` at the folder's
//! site. Code the account already runs is left alone (no consent is
//! needed for it, which is how these tests see that `setCode` was not
//! called). An earlier folder deployed and published again is the roll-back.
//!
//! WHAT IS SERVED IS WHAT THE ACCOUNT'S CODE ENTRY NAMES
//! (gofractally/psibase#3374; `published.rs`): the store's `deploy` sets
//! the code and the path and publishes nothing, so a deploy is sent here
//! as a tool sends it, with the account's own `setcode.setEntry` and
//! `followEntry` after it in the same transaction (`released`).
//!
//! EVERY CHANGE OF AN ACCOUNT'S CODE AND OF ITS SITE IS A MERKLE EVENT
//! (`setcode`'s `CodeSet`, this service's `SiteSet`), keyed by the
//! account, and a UI event; what did not change emits nothing. A site
//! changes where a folder is published, not where a path is changed
//! (`site_changed.rs`).

use super::*;
use crate::CodeFile;
use psibase::services::{accounts, http_server, setcode};
use psibase::{Action, CodeRow, SignedTransaction, Subaccount, Transaction};
use std::io::Read;

const HOST: &str = "psibase.io";
/// The app's account. It is the name the test service was compiled for:
/// a service reads and writes its tables under the name in its code, so
/// code built for one account does not run as another (the database
/// refuses it another service's rows). Its query service, `site-app+1`,
/// runs the same code: a sub-account may read its primary's rows.
const APP: &str = "site-app";

/// A real service to deploy: the test app with a server of its own
/// (`test-site/app`: `/api` is its own answer, everything else the folder
/// `site` of the files of the app the request names), from its package.
fn app_wasm() -> Vec<u8> {
    let mut dirs: Vec<String> = std::env::var("CARGO_PSIBASE_PACKAGE_PATH")
        .map(|paths| paths.split(':').map(str::to_string).collect())
        .unwrap_or_default();
    if let Ok(data) = std::env::var("PSIBASE_DATADIR") {
        dirs.push(format!("{data}/packages"));
    }
    for dir in dirs {
        let dir = match dir.rsplit_once('/') {
            Some((parent, name)) if name.ends_with(".json") => parent.to_string(),
            _ => dir,
        };
        let Ok(file) = std::fs::File::open(format!("{dir}/IpfsSiteTest.psi")) else {
            continue;
        };
        let mut archive = zip::ZipArchive::new(std::io::BufReader::new(file)).unwrap();
        let mut wasm = Vec::new();
        archive
            .by_name("service/site-app.wasm")
            .unwrap()
            .read_to_end(&mut wasm)
            .unwrap();
        return wasm;
    }
    panic!("IpfsSiteTest.psi is in no package directory");
}

/// The same module with one more custom section of `mark` and `pad`
/// bytes: other code (another hash) that does the same.
fn build(wasm: &[u8], mark: &[u8], pad: usize) -> Vec<u8> {
    let name = b"build";
    let mut size = 1 + name.len() + mark.len() + pad;
    let mut out = wasm.to_vec();
    out.push(0);
    loop {
        let byte = (size & 0x7f) as u8;
        size >>= 7;
        out.push(if size == 0 { byte } else { byte | 0x80 });
        if size == 0 {
            break;
        }
    }
    out.push(name.len() as u8);
    out.extend_from_slice(name);
    out.extend_from_slice(mark);
    out.extend(std::iter::repeat(0x2a).take(pad));
    out
}

/// The module as an upload carries it: the size it states (its own length)
/// and the code, a stream that holds it not compressed. This is what Files'
/// `deploy` sends of a folder's code file, and what these tests send directly.
fn code_form(module: &[u8]) -> (u32, Vec<u8>) {
    (module.len() as u32, psibase::code_not_compressed(module))
}

/// The hash of the code of `module` in that form: the SHA-256 of the
/// stream, which is what a consent names and what the account's row holds.
fn code_hash(module: &[u8]) -> [u8; 32] {
    core::sha256(&code_form(module).1)
}

fn code_of(chain: &Chain, account: AccountNumber) -> Option<[u8; 32]> {
    chain
        .kv_get::<CodeRow, _>(CodeRow::DB, &psibase::code_key(account))
        .unwrap()
        .filter(|row| row.codeHash != [0u8; 32])
        .map(|row| row.codeHash.into())
}

/// One transaction of these actions. The error it failed with, if it did.
fn transact(chain: &Chain, actions: Vec<Action>) -> Option<String> {
    let mut trx = Transaction {
        tapos: Default::default(),
        actions,
        claims: vec![],
    };
    chain.fill_tapos(&mut trx, 2);
    chain
        .push(&SignedTransaction {
            transaction: psio::pssz::Nested::new(&trx).unwrap(),
            proofs: Default::default(),
            subjectiveData: None,
        })
        .error_text()
}

fn sent(chain: &Chain, actions: Vec<Action>) {
    if let Some(error) = transact(chain, actions) {
        panic!("the transaction failed: {error}");
    }
    chain.finish_block();
}

/// Stores the files of an app folder as an uploader does, each in its
/// tier, and puts the folder at `path` of `who`'s files. Its id.
fn upload(chain: &Chain, who: AccountNumber, path: &str, files: &[(&str, &[u8], u8)]) -> Cid {
    let mut list = Vec::new();
    for (name, bytes, tier) in files {
        let cid = store_in(chain, who, bytes, *tier);
        let chunks: Vec<([u8; 32], u32)> = if bytes.is_empty() {
            vec![(core::sha256(&[]), 0)]
        } else {
            bytes
                .chunks(CHUNK)
                .map(|c| (core::sha256(c), c.len() as u32))
                .collect()
        };
        list.push((name.to_string(), cid, core::file_link(&chunks).1));
    }
    let id = put_specs(chain, who, &core::build_folders(&list, &[]).unwrap());
    Wrapper::push_from(chain, who)
        .setPath(path.into(), id.to_string())
        .get()
        .unwrap();
    chain.finish_block();
    id
}

/// An app folder as `psibase files upload` stores one: the code where a
/// transaction can read it, the pages where none can.
fn release(
    chain: &Chain,
    who: AccountNumber,
    path: &str,
    service: &[u8],
    query: &[u8],
    page: &str,
) -> Cid {
    upload(
        chain,
        who,
        path,
        &[
            ("psibase.json", b"{}", core::REPLICATED),
            ("server/service.wasm", service, core::OBJECTIVE),
            ("server/query.wasm", query, core::OBJECTIVE),
            ("site/index.html", page.as_bytes(), core::REPLICATED),
        ],
    )
}

fn code_files() -> Vec<CodeFile> {
    vec![
        CodeFile {
            sub: 0,
            name: "server/service.wasm".into(),
        },
        CodeFile {
            sub: 1,
            name: "server/query.wasm".into(),
        },
    ]
}

fn auth(who: AccountNumber, account: AccountNumber, code: &[u8]) -> Action {
    setcode::Wrapper::pack_from(who).authCode(account, code_hash(code).into(), 0, 0)
}

fn deploy(who: AccountNumber, folder: &str, site: bool) -> Action {
    Wrapper::pack_from(who).deploy(folder.into(), code_files(), site)
}

/// What a tool sends after the store's `deploy(.., site = true)` of the
/// folder at `folder`, in the same transaction, to PUBLISH that folder:
/// the account's own code entry naming it, and `followEntry`.
fn publish(chain: &Chain, who: AccountNumber, folder: &str) -> Vec<Action> {
    let id = entry_at(chain, who, folder)
        .expect("the folder is in the account's files")
        .cid;
    vec![
        setcode::Wrapper::pack_from(who).setEntry(who, psibase::SITE_KIND, id.digest.into()),
        Wrapper::pack_from(who).followEntry(who),
    ]
}

/// One transaction: `actions` (the consents and the store's `deploy`),
/// and then the folder at `folder` published (`publish`).
fn released(chain: &Chain, who: AccountNumber, folder: &str, mut actions: Vec<Action>) {
    actions.extend(publish(chain, who, folder));
    sent(chain, actions);
}

fn front_page(chain: &Chain, account: &str) -> String {
    let reply = chain
        .http(&HttpRequest {
            host: format!("{account}.{HOST}"),
            method: "GET".into(),
            target: "/".into(),
            contentType: "".into(),
            body: Vec::new().into(),
            headers: Vec::new(),
        })
        .unwrap();
    assert_eq!(reply.status, 200, "{}", body(&reply));
    body(&reply)
}

fn unhex(text: &str) -> Vec<u8> {
    (0..text.len() / 2)
        .map(|i| u8::from_str_radix(&text[2 * i..2 * i + 2], 16).unwrap())
        .collect()
}

/// The values of the merkle events `emitter` emitted under the key of
/// `account` (its 8 bytes, little-endian), oldest first, as the merkle
/// service gives them to anyone: each begins with the account (8 bytes).
/// What follows the account in each.
fn proven(chain: &Chain, emitter: &str, account: AccountNumber) -> Vec<Vec<u8>> {
    let key = core::hex(&account.value.to_le_bytes());
    let names: serde_json::Value = chain
        .graphql(
            account!("merkle"),
            &format!(
                "query {{ events(emitter: \"{emitter}\", key: \"{key}\") {{ block event }} }}"
            ),
        )
        .unwrap();
    let mut out = Vec::new();
    for name in names["data"]["events"].as_array().unwrap() {
        let (block, event) = (
            name["block"].as_u64().unwrap(),
            name["event"].as_u64().unwrap(),
        );
        let all: serde_json::Value = chain
            .graphql(
                account!("merkle"),
                &format!("query {{ blockEvents(block: {block}) {{ event emitter key value }} }}"),
            )
            .unwrap();
        let seen = all["data"]["blockEvents"]
            .as_array()
            .unwrap()
            .iter()
            .find(|seen| seen["event"].as_u64() == Some(event))
            .expect("the event is in its block");
        assert_eq!(
            (
                seen["emitter"].as_str().unwrap(),
                seen["key"].as_str().unwrap()
            ),
            (emitter, key.as_str())
        );
        let value = unhex(seen["value"].as_str().unwrap());
        assert_eq!(
            value[..8],
            account.value.to_le_bytes(),
            "the value names the account too"
        );
        out.push(value[8..].to_vec());
    }
    out
}

/// What was proven of an account's code, oldest first: each `CodeSet` is
/// 42 bytes, the account, the hash, the VM type and the version. The
/// hash, the type and the version.
fn code_set_events(chain: &Chain, account: AccountNumber) -> Vec<([u8; 32], u8, u8)> {
    proven(chain, "setcode", account)
        .into_iter()
        .map(|rest| {
            assert_eq!(
                rest.len(),
                34,
                "the account, the hash, the VM type, the version"
            );
            (rest[..32].try_into().unwrap(), rest[32], rest[33])
        })
        .collect()
}

/// The code hashes proven for an account, oldest first.
fn code_events(chain: &Chain, account: AccountNumber) -> Vec<[u8; 32]> {
    code_set_events(chain, account)
        .into_iter()
        .map(|(hash, _, _)| hash)
        .collect()
}

/// The site folders proven for an account, oldest first: each value is 40
/// bytes, the account and the folder.
pub(super) fn site_events(chain: &Chain, account: AccountNumber) -> Vec<[u8; 32]> {
    proven(chain, "ipfs", account)
        .into_iter()
        .map(|rest| {
            rest.as_slice()
                .try_into()
                .expect("the account, then the folder")
        })
        .collect()
}

fn site_now(chain: &Chain, account: AccountNumber) -> [u8; 32] {
    entry_at(chain, account, "/site").unwrap().cid.digest
}

/// The UI events since they were last taken: the changes of code
/// (`setcode`'s, to everybody) as (account, hash), and the changes of a
/// site (this service's, to everybody too) as (account, folder).
fn ui_events(
    chain: &Chain,
) -> (
    Vec<(AccountNumber, [u8; 32])>,
    Vec<(AccountNumber, [u8; 32])>,
) {
    let (mut code, mut site) = (Vec::new(), Vec::new());
    for emitted in chain
        .take_events()
        .into_iter()
        .filter(|e| e.kind == event_wire::Kind::Ui as u32)
    {
        let (audience, body) = event_wire::unpack(&emitted.event).unwrap();
        let (_, index, data) = event_wire::unpack_body(body).unwrap();
        if emitted.service == setcode::SERVICE && index == 0 {
            assert_eq!(audience, event_wire::Audience::Public);
            // (CodeChanged, packed: the account, the hash and the two version bytes are its last 42 bytes.)
            let fixed = &data[data.len() - 42..];
            code.push((
                AccountNumber::new(u64::from_le_bytes(fixed[..8].try_into().unwrap())),
                fixed[8..40].try_into().unwrap(),
            ));
        } else if emitted.service == IPFS && index == crate::UI_SITE_CHANGED {
            let account = AccountNumber::new(u64::from_le_bytes(data[..8].try_into().unwrap()));
            assert_eq!(audience, event_wire::Audience::Public);
            assert_eq!(data.len(), 40);
            site.push((account, data[8..].try_into().unwrap()));
        }
    }
    (code, site)
}

/// The app's account (called alice below: she signs in as it), its query
/// service's account `site-app+1` (hers to make: she is its primary),
/// which answers her address; and bob.
fn app_accounts(chain: &Chain) -> (AccountNumber, AccountNumber, AccountNumber) {
    let (_, bob) = people(chain);
    let alice = account!("site-app");
    chain.new_account(alice).unwrap();
    let query = alice.with_subaccount(Subaccount(1));
    assert_eq!(query.to_string(), "site-app+1");
    accounts::Wrapper::push_from(chain, alice)
        .newAccount(
            query,
            account!("auth-any"),
            accounts::NewAccountMode::RequireNew,
        )
        .get()
        .unwrap();
    http_server::Wrapper::push_from(chain, alice)
        .registerServer(query)
        .get()
        .unwrap();
    chain.finish_block();
    (alice, query, bob)
}

#[psibase::test_case(packages("Ipfs", "SetCode"))]
fn one_transaction_sets_the_code_of_an_account_and_of_its_query_service_from_a_folder_and_switches_its_site(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let (alice, query, _) = app_accounts(&chain);
    let wasm = app_wasm();
    let (service1, query1) = (build(&wasm, b"service 1", 0), build(&wasm, b"query 1", 0));
    release(&chain, alice, "/v1", &service1, &query1, "<p>pages 1</p>");
    assert_eq!(
        (code_of(&chain, alice), code_of(&chain, query)),
        (None, None)
    );

    // The folder is there, and nothing of it is live.
    assert!(entry_at(&chain, alice, "/site").is_none());

    // WITHOUT THE ACCOUNT'S CONSENT the Files service cannot set its code.
    let fault = transact(&chain, vec![deploy(alice, "/v1", true)]).expect("no consent was given");
    assert!(fault.contains("authorised this code"), "{fault}");
    assert_eq!(
        (code_of(&chain, alice), code_of(&chain, query)),
        (None, None)
    );
    assert!(
        entry_at(&chain, alice, "/site").is_none(),
        "a transaction that failed switched nothing"
    );

    // Consent to OTHER code than the folder holds is no consent.
    let fault = transact(
        &chain,
        vec![
            auth(alice, alice, &query1),
            auth(alice, query, &service1),
            deploy(alice, "/v1", true),
        ],
    )
    .expect("the hashes are of the other file");
    assert!(fault.contains("authorised this code"), "{fault}");

    assert_eq!(
        (
            code_events(&chain, alice),
            code_events(&chain, query),
            site_events(&chain, alice)
        ),
        (
            Vec::<[u8; 32]>::new(),
            Vec::<[u8; 32]>::new(),
            Vec::<[u8; 32]>::new()
        ),
        "what failed proved nothing"
    );
    chain.take_events();

    // ONE TRANSACTION: her consent for each code file, and the deploy.
    released(
        &chain,
        alice,
        "/v1",
        vec![
            auth(alice, alice, &service1),
            auth(alice, query, &query1),
            deploy(alice, "/v1", true),
        ],
    );
    // EACH CHANGE IS PROVEN, by the account's key: the hash of each wasm, the id of the site folder.
    assert_eq!(code_events(&chain, alice), vec![code_hash(&service1)]);
    assert_eq!(code_events(&chain, query), vec![code_hash(&query1)]);
    assert_eq!(site_events(&chain, alice), vec![site_now(&chain, alice)]);
    // ... and told to who is looking.
    let (code, site) = ui_events(&chain);
    assert_eq!(
        code,
        vec![(alice, code_hash(&service1)), (query, code_hash(&query1))]
    );
    assert_eq!(site, vec![(alice, site_now(&chain, alice))]);
    assert_eq!(
        code_of(&chain, alice),
        Some(code_hash(&service1)),
        "the account runs the folder's server/service.wasm"
    );
    assert_eq!(
        code_of(&chain, query),
        Some(code_hash(&query1)),
        "its sub-account +1 runs the folder's server/query.wasm"
    );
    assert_eq!(
        entry_at(&chain, alice, "/site").unwrap().cid,
        entry_at(&chain, alice, "/v1").unwrap().cid,
        "/site is the folder itself: the same id under one more name"
    );
    // The code runs and the page is served: alice+1 answers alice's address, from the folder `site` of her files.
    assert_eq!(front_page(&chain, APP), "<p>pages 1</p>");
    every_count_is_exact(&chain, "after a deploy");
    Ok(())
}

#[psibase::test_case(packages("Ipfs", "SetCode"))]
fn a_consent_is_used_up_by_one_set_code_and_is_gone_with_its_transaction(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let (alice, query, _) = app_accounts(&chain);
    let wasm = app_wasm();
    let (service1, service2, query1) = (
        build(&wasm, b"service 1", 0),
        build(&wasm, b"service 2", 0),
        build(&wasm, b"query 1", 0),
    );
    release(&chain, alice, "/v1", &service1, &query1, "<p>pages 1</p>");
    release(&chain, alice, "/v2", &service2, &query1, "<p>pages 2</p>");

    // A consent given in one transaction is not there in the next one, in the same block.
    assert_eq!(
        transact(
            &chain,
            vec![auth(alice, alice, &service1), auth(alice, query, &query1)]
        ),
        None
    );
    let fault = transact(&chain, vec![deploy(alice, "/v1", true)])
        .expect("the consent was another transaction's");
    assert!(fault.contains("authorised this code"), "{fault}");
    chain.finish_block();
    assert_eq!(code_of(&chain, alice), None);

    // Used once: v1's service is set, then v2's, then v1's again. The one consent for v1's code covers one of the two.
    let fault = transact(
        &chain,
        vec![
            auth(alice, alice, &service1),
            auth(alice, query, &query1),
            auth(alice, alice, &service2),
            deploy(alice, "/v1", true),
            deploy(alice, "/v2", true),
            deploy(alice, "/v1", true),
        ],
    )
    .expect("the consent for v1's code was used by the first deploy");
    assert!(fault.contains("authorised this code"), "{fault}");
    assert_eq!(code_of(&chain, alice), None, "the transaction failed whole");

    // Given twice, it is there twice.
    released(
        &chain,
        alice,
        "/v1",
        vec![
            auth(alice, alice, &service1),
            auth(alice, query, &query1),
            auth(alice, alice, &service2),
            auth(alice, alice, &service1),
            deploy(alice, "/v1", true),
            deploy(alice, "/v2", true),
            deploy(alice, "/v1", true),
        ],
    );
    assert_eq!(code_of(&chain, alice), Some(code_hash(&service1)));
    assert_eq!(front_page(&chain, APP), "<p>pages 1</p>");

    // The account itself still sets its own code directly, as before; and nobody else does.
    setcode::Wrapper::push_from(&chain, alice)
        .setCode(
            alice,
            0,
            0,
            service2.len() as u32,
            code_form(&service2).1.into(),
        )
        .get()
        .unwrap();
    assert_eq!(code_of(&chain, alice), Some(code_hash(&service2)));
    Ok(())
}

#[psibase::test_case(packages("Ipfs", "SetCode"))]
fn only_the_primary_account_consents_to_the_code_of_an_account(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let (alice, query, bob) = app_accounts(&chain);
    let wasm = app_wasm();
    let (service1, query1) = (build(&wasm, b"service 1", 0), build(&wasm, b"query 1", 0));
    release(&chain, alice, "/v1", &service1, &query1, "<p>pages 1</p>");

    let not_yours = "only a primary account may authorise code";
    // bob consents for alice, and for alice's sub-account: refused.
    let fault = refused(setcode::Wrapper::push_from(&chain, bob).authCode(
        alice,
        code_hash(&service1).into(),
        0,
        0,
    ));
    assert!(fault.contains(not_yours), "{fault}");
    let fault = refused(setcode::Wrapper::push_from(&chain, bob).authCode(
        query,
        code_hash(&query1).into(),
        0,
        0,
    ));
    assert!(fault.contains(not_yours), "{fault}");
    // alice consents for bob's sub-account, and for bob: refused.
    let fault = refused(setcode::Wrapper::push_from(&chain, alice).authCode(
        bob.with_subaccount(Subaccount(1)),
        code_hash(&query1).into(),
        0,
        0,
    ));
    assert!(fault.contains(not_yours), "{fault}");
    let fault = refused(setcode::Wrapper::push_from(&chain, alice).authCode(
        bob,
        code_hash(&query1).into(),
        0,
        0,
    ));
    assert!(fault.contains(not_yours), "{fault}");
    // A sub-account does not consent for its primary.
    let fault = refused(setcode::Wrapper::push_from(&chain, query).authCode(
        alice,
        code_hash(&service1).into(),
        0,
        0,
    ));
    assert!(fault.contains(not_yours), "{fault}");
    // No code is no code to consent to.
    assert!(refused(setcode::Wrapper::push_from(&chain, alice).authCode(
        alice,
        [0u8; 32].into(),
        0,
        0
    ))
    .contains("names the hash"));

    // bob's own consent does not let alice's folder be deployed onto alice by bob's transaction either:
    // deploy works on the SENDER's files and accounts.
    let fault = transact(
        &chain,
        vec![
            auth(alice, alice, &service1),
            auth(alice, query, &query1),
            deploy(bob, "/v1", true),
        ],
    )
    .expect("bob has no such folder");
    assert!(
        fault.contains("there is no folder /v1 in the files of bob"),
        "{fault}"
    );
    assert_eq!(
        (
            code_of(&chain, alice),
            code_of(&chain, query),
            code_of(&chain, bob)
        ),
        (None, None, None)
    );

    // The primary's consent covers its sub-account; the sub-account's own is refused.
    let fault = transact(
        &chain,
        vec![
            auth(alice, alice, &service1),
            auth(query, query, &query1),
            deploy(alice, "/v1", true),
        ],
    )
    .expect("a sub-account consents to no code");
    assert!(fault.contains(not_yours), "{fault}");
    assert_eq!(
        (code_of(&chain, alice), code_of(&chain, query)),
        (None, None)
    );
    sent(
        &chain,
        vec![
            auth(alice, alice, &service1),
            auth(alice, query, &query1),
            deploy(alice, "/v1", true),
        ],
    );
    assert_eq!(code_of(&chain, query), Some(code_hash(&query1)));
    Ok(())
}

#[psibase::test_case(packages("Ipfs", "SetCode"))]
fn code_that_did_not_change_is_skipped_a_release_of_pages_sets_no_code_and_an_earlier_folder_is_the_roll_back(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let (alice, query, _) = app_accounts(&chain);
    let wasm = app_wasm();
    let (service1, service3, query1) = (
        build(&wasm, b"service 1", 0),
        build(&wasm, b"service 3", 0),
        build(&wasm, b"query 1", 0),
    );
    release(&chain, alice, "/v1", &service1, &query1, "<p>pages 1</p>");
    released(
        &chain,
        alice,
        "/v1",
        vec![
            auth(alice, alice, &service1),
            auth(alice, query, &query1),
            deploy(alice, "/v1", true),
        ],
    );
    let (code1, query_code) = (code_of(&chain, alice), code_of(&chain, query));
    let (hash1, hash3, query_hash) = (
        code_hash(&service1),
        code_hash(&service3),
        code_hash(&query1),
    );
    let site1 = site_now(&chain, alice);
    ui_events(&chain);

    // THE SAME FOLDER AGAIN, with no consent at all: nothing is set (setCode would have refused), nothing fails.
    let again = Wrapper::push_from(&chain, alice)
        .deploy("/v1".into(), code_files(), true)
        .get()
        .unwrap();
    assert_eq!(again, Vec::<u8>::new(), "no account's code was set");
    chain.finish_block();
    assert_eq!(
        (
            code_events(&chain, alice),
            code_events(&chain, query),
            site_events(&chain, alice)
        ),
        (vec![hash1], vec![query_hash], vec![site1]),
        "what did not change emits nothing"
    );
    assert_eq!(ui_events(&chain), (vec![], vec![]));

    // A RELEASE THAT CHANGES ONLY PAGES: the same code files, another page. No consent is asked for, no code is set.
    release(&chain, alice, "/v2", &service1, &query1, "<p>pages 2</p>");
    assert_eq!(
        front_page(&chain, APP),
        "<p>pages 1</p>",
        "uploading a release changes nothing that is live"
    );
    let set = Wrapper::push_from(&chain, alice)
        .deploy("/v2".into(), code_files(), true)
        .get()
        .unwrap();
    assert_eq!(set, Vec::<u8>::new());
    chain.finish_block();
    assert_eq!(
        front_page(&chain, APP),
        "<p>pages 1</p>",
        "the store's deploy sets the code and the path: what is published is what the account's entry names"
    );
    publish_site(&chain, alice);
    chain.finish_block();
    assert_eq!(front_page(&chain, APP), "<p>pages 2</p>");
    assert_eq!(
        (code_of(&chain, alice), code_of(&chain, query)),
        (code1, query_code)
    );
    // The site's event only: its new folder. No code event.
    let site2 = site_now(&chain, alice);
    assert_ne!(site2, site1);
    assert_eq!(
        (
            code_events(&chain, alice),
            code_events(&chain, query),
            site_events(&chain, alice)
        ),
        (vec![hash1], vec![query_hash], vec![site1, site2])
    );
    assert_eq!(ui_events(&chain), (vec![], vec![(alice, site2)]));

    // A RELEASE THAT CHANGES THE SERVICE: consent for that one file; the query service is not touched.
    release(&chain, alice, "/v3", &service3, &query1, "<p>pages 3</p>");
    let fault = transact(&chain, vec![deploy(alice, "/v3", true)]).expect("the service changed");
    assert!(fault.contains("authorised this code"), "{fault}");
    assert_eq!(
        front_page(&chain, APP),
        "<p>pages 2</p>",
        "pages and code change together or not at all"
    );
    let trace = setcode::Wrapper::push_from(&chain, alice).authCode(
        alice,
        code_hash(&service3).into(),
        0,
        0,
    );
    assert!(trace.trace.error_text().is_none());
    released(
        &chain,
        alice,
        "/v3",
        vec![auth(alice, alice, &service3), deploy(alice, "/v3", true)],
    );
    assert_eq!(
        (code_of(&chain, alice), code_of(&chain, query)),
        (Some(code_hash(&service3)), query_code)
    );
    assert_eq!(front_page(&chain, APP), "<p>pages 3</p>");
    let site3 = site_now(&chain, alice);
    assert_eq!(
        (
            code_events(&chain, alice),
            code_events(&chain, query),
            site_events(&chain, alice)
        ),
        (
            vec![hash1, hash3],
            vec![query_hash],
            vec![site1, site2, site3]
        )
    );
    assert_eq!(
        ui_events(&chain),
        (vec![(alice, hash3)], vec![(alice, site3)])
    );

    // Code only: no site is named, and `/site` stays.
    sent(
        &chain,
        vec![auth(alice, alice, &service1), deploy(alice, "/v1", false)],
    );
    assert_eq!(code_of(&chain, alice), code1);
    assert_eq!(front_page(&chain, APP), "<p>pages 3</p>");
    sent(
        &chain,
        vec![auth(alice, alice, &service3), deploy(alice, "/v3", false)],
    );

    // THE ROLL-BACK: the first folder is still in her files under its name. Deploying it again puts back its code and its pages.
    released(
        &chain,
        alice,
        "/v1",
        vec![auth(alice, alice, &service1), deploy(alice, "/v1", true)],
    );
    assert_eq!(
        (code_of(&chain, alice), code_of(&chain, query)),
        (code1, query_code)
    );
    assert_eq!(front_page(&chain, APP), "<p>pages 1</p>");
    assert_eq!(
        entry_at(&chain, alice, "/site").unwrap().cid,
        entry_at(&chain, alice, "/v1").unwrap().cid
    );
    // The roll-back is proven as any change is: the latest event of each key is what is live.
    assert_eq!(
        code_events(&chain, alice),
        vec![hash1, hash3, hash1, hash3, hash1]
    );
    assert_eq!(code_events(&chain, query), vec![query_hash]);
    assert_eq!(site_events(&chain, alice), vec![site1, site2, site3, site1]);
    let (code, site) = ui_events(&chain);
    assert_eq!(
        (code.last(), site.last()),
        (Some(&(alice, hash1)), Some(&(alice, site1)))
    );
    // Every release is still there.
    for path in ["/v1", "/v2", "/v3"] {
        assert!(entry_at(&chain, alice, path).is_some(), "{path}");
    }
    every_count_is_exact(&chain, "after three releases and a roll-back");
    everything_named_is_whole(&chain, "after three releases and a roll-back");
    Ok(())
}

#[psibase::test_case(packages("Ipfs", "SetCode"))]
fn a_code_file_a_transaction_cannot_read_is_refused_in_words_and_what_deploy_is_given_is_held_to_the_folder(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let (alice, query, _) = app_accounts(&chain);
    let wasm = app_wasm();
    let (service1, query1) = (build(&wasm, b"service 1", 0), build(&wasm, b"query 1", 0));

    // The service's file was uploaded as pages are: where every node has it and no transaction reads it.
    upload(
        &chain,
        alice,
        "/v1",
        &[
            ("psibase.json", b"{}", core::REPLICATED),
            ("server/service.wasm", &service1, core::REPLICATED),
            ("server/query.wasm", &query1, core::OBJECTIVE),
            ("site/index.html", b"<p>pages 1</p>", core::REPLICATED),
            ("server/notes.txt", b"", core::OBJECTIVE),
        ],
    );
    let consents = || vec![auth(alice, alice, &service1), auth(alice, query, &query1)];
    let mut actions = consents();
    actions.push(deploy(alice, "/v1", true));
    let fault = transact(&chain, actions).expect("the service's bytes cannot be read");
    assert!(
        fault.contains(
            "the code file server/service.wasm is stored where no transaction can read it"
        ) && fault.contains("objective tier"),
        "{fault}"
    );
    assert_eq!(
        (code_of(&chain, alice), code_of(&chain, query)),
        (None, None),
        "nothing of the deploy happened, the query service's code neither"
    );

    let refuse = |code: Vec<CodeFile>, site: bool, folder: &str| {
        let mut actions = consents();
        actions.push(Wrapper::pack_from(alice).deploy(folder.into(), code, site));
        transact(&chain, actions).expect("refused")
    };
    let file = |sub: u8, name: &str| CodeFile {
        sub,
        name: name.into(),
    };
    assert!(refuse(vec![file(1, "server/query.wasm")], true, "/v9")
        .contains("there is no folder /v9 in the files of site-app"));
    assert!(refuse(vec![file(1, "server/nope.wasm")], true, "/v1")
        .contains("there is no file server/nope.wasm in the folder /v1"));
    assert!(refuse(vec![file(1, "query.wasm")], true, "/v1")
        .contains("there is no file query.wasm in the folder /v1"));
    assert!(
        refuse(vec![file(1, "site")], true, "/v1").contains("site is a folder, not a code file")
    );
    assert!(refuse(vec![file(1, "server/notes.txt")], true, "/v1")
        .contains("the code file server/notes.txt is empty"));
    assert!(refuse(
        vec![file(1, "server/query.wasm"), file(1, "server/query.wasm")],
        true,
        "/v1"
    )
    .contains("an account is given one code file"));
    // The app's folder is a folder of the files with a name of its own: not the whole of them, and not /site itself.
    assert!(refuse(vec![], true, "/").contains("not the whole of them"));
    assert_eq!(code_of(&chain, query), None);
    assert!(entry_at(&chain, alice, "/site").is_none());

    // WHAT THE UPLOADER DOES: puts the file's chunks again, as objective. The file's id, and so the folder's, is the same.
    let before = entry_at(&chain, alice, "/v1").unwrap().cid;
    Wrapper::push_from(&chain, alice)
        .putChunks(
            vec![ChunkIn {
                hash: core::sha256(&service1).into(),
                data: service1.clone(),
            }],
            core::OBJECTIVE,
        )
        .get()
        .unwrap();
    chain.finish_block();
    assert_eq!(entry_at(&chain, alice, "/v1").unwrap().cid, before);
    let mut actions = consents();
    actions.push(deploy(alice, "/v1", true));
    released(&chain, alice, "/v1", actions);
    assert_eq!(
        (code_of(&chain, alice), code_of(&chain, query)),
        (Some(code_hash(&service1)), Some(code_hash(&query1)))
    );
    assert_eq!(front_page(&chain, APP), "<p>pages 1</p>");
    every_count_is_exact(&chain, "after the chunk was put again");
    Ok(())
}

fn fetch(chain: &Chain, account: &str, target: &str) -> HttpReply {
    chain
        .http(&HttpRequest {
            host: format!("{account}.{HOST}"),
            method: "GET".into(),
            target: target.into(),
            contentType: "".into(),
            body: Vec::new().into(),
            headers: vec![HttpHeader::new("Accept-Encoding", "gzip, br")],
        })
        .unwrap()
}

#[psibase::test_case(packages("Ipfs", "SetCode"))]
fn the_whole_app_folder_is_the_site_pages_are_under_site_and_no_page_answers_for_another_part(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let (alice, query, bob) = app_accounts(&chain);
    let wasm = app_wasm();
    let (service1, query1) = (build(&wasm, b"service 1", 0), build(&wasm, b"query 1", 0));
    let stored_plugin =
        core::compress::compress(b"the client plugin, as compiled", core::compress::BEST);
    let files: Vec<(&str, &[u8], u8)> = vec![
        (
            "psibase.json",
            b"{\"account\":\"site-app\"}",
            core::REPLICATED,
        ),
        ("profile.json", b"{\"name\":\"Site app\"}", core::REPLICATED),
        ("appstore/listing.md", b"# Site app", core::REPLICATED),
        ("terms-of-service.md", b"# Terms", core::REPLICATED),
        ("site/terms-of-service.md", b"a page", core::REPLICATED),
        ("server/service.wasm", &service1, core::OBJECTIVE),
        ("server/service.schema.json", b"{}", core::REPLICATED),
        ("server/query.wasm", &query1, core::OBJECTIVE),
        ("server/nodelocal.wasm", b"\0asm node", core::REPLICATED),
        // (Stored compressed: the uploader names it `.br`, and it is asked for without.)
        (
            "client/client-plugin.wasm.br",
            &stored_plugin,
            core::REPLICATED,
        ),
        ("cli/cli.wasm", b"\0asm view", core::REPLICATED),
        (
            "notes.txt",
            b"beside the parts: not a part",
            core::REPLICATED,
        ),
        (
            "site/index.html",
            b"<p>the front page</p>",
            core::REPLICATED,
        ),
        ("site/about/index.html", b"<p>about</p>", core::REPLICATED),
        (
            "site/_csp",
            b"default-src 'self';frame-ancestors 'self' home.{{root}};",
            core::REPLICATED,
        ),
        // PAGES THAT TRY TO STAND IN for the other parts.
        ("site/psibase.json", b"a page", core::REPLICATED),
        ("site/profile.json", b"a page", core::REPLICATED),
        (
            "site/client/client-plugin.wasm",
            b"a page",
            core::REPLICATED,
        ),
        ("site/cli/cli.wasm", b"a page", core::REPLICATED),
        ("site/server/service.wasm", b"a page", core::REPLICATED),
        ("site/appstore/listing.md", b"a page", core::REPLICATED),
    ];
    let id = upload(&chain, alice, "/v1", &files);
    released(
        &chain,
        alice,
        "/v1",
        vec![
            auth(alice, alice, &service1),
            auth(alice, query, &query1),
            deploy(alice, "/v1", true),
        ],
    );
    assert_eq!(entry_at(&chain, alice, "/site").unwrap().cid, id);

    let text = |target: &str| {
        let reply = fetch(&chain, APP, target);
        (reply.status, body(&reply))
    };
    // PAGES: under site/.
    assert_eq!(text("/"), (200, "<p>the front page</p>".into()));
    assert_eq!(text("/about/"), (200, "<p>about</p>".into()));
    // THE OTHER PARTS: from their own places in the folder, and never the page of the same name.
    assert_eq!(
        text("/psibase.json"),
        (200, "{\"account\":\"site-app\"}".into())
    );
    assert_eq!(
        text("/profile.json"),
        (200, "{\"name\":\"Site app\"}".into())
    );
    assert_eq!(text("/appstore/listing.md"), (200, "# Site app".into()));
    assert_eq!(text("/terms-of-service.md"), (200, "# Terms".into()));
    assert_eq!(text("/cli/cli.wasm"), (200, "\0asm view".into()));
    assert_eq!(text("/server/nodelocal.wasm"), (200, "\0asm node".into()));
    let code = fetch(&chain, APP, "/server/service.wasm");
    assert_eq!(
        (code.status, core::sha256(&code.body)),
        (200, core::sha256(&service1)),
        "the code the account runs can be fetched, and checked against its hash"
    );
    let plugin = fetch(&chain, APP, "/client/client-plugin.wasm");
    assert_eq!(
        (
            plugin.status,
            header(&plugin, "Content-Encoding").as_str(),
            &plugin.body[..]
        ),
        (200, "br", &stored_plugin[..]),
        "stored compressed, sent as stored"
    );
    // What is at the top and is not a part is not served; what is in a part and is not there is not found (no page is tried).
    assert_eq!(text("/notes.txt").0, 404);
    assert_eq!(text("/server/query.schema.json").0, 404);
    assert_eq!(text("/client/nope.wasm").0, 404);
    // The settings are the pages folder's, are not pages, and hold for every reply of the site.
    assert_eq!(text("/_csp").0, 404);
    for target in [
        "/",
        "/psibase.json",
        "/client/client-plugin.wasm",
        "/server/service.wasm",
    ] {
        let reply = fetch(&chain, APP, target);
        assert_eq!(
            header(&reply, "Content-Security-Policy"),
            "default-src 'self';frame-ancestors 'self' home.psibase.io;",
            "{target}"
        );
        assert_eq!(
            header(&reply, "Psibase-Site-Version"),
            id.to_string(),
            "{target}: the version is the whole folder's id"
        );
    }
    // "NOT THERE" CAN BE READ FROM ANOTHER ORIGIN, as a file that is there can: the supervisor asks for an app's
    // plugin from its own origin, and a 404 it cannot read is a failed fetch, not "it has none".
    let found = fetch(&chain, APP, "/client/client-plugin.wasm");
    for target in ["/cli/nope.wasm", "/client/nope.wasm", "/notes.txt"] {
        let missing = fetch(&chain, APP, target);
        assert_eq!(missing.status, 404, "{target}");
        for name in [
            "Access-Control-Allow-Origin",
            "Access-Control-Allow-Methods",
            "Access-Control-Allow-Headers",
        ] {
            assert_eq!(
                (header(&missing, name), header(&missing, name).is_empty()),
                (header(&found, name), false),
                "{target}: {name}"
            );
        }
    }

    // AN ACCOUNT WITH NO SERVER (bob, pages only): the same rule, by the http service's own.
    let pages = upload(
        &chain,
        bob,
        "/home-1",
        &[
            ("psibase.json", b"{}", core::REPLICATED),
            ("profile.json", b"bob", core::REPLICATED),
            ("site/index.html", b"<p>bob</p>", core::REPLICATED),
            ("site/profile.json", b"a page", core::REPLICATED),
            // (Single-page, and EVERY missing path listed as a route whatever its ending: SITES.md, `_routes`.)
            ("site/_spa", b"", core::REPLICATED),
            ("site/_routes", b"/\n", core::REPLICATED),
        ],
    );
    assert_eq!(
        Wrapper::push_from(&chain, bob)
            .deploy("/home-1".into(), vec![], true)
            .get()
            .unwrap(),
        Vec::<u8>::new()
    );
    publish_site(&chain, bob);
    chain.finish_block();
    assert_eq!(entry_at(&chain, bob, "/site").unwrap().cid, pages);
    let bobs = |target: &str| {
        let reply = fetch(&chain, "bob", target);
        (reply.status, body(&reply))
    };
    assert_eq!(bobs("/"), (200, "<p>bob</p>".into()));
    assert_eq!(bobs("/profile.json"), (200, "bob".into()));
    // A ROUTE THE PAGES LIST (`site/_routes`: every path) is the page, whatever its ending. THE OTHER PARTS STAY
    // THEIR OWN: what is not there in one of them is not found, and no page is tried for it.
    assert_eq!(bobs("/any/page.html"), (200, "<p>bob</p>".into()));
    for target in [
        "/client/nope.wasm",
        "/cli/cli.wasm",
        "/server/service.wasm",
        "/appstore/nope.md",
        "/terms-of-service.md",
    ] {
        assert_eq!(bobs(target).0, 404, "{target}");
    }
    assert_eq!(site_events(&chain, bob), vec![pages.digest]);

    // A FOLDER WITH NO psibase.json is a site as before: what is in it is what is served.
    let plain = put_tree(
        &chain,
        bob,
        &[
            ("index.html", b"<p>plain</p>"),
            ("client/x.txt", b"a page of a plain site"),
            ("site/index.html", b"<p>a folder named site</p>"),
        ],
    );
    Wrapper::push_from(&chain, bob)
        .setPath("/site".into(), plain.to_string())
        .get()?;
    publish_site(&chain, bob);
    chain.finish_block();
    assert_eq!(bobs("/"), (200, "<p>plain</p>".into()));
    assert_eq!(
        bobs("/client/x.txt"),
        (200, "a page of a plain site".into())
    );
    assert_eq!(bobs("/site/"), (200, "<p>a folder named site</p>".into()));
    Ok(())
}

#[psibase::test_case(packages("Ipfs", "SetCode"))]
fn a_code_file_of_more_than_one_chunk_is_read_whole_and_is_skipped_when_it_is_what_runs(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let (alice, query, _) = app_accounts(&chain);
    let wasm = app_wasm();
    // More than one chunk: its id is the id of its tree, not the hash of its bytes.
    let large = build(&wasm, b"large", CHUNK + 4321);
    assert!(large.len() > CHUNK);
    let query1 = build(&wasm, b"query 1", 0);
    release(&chain, alice, "/v1", &large, &query1, "<p>pages 1</p>");
    assert!(!entry_at(&chain, alice, "/v1/server/service.wasm")
        .unwrap()
        .cid
        .is_raw());

    released(
        &chain,
        alice,
        "/v1",
        vec![
            auth(alice, alice, &large),
            auth(alice, query, &query1),
            deploy(alice, "/v1", true),
        ],
    );
    assert_eq!(
        code_of(&chain, alice),
        Some(code_hash(&large)),
        "the code's hash is of the stream that holds the file's bytes, all of them, in order"
    );
    assert_eq!(front_page(&chain, APP), "<p>pages 1</p>");

    // Again, with no consent: it is read and hashed, found to be what runs, and not set.
    let set = Wrapper::push_from(&chain, alice)
        .deploy("/v1".into(), code_files(), true)
        .get()
        .unwrap();
    assert_eq!(set, Vec::<u8>::new());
    Ok(())
}

#[psibase::test_case(packages("Ipfs", "SetCode"))]
fn a_direct_set_code_is_proven_and_told_and_no_path_changes_a_site(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let (alice, _, bob) = app_accounts(&chain);
    let wasm = app_wasm();
    let (one, two) = (build(&wasm, b"one", 0), build(&wasm, b"two", 0));
    chain.take_events();

    // THE ACCOUNT SETS ITS OWN CODE, with no Files and no consent in it: the same event.
    setcode::Wrapper::push_from(&chain, bob)
        .setCode(bob, 0, 0, one.len() as u32, code_form(&one).1.into())
        .get()?;
    chain.finish_block();
    assert_eq!(code_events(&chain, bob), vec![code_hash(&one)]);
    assert_eq!(ui_events(&chain).0, vec![(bob, code_hash(&one))]);
    // The same code again is no change.
    setcode::Wrapper::push_from(&chain, bob)
        .setCode(bob, 0, 0, one.len() as u32, code_form(&one).1.into())
        .get()?;
    chain.finish_block();
    assert_eq!(code_events(&chain, bob), vec![code_hash(&one)]);
    setcode::Wrapper::push_from(&chain, bob)
        .setCode(bob, 0, 0, two.len() as u32, code_form(&two).1.into())
        .get()?;
    // Removed: the empty hash.
    setcode::Wrapper::push_from(&chain, bob)
        .setCode(bob, 0, 0, 0, Vec::new().into())
        .get()?;
    chain.finish_block();
    assert_eq!(
        code_events(&chain, bob),
        vec![code_hash(&one), code_hash(&two), [0u8; 32]]
    );
    assert_eq!(
        code_events(&chain, alice),
        Vec::<[u8; 32]>::new(),
        "an event is under its own account's key"
    );
    ui_events(&chain);

    // NO CHANGE OF A PATH IS A CHANGE OF A SITE (gofractally/psibase#3435):
    // what is served is the folder the account's entry names, where the
    // store holds it as published. So every way the folder `/site` of an
    // account's files becomes another folder proves nothing of a site and
    // tells nothing of one. With setPath, as an account with no app does:
    let none = Vec::<[u8; 32]>::new();
    let first = put_tree(&chain, alice, &[("index.html", b"<p>one</p>")]);
    Wrapper::push_from(&chain, alice)
        .setPath("/site".into(), first.to_string())
        .get()?;
    chain.finish_block();
    assert_eq!(site_events(&chain, alice), none, "setPath of /site");
    assert_eq!(ui_events(&chain).1, vec![], "setPath of /site");
    // A file put INTO it makes it another folder.
    put(&chain, alice, "/site/about.html", b"<p>about</p>");
    chain.finish_block();
    let second = site_now(&chain, alice);
    assert_ne!(second, first.digest);
    assert_eq!(site_events(&chain, alice), none, "a file put into /site");
    // A file put beside it, and a folder made.
    put(&chain, alice, "/notes.txt", b"not the site");
    Wrapper::push_from(&chain, alice)
        .mkdir("/drafts".into())
        .get()?;
    // Moved away, and copied back.
    Wrapper::push_from(&chain, alice)
        .mv("/".into(), "site".into(), "/".into(), "old".into())
        .get()?;
    chain.finish_block();
    assert!(entry_at(&chain, alice, "/site").is_none());
    assert_eq!(site_events(&chain, alice), none, "/site moved away");
    Wrapper::push_from(&chain, alice)
        .cp("/old".into(), "/site".into())
        .get()?;
    chain.finish_block();
    assert_eq!(site_now(&chain, alice), second);
    assert_eq!(site_events(&chain, alice), none, "copied back to /site");
    // Unpinned.
    Wrapper::push_from(&chain, alice)
        .unpin("/site".into())
        .get()?;
    chain.finish_block();
    // The whole files set at once, to a folder that has a `site`.
    let whole = put_tree(
        &chain,
        alice,
        &[
            ("site/index.html", b"<p>whole</p>"),
            ("readme.txt", b"hello"),
        ],
    );
    Wrapper::push_from(&chain, alice)
        .setPath("/".into(), whole.to_string())
        .get()?;
    chain.finish_block();
    let third = site_now(&chain, alice);
    assert_eq!(site_events(&chain, alice), none, "the whole files set");
    assert_eq!(ui_events(&chain).1, vec![], "of all of these together");

    // PUBLISHED: proven and told, once, with the folder that is published.
    publish_site(&chain, alice);
    chain.finish_block();
    assert_eq!(site_events(&chain, alice), vec![third]);
    assert_eq!(ui_events(&chain).1, vec![(alice, third)]);
    assert_eq!(site_events(&chain, bob), none);
    Ok(())
}

/// The merkle events `setcode` emitted of an account's code entry of a
/// kind, oldest first, as the merkle service gives them to anyone: the
/// block each is in, its value, and when its proof expires (seconds). They
/// are asked for under the key of an entry: the account (8 bytes, least
/// significant first) and then the kind, 9 bytes.
fn entry_set_events(chain: &Chain, account: AccountNumber, kind: u8) -> Vec<(u32, Vec<u8>, i64)> {
    let mut key = account.value.to_le_bytes().to_vec();
    key.push(kind);
    assert_eq!(key.len(), 9);
    let key = core::hex(&key);
    let names: serde_json::Value = chain
        .graphql(
            account!("merkle"),
            &format!("query {{ events(emitter: \"setcode\", key: \"{key}\") {{ block event }} }}"),
        )
        .unwrap();
    let mut out = Vec::new();
    for name in names["data"]["events"].as_array().unwrap() {
        let (block, event) = (
            name["block"].as_u64().unwrap(),
            name["event"].as_u64().unwrap(),
        );
        let all: serde_json::Value = chain
            .graphql(
                account!("merkle"),
                &format!(
                    "query {{ blockEvents(block: {block}) {{ event emitter key value expires }} }}"
                ),
            )
            .unwrap();
        let seen = all["data"]["blockEvents"]
            .as_array()
            .unwrap()
            .iter()
            .find(|seen| seen["event"].as_u64() == Some(event))
            .expect("the event is in its block");
        assert_eq!(
            (
                seen["emitter"].as_str().unwrap(),
                seen["key"].as_str().unwrap()
            ),
            ("setcode", key.as_str())
        );
        out.push((
            block as u32,
            unhex(seen["value"].as_str().unwrap()),
            seen["expires"].as_i64().expect("when the proof expires"),
        ));
    }
    out
}

/// A CHANGE OF AN ACCOUNT'S CODE ENTRY IS PROVEN (gofractally/psibase#3374;
/// `setcode`'s merkle event `EntrySet`):
///
/// - under the key of the account and the kind, 9 bytes;
/// - with the account, the kind and the hash as its value, 41 bytes (a
///   removal: the hash of zeros);
/// - kept 30 days from its block's time;
/// - one for each write that changes the account's entries, whoever makes
///   it (the account, or another with its consent);
/// - none for a write that changes nothing;
/// - and for every account, `merkle` and `events` too. (A change of THEIR
///   code is not proven, since the emit runs through both. An entry is
///   nobody's code.)
#[psibase::test_case(packages("Ipfs", "SetCode"))]
fn a_change_of_an_accounts_code_entry_is_proven_under_the_account_and_its_kind(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let (alice, bob) = people(&chain);
    let (h1, h2, zero) = ([0x11u8; 32], [0x22u8; 32], [0u8; 32]);
    let site = psibase::SITE_KIND;
    let value = |account: AccountNumber, kind: u8, hash: [u8; 32]| {
        let mut bytes = account.value.to_le_bytes().to_vec();
        bytes.push(kind);
        bytes.extend_from_slice(&hash);
        assert_eq!(bytes.len(), 41);
        bytes
    };
    let values = |account: AccountNumber, kind: u8| -> Vec<Vec<u8>> {
        entry_set_events(&chain, account, kind)
            .into_iter()
            .map(|(_, value, _)| value)
            .collect()
    };
    let none = Vec::<Vec<u8>>::new();
    assert_eq!(values(alice, site), none);

    // THE FIRST ENTRY: one event, under the account and the kind
    setcode::Wrapper::push_from(&chain, alice)
        .setEntry(alice, site, h1.into())
        .get()?;
    chain.finish_block();
    assert_eq!(values(alice, site), vec![value(alice, site, h1)]);
    // KEPT 30 DAYS from its block's time
    let (block, _, expires) = entry_set_events(&chain, alice, site).remove(0);
    let time = psibase::seconds_of(chain.block_header(block).unwrap().time).ticks();
    assert_eq!(expires, time + 30 * 24 * 60 * 60);

    // NONE FOR A WRITE THAT CHANGES NOTHING: the same hash again, and the
    // removal of an entry the account does not have
    setcode::Wrapper::push_from(&chain, alice)
        .setEntry(alice, site, h1.into())
        .get()?;
    setcode::Wrapper::push_from(&chain, alice)
        .setEntry(alice, 9, zero.into())
        .get()?;
    chain.finish_block();
    assert_eq!(values(alice, site), vec![value(alice, site, h1)]);
    assert_eq!(values(alice, 9), none);

    // ONE FOR EACH CHANGE: the entry changed, an entry of another kind
    // (under that kind's key), the entry removed
    setcode::Wrapper::push_from(&chain, alice)
        .setEntry(alice, site, h2.into())
        .get()?;
    setcode::Wrapper::push_from(&chain, alice)
        .setEntry(alice, 7, h1.into())
        .get()?;
    chain.finish_block();
    setcode::Wrapper::push_from(&chain, alice)
        .setEntry(alice, site, zero.into())
        .get()?;
    chain.finish_block();
    assert_eq!(
        values(alice, site),
        vec![
            value(alice, site, h1),
            value(alice, site, h2),
            value(alice, site, zero)
        ]
    );
    assert_eq!(values(alice, 7), vec![value(alice, 7, h1)]);
    // (an event is under its own account's key)
    assert_eq!(values(bob, site), none);
    assert_eq!(values(bob, 7), none);

    // A WRITE BY ANOTHER, WITH THE ACCOUNT'S CONSENT: the event is of the
    // entry's account
    sent(
        &chain,
        vec![
            setcode::Wrapper::pack_from(bob).authEntry(bob, site, h1.into()),
            setcode::Wrapper::pack_from(alice).setEntry(bob, site, h1.into()),
        ],
    );
    assert_eq!(values(bob, site), vec![value(bob, site, h1)]);
    assert_eq!(values(alice, site).len(), 3);

    // NO KEY OF A CHANGE OF CODE IS ONE OF THESE: under the account alone
    // (8 bytes, the key of a `CodeSet`) none of these writes left an event
    assert_eq!(proven(&chain, "setcode", alice), none);
    assert_eq!(proven(&chain, "setcode", bob), none);

    // NO ACCOUNT IS LEFT OUT
    for service in [account!("merkle"), account!("events")] {
        setcode::Wrapper::push_from(&chain, service)
            .setEntry(service, site, h2.into())
            .get()?;
        chain.finish_block();
        assert_eq!(
            values(service, site),
            vec![value(service, site, h2)],
            "{service}"
        );
    }
    Ok(())
}

/// Which of `setcode`'s UI events tells of a change of an account's code
/// entries (`EntryChanged`): the second, index 1. The service names it by
/// the bit 2 (`ENTRY_CHANGED_EVENT_BIT`); a change of code is index 0.
const UI_ENTRY_CHANGED: u8 = 1;

/// `setcode`'s UI events of a change of an account's code entries since
/// the events were last taken, oldest first, as they were emitted: who may
/// read each, and its data.
fn entry_changed_events(chain: &Chain) -> Vec<(event_wire::Audience, Vec<u8>)> {
    chain
        .take_events()
        .into_iter()
        .filter(|e| e.service == setcode::SERVICE && e.kind == event_wire::Kind::Ui as u32)
        .filter_map(|emitted| {
            let (audience, body) = event_wire::unpack(&emitted.event).unwrap();
            let (_, index, data) = event_wire::unpack_body(body).unwrap();
            (index == UI_ENTRY_CHANGED).then(|| (audience, data.to_vec()))
        })
        .collect()
}

/// THE BYTES THAT TELL OF A CHANGED CODE ENTRY (gofractally/psibase#3446,
/// #3374): the data of `setcode`'s UI event `EntryChanged`, as the service
/// makes it. A page's reader, which is not written in Rust, stands on
/// these bytes. So what is expected is built here by hand from the three
/// values, and not by packing the record.
///
/// The event is `setcode`'s UI event of index 1, and it goes to everybody.
/// Its data is 42 bytes:
///
/// - 1 byte, the number 41: the record's header. The record may gain
///   members, and in front of such a record PSSZ writes how many bytes its
///   fixed part has: the 41 that follow. (The header is one byte while the
///   record can be no longer than 255 bytes, which is PSSZ's rule for it.)
/// - 8 bytes: the account, least significant byte first;
/// - 1 byte: the kind (`psibase::SITE_KIND` for an account's pages);
/// - 32 bytes: the hash (of an account's pages: the digest of the id of
///   the folder that is published).
///
/// One for a write that changes the account's entries; none for a write
/// that leaves them as they are.
#[psibase::test_case(packages("Ipfs", "SetCode"))]
fn a_changed_code_entry_is_told_in_these_bytes_and_a_write_that_changes_nothing_is_not_told(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let (alice, query, _) = app_accounts(&chain);
    let wasm = app_wasm();
    let (service1, query1) = (build(&wasm, b"service 1", 0), build(&wasm, b"query 1", 0));
    release(&chain, alice, "/v1", &service1, &query1, "<p>pages 1</p>");
    assert_eq!(site_entry(&chain, alice), None);
    chain.take_events();

    // A DEPLOY, as a tool sends one: her consent for each code file, the
    // store's deploy, her entry naming the folder, the store's follow.
    released(
        &chain,
        alice,
        "/v1",
        vec![
            auth(alice, alice, &service1),
            auth(alice, query, &query1),
            deploy(alice, "/v1", true),
        ],
    );
    // What it published: the folder, which her entry of the pages' kind names.
    let folder = published(&chain, alice).expect("the deploy published the folder");
    assert_eq!(folder, entry_at(&chain, alice, "/v1").unwrap().cid);
    assert_eq!(site_entry(&chain, alice), Some(folder));

    // THE BYTES, each written out: the header, the account, the kind, the hash.
    let mut bytes = vec![41u8];
    bytes.extend_from_slice(&alice.value.to_le_bytes());
    bytes.push(psibase::SITE_KIND);
    bytes.extend_from_slice(&folder.digest);
    assert_eq!(bytes.len(), 42);
    let told = entry_changed_events(&chain);
    // (What was emitted, printed for whoever writes a reader of it.)
    for (_, data) in &told {
        println!("EntryChanged: {} = {} bytes", core::hex(data), data.len());
    }
    // Told once, to everybody, in exactly these bytes. (The same transaction
    // set the code of two accounts: those events are `setcode`'s too, of
    // index 0, and none of them is taken for this one.)
    assert_eq!(told, vec![(event_wire::Audience::Public, bytes)]);

    // THE SAME DEPLOY AGAIN leaves her entries as they are: nothing is told.
    released(&chain, alice, "/v1", vec![deploy(alice, "/v1", true)]);
    assert_eq!(site_entry(&chain, alice), Some(folder));
    assert_eq!(entry_changed_events(&chain), vec![]);
    Ok(())
}

/// `who`'s consent to `code` for `account`, under that VM type and version.
fn auth_as(
    who: AccountNumber,
    account: AccountNumber,
    code: &[u8],
    vm_type: u8,
    vm_version: u8,
) -> Action {
    setcode::Wrapper::pack_from(who).authCode(account, code_hash(code).into(), vm_type, vm_version)
}

fn set_code(
    who: AccountNumber,
    account: AccountNumber,
    code: &[u8],
    vm_type: u8,
    vm_version: u8,
) -> Action {
    let (size, code) = code_form(code);
    setcode::Wrapper::pack_from(who).setCode(account, vm_type, vm_version, size, code.into())
}

/// A CONSENT IS FOR THE CODE AND FOR WHAT IT RUNS UNDER (gofractally/psibase#2482):
/// the VM type and the execution version, the version as the code row
/// records it (0 is the chain's default, in the consent as in `setCode`).
#[psibase::test_case(packages("Ipfs", "SetCode"))]
fn a_consent_names_the_vm_type_and_version_and_the_event_of_a_change_of_code_carries_them(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let (alice, _, bob) = app_accounts(&chain);
    let wasm = app_wasm();
    let (one, two, three, four) = (
        build(&wasm, b"one", 0),
        build(&wasm, b"two", 0),
        build(&wasm, b"three", 0),
        build(&wasm, b"four", 0),
    );
    let default = setcode::Wrapper::push_from(&chain, alice)
        .defaultVmVersion()
        .get()?;
    assert_eq!(default, 1, "this chain's default execution version");
    let not_this = "with this vmType and vmVersion";

    // BOB SETS ALICE'S CODE WITH HER CONSENT. 0 and 0: both are the default.
    assert_eq!(
        transact(
            &chain,
            vec![
                auth_as(alice, alice, &one, 0, 0),
                set_code(bob, alice, &one, 0, 0)
            ]
        ),
        None
    );
    assert_eq!(code_of(&chain, alice), Some(code_hash(&one)));
    // 0 in the consent and the default by its number in setCode (and the other way round): the same version.
    assert_eq!(
        transact(
            &chain,
            vec![
                auth_as(alice, alice, &two, 0, 0),
                set_code(bob, alice, &two, 0, default)
            ]
        ),
        None
    );
    assert_eq!(
        transact(
            &chain,
            vec![
                auth_as(alice, alice, &three, 0, default),
                set_code(bob, alice, &three, 0, 0)
            ]
        ),
        None
    );
    chain.finish_block();
    // THE EVENT CARRIES THE TYPE AND THE VERSION AS RECORDED: the default's number, not 0.
    assert_eq!(
        code_set_events(&chain, alice),
        vec![
            (code_hash(&one), 0, default),
            (code_hash(&two), 0, default),
            (code_hash(&three), 0, default)
        ]
    );

    // A CONSENT IN ONE TRANSACTION IS NOT THERE IN THE NEXT: bob's setCode alone is refused.
    assert_eq!(
        transact(&chain, vec![auth_as(alice, alice, &four, 0, 0)]),
        None
    );
    let fault = transact(&chain, vec![set_code(bob, alice, &four, 0, 0)])
        .expect("the consent was another transaction's");
    assert!(fault.contains(not_this), "{fault}");
    chain.finish_block();
    let fault = transact(&chain, vec![set_code(bob, alice, &four, 0, 0)])
        .expect("and it is not there in a later block");
    assert!(fault.contains(not_this), "{fault}");

    // A type or version the chain does not have cannot be consented to.
    let fault =
        transact(&chain, vec![auth_as(alice, alice, &four, 1, 0)]).expect("there is one VM type");
    assert!(fault.contains("unsupported type or version"), "{fault}");
    // (One past the highest version `setcode` takes: the bound it checks a
    // version against is `psibase::VM_VERSION_TAIL_CALLS`. The default is
    // not the highest, so the default plus one is a version it takes.)
    let no_such = psibase::VM_VERSION_TAIL_CALLS + 1;
    assert!(default < no_such);
    let fault =
        transact(&chain, vec![auth_as(alice, alice, &four, 0, no_such)]).expect("no such version");
    assert!(fault.contains("unsupported type or version"), "{fault}");
    // And the highest it takes is taken.
    assert_eq!(
        transact(&chain, vec![auth_as(alice, alice, &four, 0, no_such - 1)]),
        None
    );

    // ANOTHER VERSION THAN THE CONSENT NAMES IS REFUSED. The chain's default becomes 0, so 0 and 1 are two versions.
    setcode::Wrapper::push_from(&chain, setcode::SERVICE)
        .setDefaultVmVersion(0)
        .get()?;
    let fault = transact(
        &chain,
        vec![
            auth_as(alice, alice, &four, 0, 0),
            set_code(bob, alice, &four, 0, 1),
        ],
    )
    .expect("the consent is for version 0");
    assert!(fault.contains(not_this), "{fault}");
    let fault = transact(
        &chain,
        vec![
            auth_as(alice, alice, &four, 0, 1),
            set_code(bob, alice, &four, 0, 0),
        ],
    )
    .expect("the consent is for version 1");
    assert!(fault.contains(not_this), "{fault}");
    assert_eq!(
        code_of(&chain, alice),
        Some(code_hash(&three)),
        "nothing was set"
    );
    // The version it names: set, and the event says which.
    assert_eq!(
        transact(
            &chain,
            vec![
                auth_as(alice, alice, &four, 0, 1),
                set_code(bob, alice, &four, 0, 1)
            ]
        ),
        None
    );
    chain.finish_block();
    assert_eq!(
        code_set_events(&chain, alice).last(),
        Some(&(code_hash(&four), 0, 1))
    );
    // The same code under the other version is a change of code: a consent for it, and its own event.
    assert_eq!(
        transact(
            &chain,
            vec![
                auth_as(alice, alice, &four, 0, 0),
                set_code(bob, alice, &four, 0, 0)
            ]
        ),
        None
    );
    chain.finish_block();
    assert_eq!(
        code_set_events(&chain, alice).last(),
        Some(&(code_hash(&four), 0, 0))
    );
    Ok(())
}

// ---- A deployed app and its place in the store ------------------------

/// An app folder with a listing: `release`'s files and a `profile.json`.
fn listed_release(chain: &Chain, who: AccountNumber, path: &str, code: &[u8], page: &str) -> Cid {
    upload(
        chain,
        who,
        path,
        &[
            ("psibase.json", b"{}", core::REPLICATED),
            ("profile.json", b"{\"name\":\"To do\"}", core::REPLICATED),
            ("server/service.wasm", code, core::OBJECTIVE),
            ("server/query.wasm", code, core::OBJECTIVE),
            ("site/index.html", page.as_bytes(), core::REPLICATED),
        ],
    )
}

/// What `psibase files list` sends: the app lists its site, by the words
/// of the folder's `profile.json`.
fn list(who: AccountNumber, name: &str) -> Action {
    psibase::services::appstore::Wrapper::pack_from(who).list(
        "/site".into(),
        name.into(),
        "A list".into(),
        "productivity".into(),
    )
}

// AN APP THAT PEOPLE HAVE MUST NOT LEAVE THE STORE BECAUSE ITS DEVELOPER
// DEPLOYED A NEW RELEASE. The store's row is true only for the site it was
// listed with (packages/user/AppStore/STORE.md): a deploy makes the folder
// the account's site, which is another site, so a deploy BY ITSELF takes a
// listed app out of the store, and out of the docks of the people who
// added it, until `list` is sent. That is what `psibase files deploy`
// sends today. What keeps the app listed is the listing sent IN THE
// DEPLOY'S OWN TRANSACTION, after `ipfs.deploy`: this test holds that the
// chain takes that transaction, and that with it the app is in the store
// before the transaction and after it, under the new release's words.
//
// FAULTS: a `list` in the deploy's transaction refused, or judged against
// the site of before the deploy (it would then list the old site, and the
// app would be out of the store from the next block); the first half of
// the test wrong about the rule, so that the remedy were not needed.
#[psibase::test_case(packages("Ipfs", "SetCode", "AppStore"))]
fn a_listed_app_stays_in_the_store_across_a_deploy_that_carries_its_listing(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    use super::store_listings::store;
    let (alice, query, _) = app_accounts(&chain);
    let wasm = app_wasm();
    let (code1, code2) = (build(&wasm, b"one", 0), build(&wasm, b"two", 0));
    let here = |chain: &Chain| -> Vec<(String, String)> {
        store(chain)
            .into_iter()
            .filter(|(account, _)| account == APP)
            .collect()
    };
    let card = |name: &str| vec![(APP.to_string(), name.to_string())];
    let release_of = |path: &str, code: &[u8]| {
        vec![
            auth(alice, alice, code),
            auth(alice, query, code),
            deploy(alice, path, true),
        ]
    };

    // The first release: deployed, then listed, as two transactions.
    listed_release(&chain, alice, "/rel-1", &code1, "<p>pages 1</p>");
    released(&chain, alice, "/rel-1", release_of("/rel-1", &code1));
    assert_eq!(here(&chain), vec![], "a deploy lists nothing by itself");
    sent(&chain, vec![list(alice, "To do")]);
    assert_eq!(here(&chain), card("To do"));

    // A NEW RELEASE DEPLOYED BY ITSELF: the app is out of the store.
    listed_release(&chain, alice, "/rel-2", &code2, "<p>pages 2</p>");
    released(&chain, alice, "/rel-2", release_of("/rel-2", &code2));
    assert_eq!(front_page(&chain, APP), "<p>pages 2</p>");
    assert_eq!(
        here(&chain),
        vec![],
        "the store's row is for the site of before the deploy"
    );
    sent(&chain, vec![list(alice, "To do")]);
    assert_eq!(here(&chain), card("To do"));

    // THE SAME WITH THE LISTING IN THE DEPLOY'S TRANSACTION: listed before
    // it, listed after it, and under the new release's name.
    listed_release(&chain, alice, "/rel-3", &code1, "<p>pages 3</p>");
    let mut actions = release_of("/rel-3", &code1);
    actions.push(list(alice, "To do 3"));
    assert_eq!(here(&chain), card("To do"));
    released(&chain, alice, "/rel-3", actions);
    assert_eq!(front_page(&chain, APP), "<p>pages 3</p>");
    assert_eq!(here(&chain), card("To do 3"));

    // And the roll-back, a deploy of a folder that is there already,
    // with its listing in the same transaction.
    let mut back = release_of("/rel-2", &code2);
    back.push(list(alice, "To do"));
    released(&chain, alice, "/rel-2", back);
    assert_eq!(front_page(&chain, APP), "<p>pages 2</p>");
    assert_eq!(here(&chain), card("To do"));
    Ok(())
}

/// The UI events of this service since they were last taken, as they were
/// emitted: (index, audience, data).
pub(super) fn own_ui_events(chain: &Chain) -> Vec<(u8, event_wire::Audience, Vec<u8>)> {
    chain
        .take_events()
        .into_iter()
        .filter(|e| e.service == IPFS && e.kind == event_wire::Kind::Ui as u32)
        .map(|emitted| {
            let (audience, body) = event_wire::unpack(&emitted.event).unwrap();
            let (_, index, data) = event_wire::unpack_body(body).unwrap();
            (index, audience, data.to_vec())
        })
        .collect()
}

/// WHO HEARS THAT A SITE CHANGED (gofractally/psibase#2705): everybody,
/// whoever's site it is and whether or not the account made its host
/// public (`http.setPublic`). The event is the one it was: index 1, the
/// account and then the folder, 40 bytes. It is made where the folder is
/// published, and a write under `/site` makes none
/// (gofractally/psibase#3435; `site_changed.rs`).
///
/// WHO HEARS THAT AN ACCOUNT'S FILES CHANGED (index 0): that account and
/// nobody else, also where the account is public and the file is one of
/// its site. That is the fault this is for: the files event told to
/// everybody.
#[psibase::test_case(packages("Ipfs"))]
fn every_change_of_a_site_is_told_to_everybody_and_a_change_of_files_to_the_account_alone(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    use event_wire::Audience;
    // The site folder that holds `index.html` = `<p>one</p>` and nothing
    // else, and the one that has `about.html` = `<p>about</p>` too: a
    // folder's id is of its content, whoever's it is.
    const ONE: &str = "d39309619100cdb68bce767d9bafbb8e04a678c65cbc073461c206a95d335535";
    const TWO: &str = "1320b1a43ae7ca8925ca457e58ffe9ffc1f1d448841a64c3eca31059dfd49d9c";
    let hex = |bytes: &[u8]| bytes.iter().map(|b| format!("{b:02x}")).collect::<String>();
    // The site events among `events`, as (audience, account, folder).
    let sites = |events: &[(u8, Audience, Vec<u8>)]| -> Vec<(Audience, u64, String)> {
        events
            .iter()
            .filter(|(index, ..)| *index == 1)
            .map(|(_, audience, data)| {
                assert_eq!(data.len(), 40, "the account, then the folder");
                (
                    audience.clone(),
                    u64::from_le_bytes(data[..8].try_into().unwrap()),
                    hex(&data[8..]),
                )
            })
            .collect()
    };
    // Each files event is of `who`, eight bytes, and to `who` alone: how many there are.
    let files_are_private = |events: &[(u8, Audience, Vec<u8>)], who: AccountNumber| -> usize {
        let files: Vec<_> = events.iter().filter(|(index, ..)| *index == 0).collect();
        for (_, audience, data) in &files {
            assert_eq!(data[..], who.value.to_le_bytes());
            assert_eq!(
                *audience,
                Audience::of(&[who.value]),
                "an account's files are told to it alone"
            );
        }
        files.len()
    };
    let (alice, bob) = people(&chain);
    // Alice's host answers who is not signed in; bob's does not.
    http_server::Wrapper::push_from(&chain, alice)
        .setPublic(true)
        .get()?;
    assert!(http_server::Wrapper::push(&chain).isPublic(alice).get()?);
    assert!(!http_server::Wrapper::push(&chain).isPublic(bob).get()?);
    chain.finish_block();
    chain.take_events();

    // The same site made and published by each, and the same file put
    // into it and that folder published.
    for who in [alice, bob] {
        let first = put_tree(&chain, who, &[("index.html", b"<p>one</p>")]);
        Wrapper::push_from(&chain, who)
            .setPath("/site".into(), first.to_string())
            .get()?;
        chain.finish_block();
        let events = own_ui_events(&chain);
        assert_eq!(sites(&events), vec![], "a write under /site is no site's");
        publish_site(&chain, who);
        put(&chain, who, "/site/about.html", b"<p>about</p>");
        publish_site(&chain, who);
        chain.finish_block();
        let mut events = events;
        events.extend(own_ui_events(&chain));
        assert_eq!(
            sites(&events),
            vec![
                (Audience::Public, who.value, ONE.to_string()),
                (Audience::Public, who.value, TWO.to_string())
            ],
            "every change of a site is told to everybody, with the data it had"
        );
        assert_eq!(hex(&site_now(&chain, who)), TWO);
        // Both writes were of files, files under `/site`: that event is the account's alone.
        assert_eq!(files_are_private(&events, who), 2);
    }

    // A FILE that is not of the site, of the account whose host is public:
    // told to her alone, and no site event is made.
    put(&chain, alice, "/notes.txt", b"not the site");
    chain.finish_block();
    let events = own_ui_events(&chain);
    assert_eq!(sites(&events), vec![]);
    assert_eq!(files_are_private(&events, alice), 1);
    assert_eq!(events.len(), 1);

    // A site that is taken down is told as any other change of it: the
    // folder is zeros. (The entry removed, the folder out of his files,
    // the follow: `psibase::remove_site_actions`.)
    assert_eq!(
        in_one_transaction(&chain, psibase::remove_site_actions(bob)),
        None
    );
    chain.finish_block();
    let events = own_ui_events(&chain);
    assert_eq!(
        sites(&events),
        vec![(Audience::Public, bob.value, "00".repeat(32))]
    );
    assert_eq!(files_are_private(&events, bob), 1);
    Ok(())
}
