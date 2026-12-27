//! The badge convention whole, without a host: a plugin that declares
//! `badge` and `badge_changed`, answers the one and raises the other. What
//! it sends is read from the outbox (`rt::testing`), as an app's own tests
//! read it.

use pcp::badge::{self, Badge, Notice};
use pcp::envelope::{Envelope, ERROR, OK, VIEWS};
use pcp::rt::testing as host;
use pcp::{interface, Result};
use psibase_client_plugin as pcp;
use std::cell::RefCell;

/// What the plugin tells its views: the interface a host takes for the
/// plugin's events (its name ends `.events`).
pub mod events {
    use psibase_client_plugin::badge::Badge;
    use psibase_client_plugin::interface;

    interface! {
        pub trait Api = "test.events" {
            /// The app's badge is another now: the whole new value.
            fn badge_changed(badge: Badge);
        }
    }
}

interface! {
    pub trait Api = "test" {
        /// What waits for the person in this app, and what it would tell them.
        fn badge() -> Badge;
    }
}

thread_local! {
    /// What the plugin holds: whose it is, and their badge.
    static HELD: RefCell<(String, Badge)> = RefCell::new((String::new(), Badge::default()));
}

struct Plugin;

impl ApiHandler for Plugin {
    async fn badge(&self) -> Result<Badge> {
        let (me, value) = HELD.with(|held| held.borrow().clone());
        badge::answer(&me, value)
    }
}

pcp::export! {
    interfaces: [api::Tag, events::api::Tag],
    tables: [],
    dispatch: |m: pcp::Incoming| async move { api_dispatch(&Plugin, &m.method, &m.body).await },
}

const ALICE: &str = "alice-4821";
const BOBBY: &str = "bobby-7302";
const VIEW: &str = "test/view";

fn start() {
    host::reset();
    HELD.with(|held| *held.borrow_mut() = (String::new(), Badge::default()));
    host::login(__dispatcher, ALICE, "test", "c0ffee");
    assert!(host::sent().is_empty());
}

/// Something happened in the app: the plugin holds `value` for `account`,
/// and has not said so.
fn holds(account: &str, value: &Badge) {
    HELD.with(|held| *held.borrow_mut() = (account.to_string(), value.clone()));
}

/// The same, and the plugin says so, as it does at every change. Whether
/// the event was raised.
fn changes(account: &str, value: &Badge) -> bool {
    holds(account, value);
    badge::say(account, value)
}

/// `from` asks `badge`, on a chain of requests that a view of `origin`
/// started. Everything the plugin sent for it.
fn asked(from: &str, origin: &str, request: u64) -> Vec<Envelope> {
    pcp::rt::deliver(
        Envelope {
            instance: pcp::rt::instance(),
            request,
            from: from.to_string(),
            origin: Some(origin.to_string()),
            method: badge::METHOD.to_string(),
            body: psio::to_pssz(&()),
            ..Envelope::default()
        },
        __dispatcher,
    );
    host::sent()
}

/// The one envelope of `sent`.
fn one(sent: Vec<Envelope>) -> Envelope {
    assert_eq!(sent.len(), 1, "{sent:?}");
    sent.into_iter().next().unwrap()
}

/// The answer in a reply to `request`.
fn answered(reply: &Envelope, request: u64, to: &str) -> Badge {
    assert_eq!(
        (reply.in_reply_to, reply.to.as_str(), reply.method.as_str()),
        (Some(request), to, OK)
    );
    psio::from_pssz(&reply.body).unwrap()
}

/// The failure in a reply to `request`.
fn refused(reply: &Envelope, request: u64, to: &str) -> String {
    assert_eq!(
        (reply.in_reply_to, reply.to.as_str(), reply.method.as_str()),
        (Some(request), to, ERROR)
    );
    psio::from_pssz(&reply.body).unwrap()
}

/// The value an envelope raises as `badge_changed` to the app's views: read
/// by the record the plugin's own events interface declares.
fn raised(event: &Envelope) -> Badge {
    assert_eq!(
        (
            event.to.as_str(),
            event.method.as_str(),
            event.request,
            event.in_reply_to
        ),
        (VIEWS, "badge_changed", 0, None)
    );
    psio::from_pssz::<events::api::args::badge_changed>(&event.body)
        .unwrap()
        .badge
}

fn notice(id: u64, title: &str, text: &str, path: &str, at: u32) -> Notice {
    Notice {
        id,
        title: title.to_string(),
        text: text.to_string(),
        path: path.to_string(),
        at,
    }
}

/// Two messages wait. The ids are either side of what a page's number
/// holds exactly (2^53 - 1).
fn two() -> Badge {
    Badge::of(
        2,
        [
            notice(
                9_007_199_254_740_991,
                "Sam Okoro",
                "The draft is in our folder",
                "",
                1_800_000_100,
            ),
            notice(
                9_007_199_254_740_993,
                "Dana Reyes",
                "Lunch on Friday?",
                "/chat/dana-5503",
                1_800_000_300,
            ),
        ],
    )
    .unwrap()
}

/// A third came.
fn three() -> Badge {
    let mut notices = two().notices;
    notices.push(notice(
        9_007_199_254_740_994,
        "Dana Reyes",
        "Or Thursday",
        "/chat/dana-5503",
        1_800_000_360,
    ));
    Badge::of(3, notices).unwrap()
}

/// THE TEXT A PAGE IS HANDED for [`two`]: the reader's test reads this same
/// text (common-lib `test/badge.test.mjs`, `AS_A_PAGE_IS_HANDED_IT`). An
/// id above 2^53 - 1 is digits as text, one at or below is a number.
const TWO_AS_A_PAGE_IS_HANDED_IT: &str = r#"{"count":2,"notices":[{"id":"9007199254740993","title":"Dana Reyes","text":"Lunch on Friday?","path":"/chat/dana-5503","at":1800000300},{"id":9007199254740991,"title":"Sam Okoro","text":"The draft is in our folder","path":"","at":1800000100}]}"#;

#[test]
fn a_plugin_declares_both_answers_badge_and_raises_badge_changed() {
    use psio::pssz::schema_ir::Schema;
    use psio::pssz_dynamic::json::pssz_to_json;
    start();
    holds(ALICE, &two());

    // The app's own view asks: the badge as the plugin holds it.
    let reply = one(asked(VIEW, "test", 7));
    assert_eq!(answered(&reply, 7, VIEW), two());
    // As a page is handed it: the host reads the packed answer by the
    // plugin's own schema and writes it as text.
    let schema: Schema = psio::from_pssz(&__schema()).unwrap();
    let method = schema
        .interfaces
        .iter()
        .filter(|i| !i.name.ends_with(".events"))
        .find_map(|i| i.funcs.iter().find(|f| f.name == badge::METHOD))
        .expect("the plugin declares `badge`");
    let (text, _) =
        pssz_to_json::<psio::IJson>(&schema, method.result.as_ref().unwrap(), &reply.body).unwrap();
    assert_eq!(text, TWO_AS_A_PAGE_IS_HANDED_IT);

    // Something came: the plugin says the value as it is now, and its views
    // are told the whole of it.
    assert!(changes(ALICE, &three()));
    let event = one(host::sent());
    assert_eq!(raised(&event), three());
    // As a page is handed it: an object by the event's parameter name.
    let arguments = schema
        .get("test.events.badge_changed")
        .expect("the plugin declares `badge_changed` among its events");
    let (text, _) = pssz_to_json::<psio::IJson>(&schema, arguments, &event.body).unwrap();
    assert!(
        text.starts_with(r#"{"badge":{"count":3,"notices":[{"id":"9007199254740994","title":"Dana Reyes","text":"Or Thursday","#),
        "{text}"
    );
}

#[test]
fn badge_changed_is_raised_only_when_the_value_differs_from_what_was_last_said() {
    start();
    assert!(changes(ALICE, &two()));
    assert_eq!(raised(&one(host::sent())), two());
    // The plugin looked again (a block came, a table was written) and the
    // badge is what it was: nobody is told anything.
    assert!(!changes(ALICE, &two()));
    assert_eq!(host::sent(), []);
    assert!(changes(ALICE, &three()));
    assert_eq!(raised(&one(host::sent())), three());
    // Back to an earlier value differs from what was LAST said.
    assert!(changes(ALICE, &two()));
    assert_eq!(raised(&one(host::sent())), two());
}

#[test]
fn after_the_account_changed_the_old_accounts_value_is_not_raised_and_the_new_ones_first_is() {
    start();
    assert!(changes(ALICE, &two()));
    assert_eq!(raised(&one(host::sent())), two());

    // Another account is signed in.
    host::login(__dispatcher, BOBBY, "test", "c0ffee");
    assert_eq!(host::sent(), []);
    // Something the plugin began for alice ends now, and says her badge.
    assert!(!badge::say(ALICE, &three()));
    assert_eq!(host::sent(), [], "her badge is not said to him");
    // His first value is the very one she was told last: he was told
    // nothing, so it is said.
    assert!(changes(BOBBY, &two()));
    assert_eq!(raised(&one(host::sent())), two());
    assert!(!changes(BOBBY, &two()));
    assert_eq!(host::sent(), []);
}

#[test]
fn badge_is_answered_to_the_apps_own_view_and_to_nobody_else() {
    const NOT_FOR_YOU: &str = "badge: an app's badge is answered to its own view";
    start();
    holds(ALICE, &two());
    // The landing page's plugin (which is answered an app's card), by the
    // name the card's gate lets through.
    let landing = pcp::card::LANDING;
    assert_eq!(
        refused(&one(asked(landing, landing, 1)), 1, landing),
        NOT_FOR_YOU
    );
    // Another app's plugin, for its own page.
    assert_eq!(
        refused(&one(asked("shop", "shop", 2)), 2, "shop"),
        NOT_FOR_YOU
    );
    // Another app's plugin, asked by this app's own view to do something.
    assert_eq!(
        refused(&one(asked("shop", "test", 3)), 3, "shop"),
        NOT_FOR_YOU
    );
    // A view of another app (no host carries one here; were one to).
    assert_eq!(
        refused(&one(asked("shop/view", "shop", 4)), 4, "shop/view"),
        NOT_FOR_YOU
    );
    // The app's own view.
    assert_eq!(answered(&one(asked(VIEW, "test", 5)), 5, VIEW), two());
}

#[test]
fn an_answer_is_something_said() {
    start();
    holds(ALICE, &two());
    // The first thing an account is told is the answer alone: no view
    // holds another value, so no event goes with it.
    assert_eq!(answered(&one(asked(VIEW, "test", 1)), 1, VIEW), two());
    // The plugin then says the same value, as it does when it has looked:
    // it was said already.
    assert!(!changes(ALICE, &two()));
    assert_eq!(host::sent(), []);

    // The plugin holds another value and is asked before it said so: the
    // views that follow the event are told too, before the answer.
    holds(ALICE, &three());
    let sent = asked(VIEW, "test", 2);
    assert_eq!(sent.len(), 2, "{sent:?}");
    assert_eq!(raised(&sent[0]), three());
    assert_eq!(answered(&sent[1], 2, VIEW), three());
    assert!(!changes(ALICE, &three()));
    assert_eq!(host::sent(), []);
}

#[test]
fn a_badge_the_plugin_holds_for_another_account_is_not_answered() {
    start();
    holds(ALICE, &two());
    // Another account is signed in; what the plugin holds is still hers.
    host::login(__dispatcher, BOBBY, "test", "c0ffee");
    assert_eq!(
        refused(&one(asked(VIEW, "test", 1)), 1, VIEW),
        "badge: the account this badge is of is not the one signed in"
    );
}

#[test]
fn a_module_as_new_has_said_nothing() {
    start();
    assert!(changes(ALICE, &two()));
    assert_eq!(raised(&one(host::sent())), two());
    // The played host starts the module again (`rt::testing::reset`), in
    // the same thread: what the earlier start said is not remembered.
    start();
    assert!(changes(ALICE, &two()));
    assert_eq!(raised(&one(host::sent())), two());
}
