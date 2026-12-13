//! What the Profiles plugin tells the host about the permissions it keeps:
//! `vouch(app)` when the user gave one in Profiles' own view, `unvouch(app)`
//! when it was taken back (the table has one row for an app, so then none
//! remains). No node and no broker: a host is played here.

use profiles_client_plugin::__dispatcher as plugin;
use psibase_client_plugin::envelope::{Envelope, ERROR, HOST, OK, VIEWS};
use psibase_client_plugin::host::api::args;
use psibase_client_plugin::rt::{self, testing as broker};
use psibase_client_plugin::store::Store;

const VIEW: &str = "profiles/view";

/// The host: the persistent tables, and what the plugin told it.
#[derive(Default)]
struct Host {
    store: Store,
    /// `vouch` and `unvouch` as they came: (method, app).
    told: Vec<(String, String)>,
    /// What `vouch` is answered with, if not ok.
    refuses: Option<String>,
    /// What `unvouch` is answered with, if not ok.
    refuses_unvouch: Option<String>,
    /// The events the plugin told its views, by name.
    events: Vec<String>,
    /// Every other request to the host, by method.
    other: Vec<String>,
}

impl Host {
    fn start() -> Host {
        broker::reset();
        let mut host = Host::default();
        broker::login(plugin, "alice", "profiles", "c0ffee");
        host.serve(None);
        host
    }

    /// Answers what the plugin asks of the host until nothing more comes.
    /// The reply to `request`, if one was among it.
    fn serve(&mut self, request: Option<u64>) -> Option<Envelope> {
        let mut reply = None;
        for _ in 0..200 {
            let out = broker::sent();
            if out.is_empty() {
                return reply;
            }
            for envelope in out {
                if request.is_some() && envelope.in_reply_to == request {
                    reply = Some(envelope);
                    continue;
                }
                if envelope.to == VIEWS {
                    self.events.push(envelope.method.clone());
                }
                if envelope.to != HOST || envelope.in_reply_to.is_some() || envelope.request == 0 {
                    continue;
                }
                let (method, body) = match envelope.method.as_str() {
                    "table_get" => {
                        let a: args::table_get = psio::from_pssz(&envelope.body).unwrap();
                        (OK, psio::to_pssz(&self.store.get(&a.table, &a.key)))
                    }
                    "table_range" => {
                        let a: args::table_range = psio::from_pssz(&envelope.body).unwrap();
                        (
                            OK,
                            psio::to_pssz(&self.store.range(&a.table, &a.page).unwrap()),
                        )
                    }
                    "table_apply" => {
                        let a: args::table_apply = psio::from_pssz(&envelope.body).unwrap();
                        (OK, psio::to_pssz(&self.store.apply(&a.writes)))
                    }
                    "vouch" | "unvouch" => {
                        let (app,): (String,) =
                            psio::from_pssz(&envelope.body).expect("the arguments are one String");
                        self.told.push((envelope.method.clone(), app));
                        match (
                            &self.refuses,
                            &self.refuses_unvouch,
                            envelope.method.as_str(),
                        ) {
                            (Some(why), _, "vouch") | (_, Some(why), "unvouch") => {
                                (ERROR, psio::to_pssz(why))
                            }
                            _ => (OK, Vec::new()),
                        }
                    }
                    other => {
                        self.other.push(other.to_string());
                        (OK, Vec::new())
                    }
                };
                broker::reply(plugin, envelope.request, method, body);
            }
        }
        panic!("the plugin never came to rest");
    }

    /// A request of `from` on a chain of requests that `origin`'s view started.
    fn call_on(
        &mut self,
        origin: &str,
        from: &str,
        request: u64,
        method: &str,
        body: Vec<u8>,
    ) -> Result<Vec<u8>, String> {
        let envelope = Envelope {
            instance: rt::instance(),
            request,
            from: from.to_string(),
            origin: Some(origin.to_string()),
            method: method.to_string(),
            body,
            ..Envelope::default()
        };
        rt::deliver(envelope, plugin);
        let reply = self.serve(Some(request)).expect("an answer");
        if reply.method == OK {
            Ok(reply.body)
        } else {
            Err(psio::from_pssz::<String>(&reply.body).unwrap())
        }
    }

    /// A request of Profiles' own view.
    fn view(&mut self, request: u64, method: &str, body: Vec<u8>) -> Result<Vec<u8>, String> {
        self.call_on("profiles", VIEW, request, method, body)
    }

    fn told(&mut self) -> Vec<(String, String)> {
        std::mem::take(&mut self.told)
    }

    /// How often the views were told `permission_changed` since last asked.
    fn changes(&mut self) -> usize {
        std::mem::take(&mut self.events)
            .iter()
            .filter(|e| *e == "permission_changed")
            .count()
    }

    fn permissions(&self) -> usize {
        self.store.len("Permission")
    }
}

fn said(method: &str, app: &str) -> (String, String) {
    (method.to_string(), app.to_string())
}

fn app(name: &str) -> Vec<u8> {
    psio::to_pssz(&(name.to_string(),))
}

#[test]
fn a_permission_given_in_profiles_own_view_is_vouched_for_once_and_taking_it_back_unvouches() {
    let mut host = Host::start();
    assert_eq!(
        host.told(),
        vec![],
        "nothing is said from the table when the plugin starts"
    );
    host.view(11, "grant", app("shop")).unwrap();
    assert_eq!(host.permissions(), 1, "written down");
    assert_eq!(host.told(), vec![said("vouch", "shop")], "once");
    host.view(12, "grant", app("bank")).unwrap();
    assert_eq!(host.told(), vec![said("vouch", "bank")]);

    // One of two apps' permissions is taken back: that app's, nobody else's.
    host.view(13, "revoke", app("shop")).unwrap();
    assert_eq!(host.permissions(), 1);
    assert_eq!(host.told(), vec![said("unvouch", "shop")]);
    // Again (it changes nothing); never for a name that could not have
    // been vouched for.
    host.view(14, "revoke", app("shop")).unwrap();
    assert_eq!(host.told(), vec![said("unvouch", "shop")]);
    host.view(15, "revoke", app("profiles")).unwrap();
    host.view(16, "revoke", app("Not A Name")).unwrap();
    assert_eq!(host.told(), vec![]);
    host.view(17, "revoke", app("bank")).unwrap();
    assert_eq!(host.permissions(), 0);
    assert_eq!(host.told(), vec![said("unvouch", "bank")]);
}

#[test]
fn a_permission_for_profiles_itself_is_kept_as_before_and_not_vouched_for() {
    let mut host = Host::start();
    host.view(11, "grant", app("profiles")).unwrap();
    assert_eq!(host.permissions(), 1);
    assert_eq!(host.told(), vec![]);
    // Nor one for an account whose name no app can have (the broker's
    // rule: a letter first, and not a node-local service's): the host would refuse it.
    host.view(12, "grant", app("x-local")).unwrap();
    assert_eq!(host.permissions(), 2);
    host.view(13, "grant", app("1digit")).unwrap();
    assert_eq!(host.permissions(), 3);
    host.view(14, "revoke", app("x-local")).unwrap();
    host.view(15, "revoke", app("1digit")).unwrap();
    assert_eq!(host.permissions(), 1);
    assert_eq!(host.told(), vec![]);
}

#[test]
fn nothing_another_apps_view_started_gives_a_permission_or_vouches() {
    let mut host = Host::start();
    // Shop's plugin reads a profile, on a request shop's view started: the
    // question goes to the user; nothing is given, nothing vouched for.
    let asked = host
        .call_on("shop", "shop", 21, "profile", app("bob"))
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
    assert_eq!(host.told(), vec![]);

    // The commands that give one, reached on a chain of requests shop's
    // view started (shop's plugin; and, were the broker ever to let it
    // through, Profiles' own view's name): refused, nothing written,
    // nothing vouched for.
    for (from, request) in [("shop", 22u64), (VIEW, 23)] {
        assert!(
            host.call_on("shop", from, request, "grant", app("shop"))
                .is_err(),
            "{from}"
        );
        assert!(
            host.call_on(
                "shop",
                from,
                request + 10,
                "answer_request",
                psio::to_pssz(&(id.clone(), true))
            )
            .is_err(),
            "{from}"
        );
    }
    assert_eq!(host.permissions(), 0);
    assert_eq!(host.told(), vec![]);

    // The user allows it in Profiles' own view: given there, vouched for
    // there, once; and the request is done with.
    host.view(24, "answer_request", psio::to_pssz(&(id, true)))
        .unwrap();
    assert_eq!(host.permissions(), 1);
    assert_eq!(host.told(), vec![said("vouch", "shop")]);
    assert!(
        host.other.iter().any(|m| m == "dismiss"),
        "{:?}",
        host.other
    );
}

#[test]
fn a_request_the_user_refuses_is_not_vouched_for() {
    let mut host = Host::start();
    let asked = host
        .call_on("shop", "shop", 21, "profile", app("bob"))
        .unwrap_err();
    let id = asked
        .split(' ')
        .nth(2)
        .unwrap()
        .trim_end_matches(':')
        .to_string();
    host.view(22, "answer_request", psio::to_pssz(&(id, false)))
        .unwrap();
    assert_eq!(host.permissions(), 0);
    assert_eq!(host.told(), vec![]);
}

fn row(host: &Host, name: &str) -> Option<Vec<u8>> {
    host.store
        .get("Permission", &psio::to_key(&name.to_string()))
}

#[test]
fn a_host_that_refuses_the_vouch_fails_the_grant_in_its_own_words_and_the_table_is_as_it_was() {
    let mut host = Host::start();
    // No permission before: none after.
    host.refuses = Some("a permission is given in a page of profiles".to_string());
    let failed = host.view(11, "grant", app("shop")).unwrap_err();
    assert!(
        failed.contains("a permission is given in a page of profiles"),
        "{failed}"
    );
    assert_eq!(host.told(), vec![said("vouch", "shop")]);
    assert_eq!(host.permissions(), 0, "no new row is left");
    assert_eq!(
        host.changes(),
        2,
        "the views were told of the row, and of its going"
    );

    // A permission before: that one after, byte for byte (a later grant
    // would have written another time into it).
    host.refuses = None;
    host.view(12, "grant", app("shop")).unwrap();
    let before = row(&host, "shop").expect("the row");
    host.told();
    host.changes();
    broker::advance(5_000);
    host.refuses = Some("not now".to_string());
    assert!(host
        .view(13, "grant", app("shop"))
        .unwrap_err()
        .contains("not now"));
    assert_eq!(
        row(&host, "shop"),
        Some(before),
        "the row that was there, byte for byte"
    );
    assert_eq!(host.changes(), 2);

    // A request another app made stays waiting when the host refuses.
    let asked = host
        .call_on("bank", "bank", 21, "profile", app("bob"))
        .unwrap_err();
    let id = asked
        .split(' ')
        .nth(2)
        .unwrap()
        .trim_end_matches(':')
        .to_string();
    host.other.clear();
    let failed = host
        .view(22, "answer_request", psio::to_pssz(&(id.clone(), true)))
        .unwrap_err();
    assert!(failed.contains("not now"), "{failed}");
    assert_eq!(row(&host, "bank"), None);
    assert_eq!(host.store.len("Asked"), 1, "still waiting");
    assert!(
        host.other.iter().all(|m| m != "dismiss"),
        "{:?}",
        host.other
    );
    host.refuses = None;
    host.view(23, "answer_request", psio::to_pssz(&(id, true)))
        .unwrap();
    assert!(row(&host, "bank").is_some());
    assert_eq!(host.store.len("Asked"), 0);
}

#[test]
fn a_permission_taken_back_while_the_host_cannot_be_told_fails_with_a_kind_of_its_own_and_again_mends_it(
) {
    let mut host = Host::start();
    host.view(11, "grant", app("shop")).unwrap();
    host.told();
    host.changes();
    host.refuses_unvouch = Some("host: the record could not be written".to_string());
    let failed = host.view(12, "revoke", app("shop")).unwrap_err();
    assert_eq!(
        failed,
        "unvouch-failed: shop's permission is taken back here, but the host could not be told to forget it (the record could not be written): take it back again"
    );
    assert_eq!(host.permissions(), 0, "the removal stands");
    assert_eq!(host.changes(), 1, "and the views were told");
    // Again, with no row there: the host's note is cleared, and that is success.
    host.refuses_unvouch = None;
    host.told();
    host.view(13, "revoke", app("shop")).unwrap();
    assert_eq!(host.told(), vec![said("unvouch", "shop")]);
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

impl Host {
    /// How often the plugin asked the host to present its view since last asked.
    fn presented(&mut self) -> usize {
        let n = self.other.iter().filter(|m| *m == "present").count();
        self.other.clear();
        n
    }
}

#[test]
fn the_calls_an_app_makes_together_are_one_request_and_one_question() {
    let mut host = Host::start();
    // A page that shows five accounts asks for five profiles at once.
    let ids: Vec<String> = ["bob", "carol", "dave", "erin", "frank"]
        .iter()
        .enumerate()
        .map(|(i, who)| {
            id_of(
                &host
                    .call_on("forum", "forum", 21 + i as u64, "profile", app(who))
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
        .call_on("forum", "forum", 21, "profile", app("bob"))
        .unwrap_err();
    assert_eq!(host.presented(), 1);
    // "Not now": the host ended the presentation, and the plugin hears
    // nothing. The app asks again half a minute later, and later still.
    for (i, wait) in [30_000u64, 60_000, 3_600_000].iter().enumerate() {
        broker::advance(*wait);
        let again = host
            .call_on("forum", "forum", 30 + i as u64, "profile", app("carol"))
            .unwrap_err();
        assert_eq!(id_of(&again), id_of(&first), "the same request waits");
        assert!(again.starts_with("needs-user: profiles "), "{again}");
        assert_eq!(host.presented(), 0, "after {wait} ms");
    }
    assert_eq!(host.store.len("Asked"), 1);
    // A day later it comes up once more.
    broker::advance(24 * 3_600_000);
    host.call_on("forum", "forum", 40, "profile", app("bob"))
        .unwrap_err();
    assert_eq!(host.presented(), 1);
    // Decided in Profiles meanwhile: nothing is left of the question.
    host.view(41, "answer_request", psio::to_pssz(&(id_of(&first), true)))
        .unwrap();
    assert_eq!((host.store.len("Asked"), host.store.len("Raised")), (0, 0));
}

#[test]
fn a_no_is_kept_and_the_app_is_not_asked_about_again() {
    let mut host = Host::start();
    let asked = host
        .call_on("forum", "forum", 21, "profile", app("bob"))
        .unwrap_err();
    host.view(22, "answer_request", psio::to_pssz(&(id_of(&asked), false)))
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
    for (i, wait) in [0u64, 31_000, 48 * 3_600_000].iter().enumerate() {
        broker::advance(*wait);
        let refused = host
            .call_on("forum", "forum", 30 + i as u64, "profile", app("bob"))
            .unwrap_err();
        assert!(refused.starts_with("declined: "), "{refused}");
    }
    assert_eq!(host.presented(), 0);
    assert_eq!(host.store.len("Asked"), 0, "no request is written for it");

    // Only Profiles' own view changes it.
    assert!(host
        .call_on("forum", "forum", 40, "ask_again", app("forum"))
        .is_err());
    assert!(host
        .call_on("forum", VIEW, 41, "ask_again", app("forum"))
        .is_err());
    assert_eq!(host.store.len("Declined"), 1);
    // "Ask me again": the next call raises the question.
    host.view(42, "ask_again", app("forum")).unwrap();
    assert_eq!(host.store.len("Declined"), 0);
    let asked = host
        .call_on("forum", "forum", 43, "profile", app("bob"))
        .unwrap_err();
    assert!(asked.starts_with("needs-user: "), "{asked}");
    assert_eq!(host.presented(), 1);
    // Allowed this time: the no is gone and the yes is kept.
    host.view(44, "answer_request", psio::to_pssz(&(id_of(&asked), false)))
        .unwrap();
    host.view(45, "grant", app("forum")).unwrap();
    assert_eq!(
        (host.store.len("Declined"), host.store.len("Permission")),
        (0, 1)
    );
}

#[test]
fn a_permission_taken_back_is_asked_about_again_at_once() {
    let mut host = Host::start();
    let asked = host
        .call_on("forum", "forum", 21, "profile", app("bob"))
        .unwrap_err();
    host.view(22, "answer_request", psio::to_pssz(&(id_of(&asked), true)))
        .unwrap();
    host.other.clear();
    host.view(23, "revoke", app("forum")).unwrap();
    let again = host
        .call_on("forum", "forum", 24, "profile", app("bob"))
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
            21,
            "profiles",
            many(&["bob", "carol", "dave"]),
        )
        .unwrap_err();
    assert!(asked.starts_with("needs-user: profiles "), "{asked}");
    assert_eq!(host.presented(), 1, "one question for the whole list");
    // The app's next list, while the user has not decided: the same request, and no second question.
    let again = host
        .call_on(
            "contacts",
            "contacts",
            22,
            "profiles",
            many(&["erin", "frank"]),
        )
        .unwrap_err();
    assert_eq!(id_of(&again), id_of(&asked));
    assert_eq!(host.store.len("Asked"), 1);
    assert_eq!(host.store.len("Raised"), 1);
    // An empty list asks nothing; more than the most is refused whole.
    assert_eq!(
        psio::from_pssz::<Vec<profiles_client_plugin::api::Profile>>(
            &host
                .call_on("contacts", "contacts", 23, "profiles", many(&[]))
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
        .call_on(
            "contacts",
            "contacts",
            24,
            "profiles",
            psio::to_pssz(&(names,)),
        )
        .unwrap_err();
    assert!(too_many.contains("at most"), "{too_many}");
}
