//! WHAT IS IN THE WALLET IS THE WALLET'S TO SAY, and the page's figure of it
//! ("In wallet") is the wallet's own live answer (`userBalances`, under the
//! read grant), never a figure this plugin read at a moment of its own
//! choosing: it follows the wallet with no press and no clock, in whichever
//! order the wallet's word and an action's own answer come, and it is the
//! signed-in person's and nobody else's.

mod common;
use common::*;
use ex_client_plugin::api::{state, Receipt};
use ex_client_plugin::seam_purse::{self, Said};
use serde_json::{json, Value};
use std::collections::BTreeMap;

const BALANCES: &str = "{ balances(tokens: [1, 2]) { token { id } wallet spot } }";
const PERMISSION: &str = "{ hasPermission(token: 1) { read } }";
const WALLET_TOKENS: &str = "{ walletTokens { token { id } wallet spot } }";

/// A person who holds two tokens in the wallet and nothing at the exchange (no market lists a token yet).
fn newcomer() -> Host {
    let mut host = Host::start();
    for token in [BASE, QUOTE] {
        host.chain
            .model
            .ledger
            .issue(&Address::wallet("dave"), token, 500_000_000, terms::OWN)
            .unwrap();
    }
    host.sign_in("dave");
    host
}

/// A view of the balances, and what it was told last.
struct Shown {
    query: Query,
    last: Value,
}

impl Shown {
    fn open(host: &mut Host, text: &str) -> Shown {
        let query = host.open(text);
        let last = host.latest(&query);
        Shown { query, last }
    }

    /// The newest answer (the one before, where the view was told nothing since).
    fn now(&mut self, host: &mut Host) -> &Value {
        if let Some((_, _, answer)) = host.answers(&self.query).pop() {
            self.last = answer["data"].clone();
        }
        &self.last
    }

    /// What the view is told is in the wallet, of BASE and of QUOTE (none: it is not told a figure).
    fn in_wallet(&mut self, host: &mut Host) -> [Option<u64>; 2] {
        let answer = self.now(host);
        [0, 1].map(|at| answer["balances"][at]["wallet"].as_u64())
    }

    /// What the view is told the exchange holds, of BASE and of QUOTE.
    fn spot(&mut self, host: &mut Host) -> [Option<u64>; 2] {
        let answer = self.now(host);
        [0, 1].map(|at| answer["balances"][at]["spot"].as_u64())
    }
}

fn market(base_amount: u64, quote_amount: u64, fee_ppm: u32) -> Vec<u8> {
    // (The five older arguments alone: no short names.)
    psio::to_pssz(&(BASE, QUOTE, base_amount, quote_amount, fee_ppm))
}

fn applied(host: &mut Host, method: &str, body: Vec<u8>) {
    let receipt = host.intent(method, body);
    assert_eq!(receipt.state, state::APPLIED, "{method}: {receipt:?}");
}

fn own(host: &Host, person: &str, token: u32) -> u64 {
    host.chain
        .model
        .ledger
        .balance(&Address::wallet(person), token)
}

/// WHAT THE WALLET HAS NOT SAID YET IS WAITED FOR: a view is never told "may not be read" (no figure) of a wallet
/// that only has not answered yet, never a figure that is not the wallet's, and no view is told "not live"
/// meanwhile.
#[test]
fn a_figure_the_wallet_has_not_said_yet_is_waited_for_and_not_shown_as_one_that_may_not_be_read() {
    let mut host = newcomer();
    host.wallet.slow = true;
    let permission = host.open("{ hasPermission { read } }");
    assert!(host.followed(&permission));
    let query = host.open(BALANCES);
    assert_eq!(host.wallet.own_opened, vec![vec![BASE, QUOTE]]);
    assert_eq!(
        host.answers(&query).len(),
        0,
        "the wallet has only said that it has not read them yet"
    );
    assert!(
        host.followed(&permission),
        "a wallet that has not answered yet is not one that is not followed"
    );
    host.wallet.slow = false;
    host.wallet_decided();
    let answers = host.answers(&query);
    assert!(!answers.is_empty());
    for (_, _, answer) in &answers {
        let rows = answer["data"]["balances"]
            .as_array()
            .unwrap_or_else(|| panic!("the balances: {answer}"));
        assert!(
            rows.iter()
                .all(|row| row["wallet"] == json!(500_000_000u64)),
            "{answer}"
        );
    }
    assert!(host.followed(&query) && host.followed(&permission));
}

/// A WALLET THAT CANNOT SAY WHAT IS IN IT (its field fails, in words that are not the missing grant): no figure is
/// shown, what the exchange holds is shown all the same, the answer says it is not followed, and nothing asks
/// again by itself. A navigation asks again, once.
#[test]
fn a_figure_the_wallet_could_not_say_is_not_shown_and_is_asked_again_by_a_navigation() {
    let mut host = newcomer();
    host.wallet.fail_own = Some("the wallet's tables could not be read".into());
    let mut balances = Shown::open(&mut host, BALANCES);
    assert_eq!(
        (balances.in_wallet(&mut host), balances.spot(&mut host)),
        ([None, None], [Some(0), Some(0)])
    );
    assert!(!host.followed(&balances.query));
    host.block();
    host.block_after(600);
    host.wait(3_600_000);
    assert_eq!(
        host.wallet.own_opened.len(),
        1,
        "nothing asks the wallet again by itself"
    );
    host.wallet.fail_own = None;
    let other = host.open(PERMISSION);
    assert_eq!(
        balances.in_wallet(&mut host),
        [Some(500_000_000), Some(500_000_000)]
    );
    assert!(host.followed(&balances.query));
    assert_eq!(
        (host.wallet.own_opened.len(), host.wallet.own_lives.len()),
        (2, 1)
    );
    host.close(other);
}

/// THE ORDER MET ON A NODE. A market is paid in from the wallet. The exchange's plugin hears the block and, for
/// the market's new tokens, opens its query of the exchange balances anew, which the wallet answers by reading
/// the node; the wallet's own tables, which its figures of the person's balances are from, have that block only
/// afterwards, and then no exchange balance moves again. THE WALLET'S ANSWER COMES AFTER THE ACTION'S OWN, and
/// after everything the exchange's plugin does at that block: the figure is the wallet's own all the same, with
/// no press and no clock. The same after a deposit, a withdrawal, and a market made where both rows at the
/// exchange stand at nothing before and after (no exchange balance moves at all).
#[test]
fn a_market_paid_in_from_the_wallet_is_seen_in_the_wallets_figure_though_the_wallet_hears_the_block_last(
) {
    let mut host = newcomer();
    host.wallet_behind();
    host.wallet.late = true;
    let mut balances = Shown::open(&mut host, BALANCES);
    assert_eq!(
        balances.in_wallet(&mut host),
        [Some(500_000_000), Some(500_000_000)]
    );
    applied(
        &mut host,
        "create_market",
        market(10_000_000, 2_000_000, 3000),
    );
    // The action is applied and answered; this wallet has not heard its block: the figure is what its tables say.
    assert_eq!(
        balances.in_wallet(&mut host),
        [Some(500_000_000), Some(500_000_000)],
        "this wallet is behind until the block's events"
    );
    host.block();
    assert_eq!(
        own(&host, "dave", BASE),
        490_000_000,
        "the chain has the payment"
    );
    assert_eq!(
        balances.in_wallet(&mut host),
        [Some(490_000_000), Some(498_000_000)],
        "the figure of before, after the wallet heard the block"
    );
    // (And it stays so: nothing that follows takes it back.)
    host.block();
    assert_eq!(
        balances.in_wallet(&mut host),
        [Some(490_000_000), Some(498_000_000)]
    );
    // A deposit, and a withdrawal of a part of it: each the same.
    applied(
        &mut host,
        "deposit",
        psio::to_pssz(&(BASE, 12_345u64, "SPOT".to_string(), None::<u32>, false)),
    );
    host.block();
    assert_eq!(
        (
            balances.in_wallet(&mut host)[0],
            balances.spot(&mut host)[0]
        ),
        (Some(490_000_000 - 12_345), Some(12_345))
    );
    applied(&mut host, "withdraw", psio::to_pssz(&(BASE, 12_345u64)));
    host.block();
    assert_eq!(
        (balances.in_wallet(&mut host), balances.spot(&mut host)),
        ([Some(490_000_000), Some(498_000_000)], [Some(0), Some(0)])
    );
    // A MARKET PAID IN WHOLE FROM THE WALLET WHERE BOTH ROWS AT THE EXCHANGE STAND AT NOTHING ALREADY: nothing at
    // the exchange moves (nothing before, nothing after), and the query of the exchange balances is opened anew
    // for the new market's share token before the wallet's tables have the block.
    applied(&mut host, "create_market", market(1_000_000, 200_000, 4000));
    host.block();
    assert_eq!(
        (balances.in_wallet(&mut host), balances.spot(&mut host)),
        ([Some(489_000_000), Some(497_800_000)], [Some(0), Some(0)])
    );
    // No call read a figure, and no clock was asked: the one query on the wallet said them all.
    assert_eq!(
        host.wallet.own_opened,
        vec![vec![BASE, QUOTE]],
        "{:?}",
        host.wallet.calls
    );
    assert!(host.slept.is_empty(), "{:?}", host.slept);
}

/// THE WALLET'S ANSWER COMES BEFORE THE ACTION'S OWN: the chain has the transaction, the block's events and the
/// wallet's word of it reach the plugin, and only then is the intent answered. The figure is the wallet's when
/// the wallet says it, and the action's answer takes nothing back.
#[test]
fn the_wallets_figure_that_comes_before_the_actions_own_answer_is_shown_and_stays() {
    let mut host = newcomer();
    host.wallet_behind();
    let mut balances = Shown::open(&mut host, BALANCES);
    assert_eq!(
        balances.in_wallet(&mut host),
        [Some(500_000_000), Some(500_000_000)]
    );
    host.hold_reply = true;
    let request = host.send(
        "ex",
        VIEW,
        "create_market",
        market(10_000_000, 2_000_000, 3000),
    );
    assert_eq!(
        (
            host.applied.len(),
            host.held_out(),
            host.replies.contains_key(&request)
        ),
        (1, 1, false),
        "the chain has it; the plugin is not told yet"
    );
    host.block();
    assert_eq!(
        balances.in_wallet(&mut host),
        [Some(490_000_000), Some(498_000_000)],
        "the wallet said it while the action's answer was on its way"
    );
    host.answer_held();
    let receipt: Receipt = psio::from_pssz(
        &host
            .replies
            .remove(&request)
            .expect("the intent's answer")
            .body,
    )
    .unwrap();
    assert_eq!(receipt.state, state::APPLIED, "{receipt:?}");
    assert_eq!(
        balances.in_wallet(&mut host),
        [Some(490_000_000), Some(498_000_000)]
    );
    host.block();
    host.block();
    assert_eq!(
        balances.in_wallet(&mut host),
        [Some(490_000_000), Some(498_000_000)]
    );
    assert_eq!(host.wallet.own_opened.len(), 1);
}

/// THE PERSON'S OTHER DEVICE PAYS FROM THE WALLET, and is paid: no action at the exchange, none of this plugin's,
/// nothing the exchange holds moves. The figure follows the wallet's own answer; the plugin asks nobody for it.
#[test]
fn the_figure_follows_the_wallets_own_answer_with_no_action_at_the_exchange() {
    let mut host = newcomer();
    host.wallet_behind();
    let mut balances = Shown::open(&mut host, BALANCES);
    assert_eq!(
        balances.in_wallet(&mut host),
        [Some(500_000_000), Some(500_000_000)]
    );
    host.block();
    let (calls, opened) = (host.wallet.calls.clone(), host.wallet.opened.clone());
    host.reads_taken();
    host.subscribed_taken();
    // On another device: 1 234 of BASE to carol.
    host.chain
        .model
        .ledger
        .transfer(
            "dave",
            BASE,
            &Address::wallet("dave"),
            &Address::wallet("carol"),
            1_234,
            0,
        )
        .expect("the person's own payment");
    assert_eq!(
        balances.in_wallet(&mut host),
        [Some(500_000_000), Some(500_000_000)],
        "the wallet has not heard of it"
    );
    host.block();
    assert_eq!(
        balances.in_wallet(&mut host),
        [Some(500_000_000 - 1_234), Some(500_000_000)]
    );
    // And carol pays 77 of QUOTE back.
    host.chain
        .model
        .ledger
        .transfer(
            "carol",
            QUOTE,
            &Address::wallet("carol"),
            &Address::wallet("dave"),
            77,
            0,
        )
        .expect("carol's payment");
    host.block();
    assert_eq!(
        balances.in_wallet(&mut host),
        [Some(500_000_000 - 1_234), Some(500_000_077)]
    );
    // NOBODY WAS ASKED: no call to the wallet, no query opened on it, no read of the node, no subscription, no
    // clock, no transaction. The wallet said it on the one query that was open.
    assert_eq!(
        (
            host.wallet.calls.clone(),
            host.wallet.opened.clone(),
            host.wallet.own_opened.clone()
        ),
        (calls, opened, vec![vec![BASE, QUOTE]])
    );
    assert_eq!(
        (host.reads_taken(), host.subscribed_taken()),
        (Vec::<String>::new(), Vec::<String>::new())
    );
    assert!(
        host.slept.is_empty() && host.applied.is_empty(),
        "{:?} {:?}",
        host.slept,
        host.applied
    );
    assert_eq!(balances.spot(&mut host), [Some(0), Some(0)]);
}

/// A MARKET THAT TAKES ALL THAT IS IN THE WALLET of both tokens: nothing is left in either, nothing is left at the
/// exchange beside the pool (both rows there opened and standing at nothing), and the figure is 0 of each: not
/// what it was, and not "may not be read".
#[test]
fn a_market_that_takes_all_that_is_in_the_wallet_leaves_the_figure_at_nothing_of_both() {
    let mut host = newcomer();
    host.wallet_behind();
    host.wallet.late = true;
    let mut balances = Shown::open(&mut host, BALANCES);
    assert_eq!(
        (balances.in_wallet(&mut host), balances.spot(&mut host)),
        ([Some(500_000_000), Some(500_000_000)], [Some(0), Some(0)])
    );
    applied(
        &mut host,
        "create_market",
        market(500_000_000, 500_000_000, 3000),
    );
    host.block();
    assert_eq!(
        (own(&host, "dave", BASE), own(&host, "dave", QUOTE)),
        (0, 0),
        "the chain: all of both went into the pool"
    );
    assert_eq!(
        (balances.in_wallet(&mut host), balances.spot(&mut host)),
        ([Some(0), Some(0)], [Some(0), Some(0)])
    );
    host.block();
    assert_eq!(balances.in_wallet(&mut host), [Some(0), Some(0)]);
}

/// ANOTHER PERSON, AND NOBODY. Home tells the plugin who is signed in while it runs. What was in the wallet of
/// the person before is not shown to the next one: not what was held, and not an answer of the wallet's that was
/// on its way for the person before and arrives afterwards. The wallet's query for the person before is
/// withdrawn. With nobody signed in no figure is shown and the wallet is asked nothing.
#[test]
fn another_person_or_nobody_is_not_shown_what_was_in_the_wallet_of_the_person_before() {
    let mut host = newcomer();
    let mut balances = Shown::open(&mut host, BALANCES);
    let mut permission = Shown::open(&mut host, PERMISSION);
    assert_eq!(
        balances.in_wallet(&mut host),
        [Some(500_000_000), Some(500_000_000)]
    );
    assert_eq!(
        permission.now(&mut host)["hasPermission"]["read"],
        json!(true)
    );
    // dave's wallet moves (another device); the wallet's answer of it is on its way when alice signs in here.
    host.chain
        .model
        .ledger
        .transfer(
            "dave",
            BASE,
            &Address::wallet("dave"),
            &Address::wallet("carol"),
            1_234,
            0,
        )
        .expect("the person's own payment");
    host.chain
        .model
        .ledger
        .transfer(
            "alice",
            QUOTE,
            &Address::wallet("alice"),
            &Address::wallet("carol"),
            5,
            0,
        )
        .expect("alice's own payment");
    host.becomes("alice");
    assert_eq!(
        balances.in_wallet(&mut host),
        [Some(500_000_000), Some(500_000_000 - 5)],
        "alice's own, not dave's 499 998 766"
    );
    // (dave's query; then hers, opened by the view that asked first and widened by the next.)
    assert_eq!(
        (
            host.wallet.own_opened.first(),
            host.wallet.own_opened.last()
        ),
        (Some(&vec![BASE, QUOTE]), Some(&vec![BASE, QUOTE])),
        "{:?}",
        host.wallet.own_opened
    );
    assert!(host.wallet.own_opened.len() > 1, "a query of her own");
    assert_eq!(
        host.wallet.own_lives.len(),
        1,
        "dave's is withdrawn, and one of hers stands"
    );
    // dave's wallet moves again: nothing of it reaches her views.
    host.chain
        .model
        .ledger
        .transfer(
            "dave",
            QUOTE,
            &Address::wallet("dave"),
            &Address::wallet("carol"),
            999,
            0,
        )
        .expect("the person's own payment");
    host.block();
    assert_eq!(
        balances.in_wallet(&mut host),
        [Some(500_000_000), Some(500_000_000 - 5)]
    );
    // SIGNED OUT, with an answer for alice on its way: no figure is shown, and the wallet's query is withdrawn.
    host.chain
        .model
        .ledger
        .transfer(
            "alice",
            BASE,
            &Address::wallet("alice"),
            &Address::wallet("carol"),
            42,
            0,
        )
        .expect("alice's own payment");
    host.becomes("");
    let nobody = host.latest_response(&balances.query);
    assert!(
        nobody["data"]["balances"].is_null()
            && !nobody.to_string().contains("499999958")
            && !nobody.to_string().contains("500000000"),
        "{nobody}"
    );
    assert!(
        host.wallet.own_lives.is_empty() && host.wallet.lives.is_empty(),
        "nobody's balances are asked"
    );
    let opened = host.wallet.own_opened.len();
    host.block();
    assert_eq!(host.wallet.own_opened.len(), opened);
    // A PERSON WHO HAS NOT LET THE EXCHANGE READ signs in after one who had: the grant of the person before is
    // not theirs, and neither is a figure.
    host.wallet.read = None;
    host.becomes("bob");
    assert_eq!(balances.in_wallet(&mut host), [None, None]);
    assert_eq!(
        permission.now(&mut host)["hasPermission"]["read"],
        json!(false)
    );
}

/// THE READ GRANT GIVEN ON THE WALLET'S OWN PAGE (the exchange's plugin asked for nothing): the wallet answers the
/// query that is open on it, by itself, and the figure is there with no press on the exchange's page. Taken back
/// the same way, the figure is gone. A query asks the person nothing.
#[test]
fn the_grant_given_in_the_wallet_brings_the_figure_by_itself_and_taken_back_it_is_gone() {
    let mut host = newcomer();
    host.wallet.read = None;
    let mut balances = Shown::open(&mut host, BALANCES);
    let mut permission = Shown::open(&mut host, PERMISSION);
    assert_eq!(balances.in_wallet(&mut host), [None, None]);
    assert_eq!(
        permission.now(&mut host)["hasPermission"]["read"],
        json!(false)
    );
    // The query stands though it may not read: it is the wallet's to answer when it may.
    assert_eq!(
        (host.wallet.own_opened.clone(), host.wallet.own_lives.len()),
        (vec![vec![BASE, QUOTE]], 1)
    );
    host.block();
    let calls = host.wallet.calls.clone();
    host.wallet.read = Some(true);
    host.wallet_decided();
    assert_eq!(
        balances.in_wallet(&mut host),
        [Some(500_000_000), Some(500_000_000)]
    );
    assert_eq!(
        permission.now(&mut host)["hasPermission"]["read"],
        json!(true)
    );
    assert_eq!(
        host.wallet.calls, calls,
        "the plugin asked the wallet nothing: not to read, not for another query"
    );
    assert!(host.wallet.asked.is_empty(), "and the person nothing");
    // Taken back in the wallet: what was shown is not shown any more.
    host.wallet.read = Some(false);
    host.wallet_decided();
    assert_eq!(balances.in_wallet(&mut host), [None, None]);
    assert_eq!(
        permission.now(&mut host)["hasPermission"]["read"],
        json!(false)
    );
    assert_eq!(host.wallet.calls, calls);
}

/// THE WALLET ENDED THE QUERY (its plugin was started again): what was said stands, the answer says it is not
/// followed, and nothing asks again by itself. The person's own navigation asks again, once.
#[test]
fn a_query_of_the_wallet_that_ended_leaves_the_figure_not_live_until_the_person_navigates() {
    let mut host = newcomer();
    let mut balances = Shown::open(&mut host, BALANCES);
    assert_eq!(
        balances.in_wallet(&mut host),
        [Some(500_000_000), Some(500_000_000)]
    );
    assert!(host.followed(&balances.query));
    // (Its query of what is in the wallet alone: the one of the exchange balances stands, and is followed.)
    host.end_own_lives("the wallet's plugin ended the query");
    assert!(
        !host.followed(&balances.query),
        "what is shown is not live, and says so"
    );
    host.chain
        .model
        .ledger
        .transfer(
            "dave",
            BASE,
            &Address::wallet("dave"),
            &Address::wallet("carol"),
            1_234,
            0,
        )
        .expect("the person's own payment");
    host.block();
    host.block_after(600);
    host.wait(3_600_000);
    assert_eq!(
        host.wallet.own_opened.len(),
        1,
        "nothing asks the wallet again by itself"
    );
    assert_eq!(
        balances.in_wallet(&mut host),
        [Some(500_000_000), Some(500_000_000)]
    );
    // A view opens a query (a navigation): the wallet is asked again, once, and the figure is its own.
    let other = host.open(PERMISSION);
    assert_eq!(
        balances.in_wallet(&mut host),
        [Some(500_000_000 - 1_234), Some(500_000_000)]
    );
    assert!(host.followed(&balances.query));
    assert_eq!(
        (host.wallet.own_opened.len(), host.wallet.own_lives.len()),
        (2, 1)
    );
    assert_eq!(
        host.wallet.opened.len(),
        1,
        "the query that stood was not touched"
    );
    host.close(other);
}

/// WHERE THE NODE SENDS THE WALLET NO EVENTS the wallet says so, and the figure is "not live": nothing asks on a
/// clock. The person's own applied action opens the wallet's query anew, once.
#[test]
fn where_the_wallet_is_sent_no_events_the_figure_is_asked_again_only_on_the_persons_action() {
    let mut host = newcomer();
    host.follows = false;
    let mut balances = Shown::open(&mut host, BALANCES);
    assert_eq!(
        balances.in_wallet(&mut host),
        [Some(500_000_000), Some(500_000_000)]
    );
    assert!(
        !host.followed(&balances.query),
        "the wallet says it is not sent the node's events"
    );
    host.chain
        .model
        .ledger
        .transfer(
            "dave",
            BASE,
            &Address::wallet("dave"),
            &Address::wallet("carol"),
            1_234,
            0,
        )
        .expect("the person's own payment");
    host.block();
    host.block_after(600);
    host.wait(3_600_000);
    assert_eq!(host.wallet.own_opened.len(), 1);
    assert_eq!(
        balances.in_wallet(&mut host),
        [Some(500_000_000), Some(500_000_000)]
    );
    assert!(host.slept.is_empty(), "{:?}", host.slept);
    applied(
        &mut host,
        "deposit",
        psio::to_pssz(&(QUOTE, 300u64, "SPOT".to_string(), None::<u32>, false)),
    );
    assert_eq!(
        balances.in_wallet(&mut host),
        [Some(500_000_000 - 1_234), Some(500_000_000 - 300)]
    );
    assert_eq!(
        (host.wallet.own_opened.len(), host.wallet.own_lives.len()),
        (2, 1)
    );
}

/// WHICH TOKENS THE WALLET LISTS has no live answer for another app: a view that shows the list has it read
/// again when the wallet says that what is in the wallet moved (not at the action, which may be before the
/// wallet heard the block). A token that came into the wallet is in the list then, with its figure.
#[test]
fn a_token_that_comes_into_the_wallet_is_in_the_list_when_the_wallet_says_what_is_there() {
    let mut host = Host::start();
    for token in [BASE, QUOTE] {
        host.chain
            .model
            .ledger
            .issue(&Address::wallet("dave"), token, 500_000_000, terms::OWN)
            .unwrap();
    }
    // (The third token dave has at the exchange only: the wallet has no line of it.)
    host.chain
        .model
        .ledger
        .issue(&Address::spot("dave"), OTHER, 1_000, terms::SPOT)
        .unwrap();
    host.sign_in("dave");
    host.wallet_behind();
    host.wallet.late = true;
    let mut balances = Shown::open(
        &mut host,
        "{ balances(tokens: [1, 2, 3]) { token { id } wallet spot } }",
    );
    let mut listed = Shown::open(&mut host, WALLET_TOKENS);
    let lines = |listed: &mut Shown, host: &mut Host| -> Vec<(u64, u64)> {
        listed.now(host)["walletTokens"]
            .as_array()
            .expect("the list")
            .iter()
            .map(|l| {
                (
                    l["token"]["id"].as_u64().unwrap(),
                    l["wallet"].as_u64().unwrap(),
                )
            })
            .collect()
    };
    let reads = |host: &Host| {
        host.wallet
            .calls
            .iter()
            .filter(|c| *c == "balances_of_user")
            .count()
    };
    assert_eq!(
        (lines(&mut listed, &mut host), reads(&host)),
        (vec![(1, 500_000_000), (2, 500_000_000)], 1)
    );
    assert_eq!(
        balances.now(&mut host)["balances"][2],
        json!({ "token": { "id": 3 }, "wallet": 0, "spot": 1_000 })
    );
    // 400 of it home, from the exchange.
    applied(&mut host, "withdraw", psio::to_pssz(&(OTHER, 400u64)));
    assert_eq!(
        (lines(&mut listed, &mut host), reads(&host)),
        (vec![(1, 500_000_000), (2, 500_000_000)], 1),
        "this wallet has not heard the block: its list is not asked for"
    );
    host.block();
    assert_eq!(
        (lines(&mut listed, &mut host), reads(&host)),
        (vec![(1, 500_000_000), (2, 500_000_000), (3, 400)], 2)
    );
    // A block that moves nothing in the wallet reads nothing; neither does a view that does not show the list.
    host.block();
    host.close(listed.query);
    host.chain
        .model
        .ledger
        .transfer(
            "dave",
            BASE,
            &Address::wallet("dave"),
            &Address::wallet("carol"),
            1,
            0,
        )
        .expect("the person's own payment");
    host.block();
    assert_eq!(balances.in_wallet(&mut host)[0], Some(499_999_999));
    assert_eq!(reads(&host), 2);
}

#[test]
fn the_wallets_answer_of_what_is_in_the_wallet_is_read_by_the_query_prepared_against_its_own_schema(
) {
    // The request the plugin sends, answered by the played wallet (which holds it to the definitions it was
    // prepared against): a figure a token asked, in the order asked; a number that is no token's has none.
    let request = seam_purse::request(&[QUOTE, 99, BASE]).unwrap();
    assert_eq!(wallet_own_tokens(&request), Some(vec![QUOTE, 99, BASE]));
    let one = |units: u64, text: &str| tokens_client_api::OneBalance {
        units,
        text: text.into(),
        // Not asked by the exchange's request: null, the wallet's "cannot say".
        waiting: None,
        waiting_text: None,
    };
    let own = BTreeMap::from([
        (BASE, one(1_000_000_077, "100000.0077")),
        (QUOTE, one(0, "0")),
    ]);
    assert_eq!(
        seam_purse::read(
            &[QUOTE, 99, BASE],
            &wallet_own_answer(&request, true, Some(Ok(own)))
        ),
        Ok(Said::Figures(BTreeMap::from([
            (BASE, 1_000_000_077),
            (QUOTE, 0)
        ])))
    );
    // Not read yet: nothing is said. The person has not let the exchange read: THAT, in the wallet's own words
    // for it, and no failure. Anything else the wallet fails with: its words.
    assert_eq!(
        seam_purse::read(&[QUOTE, 99, BASE], &wallet_own_answer(&request, true, None)),
        Ok(Said::NotYet)
    );
    assert_eq!(
        seam_purse::read(
            &[QUOTE, 99, BASE],
            &wallet_own_answer(&request, true, Some(Err(NOT_GRANTED.into())))
        ),
        Ok(Said::NotGranted)
    );
    assert_eq!(
        seam_purse::read(
            &[QUOTE, 99, BASE],
            &wallet_own_answer(&request, false, None)
        ),
        Err("not-signed-in".to_string())
    );
    assert_eq!(
        seam_purse::read(
            &[QUOTE, 99, BASE],
            &wallet_own_answer(&request, true, Some(Err("no".into())))
        ),
        Err("no".to_string())
    );
    // An answer that is not of the tokens asked, a wallet whose `userBalances` is defined otherwise, a refusal,
    // bytes that are no answer: said, never a figure.
    assert!(seam_purse::read(
        &[QUOTE, BASE],
        &wallet_own_answer(&request, true, Some(Ok(BTreeMap::new())))
    )
    .is_err());
    assert_eq!(
        seam_purse::read(&[BASE], &[2]),
        Err(ex_client_plugin::seam_held::OTHER_WALLET.to_string())
    );
    assert_eq!(
        seam_purse::read(&[BASE], b"\x01refused"),
        Err("refused".to_string())
    );
    assert!(seam_purse::read(&[BASE], &[9, 9]).is_err());
    // A query of the exchange balances selects no `userBalances`, and the other way round.
    assert_eq!(
        wallet_own_tokens(&ex_client_plugin::seam_held::request(&[BASE]).unwrap()),
        None
    );
    assert_eq!(wallet_live_tokens(&request), Vec::<u32>::new());
    // More than the wallet's hundred is the field's failure, in its words.
    let many: Vec<u32> = (1..=101).collect();
    assert!(seam_purse::read(
        &many,
        &wallet_own_answer(
            &seam_purse::request(&many).unwrap(),
            true,
            Some(Ok(BTreeMap::new()))
        )
    )
    .unwrap_err()
    .contains("at most 100 tokens"));
}
