//! The contacts plugin against a played host: no node and no broker. The
//! host here keeps the persistent tables, answers the one query the plugin
//! makes of its own service (does an account exist), plays Profiles'
//! plugin, and records what the plugin told its views and the client.

use contacts_client_plugin::__dispatcher as plugin;
use contacts_client_plugin::api::{
    problem, what, Asking, Contact, Granted, Imported, Outcome, Status,
};
use profiles_client_api::Profile;
use psibase_client_plugin::envelope::{Envelope, ERROR, HOST, OK, VIEWS};
use psibase_client_plugin::host::api::args;
use psibase_client_plugin::rt::{self, testing as broker};
use psibase_client_plugin::store::Store;
use psibase_client_plugin::{Connection, Page};

const VIEW: &str = "contacts/view";

/// What Profiles' plugin answers Contacts' plugin.
#[derive(Clone, PartialEq)]
enum Profiles {
    /// It lets Contacts read.
    Allows,
    /// The user has not decided there (and no view could be shown now).
    NeedsUser,
}

struct Host {
    store: Store,
    /// The accounts of the network.
    accounts: Vec<String>,
    /// account -> display name, as Profiles has them.
    names: Vec<(String, String)>,
    profiles: Profiles,
    /// The accounts Profiles was asked about, in order.
    profile_reads: Vec<String>,
    /// How many calls Profiles' plugin got (one may name many accounts).
    profile_calls: usize,
    /// The queries the plugin had the host make of its service.
    queries: Vec<String>,
    /// `present` and `dismiss` as they came: (method, route or "", request id).
    told: Vec<(String, String, String)>,
    /// The events the plugin told its views, by name.
    events: Vec<String>,
    next: u64,
}

impl Host {
    fn start() -> Host {
        Host::start_with(Store::default())
    }

    /// The plugin as new, over what the host kept.
    fn start_with(store: Store) -> Host {
        broker::reset();
        let mut host = Host {
            store,
            accounts: ["alice", "bob", "carol", "dave", "erin", "shop"]
                .iter()
                .map(|s| s.to_string())
                .collect(),
            names: Vec::new(),
            profiles: Profiles::NeedsUser,
            profile_reads: Vec::new(),
            profile_calls: 0,
            queries: Vec::new(),
            told: Vec::new(),
            events: Vec::new(),
            next: 10,
        };
        broker::login(plugin, "alice", "contacts", "c0ffee");
        host.serve(None);
        host
    }

    /// `{ a0: exists(account: "bob") a1: … }` answered from `accounts`.
    fn answer_query(&mut self, query: &str) -> String {
        let mut fields = Vec::new();
        for (i, part) in query.split("exists(account: \"").skip(1).enumerate() {
            let name = part.split('"').next().unwrap();
            fields.push(format!(
                "\"a{i}\":{}",
                self.accounts.iter().any(|a| a == name)
            ));
        }
        self.queries.push(query.to_string());
        format!("{{\"data\":{{{}}}}}", fields.join(","))
    }

    fn serve(&mut self, request: Option<u64>) -> Option<Envelope> {
        let mut reply = None;
        for _ in 0..2000 {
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
                if envelope.in_reply_to.is_some() || envelope.request == 0 {
                    continue;
                }
                // Another app's plugin, through the broker: only Profiles is asked.
                if envelope.to == "profiles" {
                    // One account (`profile`), or a list of them in one call (`profiles`).
                    let listed = envelope.method == "profiles";
                    let accounts: Vec<String> = if listed {
                        psio::from_pssz::<(Vec<String>,)>(&envelope.body).unwrap().0
                    } else {
                        assert_eq!(envelope.method, "profile");
                        vec![psio::from_pssz::<(String,)>(&envelope.body).unwrap().0]
                    };
                    self.profile_calls += 1;
                    self.profile_reads.extend(accounts.iter().cloned());
                    let (method, body) = match self.profiles {
                        Profiles::Allows => {
                            let of = |account: &String| self.names.iter().find(|(a, _)| a == account).map(|(a, name)| Profile {
                                account: a.clone(),
                                display_name: name.clone(),
                                bio: format!("About {a}."),
                                avatar: format!("/avatar/{a}"),
                            });
                            if listed {
                                (OK, psio::to_pssz(&accounts.iter().map(|a| of(a).unwrap_or_else(|| Profile { account: a.clone(), ..Profile::default() })).collect::<Vec<_>>()))
                            } else {
                                (OK, psio::to_pssz(&of(&accounts[0])))
                            }
                        }
                        Profiles::NeedsUser => (ERROR, psio::to_pssz(&"needs-user: profiles contacts-1: whether contacts may read profiles is yours to decide, in profiles".to_string())),
                    };
                    broker::reply(plugin, envelope.request, method, body);
                    continue;
                }
                assert_eq!(
                    envelope.to, HOST,
                    "the plugin sent a request to {}",
                    envelope.to
                );
                let body = match envelope.method.as_str() {
                    "table_get" => {
                        let a: args::table_get = psio::from_pssz(&envelope.body).unwrap();
                        psio::to_pssz(&self.store.get(&a.table, &a.key))
                    }
                    "table_range" => {
                        let a: args::table_range = psio::from_pssz(&envelope.body).unwrap();
                        psio::to_pssz(&self.store.range(&a.table, &a.page).unwrap())
                    }
                    "table_apply" => {
                        let a: args::table_apply = psio::from_pssz(&envelope.body).unwrap();
                        psio::to_pssz(&self.store.apply(&a.writes))
                    }
                    "query" => {
                        let a: args::query = psio::from_pssz(&envelope.body).unwrap();
                        let query = String::from_utf8(a.request.body).unwrap();
                        psio::to_pssz(&self.answer_query(&query).into_bytes())
                    }
                    "present" => {
                        let a: args::present = psio::from_pssz(&envelope.body).unwrap();
                        self.told.push(("present".to_string(), a.route, a.request));
                        Vec::new()
                    }
                    "dismiss" => {
                        let a: args::dismiss = psio::from_pssz(&envelope.body).unwrap();
                        self.told
                            .push(("dismiss".to_string(), String::new(), a.request));
                        Vec::new()
                    }
                    "dismiss_to" => {
                        let a: args::dismiss_to = psio::from_pssz(&envelope.body).unwrap();
                        self.told.push((
                            "dismiss_to".to_string(),
                            format!("{}{}", a.asker, a.back),
                            a.request,
                        ));
                        Vec::new()
                    }
                    other => panic!("the plugin asked the host for {other}"),
                };
                broker::reply(plugin, envelope.request, OK, body);
            }
        }
        panic!("the plugin never came to rest");
    }

    /// A request of `from` on a chain of requests that `origin`'s view started.
    fn call_on(
        &mut self,
        origin: &str,
        from: &str,
        method: &str,
        body: Vec<u8>,
    ) -> Result<Vec<u8>, String> {
        self.next += 1;
        let request = self.next;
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

    /// A request of Contacts' own view.
    fn view(&mut self, method: &str, body: Vec<u8>) -> Vec<u8> {
        self.call_on("contacts", VIEW, method, body)
            .unwrap_or_else(|error| panic!("{method}: {error}"))
    }

    /// A request of another app's plugin, started by that app's view.
    fn app(&mut self, app: &str, method: &str, body: Vec<u8>) -> Result<Vec<u8>, String> {
        self.call_on(app, app, method, body)
    }

    fn add(&mut self, account: &str, nickname: &str, note: &str) -> Outcome {
        psio::from_pssz(&self.view("add", three(account, nickname, note))).unwrap()
    }

    fn edit(&mut self, account: &str, nickname: &str, note: &str) -> Outcome {
        psio::from_pssz(&self.view("edit", three(account, nickname, note))).unwrap()
    }

    fn remove(&mut self, account: &str) -> Outcome {
        psio::from_pssz(&self.view("remove", one(account))).unwrap()
    }

    fn page(&mut self, page: Page) -> Connection<Contact> {
        psio::from_pssz(&self.view("contacts", psio::to_pssz(&(page,)))).unwrap()
    }

    fn list(&mut self) -> Vec<Contact> {
        self.page(Page::first(100))
            .edges
            .into_iter()
            .map(|e| e.node)
            .collect()
    }

    /// The list as "name shown/account".
    fn shown(&mut self) -> Vec<String> {
        self.list()
            .iter()
            .map(|c| format!("{}/{}", c.nickname, c.account))
            .collect()
    }

    fn contact(&mut self, account: &str) -> Option<Contact> {
        psio::from_pssz(&self.view("contact", one(account))).unwrap()
    }

    fn resolve(&mut self, text: &str) -> Option<String> {
        psio::from_pssz(&self.view("resolve", one(text))).unwrap()
    }

    fn export(&mut self) -> String {
        psio::from_pssz(&self.view("export_list", psio::to_pssz(&()))).unwrap()
    }

    fn import(&mut self, text: &str, replace: bool) -> Imported {
        psio::from_pssz(&self.view("import_list", psio::to_pssz(&(text.to_string(), replace))))
            .unwrap()
    }

    fn status(&mut self) -> Status {
        psio::from_pssz(&self.view("status", psio::to_pssz(&()))).unwrap()
    }

    fn requests(&mut self) -> Vec<Asking> {
        let page: Connection<Asking> =
            psio::from_pssz(&self.view("requests", psio::to_pssz(&(Page::first(20),)))).unwrap();
        page.edges.into_iter().map(|e| e.node).collect()
    }

    fn events(&mut self, name: &str) -> usize {
        std::mem::take(&mut self.events)
            .iter()
            .filter(|e| *e == name)
            .count()
    }
}

fn one(a: &str) -> Vec<u8> {
    psio::to_pssz(&(a.to_string(),))
}

fn three(a: &str, b: &str, c: &str) -> Vec<u8> {
    psio::to_pssz(&(a.to_string(), b.to_string(), c.to_string()))
}

fn strings(list: &[&str]) -> Vec<String> {
    list.iter().map(|s| s.to_string()).collect()
}

#[test]
fn a_contact_is_added_changed_and_removed_and_the_list_is_in_the_order_of_the_names_shown() {
    let mut host = Host::start();
    assert!(host.list().is_empty());
    assert!(host.add("dave", "", "").done());
    assert!(host.add("carol", "Zed", "met at the fair").done());
    assert!(
        host.add(" Bob ", " bobby ", "").done(),
        "an account's name is taken as accounts are named, a nickname without the spaces around it"
    );
    assert_eq!(
        host.events("contacts_changed"),
        3,
        "the views are told of each change"
    );
    // By the name shown: the nickname, or the account where there is none.
    assert_eq!(host.shown(), strings(&["bobby/bob", "/dave", "Zed/carol"]));
    let carol = host.contact("carol").unwrap();
    assert_eq!(
        (carol.nickname.as_str(), carol.note.as_str()),
        ("Zed", "met at the fair")
    );
    assert!(carol.added_at > 0);
    assert_eq!(host.status().contacts, 3);

    // Changed: the nickname and the note; when it was added stays.
    broker::advance(5_000);
    assert!(host.edit("carol", "Aunt Carol", "").done());
    assert_eq!(
        host.shown(),
        strings(&["Aunt Carol/carol", "bobby/bob", "/dave"])
    );
    assert_eq!(host.contact("carol").unwrap().added_at, carol.added_at);
    assert!(host.edit("carol", "", "no nickname now").done());
    assert_eq!(host.shown(), strings(&["bobby/bob", "/carol", "/dave"]));

    // What is not there cannot be changed or removed, and what is there is not added twice.
    assert_eq!(host.edit("erin", "E", "").problem, problem::NOT_A_CONTACT);
    assert_eq!(host.remove("erin").problem, problem::NOT_A_CONTACT);
    assert_eq!(host.add("bob", "", "").problem, problem::ALREADY_A_CONTACT);
    assert_eq!(host.shown(), strings(&["bobby/bob", "/carol", "/dave"]));

    assert!(host.remove("bob").done());
    assert_eq!(host.shown(), strings(&["/carol", "/dave"]));
    assert_eq!(host.contact("bob"), None);
    // The nickname is free again.
    assert!(host.edit("dave", "bobby", "").done());
}

#[test]
fn an_account_that_does_not_exist_is_not_a_contact() {
    let mut host = Host::start();
    let none = host.add("nobody", "N", "");
    assert_eq!(none.problem, problem::NO_SUCH_ACCOUNT);
    assert_eq!(
        none.text,
        "There is no account named nobody on this network."
    );
    assert_eq!(host.queries.len(), 1, "the service is asked once");
    assert!(
        host.queries[0].contains("exists(account: \"nobody\")"),
        "{}",
        host.queries[0]
    );
    // What cannot be an account's name is not asked about at all.
    assert_eq!(
        host.add("Not A Name!", "", "").problem,
        problem::NOT_AN_ACCOUNT_NAME
    );
    assert_eq!(host.queries.len(), 1);
    assert!(host.list().is_empty());
    assert_eq!(host.store.len("Contact"), 0, "nothing was kept");
    assert_eq!(host.events("contacts_changed"), 0);
    // Too long is said, not cut.
    assert_eq!(
        host.add("bob", &"n".repeat(41), "").problem,
        problem::TOO_LONG
    );
    assert_eq!(
        host.add("bob", "B", &"n".repeat(281)).problem,
        problem::TOO_LONG
    );
    // The account came to be: now it is taken.
    host.accounts.push("nobody".to_string());
    assert!(host.add("nobody", "N", "").done());
}

#[test]
fn a_nickname_is_one_contacts_and_never_another_accounts_name() {
    let mut host = Host::start();
    assert!(host.add("bob", "Buddy", "").done());
    // Letter case does not make it another nickname.
    let taken = host.add("carol", "buddy", "");
    assert_eq!(taken.problem, problem::NICKNAME_TAKEN);
    assert_eq!(
        taken.text,
        "You already call bob “buddy”. A nickname is one contact's."
    );
    assert_eq!(host.contact("carol"), None);
    assert!(host.add("carol", "", "").done());
    assert_eq!(
        host.edit("carol", "BUDDY", "").problem,
        problem::NICKNAME_TAKEN
    );
    // Its own nickname again is no clash.
    assert!(host.edit("bob", "Buddy", "the same name, a note").done());
    // The name of another account, in the list or only on the network.
    assert_eq!(
        host.edit("bob", "carol", "").problem,
        problem::NICKNAME_IS_AN_ACCOUNT
    );
    assert_eq!(
        host.edit("bob", "Erin", "").problem,
        problem::NICKNAME_IS_AN_ACCOUNT
    );
    // An account whose name somebody else is called by: that nickname goes first.
    assert!(host.edit("bob", "pal", "").done());
    host.accounts.push("pal".to_string());
    assert_eq!(host.add("pal", "", "").problem, problem::NICKNAME_TAKEN);
    // An account's own name as its nickname says nothing: none is kept.
    assert!(host.edit("carol", "Carol", "").done());
    assert_eq!(host.contact("carol").unwrap().nickname, "");
    assert_eq!(host.shown(), strings(&["/carol", "pal/bob"]));
}

#[test]
fn a_name_resolves_to_a_contact_by_account_or_nickname_and_else_to_an_account_of_the_network() {
    let mut host = Host::start();
    assert!(host.add("bob", "Buddy", "").done());
    assert!(host.add("carol", "", "").done());
    let asked = host.queries.len();
    assert_eq!(host.resolve("bob"), Some("bob".to_string()));
    assert_eq!(
        host.resolve("  buddy "),
        Some("bob".to_string()),
        "a nickname, in any letter case"
    );
    assert_eq!(host.resolve("BUDDY"), Some("bob".to_string()));
    assert_eq!(host.resolve("carol"), Some("carol".to_string()));
    assert_eq!(
        host.queries.len(),
        asked,
        "what is in the list is answered from the list"
    );
    // Not in the list: an account of the network is itself; anything else is nothing.
    assert_eq!(host.resolve("erin"), Some("erin".to_string()));
    assert_eq!(host.resolve("nobody"), None);
    assert_eq!(host.resolve("Not A Name!"), None);
    assert_eq!(host.queries.len(), asked + 2);
}

#[test]
fn contacts_are_found_by_the_beginning_of_a_nickname_a_page_at_a_time() {
    let mut host = Host::start();
    for (account, nickname) in [
        ("alice", "Mia"),
        ("bob", "Max"),
        ("carol", "Maud"),
        ("dave", "Ben"),
        ("erin", ""),
    ] {
        assert!(host.add(account, nickname, "").done());
    }
    let find = |host: &mut Host, prefix: &str, page: Page| -> Connection<Contact> {
        psio::from_pssz(&host.view("find", psio::to_pssz(&(prefix.to_string(), page)))).unwrap()
    };
    let nicknames = |page: &Connection<Contact>| -> Vec<String> {
        page.nodes().map(|c| c.nickname.clone()).collect()
    };
    let ma = find(&mut host, "MA", Page::first(2));
    assert_eq!(
        nicknames(&ma),
        strings(&["Maud", "Max"]),
        "letter case does not matter"
    );
    assert!(!ma.page_info.has_next_page, "Mia does not begin with ma");
    let first = find(&mut host, "m", Page::first(2));
    assert_eq!(nicknames(&first), strings(&["Maud", "Max"]));
    assert!(first.page_info.has_next_page && !first.page_info.has_previous_page);
    let rest = find(
        &mut host,
        "m",
        Page::after(2, first.page_info.end_cursor.clone()),
    );
    assert_eq!(nicknames(&rest), strings(&["Mia"]));
    assert!(!rest.page_info.has_next_page && rest.page_info.has_previous_page);
    // An account's name is not a nickname: erin has none and is not found.
    assert!(find(&mut host, "e", Page::first(10)).edges.is_empty());
    assert_eq!(
        nicknames(&find(&mut host, "", Page::first(10))),
        strings(&["Ben", "Maud", "Max", "Mia"])
    );
}

#[test]
fn the_list_is_there_again_when_the_plugin_starts_again() {
    // One life of the plugin: three contacts, one removed.
    let store = std::thread::spawn(|| {
        let mut host = Host::start();
        assert!(host.add("bob", "Buddy", "from the first run").done());
        assert!(host.add("carol", "", "").done());
        assert!(host.add("dave", "D", "").done());
        assert!(host.remove("dave").done());
        host.store
    })
    .join()
    .unwrap();
    // Another: nothing in memory, only what the host kept.
    std::thread::spawn(move || {
        let mut host = Host::start_with(store);
        assert_eq!(host.shown(), strings(&["Buddy/bob", "/carol"]));
        assert_eq!(host.contact("bob").unwrap().note, "from the first run");
        assert_eq!(host.status().contacts, 2);
        // What the list knows of nicknames is there again too.
        assert_eq!(host.resolve("buddy"), Some("bob".to_string()));
        assert_eq!(
            host.add("erin", "BUDDY", "").problem,
            problem::NICKNAME_TAKEN
        );
        assert!(
            host.add("dave", "D", "").done(),
            "a removed contact's nickname is free"
        );
        assert!(
            host.queries.iter().all(|q| !q.contains("\"bob\"")),
            "what is kept is not asked about again"
        );
    })
    .join()
    .unwrap();
}

#[test]
fn the_list_is_exported_as_a_text_and_imported_on_another_device() {
    let text = std::thread::spawn(|| {
        let mut host = Host::start();
        assert!(host.add("bob", "Buddy", "owes me lunch, \"soon\"").done());
        assert!(host.add("carol", "", "").done());
        let text = host.export();
        assert!(
            text.contains("\"format\": \"psibase-contacts\"")
                && text.contains("\"account\": \"bob\""),
            "{text}"
        );
        (text, host.list())
    })
    .join()
    .unwrap();
    let (text, before) = text;
    // Another device: an empty list.
    let mut host = Host::start();
    let imported = host.import(&text, false);
    assert_eq!(
        (
            imported.problem.as_str(),
            imported.added,
            imported.changed,
            imported.kept,
            imported.skipped.len()
        ),
        ("", 2, 0, 0, 0)
    );
    assert_eq!(
        host.queries.len(),
        1,
        "one question to the service for the whole text"
    );
    // (Counted before the list is read: reading it asks Profiles, whose answer is an event of its own.)
    assert_eq!(host.events("contacts_changed"), 1);
    assert_eq!(
        host.list(),
        before,
        "the same contacts, with their nicknames, notes and when they were added"
    );
    host.events.clear();
    // The same text again changes nothing.
    let again = host.import(&text, false);
    assert_eq!((again.added, again.changed, again.kept), (0, 0, 2));
    assert_eq!(host.export(), text, "what is exported is what was imported");
}

#[test]
fn an_import_takes_plain_lines_and_the_old_list_and_says_what_it_left_out() {
    let mut host = Host::start();
    assert!(host.add("bob", "Buddy", "mine").done());
    let lines = "# my people\ncarol, Aunt Carol, lives in Lyon, France\n\ndave\nnobody, N\nbob, Robert, theirs\nerin, buddy\nNot A Name!\n";
    let imported = host.import(lines, false);
    assert_eq!((imported.added, imported.changed, imported.kept), (2, 0, 1));
    let skipped: Vec<(&str, &str)> = imported
        .skipped
        .iter()
        .map(|s| (s.account.as_str(), s.problem.as_str()))
        .collect();
    assert_eq!(
        skipped,
        [
            ("Not A Name!", problem::NOT_AN_ACCOUNT_NAME),
            ("nobody", problem::NO_SUCH_ACCOUNT),
            ("erin", problem::NICKNAME_TAKEN)
        ]
    );
    assert_eq!(
        host.shown(),
        strings(&["Aunt Carol/carol", "Buddy/bob", "/dave"])
    );
    assert_eq!(host.contact("carol").unwrap().note, "lives in Lyon, France");
    assert_eq!(
        host.contact("bob").unwrap().note,
        "mine",
        "a contact that is there is left as it is"
    );
    // Asked to: what the text says replaces what is there.
    let replaced = host.import("bob, Robert, theirs", true);
    assert_eq!((replaced.added, replaced.changed, replaced.kept), (0, 1, 0));
    let bob = host.contact("bob").unwrap();
    assert_eq!(
        (bob.nickname.as_str(), bob.note.as_str()),
        ("Robert", "theirs")
    );

    // The old Profiles plugin's list: an array; its email and phone number go into the note.
    let old = r#"[{"account":"erin","nickname":"Rin","email":"erin@example.com","phone":"+1 555 0100"},{"account":"dave","nickname":null}]"#;
    let imported = host.import(old, false);
    assert_eq!(
        (imported.problem.as_str(), imported.added, imported.kept),
        ("", 1, 1)
    );
    let erin = host.contact("erin").unwrap();
    assert_eq!(
        (erin.nickname.as_str(), erin.note.as_str()),
        ("Rin", "email: erin@example.com; phone: +1 555 0100")
    );

    // What is not a list is said to be none, and nothing is read from it.
    for text in [
        "",
        "   ",
        "{\"contacts\": [{\"account\": \"bo",
        "{\"people\": []}",
        "[{\"nickname\": \"no account\"}]",
        "42",
    ] {
        let before = host.list();
        let imported = host.import(text, true);
        if text.trim() == "42" {
            // A line that is not an account's name: read as lines, and left out.
            assert_eq!(imported.skipped.len(), 1);
        } else {
            assert_eq!(imported.problem, problem::NOT_A_LIST, "{text:?}");
            assert!(!imported.text.is_empty());
        }
        assert_eq!(host.list(), before);
    }
}

#[test]
fn people_are_shown_through_profiles_a_list_at_a_time_and_never_hold_the_list() {
    let mut host = Host::start();
    host.names = vec![("bob".to_string(), "Robert Paulson".to_string())];
    assert!(host.add("bob", "Buddy", "").done());
    assert!(host.add("carol", "", "").done());
    // Adding asks Profiles nothing; neither does looking one contact up
    // alone before Profiles ever answered (the welcome's page does both).
    assert!(host.profile_reads.is_empty());
    let _ = host.view("contact", psio::to_pssz(&("bob".to_string(),)));
    assert!(
        host.profile_reads.is_empty(),
        "one contact looked up alone raises no question"
    );
    // ON UNLESS TURNED OFF. The list is answered at once from what is held
    // (nothing yet); Profiles is asked after it, ONCE for the whole page.
    // It has no answer from the user: the list stays plain, the status
    // says so, and Profiles is left alone.
    assert!(host.status().profiles_on);
    assert_eq!(host.shown(), strings(&["Buddy/bob", "/carol"]));
    assert_eq!(
        host.profile_calls, 1,
        "one call for the page, not one for each row"
    );
    assert_eq!(host.profile_reads, strings(&["bob", "carol"]));
    let status = host.status();
    assert!(status.profiles_on && status.profiles_refused);
    assert!(host.list().iter().all(|c| c.display_name.is_empty()));
    assert_eq!(
        host.profile_calls, 1,
        "Profiles said no: it is not asked again"
    );

    // The user allowed it in Profiles; "Show them" here asks again.
    host.profiles = Profiles::Allows;
    let on: bool = psio::from_pssz(&host.view("show_profiles", psio::to_pssz(&(true,)))).unwrap();
    assert!(on);
    host.events.clear();
    host.profile_reads.clear();
    host.profile_calls = 0;
    let first = host.list();
    assert!(first.iter().all(|c| c.display_name.is_empty()));
    assert_eq!(host.profile_calls, 1);
    assert_eq!(host.profile_reads, strings(&["bob", "carol"]));
    assert_eq!(host.events("contacts_changed"), 1);
    let list = host.list();
    assert_eq!(
        (
            list[0].account.as_str(),
            list[0].display_name.as_str(),
            list[0].avatar.as_str(),
            list[0].bio.as_str()
        ),
        ("bob", "Robert Paulson", "/avatar/bob", "About bob.")
    );
    // The user's own nickname and note are still there beside it.
    assert_eq!(list[0].nickname, "Buddy");
    // An account that gave no profile: nothing known of it, and no picture.
    assert_eq!(
        (
            list[1].account.as_str(),
            list[1].display_name.as_str(),
            list[1].avatar.as_str(),
            list[1].bio.as_str()
        ),
        ("carol", "", "", "")
    );
    assert_eq!(
        host.profile_calls, 1,
        "what was just read is not read again"
    );
    assert_eq!(host.events("contacts_changed"), 0);

    // Turned off: what was read is not shown, and Profiles is not asked.
    let on: bool = psio::from_pssz(&host.view("show_profiles", psio::to_pssz(&(false,)))).unwrap();
    assert!(!on);
    assert!(host
        .list()
        .iter()
        .all(|c| c.display_name.is_empty() && c.avatar.is_empty() && c.bio.is_empty()));
    assert_eq!(host.profile_calls, 1);
}

#[test]
fn the_choice_to_show_names_is_kept_and_a_refusal_by_profiles_never_fails_the_list() {
    let store = std::thread::spawn(|| {
        let mut host = Host::start();
        host.profiles = Profiles::Allows;
        assert!(host.add("bob", "", "").done());
        let _: bool =
            psio::from_pssz(&host.view("show_profiles", psio::to_pssz(&(true,)))).unwrap();
        host.store
    })
    .join()
    .unwrap();
    let mut host = Host::start_with(store);
    assert!(host.status().profiles_on, "kept on this device");
    // Meanwhile the user took the permission back in Profiles.
    host.profiles = Profiles::NeedsUser;
    assert_eq!(
        host.shown(),
        strings(&["/bob"]),
        "the list is answered all the same"
    );
    assert_eq!(host.profile_reads, strings(&["bob"]));
    assert!(host.status().profiles_refused);
    host.list();
    host.list();
    assert_eq!(
        host.profile_reads.len(),
        1,
        "and Profiles is not asked again and again"
    );
}

#[test]
fn another_app_gets_the_one_contact_the_user_picks_and_nothing_else() {
    let mut host = Host::start();
    assert!(host.add("bob", "Buddy", "private note").done());
    assert!(host.add("carol", "", "").done());
    host.events.clear();

    // No other app's plugin, and no other app's view, reads the list.
    for method in ["contacts", "requests", "permissions"] {
        let refused = host
            .app("shop", method, psio::to_pssz(&(Page::first(10),)))
            .unwrap_err();
        assert_eq!(
            refused, "this is for the Contacts app's own view",
            "{method}"
        );
    }
    assert!(host.app("shop", "export_list", psio::to_pssz(&())).is_err());
    assert!(host.app("shop", "contact", one("bob")).is_err());
    assert!(
        host.call_on("shop", "shop/view", "pick", psio::to_pssz(&()))
            .is_err(),
        "a view asks its own app's plugin"
    );

    // The shop asks for a contact: written down, Contacts' view is asked
    // to the front, and the shop is told at once that the user decides.
    let needs = host.app("shop", "pick", psio::to_pssz(&())).unwrap_err();
    let waiting = host.requests();
    assert_eq!(waiting.len(), 1);
    let asked = waiting[0].clone();
    assert_eq!(
        (
            asked.app.as_str(),
            asked.origin.as_str(),
            asked.what.as_str()
        ),
        ("shop", "shop", what::PICK)
    );
    assert_eq!(
        needs,
        format!(
            "needs-user: contacts {}: choose the contact shop gets, in contacts",
            asked.id
        )
    );
    assert_eq!(
        host.told,
        [("present".to_string(), "pick".to_string(), asked.id.clone())]
    );
    assert_eq!(host.events("requests_changed"), 1);
    assert_eq!(host.status().waiting, 1);
    // Asking again before the user decided is the same request.
    assert!(host.app("shop", "pick", psio::to_pssz(&())).is_err());
    assert_eq!(host.requests().len(), 1);
    let pending: Option<Asking> =
        psio::from_pssz(&host.view("pending_request", one(&asked.id))).unwrap();
    assert_eq!(pending, Some(asked.clone()));

    // Only Contacts' own view gives the answer, and only a contact can be chosen.
    host.told.clear();
    assert!(host
        .app(
            "shop",
            "choose",
            psio::to_pssz(&(asked.id.clone(), "bob".to_string()))
        )
        .is_err());
    assert!(host
        .call_on(
            "contacts",
            VIEW,
            "choose",
            psio::to_pssz(&(asked.id.clone(), "erin".to_string()))
        )
        .is_err());
    assert!(host.told.is_empty());
    host.view(
        "choose",
        psio::to_pssz(&(asked.id.clone(), "bob".to_string())),
    );
    assert_eq!(
        host.told,
        [("dismiss".to_string(), String::new(), asked.id.clone())]
    );
    assert!(host.requests().is_empty());

    // Another app does not get the shop's choice.
    assert!(host
        .app("market", "pick", psio::to_pssz(&()))
        .unwrap_err()
        .starts_with("needs-user: "));
    // The shop's call, delivered once more: the account, and only that.
    let picked: String =
        psio::from_pssz(&host.app("shop", "pick", psio::to_pssz(&())).unwrap()).unwrap();
    assert_eq!(picked, "bob");
    // Taken once: the next call asks the user again.
    assert!(host
        .app("shop", "pick", psio::to_pssz(&()))
        .unwrap_err()
        .starts_with("needs-user: "));

    // The user chooses none: declined, and nothing is given.
    let id = host
        .requests()
        .into_iter()
        .find(|r| r.app == "shop")
        .unwrap()
        .id;
    host.view("choose", psio::to_pssz(&(id, String::new())));
    assert_eq!(
        host.app("shop", "pick", psio::to_pssz(&())).unwrap_err(),
        "declined: you chose no contact"
    );

    // A choice nobody came for is nothing after a while.
    let id = host
        .requests()
        .into_iter()
        .find(|r| r.app == "market")
        .unwrap()
        .id;
    host.view("choose", psio::to_pssz(&(id, "carol".to_string())));
    broker::advance(11 * 60_000);
    assert!(
        host.app("market", "pick", psio::to_pssz(&()))
            .unwrap_err()
            .starts_with("needs-user: "),
        "asked again, not answered with the old choice"
    );
}

#[test]
fn another_app_suggests_a_contact_and_the_user_adds_it_or_not_in_contacts_own_view() {
    let mut host = Host::start();
    assert!(host.add("bob", "Buddy", "").done());
    host.events.clear();
    let suggest = |account: &str, nickname: &str, back: &str| {
        psio::to_pssz(&(account.to_string(), nickname.to_string(), back.to_string()))
    };
    let answer = |id: &str, add: bool, nickname: &str| {
        psio::to_pssz(&(id.to_string(), add, nickname.to_string()))
    };
    assert!(
        host.call_on(
            "invite",
            "invite/view",
            "suggest",
            suggest("carol", "Mom", "/")
        )
        .is_err(),
        "a view asks its own app's plugin"
    );
    assert!(host
        .app("invite", "suggest", suggest("Not A Name!", "", ""))
        .unwrap_err()
        .contains("not a name an account can have"));

    // The invite app suggests carol as "Mom": written down, Contacts' view is asked to the front, nothing is added.
    let needs = host
        .app("invite", "suggest", suggest("carol", " Mom ", "/"))
        .unwrap_err();
    let asked = host.requests().pop().unwrap();
    assert_eq!(
        (asked.app.as_str(), asked.what.as_str(), asked.text.as_str()),
        ("invite", what::ADD, "carol\nMom\n/")
    );
    assert_eq!(needs, format!("needs-user: contacts {}: adding carol to your contacts is yours to decide, in contacts", asked.id));
    assert_eq!(
        host.told,
        [("present".to_string(), "add".to_string(), asked.id.clone())]
    );
    assert!(host.contact("carol").is_none());
    // The same again is the same request; another account takes its place (one waits for an app).
    assert!(host
        .app("invite", "suggest", suggest("carol", "Mom", "/"))
        .is_err());
    assert_eq!(host.requests().len(), 1);
    assert!(host
        .app("invite", "suggest", suggest("erin", "", "//evil.example"))
        .is_err());
    let other = host.requests();
    assert_eq!(other.len(), 1);
    assert_eq!(
        other[0].text, "erin\n\n",
        "a way back that is not a path of the asker's site is not kept"
    );
    assert!(host
        .app("invite", "suggest", suggest("carol", "Mom", "/"))
        .is_err());
    let asked = host.requests().pop().unwrap();

    // Only Contacts' own view answers. A nickname that is another contact's leaves the request waiting.
    host.told.clear();
    assert!(host
        .app(
            "invite",
            "answer_suggestion",
            answer(&asked.id, true, "Mom")
        )
        .is_err());
    assert!(host.told.is_empty() && host.contact("carol").is_none());
    let taken: Outcome =
        psio::from_pssz(&host.view("answer_suggestion", answer(&asked.id, true, "buddy"))).unwrap();
    assert_eq!(taken.problem, problem::NICKNAME_TAKEN);
    assert_eq!(host.requests().len(), 1);
    assert!(host.told.is_empty());
    // The user changes the nickname and adds: a contact like any other, and the person is sent back.
    let done: Outcome =
        psio::from_pssz(&host.view("answer_suggestion", answer(&asked.id, true, "Mum"))).unwrap();
    assert!(done.done());
    assert_eq!(
        host.contact("carol").map(|c| c.nickname),
        Some("Mum".to_string())
    );
    assert_eq!(
        host.told,
        [
            ("dismiss".to_string(), String::new(), asked.id.clone()),
            (
                "dismiss_to".to_string(),
                "invite/".to_string(),
                asked.id.clone()
            )
        ]
    );
    assert!(host.requests().is_empty());
    assert!(host.events("contacts_changed") >= 1);

    // Another app does not get the answer; the invite app does, once, and only about that account.
    assert!(host
        .app("market", "suggest", suggest("carol", "", ""))
        .unwrap_err()
        .starts_with("needs-user: "));
    let added: bool = psio::from_pssz(
        &host
            .app("invite", "suggest", suggest("carol", "Mom", "/"))
            .unwrap(),
    )
    .unwrap();
    assert!(added);
    // AN APP IS NEVER TOLD WITHOUT THE VIEW, not even that an account is a contact already: asked again.
    assert!(host
        .app("invite", "suggest", suggest("carol", "Mom", "/"))
        .unwrap_err()
        .starts_with("needs-user: "));
    assert!(host
        .app("invite", "suggest", suggest("bob", "", ""))
        .unwrap_err()
        .starts_with("needs-user: "));
    // A contact already, confirmed in the view: it stays as the user has it, and the app is told it is one.
    let id = host
        .requests()
        .into_iter()
        .find(|r| r.app == "invite")
        .unwrap()
        .id;
    assert!(psio::from_pssz::<Outcome>(
        &host.view("answer_suggestion", answer(&id, true, "Somebody"))
    )
    .unwrap()
    .done());
    assert_eq!(
        host.contact("bob").map(|c| c.nickname),
        Some("Buddy".to_string())
    );
    assert!(psio::from_pssz::<bool>(
        &host
            .app("invite", "suggest", suggest("bob", "", ""))
            .unwrap()
    )
    .unwrap());

    // "Not now": nothing is added, and the app is told the user said no.
    assert!(host
        .app("invite", "suggest", suggest("erin", "E", ""))
        .is_err());
    let id = host
        .requests()
        .into_iter()
        .find(|r| r.app == "invite")
        .unwrap()
        .id;
    assert!(
        psio::from_pssz::<Outcome>(&host.view("answer_suggestion", answer(&id, false, "E")))
            .unwrap()
            .done()
    );
    assert!(host.contact("erin").is_none());
    assert_eq!(
        host.app("invite", "suggest", suggest("erin", "E", ""))
            .unwrap_err(),
        "declined: you did not add erin to your contacts"
    );
    // An answer about one account is not the answer about another, and an old one is nothing.
    assert!(host
        .app("invite", "suggest", suggest("erin", "E", ""))
        .is_err());
    let id = host
        .requests()
        .into_iter()
        .find(|r| r.app == "invite")
        .unwrap()
        .id;
    host.view("answer_suggestion", answer(&id, true, "E"));
    assert!(
        host.app("invite", "suggest", suggest("carol", "", ""))
            .unwrap_err()
            .starts_with("needs-user: "),
        "erin's answer is not carol's"
    );
    let id = host
        .requests()
        .into_iter()
        .find(|r| r.app == "invite")
        .unwrap()
        .id;
    host.view("answer_suggestion", answer(&id, true, ""));
    broker::advance(11 * 60_000);
    assert!(
        host.app("invite", "suggest", suggest("carol", "", ""))
            .unwrap_err()
            .starts_with("needs-user: "),
        "asked again, not answered with the old answer"
    );
    // A person who does not exist on the network cannot be added this way either.
    assert!(host
        .app("market", "suggest", suggest("nobody", "", ""))
        .is_err());
    let id = host
        .requests()
        .into_iter()
        .find(|r| r.text.starts_with("nobody"))
        .unwrap()
        .id;
    assert_eq!(
        psio::from_pssz::<Outcome>(&host.view("answer_suggestion", answer(&id, true, "")))
            .unwrap()
            .problem,
        problem::NO_SUCH_ACCOUNT
    );
}

#[test]
fn another_app_resolves_names_only_once_the_user_allowed_it() {
    let mut host = Host::start();
    assert!(host.add("bob", "Buddy", "").done());
    host.events.clear();
    // Whether it may is told to the app without a question: nothing is presented and nothing waits.
    let allowed = |host: &mut Host, app: &str| -> bool {
        psio::from_pssz(
            &host
                .app(app, "resolve_allowed", psio::to_pssz(&()))
                .unwrap(),
        )
        .unwrap()
    };
    assert!(!allowed(&mut host, "shop"));
    assert!(
        host.told.is_empty() && host.requests().is_empty(),
        "asking whether it may raised a question"
    );
    assert!(
        host.call_on("contacts", VIEW, "resolve_allowed", psio::to_pssz(&()))
            .is_err(),
        "it is another app's question"
    );
    let needs = host.app("shop", "resolve", one("buddy")).unwrap_err();
    let asked = host.requests().pop().unwrap();
    assert_eq!(
        (asked.app.as_str(), asked.what.as_str(), asked.text.as_str()),
        ("shop", what::RESOLVE, "buddy")
    );
    assert_eq!(needs, format!("needs-user: contacts {}: whether shop may look up names in your contacts is yours to decide, in contacts", asked.id));
    assert_eq!(
        host.told,
        [(
            "present".to_string(),
            "resolve".to_string(),
            asked.id.clone()
        )]
    );
    // A pick's answer does not decide it, and the other way round.
    assert!(host
        .call_on(
            "contacts",
            VIEW,
            "choose",
            psio::to_pssz(&(asked.id.clone(), "bob".to_string()))
        )
        .is_err());

    // Declined: nothing is kept, and the app is not asked about again in this session.
    host.view("answer_request", psio::to_pssz(&(asked.id.clone(), false)));
    assert_eq!(host.store.len("Permission"), 0);
    assert_eq!(
        host.app("shop", "resolve", one("buddy")).unwrap_err(),
        "declined: you did not let shop look up your contacts' names"
    );
    assert!(host.requests().is_empty());

    // Another app is asked about on its own; allowed, it resolves, from then on.
    assert!(host.app("market", "resolve", one("buddy")).is_err());
    let asked = host.requests().pop().unwrap();
    host.told.clear();
    host.view("answer_request", psio::to_pssz(&(asked.id.clone(), true)));
    assert_eq!(
        host.told,
        [("dismiss".to_string(), String::new(), asked.id.clone())]
    );
    let resolved: Option<String> =
        psio::from_pssz(&host.app("market", "resolve", one("Buddy")).unwrap()).unwrap();
    assert_eq!(resolved, Some("bob".to_string()));
    let none: Option<String> =
        psio::from_pssz(&host.app("market", "resolve", one("nobody")).unwrap()).unwrap();
    assert_eq!(none, None);
    assert!(
        allowed(&mut host, "market") && !allowed(&mut host, "shop"),
        "each app is told of its own permission"
    );
    let granted: Connection<Granted> =
        psio::from_pssz(&host.view("permissions", psio::to_pssz(&(Page::first(10),)))).unwrap();
    assert_eq!(
        granted
            .nodes()
            .map(|g| (g.app.as_str(), g.what.as_str()))
            .collect::<Vec<_>>(),
        [("market", what::RESOLVE)]
    );
    // It still does not read the list.
    assert!(host
        .app("market", "contacts", psio::to_pssz(&(Page::first(10),)))
        .is_err());

    // Taken back: asked about again.
    host.view("revoke", one("market"));
    assert!(!allowed(&mut host, "market"));
    assert!(host
        .app("market", "resolve", one("buddy"))
        .unwrap_err()
        .starts_with("needs-user: "));
}

#[test]
fn nobody_signed_in_has_no_list() {
    broker::reset();
    let mut host = Host {
        store: Store::default(),
        accounts: Vec::new(),
        names: Vec::new(),
        profiles: Profiles::NeedsUser,
        profile_reads: Vec::new(),
        profile_calls: 0,
        queries: Vec::new(),
        told: Vec::new(),
        events: Vec::new(),
        next: 10,
    };
    broker::login(plugin, "", "contacts", "c0ffee");
    host.serve(None);
    let refused = host
        .call_on(
            "contacts",
            VIEW,
            "contacts",
            psio::to_pssz(&(Page::first(10),)),
        )
        .unwrap_err();
    assert_eq!(refused, "not-signed-in: sign in first");
    assert!(host
        .app("shop", "pick", psio::to_pssz(&()))
        .unwrap_err()
        .starts_with("not-signed-in: "));
}
