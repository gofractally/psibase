//! What the user does in the nft app's own view (`mint`, `give`, `take`,
//! `take_back`, `burn`, `set_auto_accept`): each is ONE transaction of ONE
//! action of the service, which the plugin opens and submits; it shows at
//! once in every open query, marked as not yet confirmed; the service's
//! event of it confirms it; and it is dropped again when the chain refuses
//! it. Nobody but the nft app's own view may do any of it. And `accept`
//! and `offer`, for another app's plugin, are as they were.
//!
//! `give` SENDS (the service's `transfer`): the NFT is offered, and
//! accepted in the same action where the receiver accepts its issuer's
//! NFTs at once. `set_auto_accept` is that choice, issuer by issuer.
//!
//! No node and no broker: a host is played here. What an action's bytes
//! are held to is THE SERVICE'S OWN WRAPPER (`nft::Wrapper`, linked here
//! for the test only), and what an answer is held to is the reference fold
//! of the service's own events (`common::View`).

mod common;

use common::{account, mine, sent, some_nfts, written, Host, Node, Prepared, HASHED, MINE, VIEW};
use nft_core::ui::NftUi;
use psibase::{Memo, MethodNumber, ServiceWrapper};
use psibase_client_plugin::envelope::OK;
use psibase_client_plugin::kind;
use serde_json::{json, Value};

type Service = nft::Wrapper;

fn memo(text: &str) -> Memo {
    Memo::new(text.to_string()).unwrap()
}

/// One thing the user does, for alice with `some_nfts`.
struct Intent {
    /// The plugin's method, and its arguments as a view sends them.
    method: &'static str,
    args: Vec<u8>,
    /// The service's action it is: by the name the service declares, and
    /// as the service's own wrapper packs it.
    action: &'static str,
    packed: psibase::Action,
    /// The service doing it: the events it emits.
    does: fn(&mut Node) -> Vec<NftUi>,
}

fn intents() -> Vec<Intent> {
    vec![
        Intent {
            method: "mint",
            args: psio::to_pssz(&()),
            action: "mint",
            packed: Service::pack().mint(None),
            does: |node| vec![node.mint(11, "alice")],
        },
        Intent {
            method: "give",
            args: psio::to_pssz(&(3u32, "carol".to_string(), "for you".to_string())),
            action: "transfer",
            packed: Service::pack().transfer(3, account("carol"), memo("for you")),
            does: |node| node.transfer(3, "carol"),
        },
        Intent {
            method: "take",
            args: psio::to_pssz(&(9u32, "thanks".to_string())),
            action: "debit",
            packed: Service::pack().debit(9, memo("thanks")),
            does: |node| vec![node.debit(9)],
        },
        Intent {
            method: "take_back",
            args: psio::to_pssz(&(5u32, "not now".to_string())),
            action: "uncredit",
            packed: Service::pack().uncredit(5, memo("not now")),
            does: |node| vec![node.uncredit(5)],
        },
        Intent {
            method: "burn",
            args: psio::to_pssz(&(3u32,)),
            action: "burn",
            packed: Service::pack().burn(3),
            does: |node| vec![node.burn(3)],
        },
        Intent {
            method: "set_auto_accept",
            args: psio::to_pssz(&("bob".to_string(), true)),
            action: "setAutoDebit",
            packed: Service::pack().setAutoDebit(account("bob"), true),
            does: |node| node.set_auto("alice", "bob", true),
        },
    ]
}

/// Runs `test` for each of the six, each in an instance of the plugin of
/// its own (a thread of its own).
fn each(test: fn(Intent)) {
    let count = intents().len();
    assert_eq!(count, 6);
    for at in 0..count {
        let done = std::thread::spawn(move || test(intents().remove(at))).join();
        assert!(done.is_ok(), "{}", intents()[at].method);
    }
}

fn id(answer: &[u8]) -> String {
    psio::from_pssz(answer).unwrap()
}

/// alice's page, open on all of `mine`, in front of a node that follows.
struct Page {
    host: Host,
    query: Prepared,
    page: u64,
    /// What the page showed when it was opened, and the reads until then.
    first: psibase_client_plugin::live::Live,
    reads: usize,
}

impl Page {
    fn open() -> Page {
        let mut host = Host::start();
        some_nfts(&mut host);
        Page::of(host)
    }

    fn of(mut host: Host) -> Page {
        let query = Prepared::new(MINE);
        let page = host.open("nft", VIEW, query.request());
        let first = host.last(page);
        let reads = host.reads.len();
        Page {
            host,
            query,
            page,
            first,
            reads,
        }
    }

    /// What the service says alice has now, as the page words it.
    fn said(&self) -> Value {
        let view = self.host.node.view("alice");
        json!({"data": {"mine": mine("alice", &view, false)}})
    }
}

#[test]
fn each_intent_is_one_transaction_of_one_action_of_the_service_and_answers_its_id() {
    each(|intent| {
        let mut host = Host::start();
        some_nfts(&mut host);
        let answer = host.call_on("nft", VIEW, intent.method, intent.args.clone());
        assert_eq!(id(&answer.expect("applied")), "cd".repeat(32));
        // ONE transaction, of ONE action: the service's, by its declared
        // name, with the bytes the service's own wrapper packs.
        assert_eq!(host.submitted.len(), 1);
        let actions = &host.submitted[0];
        assert_eq!(actions.len(), 1, "{actions:?}");
        assert_eq!(actions[0].method, intent.action);
        assert_eq!(
            MethodNumber::from(actions[0].method.as_str()),
            intent.packed.method
        );
        assert_eq!(actions[0].data, intent.packed.rawData.to_vec());
        // Nothing was added to anybody else's transaction, and with no
        // query open nothing was read for it.
        assert_eq!(
            (host.added.len(), host.reads.len(), host.subscriptions.len()),
            (0, 0, 0)
        );
        // A NAME THE PERSON TYPED is asked of the host, once: the account
        // under exactly that spelling is the one the action names.
        let typed: &[&str] = match intent.method {
            "give" => &["carol"],
            "set_auto_accept" => &["bob"],
            _ => &[],
        };
        assert_eq!(host.typed, typed, "{}", intent.method);
    });
}

#[test]
fn an_intent_shows_at_once_as_not_confirmed_and_the_services_event_confirms_it() {
    each(|intent| {
        let mut page = Page::open();
        page.host.hold_transactions = true;
        // What the service will say of it, and what that makes of the
        // account: worked out beside the node, which has not done it yet.
        let mut then = page.host.node.clone();
        let events = (intent.does)(&mut then);
        assert_eq!(events.len(), 1, "{events:?}");
        let mut expected = page.host.node.view("alice");
        for event in &events {
            expected.apply(event);
        }

        let request = page.host.view(intent.method, intent.args.clone());
        // AT ONCE, before the chain said anything: marked as not confirmed.
        let item = page.host.item(page.page);
        assert_eq!(
            (item.pending, item.followed, item.block),
            (true, true, page.first.block)
        );
        if intent.method == "mint" {
            // (A new NFT's id is the service's to give: it shows when the
            // chain says it.)
            assert_eq!(item.answer, page.first.answer);
        } else {
            assert_ne!(item.answer, page.first.answer);
            assert_eq!(
                page.query.read(&item.answer),
                json!({"data": {"mine": mine("alice", &expected, false)}})
            );
        }
        assert_eq!(page.host.submitted.len(), 1);
        assert!(page.host.reply(request).is_none());

        // THE CHAIN'S WORD: the block with the service's event of it. The
        // answer is what the service says, and no longer marked.
        let said = page.host.chain(|node| (intent.does)(node));
        assert_eq!(said, events);
        let item = page.host.item(page.page);
        assert_eq!(
            (item.pending, item.followed, item.block),
            (false, true, page.host.node.block)
        );
        assert_eq!(page.query.read(&item.answer), page.said());
        // Then the host's word that the transaction was applied: the
        // intent answers its id, and there is nothing more to show.
        page.host.applied();
        let reply = page.host.reply(request).expect("answered");
        assert_eq!(reply.method, OK);
        assert_eq!(id(&reply.body), "cd".repeat(32));
        assert!(page.host.items(page.page).is_empty());
        // The node was not asked for any of it.
        assert_eq!(page.host.reads.len(), page.reads, "{:?}", page.host.reads);
    });
}

#[test]
fn the_hosts_word_that_it_was_applied_comes_first_and_the_event_still_confirms_it() {
    each(|intent| {
        let mut page = Page::open();
        page.host.hold_transactions = true;
        let request = page.host.view(intent.method, intent.args.clone());
        let shown = page.host.item(page.page);
        assert!(shown.pending);
        // Applied, in the node's next block, whose events have not come:
        // the intent answers, and the change stays marked.
        page.host.node.block += 1;
        page.host.applied();
        assert_eq!(page.host.reply(request).expect("answered").method, OK);
        assert!(page.host.items(page.page).is_empty());
        // That block's events: the service's word of it.
        let events = (intent.does)(&mut page.host.node);
        page.host.block(events.iter().map(sent).collect());
        let item = page.host.item(page.page);
        assert_eq!((item.pending, item.block), (false, page.host.node.block));
        assert_eq!(page.query.read(&item.answer), page.said());
        assert_eq!(page.host.reads.len(), page.reads, "{:?}", page.host.reads);
    });
}

#[test]
fn an_intent_the_chain_refuses_is_dropped_again() {
    each(|intent| {
        let mut page = Page::open();
        page.host.hold_transactions = true;
        let request = page.host.view(intent.method, intent.args.clone());
        assert!(page.host.item(page.page).pending);
        page.host.refused("chain: the nft service said no");
        // The intent fails with the chain's words...
        let reply = page.host.reply(request).expect("answered");
        assert_ne!(reply.method, OK);
        let why: String = psio::from_pssz(&reply.body).unwrap();
        assert!(why.contains("the nft service said no"), "{why}");
        // ...and what was shown before shows again, unmarked.
        let item = page.host.item(page.page);
        assert_eq!(
            (item.pending, item.block, &item.answer),
            (false, page.first.block, &page.first.answer)
        );
        // Blocks pass: nothing more, and the node was not asked.
        page.host.chain(|_| vec![]);
        page.host.chain(|_| vec![]);
        assert!(page.host.items(page.page).is_empty());
        assert_eq!(page.host.reads.len(), page.reads, "{:?}", page.host.reads);
    });
}

#[test]
fn a_change_applied_without_its_block_being_said_stays_marked_until_the_event() {
    let mut page = Page::open();
    page.host.hold_transactions = true;
    page.host.no_stamps = true;
    let give = psio::to_pssz(&(3u32, "carol".to_string(), String::new()));
    let request = page.host.view("give", give);
    assert!(page.host.item(page.page).pending);
    // Applied, says the host, and not in which block: the change stays
    // as it shows, marked, for the service's event to confirm.
    page.host.applied();
    assert_eq!(page.host.reply(request).expect("answered").method, OK);
    assert!(page.host.items(page.page).is_empty());
    page.host.chain(|node| node.transfer(3, "carol"));
    let item = page.host.item(page.page);
    assert_eq!((item.pending, item.block), (false, page.host.node.block));
    assert_eq!(page.query.read(&item.answer), page.said());
    assert_eq!(page.host.reads.len(), page.reads, "{:?}", page.host.reads);
}

#[test]
fn a_change_whose_event_does_not_come_is_taken_off_by_the_next_block() {
    let mut page = Page::open();
    page.host.hold_transactions = true;
    let give = psio::to_pssz(&(3u32, "carol".to_string(), String::new()));
    page.host.view("give", give);
    let shown = page.host.item(page.page);
    assert!(shown.pending);
    assert_ne!(shown.answer, page.first.answer);
    // Applied, says the host; and the block it was applied in comes
    // without the service's event of it.
    page.host.node.block += 1;
    page.host.applied();
    page.host.block(vec![]);
    assert!(page.host.items(page.page).is_empty());
    // A later block: the event is not coming. NOTHING WAS WRITTEN INTO THE
    // PICTURE ON THE PLUGIN'S OWN WORD: what the chain said shows again.
    page.host.chain(|_| vec![]);
    let item = page.host.item(page.page);
    assert_eq!(
        (item.pending, &item.answer),
        (false, &page.first.answer),
        "{:?}",
        page.query.read(&item.answer)
    );
    assert_eq!(page.host.reads.len(), page.reads, "{:?}", page.host.reads);
}

fn owned(answer: &Value) -> Vec<u64> {
    answer["data"]["mine"]["owned"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| row["id"].as_u64().unwrap())
        .collect()
}

#[test]
fn changes_made_together_wait_each_for_its_own_event() {
    let mut page = Page::open();
    page.host.hold_transactions = true;
    page.host.view("mint", psio::to_pssz(&()));
    page.host.view("mint", psio::to_pssz(&()));
    page.host.view("burn", psio::to_pssz(&(3u32,)));
    let item = page.host.last(page.page);
    assert!(item.pending);
    assert_eq!(owned(&page.query.read(&item.answer)), [5, 8]);
    assert_eq!(page.host.submitted.len(), 3);
    // One of the new NFTs: the other and the burn are still to come.
    page.host.chain(|node| vec![node.mint(11, "alice")]);
    let item = page.host.last(page.page);
    assert!(item.pending);
    assert_eq!(owned(&page.query.read(&item.answer)), [5, 8, 11]);
    // The burn.
    page.host.chain(|node| vec![node.burn(3)]);
    let item = page.host.last(page.page);
    assert!(item.pending);
    assert_eq!(owned(&page.query.read(&item.answer)), [5, 8, 11]);
    // The other new NFT: nothing is left to confirm.
    page.host.chain(|node| vec![node.mint(12, "alice")]);
    let item = page.host.last(page.page);
    assert!(!item.pending);
    assert_eq!(page.query.read(&item.answer), page.said());
    assert_eq!(owned(&page.query.read(&item.answer)), [5, 8, 11, 12]);
}

#[test]
fn while_the_events_are_not_followed_an_applied_change_is_read_for_once() {
    let mut host = Host::start();
    host.hold_subscriptions = true;
    some_nfts(&mut host);
    // The node is full: it answers the subscription's query and ends it.
    let query = Prepared::new(MINE);
    let opened = host.open("nft", VIEW, query.request());
    host.answer_subscription();
    host.end_subscription(kind::NO_PLACE);
    let first = host.last(opened);
    assert!(!first.followed);
    let reads = host.reads.len();
    host.hold_transactions = true;

    let give = psio::to_pssz(&(3u32, "carol".to_string(), String::new()));
    host.view("give", give.clone());
    let item = host.item(opened);
    assert_eq!((item.pending, item.followed), (true, false));
    assert_eq!(host.reads.len(), reads);
    // The chain applies it. No event will say so here: the account's NFTs
    // are read, ONCE, and the answer is what the node said.
    host.node.block += 1;
    host.node.transfer(3, "carol");
    host.applied();
    let item = host.item(opened);
    assert_eq!(
        (item.pending, item.followed, item.block),
        (false, false, host.node.block)
    );
    let said = host.node.view("alice");
    assert_eq!(
        query.read(&item.answer)["data"]["mine"],
        mine("alice", &said, false)
    );
    assert_eq!(host.reads.len(), reads + 1, "{:?}", host.reads);
    assert!(
        host.reads[reads].contains("accountView("),
        "{}",
        host.reads[reads]
    );
    // One the chain refuses: nothing was applied, and nothing is read.
    host.view("give", give);
    assert!(host.item(opened).pending);
    host.refused("chain: it is on offer already");
    assert_eq!(host.item(opened).answer, item.answer);
    // And nothing is read as time passes.
    for _ in 0..3 {
        host.node.block += 1;
        host.serve();
    }
    assert!(host.items(opened).is_empty());
    assert_eq!(
        (host.reads.len(), host.pauses),
        (reads + 1, 0),
        "{:?}",
        host.reads
    );
}

#[test]
fn a_change_that_was_applied_when_the_events_are_lost_is_read_for_once() {
    let mut page = Page::open();
    page.host.hold_transactions = true;
    page.host.hold_subscriptions = true;
    let give = psio::to_pssz(&(3u32, "carol".to_string(), String::new()));
    page.host.view("give", give);
    assert!(page.host.item(page.page).pending);
    // Applied, says the host; and before the block's events come the
    // connection is lost: the service's event of it will not come.
    page.host.node.block += 1;
    page.host.node.transfer(3, "carol");
    page.host.applied();
    assert!(page.host.items(page.page).is_empty());
    page.host.end_subscription(kind::LOST);
    // The account's NFTs are read, ONCE: the answer is what the node
    // says, no longer marked, and says that it is not kept current.
    let item = page.host.last(page.page);
    assert_eq!(
        (item.pending, item.followed, item.block),
        (false, false, page.host.node.block)
    );
    assert_eq!(page.query.read(&item.answer), page.said());
    assert_eq!(
        page.host.reads.len(),
        page.reads + 1,
        "{:?}",
        page.host.reads
    );
    assert!(page.host.reads[page.reads].contains("accountView("));
}

#[test]
fn nobody_but_the_nft_apps_own_view_may_do_any_of_it() {
    let mut page = Page::open();
    // Another app's view, the host, this app's own plugin, another app's
    // plugin (on its own page, on a request a third app's view started, on
    // a request this app's view started), the nft view's name on a request
    // another app's view started.
    for (origin, from) in [
        ("shop", "shop/view"),
        ("nft", "host"),
        ("nft", "nft"),
        ("shop", "shop"),
        ("forum", "shop"),
        ("nft", "shop"),
        ("shop", VIEW),
        ("shop/view", "shop/view"),
        ("host", "host"),
        ("", "host"),
    ] {
        for intent in intents() {
            let refused = page
                .host
                .call_on(origin, from, intent.method, intent.args.clone())
                .expect_err("refused");
            assert!(
                refused.contains("this is for the nft app's own view"),
                "{} by {from} on {origin}: {refused}",
                intent.method
            );
        }
    }
    // No transaction was made, nothing showed as done, nothing was read.
    assert!(page.host.submitted.is_empty(), "{:?}", page.host.submitted);
    assert!(page.host.items(page.page).is_empty());
    assert_eq!(page.host.reads.len(), page.reads);
    // (The same six, by the nft app's own view, are taken.)
    for intent in intents() {
        let answer = page
            .host
            .call_on("nft", VIEW, intent.method, intent.args.clone());
        assert_eq!(id(&answer.expect(intent.method)), "cd".repeat(32));
    }
    assert_eq!(page.host.submitted.len(), 6);
}

#[test]
fn with_nobody_signed_in_every_intent_is_refused_and_no_transaction_is_made() {
    let mut host = Host::start_as("");
    for intent in intents() {
        let refused = host
            .call_on("nft", VIEW, intent.method, intent.args.clone())
            .expect_err("refused");
        assert!(
            refused.contains("not-signed-in"),
            "{}: {refused}",
            intent.method
        );
    }
    assert!(host.submitted.is_empty(), "{:?}", host.submitted);
}

#[test]
fn what_cannot_be_sent_is_refused_before_a_transaction_is_made_and_nothing_shows() {
    let mut page = Page::open();
    let long = "x".repeat(81);
    let give = |to: &str, memo: &str| psio::to_pssz(&(3u32, to.to_string(), memo.to_string()));
    let auto = |issuer: &str, on: bool| psio::to_pssz(&(issuer.to_string(), on));
    // (The text of a number is no name a person types.)
    let number_text = written(account(HASHED));
    for (method, args, why) in [
        // To oneself.
        ("give", give("alice", ""), "alice is you"),
        // To what is no name at all: nobody is asked about it.
        ("give", give("Not An Account", ""), "is not an account"),
        ("give", give("", ""), "is not an account"),
        ("give", give(&number_text, ""), "is not an account"),
        // To a name nobody registered: the host says there is no such account.
        ("give", give("nobody1", ""), "nobody1 is not an account"),
        // A memo the service does not take.
        ("give", give("carol", &long), "the memo is too long"),
        (
            "take",
            psio::to_pssz(&(9u32, long.clone())),
            "the memo is too long",
        ),
        (
            "take_back",
            psio::to_pssz(&(5u32, long.clone())),
            "the memo is too long",
        ),
        // An issuer that is no account: no name at all, and a name nobody
        // registered, on or off.
        (
            "set_auto_accept",
            auto("Not An Account", true),
            "Not An Account is not an account",
        ),
        ("set_auto_accept", auto("", true), "is not an account"),
        (
            "set_auto_accept",
            auto(&number_text, true),
            "is not an account",
        ),
        (
            "set_auto_accept",
            auto("nobody1", true),
            "nobody1 is not an account",
        ),
        (
            "set_auto_accept",
            auto("nobody1", false),
            "nobody1 is not an account",
        ),
    ] {
        let refused = page
            .host
            .call_on("nft", VIEW, method, args)
            .expect_err("refused");
        assert!(refused.contains(why), "{method}: {refused}");
    }
    assert!(page.host.submitted.is_empty(), "{:?}", page.host.submitted);
    assert!(page.host.items(page.page).is_empty());
    assert_eq!(page.host.reads.len(), page.reads);
    // (The host was asked only about what can be a name.)
    assert_eq!(
        page.host.typed,
        ["alice", "nobody1", "carol", "nobody1", "nobody1"]
    );
    // (A memo of the longest the service takes is sent.)
    let most = "x".repeat(80);
    assert!(page
        .host
        .call_on("nft", VIEW, "give", give("carol", &most))
        .is_ok());
    assert_eq!(page.host.submitted.len(), 1);
}

#[test]
fn an_nft_sent_to_an_account_that_accepts_it_at_once_shows_on_offer_until_the_service_says() {
    let mut page = Page::open();
    // carol accepts alice's NFTs at once. That is carol's alone to know:
    // alice's plugin is told nothing of it.
    assert!(page.host.node.set_auto("carol", "alice", true).len() == 1);
    page.host.hold_transactions = true;
    let give = psio::to_pssz(&(3u32, "carol".to_string(), String::new()));
    let request = page.host.view("give", give);
    // AT ONCE: on offer to carol, marked as not confirmed.
    let item = page.host.item(page.page);
    assert!(item.pending);
    let shown = page.query.read(&item.answer);
    assert_eq!(
        shown["data"]["mine"]["owned"][0],
        json!({"id": 3, "issuer": "alice", "offeredTo": "carol"})
    );
    // ONE action, the service's `transfer`.
    assert_eq!(page.host.submitted.len(), 1);
    assert_eq!(page.host.submitted[0][0].method, "transfer");
    // THE CHAIN'S WORD: offered AND accepted, in one block. The NFT is
    // carol's: gone from what alice owns and from what she has on offer.
    let said = page.host.chain(|node| node.transfer(3, "carol"));
    assert!(
        matches!(
            said.as_slice(),
            [NftUi::Offered { .. }, NftUi::Accepted { .. }]
        ),
        "{said:?}"
    );
    let item = page.host.item(page.page);
    assert_eq!((item.pending, item.block), (false, page.host.node.block));
    let shown = page.query.read(&item.answer);
    assert_eq!(shown, page.said());
    assert_eq!(owned(&shown), [5, 8]);
    assert_eq!(
        shown["data"]["mine"]["outgoing"],
        json!([{"id": 5, "issuer": "alice", "from": "alice", "to": "bob"}])
    );
    page.host.applied();
    assert_eq!(page.host.reply(request).expect("answered").method, OK);
    assert!(page.host.items(page.page).is_empty());
    assert_eq!(page.host.reads.len(), page.reads, "{:?}", page.host.reads);
}

#[test]
fn an_nft_somebody_else_made_keeps_who_made_it_from_the_start_and_through_what_the_user_does() {
    let mut host = Host::start();
    some_nfts(&mut host);
    // carol made NFT 21; bob has it, and offers it to alice. Who made it
    // is neither side of the offer.
    host.node.mint(21, "carol");
    host.node.credit(21, "bob");
    host.node.debit(21);
    host.node.credit(21, "alice");
    let mut page = Page::of(host);
    let first = page.query.read(&page.first.answer);
    assert_eq!(
        first["data"]["mine"]["incoming"][1],
        json!({"id": 21, "issuer": "carol", "from": "bob", "to": "alice"})
    );
    page.host.hold_transactions = true;
    // alice takes it: hers at once, with who made it; and so the service says.
    page.host
        .view("take", psio::to_pssz(&(21u32, String::new())));
    let item = page.host.item(page.page);
    assert!(item.pending);
    let hers = json!({"id": 21, "issuer": "carol", "offeredTo": ""});
    assert_eq!(
        page.query.read(&item.answer)["data"]["mine"]["owned"][3],
        hers
    );
    page.host.chain(|node| vec![node.debit(21)]);
    let item = page.host.item(page.page);
    assert!(!item.pending);
    assert_eq!(page.query.read(&item.answer), page.said());
    assert_eq!(
        page.query.read(&item.answer)["data"]["mine"]["owned"][3],
        hers
    );
    page.host.applied();
    // She sends it on to dave: on offer at once, with who made it.
    let give = psio::to_pssz(&(21u32, "dave".to_string(), String::new()));
    page.host.view("give", give);
    let item = page.host.item(page.page);
    assert!(item.pending);
    let sent_on = json!({"id": 21, "issuer": "carol", "from": "alice", "to": "dave"});
    let shown = page.query.read(&item.answer);
    assert_eq!(shown["data"]["mine"]["outgoing"][1], sent_on);
    page.host.chain(|node| node.transfer(21, "dave"));
    let item = page.host.item(page.page);
    assert!(!item.pending);
    assert_eq!(page.query.read(&item.answer), page.said());
    assert_eq!(
        page.query.read(&item.answer)["data"]["mine"]["outgoing"][1],
        sent_on
    );
    assert_eq!(page.host.reads.len(), page.reads, "{:?}", page.host.reads);
}

#[test]
fn auto_accept_is_set_issuer_by_issuer_and_shows_at_once() {
    let mut page = Page::open();
    page.host.hold_transactions = true;
    let auto = |issuer: &str, on: bool| psio::to_pssz(&(issuer.to_string(), on));
    let list = |page: &mut Page| -> (Value, bool) {
        let item = page.host.item(page.page);
        (
            page.query.read(&item.answer)["data"]["mine"]["autoAccept"].clone(),
            item.pending,
        )
    };
    let first = page.query.read(&page.first.answer);
    assert_eq!(first["data"]["mine"]["autoAccept"], json!(["carol"]));
    // OFF for carol, the one issuer that was on: taken off at once, marked.
    page.host.view("set_auto_accept", auto("carol", false));
    assert_eq!(list(&mut page), (json!([]), true));
    let action = &page.host.submitted[0][0];
    assert_eq!(action.method, "setAutoDebit");
    assert_eq!(
        action.data,
        Service::pack()
            .setAutoDebit(account("carol"), false)
            .rawData
            .to_vec()
    );
    // The service's word of it.
    page.host
        .chain(|node| node.set_auto("alice", "carol", false));
    assert_eq!(list(&mut page), (json!([]), false));
    page.host.applied();
    // ON for bob, then for carol again, both before the chain says
    // anything: both show, in the order of their numbers.
    page.host.view("set_auto_accept", auto("bob", true));
    assert_eq!(list(&mut page), (json!(["bob"]), true));
    page.host.view("set_auto_accept", auto("carol", true));
    let mut both = ["bob", "carol"];
    both.sort_by_key(|name| account(name));
    assert_eq!(list(&mut page), (json!(both), true));
    // The service's word of the second only: the first is still marked.
    page.host
        .chain(|node| node.set_auto("alice", "carol", true));
    assert_eq!(list(&mut page), (json!(both), true));
    page.host.chain(|node| node.set_auto("alice", "bob", true));
    let item = page.host.item(page.page);
    assert!(!item.pending);
    let shown = page.query.read(&item.answer);
    assert_eq!(shown["data"]["mine"]["autoAccept"], json!(both));
    assert_eq!(shown, page.said());
    page.host.applied();
    // WHAT IS ON ALREADY, turned on: the service changes nothing and says
    // nothing. Nothing shows differently but the mark, which comes off
    // when the block after the one it was applied in comes.
    page.host.view("set_auto_accept", auto("bob", true));
    assert_eq!(list(&mut page), (json!(both), true));
    page.host.node.block += 1;
    page.host.applied();
    let none = page.host.node.clone().set_auto("alice", "bob", true);
    assert!(none.is_empty(), "{none:?}");
    page.host.block(vec![]);
    assert!(page.host.items(page.page).is_empty());
    page.host.chain(|_| vec![]);
    assert_eq!(list(&mut page), (json!(both), false));
    assert_eq!(page.host.reads.len(), page.reads, "{:?}", page.host.reads);
}

#[test]
fn accept_and_offer_are_as_they_were_for_another_apps_plugin_and_for_nobody_else() {
    let mut host = Host::start();
    some_nfts(&mut host);
    // (An NFT the app `shop` made, which alice owns.)
    host.node.mint(20, "shop");
    host.node.credit(20, "alice");
    host.node.debit(20);
    let accept = psio::to_pssz(&(7u64, 9u32, "thanks".to_string()));
    let offer = psio::to_pssz(&(7u64, 20u32, "bob".to_string(), "yours".to_string()));
    // Another app's plugin: the action is added to the transaction IT
    // opened (its handle), and this plugin submits nothing.
    assert_eq!(
        host.call_on("shop", "shop", "accept", accept.clone()),
        Ok(vec![])
    );
    // (`offer`, by the app that made the NFT: the user is asked nothing.)
    assert_eq!(
        host.call_on("shop", "shop", "offer", offer.clone()),
        Ok(vec![])
    );
    let packed = [
        Service::pack().debit(9, memo("thanks")),
        Service::pack().credit(20, account("bob"), memo("yours")),
    ];
    assert_eq!(host.added.len(), 2, "{:?}", host.added);
    for ((handle, actions), packed) in host.added.iter().zip(&packed) {
        assert_eq!(*handle, 7);
        assert_eq!(actions.len(), 1);
        assert_eq!(
            MethodNumber::from(actions[0].method.as_str()),
            packed.method
        );
        assert_eq!(actions[0].data, packed.rawData.to_vec());
    }
    assert_eq!(
        host.added
            .iter()
            .map(|(_, actions)| actions[0].method.as_str())
            .collect::<Vec<_>>(),
        ["debit", "credit"]
    );
    assert!(host.questions.is_empty(), "{:?}", host.questions);
    // This app's own view, and the host: refused, as before.
    for (origin, from) in [("nft", VIEW), ("shop", "shop/view"), ("", "host")] {
        for (method, args) in [("accept", &accept), ("offer", &offer)] {
            let refused = host
                .call_on(origin, from, method, args.clone())
                .expect_err("refused");
            assert!(
                refused.contains("it is called by a plugin"),
                "{method} by {from}: {refused}"
            );
        }
    }
    assert_eq!(host.added.len(), 2);
    assert!(host.submitted.is_empty());
}
