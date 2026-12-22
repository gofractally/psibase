//! A TOKEN'S COIN, AND AN APP'S NAMES FOR ITS KINDS OF ACCOUNT
//! (gofractally/psibase#2848, `coins`): what the wallet's plugin asks
//! ANOTHER APP'S client plugin, of whom, with what, how often, and what
//! it keeps of the answers. The coins are a live query of the wallet's
//! own page (`ui/src/queries/coins.graphql`, prepared against the schema
//! the plugin publishes).
//!
//! The host is played (`live_host`): what the plugin sends another app is
//! looked at as it went out, and what it keeps as the host holds it.

mod live_host;

use live_host::*;
use psibase::AccountNumber;
use psibase_client_plugin::account_kinds::AccountKind;
use psibase_client_plugin::coin::{self, Coin, Halves};
use psibase_client_plugin::envelope::{Envelope, ERROR, OK};
use serde_json::{json, Value};
use tokens_client_plugin::api::coins::MOST_KEPT;
use tokens_client_plugin::coins::{CoinPlace, CoinShelf, KeptCoin, KeptKinds};
use tokens_client_plugin::live::{NOT_SIGNED_IN, NOT_YOURS};

/// A name the chain's coder HASHES (`long_names.rs` holds it to the
/// coder's word), and another, which no test registers: the host has no
/// spelling for its number.
const HASHED: &str = "tkbznonku";
const UNKNOWN: &str = "tkbznonkuu";

const COINS: &str = include_str!("../../ui/src/queries/coins.graphql");
const GROUPS: &str = include_str!("../../ui/src/queries/groups.graphql");

/// The text of an account's NUMBER, as the service answers an account.
fn id_text(name: &str) -> String {
    AccountNumber::from_exact(name).unwrap().to_string()
}

/// A token as the node answers it: its issuer as the text of its number.
fn token(id: u32, issuer: &str, name: &str) -> String {
    format!(
        r#"{{"id":{id},"precision":4,"flags":0,"issuer":"{}","issued":"10000000","retired":"0","maxIssued":"1000000000","icon":null,"name":"{name}"}}"#,
        id_text(issuer)
    )
}

/// 5.0000 of a token at one address, as the node answers a row; with the
/// token's details where `detailed`.
fn row_of(trustee: &str, beneficiary: &str, kind: u8, token: &str, detailed: bool) -> String {
    let id = token
        .split(r#""id":"#)
        .nth(1)
        .and_then(|rest| rest.split(',').next())
        .unwrap();
    let details = match detailed {
        true => format!(r#","token":{token}"#),
        false => String::new(),
    };
    format!(
        r#"{{"node":{{"tokenId":{id},"trustee":"{}","beneficiary":"{}","kind":{kind},"tag":"0","amount":"50000","terms":3,"orders":0{details}}}}}"#,
        id_text(trustee),
        id_text(beneficiary),
    )
}

fn row(trustee: &str, beneficiary: &str, kind: u8, token: &str) -> String {
    row_of(trustee, beneficiary, kind, token, true)
}

/// The members of the two lists of rows, as the node answers them.
fn lists(mine: &[String]) -> String {
    format!(
        r#""mine":{{"edges":[{}],"pageInfo":{{"hasNextPage":false}}}},"heldByMe":{{"edges":[],"pageInfo":{{"hasNextPage":false}}}}"#,
        mine.join(","),
    )
}

/// The node answers the wallet's subscription with these rows of the
/// user's; whatever else the wallet then asks of the node is refused.
fn answered(subscription: u64, rows: &[String]) {
    answer_with(
        subscription,
        40,
        &format!(r#"{{"data":{{{},"tokens":[]}}}}"#, lists(rows)),
    );
    refuse_the_rest();
}

fn refuse_the_rest() {
    loop {
        let asked = queries();
        if asked.is_empty() {
            return;
        }
        for (request, _) in asked {
            reply(
                request,
                ERROR,
                psio::to_pssz(&"refused: not now".to_string()),
            );
        }
    }
}

/// ALICE'S TOKENS, of every kind the rule tells apart:
/// - 1 `psi`: her own balance. She ACCEPTED it: psi is an issuer she
///   accepted a token of.
/// - 5 `psi.b2612201550`: a bond psi keeps for her. Not accepted itself.
/// - 6 `psi.b2701011200`: a payment of a bond that waits for her, sent by
///   carol. Not accepted itself.
/// - 7 `gold` of a hashed issuer whose spelling the host has: accepted.
/// - 8 `silver` of a hashed issuer whose spelling the host has NOT:
///   accepted.
/// - 9 `bob.pts`: what bob keeps for her. She accepted no token of bob's.
/// - 4 `dave.dd`: a payment that waits for her, sent by carol. She
///   accepted no token of dave's.
fn alices() -> Vec<String> {
    vec![
        row("alice", "alice", 0, &token(1, "psi", "psi")),
        row("psi", "alice", 16, &token(5, "psi", "b2612201550")),
        row(
            "carol",
            "alice",
            tokens_core::kind::WAITING,
            &token(6, "psi", "b2701011200"),
        ),
        row("alice", "alice", 0, &token(7, HASHED, "gold")),
        row("alice", "alice", 0, &token(8, UNKNOWN, "silver")),
        row("bob", "alice", 16, &token(9, "bob", "pts")),
        row(
            "carol",
            "alice",
            tokens_core::kind::WAITING,
            &token(4, "dave", "dd"),
        ),
    ]
}

/// The plugin, signed in as alice, with her tokens.
fn started() -> u64 {
    let subscription = start();
    register(HASHED);
    answered(subscription, &alices());
    subscription
}

/// A coin an issuer may draw; `mark` tells one from another.
fn drawing(mark: &str) -> String {
    format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64"><circle cx="32" cy="32" r="30" fill="#{mark}"/></svg>"##
    )
}

fn drawn(mark: &str) -> Vec<u8> {
    psio::to_pssz(&Coin {
        svg: drawing(mark),
        halves: None,
    })
}

fn halves(left: u32, right: u32) -> Vec<u8> {
    psio::to_pssz(&Coin {
        svg: String::new(),
        halves: Some(Halves { left, right }),
    })
}

/// The coins a page has open, as they were last answered.
struct Open {
    query: Prepared,
    request: u64,
    last: Value,
}

impl Open {
    fn new(request: u64, tokens: &[u32], side: u8, detail: u8) -> Open {
        let query = Prepared::new(COINS);
        let request = open(
            request,
            query.request(&json!({ "tokens": tokens, "side": side, "detail": detail }).to_string()),
        );
        let mut coins = Open {
            query,
            request,
            last: Value::Null,
        };
        assert!(coins.again(), "the coins are answered at once");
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

    /// Each coin's drawing, in the order asked ("" for none).
    fn drawings(&self) -> Vec<String> {
        assert_eq!(self.last["errors"], Value::Null, "{}", self.last);
        self.last["data"]["coins"]
            .as_array()
            .unwrap_or_else(|| panic!("coins: {}", self.last))
            .iter()
            .map(|coin| coin["svg"].as_str().unwrap().to_string())
            .collect()
    }

    /// One coin's halves: each half's token, label and drawing.
    fn halves(&self, at: usize) -> Vec<(u64, String, String)> {
        self.last["data"]["coins"][at]["halves"]
            .as_array()
            .unwrap()
            .iter()
            .map(|half| {
                (
                    half["token"].as_u64().unwrap(),
                    half["label"].as_str().unwrap().to_string(),
                    half["svg"].as_str().unwrap().to_string(),
                )
            })
            .collect()
    }
}

/// Who was asked for which coin: the app, and the call's four arguments.
fn asked_coins() -> Vec<(String, u32, String, u8, u8, u64)> {
    asked_of_apps(coin::METHOD)
        .into_iter()
        .map(|e| {
            let (token, name, side, detail) =
                psio::from_pssz::<(u32, String, u8, u8)>(&e.body).expect("a coin's arguments");
            // THE FOUR ARGUMENTS AND NOT A BYTE MORE: no account, no
            // balance, no count.
            assert_eq!(
                e.body,
                psio::to_pssz(&(token, name.clone(), side, detail)),
                "{e:?}"
            );
            assert!(!String::from_utf8_lossy(&e.body).contains("alice"));
            // ON THE WALLET'S OWN, FOR NO REQUEST IT SERVES: with no view's
            // call above it, no host signs, shows a view or contacts an
            // outside host for what the asked plugin does while it answers
            // (`psibase_client_plugin::coin::ask`).
            assert_eq!(e.on_behalf_of, None, "{e:?}");
            (e.to, token, name, side, detail, e.request)
        })
        .collect()
}

/// The same without the requests' numbers.
fn who(asked: &[(String, u32, String, u8, u8, u64)]) -> Vec<(&str, u32, &str)> {
    asked
        .iter()
        .map(|(to, token, name, _, _, _)| (to.as_str(), *token, name.as_str()))
        .collect()
}

fn request_of(asked: &[(String, u32, String, u8, u8, u64)], token: u32) -> u64 {
    asked
        .iter()
        .find(|(_, id, ..)| *id == token)
        .unwrap_or_else(|| panic!("a coin was asked for token {token}: {asked:?}"))
        .5
}

fn kept_coins() -> Vec<KeptCoin> {
    kept_rows("KeptCoin")
        .into_iter()
        .map(|(_, row)| psio::from_pssz::<KeptCoin>(&row).unwrap())
        .collect()
}

fn shelf() -> Vec<CoinPlace> {
    kept_rows("CoinShelf")
        .first()
        .map(|(_, row)| psio::from_pssz::<CoinShelf>(&row).unwrap().coins)
        .unwrap_or_default()
}

/// Something of the chain changed: every open query is evaluated again.
fn a_change() {
    tokens_client_plugin::live::announce(true);
    settle();
    refuse_the_rest();
}

/// WHO IS ASKED FOR A COIN, WITH WHAT, AND HOW OFTEN. The faults this
/// catches: an issuer asked that the person accepted no token of (bob,
/// dave: somebody who puts a row in a person's list would have that
/// app's plugin run as the person); an issuer addressed by the `#` text
/// of a number; a list that waits for its coins; anything of the person
/// in what is passed; a coin asked again with every change of the chain,
/// or by a second page; a drawing that is not allowed shown or kept; a
/// coin not kept on the device, or asked again after a reload though it
/// was kept.
#[test]
fn a_coin_is_asked_once_of_an_issuer_the_person_accepted_a_token_of_and_kept() {
    started();
    let all = [1, 5, 6, 7, 8, 9, 4, 99];
    let mut coins = Open::new(7, &all, coin::FRONT, coin::LIST);
    // At once, and without a coin: nothing waited for an issuer.
    assert_eq!(coins.drawings(), vec![String::new(); all.len()]);

    let asked = asked_coins();
    assert_eq!(
        who(&asked),
        [
            ("psi", 1, "psi"),
            // (Not accepted itself, and psi is an issuer she accepted a
            // token of.)
            ("psi", 5, "b2612201550"),
            // (The stated consequence of the rule: a token of an issuer
            // she accepted, that somebody sent her.)
            ("psi", 6, "b2701011200"),
            // (A hashed issuer, by its spelling.)
            (HASHED, 7, "gold"),
        ],
        "nobody else: not bob (9), not dave (4), not the issuer whose spelling the host has not (8), not a token that is not in her list (99)"
    );
    assert!(asked
        .iter()
        .all(|(_, _, _, side, detail, _)| (*side, *detail) == (coin::FRONT, coin::LIST)));

    // psi's plugin draws its coin: the open list is answered again.
    reply(request_of(&asked, 1), OK, drawn("111"));
    assert!(coins.again(), "the open query is answered by itself");
    assert_eq!(coins.drawings()[0], drawing("111"));
    assert_eq!(coins.drawings()[1..], vec![String::new(); all.len() - 1]);
    let alice = account("alice");
    let psi = account("psi");
    assert_eq!(
        kept_coins(),
        [KeptCoin {
            user: alice,
            issuer: psi,
            token: 1,
            side: coin::FRONT,
            detail: coin::LIST,
            coin: Coin {
                svg: drawing("111"),
                halves: None
            },
        }]
    );
    assert_eq!(
        shelf(),
        [CoinPlace {
            issuer: psi,
            token: 1,
            side: coin::FRONT,
            detail: coin::LIST
        }]
    );

    // A drawing that is not allowed is refused WHOLE; a plugin without
    // the method is no coin. Neither is shown, kept, or asked again.
    reply(
        request_of(&asked, 5),
        OK,
        psio::to_pssz(&Coin {
            svg: drawing("555").replace("<circle", "<script>1</script><circle"),
            halves: None,
        }),
    );
    reply(
        request_of(&asked, 7),
        ERROR,
        psio::to_pssz(&"no such method: coin".to_string()),
    );
    assert!(!coins.again(), "nothing new to show");
    assert_eq!(kept_coins().len(), 1);

    // ONCE: a change of the chain asks nobody again, and a second page
    // is answered from what the plugin holds.
    let gets = table_gets("KeptCoin");
    a_change();
    let second = Open::new(8, &all, coin::FRONT, coin::LIST);
    assert_eq!(second.drawings()[0], drawing("111"));
    assert_eq!(asked_coins(), []);
    assert_eq!(
        table_gets("KeptCoin"),
        gets,
        "and the device was not read again"
    );

    // THE BACK IS ANOTHER COIN: asked when it is first shown.
    let mut back = Open::new(9, &[1], coin::BACK, coin::LARGE);
    let asked = asked_coins();
    assert_eq!(
        asked
            .iter()
            .map(|(to, token, _, side, detail, _)| (to.as_str(), *token, *side, *detail))
            .collect::<Vec<_>>(),
        [("psi", 1, coin::BACK, coin::LARGE)]
    );
    reply(request_of(&asked, 1), OK, drawn("bbb"));
    assert!(back.again());
    assert_eq!(back.drawings(), [drawing("bbb")]);
    assert_eq!(shelf().len(), 2);

    // THE PLUGIN IS LOADED AGAIN: what the device kept is shown with the
    // first answer and not asked for; what there was no coin of is asked
    // once more.
    tokens_client_plugin::state::as_new();
    started();
    let coins = Open::new(7, &all, coin::FRONT, coin::LIST);
    assert_eq!(coins.drawings()[0], drawing("111"));
    assert_eq!(
        who(&asked_coins()),
        [
            ("psi", 5, "b2612201550"),
            ("psi", 6, "b2701011200"),
            (HASHED, 7, "gold")
        ]
    );
}

/// A LINE OF A TOKEN WHOSE ISSUER THE PERSON ACCEPTED NO TOKEN OF ASKS
/// NOBODY. The fault this catches: the wallet asking the plugin of any
/// app that got a row into a person's list (a payment anybody can send, a
/// row anybody can open), which would run that app's plugin as the person.
#[test]
fn a_line_of_a_token_whose_issuer_the_person_accepted_no_token_of_asks_nobody() {
    let subscription = start();
    // What bob keeps for her, and what waits for her of dave's: she has
    // a line of each and accepted neither issuer's token.
    answered(
        subscription,
        &[
            row("bob", "alice", 16, &token(9, "bob", "pts")),
            row(
                "carol",
                "alice",
                tokens_core::kind::WAITING,
                &token(4, "dave", "dd"),
            ),
        ],
    );
    let coins = Open::new(7, &[9, 4], coin::FRONT, coin::LIST);
    assert_eq!(coins.drawings(), ["", ""]);
    assert_eq!(asked_coins(), [], "nobody is asked");
    a_change();
    assert_eq!(asked_coins(), []);
    assert_eq!(kept_coins(), []);

    // She accepts bob's token (her own balance of it has a row): bob is
    // asked now, and dave still is not.
    tokens_client_plugin::state::as_new();
    let subscription = start();
    answered(
        subscription,
        &[
            row("alice", "alice", 0, &token(9, "bob", "pts")),
            row(
                "carol",
                "alice",
                tokens_core::kind::WAITING,
                &token(4, "dave", "dd"),
            ),
        ],
    );
    let _coins = Open::new(7, &[9, 4], coin::FRONT, coin::LIST);
    assert_eq!(who(&asked_coins()), [("bob", 9, "pts")]);
}

/// A VISITOR HAS NO COINS. The fault this catches: a page nobody is
/// signed in at making an issuer's plugin be asked.
#[test]
fn a_visitor_gets_no_coin_and_makes_nobody_be_asked() {
    start_signed_out();
    let query = Prepared::new(COINS);
    let page = open(7, query.request(r#"{"tokens":[1],"side":0,"detail":0}"#));
    let said = query.read(&item(page).answer);
    assert!(said["errors"].to_string().contains(NOT_SIGNED_IN), "{said}");
    assert_eq!(asked_coins(), []);
    let refused = call_as(900, VIEW, "tokens", "redraw_coin", psio::to_pssz(&(1u32,)))
        .expect_err("nobody is signed in");
    assert!(refused.contains("Sign in first"), "{refused}");
}

/// NOBODY BUT THE WALLET'S OWN VIEW HAS COINS. The faults this catches:
/// another app's plugin reading which coins a person's wallet keeps, or
/// making the wallet forget them; a side or a size there is not passed
/// on to an issuer.
#[test]
fn another_app_gets_no_coin_and_a_side_there_is_not_asks_nobody() {
    started();
    let query = Prepared::new(COINS);
    let theirs = open_as(
        8,
        "exchange",
        "exchange",
        query.request(r#"{"tokens":[1],"side":0,"detail":0}"#),
    );
    let said = query.read(&item(theirs).answer);
    assert!(said["errors"].to_string().contains(NOT_YOURS), "{said}");
    assert_eq!(asked_coins(), []);
    assert!(call_as(
        901,
        "exchange",
        "exchange",
        "redraw_coin",
        psio::to_pssz(&(1u32,))
    )
    .is_err());

    // A side and a size there is not: refused, and nobody is asked.
    for (request, side, detail, why) in [
        (21, 2, 0, coin::NO_SUCH_SIDE),
        (22, 0, 2, coin::NO_SUCH_DETAIL),
    ] {
        let page = open(
            request,
            query.request(&json!({ "tokens": [1], "side": side, "detail": detail }).to_string()),
        );
        let said = query.read(&item(page).answer);
        assert!(said["errors"].to_string().contains(why), "{said}");
    }
    assert_eq!(asked_coins(), []);
}

/// "REDRAW": a token's coins are forgotten, and its issuer is asked once
/// more. The faults this catches: a coin that can never be had anew
/// (an issuer changed its drawing, and the device keeps the old for
/// good); a redraw that forgets another token's coins, or leaves the old
/// one on the device to come back after a reload.
#[test]
fn redraw_forgets_one_tokens_coins_and_its_issuer_is_asked_once_more() {
    started();
    let mut coins = Open::new(7, &[1, 5], coin::FRONT, coin::LIST);
    let asked = asked_coins();
    reply(request_of(&asked, 1), OK, drawn("111"));
    reply(request_of(&asked, 5), OK, drawn("555"));
    assert!(coins.again());
    assert_eq!(coins.drawings(), [drawing("111"), drawing("555")]);
    let mut back = Open::new(8, &[1], coin::BACK, coin::LIST);
    reply(request_of(&asked_coins(), 1), OK, drawn("bbb"));
    assert!(back.again());
    assert_eq!(kept_coins().len(), 3);

    call_as(900, VIEW, "tokens", "redraw_coin", psio::to_pssz(&(1u32,))).expect("forgotten");
    // Both sides of token 1 are gone from the device; token 5's stays.
    assert_eq!(
        kept_coins()
            .iter()
            .map(|kept| kept.token)
            .collect::<Vec<_>>(),
        [5]
    );
    assert_eq!(shelf().iter().map(|at| at.token).collect::<Vec<_>>(), [5]);
    // The open queries are answered again without it, and psi is asked
    // once more, for each side that is shown.
    assert!(coins.again());
    assert_eq!(coins.drawings(), [String::new(), drawing("555")]);
    assert!(back.again());
    assert_eq!(back.drawings(), [String::new()]);
    let asked = asked_coins();
    let mut sides: Vec<(u32, u8)> = asked.iter().map(|a| (a.1, a.3)).collect();
    sides.sort();
    assert_eq!(sides, [(1, coin::FRONT), (1, coin::BACK)]);
    let front = asked.iter().find(|a| a.3 == coin::FRONT).unwrap().5;
    reply(front, OK, drawn("222"));
    assert!(coins.again());
    assert_eq!(coins.drawings(), [drawing("222"), drawing("555")]);
    // ONCE more, and no more: a change of the chain asks nobody.
    a_change();
    assert_eq!(asked_coins(), []);
}

/// AT MOST 200 COINS AN ACCOUNT ARE KEPT ON A DEVICE: past it the oldest
/// is given up. The faults this catches: a device that fills up with the
/// coins of every token a person ever listed; the newest given up in
/// place of the oldest; the shelf and the rows out of step (a row nobody
/// lists is never given up).
#[test]
fn past_the_bound_the_oldest_coin_is_given_up_from_the_device() {
    let (alice, psi, mint) = (account("alice"), account("psi"), account("mint"));
    let old = |token: u32| CoinPlace {
        issuer: mint,
        token,
        side: coin::FRONT,
        detail: coin::LIST,
    };
    let full: Vec<CoinPlace> = (1000..1000 + MOST_KEPT as u32).map(old).collect();
    kept_before(
        "CoinShelf",
        psio::to_key(&alice),
        psio::to_pssz(&CoinShelf {
            user: alice,
            coins: full.clone(),
        }),
    );
    for token in [1000u32, 1001] {
        kept_before(
            "KeptCoin",
            psio::to_key(&(alice, mint, token, coin::FRONT, coin::LIST)),
            psio::to_pssz(&KeptCoin {
                user: alice,
                issuer: mint,
                token,
                side: coin::FRONT,
                detail: coin::LIST,
                coin: Coin {
                    svg: drawing("000"),
                    halves: None,
                },
            }),
        );
    }
    started();
    let mut coins = Open::new(7, &[1], coin::FRONT, coin::LIST);
    reply(request_of(&asked_coins(), 1), OK, drawn("111"));
    assert!(coins.again());

    let now = shelf();
    assert_eq!(now.len(), MOST_KEPT);
    assert_eq!(now[..MOST_KEPT - 1], full[1..], "the oldest gave way");
    assert_eq!(
        now.last(),
        Some(&CoinPlace {
            issuer: psi,
            token: 1,
            side: coin::FRONT,
            detail: coin::LIST
        })
    );
    // The oldest's row is gone with its place; the next oldest's stays.
    let mut kept: Vec<u32> = kept_coins().iter().map(|kept| kept.token).collect();
    kept.sort();
    assert_eq!(kept, [1, 1001]);
}

/// WHAT THE DEVICE KEEPS IS HELD TO THE FORM AGAIN WHEN IT IS READ. The
/// fault this catches: a row of the host's store shown as it is (the
/// store is the host's to keep, and whatever wrote there did not pass
/// the plugin's check): a drawing with a script in it handed to a page.
#[test]
fn a_kept_coin_that_is_not_allowed_is_not_shown_and_its_issuer_is_asked() {
    let (alice, psi) = (account("alice"), account("psi"));
    kept_before(
        "KeptCoin",
        psio::to_key(&(alice, psi, 1u32, coin::FRONT, coin::LIST)),
        psio::to_pssz(&KeptCoin {
            user: alice,
            issuer: psi,
            token: 1,
            side: coin::FRONT,
            detail: coin::LIST,
            coin: Coin {
                svg: drawing("111").replace("<circle", "<script>1</script><circle"),
                halves: None,
            },
        }),
    );
    started();
    let mut coins = Open::new(7, &[1], coin::FRONT, coin::LIST);
    assert_eq!(coins.drawings(), [""]);
    let asked = asked_coins();
    assert_eq!(who(&asked), [("psi", 1, "psi")]);
    reply(request_of(&asked, 1), OK, drawn("111"));
    assert!(coins.again());
    assert_eq!(coins.drawings(), [drawing("111")]);
    // What is kept now is what psi drew.
    assert_eq!(kept_coins()[0].coin.svg, drawing("111"));
}

/// TWO PAGES OF ONE WALLET KEEP COINS AT THE SAME MOMENT: neither's is
/// lost. The fault this catches: the shelf written over with what this
/// page read before the other wrote (the other's coin then stays on the
/// device for good, listed nowhere).
#[test]
fn a_coin_kept_while_another_page_wrote_first_is_shelved_on_top_of_theirs() {
    let (alice, psi) = (account("alice"), account("psi"));
    started();
    let mut coins = Open::new(7, &[1], coin::FRONT, coin::LIST);
    let asked = asked_coins();
    let theirs = CoinPlace {
        issuer: psi,
        token: 5,
        side: coin::FRONT,
        detail: coin::LIST,
    };
    written_first(
        "CoinShelf",
        psio::to_key(&alice),
        psio::to_pssz(&CoinShelf {
            user: alice,
            coins: vec![theirs.clone()],
        }),
    );
    reply(request_of(&asked, 1), OK, drawn("111"));
    assert!(coins.again());
    assert_eq!(
        refused_writes(),
        1,
        "the first write was refused, the second taken"
    );
    assert_eq!(
        shelf(),
        [
            theirs,
            CoinPlace {
                issuer: psi,
                token: 1,
                side: coin::FRONT,
                detail: coin::LIST
            }
        ]
    );
    assert_eq!(kept_coins().len(), 1);
}

/// A COIN THAT IS HALVES OF TWO OTHER TOKENS' COINS is put together from
/// coins had UNDER THE SAME RULE AS ANY COIN. The faults this catches:
/// halves that make an issuer be asked whom the rule does not allow (bob:
/// an issuer could then point a person's wallet at any app's plugin);
/// halves followed round (a pair of pairs, a pair of itself); a half
/// with no label to draw a plain half from.
#[test]
fn halves_are_put_together_from_coins_had_under_the_same_rule_and_are_not_followed() {
    let subscription = start();
    register(HASHED);
    let mut rows = alices();
    // The exchange's shares of three pools, in her own balance: of psi
    // and gold; of psi and bob's points; and of the first pool and psi.
    rows.push(row("alice", "alice", 0, &token(20, "exchange", "pool-1-7")));
    rows.push(row("alice", "alice", 0, &token(21, "exchange", "pool-1-9")));
    rows.push(row(
        "alice",
        "alice",
        0,
        &token(22, "exchange", "pool-20-1"),
    ));
    answered(subscription, &rows);

    let mut coins = Open::new(7, &[20, 21, 22], coin::FRONT, coin::LIST);
    let asked = asked_coins();
    assert_eq!(
        who(&asked),
        [
            ("exchange", 20, "pool-1-7"),
            ("exchange", 21, "pool-1-9"),
            ("exchange", 22, "pool-20-1")
        ]
    );
    // The exchange says which two: the halves are asked of THEIR issuers.
    reply(request_of(&asked, 20), OK, halves(1, 7));
    assert!(coins.again());
    assert_eq!(coins.drawings()[0], "");
    assert_eq!(
        coins.halves(0),
        [
            (1, "psi".to_string(), String::new()),
            (7, format!("{HASHED}.gold"), String::new())
        ]
    );
    let of_halves = asked_coins();
    assert_eq!(who(&of_halves), [("psi", 1, "psi"), (HASHED, 7, "gold")]);
    reply(request_of(&of_halves, 1), OK, drawn("111"));
    assert!(coins.again());
    assert_eq!(coins.halves(0)[0], (1, "psi".to_string(), drawing("111")));

    // A half of a token whose issuer may not be asked is a plain half
    // with its label, and NOBODY is asked for it.
    reply(request_of(&asked, 21), OK, halves(1, 9));
    assert!(coins.again());
    assert_eq!(
        coins.halves(1),
        [
            (1, "psi".to_string(), drawing("111")),
            (9, "bob.pts".to_string(), String::new())
        ]
    );
    assert_eq!(asked_coins(), [], "bob is not asked because of a pair");

    // A half whose own coin is halves is not followed: a plain half.
    reply(request_of(&asked, 22), OK, halves(20, 1));
    assert!(coins.again());
    assert_eq!(
        coins.halves(2),
        [
            (20, "exchange.pool-1-7".to_string(), String::new()),
            (1, "psi".to_string(), drawing("111"))
        ]
    );
    assert_eq!(asked_coins(), []);
    // Halves are kept as they came: two numbers.
    assert!(kept_coins().iter().any(|kept| kept.token == 22
        && kept.coin
            == Coin {
                svg: String::new(),
                halves: Some(Halves { left: 20, right: 1 })
            }));

    // Halves of itself, and halves with a drawing: no coin at all.
    tokens_client_plugin::state::as_new();
    let subscription = start();
    answered(
        subscription,
        &[
            row("alice", "alice", 0, &token(30, "exchange", "pool-30-1")),
            row("alice", "alice", 0, &token(31, "exchange", "pool-1-7")),
        ],
    );
    let mut coins = Open::new(7, &[30, 31], coin::FRONT, coin::LIST);
    let asked = asked_coins();
    reply(request_of(&asked, 30), OK, halves(30, 1));
    reply(
        request_of(&asked, 31),
        OK,
        psio::to_pssz(&Coin {
            svg: drawing("abc"),
            halves: Some(Halves { left: 1, right: 7 }),
        }),
    );
    assert!(!coins.again(), "nothing to show");
    assert!(kept_coins().iter().all(|kept| kept.token < 30));
}

/// The node answers a token's two lists whenever the open `groups` asks
/// for them, and refuses whatever else it asks; what the page is then
/// answered.
fn groups_answered(page: u64, groups: &Prepared, mine: &[String]) -> Value {
    loop {
        let asked = queries();
        if asked.is_empty() {
            return groups.read(&last(page).answer);
        }
        for (request, text) in asked {
            if text.contains("mine(user:") {
                reply(
                    request,
                    OK,
                    token_answer(&format!(r#"{},"headBlock":40"#, lists(mine))),
                );
            } else {
                reply(
                    request,
                    ERROR,
                    psio::to_pssz(&"refused: not now".to_string()),
                );
            }
        }
    }
}

/// Each row of "held for you": its other account, its name, its last mark.
fn held(said: &Value) -> Vec<(String, String, String)> {
    assert_eq!(said["errors"], Value::Null, "{said}");
    said["data"]["groups"]["heldForYou"]["rows"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| {
            (
                row["party"].as_str().unwrap().to_string(),
                row["name"].as_str().unwrap().to_string(),
                row["marks"]
                    .as_array()
                    .unwrap()
                    .last()
                    .map(|mark| mark["text"].as_str().unwrap().to_string())
                    .unwrap_or_default(),
            )
        })
        .collect()
}

/// WHAT AN APP CALLS THE ACCOUNT IT KEEPS FOR A PERSON is the app's to
/// say, and only the token's ISSUER is asked, where the person accepted a
/// token of it. The faults this catches: "Holding · type 16" (an app's
/// numbering in a row's name); any keeper asked (anybody can open a row
/// for a person: its plugin would run as them); a row that waits for the
/// name; the name asked again with every change, or after a reload.
#[test]
fn the_issuer_names_the_account_it_keeps_and_no_other_keeper_is_asked() {
    started();
    let groups = Prepared::new(GROUPS);
    let bond = token(5, "psi", "b2612201550");
    let bonds = [row_of("psi", "alice", 16, &bond, false)];
    let page = open(7, groups.request(r#"{"token":5,"rows":0}"#));
    // At once, by the wallet's own word for it; the type is a mark.
    assert_eq!(
        held(&groups_answered(page, &groups, &bonds)),
        [(
            "psi".to_string(),
            "Holding".to_string(),
            "Account type 16".to_string()
        )]
    );
    let asked = asked_of_apps(psibase_client_plugin::account_kinds::METHOD);
    assert_eq!(
        asked
            .iter()
            .map(|e: &Envelope| (e.to.as_str(), e.body.clone()))
            .collect::<Vec<_>>(),
        [("psi", psio::to_pssz(&()))],
        "psi is asked, with no argument"
    );
    // (And on the wallet's own, for no request it serves: as a coin is.)
    assert!(asked.iter().all(|e| e.on_behalf_of.is_none()), "{asked:?}");
    // psi's plugin answers: the open page is worded again by itself.
    reply(
        asked[0].request,
        OK,
        psio::to_pssz(&vec![
            AccountKind {
                kind: 16,
                name: "Auction account".to_string(),
            },
            AccountKind {
                kind: 17,
                name: "Vault".to_string(),
            },
        ]),
    );
    assert_eq!(
        held(&groups_answered(page, &groups, &bonds)),
        [(
            "psi".to_string(),
            "Auction account".to_string(),
            "Account type 16".to_string()
        )]
    );
    let kept = kept_rows("KeptKinds");
    assert_eq!(kept.len(), 1);
    let kinds = psio::from_pssz::<KeptKinds>(&kept[0].1).unwrap();
    assert_eq!(
        (kinds.user, kinds.app, kinds.kinds.len()),
        (account("alice"), account("psi"), 2)
    );

    // THE TOKEN psi ITSELF: psi keeps some for her (its own name for
    // that), and so does the exchange, which is not this token's issuer
    // and is NOT ASKED. psi is not asked a second time.
    let psi = token(1, "psi", "psi");
    let of_psi = [
        row_of("alice", "alice", 0, &psi, false),
        row_of("exchange", "alice", 16, &psi, false),
        row_of("psi", "alice", 17, &psi, false),
    ];
    let page = open(8, groups.request(r#"{"token":1,"rows":0}"#));
    assert_eq!(
        held(&groups_answered(page, &groups, &of_psi)),
        [
            (
                "exchange".to_string(),
                "Holding".to_string(),
                "Account type 16".to_string()
            ),
            (
                "psi".to_string(),
                "Vault".to_string(),
                "Account type 17".to_string()
            ),
        ]
    );
    assert!(asked_of_apps(psibase_client_plugin::account_kinds::METHOD).is_empty());

    // A token of an issuer she accepted no token of: bob keeps it for
    // her, and bob is not asked.
    let pts = token(9, "bob", "pts");
    let page = open(9, groups.request(r#"{"token":9,"rows":0}"#));
    assert_eq!(
        held(&groups_answered(
            page,
            &groups,
            &[row_of("bob", "alice", 16, &pts, false)]
        )),
        [(
            "bob".to_string(),
            "Holding".to_string(),
            "Account type 16".to_string()
        )]
    );
    assert!(asked_of_apps(psibase_client_plugin::account_kinds::METHOD).is_empty());

    // THE PLUGIN IS LOADED AGAIN: the device kept psi's names; psi is
    // not asked, and the row is named with the first answer.
    tokens_client_plugin::state::as_new();
    started();
    let page = open(7, groups.request(r#"{"token":5,"rows":0}"#));
    assert_eq!(
        held(&groups_answered(page, &groups, &bonds))[0].1,
        "Auction account"
    );
    assert!(asked_of_apps(psibase_client_plugin::account_kinds::METHOD).is_empty());
}

fn kept_for_the_page(name: &str, bytes: &[u8]) {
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
/// the same answer. Three tokens: psi, drawn by psi's plugin; bob's
/// points, of an issuer she accepted no token of (no coin); and a pool's
/// share, whose coin is the halves of psi's and of gold's, the first
/// drawn and the second not answered yet.
#[test]
fn the_pages_coins_query_and_its_answer() {
    let subscription = start();
    register(HASHED);
    let mut rows = alices();
    rows.push(row("alice", "alice", 0, &token(20, "exchange", "pool-1-7")));
    answered(subscription, &rows);

    let query = Prepared::new(COINS);
    let request = query.request(r#"{"tokens":[1,9,20],"side":0,"detail":0}"#);
    kept_for_the_page("coins.request", &request);
    let page = open(7, request);
    let asked = asked_coins();
    reply(request_of(&asked, 1), OK, drawn("111"));
    reply(request_of(&asked, 20), OK, halves(1, 7));
    let answered = last(page);
    let said = query.read(&answered.answer);
    assert_eq!(said["errors"], Value::Null, "{said}");
    assert_eq!(
        said["data"]["coins"],
        json!([
            { "token": 1, "svg": drawing("111"), "halves": [] },
            { "token": 9, "svg": "", "halves": [] },
            { "token": 20, "svg": "", "halves": [
                { "token": 1, "label": "psi", "svg": drawing("111") },
                { "token": 7, "label": format!("{HASHED}.gold"), "svg": "" },
            ] },
        ]),
        "{said}"
    );
    kept_for_the_page("coins.answer", &answered.answer);
}
