//! The signed-in person's roles as a live query (`live(query)`): answered
//! from what the plugin holds of the registry, and again when the registry
//! says a row of theirs changed. What makes the registry be asked (the
//! first query, an event that names the person, `refresh`, a query opened
//! while the events are not followed or the last read failed) and what
//! never does (time, blocks, anybody else's events). Who may ask. No node
//! and no broker: a host is played here, and it records every read it is
//! asked to make.

mod common;

use common::{removed, row, set, with, Host, Prepared, Read, ROLES, VIEW};
use psibase_client_plugin::kind;
use psibase_client_plugin::rt::testing as broker;
use roles_client_plugin::api::live::Role as Row;
use roles_client_plugin::api::Role;
use roles_client_plugin::query::{is_sub_account, shown};
use serde_json::{json, Value};

/// A person with a shared account, a role reached through it, and an
/// account they own.
fn three_rows() -> Vec<Value> {
    vec![
        with(
            row("larimerllc", "auth-multi", "approve"),
            json!({"deeper": true, "waiting": 2, "ready": 1}),
        ),
        with(
            row("tradeunion", "union-vote", "propose"),
            json!({"public": true, "via": "larimerllc"}),
        ),
        with(
            row("aliceshop", "auth-delg", "view"),
            json!({"owned": true}),
        ),
    ]
}

/// The account names of the rows an answer says.
fn names(rows: &Value) -> Vec<String> {
    rows.as_array()
        .expect("rows")
        .iter()
        .map(|row| row["account"].as_str().unwrap().to_string())
        .collect()
}

#[test]
fn the_first_answer_is_what_the_registry_answered_field_by_field() {
    let mut host = Host::start();
    host.node.rows = three_rows();
    let roles = Prepared::new(ROLES);
    let page = host.watch(&roles);
    let item = host.item(page);
    // Every row, every field, as `roles+1` said it.
    assert_eq!(roles.failure(&item.answer), None);
    assert_eq!(roles.rows(&item.answer), Value::Array(three_rows()));
    assert_eq!((item.block, item.pending, item.followed), (40, false, true));
    // It was asked once: the subscription's own query, as the person, for
    // every field of a row. Nothing was read beside it.
    assert_eq!(host.subscriptions.len(), 1);
    let asked = &host.subscriptions[0].1;
    assert!(asked.contains(r#"rolesOf(who: "alice")"#), "{asked}");
    for field in [
        "account",
        "authService",
        "level",
        "public",
        "owned",
        "via",
        "deeper",
        "waiting",
        "ready",
        "more",
    ] {
        assert!(
            asked.split([' ', '{', '}']).any(|word| word == field),
            "{field} is not asked for: {asked}"
        );
    }
    assert_eq!(host.reads, vec![]);
    // The same query from a second page: the same answer from what is
    // held, and the node is not asked.
    let second = host.watch(&roles);
    assert_eq!(host.item(second).answer, item.answer);
    assert_eq!((host.reads.len(), host.subscriptions.len()), (0, 1));
    // A query that selects less is answered from the same rows.
    let levels = Prepared::new("{ rolesOf { account level } }");
    let third = host.watch(&levels);
    assert_eq!(
        levels.rows(&host.item(third).answer),
        json!([
            {"account": "larimerllc", "level": "approve"},
            {"account": "tradeunion", "level": "propose"},
            {"account": "aliceshop", "level": "view"},
        ])
    );
    assert_eq!(host.reads.len(), 0);
    // Nothing changed: nothing more is said to any of them.
    assert!(host.items(page).is_empty() && host.items(second).is_empty());
}

#[test]
fn a_set_event_for_the_person_causes_one_read_and_one_new_answer_to_each_open_query() {
    let mut host = Host::start();
    host.node.rows = three_rows();
    let roles = Prepared::new(ROLES);
    let pages = [host.watch(&roles), host.watch(&roles)];
    for page in pages {
        host.item(page);
    }
    // Another shared account takes alice in, in block 45: the registry
    // tells her of the row.
    let mut now = three_rows();
    now.insert(1, row("bobs-club", "auth-multi", "propose"));
    host.node_has(45, now.clone());
    host.block(45, vec![set("alice", "bobs-club", "auth-multi")]);
    // ONE read, of `rolesOf` again, at the event's block or later.
    assert_eq!(host.reads.len(), 1, "{:?}", host.reads);
    assert_eq!(host.reads[0].at_least, Some(45));
    assert!(
        host.reads[0].query.contains(r#"rolesOf(who: "alice")"#),
        "{}",
        host.reads[0].query
    );
    // ONE new answer to each open query: all the rows, as of that block.
    for page in pages {
        let item = host.item(page);
        assert_eq!(roles.rows(&item.answer), Value::Array(now.clone()));
        assert_eq!((item.block, item.followed), (45, true));
    }
    // Two events of one block that name her are one read.
    host.node_has(46, three_rows());
    host.block(
        46,
        vec![
            removed("alice", "bobs-club", "auth-multi"),
            set("alice", "tradeunion", "union-vote"),
        ],
    );
    assert_eq!(host.reads.len(), 2);
    assert_eq!(host.reads[1].at_least, Some(46));
}

#[test]
fn a_removed_event_drops_the_row_once_the_registry_was_read_again() {
    let mut host = Host::start();
    host.node.rows = three_rows();
    let roles = Prepared::new(ROLES);
    let page = host.watch(&roles);
    assert_eq!(
        names(&roles.rows(&host.item(page).answer)),
        ["larimerllc", "tradeunion", "aliceshop"]
    );
    // The shared account takes alice out, in block 47: the role reached
    // through it goes with it, which only the registry's walk says.
    host.node_has(47, vec![three_rows().remove(2)]);
    host.block(47, vec![removed("alice", "larimerllc", "auth-multi")]);
    assert_eq!(
        host.reads,
        vec![Read {
            query: host.subscriptions[0].1.clone(),
            at_least: Some(47)
        }]
    );
    let item = host.item(page);
    assert_eq!(names(&roles.rows(&item.answer)), ["aliceshop"]);
    assert_eq!(item.block, 47);
}

#[test]
fn an_event_that_names_somebody_else_or_is_another_services_causes_no_read() {
    let mut host = Host::start();
    host.node.rows = three_rows();
    let roles = Prepared::new(ROLES);
    let page = host.watch(&roles);
    host.item(page);
    // (The node sends a subscriber only what it may read; if it sent this,
    // it would still not be alice's.)
    host.node_has(45, vec![]);
    host.block(
        45,
        vec![
            set("bob", "larimerllc", "auth-multi"),
            removed("bob", "tradeunion", "union-vote"),
            // An event of another service that looks the same and names her.
            common::body(
                "tokens",
                roles_core::RolesUi::Set {
                    user: common::account("alice"),
                    account: common::account("larimerllc"),
                    authService: common::account("auth-multi"),
                    level: 3,
                    owned: false,
                },
            ),
            // Bytes that are no event.
            vec![1, 2, 3],
        ],
    );
    assert_eq!(host.reads, vec![]);
    assert!(host.items(page).is_empty());
}

#[test]
fn an_answer_of_an_earlier_block_never_replaces_what_is_held() {
    let mut host = Host::start();
    host.node.rows = three_rows();
    let roles = Prepared::new(ROLES);
    let page = host.watch(&roles);
    host.item(page);
    // Held as of block 45, after an event.
    let now = vec![row("bobs-club", "auth-multi", "approve")];
    host.node_has(45, now.clone());
    host.block(45, vec![set("alice", "bobs-club", "auth-multi")]);
    assert_eq!(host.item(page).block, 45);
    // The person asks again, and a node that is behind answers: the rows
    // of block 43. They are dropped; what is held stays, and says so.
    host.behind = Some((43, three_rows()));
    assert!(host.refresh().is_ok());
    assert_eq!(host.reads.len(), 2);
    assert!(host.items(page).is_empty(), "the older answer was shown");
    let second = host.watch(&roles);
    let item = host.item(second);
    assert_eq!(roles.rows(&item.answer), Value::Array(now));
    assert_eq!(item.block, 45);
    // An answer of the same block or a later one does replace it.
    host.node_has(46, three_rows());
    assert!(host.refresh().is_ok());
    let item = host.item(page);
    assert_eq!(
        (roles.rows(&item.answer), item.block),
        (Value::Array(three_rows()), 46)
    );
}

#[test]
fn refresh_reads_once_and_answers_the_open_queries_again() {
    let mut host = Host::start();
    host.node.rows = three_rows();
    let roles = Prepared::new(ROLES);
    let page = host.watch(&roles);
    host.item(page);
    // THE GAP: the owned account selects another auth service in block
    // 50 (it leaves auth-delg). The registry stops answering the row, and
    // no event says so: blocks pass and nothing is read or said.
    let mut now = three_rows();
    now.truncate(2);
    host.node_has(50, now.clone());
    for block in 50..55 {
        host.block(block, vec![]);
    }
    assert_eq!(host.reads, vec![]);
    assert!(host.items(page).is_empty());
    // The person opens the menu: the view says `refresh`. One read, now.
    assert_eq!(host.refresh(), Ok(Vec::new()));
    assert_eq!(
        host.reads,
        vec![Read {
            query: host.subscriptions[0].1.clone(),
            at_least: None
        }]
    );
    let item = host.item(page);
    assert_eq!(roles.rows(&item.answer), Value::Array(now));
    assert_eq!((item.block, item.followed), (50, true));
    // Again, with nothing changed: one more read, and nothing new to say.
    assert!(host.refresh().is_ok());
    assert_eq!(host.reads.len(), 2);
    assert!(host.items(page).is_empty());
    // With no query open there is nothing to answer: nothing is read.
    host.withdraw(page);
    assert!(host.refresh().is_ok());
    assert_eq!(host.reads.len(), 2);
}

#[test]
fn nothing_is_read_between_events_whatever_else_happens() {
    let mut host = Host::start();
    host.node.rows = three_rows();
    let roles = Prepared::new(ROLES);
    let page = host.watch(&roles);
    host.item(page);
    // An hour of the chain and of the host: blocks, other people's rows,
    // the one-shot call for a role in use, queries opened and let go of,
    // and the registry changing underneath with no event for alice.
    let mut block = 41;
    for minute in 0..60 {
        broker::advance(60_000);
        block += 1;
        host.block(block, vec![]);
        block += 1;
        host.block(
            block,
            vec![
                set("bob", "larimerllc", "auth-multi"),
                removed("carol", "tradeunion", "union-vote"),
            ],
        );
        if minute % 10 == 0 {
            host.node_has(block, vec![row("carols-co", "auth-multi", "view")]);
            let other = host.watch(&roles);
            host.items(other);
            host.withdraw(other);
            host.view("roles_of", psio::to_pssz(&("larimerllc".to_string(),)))
                .unwrap();
        }
        broker::tick();
        host.serve();
    }
    // Not one read, no pause asked of the host, one subscription, and the
    // open query was told nothing.
    assert_eq!(host.reads, vec![]);
    assert_eq!((host.pauses, host.subscriptions.len()), (0, 1));
    assert_eq!(host.other, Vec::<String>::new());
    assert!(host.items(page).is_empty());
    // (The one-shot call went its own way, six times.)
    assert_eq!(host.queries.len(), 6);
}

#[test]
fn a_failed_read_is_the_querys_error_until_an_event_or_refresh_reads_again() {
    let mut host = Host::start();
    host.node.rows = three_rows();
    let roles = Prepared::new(ROLES);
    let page = host.watch(&roles);
    host.item(page);
    // An event comes, and the registry cannot be read.
    host.fail_reads = Some("lost: the connection to the node was lost".to_string());
    host.block(45, vec![set("alice", "bobs-club", "auth-multi")]);
    assert_eq!(host.reads.len(), 1);
    let item = host.item(page);
    // The reason, in words; never "no roles", and not the rows from before.
    assert_eq!(roles.rows(&item.answer), Value::Null);
    assert_eq!(
        roles.failure(&item.answer).as_deref(),
        Some("the connection to the node was lost")
    );
    // The query stays open, and it is not tried again as time passes.
    for block in 46..60 {
        broker::advance(60_000);
        host.block(block, vec![]);
    }
    assert_eq!((host.reads.len(), host.pauses), (1, 0));
    assert!(host.items(page).is_empty() && host.ended(page).is_none());
    // `refresh` reads again; while it fails it says so, and the error stands.
    let refused = host.refresh().unwrap_err();
    assert!(
        refused.contains("the connection to the node was lost"),
        "{refused}"
    );
    assert_eq!(host.reads.len(), 2);
    assert!(host.items(page).is_empty());
    // The node is back: the next `refresh` reads, and the rows are answered.
    host.fail_reads = None;
    host.node_has(60, three_rows());
    assert!(host.refresh().is_ok());
    assert_eq!(host.reads.len(), 3);
    let item = host.item(page);
    assert_eq!(
        (roles.rows(&item.answer), roles.failure(&item.answer)),
        (Value::Array(three_rows()), None)
    );
    // It fails again; this time the NEXT EVENT reads again.
    host.fail_reads = Some("host: no network".to_string());
    host.block(61, vec![removed("alice", "tradeunion", "union-vote")]);
    assert_eq!(
        roles.failure(&host.item(page).answer).as_deref(),
        Some("no network")
    );
    host.fail_reads = None;
    let now = vec![row("bobs-club", "auth-multi", "approve")];
    host.node_has(62, now.clone());
    host.block(62, vec![set("alice", "bobs-club", "auth-multi")]);
    assert_eq!(host.reads.len(), 5);
    assert_eq!(
        roles.rows(&host.item(page).answer),
        Value::Array(now.clone())
    );
    // The registry's own refusal is a failure too, in its own sentence.
    host.node.refusal = Some("not authorized: sign in to be answered about yourself".to_string());
    assert!(host.refresh().is_err());
    assert_eq!(
        roles.failure(&host.item(page).answer).as_deref(),
        Some("not authorized: sign in to be answered about yourself")
    );
    // An answer with a row that is not a role (a level that is none, a
    // name that is no account's) is a failure, whole: never the rows that
    // are roles without it.
    host.node.refusal = None;
    const NOT_A_ROLE: &str = "the roles registry's answer has a row that is not a role";
    for (block, members) in [
        (63, json!({ "level": "owner" })),
        (64, json!({ "level": "" })),
        (65, json!({ "account": "Not An Account" })),
        (66, json!({ "authService": "" })),
        (67, json!({ "via": "+1" })),
    ] {
        host.node_has(
            block,
            vec![
                row("larimerllc", "auth-multi", "view"),
                with(row("bobs-club", "auth-multi", "approve"), members.clone()),
            ],
        );
        let why = host.refresh().unwrap_err();
        assert!(why.contains(NOT_A_ROLE), "{members}: {why}");
        if block == 63 {
            let item = host.item(page);
            assert_eq!(
                (
                    roles.rows(&item.answer),
                    roles.failure(&item.answer).as_deref()
                ),
                (Value::Null, Some(NOT_A_ROLE))
            );
        } else {
            // (The same failure stands: nothing new is answered.)
            assert!(host.items(page).is_empty(), "{members}");
        }
    }
    // A query that is OPENED while the last read is a failure reads once.
    host.node_has(68, now);
    let reads = host.reads.len();
    let opened = host.watch(&roles);
    assert_eq!(host.reads.len(), reads + 1);
    assert_eq!(names(&roles.rows(&host.item(opened).answer)), ["bobs-club"]);
    assert_eq!(names(&roles.rows(&host.item(page).answer)), ["bobs-club"]);
}

#[test]
fn only_the_roles_apps_own_view_may_open_a_query_or_refresh() {
    let mut host = Host::start();
    host.node.rows = three_rows();
    let roles = Prepared::new(ROLES);
    let query = roles.request("{}");
    for (origin, from) in [
        // Another app's plugin, for its own page.
        ("home", "home"),
        // Another app's view (the broker sends a view only to its own
        // app's plugin; if it came, it is refused).
        ("home", "home/view"),
        // Another app's plugin, on a chain this app's own view started.
        ("roles", "tokens"),
        // This app's view, on a chain another app's view started.
        ("home", VIEW),
        // The broker itself.
        ("roles", "host"),
    ] {
        for (method, body) in [
            ("live", psio::to_pssz(&(query.clone(),))),
            ("refresh", psio::to_pssz(&())),
        ] {
            let refused = host
                .call_on(origin, from, method, body)
                .expect_err("it is refused");
            assert!(
                refused.contains("the Roles app's own view"),
                "{method} from {from} for {origin}: {refused}"
            );
        }
    }
    // Nothing was asked of the node for any of them.
    assert_eq!((host.subscriptions.len(), host.reads.len()), (0, 0));
    // The own view is answered.
    let page = host.watch(&roles);
    assert_eq!(
        roles.rows(&host.item(page).answer),
        Value::Array(three_rows())
    );
    assert!(host.refresh().is_ok());
    // THE ONE-SHOT CALL IS AS IT WAS: one plain query of the registry.
    let said: Vec<Role> = psio::from_pssz(
        &host
            .view("roles_of", psio::to_pssz(&("alice".to_string(),)))
            .unwrap(),
    )
    .unwrap();
    assert_eq!(
        said.iter()
            .map(|role| (
                role.account.as_str(),
                role.level.as_str(),
                role.via.as_str()
            ))
            .collect::<Vec<_>>(),
        [
            ("larimerllc", "approve", ""),
            ("tradeunion", "propose", "larimerllc"),
            ("aliceshop", "view", "")
        ]
    );
    assert_eq!(host.queries.len(), 1);
    assert!(host.queries[0].contains(r#"rolesOf(who: "alice")"#));
}

#[test]
fn a_services_own_sub_accounts_are_left_out_and_a_cut_answer_still_says_so() {
    assert!(is_sub_account("roles+1") && is_sub_account("aliceshop+255"));
    assert!(!is_sub_account("roles") && !is_sub_account("aliceshop"));

    let mut host = Host::start();
    // Alice owns an app; installing it made the app's own sub-accounts,
    // owned by the app. The registry cut its answer short, which it says
    // on its last row: a sub-account's.
    let rows = vec![
        row("larimerllc", "auth-multi", "approve"),
        with(
            row("aliceshop+1", "auth-delg", "approve"),
            json!({"owned": true, "via": "aliceshop"}),
        ),
        with(
            row("aliceshop", "auth-delg", "approve"),
            json!({"owned": true, "deeper": true}),
        ),
        with(
            row("aliceshop+2", "auth-delg", "approve"),
            json!({"owned": true, "via": "aliceshop", "more": true}),
        ),
    ];
    host.node.rows = rows.clone();
    let roles = Prepared::new(ROLES);
    let page = host.watch(&roles);
    assert_eq!(
        roles.rows(&host.item(page).answer),
        json!([
            rows[0],
            // (The last row answered says that rows were left out.)
            with(rows[2].clone(), json!({"more": true})),
        ])
    );
    // Not cut: no row says so.
    let named = |account: &str| Row {
        account: account.to_string(),
        ..Row::default()
    };
    assert_eq!(shown(&[named("roles"), named("roles+1")]), [named("roles")]);
    // Only sub-accounts, cut: there is no row to say it on, and none is made up.
    assert_eq!(
        shown(&[Row {
            more: Some(true),
            ..named("roles+1")
        }]),
        []
    );
}

/// The node is full: it answers the subscription's query and ends it.
fn no_place(host: &mut Host) {
    host.answer_subscription();
    host.end_subscription(kind::NO_PLACE);
}

#[test]
fn when_the_node_sends_no_events_the_answer_says_not_followed_and_nothing_is_read_as_time_passes() {
    let mut host = Host::start();
    host.hold_subscriptions = true;
    host.node.rows = three_rows();
    let roles = Prepared::new(ROLES);
    let page = host.watch(&roles);
    // Asked, and not yet answered: nothing is said, and nothing else is read.
    assert!(host.items(page).is_empty());
    assert_eq!((host.subscriptions.len(), host.reads.len()), (1, 0));
    // The node answers, and says it has no place for a subscriber.
    no_place(&mut host);
    let items = host.items(page);
    let last = items.last().expect("answered");
    assert_eq!(roles.rows(&last.answer), Value::Array(three_rows()));
    assert_eq!((last.block, last.followed), (40, false));
    // (The rows were said once the node answered; that they are not
    // followed was said as soon as the node said so.)
    assert!(items.iter().all(|item| item.answer == last.answer));
    assert_eq!(host.reads, vec![]);
    // Subscribed again at once; the host holds it. The node stays full for
    // an hour: each try is answered and ended. The registry changes
    // meanwhile. Nothing is read, nothing is said, no pause is asked.
    assert_eq!(host.subscriptions.len(), 2);
    let now = vec![row("bobs-club", "auth-multi", "approve")];
    host.node_has(41, now.clone());
    for tries in 0..60 {
        broker::advance(60_000);
        no_place(&mut host);
        assert_eq!(host.subscriptions.len(), 3 + tries);
    }
    assert!(host.items(page).is_empty());
    assert_eq!((host.reads.len(), host.pauses), (0, 0));

    // NAVIGATION: a query opened now reads once, and says it is not followed.
    let opened = host.watch(&roles);
    let item = host.item(opened);
    assert_eq!(
        (roles.rows(&item.answer), item.followed),
        (Value::Array(now.clone()), false)
    );
    assert_eq!(host.reads.len(), 1);
    assert_eq!(host.reads[0].at_least, None);
    // (What it read is the first page's too.)
    let item = host.item(page);
    assert_eq!(
        (roles.rows(&item.answer), item.followed),
        (Value::Array(now), false)
    );

    // THE NODE HAS A PLACE AGAIN. The registry changed in block 42,
    // unseen. The subscription's answer is of block 42; alone it says
    // nothing. With block 43 the events come: that answer is what is held
    // now, the answers say followed, and nothing more was read for it.
    host.node_has(42, three_rows());
    host.answer_subscription();
    assert!(host.items(page).is_empty(), "an answer alone says nothing");
    host.block(43, vec![]);
    for query in [page, opened] {
        let item = host.item(query);
        assert_eq!(roles.rows(&item.answer), Value::Array(three_rows()));
        assert_eq!((item.block, item.followed), (42, true));
    }
    assert_eq!(host.reads.len(), 1);

    // THE CONNECTION IS LOST: said at once, nothing read; subscribed again at once.
    let before = host.subscriptions.len();
    host.end_subscription(kind::LOST);
    let item = host.item(page);
    assert_eq!(
        (roles.rows(&item.answer), item.followed),
        (Value::Array(three_rows()), false)
    );
    assert_eq!(
        (host.reads.len(), host.subscriptions.len()),
        (1, before + 1)
    );
}

#[test]
fn a_subscription_that_ends_before_it_answers_is_the_querys_error_and_heals_when_followed() {
    let mut host = Host::start();
    host.hold_subscriptions = true;
    host.node.rows = three_rows();
    let roles = Prepared::new(ROLES);
    let page = host.watch(&roles);
    host.end_subscription(kind::LOST);
    let item = host.item(page);
    assert_eq!(roles.rows(&item.answer), Value::Null);
    assert_eq!(
        roles.failure(&item.answer).as_deref(),
        Some("the roles registry could not be followed: as the host says it")
    );
    assert!(!item.followed);
    // Subscribed again at once (the host holds it), and nothing was read.
    assert_eq!((host.subscriptions.len(), host.reads.len()), (2, 0));
    // The node can be asked again: answered, and with the next block followed.
    host.answer_subscription();
    host.block(41, vec![]);
    let item = host.items(page).pop().expect("answered");
    assert_eq!(roles.rows(&item.answer), Value::Array(three_rows()));
    assert_eq!((item.block, item.followed), (40, true));
    assert_eq!(host.reads.len(), 0);
}

#[test]
fn nobody_signed_in_is_told_so_and_nothing_is_asked() {
    let mut host = Host::start_as("");
    let roles = Prepared::new(ROLES);
    let page = host.watch(&roles);
    let item = host.item(page);
    assert_eq!(roles.rows(&item.answer), Value::Null);
    assert_eq!(
        roles.failure(&item.answer).as_deref(),
        Some("not-signed-in")
    );
    assert!(!item.followed);
    let refused = host.refresh().unwrap_err();
    assert!(refused.starts_with("not-signed-in: "), "{refused}");
    assert_eq!((host.subscriptions.len(), host.reads.len()), (0, 0));
}

#[test]
fn when_the_last_query_is_let_go_of_the_subscription_is_too_and_the_next_one_reads_anew() {
    let mut host = Host::start();
    host.node.rows = three_rows();
    let roles = Prepared::new(ROLES);
    let page = host.watch(&roles);
    host.item(page);
    host.withdraw(page);
    // The registry changes, unseen: nobody is following it.
    host.block(41, vec![]);
    let now = vec![row("bobs-club", "auth-multi", "approve")];
    host.node_has(48, now.clone());
    // A query opened later is answered as the registry is NOW (a new
    // subscription's answer), not from what was held before.
    let later = host.watch(&roles);
    let item = host.item(later);
    assert_eq!(roles.rows(&item.answer), Value::Array(now));
    assert_eq!((item.block, item.followed), (48, true));
    assert_eq!((host.subscriptions.len(), host.reads.len()), (2, 0));
}
