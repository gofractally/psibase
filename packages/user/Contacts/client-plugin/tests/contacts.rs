//! The contacts plugin against a played host (tests/common): the list and
//! what is done to it, what other apps get, and what is kept. What a view
//! shows it reads through the plugin's live queries: here, a query opened
//! for the moment and let go of again (the queries that stay open, and how
//! they are answered again, are tests/live.rs).

mod common;

use common::*;
use contacts_client_plugin::api::{problem, what, Outcome};
use psibase_client_plugin::rt::testing as broker;
use psibase_client_plugin::store::Store;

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
    let nicknames =
        |rows: &[Contact]| -> Vec<String> { rows.iter().map(|c| c.nickname.clone()).collect() };
    let (ma, total) = host.window(0, 2, Some("MA"));
    assert_eq!(
        nicknames(&ma),
        strings(&["Maud", "Max"]),
        "letter case does not matter"
    );
    assert_eq!(total, 2, "Mia does not begin with ma");
    let (first, total) = host.window(0, 2, Some("m"));
    assert_eq!(nicknames(&first), strings(&["Maud", "Max"]));
    assert_eq!(total, 3, "there is one more after the window");
    let (rest, total) = host.window(2, 2, Some("m"));
    assert_eq!((nicknames(&rest), total), (strings(&["Mia"]), 3));
    // A window past the end is empty, and says how many there are.
    assert_eq!(host.window(7, 2, Some("m")), (Vec::new(), 3));
    // An account's name is not a nickname: erin has none and is not found.
    assert_eq!(host.window(0, 10, Some("e")), (Vec::new(), 0));
    assert_eq!(
        nicknames(&host.window(0, 10, Some("")).0),
        strings(&["Ben", "Maud", "Max", "Mia"])
    );
    // The whole list, a window at a time, in the order of the names shown.
    let (window, total) = host.window(1, 3, None);
    assert_eq!(
        (nicknames(&window), total),
        (strings(&["", "Maud", "Max"]), 5),
        "ben, erin (by her account), maud, max, mia"
    );
    // A window larger than the most is that field's failure, not a shorter answer.
    let answer = host.now(LIST, r#"{"skip": 0, "first": 201, "prefix": null}"#);
    assert!(answer["data"]["contacts"].is_null(), "{answer}");
    assert_eq!(
        answer["errors"][0]["message"],
        "at most 200 contacts are in one window"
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
fn people_are_shown_through_one_live_query_of_profiles_and_never_hold_the_list() {
    let mut host = Host::start();
    host.profile("bob", "Robert Paulson", "About bob.", true);
    assert!(host.add("bob", "Buddy", "").done());
    assert!(host.add("carol", "", "").done());
    assert_eq!(host.events("contacts_changed"), 2);
    // Adding asks Profiles nothing; neither does looking one contact up
    // alone (the welcome's page does both): no question is raised over it.
    assert_eq!((host.profile_opens.len(), host.permission_asks), (0, 0));
    assert!(host.contact("bob").is_some());
    assert_eq!(
        host.permission_asks, 0,
        "one contact looked up alone raises no question"
    );
    host.profile_opens.clear();
    // ON UNLESS TURNED OFF. The list is answered at once from what is held
    // (nothing of Profiles yet); Profiles is asked with ONE live query for
    // the whole window. The user has not decided there: Contacts asks in
    // so many words, once; the list stays plain and the status says so.
    assert!(host.status().profiles_on);
    assert_eq!(host.shown(), strings(&["Buddy/bob", "/carol"]));
    assert_eq!(
        (host.profile_opens.last(), host.profile_queries.len()),
        (Some(&2), 1),
        "one query for the window, not one for each row"
    );
    let opens = host.profile_opens.len();
    assert_eq!(host.permission_asks, 1);
    let status = host.status();
    assert!(status.profiles_on && status.profiles_refused);
    assert!(host.list().iter().all(|c| c.display_name.is_empty()));
    assert_eq!(
        (host.profile_opens.len(), host.permission_asks),
        (opens, 1),
        "Profiles is not asked again and again"
    );
    assert_eq!(host.profile_calls, Vec::<String>::new());

    // The user allowed it in Profiles: Profiles' query says so by itself,
    // and the list has the names. Nothing was asked for that.
    host.profiles = Profiles::Allows;
    host.profiles_say();
    let list = host.list();
    assert_eq!(
        (
            list[0].account.as_str(),
            list[0].display_name.as_str(),
            list[0].picture.as_str(),
            list[0].bio.as_str()
        ),
        ("bob", "Robert Paulson", "/avatar/bob", "About bob.")
    );
    assert!(list[0].picture_block > 0);
    // The user's own nickname and note are still there beside it.
    assert_eq!(list[0].nickname, "Buddy");
    // An account that gave no profile: nothing known of it, and no picture.
    assert_eq!(
        (
            list[1].account.as_str(),
            list[1].display_name.as_str(),
            list[1].picture.as_str(),
            list[1].bio.as_str()
        ),
        ("carol", "", "", "")
    );
    assert!(!host.status().profiles_refused);
    assert_eq!((host.profile_opens.len(), host.permission_asks), (opens, 1));
    // Profile data is not what the dock's event is about.
    assert_eq!(host.events("contacts_changed"), 0);

    // Turned off: what was read is not shown, and Profiles' query is let go of.
    host.show_profiles(false).unwrap();
    assert!(host
        .list()
        .iter()
        .all(|c| c.display_name.is_empty() && c.picture.is_empty() && c.bio.is_empty()));
    assert_eq!(host.profile_queries.len(), 0, "the query was let go of");
    assert_eq!(host.profile_opens.len(), opens);
    // Turned on again: allowed there already, so it is done at once.
    host.show_profiles(true).unwrap();
    assert_eq!(host.list()[0].display_name, "Robert Paulson");
}

#[test]
fn show_them_asks_profiles_in_so_many_words_and_its_refusal_is_the_views_to_take() {
    let mut host = Host::start();
    assert!(host.add("bob", "", "").done());
    host.show_profiles(false).unwrap();
    assert_eq!(host.permission_asks, 0);
    // The user has not decided in Profiles: "Show them" is refused with the kind a view can tell.
    let refused = host.show_profiles(true).unwrap_err();
    assert!(refused.starts_with("needs-user: profiles "), "{refused}");
    assert_eq!(host.permission_asks, 1);
    let status = host.status();
    assert!(status.profiles_on && status.profiles_refused);
    assert_eq!(
        host.permission_asks, 1,
        "the list does not ask again after the user's own press did"
    );
    // The user said no there.
    host.profiles = Profiles::Declined;
    host.profiles_say();
    assert!(host.status().profiles_refused);
    let refused = host.show_profiles(true).unwrap_err();
    assert!(refused.starts_with("declined: "), "{refused}");
    assert_eq!(host.shown(), strings(&["/bob"]));
}

#[test]
fn the_choice_to_show_names_is_kept_and_a_refusal_by_profiles_never_fails_the_list() {
    let store = std::thread::spawn(|| {
        let mut host = Host::start();
        host.profiles = Profiles::Allows;
        assert!(host.add("bob", "", "").done());
        host.show_profiles(false).unwrap();
        host.store
    })
    .join()
    .unwrap();
    std::thread::spawn(move || {
        let mut host = Host::start_with(store);
        assert!(!host.status().profiles_on, "kept on this device");
        assert_eq!(host.shown(), strings(&["/bob"]));
        assert_eq!(host.profile_opens.len(), 0, "off: Profiles is not asked");
        // On again; meanwhile the user said no in Profiles.
        host.profiles = Profiles::Declined;
        assert!(host.show_profiles(true).is_err());
        assert_eq!(
            host.shown(),
            strings(&["/bob"]),
            "the list is answered all the same"
        );
        assert!(host.status().profiles_refused);
        let opens = host.profile_opens.len();
        host.list();
        host.list();
        assert_eq!(
            (host.profile_opens.len(), host.permission_asks),
            (opens, 1),
            "and Profiles is not asked again and again"
        );
    })
    .join()
    .unwrap();
}

#[test]
fn another_app_gets_the_one_contact_the_user_picks_and_nothing_else() {
    let mut host = Host::start();
    assert!(host.add("bob", "Buddy", "private note").done());
    assert!(host.add("carol", "", "").done());
    host.events.clear();

    // No other app's plugin, and no other app's view, reads the list.
    let list = Prepared::new(LIST).request(r#"{"skip": 0, "first": 10, "prefix": null}"#);
    for (origin, from) in [
        ("shop", "shop"),
        ("shop", "shop/view"),
        ("shop", VIEW),
        ("contacts", "shop"),
        ("contacts", "contacts"),
    ] {
        let refused = host
            .call_on(origin, from, "live", psio::to_pssz(&(list.clone(),)))
            .unwrap_err();
        assert_eq!(
            refused, "this is for the Contacts app's own view",
            "{origin} {from}"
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
    // No view was sent an event to read by.
    assert_eq!(host.events, Vec::<String>::new());
    assert_eq!(host.status().waiting, 1);
    // Asking again before the user decided is the same request.
    assert!(host.app("shop", "pick", psio::to_pssz(&())).is_err());
    assert_eq!(host.requests().len(), 1);
    let values = serde_json::json!({ "id": asked.id }).to_string();
    let pending: Option<Asking> =
        serde_json::from_value(host.now(REQUEST, &values)["data"]["request"].clone()).unwrap();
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
    assert_eq!(
        host.permissions()
            .iter()
            .map(|g| (g.app.as_str(), g.what.as_str()))
            .collect::<Vec<_>>(),
        [("market", what::RESOLVE)]
    );
    // It still does not read the list.
    let list = Prepared::new(LIST).request(r#"{"skip": 0, "first": 10, "prefix": null}"#);
    assert!(host.app("market", "live", psio::to_pssz(&(list,))).is_err());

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
    let mut host = Host::start_as("", Store::default());
    // Each field fails, in the schema's word; nothing is read for it.
    let answer = host.now(
        "{ contacts(skip: 0, first: 10) { total } status { contacts } permissions { app } requests { id } }",
        "{}",
    );
    assert_eq!(
        answer["data"],
        serde_json::json!({"contacts": null, "status": null, "permissions": null, "requests": null})
    );
    assert_eq!(answer["errors"][0]["message"], "not-signed-in");
    assert_eq!(host.ranges, Vec::<String>::new());
    let refused = host
        .call_on("contacts", VIEW, "add", three("bob", "", ""))
        .unwrap_err();
    assert_eq!(refused, "not-signed-in: sign in first");
    assert!(host
        .app("shop", "pick", psio::to_pssz(&()))
        .unwrap_err()
        .starts_with("not-signed-in: "));
}
