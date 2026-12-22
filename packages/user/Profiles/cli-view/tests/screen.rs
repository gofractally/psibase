//! The Profiles view on a terminal, as text. Its two prepared queries are
//! answered here by the plugin's own schema over the plugin's own picture
//! (no host, no node): the bytes the view reads are the bytes the plugin
//! writes. What the view asks its plugin to DO is collected and answered
//! by hand.

use profiles_cli_view::model::{
    lines, Ask, Heard, Kind, Model, ASK_HINT, DECLINED_HINT, EDIT_HINT, HINT, NOT_FOLLOWED,
};
use profiles_cli_view::queries;
use profiles_client_plugin::api::live::{Asking, Granted};
use profiles_client_plugin::api::Words;
use profiles_client_plugin::picture::{self, Change, PictureChange};
use profiles_client_plugin::query::{Caller, Decisions, Root};
use psibase_client_plugin::live::Live;
use psibase_client_plugin::stamp::Stamp;
use psibase_client_plugin::{failure, kind, Error};

/// What the plugin answers a prepared query with, now.
fn answer(caller: Caller, decisions: &Decisions, request: &[u8]) -> Live {
    let root = Root::new(caller, "alice".to_string(), Some(decisions.clone()));
    let answer = psio::graphql::service::answer(&root, request, &psio::graphql::Limits::default());
    Live {
        block: 0,
        pending: root.pending.get(),
        followed: true,
        answer,
    }
}

/// The view, with both of its live queries answered as the plugin's picture is now.
struct Open {
    model: Model,
    decisions: Decisions,
}

impl Open {
    fn new() -> Open {
        let mut open = Open {
            model: Model::default(),
            decisions: Decisions::default(),
        };
        open.pushed();
        open
    }

    /// The plugin answers the open queries anew.
    fn pushed(&mut self) {
        let me = queries::me::Variables {}.request().unwrap();
        let decisions = queries::decisions::Variables {}.request().unwrap();
        self.model.me(Ok(answer(Caller::Own, &self.decisions, &me)));
        self.model
            .decisions(Ok(answer(Caller::Own, &self.decisions, &decisions)));
    }

    fn type_in(&mut self, text: &str) {
        for c in text.chars() {
            assert_eq!(self.model.press(&c.to_string(), false), vec![]);
        }
    }

    fn text(&self) -> Vec<String> {
        lines(&self.model)
            .0
            .into_iter()
            .map(|row| row.text)
            .collect()
    }

    fn has(&self, line: &str) -> bool {
        self.text().iter().any(|l| l == line)
    }

    /// The last line: what the view says of what was done.
    fn said(&self) -> (String, Kind) {
        let row = lines(&self.model).0.pop().unwrap();
        (row.text.trim().to_string(), row.kind)
    }

    /// The screen from the line that says what was done to its end, as it
    /// is drawn: that line, and whatever is under it.
    fn end(&self) -> Vec<(String, Kind)> {
        let rows = lines(&self.model).0;
        let at = rows
            .iter()
            .rposition(|row| matches!(row.kind, Kind::Good | Kind::Bad))
            .unwrap();
        rows[at..]
            .iter()
            .map(|row| (row.text.clone(), row.kind))
            .collect()
    }
}

/// What the client hands a view for a transaction refused because the
/// account that pays has no fuel left: a sentence of its own, under the
/// kind out-of-fuel.
const THE_CLIENTS: &str =
    "alice is out of fuel: the network bills every transaction, and nothing is left to pay for this one";
/// What the person is told of it.
const NO_FUEL: &str =
    "Not saved: your account is out of fuel. Buy fuel, or turn auto-fill on, in Resources.";

fn out_of_fuel() -> Error {
    Error::of(kind::OUT_OF_FUEL, THE_CLIENTS)
}

/// The line under what the person is told: the client's sentence, dim.
fn under() -> Vec<(String, Kind)> {
    vec![(format!("  {THE_CLIENTS}"), Kind::Dim)]
}

/// The picture's line, without one and with one.
const NO_PICTURE: &str =
    "  Picture        (none)   (c: choose one — PNG, JPEG, WebP or GIF, at most 100 KiB)";
const A_PICTURE: &str = "  Picture        yes   (c: choose another, p: remove it)";

fn block(number: u32) -> Option<Stamp> {
    Some(Stamp {
        number,
        id: String::new(),
    })
}

fn words(display_name: &str, bio: &str) -> Change {
    Change {
        words: Some(Words {
            display_name: display_name.to_string(),
            bio: bio.to_string(),
        }),
        ..Change::default()
    }
}

#[test]
fn the_view_says_it_is_not_updating_by_itself_only_while_the_answer_says_so() {
    let mut open = Open::new();
    picture::confirm(picture::begin(words("Alice", "")), "alice", block(7));
    open.pushed();
    let note = format!("  {NOT_FOLLOWED}");
    assert_eq!(
        NOT_FOLLOWED,
        "Not updating by itself right now. It refreshes when you open this view or make a change."
    );
    assert!(!open.has(&note), "{:#?}", open.text());
    // The plugin's answer says changes made elsewhere do not arrive by themselves.
    let me = queries::me::Variables {}.request().unwrap();
    let not_followed = Live {
        followed: false,
        ..answer(Caller::Own, &open.decisions, &me)
    };
    open.model.me(Ok(not_followed));
    assert!(open.has(&note), "{:#?}", open.text());
    // Under the profile, which is shown as before.
    let text = open.text();
    let at = text.iter().position(|line| *line == note).unwrap();
    assert!(text[at - 1].starts_with("  Provider"), "{text:#?}");
    assert!(open.has("  Display name   Alice"));
    // Followed again: it is gone.
    open.pushed();
    assert!(!open.has(&note));
}

#[test]
fn a_save_shows_from_the_live_answer_first_as_saving_then_as_the_chain_says_and_nothing_is_asked_again(
) {
    let mut open = Open::new();
    assert!(open.has("Your profile"));
    assert!(open.has("  Account        alice"));
    assert!(open.has("  Display name   (none)"));
    assert_eq!(open.model.hint(), HINT);

    assert_eq!(open.model.press("e", false), vec![]);
    assert_eq!(open.model.hint(), EDIT_HINT);
    open.type_in("Alice");
    assert_eq!(open.model.press("Tab", false), vec![]);
    open.type_in("hi");
    // Enter: ONE thing is asked of the plugin, the save. Nothing is read.
    assert_eq!(
        open.model.press("Enter", false),
        vec![Ask::Save {
            display_name: "Alice".to_string(),
            bio: "hi".to_string()
        }]
    );
    // What was typed is not what is shown: what the plugin answers is.
    assert!(open.has("  Display name   (none)"));
    // The plugin has it as not yet confirmed, and answers the open query.
    let change = picture::begin(words("Alice", "hi"));
    open.pushed();
    assert!(open.has("Your profile   (saving…)"), "{:#?}", open.text());
    assert!(open.has("  Display name   Alice") && open.has("  About you      hi"));
    // The chain applied it: the plugin answers again, and the save's call returns.
    picture::confirm(change, "alice", block(7));
    open.pushed();
    open.model.heard(Heard::Saved(Ok(())));
    assert!(open.has("Your profile") && !open.has("Your profile   (saving…)"));
    assert!(open.has("  Display name   Alice"));
    assert_eq!(open.said(), ("Saved".to_string(), Kind::Good));
}

#[test]
fn a_save_the_chain_refuses_says_why_and_the_live_answer_shows_what_is_there() {
    let mut open = Open::new();
    let first = picture::begin(words("Alice", ""));
    picture::confirm(first, "alice", block(7));
    open.pushed();
    let change = picture::begin(words("Mallory", ""));
    open.pushed();
    assert!(open.has("  Display name   Mallory") && open.has("Your profile   (saving…)"));
    picture::drop_change(change);
    open.pushed();
    open.model.heard(Heard::Saved(Err(Error::of(
        kind::CHAIN,
        "the network did not take it",
    ))));
    assert!(open.has("  Display name   Alice") && open.has("Your profile"));
    assert_eq!(
        open.said(),
        ("the network did not take it".to_string(), Kind::Bad)
    );
}

#[test]
fn the_picture_is_removed_with_one_key_only_where_there_is_one() {
    let mut open = Open::new();
    assert!(open.has(NO_PICTURE));
    assert_eq!(open.model.press("p", false), vec![], "none to remove");
    // (A profile, and a picture set on the page.)
    let made = picture::begin(words("Alice", ""));
    picture::confirm(made, "alice", block(7));
    let set = picture::begin(Change {
        picture: Some(PictureChange::Set {
            content_type: "image/png".to_string(),
            image: vec![1, 2, 3],
        }),
        ..Change::default()
    });
    picture::confirm(set, "alice", block(8));
    open.pushed();
    assert!(open.has(A_PICTURE));
    assert_eq!(open.model.press("p", false), vec![Ask::RemovePicture]);
    let removed = picture::begin(Change {
        picture: Some(PictureChange::Removed),
        ..Change::default()
    });
    open.pushed();
    assert!(open.has(NO_PICTURE) && open.has("Your profile   (saving…)"));
    picture::confirm(removed, "alice", block(9));
    open.pushed();
    open.model.heard(Heard::PictureRemoved(Ok(())));
    assert!(open.has(NO_PICTURE) && open.has("Your profile"));
    assert_eq!(
        open.said(),
        ("Your picture was removed".to_string(), Kind::Good)
    );
}

fn granted(app: &str, since: u64) -> Granted {
    Granted {
        app: app.to_string(),
        what: "profiles".to_string(),
        since,
    }
}

fn asking(id: &str, app: &str, why: &str) -> Asking {
    Asking {
        id: id.to_string(),
        app: app.to_string(),
        origin: app.to_string(),
        what: "profiles".to_string(),
        account: String::new(),
        why: why.to_string(),
        asked_at: 1_700_000_000,
    }
}

#[test]
fn the_apps_let_read_are_listed_with_their_dates_and_one_is_stopped_where_it_is_listed() {
    let mut open = Open::new();
    assert!(open.has("  None. An app that wants to is asked about, once."));
    open.decisions.granted = vec![
        granted("forum", 1_700_000_000),
        granted("shop", 1_700_086_400),
    ];
    open.pushed();
    assert!(
        open.has("▸ forum          since 2023-11-14"),
        "{:#?}",
        open.text()
    );
    assert!(open.has("  shop           since 2023-11-15"));
    assert_eq!(open.model.press("Down", false), vec![]);
    assert!(open.has("▸ shop           since 2023-11-15"));
    assert_eq!(
        open.model.press("x", false),
        vec![Ask::Revoke {
            app: "shop".to_string()
        }]
    );
    // Still listed until the plugin's answer says otherwise.
    assert!(open.has("▸ shop           since 2023-11-15"));
    open.decisions.granted.pop();
    open.pushed();
    open.model.heard(Heard::Revoked {
        app: "shop".to_string(),
        result: Ok(()),
    });
    assert!(!open.text().iter().any(|l| l.contains("shop  ")));
    assert!(
        open.has("▸ forum          since 2023-11-14"),
        "the mark is on a row that is there"
    );
}

#[test]
fn a_request_is_decided_on_a_screen_of_its_own_with_the_apps_reason_and_leaves_when_it_is_decided()
{
    let mut open = Open::new();
    open.decisions.asked = vec![asking("r1", "shop", "to show who you trade with")];
    open.pushed();
    assert!(open.has("Waiting for your decision"));
    assert!(open.has("  shop asks to read profiles   (r: decide)"));
    assert_eq!(open.model.press("r", false), vec![]);
    assert_eq!(open.model.hint(), ASK_HINT);
    assert!(open.has("shop asks to read profiles"));
    assert!(open.has("  It says: to show who you trade with"));
    assert!(open.has("  It asked while you were in the app shop."));
    assert!(open.has("  d   Don't allow"));
    // Any other key does nothing here.
    assert_eq!(open.model.press("x", false), vec![]);
    assert_eq!(
        open.model.press("a", false),
        vec![Ask::Answer {
            id: "r1".to_string(),
            app: "shop".to_string(),
            allow: true
        }]
    );
    open.decisions.asked.clear();
    open.decisions.granted = vec![granted("shop", 1_700_000_000)];
    open.pushed();
    open.model.heard(Heard::Answered {
        app: "shop".to_string(),
        allow: true,
        result: Ok(()),
    });
    assert!(open.has("Your profile") && !open.has("Waiting for your decision"));
    assert!(open.has("▸ shop           since 2023-11-14"));
    assert_eq!(open.said().0, "shop may read profiles");
}

#[test]
fn a_request_the_view_is_brought_forward_for_shows_when_the_live_answer_has_it_and_goes_if_decided_elsewhere(
) {
    let mut open = Open::new();
    // Brought forward for r2; the answer that lists it has not come yet.
    open.model.present("r2");
    assert!(open.has("Your profile"));
    open.decisions.asked = vec![asking("r1", "shop", ""), asking("r2", "forum", "")];
    open.pushed();
    assert!(
        open.has("forum asks to read profiles"),
        "{:#?}",
        open.text()
    );
    assert!(!open.text().iter().any(|l| l.starts_with("  It says")));
    // Decided on another screen meanwhile: this one leaves by itself, and a key decides nothing.
    open.decisions.asked.remove(1);
    open.pushed();
    assert!(open.has("Your profile"));
    assert_eq!(open.model.hint(), HINT);
    assert_eq!(open.model.press("a", false), vec![]);
    // "d" on a request: the answer is no.
    assert_eq!(open.model.press("r", false), vec![]);
    assert_eq!(
        open.model.press("d", false),
        vec![Ask::Answer {
            id: "r1".to_string(),
            app: "shop".to_string(),
            allow: false
        }]
    );
}

#[test]
fn an_answer_that_does_not_say_what_was_asked_is_said_in_words_and_what_was_shown_stays() {
    let mut open = Open::new();
    let made = picture::begin(words("Alice", ""));
    picture::confirm(made, "alice", block(7));
    open.pushed();
    // The field failed (here: answered as to another app).
    let me = queries::me::Variables {}.request().unwrap();
    open.model.me(Ok(answer(
        Caller::App("shop".to_string()),
        &Decisions::default(),
        &me,
    )));
    assert_eq!(
        open.said(),
        (
            "this is for the Profiles app's own view".to_string(),
            Kind::Bad
        )
    );
    assert!(open.has("  Display name   Alice"));
    // The plugin has another schema than the view was built for.
    let mut other = me.clone();
    other[0] ^= 1;
    open.model
        .me(Ok(answer(Caller::Own, &Decisions::default(), &other)));
    assert_eq!(open.said().0, "Profiles was updated: open it again.");
    // The query ended.
    open.model.decisions(Err("the query ended".to_string()));
    assert_eq!(open.said(), ("the query ended".to_string(), Kind::Bad));
}

#[test]
fn the_apps_said_no_to_are_listed_with_their_dates_and_a_no_is_changed_where_it_is_listed() {
    let mut open = Open::new();
    // (None: no such heading.)
    assert!(!open.has("Apps you said no to"));
    open.decisions.granted = vec![granted("chat", 1_700_000_000)];
    open.decisions.declined = vec![
        granted("shop", 1_700_086_400),
        granted("forum", 1_700_172_800),
    ];
    open.pushed();
    assert!(open.has("Apps you said no to"));
    assert!(open.has("  shop           since 2023-11-15"));
    assert!(open.has("  forum          since 2023-11-16"));
    // On an app that may read, the keys that change a no do nothing.
    assert_eq!(open.model.hint(), HINT);
    assert_eq!(open.model.press("a", false), vec![]);
    assert_eq!(open.model.press("g", false), vec![]);
    // Down to the first app said no to: the line says what can be done, and the hint.
    assert_eq!(open.model.press("Down", false), vec![]);
    assert!(open.has("▸ shop           since 2023-11-15   (a: allow, g: ask me again)"));
    assert_eq!(open.model.hint(), DECLINED_HINT);
    // (A no is not a permission: there is nothing to stop.)
    assert_eq!(open.model.press("x", false), vec![]);
    // g: the no is forgotten, by the plugin's `ask_again`, for THAT app.
    assert_eq!(
        open.model.press("g", false),
        vec![Ask::AskAgain {
            app: "shop".to_string()
        }]
    );
    open.model.heard(Heard::AskedAgain {
        app: "shop".to_string(),
        result: Ok(()),
    });
    assert_eq!(
        open.said(),
        (
            "shop is asked about again the next time it wants to read profiles".to_string(),
            Kind::Good
        )
    );
    // (What is listed is what the live answer says: until it comes the line stays.)
    assert!(open.has("▸ shop           since 2023-11-15   (a: allow, g: ask me again)"));
    open.decisions.declined.remove(0);
    open.pushed();
    assert!(!open.text().iter().any(|l| l.contains("shop  ")));
    // The one that is left is pointed at now; a: it is let read after all.
    assert!(open.has("▸ forum          since 2023-11-16   (a: allow, g: ask me again)"));
    assert_eq!(
        open.model.press("a", false),
        vec![Ask::Grant {
            app: "forum".to_string()
        }]
    );
    open.model.heard(Heard::Granted {
        app: "forum".to_string(),
        result: Err("not-signed-in".to_string()),
    });
    assert_eq!(open.said(), ("not-signed-in".to_string(), Kind::Bad));
    open.model.heard(Heard::Granted {
        app: "forum".to_string(),
        result: Ok(()),
    });
    assert_eq!(
        open.said(),
        ("forum may read profiles".to_string(), Kind::Good)
    );
    // The last no is gone: the pointer is on an app that is listed, and the heading is gone.
    open.decisions.declined.clear();
    open.decisions.granted.push(granted("forum", 1_700_259_200));
    open.pushed();
    assert!(!open.has("Apps you said no to"));
    assert_eq!(open.model.hint(), HINT);
    assert!(open.has("▸ forum          since 2023-11-17"));
    // Pointing at a line of the list selects it, in either part.
    open.decisions.declined = vec![granted("shop", 1_700_086_400)];
    open.pushed();
    let rows = lines(&open.model).0;
    let shop = rows.iter().find(|r| r.text.contains("shop")).unwrap();
    assert_eq!(shop.hit.as_deref(), Some("row:2"));
    assert_eq!(open.model.press("row:2", false), vec![]);
    assert_eq!(open.model.hint(), DECLINED_HINT);
}

#[test]
fn a_picture_is_chosen_with_one_key_and_the_view_is_told_only_what_became_of_it() {
    let mut open = Open::new();
    picture::confirm(picture::begin(words("Alice", "")), "alice", block(1));
    open.pushed();
    // No picture yet: the line says how to choose one, and what a picture is.
    assert!(open.has(NO_PICTURE));
    let rows = lines(&open.model).0;
    let line = rows
        .iter()
        .find(|r| r.text.starts_with("  Picture"))
        .unwrap();
    assert_eq!(line.hit.as_deref(), Some("c"));
    assert!(HINT.contains("c choose a picture"));
    // c: the plugin is asked to have the user choose; nothing else is asked, and the view holds no byte of a file.
    assert_eq!(open.model.press("c", false), vec![Ask::ChoosePicture]);
    // Nothing chosen.
    open.model.heard(Heard::PictureChosen(Ok(false)));
    assert_eq!(open.said(), ("No file was chosen".to_string(), Kind::Good));
    // A file that is no picture, or is too large: the plugin's own words.
    for why in [
        "That file is not a picture: a picture is a PNG, JPEG, WebP or GIF image.",
        "That file is 3412 KiB: a picture is at most 100 KiB.",
    ] {
        assert_eq!(open.model.press("c", false), vec![Ask::ChoosePicture]);
        // (What was said before is cleared when the key is pressed.)
        assert_eq!(open.said(), (String::new(), Kind::Good));
        open.model.heard(Heard::PictureChosen(Err(Error::new(why))));
        assert_eq!(open.said(), (why.to_string(), Kind::Bad));
    }
    // Set: said, and the line changes when the live answer says there is one.
    assert_eq!(open.model.press("c", false), vec![Ask::ChoosePicture]);
    open.model.heard(Heard::PictureChosen(Ok(true)));
    assert_eq!(
        open.said(),
        ("Your picture was set".to_string(), Kind::Good)
    );
    assert!(open.has(NO_PICTURE));
    picture::confirm(
        picture::begin(Change {
            picture: Some(PictureChange::Set {
                content_type: "image/png".to_string(),
                image: vec![1, 2, 3],
            }),
            ..Change::default()
        }),
        "alice",
        block(2),
    );
    open.pushed();
    assert!(open.has(A_PICTURE));
    // While a field is typed into, c is a letter.
    assert_eq!(open.model.press("e", false), vec![]);
    assert_eq!(open.model.press("c", false), vec![]);
    assert_eq!(open.model.hint(), EDIT_HINT);
}

#[test]
fn a_save_refused_because_the_account_is_out_of_fuel_is_said_in_plain_words_and_what_came_is_one_dim_line_under_them(
) {
    let mut open = Open::new();
    // The three that send a transaction, alike.
    for (what, heard) in [
        ("the words saved", Heard::Saved(Err(out_of_fuel()))),
        (
            "a picture taken away",
            Heard::PictureRemoved(Err(out_of_fuel())),
        ),
        ("a picture chosen", Heard::PictureChosen(Err(out_of_fuel()))),
    ] {
        open.model.heard(heard);
        let end = open.end();
        // The plain sentence, and the client's own is not on that line.
        assert_eq!(end[0], (format!("  {NO_FUEL}"), Kind::Bad), "{what}");
        // Under it, and the last line of the screen.
        assert_eq!(end[1..], under(), "{what}");
    }
}

#[test]
fn any_other_refusal_of_a_save_is_shown_as_it_came_with_nothing_under_it() {
    let mut open = Open::new();
    for refusal in [
        // The chain refused it for another reason: the service's sentence.
        Error::of(kind::CHAIN, "the name is too long"),
        // The plugin's own sentence (no kind).
        Error::new("nothing was changed: there is nothing to save"),
    ] {
        open.model.heard(Heard::Saved(Err(refusal.clone())));
        assert_eq!(
            open.end(),
            vec![(format!("  {}", refusal.text()), Kind::Bad)],
            "{refusal}"
        );
    }
}

#[test]
fn the_words_do_not_make_a_refusal_one_for_want_of_fuel_the_kind_does() {
    let mut open = Open::new();
    for refusal in [
        // The resource service's own words, as a refusal of the chain.
        Error::of(kind::CHAIN, "alice has insufficient resource balance"),
        // The client's sentence under the kind chain, and under none.
        Error::of(kind::CHAIN, THE_CLIENTS),
        Error::new(THE_CLIENTS),
        // The kind's own word, but not in front.
        Error::new(format!(
            "the other app said: {}",
            failure(kind::OUT_OF_FUEL, THE_CLIENTS)
        )),
    ] {
        open.model.heard(Heard::Saved(Err(refusal.clone())));
        assert_eq!(
            open.end(),
            vec![(format!("  {}", refusal.text()), Kind::Bad)],
            "{refusal}"
        );
    }
}

#[test]
fn what_was_said_of_a_refusal_for_want_of_fuel_goes_with_the_next_thing_said_or_asked_for() {
    let mut open = Open::new();
    // (A profile with a picture: p has something to take away.)
    picture::confirm(picture::begin(words("Alice", "")), "alice", block(1));
    picture::confirm(
        picture::begin(Change {
            picture: Some(PictureChange::Set {
                content_type: "image/png".to_string(),
                image: vec![1, 2, 3],
            }),
            ..Change::default()
        }),
        "alice",
        block(2),
    );
    open.pushed();
    let refused = |open: &mut Open| {
        open.model.heard(Heard::Saved(Err(out_of_fuel())));
        assert_eq!(open.end()[1..], under());
    };
    // Something else is said: the line under does not stay.
    refused(&mut open);
    open.model.heard(Heard::Saved(Ok(())));
    assert_eq!(open.end(), vec![("  Saved".to_string(), Kind::Good)]);
    // Something new is asked for: nothing is said any more.
    let nothing = vec![("  ".to_string(), Kind::Good)];
    refused(&mut open);
    open.model.press("c", false);
    assert_eq!(open.end(), nothing, "a picture is chosen");
    refused(&mut open);
    open.model.press("p", false);
    assert_eq!(open.end(), nothing, "the picture is taken away");
    refused(&mut open);
    open.model.press("e", false);
    open.model.press("Enter", false);
    assert_eq!(open.end(), nothing, "the words are saved");
    refused(&mut open);
    open.model.present("r9");
    assert_eq!(open.end(), nothing, "the view is brought forward");
}

#[test]
fn a_refusal_for_want_of_fuel_heard_while_a_request_is_decided_is_said_on_that_screen_the_same_way()
{
    let mut open = Open::new();
    open.decisions.asked = vec![asking("r1", "shop", "")];
    open.pushed();
    open.model.press("r", false);
    open.model.heard(Heard::Saved(Err(out_of_fuel())));
    // The end of the screen that asks: its last choice, then what is said.
    let text = open.text();
    assert_eq!(
        text[text.len() - 4..],
        [
            "  d   Don't allow".to_string(),
            String::new(),
            format!("  {NO_FUEL}"),
            format!("  {THE_CLIENTS}")
        ]
    );
}
