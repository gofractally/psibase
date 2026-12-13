//! The contacts view without a client: its screen is delivered a size and
//! keys by hand, its app's plugin is played here (a list in memory, and a
//! record of what it was asked), and the frames it sends are read back as
//! text.

use contacts_cli_view::__dispatcher as view;
use contacts_client_api::{self as api, api::args, what};
use psibase_client_plugin::envelope::{Envelope, ERROR, HOST, OK};
use psibase_client_plugin::rt::testing as client;
use psibase_client_plugin::term::{Frame, Key};
use psibase_client_plugin::{Connection, Edge, PageInfo};

const PLUGIN: &str = "contacts";

fn text(frame: &Frame) -> String {
    let mut rows = vec![vec![' '; frame.cols as usize]; frame.rows as usize];
    for run in &frame.runs {
        for (i, ch) in run.text.chars().enumerate() {
            if let Some(cell) = rows[run.y as usize].get_mut(run.x as usize + i) {
                *cell = ch;
            }
        }
    }
    rows.into_iter()
        .map(|r| r.into_iter().collect::<String>().trim_end().to_string())
        .collect::<Vec<_>>()
        .join("\n")
}

/// The plugin, played: what it holds and what the view asked of it.
#[derive(Default)]
struct Played {
    contacts: Vec<api::Contact>,
    waiting: Vec<api::Asking>,
    granted: Vec<api::Granted>,
    status: api::Status,
    /// What `add` and `edit` answer.
    outcome: api::Outcome,
    /// What `show_profiles` fails with, if it does.
    profiles_say: Option<String>,
    /// The file the client gives for any path.
    file: Vec<u8>,
    /// (method, its arguments in words) for everything but the reads of a load.
    asked: Vec<(String, String)>,
    /// How often the list was read.
    loads: usize,
    hint: String,
    quit: bool,
    screen: String,
}

fn connection<T>(rows: Vec<T>) -> Connection<T> {
    let edges: Vec<Edge<T>> = rows
        .into_iter()
        .enumerate()
        .map(|(i, node)| Edge {
            cursor: format!("C{i}"),
            node,
        })
        .collect();
    Connection {
        page_info: PageInfo::default(),
        edges,
        block: 0,
    }
}

impl Played {
    /// Answers what the view sent until it sends nothing more.
    fn serve(&mut self) {
        for _ in 0..200 {
            let sent = client::sent();
            if sent.is_empty() {
                return;
            }
            for envelope in sent {
                assert!(envelope.to == HOST || envelope.to == PLUGIN, "a view sends to its own app's plugin and to the screen, nothing else: {envelope:?}");
                if envelope.to == HOST {
                    match envelope.method.as_str() {
                        "frame" => {
                            self.screen =
                                text(&psio::from_pssz::<(Frame,)>(&envelope.body).unwrap().0)
                        }
                        "hint" => {
                            self.hint = psio::from_pssz::<(String,)>(&envelope.body).unwrap().0
                        }
                        "quit" => self.quit = true,
                        "file" => {
                            client::reply(view, envelope.request, OK, psio::to_pssz(&self.file))
                        }
                        other => panic!("the view asked the client for {other}"),
                    }
                    continue;
                }
                self.answer(&envelope);
            }
        }
        panic!("the view never came to rest");
    }

    fn answer(&mut self, envelope: &Envelope) {
        let mut said = |method: &str, words: String| self.asked.push((method.to_string(), words));
        let (method, body) = match envelope.method.as_str() {
            "status" => {
                let mut status = self.status.clone();
                status.contacts = self.contacts.len() as u32;
                status.waiting = self.waiting.len() as u32;
                (OK, psio::to_pssz(&status))
            }
            "contacts" => {
                self.loads += 1;
                (OK, psio::to_pssz(&connection(self.contacts.clone())))
            }
            "find" => {
                let a: args::find = psio::from_pssz(&envelope.body).unwrap();
                said("find", a.prefix.clone());
                let found = self
                    .contacts
                    .iter()
                    .filter(|c| {
                        !c.nickname.is_empty() && c.nickname.to_lowercase().starts_with(&a.prefix)
                    })
                    .cloned()
                    .collect();
                (OK, psio::to_pssz(&connection::<api::Contact>(found)))
            }
            "requests" => (OK, psio::to_pssz(&connection(self.waiting.clone()))),
            "permissions" => (OK, psio::to_pssz(&connection(self.granted.clone()))),
            "pending_request" => {
                let a: args::pending_request = psio::from_pssz(&envelope.body).unwrap();
                (
                    OK,
                    psio::to_pssz(&self.waiting.iter().find(|w| w.id == a.id).cloned()),
                )
            }
            "add" | "edit" => {
                let a: args::add = psio::from_pssz(&envelope.body).unwrap();
                said(
                    &envelope.method,
                    format!("{}|{}|{}", a.account, a.nickname, a.note),
                );
                (OK, psio::to_pssz(&self.outcome))
            }
            "remove" => {
                let a: args::remove = psio::from_pssz(&envelope.body).unwrap();
                self.contacts.retain(|c| c.account != a.account);
                said("remove", a.account);
                (OK, psio::to_pssz(&api::Outcome::default()))
            }
            "export_list" => (
                OK,
                psio::to_pssz(&"{\n  \"format\": \"psibase-contacts\"\n}\n".to_string()),
            ),
            "import_list" => {
                let a: args::import_list = psio::from_pssz(&envelope.body).unwrap();
                said("import_list", format!("{}|{}", a.text, a.replace));
                let skipped = vec![api::Skipped {
                    account: "nobody".to_string(),
                    problem: api::problem::NO_SUCH_ACCOUNT.to_string(),
                    text: "There is no account named nobody on this network.".to_string(),
                }];
                (
                    OK,
                    psio::to_pssz(&api::Imported {
                        added: 2,
                        kept: 1,
                        skipped,
                        ..Default::default()
                    }),
                )
            }
            "show_profiles" => {
                let a: args::show_profiles = psio::from_pssz(&envelope.body).unwrap();
                said("show_profiles", a.on.to_string());
                match &self.profiles_say {
                    Some(failure) => (ERROR, psio::to_pssz(failure)),
                    None => (OK, psio::to_pssz(&a.on)),
                }
            }
            "choose" => {
                let a: args::choose = psio::from_pssz(&envelope.body).unwrap();
                self.waiting.retain(|w| w.id != a.id);
                said("choose", format!("{}|{}", a.id, a.account));
                (OK, Vec::new())
            }
            "answer_request" => {
                let a: args::answer_request = psio::from_pssz(&envelope.body).unwrap();
                self.waiting.retain(|w| w.id != a.id);
                said("answer_request", format!("{}|{}", a.id, a.allow));
                (OK, Vec::new())
            }
            "answer_suggestion" => {
                let a: args::answer_suggestion = psio::from_pssz(&envelope.body).unwrap();
                self.waiting.retain(|w| w.id != a.id);
                said(
                    "answer_suggestion",
                    format!("{}|{}|{}", a.id, a.add, a.nickname),
                );
                (OK, psio::to_pssz(&api::Outcome::default()))
            }
            "revoke" => {
                let a: args::revoke = psio::from_pssz(&envelope.body).unwrap();
                self.granted.retain(|g| g.app != a.app);
                said("revoke", a.app);
                (OK, Vec::new())
            }
            other => panic!("the view asked its plugin for {other}"),
        };
        client::reply(view, envelope.request, method, body);
    }

    /// Opens the view at 120x30.
    fn open(mut self) -> Played {
        client::reset();
        client::login(view, "alice", PLUGIN, "c0ffee");
        client::request(view, HOST, 0, "resize", psio::to_pssz(&(120u16, 30u16)));
        self.serve();
        self
    }

    fn key(&mut self, code: &str) -> &str {
        let key = Key {
            code: code.to_string(),
            ctrl: false,
            alt: false,
        };
        client::request(view, HOST, 0, "key", psio::to_pssz(&(key,)));
        self.serve();
        &self.screen
    }

    fn keys(&mut self, text: &str) -> &str {
        for ch in text.chars() {
            self.key(&ch.to_string());
        }
        &self.screen
    }

    fn asked(&mut self) -> Vec<(String, String)> {
        std::mem::take(&mut self.asked)
    }
}

fn contact(account: &str, nickname: &str, note: &str) -> api::Contact {
    api::Contact {
        account: account.to_string(),
        nickname: nickname.to_string(),
        note: note.to_string(),
        added_at: 1_780_000_000,
        ..Default::default()
    }
}

fn people() -> Vec<api::Contact> {
    let mut bob = contact("bob", "Buddy", "owes me lunch");
    bob.display_name = "Robert Paulson".to_string();
    vec![bob, contact("carol", "", ""), contact("dave", "Zed", "")]
}

fn said(method: &str, words: &str) -> (String, String) {
    (method.to_string(), words.to_string())
}

#[test]
fn an_empty_list_says_how_to_begin_and_that_the_old_list_is_not_carried_over() {
    let played = Played::default().open();
    let screen = &played.screen;
    assert!(
        screen.contains("Your contacts   0 contacts · kept on this device only"),
        "{screen}"
    );
    assert!(screen.contains("No contacts yet."), "{screen}");
    assert!(
        screen.contains("a adds one: an account, and the name you call it by."),
        "{screen}"
    );
    assert!(
        screen.contains("i brings in a list you saved on another device"),
        "{screen}"
    );
    assert!(
        screen.contains("Contacts you kept with the old Profiles page are not carried over"),
        "{screen}"
    );
    assert!(played.hint.starts_with("a add"), "{}", played.hint);
}

#[test]
fn the_list_shows_name_account_what_it_says_of_itself_and_the_note() {
    let played = Played {
        contacts: people(),
        ..Default::default()
    }
    .open();
    let screen = &played.screen;
    assert!(screen.contains("3 contacts"), "{screen}");
    let lines: Vec<&str> = screen.lines().collect();
    assert_eq!(
        lines[2].split_whitespace().collect::<Vec<_>>().join(" "),
        "▸ Buddy bob Robert Paulson owes me lunch"
    );
    assert_eq!(
        lines[3].split_whitespace().collect::<Vec<_>>().join(" "),
        "carol carol",
        "no nickname: the account is the name shown"
    );
    assert_eq!(
        lines[4].split_whitespace().collect::<Vec<_>>().join(" "),
        "Zed dave"
    );
    assert!(
        screen
            .contains("What accounts say of themselves (from Profiles) is not shown.  p shows it"),
        "{screen}"
    );
}

#[test]
fn adding_changing_and_removing_are_the_plugins_and_its_words_are_shown() {
    let mut played = Played {
        contacts: people(),
        ..Default::default()
    }
    .open();
    played.key("a");
    assert!(played.screen.contains("Add a contact"), "{}", played.screen);
    played.keys("erin");
    played.key("Tab");
    played.keys("Rin");
    played.key("Tab");
    played.keys("a note");
    // The plugin says what is wrong: the form stays, with its sentence.
    played.outcome = api::Outcome {
        problem: api::problem::NO_SUCH_ACCOUNT.to_string(),
        text: "There is no account named erin on this network.".to_string(),
    };
    let screen = played.key("Enter").to_string();
    assert!(
        screen.contains("There is no account named erin on this network.")
            && screen.contains("Add a contact"),
        "{screen}"
    );
    assert_eq!(played.asked(), [said("add", "erin|Rin|a note")]);
    played.outcome = api::Outcome::default();
    let screen = played.key("Enter").to_string();
    assert!(
        screen.contains("erin is in your contacts.") && !screen.contains("Add a contact"),
        "{screen}"
    );
    assert_eq!(played.asked(), [said("add", "erin|Rin|a note")]);

    // Changing: the account is not typed over; the nickname is.
    played.key("Down");
    played.key("e");
    assert!(
        played.screen.contains("Change a contact"),
        "{}",
        played.screen
    );
    played.keys("Caz");
    played.key("Enter");
    assert_eq!(played.asked(), [said("edit", "carol|Caz|")]);

    // Removing asks first.
    let screen = played.key("d").to_string();
    assert!(
        screen.contains("Remove carol from your contacts?"),
        "{screen}"
    );
    played.key("n");
    assert!(played.asked().is_empty());
    played.key("d");
    let screen = played.key("y").to_string();
    assert_eq!(played.asked(), [said("remove", "carol")]);
    assert!(
        screen.contains("carol is removed from your contacts.") && screen.contains("2 contacts"),
        "{screen}"
    );
}

#[test]
fn finding_asks_the_plugin_for_each_beginning_typed() {
    let mut played = Played {
        contacts: people(),
        ..Default::default()
    }
    .open();
    played.key("/");
    let screen = played.keys("ze").to_string();
    assert_eq!(
        played.asked(),
        [said("find", ""), said("find", "z"), said("find", "ze")]
    );
    assert!(
        screen.contains("Nicknames beginning with: ze")
            && screen.contains("Zed")
            && !screen.contains("Buddy"),
        "{screen}"
    );
    let screen = played.key("x").to_string();
    assert!(
        screen.contains("No contact's nickname begins with “zex”."),
        "{screen}"
    );
    // Esc shows everybody again.
    let screen = played.key("Esc").to_string();
    assert!(
        screen.contains("Buddy") && !screen.contains("beginning with"),
        "{screen}"
    );
    assert!(!played.quit);
}

#[test]
fn the_list_is_shown_as_a_text_and_a_saved_one_is_brought_in_from_a_file() {
    let mut played = Played {
        contacts: people(),
        file: b"erin, Rin\n".to_vec(),
        ..Default::default()
    }
    .open();
    let screen = played.key("x").to_string();
    assert!(
        screen.contains("Your contacts as a text")
            && screen.contains("\"format\": \"psibase-contacts\""),
        "{screen}"
    );
    assert!(
        screen.contains("On another device: Contacts, i."),
        "{screen}"
    );
    played.key("Esc");
    assert!(!played.quit);

    played.key("i");
    played.keys("~/people.txt");
    let screen = played.key("Tab").to_string();
    assert!(
        screen.contains("Contacts you already have: changed to what the file says"),
        "{screen}"
    );
    let screen = played.key("Enter").to_string();
    assert_eq!(played.asked(), [said("import_list", "erin, Rin\n|true")]);
    assert!(
        screen.contains("2 added, 1 you already had, 1 left out"),
        "{screen}"
    );
    assert!(
        screen.contains("nobody: There is no account named nobody on this network."),
        "{screen}"
    );
}

#[test]
fn names_from_profiles_are_turned_on_here_and_a_refusal_is_said_in_plain_words() {
    let mut played = Played {
        contacts: people(),
        ..Default::default()
    }
    .open();
    played.profiles_say = Some("needs-user: profiles contacts-1: whether contacts may read profiles is yours to decide, in profiles".to_string());
    let screen = played.key("p").to_string();
    assert_eq!(played.asked(), [said("show_profiles", "true")]);
    assert!(screen.contains("Profiles has to let Contacts read names first: open Profiles and allow it there, then press p here."), "{screen}");
    played.profiles_say = None;
    played.status.profiles_on = true;
    let screen = played.key("p").to_string();
    assert_eq!(
        played.asked(),
        [said("show_profiles", "true")],
        "asked again: the user allowed it in Profiles meanwhile"
    );
    assert!(
        screen.contains("What accounts say of themselves comes from Profiles.  p hides it"),
        "{screen}"
    );
    played.key("p");
    assert_eq!(played.asked(), [said("show_profiles", "false")]);
}

#[test]
fn another_app_asking_for_a_contact_is_shown_by_this_view_and_the_user_chooses() {
    let asking = api::Asking {
        id: "shop-pick-1".to_string(),
        app: "shop".to_string(),
        origin: "shop".to_string(),
        what: what::PICK.to_string(),
        ..Default::default()
    };
    let mut played = Played {
        contacts: people(),
        waiting: vec![asking.clone()],
        ..Default::default()
    }
    .open();
    assert!(
        played
            .screen
            .contains("shop asks you to choose a contact   (r: choose)"),
        "{}",
        played.screen
    );
    // The client brings the view to the front for the request.
    client::request(
        view,
        HOST,
        0,
        "present",
        psio::to_pssz(&("pick".to_string(), "shop-pick-1".to_string())),
    );
    played.serve();
    let screen = played.screen.clone();
    assert!(
        screen.contains("shop asks you to choose a contact"),
        "{screen}"
    );
    assert!(screen.contains("shop gets the account of the one you choose, and nothing else: not your list, no nickname, no note."), "{screen}");
    assert!(
        screen.contains("Buddy") && screen.contains("Zed"),
        "{screen}"
    );
    assert_eq!(played.hint, "↑↓ a contact   Enter choose   n nobody");
    // Keys that change the list do nothing here.
    played.key("d");
    played.key("a");
    assert!(played.asked().is_empty());
    played.key("Down");
    let screen = played.key("Enter").to_string();
    assert_eq!(played.asked(), [said("choose", "shop-pick-1|carol")]);
    assert!(
        screen.contains("shop gets carol.") && screen.contains("Your contacts"),
        "{screen}"
    );

    // Nobody.
    played.waiting = vec![asking];
    client::request(view, PLUGIN, 0, "requests_changed", psio::to_pssz(&()));
    played.serve();
    played.key("r");
    let screen = played.key("n").to_string();
    assert_eq!(played.asked(), [said("choose", "shop-pick-1|")]);
    assert!(screen.contains("shop gets no contact."), "{screen}");
}

#[test]
fn an_app_asking_to_look_up_names_is_explained_and_allowed_or_declined_and_taken_back() {
    let asking = api::Asking {
        id: "shop-resolve-1".to_string(),
        app: "shop".to_string(),
        origin: "shop".to_string(),
        what: what::RESOLVE.to_string(),
        text: "buddy".to_string(),
        asked_at: 0,
    };
    let mut played = Played {
        contacts: people(),
        waiting: vec![asking],
        ..Default::default()
    }
    .open();
    client::request(
        view,
        HOST,
        0,
        "present",
        psio::to_pssz(&("resolve".to_string(), "shop-resolve-1".to_string())),
    );
    played.serve();
    let screen = played.screen.clone();
    assert!(
        screen.contains("shop asks to look up names in your contacts"),
        "{screen}"
    );
    assert!(
        screen.contains("It asked while you were in the app shop (about “buddy”)."),
        "{screen}"
    );
    assert!(
        screen.contains("It never gets your list, and never a note;"),
        "{screen}"
    );
    assert!(
        !screen.contains("owes me lunch"),
        "the list is not on this screen: {screen}"
    );
    played.granted = vec![api::Granted {
        app: "shop".to_string(),
        what: what::RESOLVE.to_string(),
        since: 1_780_000_000,
    }];
    let screen = played.key("a").to_string();
    assert_eq!(
        played.asked(),
        [said("answer_request", "shop-resolve-1|true")]
    );
    assert!(
        screen.contains("shop may look up names in your contacts."),
        "{screen}"
    );
    // Taken back, among the apps.
    let screen = played.key("g").to_string();
    assert!(
        screen.contains("Apps that may look up names in your contacts")
            && screen.contains("▸ shop           since 2026-05-28"),
        "{screen}"
    );
    let screen = played.key("x").to_string();
    assert_eq!(played.asked(), [said("revoke", "shop")]);
    assert!(
        screen.contains("shop may no longer look up names")
            && screen.contains("None. An app that wants to is asked about, once."),
        "{screen}"
    );
}

#[test]
fn an_app_suggesting_a_contact_is_shown_by_this_view_and_the_user_adds_it_or_not() {
    let asking = api::Asking {
        id: "invite-add-1".to_string(),
        app: "invite".to_string(),
        origin: "invite".to_string(),
        what: what::ADD.to_string(),
        text: "carol\nMom\n/".to_string(),
        asked_at: 0,
    };
    let mut played = Played {
        contacts: people(),
        waiting: vec![asking.clone()],
        ..Default::default()
    }
    .open();
    assert!(
        played
            .screen
            .contains("invite suggests carol as a contact   (r: decide)"),
        "{}",
        played.screen
    );
    client::request(
        view,
        HOST,
        0,
        "present",
        psio::to_pssz(&("add".to_string(), "invite-add-1".to_string())),
    );
    played.serve();
    let screen = played.screen.clone();
    assert!(screen.contains("Add carol to your contacts?"), "{screen}");
    assert!(
        screen.contains("The app invite suggests it, called “Mom”."),
        "{screen}"
    );
    assert!(
        screen.contains("invite is told only whether carol is one of them now."),
        "{screen}"
    );
    let screen = played.key("a").to_string();
    assert_eq!(
        played.asked(),
        [said("answer_suggestion", "invite-add-1|true|Mom")]
    );
    assert!(
        screen.contains("carol is one of your contacts."),
        "{screen}"
    );

    let mut played = Played {
        contacts: people(),
        waiting: vec![asking],
        ..Default::default()
    }
    .open();
    client::request(
        view,
        HOST,
        0,
        "present",
        psio::to_pssz(&("add".to_string(), "invite-add-1".to_string())),
    );
    played.serve();
    let screen = played.key("d").to_string();
    assert_eq!(
        played.asked(),
        [said("answer_suggestion", "invite-add-1|false|Mom")]
    );
    assert!(screen.contains("carol was not added."), "{screen}");
}

#[test]
fn the_view_reads_again_when_the_plugin_says_the_list_changed() {
    let mut played = Played {
        contacts: people(),
        ..Default::default()
    }
    .open();
    let before = played.loads;
    played.contacts.push(contact("erin", "", ""));
    client::request(view, PLUGIN, 0, "contacts_changed", psio::to_pssz(&()));
    played.serve();
    assert_eq!(played.loads, before + 1);
    assert!(
        played.screen.contains("4 contacts") && played.screen.contains("erin"),
        "{}",
        played.screen
    );
    played.key("Esc");
    assert!(played.quit);
}
