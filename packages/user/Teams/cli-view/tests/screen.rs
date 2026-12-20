//! The terminal view with no client and no chain: it is given a size and
//! keys by hand, its app's plugin is PLAYED here (teams in memory), and the
//! frames it draws are read back as text.

use psibase_client_plugin::envelope::{Envelope, ERROR, HOST, OK};
use psibase_client_plugin::rt::testing as client;
use psibase_client_plugin::term::{Frame, Key};
use teams_cli_view::__dispatcher as view;
use teams_client_api::{api::args, Channel, Line, Person, Picture, Reaction, Team, TeamRef};

/// The app the view is opened for. Deliberately not "teams": the view must
/// work under whatever account the app is deployed on.
const PLUGIN: &str = "our-chat";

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
        .map(|row| row.into_iter().collect::<String>().trim_end().to_string())
        .collect::<Vec<_>>()
        .join("\n")
}

/// The plugin, played.
#[derive(Default)]
struct Played {
    teams: Vec<Team>,
    /// (team, conversation) and its lines.
    lines: Vec<((String, String), Vec<Line>)>,
    asked: Vec<String>,
    /// How far the view said the person has seen a conversation (`mark_read`): "team conversation line".
    seen: Vec<String>,
    /// The teams whose names were asked for (`names`): until then the plugin answers a team's people by their
    /// accounts, as the real one does.
    named: Vec<String>,
    refuse: Option<String>,
    hint: String,
    quit: bool,
    screen: String,
}

fn line(id: &str, author: &str, words: &str) -> Line {
    Line {
        id: id.to_string(),
        author: author.to_string(),
        text: words.to_string(),
        ..Default::default()
    }
}

fn fractally() -> Played {
    let person = |account: &str, name: &str| Person {
        account: account.to_string(),
        name: name.to_string(),
    };
    let channel = |id: &str| Channel {
        id: id.to_string(),
        name: id.to_string(),
        about: String::new(),
    };
    let mut green = line("m1", "alice", "The build is green.");
    green.pictures = vec![Picture {
        name: "dot.png".to_string(),
        ..Default::default()
    }];
    green.reactions = vec![Reaction {
        emoji: "🎉".to_string(),
        by: vec!["bob".to_string()],
    }];
    green.thread_count = 2;
    let mut answer = line("m2", "bob", "Thanks @alice for that");
    answer.parent = "m1".to_string();
    answer.also = true;
    Played {
        teams: vec![Team {
            id: "t1".to_string(),
            name: "Fractally".to_string(),
            people: vec![person("alice", "Alice Ng"), person("bob", "bob")],
            channels: vec![channel("general"), channel("dev")],
            direct: vec!["bob".to_string()],
            unread_from: vec![],
        }],
        lines: vec![
            (
                ("t1".to_string(), "general".to_string()),
                vec![line("m0", "alice", "Welcome to the team.")],
            ),
            (("t1".to_string(), "dev".to_string()), vec![green, answer]),
            (
                ("t1".to_string(), "@bob".to_string()),
                vec![line("m3", "bob", "Between the two of us.")],
            ),
        ],
        ..Default::default()
    }
}

impl Played {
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
        let changes = matches!(envelope.method.as_str(), "send" | "create_team" | "join");
        if changes {
            if let Some(refusal) = self.refuse.take() {
                client::reply(view, envelope.request, ERROR, psio::to_pssz(&refusal));
                return;
            }
        }
        let body = match envelope.method.as_str() {
            "teams" => psio::to_pssz(
                &self
                    .teams
                    .iter()
                    .map(|t| TeamRef {
                        id: t.id.clone(),
                        name: t.name.clone(),
                    })
                    .collect::<Vec<_>>(),
            ),
            "refresh" => {
                let a: args::refresh = psio::from_pssz(&envelope.body).unwrap();
                self.asked.push(format!("refresh {}", a.team));
                psio::to_pssz(&false)
            }
            "names" => {
                let a: args::names = psio::from_pssz(&envelope.body).unwrap();
                self.named.push(a.team);
                psio::to_pssz(&true)
            }
            "team" => {
                let a: args::team = psio::from_pssz(&envelope.body).unwrap();
                let mut team = self.teams.iter().find(|t| t.id == a.team).cloned();
                if let Some(team) = team.as_mut().filter(|t| !self.named.contains(&t.id)) {
                    for person in &mut team.people {
                        person.name = person.account.clone();
                    }
                }
                psio::to_pssz(&team)
            }
            "lines" => {
                let a: args::lines = psio::from_pssz(&envelope.body).unwrap();
                psio::to_pssz(
                    &self
                        .lines
                        .iter()
                        .find(|(at, _)| *at == (a.team.clone(), a.conversation.clone()))
                        .map(|(_, lines)| lines.clone())
                        .unwrap_or_default(),
                )
            }
            "mark_read" => {
                let a: args::mark_read = psio::from_pssz(&envelope.body).unwrap();
                self.seen
                    .push(format!("{} {} {}", a.team, a.conversation, a.line));
                psio::to_pssz(&true)
            }
            "send" => {
                let a: args::send = psio::from_pssz(&envelope.body).unwrap();
                self.asked.push(format!(
                    "send {} {} [{}] mentions {:?}",
                    a.team, a.conversation, a.message.text, a.message.mentions
                ));
                let at = (a.team.clone(), a.conversation.clone());
                let new = line("new", "alice", &a.message.text);
                match self.lines.iter_mut().find(|(known, _)| *known == at) {
                    Some((_, lines)) => lines.push(new),
                    None => self.lines.push((at, vec![new])),
                }
                psio::to_pssz(&"new".to_string())
            }
            "create_team" => {
                let a: args::create_team = psio::from_pssz(&envelope.body).unwrap();
                self.asked.push(format!("create_team {}", a.name));
                self.teams.push(Team {
                    id: "t9".to_string(),
                    name: a.name,
                    channels: vec![Channel {
                        id: "general".to_string(),
                        name: "general".to_string(),
                        about: String::new(),
                    }],
                    ..Default::default()
                });
                psio::to_pssz(&"t9".to_string())
            }
            "join" => {
                let a: args::join = psio::from_pssz(&envelope.body).unwrap();
                self.asked.push(format!("join {}", a.inviter));
                psio::to_pssz(&"t1".to_string())
            }
            other => panic!("the view asked its plugin for {other}"),
        };
        client::reply(view, envelope.request, OK, body);
    }

    /// Opens the view at 80x20.
    fn open(self) -> Played {
        self.open_as("alice")
    }

    /// The same, with `user` signed in.
    fn open_as(mut self, user: &str) -> Played {
        client::reset();
        client::login(view, user, PLUGIN, "c0ffee");
        client::request(view, HOST, 0, "resize", psio::to_pssz(&(80u16, 20u16)));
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

    fn keys(&mut self, text: &str) {
        for ch in text.chars() {
            self.key(&ch.to_string());
        }
    }
}

#[test]
fn with_no_team_it_offers_to_make_or_join_one() {
    let played = Played::default().open();
    assert!(
        played.screen.contains("You are in no team yet."),
        "{}",
        played.screen
    );
    assert_eq!(played.hint, "n new team   J join a team   Esc leave");
}

#[test]
fn a_team_opens_in_its_first_channel_with_people_named_as_profiles_names_them() {
    let played = fractally().open();
    assert_eq!(
        played.asked,
        ["refresh t1"],
        "the members' files are read once as the view opens"
    );
    for words in [
        "Fractally",
        "▸ # general",
        "  # dev",
        "  bob",
        "Alice Ng",
        "  Welcome to the team.",
    ] {
        assert!(
            played.screen.contains(words),
            "no {words:?} in\n{}",
            played.screen
        );
    }
    assert!(
        !played.screen.contains("The build is green."),
        "a line of another channel is shown:\n{}",
        played.screen
    );
}

#[test]
fn down_opens_the_next_conversation_with_its_pictures_reactions_and_threads_said() {
    let mut played = fractally().open();
    played.key("Down");
    for words in [
        "▸ # dev",
        "  The build is green.",
        "[picture: dot.png]",
        "🎉",
        "1   2 replies",
        "bob  replied in a thread",
        "  Thanks @alice for that",
    ] {
        assert!(
            played.screen.contains(words),
            "no {words:?} in\n{}",
            played.screen
        );
    }
    assert!(
        !played.screen.contains("Welcome to the team."),
        "{}",
        played.screen
    );
    played.key("Down");
    assert!(
        played.screen.contains("▸ bob") && played.screen.contains("Between the two of us."),
        "{}",
        played.screen
    );
    played.key("Down");
    assert!(
        played.screen.contains("▸ bob"),
        "the arrow left the list:\n{}",
        played.screen
    );
}

#[test]
fn the_view_says_how_far_the_person_has_seen_the_conversation_it_shows() {
    // (Signed in under a name that fits an account number, and under one that does not. A view keeps what
    // it shows for as long as its thread lives: each is a new one, on a thread of its own.)
    for user in ["alice-4821", "alexandra-whitfield-4821"] {
        let play = move || {
            let mut played = fractally().open_as(user);
            // The newest line it drew of the conversation that is open; nothing of a conversation that is not.
            assert_eq!(played.seen, ["t1 general m0"]);
            played.key("Down");
            assert_eq!(played.seen[1..], ["t1 dev m2"]);
            played.key("Down");
            assert_eq!(played.seen[2..], ["t1 @bob m3"]);
            // A conversation with nothing in it: nothing was seen.
            played.key("n");
            played.keys("Garden club");
            played.key("Enter");
            assert!(
                played.screen.starts_with("Garden club"),
                "{}",
                played.screen
            );
            assert_eq!(played.seen.len(), 3);
        };
        assert!(
            std::thread::spawn(play).join().is_ok(),
            "signed in as {user}"
        );
    }
}

#[test]
fn a_typed_line_is_sent_to_the_open_conversation_with_the_teammates_it_names() {
    let mut played = fractally().open();
    played.key("Down");
    played.key("Enter");
    assert_eq!(played.hint, "Enter done   Esc cancel");
    played.keys("Well done @alice, not @bobby");
    assert!(
        played
            .screen
            .contains("Message: Well done @alice, not @bobby"),
        "{}",
        played.screen
    );
    played.key("Enter");
    assert_eq!(
        played.asked[1..],
        ["send t1 dev [Well done @alice, not @bobby] mentions [\"alice\"]"]
    );
    assert!(
        played.screen.contains("  Well done @alice, not @bobby"),
        "{}",
        played.screen
    );
    assert!(!played.screen.contains("Message:"), "{}", played.screen);
}

#[test]
fn escape_while_typing_sends_nothing_and_does_not_leave() {
    let mut played = fractally().open();
    played.key("Enter");
    played.keys("Hello");
    played.key("Esc");
    assert_eq!(played.asked, ["refresh t1"]);
    assert!(!played.quit);
    played.key("Esc");
    assert!(played.quit);
}

#[test]
fn a_refusal_is_shown_in_the_plugins_words_and_the_conversation_stays() {
    let mut played = fractally().open();
    played.refuse = Some("you have no room left in your files".to_string());
    played.key("Enter");
    played.keys("Hello");
    played.key("Enter");
    assert!(
        played
            .screen
            .contains("you have no room left in your files"),
        "{}",
        played.screen
    );
    assert!(
        played.screen.contains("Welcome to the team."),
        "{}",
        played.screen
    );
}

#[test]
fn n_makes_a_team_and_opens_it_and_j_joins_from_the_account_typed() {
    let mut played = fractally().open();
    played.key("n");
    played.keys("Garden club");
    played.key("Enter");
    assert_eq!(played.asked[1..], ["create_team Garden club"]);
    assert!(
        played.screen.starts_with("Garden club") && played.screen.contains("team 2 of 2"),
        "the new team is not the one open:\n{}",
        played.screen
    );
    assert!(
        played.screen.contains("Garden club is made."),
        "{}",
        played.screen
    );
    played.key("J");
    played.keys("carol");
    played.key("Enter");
    assert_eq!(played.asked[2..], ["join carol"]);
}

#[test]
fn an_account_typed_to_join_from_is_shown_in_its_form_as_it_is_typed() {
    let mut played = fractally().open();
    played.key("J");
    played.keys(" @Carol Jens!");
    assert!(
        played.screen.contains("caroljens") && !played.screen.contains("Carol"),
        "the line being typed is not in an account's form:\n{}",
        played.screen
    );
    played.key("Enter");
    assert_eq!(played.asked[1..], ["join caroljens"]);
}

#[test]
fn a_change_of_how_long_messages_are_kept_is_drawn_as_a_line_of_its_own() {
    let mut played = fractally();
    played
        .lines
        .iter_mut()
        .find(|((_, conversation), _)| conversation == "general")
        .expect("the conversation the view opens in")
        .1
        .push(Line {
            id: "k1".to_string(),
            author: "alice".to_string(),
            history_days: Some(30),
            ..Default::default()
        });
    let played = played.open();
    assert!(
        played.screen.contains("Alice Ng set history to 30 days"),
        "{}",
        played.screen
    );
}
