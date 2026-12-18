//! The permissions the Profiles plugin keeps: a row of its own table
//! `Permission` for an app, written when the user gave one in Profiles' own
//! view and removed when it was taken back. The row is the whole
//! permission: the plugin decides from it, and no host is told of it. No
//! node and no broker: a host is played here.

mod common;

use common::{Host, VIEW};
use psibase_client_plugin::rt::testing as broker;

trait Counts {
    fn changes(&mut self) -> usize;
    fn permissions(&self) -> usize;
    fn presented(&mut self) -> usize;
}

impl Counts for Host {
    /// How often the views were told `permission_changed` since last asked.
    fn changes(&mut self) -> usize {
        self.told("permission_changed")
    }

    fn permissions(&self) -> usize {
        self.store.len("Permission")
    }

    /// How often the plugin asked the host to present its view since last asked.
    fn presented(&mut self) -> usize {
        let n = self.other.iter().filter(|m| *m == "present").count();
        self.other.clear();
        n
    }
}

fn app(name: &str) -> Vec<u8> {
    psio::to_pssz(&(name.to_string(),))
}

fn row(host: &Host, name: &str) -> Option<Vec<u8>> {
    host.store
        .get("Permission", &psio::to_key(&name.to_string()))
}

#[test]
fn a_permission_given_in_profiles_own_view_is_a_row_of_its_own_and_taking_it_back_removes_it() {
    let mut host = Host::start();
    host.view("grant", app("shop")).unwrap();
    assert!(row(&host, "shop").is_some(), "written down");
    host.view("grant", app("bank")).unwrap();
    assert_eq!(host.permissions(), 2);
    assert_eq!(host.changes(), 2, "the views were told of each");

    // One of two apps' permissions is taken back: that app's, nobody else's.
    host.view("revoke", app("shop")).unwrap();
    assert_eq!(row(&host, "shop"), None);
    assert!(row(&host, "bank").is_some());
    // Again (it changes nothing), and for names nothing is kept for.
    host.view("revoke", app("shop")).unwrap();
    host.view("revoke", app("profiles")).unwrap();
    host.view("revoke", app("Not A Name")).unwrap();
    assert_eq!(host.permissions(), 1);
    host.view("revoke", app("bank")).unwrap();
    assert_eq!(host.permissions(), 0);
    // The permission is the row and nothing else: the host was asked for its tables only.
    assert_eq!(host.other, Vec::<String>::new());
}

#[test]
fn a_permission_for_profiles_itself_and_for_a_name_no_app_has_is_kept_and_removed_as_any() {
    let mut host = Host::start();
    host.view("grant", app("profiles")).unwrap();
    assert_eq!(host.permissions(), 1);
    // And one for an account whose name no app can have (the broker's
    // rule: a letter first, and not a node-local service's).
    host.view("grant", app("x-local")).unwrap();
    assert_eq!(host.permissions(), 2);
    host.view("grant", app("1digit")).unwrap();
    assert_eq!(host.permissions(), 3);
    host.view("revoke", app("x-local")).unwrap();
    host.view("revoke", app("1digit")).unwrap();
    assert_eq!(host.permissions(), 1);
}

#[test]
fn nothing_another_apps_view_started_gives_a_permission() {
    let mut host = Host::start();
    // Shop's plugin reads a profile, on a request shop's view started: the
    // question goes to the user; nothing is given.
    let asked = host
        .call_on("shop", "shop", "profile", app("bob"))
        .unwrap_err();
    assert!(asked.starts_with("needs-user: profiles "), "{asked}");
    let id = asked
        .split(' ')
        .nth(2)
        .unwrap()
        .trim_end_matches(':')
        .to_string();
    // (The id names a record and cannot be guessed: 128 random bits.)
    assert!(
        id.len() == 32 && id.chars().all(|c| c.is_ascii_hexdigit()),
        "{id}"
    );
    assert_eq!(host.permissions(), 0);

    // The commands that give one, reached on a chain of requests shop's
    // view started (shop's plugin; and, were the broker ever to let it
    // through, Profiles' own view's name): refused, nothing written.
    for from in ["shop", VIEW] {
        assert!(
            host.call_on("shop", from, "grant", app("shop")).is_err(),
            "{from}"
        );
        assert!(
            host.call_on(
                "shop",
                from,
                "answer_request",
                psio::to_pssz(&(id.clone(), true))
            )
            .is_err(),
            "{from}"
        );
    }
    assert_eq!(host.permissions(), 0);

    // The user allows it in Profiles' own view: given there, and the
    // request is done with.
    host.view("answer_request", psio::to_pssz(&(id, true)))
        .unwrap();
    assert!(row(&host, "shop").is_some());
    assert!(
        host.other.iter().any(|m| m == "dismiss"),
        "{:?}",
        host.other
    );
}

#[test]
fn a_request_the_user_refuses_gives_no_permission() {
    let mut host = Host::start();
    let asked = host
        .call_on("shop", "shop", "profile", app("bob"))
        .unwrap_err();
    let id = asked
        .split(' ')
        .nth(2)
        .unwrap()
        .trim_end_matches(':')
        .to_string();
    host.view("answer_request", psio::to_pssz(&(id, false)))
        .unwrap();
    assert_eq!(host.permissions(), 0);
}

// ---- asked once (the Forum → Profiles flow in the dock, 2026-12-10) ----

fn id_of(refusal: &str) -> String {
    refusal
        .split(' ')
        .nth(2)
        .unwrap()
        .trim_end_matches(':')
        .to_string()
}

#[test]
fn the_calls_an_app_makes_together_are_one_request_and_one_question() {
    let mut host = Host::start();
    // A page that shows five accounts asks for five profiles at once.
    let ids: Vec<String> = ["bob", "carol", "dave", "erin", "frank"]
        .iter()
        .map(|who| {
            id_of(
                &host
                    .call_on("forum", "forum", "profile", app(who))
                    .unwrap_err(),
            )
        })
        .collect();
    assert!(ids.iter().all(|id| *id == ids[0]), "{ids:?}");
    assert_eq!(host.store.len("Asked"), 1);
    // Each joins the one question (the host holds them all for the one decision).
    assert_eq!(host.presented(), 5);
    assert_eq!(host.store.len("Raised"), 1);
}

#[test]
fn a_question_that_was_put_off_is_not_raised_again_by_the_apps_next_calls() {
    let mut host = Host::start();
    let first = host
        .call_on("forum", "forum", "profile", app("bob"))
        .unwrap_err();
    assert_eq!(host.presented(), 1);
    // "Not now": the host ended the presentation, and the plugin hears
    // nothing. The app asks again half a minute later, and later still.
    for wait in &[30_000u64, 60_000, 3_600_000] {
        broker::advance(*wait);
        let again = host
            .call_on("forum", "forum", "profile", app("carol"))
            .unwrap_err();
        assert_eq!(id_of(&again), id_of(&first), "the same request waits");
        assert!(again.starts_with("needs-user: profiles "), "{again}");
        assert_eq!(host.presented(), 0, "after {wait} ms");
    }
    assert_eq!(host.store.len("Asked"), 1);
    // A day later it comes up once more.
    broker::advance(24 * 3_600_000);
    host.call_on("forum", "forum", "profile", app("bob"))
        .unwrap_err();
    assert_eq!(host.presented(), 1);
    // Decided in Profiles meanwhile: nothing is left of the question.
    host.view("answer_request", psio::to_pssz(&(id_of(&first), true)))
        .unwrap();
    assert_eq!((host.store.len("Asked"), host.store.len("Raised")), (0, 0));
}

#[test]
fn a_no_is_kept_and_the_app_is_not_asked_about_again() {
    let mut host = Host::start();
    let asked = host
        .call_on("forum", "forum", "profile", app("bob"))
        .unwrap_err();
    host.view("answer_request", psio::to_pssz(&(id_of(&asked), false)))
        .unwrap();
    assert!(
        host.other.iter().any(|m| m == "dismiss"),
        "the host is told it is decided: {:?}",
        host.other
    );
    host.other.clear();
    // Kept by the host: it is there for the next instance of the plugin.
    assert_eq!(host.store.len("Declined"), 1);
    assert_eq!(
        (host.store.len("Asked"), host.store.len("Permission")),
        (0, 0)
    );
    // The app's next calls, now and much later: `declined`, at once, with no question.
    for wait in &[0u64, 31_000, 48 * 3_600_000] {
        broker::advance(*wait);
        let refused = host
            .call_on("forum", "forum", "profile", app("bob"))
            .unwrap_err();
        assert!(refused.starts_with("declined: "), "{refused}");
    }
    assert_eq!(host.presented(), 0);
    assert_eq!(host.store.len("Asked"), 0, "no request is written for it");

    // Only Profiles' own view changes it.
    assert!(host
        .call_on("forum", "forum", "ask_again", app("forum"))
        .is_err());
    assert!(host
        .call_on("forum", VIEW, "ask_again", app("forum"))
        .is_err());
    assert_eq!(host.store.len("Declined"), 1);
    // "Ask me again": the next call raises the question.
    host.view("ask_again", app("forum")).unwrap();
    assert_eq!(host.store.len("Declined"), 0);
    let asked = host
        .call_on("forum", "forum", "profile", app("bob"))
        .unwrap_err();
    assert!(asked.starts_with("needs-user: "), "{asked}");
    assert_eq!(host.presented(), 1);
    // Allowed this time: the no is gone and the yes is kept.
    host.view("answer_request", psio::to_pssz(&(id_of(&asked), false)))
        .unwrap();
    host.view("grant", app("forum")).unwrap();
    assert_eq!(
        (host.store.len("Declined"), host.store.len("Permission")),
        (0, 1)
    );
}

#[test]
fn a_permission_taken_back_is_asked_about_again_at_once() {
    let mut host = Host::start();
    let asked = host
        .call_on("forum", "forum", "profile", app("bob"))
        .unwrap_err();
    host.view("answer_request", psio::to_pssz(&(id_of(&asked), true)))
        .unwrap();
    host.other.clear();
    host.view("revoke", app("forum")).unwrap();
    let again = host
        .call_on("forum", "forum", "profile", app("bob"))
        .unwrap_err();
    assert!(again.starts_with("needs-user: "), "{again}");
    assert_eq!(host.presented(), 1);
}

#[test]
fn a_list_of_accounts_asked_for_in_one_call_is_one_request_and_one_question() {
    let mut host = Host::start();
    // `profiles(accounts)`: what an app that shows a list of people asks.
    let many =
        |names: &[&str]| psio::to_pssz(&(names.iter().map(|n| n.to_string()).collect::<Vec<_>>(),));
    let asked = host
        .call_on(
            "contacts",
            "contacts",
            "profiles",
            many(&["bob", "carol", "dave"]),
        )
        .unwrap_err();
    assert!(asked.starts_with("needs-user: profiles "), "{asked}");
    assert_eq!(host.presented(), 1, "one question for the whole list");
    // The app's next list, while the user has not decided: the same request, and no second question.
    let again = host
        .call_on("contacts", "contacts", "profiles", many(&["erin", "frank"]))
        .unwrap_err();
    assert_eq!(id_of(&again), id_of(&asked));
    assert_eq!(host.store.len("Asked"), 1);
    assert_eq!(host.store.len("Raised"), 1);
    // An empty list asks nothing; more than the most is refused whole.
    assert_eq!(
        psio::from_pssz::<Vec<profiles_client_plugin::api::Profile>>(
            &host
                .call_on("contacts", "contacts", "profiles", many(&[]))
                .unwrap()
        )
        .unwrap()
        .len(),
        0
    );
    let names: Vec<String> = (0..=profiles_client_plugin::api::MAX_PROFILES)
        .map(|i| format!("acct{i}"))
        .collect();
    let too_many = host
        .call_on("contacts", "contacts", "profiles", psio::to_pssz(&(names,)))
        .unwrap_err();
    assert!(too_many.contains("at most"), "{too_many}");
}
