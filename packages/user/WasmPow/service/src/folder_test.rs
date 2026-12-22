//! Exercise the Files and AppStore path without installing WasmPow.psi.
//! The verifier belongs to the test chain, while an ordinary account owns
//! and deploys the app. The only initialization is a player's first tick.
use crate::Wrapper;
use psibase::app_folder::{code_account, deploy_actions, AppManifest, CodeState};
use psibase::app_profile::AppProfile;
use psibase::services::{appstore, ipfs};
use psibase::{
    account, Action, Chain, CodeRow, Error, HttpHeader, HttpRequest, PackagedService, Push,
    ServiceWrapper, SignedTransaction, SitePlan, Transaction,
};
use serde_json::Value;
use std::{env, fs, io::BufReader, path::PathBuf};

fn release_files() -> Result<Vec<(String, Vec<u8>)>, Error> {
    // Use the tester's package search path. Reading the archive, unlike a
    // package install, sends no postinstall actions and creates no accounts.
    let local = env::var("CARGO_PSIBASE_PACKAGE_PATH").unwrap_or_default();
    let archive = local
        .split(':')
        .filter(|dir| !dir.is_empty())
        .map(PathBuf::from)
        .chain([PathBuf::from(env::var("PSIBASE_DATADIR")?).join("packages")])
        .find_map(|mut dir| {
            if dir.extension().is_some_and(|ext| ext == "json") {
                dir.pop();
            }
            fs::File::open(dir.join("WasmPow.psi")).ok()
        })
        .expect("WasmPow.psi must be built before the deployment test");
    let mut package = PackagedService::new(BufReader::new(archive))?;
    macro_rules! asset {
        ($path:literal) => {
            (
                concat!("/", $path).to_owned(),
                include_bytes!(concat!("../../", $path)).to_vec(),
            )
        };
    }
    let manifest = AppManifest::parse(include_str!("../../psibase.json"))?;
    let mut files = vec![
        asset!("psibase.json"),
        asset!("profile.json"),
        asset!("terms-of-service.md"),
        asset!("appstore/listing.md"),
        asset!("appstore/img/icon.svg"),
        asset!("appstore/img/banner.svg"),
        asset!("appstore/img/screenshot-1.jpg"),
        asset!("appstore/img/screenshot-2.jpg"),
        asset!("appstore/img/screenshot-3.jpg"),
        (
            "/site/_csp".into(),
            manifest.site.unwrap().content_policy.unwrap().into_bytes(),
        ),
    ];
    for (account, info, code) in package.services() {
        assert!(info.flags.is_empty());
        let name = match *account {
            a if a == Wrapper::SERVICE => "service",
            a if a == account!("wasmpow+1") => "query",
            _ => panic!("unexpected app service {account}"),
        };
        files.push((format!("/server/{name}.wasm"), code));
        let schema = info.schema.as_ref().expect("missing service schema");
        files.push((
            format!("/server/{name}.schema.json"),
            serde_json::to_vec(schema)?,
        ));
    }
    for (app, path, data) in package.data() {
        assert_eq!(*app, Wrapper::SERVICE);
        let name = if path.starts_with("/client/") {
            path
        } else {
            format!("/site{path}")
        };
        files.push((name, data));
    }
    // psitest-rs supports opening files by name but not reading directories.
    // In a release build, exercise the exact bytes assembled by app-folder.mjs,
    // including the compressed plugin. Cargo's tests also run before that build.
    if let Some(dir) = env::var_os("LUCKYBLOCK_APP") {
        for (path, data) in &mut files {
            if path == "/client/client-plugin.wasm" {
                path.push_str(".br");
            }
            *data = fs::read(PathBuf::from(&dir).join(&path[1..]))?;
        }
    }
    Ok(files)
}

fn send(chain: &Chain, actions: Vec<Action>) -> Result<(), Error> {
    let mut tx = Transaction {
        tapos: Default::default(),
        actions,
        claims: vec![],
    };
    chain.fill_tapos(&mut tx, 20);
    chain
        .push(&SignedTransaction {
            transaction: psio::pssz::Nested::new(&tx).unwrap(),
            proofs: vec![],
            subjectiveData: None,
        })
        .ok()?;
    chain.finish_block();
    Ok(())
}

#[psibase::test_case(packages("AppStore", "Ipfs", "SetCode", "Tokens", "VerifyWasm"))]
fn luckyblock_deploys_and_lists_without_a_privileged_service(chain: Chain) -> Result<(), Error> {
    let app = Wrapper::SERVICE;
    let alice = account!("alice");
    chain.new_account(app)?;
    chain.new_account(alice)?;
    // Match the host's live authority checks for the shared verifier.
    let accounts: Value = chain.graphql(
        account!("accounts"),
        r#"{ computation: getAccount(accountName: "verify-wsm") { authService } }"#,
    )?;
    let delegates: Value = chain.graphql(
        account!("auth-delg"),
        r#"{ computation: owner(account: "verify-wsm") { owner } }"#,
    )?;
    assert_eq!(
        accounts["data"]["computation"]["authService"], "auth-delg",
        "{accounts}"
    );
    assert_eq!(
        delegates["data"]["computation"]["owner"], "root",
        "{delegates}"
    );
    let files = release_files()?;
    let file = |path: &str| &files.iter().find(|(name, _)| name == path).unwrap().1;
    let manifest = AppManifest::parse(std::str::from_utf8(file("/psibase.json"))?)?;
    let profile = AppProfile::parse(std::str::from_utf8(file("/profile.json"))?)?;
    manifest.check_folder(app, &files)?;
    assert!(manifest.dependencies.contains_key("verify-wsm"));
    let code: Vec<_> = manifest
        .code_files()
        .into_iter()
        .map(|(sub, name)| CodeState {
            sub,
            hash: psibase::files_format::sha256(file(&format!("/{name}"))),
            name,
            runs: None,
        })
        .collect();
    assert_eq!(code.iter().map(|row| row.sub).collect::<Vec<_>>(), [0, 1]);

    // The same upload tiers, code consent, +1 creation and routing as the CLI.
    let plan = SitePlan::with_tiers(app, files, |path| manifest.code.contains_key(&path[1..]))?;
    let empty = Default::default();
    for action in plan.chunk_actions(app, &empty) {
        send(&chain, vec![action])?;
    }
    let mut actions = plan.structure_actions(app, &empty);
    actions.push(ipfs::Wrapper::pack_from(app).setPath("/lucky".into(), plan.id.to_string()));
    send(&chain, actions)?;
    send(&chain, deploy_actions(app, "/lucky", &manifest, &code))?;

    appstore::Wrapper::push_from(&chain, app)
        .list(
            "/site".into(),
            profile.name,
            profile.summary,
            profile.category,
        )
        .get()?;
    chain.finish_block();
    let store: Value = chain.graphql(
        appstore::SERVICE,
        r#"{ app(account: "wasmpow") { card { name category icon banner } shots about terms } }"#,
    )?;
    let listing = &store["data"]["app"];
    assert_eq!(
        listing["card"],
        serde_json::json!({"name":"LuckyBlock","category":"games","icon":true,"banner":true}),
        "{store}"
    );
    assert_eq!(listing["shots"], serde_json::json!([1, 2, 3]));
    assert_eq!(listing["about"], include_str!("../../appstore/listing.md"));
    assert_eq!(listing["terms"], include_str!("../../terms-of-service.md"));

    let page = chain.get(app, "/")?;
    assert_eq!(page.status, 200);
    assert!(String::from_utf8(page.body)?.contains("LuckyBlock"));
    for path in ["/pow.wasm", "/client/client-plugin.wasm"] {
        let reply = chain.http(&HttpRequest {
            host: format!("{app}.psibase.io"),
            method: "GET".into(),
            target: path.into(),
            contentType: String::new(),
            body: Vec::new().into(),
            headers: vec![HttpHeader::new("Accept-Encoding", "br")],
        })?;
        assert_eq!(reply.status, 200, "{path}");
        let bytes = if reply
            .headers
            .iter()
            .any(|h| h.matches("Content-Encoding") && h.value == "br")
        {
            psibase::files_format::compress::decompress(&reply.body, 4 << 20).unwrap()
        } else {
            reply.body
        };
        assert!(bytes.starts_with(b"\0asm"), "{path}");
    }
    let work = r#"{ challenge(owner: "alice") { active ticket targetSharesPerBlock } }"#;
    let initial: Value = chain.graphql(app, work)?;
    assert_eq!(
        initial["data"],
        serde_json::json!({"challenge": null}),
        "{initial}"
    );
    Wrapper::push_from(&chain, alice).tick().get()?;
    chain.finish_block();
    let ready: Value = chain.graphql(app, work)?;
    let ticket = &ready["data"]["challenge"];
    assert_eq!(ticket["active"], true, "{ready}");
    assert_eq!(ticket["targetSharesPerBlock"], 100);
    assert_eq!(ticket["ticket"].as_str().unwrap().len(), 98);
    // Exercise the Files-installed service against the network verifier.
    let work = || {
        Wrapper::push_from(&chain, alice)
            .challenge(alice)
            .get()
            .unwrap()
            .unwrap()
    };
    let challenge = work();
    let (nonces, weight, _, best) = super::tests::mine(&challenge.claimData, 1);
    super::tests::submit(
        &chain,
        alice,
        &challenge.claimData,
        &nonces,
        weight,
        best,
        best.0,
        1,
    )
    .ok()?;
    assert_eq!(work().ownerSequence, challenge.ownerSequence + 1);
    for expected in code {
        let key = psibase::code_key(code_account(app, expected.sub));
        let row = chain.kv_get::<CodeRow, _>(CodeRow::DB, &key)?.unwrap();
        assert_eq!(row.codeHash, expected.hash);
        assert_eq!(row.flags & (CodeRow::IS_VERIFY | CodeRow::IS_PRIVILEGED), 0);
    }
    Ok(())
}
