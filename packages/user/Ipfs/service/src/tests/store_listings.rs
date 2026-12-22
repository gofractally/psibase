//! On a simulated chain: THE STORE OF A CHAIN NOBODY TOUCHED. Each of the
//! network's apps keeps its store listing in its own package, carried into
//! its site, and is listed by a package's scripts (`appstore.listIfReady`,
//! packages/user/AppStore/STORE.md): by the postboot at a boot, which
//! stores every site after every postinstall; by the postinstall at an
//! install on a running chain, which names the site first and runs no
//! postboot. Nothing lists an app by hand.
//!
//! These are here, beside the install of a site kept in Files
//! (`install.rs`), because that is what a listing waits for; the store is
//! asked through its own query, as a page asks it.

use super::install::{plan_with, send};
use super::*;
use psibase::{
    create_boot_transactions, EssentialServices, PackageRegistry, PackagedService, SchemaMap,
    SignedTransaction, TimePointSec,
};
use std::io::Cursor;

/// What the store lists: each app's account and the name on its card, by
/// account. Asked of the store's own query, by nobody in particular.
pub(super) fn store(chain: &Chain) -> Vec<(String, String)> {
    let answer: serde_json::Value = chain
        .graphql(
            account!("appstore"),
            "query { apps(first: 48) { edges { node { account name } } hasNextPage } }",
        )
        .unwrap();
    assert!(answer.get("errors").is_none(), "{answer}");
    assert_eq!(answer["data"]["apps"]["hasNextPage"], false, "{answer}");
    let mut listed: Vec<(String, String)> = answer["data"]["apps"]["edges"]
        .as_array()
        .unwrap()
        .iter()
        .map(|edge| {
            (
                edge["node"]["account"].as_str().unwrap().to_string(),
                edge["node"]["name"].as_str().unwrap().to_string(),
            )
        })
        .collect();
    listed.sort();
    listed
}

fn cards(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
    let mut cards: Vec<(String, String)> = pairs
        .iter()
        .map(|(account, name)| (account.to_string(), name.to_string()))
        .collect();
    cards.sort();
    cards
}

/// The apps of the production set whose packages carry a listing, each
/// under the name the dock gives it (rust/psibase_client_plugin/apps.txt:
/// `ipfs` is "Files", `tokens` is "Wallet"). `tokens`, `ipfs` and `vserver`
/// are listed by the AppStore package's scripts, sent as
/// those accounts: their packages cannot name the store (STORE.md).
/// Not `profiles`: its pages are kept in `sites`, and the store lists an
/// app with a site in Files.
/// `chat`, `teams`, `mail` and `forum`: the four apps a network made by
/// Create has from its boot (top-level CMakeLists.txt, ProdDefault), each
/// listed by its own package's postboot.
/// `verify-384`: the P-384 key type, listed by a package of its own beside
/// its verify service's (VerifyP384Listing; gofractally/psibase#2554).
/// `activity`: what this browser sent as the person; in every default set
/// that has Home (the Accounts page leads there; gofractally/psibase#3064),
/// listed by its own package's postboot.
const PRODUCTION: [(&str, &str); 17] = [
    ("activity", "Activity"),
    ("appstore", "App Store"),
    ("auth-multi", "Shared accounts"),
    ("chat", "Chat"),
    ("cli", "Terminal"),
    ("config", "Config"),
    ("contacts", "Contacts"),
    ("favor", "Favor"),
    ("forum", "Forum"),
    ("invite", "Invite"),
    ("ipfs", "Files"),
    ("mail", "Mail"),
    ("mining", "Mining"),
    ("teams", "Teams"),
    ("tokens", "Wallet"),
    ("verify-384", "P-384 keys"),
    ("vserver", "Resources"),
];

/// A chain booted with `set` AS A NODE BOOTS ONE: every package's site
/// stored after every postinstall, then the postboot scripts
/// (`create_boot_transactions` with the sites). The chain a test is handed
/// is not booted so: its own set is booted with almost no site, and what a
/// test asks for beyond that set is installed, with no postboot.
///
/// AuthAny is added to the set: the boot here is the test chain's, with no
/// key for its producer, whose account is then on `auth-any`; the
/// production set does not have that package (and a node gives a key).
fn booted(set: &str) -> Chain {
    let chain = Chain::new();
    let essential = EssentialServices::with_key(&None);
    let names = [set.to_string(), "AuthAny".to_string()];
    let mut packages = ready(Chain::test_registry().resolve(&names, false, &essential)).unwrap();
    let (boot, rest) = create_boot_transactions(
        &None,
        &None,
        psibase::tester::PRODUCER_ACCOUNT,
        true,
        TimePointSec::from_ticks(120),
        &mut packages[..],
        &essential,
        4,
    )
    .unwrap();
    let push = |transaction: &SignedTransaction| {
        if let Some(error) = chain.push(transaction).error_text() {
            panic!("a transaction of the boot failed: {error}");
        }
    };
    boot.iter().for_each(push);
    chain.start_block();
    for (_, group, _) in &rest {
        for transaction in group {
            push(transaction);
            chain.start_block();
        }
    }
    chain.start_block();
    chain
}

/// What a future that waits for nothing gives (reading packages from a
/// directory does not wait).
fn ready<T>(future: impl std::future::Future<Output = T>) -> T {
    let mut future = std::pin::pin!(future);
    match future
        .as_mut()
        .poll(&mut std::task::Context::from_waker(std::task::Waker::noop()))
    {
        std::task::Poll::Ready(value) => value,
        std::task::Poll::Pending => panic!("reading the packages waited for something"),
    }
}

// FAULT: a package that names `listIfReady` in its postinstall only. At a
// boot every postinstall runs before any site is stored and answers false,
// so that app is missing here. Also: a package that never lists; a listing
// under a name the dock does not use; a script that stops the boot.
#[test]
fn a_chain_booted_with_the_production_set_has_its_apps_in_the_store() {
    let chain = booted("ProdDefault");
    assert_eq!(store(&chain), cards(&PRODUCTION));
    // (The key type's card has its signer module behind it.)
    the_store_serves_the_p384_signer(&chain);
}

#[test]
fn a_chain_booted_with_the_development_set_has_its_apps_in_the_store() {
    let mut development = PRODUCTION.to_vec();
    development.push(("union-vote", "Union Vote"));
    let chain = booted("DevDefault");
    assert_eq!(store(&chain), cards(&development));
    the_store_serves_the_p384_signer(&chain);
}

/// The signer module the build made for `verify-384` (the file the tools
/// ship).
const P384_SIGNER: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../system/VerifyP384/signer/dist/signer.wasm"
));

/// The store's door answers a visitor the module of the P-384 key type,
/// byte for byte, and its icon. The module only: its vectors are not
/// served, and the listed folder does not have them.
fn the_store_serves_the_p384_signer(chain: &Chain) {
    let store = account!("appstore");
    let signer = chain
        .get_auth(store, "/listing/verify-384/signer", "")
        .unwrap();
    assert_eq!(
        (signer.status, signer.contentType.as_str()),
        (200, "application/wasm")
    );
    assert!(
        &signer.body[..] == P384_SIGNER,
        "the module served ({} bytes) is not the module built ({} bytes)",
        signer.body.len(),
        P384_SIGNER.len()
    );
    let vectors = chain
        .get_auth(store, "/listing/verify-384/signer-vectors", "")
        .unwrap();
    assert_eq!(vectors.status, 404);
    let folder: serde_json::Value = chain
        .graphql(
            account!("ipfs"),
            r#"query { folder(account: "verify-384", path: "/site") { entries { name } } }"#,
        )
        .unwrap();
    let names: Vec<&str> = folder["data"]["folder"]["entries"]
        .as_array()
        .unwrap_or_else(|| panic!("verify-384 has no folder `site`: {folder}"))
        .iter()
        .map(|entry| entry["name"].as_str().unwrap())
        .collect();
    assert!(names.contains(&"signer.wasm"), "{names:?}");
    assert!(
        !names.iter().any(|name| name.contains("vectors")),
        "the listing folder of verify-384 has the vectors: {names:?}"
    );
    let icon = chain
        .get_auth(store, "/listing/verify-384/icon", "")
        .unwrap();
    assert_eq!(
        (icon.status, icon.contentType.as_str()),
        (200, "image/svg+xml")
    );
}

/// THE P-384 KEY TYPE'S PACKAGE (VerifyP384Listing) INSTALLED ON A RUNNING
/// CHAIN that has the verifier and the store (at a boot: the two tests of
/// the sets, above, where the package's postboot lists it):
/// listed by the package's postinstall, with the actions `psibase install`
/// sends.
#[psibase::test_case(packages("AppStore", "Packages", "SetCode", "AuthDelegate", "VerifyP384"))]
fn the_p384_listing_installed_on_a_running_chain_is_listed_with_its_signer(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    assert_eq!(store(&chain), cards(&[]));
    assert_eq!(
        chain
            .get_auth(account!("appstore"), "/listing/verify-384/signer", "")?
            .status,
        404
    );
    let mut listing = package_file("VerifyP384Listing");
    let mut schemas = SchemaMap::new();
    package_file("AppStore").get_all_schemas(&mut schemas);
    let install = plan_with(&chain, &mut listing, None, 1, schemas);
    for actions in install
        .uploads
        .into_iter()
        .chain(install.structure)
        .chain(install.main)
    {
        send(&chain, actions);
    }
    assert_eq!(store(&chain), cards(&[("verify-384", "P-384 keys")]));
    the_store_serves_the_p384_signer(&chain);
    Ok(())
}

/// A package of the build, as its file.
fn package_file(name: &str) -> PackagedService<Cursor<Vec<u8>>> {
    let mut dirs: Vec<String> = std::env::var("CARGO_PSIBASE_PACKAGE_PATH")
        .map(|paths| paths.split(':').map(str::to_string).collect())
        .unwrap_or_default();
    if let Ok(data) = std::env::var("PSIBASE_DATADIR") {
        dirs.push(format!("{data}/packages"));
    }
    for dir in dirs {
        // (The test runner names its packages by their index file.)
        let dir = match dir.rsplit_once('/') {
            Some((parent, file)) if file.ends_with(".json") => parent.to_string(),
            _ => dir,
        };
        if let Ok(bytes) = std::fs::read(format!("{dir}/{name}.psi")) {
            return PackagedService::new(Cursor::new(bytes)).unwrap();
        }
    }
    panic!("{name}.psi is in no package directory");
}

// FAULT: a package that names `listIfReady` in its postboot only. An
// install on a running chain runs no postboot, so the app would be
// installed and never listed. Also: a postinstall that is sent before the
// site is named, where `listIfReady` answers false.
//
// The chain is booted WITHOUT Contacts; the package of the build is then
// installed with the actions `psibase install` sends.
#[psibase::test_case(packages("AppStore", "Packages", "SetCode", "AuthDelegate"))]
fn an_app_installed_on_a_running_chain_is_listed_by_its_postinstall(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    // Nothing is listed: on a test chain the apps of its own set have no
    // site stored, and the store's package was installed with its scripts
    // sent before its site was named (not as `psibase install` does it).
    assert_eq!(store(&chain), cards(&[]));

    let mut contacts = package_file("Contacts");
    // (`psibase install` asks the chain for the schema of a service of
    // another package that a script sends to: here, the store's.)
    let mut schemas = SchemaMap::new();
    package_file("AppStore").get_all_schemas(&mut schemas);
    let install = plan_with(&chain, &mut contacts, None, 1, schemas);
    for actions in install
        .uploads
        .into_iter()
        .chain(install.structure)
        .chain(install.main)
    {
        send(&chain, actions);
    }

    assert_eq!(store(&chain), cards(&[("contacts", "Contacts")]));
    Ok(())
}
