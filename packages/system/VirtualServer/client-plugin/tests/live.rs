//! The Resources app's live queries (`live`, gofractally/psibase#2583): a
//! query the app's own view opens is answered at once and again when its
//! answer changes, with nothing asked by the view in between and nothing
//! read because time passed.
//!
//! The broker's messages are delivered by hand (`rt::testing`); the node
//! and the wallet's plugin are played by the test, which therefore sees
//! every read the plugin makes.

mod live_host;

use live_host::*;
use psibase_client_plugin::envelope::{ERROR, NEXT, OK};
use psibase_client_plugin::live::Live;

const FUEL: &str = "{ user fuel { enabled token balance capacity credit waiting } }";
const DISK: &str = "{ user holding { reserved inUse reservedText } seen { kinds diskText } }";
const NETWORK: &str = "{ overview { billing block spot } }";

const BILLING: &str = r#""getBillingConfig":{"enabled":true,"token":1}"#;
const HOLDING: &str = r#""billingToken":{"precision":4,"label":"psi"},"diskAccount":{"reserved":109800000,"paid":277900000,"accrued":0,"redeemable":0,"costBasis":"919.0260","costInUse":"2378.8240","avgCost":"8.3700","taken":1200000,"allowance":4194304,"surgePpm":0,"giveBackValue":"827.1234"},"diskState":{"spotPrice":"16.8200"},"diskParams":{"giveBackFeePpm":100000},"userResources":{"billingEvents":0},"getBillingConfig":{"historyPrice":100}"#;
const OVERVIEW: &str = r#""billingToken":{"precision":4,"label":"psi"},"networkPricing":{"billableUnit":1000,"pricePerUnit":9,"avgUsagePct":"1.0"},"cpuPricing":{"billableUnit":1000000,"pricePerUnit":7,"avgUsagePct":"2.0"},"diskState":{"capacity":1000000000,"used":5000000,"reserved":1000000,"poolBytes":0,"unpaid":0,"left":994000000,"spotPrice":"16.8200","surgeFee":"0.0000","surgePpm":0,"index":"16.8000","indexWindowBlocks":3600,"block":40}"#;

fn fuel_answer(balance: &str, escrow: &str) -> Vec<u8> {
    data(&format!(
        r#""userResources":{{"balance":"{balance}","escrow":"{escrow}"}},"newAccountFuel":"10.0000""#
    ))
}

/// Plays the node and the wallet until the plugin asks nothing more:
/// every query is answered by `node` (its words, or a refusal), the
/// wallet says the account's first fuel was 100.0000. Returns the queries
/// that were asked.
fn serve_with(node: &dyn Fn(&str) -> Result<Vec<u8>, String>) -> Vec<String> {
    let mut asked = Vec::new();
    for _ in 0..12 {
        let mut any = false;
        for e in asked_wallet("first_fuel") {
            any = true;
            reply(e.request, OK, psio::to_pssz(&"1000000".to_string()));
        }
        for (request, query) in queries() {
            any = true;
            match node(&query) {
                Ok(answer) => reply(request, OK, answer),
                Err(why) => reply(request, ERROR, psio::to_pssz(&why)),
            }
            asked.push(query);
        }
        if !any {
            break;
        }
    }
    asked
}

fn node(fuel: &'static str) -> impl Fn(&str) -> Result<Vec<u8>, String> {
    move |query: &str| {
        Ok(
            if query.contains("userResources(account") && query.contains("escrow") {
                fuel_answer(fuel, "0.0000")
            } else if query.contains("diskAccount") {
                data(HOLDING)
            } else if query.contains("networkPricing") {
                data(OVERVIEW)
            } else if query.contains("getBillingConfig") {
                data(BILLING)
            } else {
                return Err(format!("the test's node has no answer to {query}"));
            },
        )
    }
}

fn last(request: u64) -> Option<Live> {
    items(request).pop()
}

/// The faults this catches: the service's billing event not said to the
/// open queries (`live::billed` left out of `listen`: the page would show
/// the old fuel until the person did something); the event answered by
/// READING the fuel and the disk again (a query for every transaction of
/// an open page); a block with nothing of the account's answered again.
#[test]
fn the_fuel_and_the_disk_follow_the_billing_event_with_no_read_and_a_block_going_by_says_nothing() {
    let subscription = start("alice");
    let (fuel, disk) = (Prepared::new(FUEL), Prepared::new(DISK));
    let (a, b) = (open(7, fuel.request("{}")), open(8, disk.request("{}")));
    let asked = serve_with(&node("50.0000"));
    assert!(
        asked
            .iter()
            .any(|q| q.contains(r#"userResources(account: "alice")"#)),
        "{asked:?}"
    );
    assert_eq!(
        fuel.read(&last(a).expect("the fuel").answer)["data"]["fuel"],
        serde_json::json!({ "enabled": true, "token": 1, "balance": "500000", "capacity": "1000000", "credit": "500000", "waiting": "0" })
    );
    assert_eq!(
        disk.read(&last(b).expect("the disk").answer)["data"],
        serde_json::json!({ "user": "alice", "holding": { "reserved": 109800000, "inUse": 277900000, "reservedText": "109.8 MB" }, "seen": [] })
    );

    // The node's first word on the subscription, then a block with
    // nothing of alice's: nothing is read, and the answers are not said again.
    block(subscription, 40, vec![]);
    let followed = last(a).expect("followed now");
    assert!(followed.followed, "the node sends the plugin its events");
    items(b);
    block(subscription, 41, vec![]);
    assert!(queries().is_empty(), "a block is no reason to read");
    assert!(
        items(a).is_empty() && items(b).is_empty(),
        "an answer that did not change is not sent"
    );

    // A transaction alice paid for, made anywhere: 0.1 less credit, and
    // 2 MB of her reservation in use. The event says both.
    block(
        subscription,
        42,
        vec![billed(499_000, 2_000_000, 107_800_000, 279_900_000)],
    );
    assert!(
        queries().is_empty(),
        "the event is taken with no read: {:?}",
        queries()
    );
    let after = last(a).expect("the fuel after the transaction");
    assert_eq!(
        fuel.read(&after.answer)["data"]["fuel"],
        serde_json::json!({ "enabled": true, "token": 1, "balance": "499000", "capacity": "1000000", "credit": "499000", "waiting": "0" })
    );
    assert_eq!(after.block, 42);
    let said = disk.read(&last(b).expect("the disk after it").answer);
    assert_eq!(
        said["data"]["holding"],
        serde_json::json!({ "reserved": 107800000, "inUse": 279900000, "reservedText": "107.8 MB" })
    );
    assert_eq!(
        said["data"]["seen"].as_array().map(Vec::len),
        Some(1),
        "{said}"
    );

    // Let go: nothing more is said.
    withdraw(a);
    block(
        subscription,
        43,
        vec![billed(498_000, 0, 107_800_000, 279_900_000)],
    );
    assert!(items(a).is_empty(), "a withdrawn query is answered no more");
}

/// The fault this catches: a read that failed made again by itself with
/// every block or every other change (a page hammering a node that
/// refuses), or never (a "Try again" that tries nothing).
#[test]
fn a_failure_is_kept_in_words_and_the_read_is_made_again_when_the_query_is_opened_anew() {
    let subscription = start("alice");
    let fuel = Prepared::new(FUEL);
    let page = open(7, fuel.request("{}"));
    let refusing = |query: &str| {
        if query.contains("escrow") {
            Err("the node is not answering".to_string())
        } else {
            node("50.0000")(query)
        }
    };
    serve_with(&refusing);
    let said = fuel.read(&last(page).expect("the failure").answer);
    assert_eq!(said["data"]["fuel"], serde_json::Value::Null);
    assert!(
        said["errors"][0]["message"]
            .as_str()
            .unwrap()
            .contains("the node is not answering"),
        "{said}"
    );
    // Blocks go by: the failure stands, and nothing is asked.
    block(subscription, 40, vec![]);
    block(subscription, 41, vec![]);
    assert!(
        queries().is_empty(),
        "a failed read is not made again by itself"
    );
    // The page's "Try again": the query is opened anew, and the read is made.
    withdraw(page);
    let again = open(9, fuel.request("{}"));
    let asked = serve_with(&node("50.0000"));
    assert!(asked.iter().any(|q| q.contains("escrow")), "{asked:?}");
    assert_eq!(
        fuel.read(&last(again).expect("the fuel").answer)["data"]["fuel"]["balance"],
        "500000"
    );
}

const DENIED: &str = "permission denied: 'alice' must authorize your app to make this query.";

/// The service's answer to a query of which it refuses a field. `whole`:
/// as a service that parsed query text itself wrote it, all of `data`
/// null. Otherwise as one that answers compiled queries writes it
/// (gofractally/psibase#3079): the refused fields null beside their
/// errors, and the others answered. (For the disk that is the answer
/// recorded from a chain to this plugin's own question, asked for an
/// account that had not allowed it; the fuel's is written after it.)
fn refused(whole: bool, query: &str) -> Vec<u8> {
    let error = |path: &str| {
        format!(
            r#"{{"message":"{DENIED}","locations":[{{"line":1,"column":42}}],"path":["{path}"]}}"#
        )
    };
    let said = if whole {
        format!(r#"{{"data":null,"errors":[{}]}}"#, error("userResources"))
    } else if query.contains("diskAccount") {
        format!(
            r#"{{"data":{{"billingToken":{{"precision":4,"label":"psi"}},"diskAccount":null,"diskState":{{"spotPrice":"2630.3724"}},"diskParams":{{"giveBackFeePpm":100000}},"userResources":null,"getBillingConfig":{{"historyPrice":0}}}},"errors":[{},{}]}}"#,
            error("diskAccount"),
            error("userResources")
        )
    } else {
        format!(
            r#"{{"data":{{"userResources":null,"newAccountFuel":"10.0000"}},"errors":[{}]}}"#,
            error("userResources")
        )
    };
    psio::to_pssz(&said.into_bytes())
}

/// The fault this catches: a field the service REFUSED taken for an
/// account with nothing, because the answer has a `data` to read (no
/// fuel, no disk, where the truth is "you may not ask"). The view is told
/// the refusal in the service's words, for the fuel and for the disk, in
/// either way a refusal is written; never a figure.
#[test]
fn a_field_the_service_refuses_is_said_as_its_refusal_and_never_as_a_figure() {
    start("alice");
    let (fuel, disk) = (Prepared::new(FUEL), Prepared::new(DISK));
    for (n, whole) in [(0, true), (1, false)] {
        let refusing = |query: &str| {
            if query.contains("userResources(account") {
                Ok(refused(whole, query))
            } else {
                node("50.0000")(query)
            }
        };
        let (a, b) = (
            open(7 + 2 * n, fuel.request("{}")),
            open(8 + 2 * n, disk.request("{}")),
        );
        let asked = serve_with(&refusing);
        assert!(
            asked.iter().any(|q| q.contains("escrow"))
                && asked.iter().any(|q| q.contains("diskAccount")),
            "{asked:?}"
        );
        for (what, said) in [
            ("fuel", fuel.read(&last(a).expect("the fuel").answer)),
            ("holding", disk.read(&last(b).expect("the disk").answer)),
        ] {
            assert_eq!(said["data"][what], serde_json::Value::Null, "{said}");
            assert_eq!(
                said["errors"][0]["message"],
                format!("the resource service: {DENIED}"),
                "{what}, the whole of data null: {whole}"
            );
        }
        withdraw(a);
        withdraw(b);
    }
}

/// The fault this catches: what was read for one account answered to the
/// next one signed in at the same client (`evaluate` keeping its reads
/// across accounts): bob would be shown alice's fuel.
#[test]
fn another_account_is_never_answered_with_what_was_read_for_the_one_before() {
    start("alice");
    let fuel = Prepared::new(FUEL);
    let page = open(7, fuel.request("{}"));
    serve_with(&node("50.0000"));
    assert_eq!(
        fuel.read(&last(page).unwrap().answer)["data"]["fuel"]["balance"],
        "500000"
    );
    // bob signs in at the same client; the query is still open.
    login("bob");
    let asked = serve_with(&node("7.0000"));
    // (Every answer since is bob's: nothing of alice's is said to bob.)
    let since = items(page);
    assert!(!since.is_empty());
    for item in &since {
        let said = fuel.read(&item.answer);
        assert_eq!(said["data"]["user"], "bob", "{said}");
        assert!(
            said["data"]["fuel"].is_null() || said["data"]["fuel"]["balance"] == "70000",
            "{said}"
        );
    }
    assert!(
        asked
            .iter()
            .any(|q| q.contains(r#"userResources(account: "bob")"#))
            && !asked.iter().any(|q| q.contains("alice")),
        "{asked:?}"
    );
    let said = fuel.read(&since.last().unwrap().answer);
    assert_eq!(said["data"]["fuel"]["balance"], "70000", "{said}");
}

/// The fault this catches: a refill made by somebody else (a transfer
/// into the account's fuel escrow, which is the token service's and no
/// event of this service says) not shown until the person acts; or the
/// fuel read again with every answer of the wallet's, changed or not.
#[test]
fn a_refill_made_elsewhere_is_the_wallets_word_and_the_fuel_is_read_again_once() {
    start("alice");
    let fuel = Prepared::new(FUEL);
    let page = open(7, fuel.request("{}"));
    serve_with(&node("50.0000"));
    // The plugin opened ONE live query of the wallet's plugin: what this
    // app holds for alice in the billing token.
    let watch = asked_wallet("live");
    assert_eq!(watch.len(), 1, "one live query of the wallet's");
    assert_eq!(
        fuel.read(&last(page).unwrap().answer)["data"]["fuel"]["balance"],
        "500000"
    );
    let item = |answer: &[u8]| {
        psio::to_pssz(&Live {
            block: 41,
            pending: false,
            followed: true,
            answer: answer.to_vec(),
        })
    };
    // The wallet's first answer, and the same again: nothing is read.
    reply(watch[0].request, NEXT, item(b"escrow: 0"));
    reply(watch[0].request, NEXT, item(b"escrow: 0"));
    assert!(queries().is_empty(), "the escrow did not change");
    // bob gave alice 25 of fuel: the wallet's answer differs.
    reply(watch[0].request, NEXT, item(b"escrow: 250000"));
    let asked = serve_with(&|query: &str| {
        if query.contains("escrow") {
            Ok(fuel_answer("75.0000", "25.0000"))
        } else {
            node("0")(query)
        }
    });
    assert_eq!(
        asked.iter().filter(|q| q.contains("escrow")).count(),
        1,
        "{asked:?}"
    );
    assert_eq!(
        fuel.read(&last(page).expect("the fuel after the refill").answer)["data"]["fuel"],
        serde_json::json!({ "enabled": true, "token": 1, "balance": "750000", "capacity": "1000000", "credit": "500000", "waiting": "250000" })
    );
    assert!(
        asked_wallet("live").is_empty(),
        "the wallet's query is opened once"
    );
}

/// The fault this catches: the service's block event not put into what
/// the open queries select (the tiles would stand still), or answered by
/// a query of the node each block.
#[test]
fn the_networks_figures_follow_the_services_block_event_with_no_read() {
    let subscription = start("alice");
    let network = Prepared::new(NETWORK);
    let page = open(7, network.request("{}"));
    serve_with(&node("50.0000"));
    assert_eq!(
        network.read(&last(page).expect("the overview").answer)["data"]["overview"],
        serde_json::json!({ "billing": true, "block": 40, "spot": "16.8200" })
    );
    block(subscription, 40, vec![]);
    items(page);
    block(subscription, 41, vec![summary(41, 17_0000)]);
    assert!(
        queries().is_empty(),
        "the block event is taken with no read"
    );
    assert_eq!(
        network.read(&last(page).expect("the overview of the next block").answer)["data"]
            ["overview"],
        serde_json::json!({ "billing": true, "block": 41, "spot": "17.0000" })
    );
}

/// The fault this catches: a live query opened by a page on another app's
/// origin, or by another app's plugin (the caller's check left out of
/// `serve`): it would be told the signed-in account's fuel and disk.
#[test]
fn only_this_apps_own_view_opens_a_live_query() {
    start("alice");
    let fuel = Prepared::new(FUEL);
    for (n, (from, origin)) in [
        ("shop/view", "shop"),
        ("shop", "shop"),
        ("shop", "vserver"),
        ("vserver/view", "shop"),
    ]
    .into_iter()
    .enumerate()
    {
        let page = open_as(20 + n as u64, from, origin, fuel.request("{}"));
        assert!(
            items(page).is_empty(),
            "{from} on {origin} is answered nothing"
        );
        assert!(
            ended(page).is_some_and(|why| why.contains("own view")),
            "{from} on {origin}: {:?}",
            ended(page)
        );
        assert!(queries().is_empty() && asked_wallet("first_fuel").is_empty());
    }
}

const HOME_FUEL: &str = "{ user fuel { enabled token balance capacity } }";

/// What the dock's fuel bar selects, alone, by a view that never asks for
/// the account's disk. The faults this catches: the billing event said on
/// only once the disk was read (the gate the old `billed` event of the
/// plugin has: `said_in`, known after `holding()`), so that a view which
/// shows the fuel alone is told nothing; and a change of the auto-fill
/// setting (the level the fuel is a share of) not said to the queries
/// that show it.
#[test]
fn the_fuel_alone_follows_a_charge_and_the_setting_for_a_view_that_never_read_the_disk() {
    let subscription = start("alice");
    let fuel = Prepared::new(HOME_FUEL);
    let page = open(7, fuel.request("{}"));
    let asked = serve_with(&node("50.0000"));
    assert!(
        !asked.iter().any(|q| q.contains("diskAccount")),
        "the disk is not read for the fuel: {asked:?}"
    );
    assert_eq!(
        fuel.read(&last(page).expect("the fuel").answer)["data"],
        serde_json::json!({ "user": "alice", "fuel": { "enabled": true, "token": 1, "balance": "500000", "capacity": "1000000" } })
    );
    block(subscription, 40, vec![]);
    items(page);
    // A charge: the balance, with no read.
    block(subscription, 41, vec![billed(480_000, 0, 0, 0)]);
    assert!(queries().is_empty(), "{:?}", queries());
    assert_eq!(
        fuel.read(&last(page).expect("after the charge").answer)["data"]["fuel"]["balance"],
        "480000"
    );
    // The level is chosen on this device (by this app's own view, here or
    // in another tab of the same client): the capacity follows.
    let set = psio::to_pssz(&(true, 20u32, "2000000".to_string(), 1_797_000_000_000u64));
    psibase_client_plugin::rt::testing::request(
        vserver_client_plugin::__dispatcher,
        VIEW,
        30,
        "set_auto_fill",
        set,
    );
    serve_with(&node("48.0000"));
    assert_eq!(
        fuel.read(&last(page).expect("after the setting").answer)["data"]["fuel"],
        serde_json::json!({ "enabled": true, "token": 1, "balance": "480000", "capacity": "2000000" })
    );
}

/// The fault this catches: the person's "read again" reading nothing (the
/// intent not said to the open queries): the block beside the button and
/// the network's figures would stay as they were first read, whatever is
/// pressed, while the service says nothing each block.
#[test]
fn read_again_is_a_press_that_reads_anew_what_the_open_queries_select() {
    start("alice");
    let network = Prepared::new(NETWORK);
    let page = open(7, network.request("{}"));
    serve_with(&node("50.0000"));
    assert_eq!(
        network.read(&last(page).unwrap().answer)["data"]["overview"]["block"],
        40
    );
    assert!(queries().is_empty());
    // Only this app's own view may press it.
    let from_shop = psibase_client_plugin::rt::testing::request;
    from_shop(
        vserver_client_plugin::__dispatcher,
        "shop/view",
        30,
        "read_again",
        psio::to_pssz(&()),
    );
    assert!(
        queries().is_empty(),
        "another app's page reads nothing here"
    );
    psibase_client_plugin::rt::testing::request(
        vserver_client_plugin::__dispatcher,
        VIEW,
        31,
        "read_again",
        psio::to_pssz(&()),
    );
    let later = OVERVIEW.replace(r#""block":40"#, r#""block":57"#);
    let asked = serve_with(&move |query: &str| {
        if query.contains("networkPricing") {
            Ok(data(&later))
        } else {
            node("50.0000")(query)
        }
    });
    assert!(
        asked.iter().any(|q| q.contains("networkPricing")),
        "{asked:?}"
    );
    assert_eq!(
        network.read(&last(page).expect("read again").answer)["data"]["overview"]["block"],
        57
    );
}
