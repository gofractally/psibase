//! WHERE A PLUGIN SAYS THE USER ALLOWED AN ACTION, and where one adds to
//! another app's transaction without saying it (gofractally/psibase#2463).
//!
//! `SharedTransaction::add_allowed` is a plugin's word that the user allowed
//! an action of its service in a transaction another app opened. Both hosts
//! sign that action on the word, unasked. So every line that says it is a
//! line a reviewer must have read: this test holds the list of them, and
//! fails when the tree has one that is not listed (or lists one that is
//! gone). Adding a line here is the review.
//!
//! The second list is every OTHER place a client plugin adds to a
//! transaction it joined (`join_transaction`): those actions carry no word,
//! so a terminal asks about them and a browser refuses them. A new one is
//! flagged here so that whoever adds it says which it is; one that has gone
//! (retired, or moved to `add_allowed` and so to the first list) is not an
//! error.
//!
//! What is read: `packages/{user,system}/*/client-plugin/src/**/*.rs`. Not
//! the test plugin under `rust/clpsi/tests`, which no chain installs.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// (file, function) -> how many times. THE LIST. Each entry says what was
/// consulted before the word is said.
const SAYS_THE_USER_ALLOWED: &[(&str, &str, usize)] = &[
    // The wallet's one helper that makes the call; reached only from the two lines below.
    (
        "packages/user/Tokens/client-plugin/src/plugin.rs",
        "add_allowed",
        1,
    ),
    // 1. `Allowed::Once`: after `erase_if` used up the record of exactly this request, approved by the user on
    //    the wallet's own page. 2. `Allowed::Standing`: after `put_if` counted the payment against a standing
    //    permission of the user's for this app, token and destination.
    (
        "packages/user/Tokens/client-plugin/src/plugin.rs",
        "request_payment",
        2,
    ),
    // `Allowed::Once`: after `erase_if` used up the record of exactly this request (kind `accept`, this asker, this
    // token), approved by the user on the wallet's own page. Nothing is added where the user holds the token
    // already, and a rejected token is refused before anything.
    (
        "packages/user/Tokens/client-plugin/src/plugin.rs",
        "accept_into",
        1,
    ),
    // relay. `Allowed::Once`, said on RELAY'S OWN RULE and no approval of the user's: `needs_no_person` (same
    // file) is consulted first and allows only `register` and `setName`, for any calling app, because they move
    // nothing of the signer's, anyone may send them, the chain checks the proof, and what they cost is bounded
    // (32 KiB handed over; at most 256 signatures a claim). The host has no word of its own for "the owning
    // app's rule allows it": `once` is used until it has.
    (
        "packages/user/Relay/client-plugin/src/lib.rs",
        "register_from",
        1,
    ),
    (
        "packages/user/Relay/client-plugin/src/lib.rs",
        "set_name_from",
        1,
    ),
    // accounts, the front of setcode: `setcode.setCode` for the calling app's transaction. 1. `Allowed::Once`:
    // after `erase_if` used up the record of exactly this request (this app, this account, the SHA-256 of these
    // bytes), approved by the person in accounts' own view. 2. `Allowed::Standing`: after the row of `Trusted`
    // for (account, app) was read, which the person wrote in accounts' own view ("Always trust <app> for
    // this"; the row is the whole permission, no host keeps a record of it). Before either: the account is the signed-in one, the caller
    // is an app's own plugin on that app's own page, and the program parses.
    (
        "packages/system/Accounts/client-plugin/src/lib.rs",
        "add_for_app",
        2,
    ),
    // Files, an app's folder in the user's files (`app_write_into`, `app_remove_from`): `putChunks` and
    // `setAppPath` of the CALLING app's own folder, in the transaction that app's plugin opened.
    // `Allowed::Standing`: after `calling_app` (the caller is an app's own plugin, by the broker's stamp), the
    // path was held inside `apps/<that app>/`, and the user's grant to that app (their own, or the network's
    // default they have not ended) was read from the chain and is there; with none the user is asked in Files'
    // own page and nothing is added. The chain checks the grant and the quota again in `setAppPath`. These are
    // the actions `app_write` and `app_remove` already send unasked under the same grant (`submit_under`).
    (
        "packages/user/Ipfs/client-plugin/src/apps.rs",
        "add_under_grant",
        1,
    ),
    // (gofractally/psibase#2624, as refined: THE FIRST WRITE of an app the account added has no grant yet, and
    // `add_under_grant` then carries `grantFirst(app)` first, on the same word, by Files' own rule and no
    // approval: `approved_by_itself`, consulted in `write_actions`: no grant, not ended by the account (the
    // chain's row), no more bytes than the default, not refused on this device, and the APP STORE'S PLUGIN says
    // the account added the app. The action is the calling app's, by the broker's stamp, and names no amount:
    // the chain gives its own figure, only where the account decided nothing, and otherwise nothing.)
    // Files, the grant of an app the person ADDS in the app store (`app_grant_into`, gofractally/psibase#2624):
    // `grant(app, quota)` in the transaction the store's plugin opened for its own `add`. `Allowed::Once`: after
    // `store_calling` (the caller is the app store's own plugin, by the broker's stamp), the quota was made HERE
    // (the larger of 262,144 bytes and what the listing states; more than the largest grant is refused), and
    // `erase_if` used up the record of exactly this request (this app, these bytes), which the person answered
    // yes in Files' own page not more than ten minutes before. With no such record the person is asked there and
    // nothing is added.
    (
        "packages/user/Ipfs/client-plugin/src/apps.rs",
        "grant_for_added",
        1,
    ),
    // Files, the end of the grant of an app the person REMOVES in the app store (`app_revoke_into`): `revoke(app)`
    // in the transaction the store's plugin opened for its own `remove`. `Allowed::Once`, said on FILES' OWN RULE
    // and no approval of the person's (as relay's `register_from`): after `store_calling`, and only where a grant
    // is there to end. `revoke` gives nothing away: it ends what one app may write into the person's files,
    // deletes and moves nothing, and the person gives the grant back in Files.
    (
        "packages/user/Ipfs/client-plugin/src/apps.rs",
        "revoke_for_removed",
        1,
    ),
    // The app store, an account's adds that have not reached the chain (`appstore.files` `pending_into`): the
    // store's `add(app)` for each, in a transaction another app's plugin opened and the Files plugin was asked
    // into (an app's first write). `Allowed::Once`, said on THE STORE'S OWN RECORD: after `files_calling` (the
    // caller is the Files app's own plugin, by the broker's stamp, and somebody is signed in), the row of the
    // account signed in NOW (`kept::KeptAdds`, under that account's number) was read: the account pressed Add
    // for each of these apps in the store's own view on this device, and the chain was just asked that it does
    // not have the add already. Only that account's row: never another account's.
    (
        "packages/user/AppStore/client-plugin/src/lib.rs",
        "pending_into",
        1,
    ),
];

/// (file, function): adds to a joined transaction WITHOUT the word. What
/// each consults, as read on 2026-12-08; none of these is signed unasked.
const ADDS_WITHOUT_THE_WORD: &[(&str, &str)] = &[
    // The wallet. `refuel`: the resource app only; the host pins the shape of what it signs as fuel.
    ("packages/user/Tokens/client-plugin/src/plugin.rs", "refuel"),
    // nft. `accept`: consults nothing. `offer`: asks with `host::ask` (a question the CLIENT draws, which the
    // pattern rules out: to be brought to it) unless the caller issued the NFT.
    ("packages/user/Nft/client-plugin/src/lib.rs", "accept"),
    ("packages/user/Nft/client-plugin/src/lib.rs", "offer"),
    // sites. A path of the caller's own only; consults nothing else.
    ("packages/user/Sites/client-plugin/src/lib.rs", "store"),
    ("packages/user/Sites/client-plugin/src/lib.rs", "remove"),
    // relay. Evidence only (`SharedTransaction::evidence`): no action is added.
    ("packages/user/Relay/client-plugin/src/lib.rs", "prove_into"),
    // relay. As `prove_into`, from bytes the caller was handed instead of fetched: it reads this chain's own relay
    // queries (the channel, whether the root is held, the producers known), asks nobody outside, and attaches
    // the claims with their proofs as evidence (`SharedTransaction::evidence`). No action is added, nothing is
    // submitted; the chain checks every proof.
    ("packages/user/Relay/client-plugin/src/lib.rs", "prove_from"),
    // The resource app: its own `refresh_res`, in the broker's own transaction for fuel.
    (
        "packages/system/VirtualServer/client-plugin/src/lib.rs",
        "top_up",
    ),
];

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap()
}

fn sources(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            sources(&path, out);
        } else if path.extension().map_or(false, |e| e == "rs") {
            out.push(path);
        }
    }
}

/// Every client plugin's source file, with its path from the repository's root.
fn plugins() -> Vec<(String, String)> {
    let root = root();
    let mut files = Vec::new();
    for group in ["packages/user", "packages/system"] {
        let Ok(apps) = std::fs::read_dir(root.join(group)) else {
            continue;
        };
        for app in apps.flatten() {
            sources(&app.path().join("client-plugin/src"), &mut files);
        }
    }
    files.sort();
    files
        .into_iter()
        .map(|path| {
            (
                path.strip_prefix(&root)
                    .unwrap()
                    .to_string_lossy()
                    .replace('\\', "/"),
                std::fs::read_to_string(&path).unwrap(),
            )
        })
        .collect()
}

/// The name a line declares as a function, if it declares one.
fn declared(line: &str) -> Option<&str> {
    let line = line.trim_start();
    let rest = [
        "pub async fn ",
        "pub(crate) async fn ",
        "async fn ",
        "pub fn ",
        "pub(crate) fn ",
        "fn ",
    ]
    .iter()
    .find_map(|start| line.strip_prefix(start))?;
    let end = rest.find(|c: char| !(c.is_alphanumeric() || c == '_'))?;
    Some(&rest[..end])
}

/// For each (file, enclosing function), how many lines of code contain `needle`. Comments and the declaration of a
/// function of that very name are not counted.
fn sites(needle: &str) -> BTreeMap<(String, String), usize> {
    let mut found = BTreeMap::new();
    for (file, text) in plugins() {
        let mut inside = String::new();
        for line in text.lines() {
            if let Some(name) = declared(line) {
                inside = name.to_string();
                if needle.starts_with(name) {
                    continue;
                }
            }
            if line.trim_start().starts_with("//") {
                continue;
            }
            let hits = line.matches(needle).count();
            if hits > 0 {
                *found.entry((file.clone(), inside.clone())).or_insert(0) += hits;
            }
        }
    }
    found
}

#[test]
fn some_client_plugins_were_read() {
    let files = plugins();
    assert!(
        files
            .iter()
            .any(|(file, _)| file == "packages/user/Tokens/client-plugin/src/plugin.rs"),
        "the wallet's plugin was not found from {:?}",
        root()
    );
    assert!(files.len() >= 10, "only {} files read", files.len());
}

#[test]
fn the_call_sites_that_say_the_user_allowed_an_action_are_these() {
    let found = sites("add_allowed(");
    let listed: BTreeMap<(String, String), usize> = SAYS_THE_USER_ALLOWED
        .iter()
        .map(|(file, function, times)| ((file.to_string(), function.to_string()), *times))
        .collect();
    assert_eq!(
        found, listed,
        "\nA line that says the user allowed an action (`add_allowed`) is signed on by both hosts, unasked.\n\
         The tree and the list in this file differ. Read the new line: what did the plugin consult before it? Then change the list.\n"
    );
}

#[test]
fn a_new_place_that_adds_to_a_joined_transaction_without_the_word_is_flagged() {
    let found = sites("join_transaction(");
    let said: Vec<&(String, String)> = found.keys().collect();
    let known: Vec<(String, String)> = ADDS_WITHOUT_THE_WORD
        .iter()
        .map(|(file, function)| (file.to_string(), function.to_string()))
        .chain(
            SAYS_THE_USER_ALLOWED
                .iter()
                .map(|(file, function, _)| (file.to_string(), function.to_string())),
        )
        .collect();
    let new: Vec<_> = said
        .into_iter()
        .filter(|site| !known.contains(site))
        .collect();
    assert!(
        new.is_empty(),
        "\nThese join another app's transaction and are in neither list of this file: {new:?}\n\
         Say what each consults, and list it: with the word (`add_allowed`), or without (asked about, or refused in a browser).\n"
    );
}
