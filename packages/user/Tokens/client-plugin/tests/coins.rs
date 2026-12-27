//! A TOKEN'S COIN (gofractally/psibase#2848, `coins`): the picture a
//! token's issuer REGISTERED for it, as the wallet has it to show. Whose
//! picture is read, from where, how often, what is made of the bytes, and
//! what is kept. The coins are a live query of the wallet's own page
//! (`ui/src/queries/coins.graphql`, prepared against the schema the
//! plugin publishes).
//!
//! NO ISSUER'S PLUGIN IS ASKED ANYTHING: the only app whose plugin the
//! wallet asks is the Files app's (`ipfs`), for a file's bytes.
//!
//! The host is played (`live_host`): what the plugin sends another app is
//! looked at as it went out, and what it keeps as the host holds it.

mod live_host;

use live_host::*;
use psibase::AccountNumber;
use psibase_client_plugin::envelope::{Envelope, ERROR, OK};
use serde_json::{json, Value};
use tokens_client_plugin::api::coins::MOST_KEPT;
use tokens_client_plugin::api::drawing;
use tokens_client_plugin::coins::{kind, shelved, KeptPicture, PictureShelf};
use tokens_client_plugin::live::NOT_SIGNED_IN;

/// A name the chain's coder HASHES (`long_names.rs` holds it to the
/// coder's word), and another, which no test registers: the host has no
/// spelling for its number.
const HASHED: &str = "tkbznonku";
const UNKNOWN: &str = "tkbznonkuu";

const COINS: &str = include_str!("../../ui/src/queries/coins.graphql");

/// The text of an account's NUMBER, as the service answers an account.
fn id_text(name: &str) -> String {
    AccountNumber::from_exact(name).unwrap().to_string()
}

/// The content id the store gives a file of these bytes: as the token
/// service holds it (36 bytes), and as a query answers it (its text).
fn id_of(bytes: &[u8]) -> (Vec<u8>, String) {
    let cid = psibase::package_handle(bytes);
    (cid.to_bytes().to_vec(), cid.to_string())
}

/// A token as the node answers it: its issuer as the text of its number,
/// its icon the content id of a file of `icon`'s bytes (none: no icon).
fn token(id: u32, issuer: &str, name: &str, icon: Option<&[u8]>) -> String {
    let icon = match icon {
        Some(bytes) => format!(r#""{}""#, id_of(bytes).1),
        None => "null".to_string(),
    };
    format!(
        r#"{{"id":{id},"precision":4,"flags":0,"issuer":"{}","issued":"10000000","retired":"0","maxIssued":"1000000000","icon":{icon},"name":"{name}"}}"#,
        id_text(issuer)
    )
}

/// 5.0000 of a token at one address, as the node answers a row, with the
/// token's details.
fn row(trustee: &str, beneficiary: &str, kind: u8, token: &str) -> String {
    let id = token
        .split(r#""id":"#)
        .nth(1)
        .and_then(|rest| rest.split(',').next())
        .unwrap();
    format!(
        r#"{{"node":{{"tokenId":{id},"trustee":"{}","beneficiary":"{}","kind":{kind},"tag":"0","amount":"50000","terms":3,"orders":0,"token":{token}}}}}"#,
        id_text(trustee),
        id_text(beneficiary),
    )
}

/// A drawing an issuer may register; `mark` tells one from another.
fn drawing_of(mark: &str) -> String {
    format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64"><circle cx="32" cy="32" r="30" fill="#{mark}"/></svg>"##
    )
}

/// An image of another kind: what a png begins with, and some bytes.
const PNG: &[u8] = b"\x89PNG\r\n\x1a\n-a-picture-";

/// A file that begins as a drawing and is not an allowed one.
const SCRIPTED: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64"><script>fetch("https://example.invalid/")</script></svg>"#;

/// A drawing that is allowed in everything but its size: over the 16 KiB
/// of a drawing, under the 32 KiB of an icon.
fn long_drawing() -> String {
    let filling = " ".repeat(drawing::MAX_BYTES);
    format!(r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64">{filling}</svg>"#)
}

/// ALICE'S TOKENS, of every kind the rule tells apart:
/// - 1 `psi`: her own balance, so she ACCEPTED it. A drawing.
/// - 5 `psi.b2612201550`: a bond psi keeps for her. Not accepted itself.
///   A drawing.
/// - 7 `gold` of a hashed issuer whose spelling the host has: accepted.
///   A png.
/// - 8 `silver` of a hashed issuer whose spelling the host has NOT:
///   accepted. A drawing (read like any other: by its content id).
/// - 9 `bob.pts`: what bob keeps for her. Not accepted. A drawing.
/// - 2 `carol.tin`: accepted. No icon.
/// - 10 `carol.bad`: accepted. A file that begins as a drawing and has a
///   script in it.
/// - 11 `carol.swap`: accepted. Its icon is one drawing's id; what the
///   Files plugin answers for it is ANOTHER drawing.
/// - 12 `carol.long`: accepted. A drawing of more than 16 KiB.
///
/// And, in none of her rows: 3 `alice.own`, which she ISSUES (a drawing),
/// and 99, which there is not.
fn alices() -> Vec<String> {
    let own = |id, issuer, name, icon: Option<&[u8]>| {
        row("alice", "alice", 0, &token(id, issuer, name, icon))
    };
    vec![
        own(1, "psi", "psi", Some(drawing_of("111").as_bytes())),
        row(
            "psi",
            "alice",
            16,
            &token(5, "psi", "b2612201550", Some(drawing_of("555").as_bytes())),
        ),
        own(7, HASHED, "gold", Some(PNG)),
        own(8, UNKNOWN, "silver", Some(drawing_of("888").as_bytes())),
        row(
            "bob",
            "alice",
            16,
            &token(9, "bob", "pts", Some(drawing_of("999").as_bytes())),
        ),
        own(2, "carol", "tin", None),
        own(10, "carol", "bad", Some(SCRIPTED.as_bytes())),
        own(11, "carol", "swap", Some(drawing_of("aaa").as_bytes())),
        own(12, "carol", "long", Some(long_drawing().as_bytes())),
    ]
}

const ALL: [u32; 11] = [1, 5, 7, 8, 9, 2, 10, 11, 12, 3, 99];

/// What the node answers of a token that is in none of alice's rows.
fn of_the_node(id: u32) -> Option<String> {
    match id {
        3 => Some(token(3, "alice", "own", Some(drawing_of("333").as_bytes()))),
        _ => None,
    }
}

/// The node answers what the wallet reads of it: a token's details where
/// the read is of one token ([`of_the_node`]: a token there is not is
/// answered as none); every other read is refused.
fn node_answers() {
    loop {
        let asked = queries();
        if asked.is_empty() {
            return;
        }
        for (request, text) in asked {
            let token = text
                .split("token(tokenId: ")
                .nth(1)
                .and_then(|rest| rest.split(')').next())
                .and_then(|id| id.parse::<u32>().ok());
            match token {
                Some(id) => {
                    let details = of_the_node(id).unwrap_or_else(|| "null".to_string());
                    reply(request, OK, token_answer(&format!(r#""token":{details}"#)));
                }
                None => reply(
                    request,
                    ERROR,
                    psio::to_pssz(&"refused: not now".to_string()),
                ),
            }
        }
    }
}

/// The plugin, signed in as alice, with her tokens.
fn started() -> u64 {
    let subscription = start();
    register(HASHED);
    answer_with(
        subscription,
        40,
        &format!(
            r#"{{"data":{{"mine":{{"edges":[{}],"pageInfo":{{"hasNextPage":false}}}},"heldByMe":{{"edges":[],"pageInfo":{{"hasNextPage":false}}}},"tokens":[]}}}}"#,
            alices().join(","),
        ),
    );
    node_answers();
    subscription
}

/// The coins a page has open, as they were last answered.
struct Open {
    query: Prepared,
    request: u64,
    last: Value,
}

impl Open {
    fn new(request: u64, tokens: &[u32]) -> Open {
        let query = Prepared::new(COINS);
        let request = open(
            request,
            query.request(&json!({ "tokens": tokens }).to_string()),
        );
        node_answers();
        let mut coins = Open {
            query,
            request,
            last: Value::Null,
        };
        assert!(coins.again(), "the coins are answered without any picture");
        coins
    }

    /// Takes the answers that came since last asked; whether any did.
    fn again(&mut self) -> bool {
        match items(self.request).pop() {
            Some(item) => {
                self.last = self.query.read(&item.answer);
                true
            }
            None => false,
        }
    }

    /// Each coin in the order asked: its token, its drawing ("" for
    /// none), and whether a view may show the picture from the store.
    fn coins(&self) -> Vec<(u64, String, bool)> {
        assert_eq!(self.last["errors"], Value::Null, "{}", self.last);
        self.last["data"]["coins"]
            .as_array()
            .unwrap_or_else(|| panic!("coins: {}", self.last))
            .iter()
            .map(|coin| {
                (
                    coin["token"].as_u64().unwrap(),
                    coin["svg"].as_str().unwrap().to_string(),
                    coin["image"].as_bool().unwrap(),
                )
            })
            .collect()
    }

    /// One token's coin: its drawing and the word of an image.
    fn coin(&self, token: u64) -> (String, bool) {
        self.coins()
            .into_iter()
            .find(|(id, ..)| *id == token)
            .map(|(_, svg, image)| (svg, image))
            .unwrap_or_else(|| panic!("a coin of token {token}: {}", self.last))
    }
}

/// THE FILES THE WALLET ASKED THE FILES APP'S PLUGIN FOR since this was
/// last asked: each by its content id, and the request. Nothing else is
/// asked of any app's plugin for a coin, and nothing in the question
/// names an account or a path.
fn files_asked() -> Vec<(Vec<u8>, u64)> {
    asked_of_apps("app_read_id")
        .into_iter()
        .map(|e: Envelope| {
            assert_eq!(e.to, "ipfs", "the Files app's plugin and no other: {e:?}");
            let (id, most): ([u8; 36], u32) =
                psio::from_pssz(&e.body).expect("a content id and the most bytes");
            // THE ID AND THE BOUND AND NOT A BYTE MORE.
            assert_eq!(e.body, psio::to_pssz(&(id, most)));
            // NO MORE THAN AN ICON'S SIZE IS ASKED FOR: of a larger file
            // the Files plugin fetches no byte.
            assert_eq!(most, 32_768, "{e:?}");
            // (A task of the wallet's own: no view's call waits for it.)
            assert_eq!(e.on_behalf_of, None, "{e:?}");
            (id.to_vec(), e.request)
        })
        .collect()
}

/// The file each of alice's tokens NAMES as its picture (`alices`, and 3
/// as the node answers it), for the tokens whose picture is read.
fn named(token: u32) -> Vec<u8> {
    match token {
        1 => drawing_of("111").into_bytes(),
        3 => drawing_of("333").into_bytes(),
        7 => PNG.to_vec(),
        8 => drawing_of("888").into_bytes(),
        10 => SCRIPTED.as_bytes().to_vec(),
        11 => drawing_of("aaa").into_bytes(),
        12 => long_drawing().into_bytes(),
        other => panic!("token {other} names no picture that is read"),
    }
}

/// The request that asked for the picture `token` names.
fn request_of(asked: &[(Vec<u8>, u64)], token: u32) -> u64 {
    let id = id_of(&named(token)).0;
    asked
        .iter()
        .find(|(asked, _)| *asked == id)
        .unwrap_or_else(|| panic!("the picture of token {token} was asked for: {asked:?}"))
        .1
}

/// The Files app's plugin answers a read: the file's bytes, or none.
fn file(request: u64, bytes: Option<&[u8]>) {
    reply(request, OK, psio::to_pssz(&bytes.map(<[u8]>::to_vec)));
}

fn kept_pictures() -> Vec<KeptPicture> {
    kept_rows("KeptPicture")
        .into_iter()
        .map(|(_, row)| psio::from_pssz::<KeptPicture>(&row).unwrap())
        .collect()
}

fn shelf() -> Vec<Vec<u8>> {
    kept_rows("PictureShelf")
        .first()
        .map(|(_, row)| psio::from_pssz::<PictureShelf>(&row).unwrap().ids)
        .unwrap_or_default()
}

/// Something of the chain changed: every open query is evaluated again.
fn a_change() {
    tokens_client_plugin::live::announce(true);
    settle();
    node_answers();
}

/// No plugin but the Files app's was asked anything since the test began
/// (and of it, only files): no issuer's code is run to show a token.
fn nobody_else_was_asked() {
    for method in ["coin", "account_kinds", "card", "live"] {
        assert_eq!(
            asked_of_apps(method).len(),
            0,
            "{method} was asked of an app's plugin"
        );
    }
}

/// WHOSE PICTURE IS READ, FROM WHERE, HOW OFTEN, AND WHAT IS MADE OF IT.
/// The faults this catches: a picture fetched of a token the person
/// neither accepted nor issues (a bond psi keeps for her, what bob keeps
/// for her: somebody who puts a row in a person's list would have a file
/// of their choosing fetched); a picture asked for by an account and a
/// path, or with no bound of an icon's size; a list that waits for its
/// pictures; a file read
/// again with every change of the chain, or by a second page; a file
/// that begins as a drawing and is not an allowed one shown, kept, or
/// offered to a view as an image; bytes taken for the token's picture
/// though their content id is another; a picture not
/// kept on the device; an issuer's plugin asked for anything.
#[test]
fn a_registered_picture_is_read_once_for_a_token_the_person_accepted_or_issues() {
    started();
    let mut coins = Open::new(7, &ALL);
    // At once, without a drawing: nothing waited for a file. A view may
    // ask the store for a picture that is being read (an image of
    // another kind draws from there), and for no other.
    assert_eq!(
        coins.coins(),
        [
            (1, String::new(), true),
            (5, String::new(), false),
            (7, String::new(), true),
            (8, String::new(), true),
            (9, String::new(), false),
            (2, String::new(), false),
            (10, String::new(), true),
            (11, String::new(), true),
            (12, String::new(), true),
            (3, String::new(), true),
            (99, String::new(), false),
        ]
    );

    let asked = files_asked();
    let mut which: Vec<Vec<u8>> = asked.iter().map(|(id, _)| id.clone()).collect();
    which.sort();
    // (3: she issues it, and accepted nothing of it. 7 and 8: of hashed
    // issuers, one whose spelling the host has not. Nothing of a picture
    // is addressed by an account's name.)
    let mut expected: Vec<Vec<u8>> = [1, 3, 7, 8, 10, 11, 12]
        .into_iter()
        .map(|token| id_of(&named(token)).0)
        .collect();
    expected.sort();
    assert_eq!(
        which, expected,
        "no other file: not the bond psi keeps for her (5), not what bob keeps for her (9), not of a token with no icon (2) or that there is not (99)"
    );

    // psi's file is the drawing the token names: the open list is
    // answered again, by itself, with the drawing and no word of an image.
    file(request_of(&asked, 1), Some(drawing_of("111").as_bytes()));
    assert!(coins.again(), "the open query is answered by itself");
    assert_eq!(coins.coin(1), (drawing_of("111"), false));

    // A png is no drawing: a view shows it from the store, as it was
    // told; nothing is answered again for it.
    file(request_of(&asked, 7), Some(PNG));
    assert!(!coins.again(), "a view was told already to ask the store");
    assert_eq!(coins.coin(7), (String::new(), true));

    // A FILE THAT BEGINS AS A DRAWING AND IS NOT AN ALLOWED ONE IS NOT
    // SHOWN: no drawing, and no word that a view may show it either.
    file(request_of(&asked, 10), Some(SCRIPTED.as_bytes()));
    assert!(coins.again());
    assert_eq!(coins.coin(10), (String::new(), false));
    file(request_of(&asked, 12), Some(long_drawing().as_bytes()));
    assert!(coins.again());
    assert_eq!(coins.coin(12), (String::new(), false));

    // BYTES ARE THE TOKEN'S PICTURE ONLY WHERE THEIR CONTENT ID IS THE
    // TOKEN'S, whatever the Files plugin answers: an allowed drawing
    // that the token does not name is not shown as the token's.
    file(request_of(&asked, 11), Some(drawing_of("bbb").as_bytes()));
    assert!(!coins.again());
    assert_eq!(coins.coin(11), (String::new(), true));

    // Of an issuer whose spelling the host has not: read like any other.
    file(request_of(&asked, 8), Some(drawing_of("888").as_bytes()));
    assert!(coins.again());
    assert_eq!(coins.coin(8), (drawing_of("888"), false));

    // Her own token's, which she accepted nothing of.
    file(request_of(&asked, 3), Some(drawing_of("333").as_bytes()));
    assert!(coins.again());
    assert_eq!(coins.coin(3), (drawing_of("333"), false));

    // WHAT IS KEPT, BY THE FILE'S CONTENT ID: the three drawings and the
    // word that the png is no drawing. Nothing of the file that was not
    // allowed, of the one that was another's, or of what was not read.
    let mut kept = kept_pictures();
    kept.sort_by(|a, b| a.id.cmp(&b.id));
    let mut expected = vec![
        KeptPicture {
            id: id_of(drawing_of("111").as_bytes()).0,
            kind: kind::DRAWING,
            svg: drawing_of("111"),
        },
        KeptPicture {
            id: id_of(PNG).0,
            kind: kind::IMAGE,
            svg: String::new(),
        },
        KeptPicture {
            id: id_of(drawing_of("888").as_bytes()).0,
            kind: kind::DRAWING,
            svg: drawing_of("888"),
        },
        KeptPicture {
            id: id_of(drawing_of("333").as_bytes()).0,
            kind: kind::DRAWING,
            svg: drawing_of("333"),
        },
    ];
    expected.sort_by(|a, b| a.id.cmp(&b.id));
    assert_eq!(kept, expected);
    assert_eq!(
        shelf(),
        [
            id_of(drawing_of("111").as_bytes()).0,
            id_of(PNG).0,
            id_of(drawing_of("888").as_bytes()).0,
            id_of(drawing_of("333").as_bytes()).0,
        ],
        "in the order they were kept"
    );

    // ONCE: a change of the chain reads no file again, and neither does
    // a second page that opens the same coins. It is answered at once
    // with what is had.
    a_change();
    let second = Open::new(8, &ALL);
    assert_eq!(second.coin(1), (drawing_of("111"), false));
    assert_eq!(second.coin(3), (drawing_of("333"), false));
    assert_eq!(second.coin(7), (String::new(), true));
    assert_eq!(second.coin(10), (String::new(), false));
    assert_eq!(second.coin(12), (String::new(), false));
    // (What could not be read is not asked for again while the plugin
    // runs: a view asks the store, which draws it if it is an image.)
    assert_eq!(second.coin(8), (drawing_of("888"), false));
    assert_eq!(second.coin(11), (String::new(), true));
    assert_eq!(second.coin(5), (String::new(), false));
    assert_eq!(second.coin(9), (String::new(), false));
    assert_eq!(files_asked(), [], "no file is read twice");
    nobody_else_was_asked();
}

/// A FILE THE FILES APP DOES NOT HAND OUT IS NO PICTURE, AND NOTHING
/// FAILS FOR IT. The faults this catches: a list that fails, or waits,
/// because one file is not there or the Files app refused; such a file
/// asked for again with every change; anything kept of it.
#[test]
fn a_file_that_is_not_there_or_is_refused_leaves_the_coin_to_the_view() {
    started();
    let mut coins = Open::new(7, &[1, 7]);
    let asked = files_asked();
    // The store has no file under the id (it was taken out of it).
    file(request_of(&asked, 1), None);
    // The Files app's plugin refuses.
    reply(
        request_of(&asked, 7),
        ERROR,
        psio::to_pssz(&"the file store sent bytes that are not that file's".to_string()),
    );
    assert!(!coins.again(), "what a view was told stands");
    assert_eq!(
        coins.coins(),
        [(1, String::new(), true), (7, String::new(), true)]
    );
    a_change();
    assert_eq!(files_asked(), []);
    assert_eq!(kept_pictures(), []);
    assert_eq!(shelf(), Vec::<Vec<u8>>::new());
    nobody_else_was_asked();
}

/// WHAT THE DEVICE KEEPS IS SHOWN AT ONCE, AND IS HELD TO THE LIST AGAIN.
/// The faults this catches: a picture that was kept read again after the
/// plugin starts anew; a kept row shown as the host holds it, though a
/// row there is the host's to keep and not the plugin's to trust (a
/// drawing that is not allowed, written there by anything, would be
/// shown).
#[test]
fn a_kept_picture_is_shown_at_once_and_held_to_the_allow_list_again() {
    let plant = |bytes: &[u8], kind: u8, svg: &str| {
        let id = id_of(bytes).0;
        kept_before(
            "KeptPicture",
            psio::to_key(&id),
            psio::to_pssz(&KeptPicture {
                id,
                kind,
                svg: svg.to_string(),
            }),
        );
    };
    // psi's drawing, as it was kept.
    plant(
        drawing_of("111").as_bytes(),
        kind::DRAWING,
        &drawing_of("111"),
    );
    // The png, as it was kept.
    plant(PNG, kind::IMAGE, "");
    // A ROW THAT SAYS A DRAWING IS ALLOWED WHICH IS NOT.
    plant(SCRIPTED.as_bytes(), kind::DRAWING, SCRIPTED);
    started();
    let coins = Open::new(7, &[1, 7, 10]);
    assert_eq!(
        coins.coins(),
        [
            (1, drawing_of("111"), false),
            (7, String::new(), true),
            (10, String::new(), false),
        ]
    );
    assert_eq!(files_asked(), [], "what is kept is not read again");
    nobody_else_was_asked();
}

/// THE BOUND OF WHAT IS KEPT. The fault this catches: a device that
/// keeps every picture a person ever saw.
#[test]
fn a_picture_is_shelved_last_and_the_oldest_past_the_bound_are_given_up() {
    let id = |n: u16| {
        let mut id = vec![0u8; 36];
        id[34..].copy_from_slice(&n.to_be_bytes());
        id
    };
    let (ids, dropped) = shelved(vec![id(1), id(2)], &id(3));
    assert_eq!((ids, dropped), (vec![id(1), id(2), id(3)], vec![]));
    // One that is shelved already moves to the end: it is the newest.
    let (ids, dropped) = shelved(vec![id(1), id(2), id(3)], &id(1));
    assert_eq!((ids, dropped), (vec![id(2), id(3), id(1)], vec![]));
    // At the bound the oldest gives way.
    let full: Vec<Vec<u8>> = (1..=MOST_KEPT as u16).map(id).collect();
    let (ids, dropped) = shelved(full.clone(), &id(9_999));
    assert_eq!(ids.len(), MOST_KEPT);
    assert_eq!(dropped, [id(1)]);
    assert_eq!(ids.last(), Some(&id(9_999)));
    assert_eq!(ids.first(), Some(&id(2)));
    // One that is there already drops nothing.
    let (ids, dropped) = shelved(full, &id(5));
    assert_eq!((ids.len(), dropped), (MOST_KEPT, vec![]));
}

/// THE FIELD IS THE WALLET'S OWN VIEW'S, FOR SOMEBODY SIGNED IN, AND
/// BOUNDED. The faults this catches: coins answered to nobody; more
/// tokens taken in one query than the list reads.
#[test]
fn coins_are_for_somebody_signed_in_and_at_most_a_hundred_tokens() {
    start_signed_out();
    let query = Prepared::new(COINS);
    let request = open(7, query.request(&json!({ "tokens": [1] }).to_string()));
    let answer = query.read(&item(request).answer);
    assert!(
        answer["errors"].to_string().contains(NOT_SIGNED_IN),
        "{answer}"
    );
    assert_eq!(files_asked(), []);

    started();
    let many: Vec<u32> = (1..=101).collect();
    let request = open(8, query.request(&json!({ "tokens": many }).to_string()));
    node_answers();
    let answer = query.read(&last(request).answer);
    assert!(
        answer["errors"]
            .to_string()
            .contains("at most 100 tokens are read in one query"),
        "{answer}"
    );
    assert_eq!(files_asked(), []);
}

/// Keeps `bytes` as a file the page's tests read, or holds them to it.
fn kept_as(name: &str, bytes: &[u8]) {
    let file = format!(
        "{}/../ui/src/fixtures/{name}.bin",
        env!("CARGO_MANIFEST_DIR")
    );
    if std::env::var_os("PSIO_WRITE_FIXTURES").is_some() {
        std::fs::write(&file, bytes).unwrap();
    }
    assert!(
        std::fs::read(&file).unwrap_or_else(|_| panic!("{file} (PSIO_WRITE_FIXTURES=1 writes it)"))
            == bytes,
        "{name}: what the plugin says changed; write the file again and run the page's tests"
    );
}

/// THE COINS AS THE PAGE READS THEM (`ui/src/queries/coins.graphql`): the
/// request and the answer are kept beside the page's tests
/// (`ui/src/fixtures/coins.*.bin`), which make the same request and read
/// the same answer. Three tokens: psi, whose picture is a drawing that
/// was read; gold, whose picture is a png; and what bob keeps for her,
/// which she did not accept (nothing of its picture is fetched).
#[test]
fn the_pages_coins_query_and_its_answer() {
    started();
    let query = Prepared::new(COINS);
    let request = query.request(r#"{"tokens":[1,7,9]}"#);
    kept_as("coins.request", &request);
    let opened = open(7, request);
    node_answers();
    let asked = files_asked();
    file(request_of(&asked, 1), Some(drawing_of("111").as_bytes()));
    file(request_of(&asked, 7), Some(PNG));
    let answer = last(opened).answer;
    let read = query.read(&answer);
    assert_eq!(
        read["data"]["coins"],
        json!([
            { "token": 1, "svg": drawing_of("111"), "image": false },
            { "token": 7, "svg": "", "image": true },
            { "token": 9, "svg": "", "image": false },
        ])
    );
    kept_as("coins.answer", &answer);
}
