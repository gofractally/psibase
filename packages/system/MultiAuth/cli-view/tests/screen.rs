//! The screen of Shared accounts on a terminal, as lines: what is in which
//! group, what `a` would approve, and that "not read" is never "nothing".

use auth_multi_cli_view::*;
use auth_multi_client_api::{Act, Approval, Proposal, Record};

fn proposal(id: u64, proposer: &str, approved: &[&str], can: &[&str], complete: bool) -> Proposal {
    Proposal {
        id,
        account: "larimerllc".to_string(),
        proposer: proposer.to_string(),
        reason: format!("reason {id}"),
        approved: approved
            .iter()
            .map(|m| Approval {
                member: m.to_string(),
                when: String::new(),
            })
            .collect(),
        can_still_approve: can.iter().map(|m| m.to_string()).collect(),
        approvals: approved.len() as u32,
        approvals_needed: 2,
        complete,
        proposed: "2026-12-14T02:15:00Z".to_string(),
        expires: "2026-12-21T02:15:00Z".to_string(),
        actions: vec![Act {
            sender: "larimerllc".to_string(),
            service: "union-vote".to_string(),
            method: "vote".to_string(),
            data: vec![1, 2, 3, 4, 5],
        }],
        ..Proposal::default()
    }
}

fn model(open: Vec<Proposal>) -> Model {
    Model {
        user: "bob".to_string(),
        accounts: Some(vec![Account {
            name: "larimerllc".to_string(),
            level: "approve".to_string(),
            via: String::new(),
            record: Ok(Some(Record {
                approvals_needed: 2,
                approvers: 3,
                control_needed: 3,
                lifetime: 604_800,
                ..Record::default()
            })),
            open: Ok(open),
        }]),
        ..Model::default()
    }
}

fn three() -> Vec<Proposal> {
    vec![
        // (In the service's order, which is not the screen's.)
        proposal(7, "bob", &["bob"], &["alice", "carol"], false),
        proposal(8, "alice", &["alice", "carol"], &[], true),
        proposal(9, "alice", &["alice"], &["bob", "carol"], false),
    ]
}

fn text(m: &Model) -> String {
    lines(m).join("\n")
}

#[test]
fn proposals_are_shown_in_three_groups_waiting_for_you_first() {
    let m = model(three());
    let shown_ids: Vec<u64> = shown(&m).iter().map(|p| p.id).collect();
    assert_eq!(shown_ids, vec![9, 8, 7]);
    let all = text(&m);
    let at = |needle: &str| {
        all.find(needle)
            .unwrap_or_else(|| panic!("no {needle:?} in:\n{all}"))
    };
    assert!(at("Waiting for you") < at("    9  union-vote · vote"));
    assert!(at("    9  union-vote · vote") < at("Ready to send"));
    assert!(at("Ready to send") < at("    8  union-vote · vote"));
    assert!(at("    8  union-vote · vote") < at("Waiting for others"));
    assert!(at("Waiting for others") < at("    7  union-vote · vote"));
    assert!(all.contains("Shared accounts: bob"));
    assert!(all.contains("larimerllc   you approve and propose; 2 of its 3 approvers must approve"));
    assert!(all.contains("proposed by alice   1 of 2 approvals"));
    assert!(all.contains("proposed by you   1 of 2 approvals"));
    assert!(all.contains("\"reason 9\""));
    // The send is not this terminal's, and the screen says where it is done.
    assert!(all.contains("a terminal cannot send for an account yet"));
    assert!(all.contains("Live data from this network."));
    // The first shown is the one selected.
    assert!(all.contains("  >    9  union-vote"));
    assert!(!all.contains("  >    8"));
}

#[test]
fn a_approves_only_what_still_waits_for_you() {
    let mut m = model(three());
    assert_eq!(to_approve(&m), Ok(9));
    m.selected = 1;
    assert_eq!(
        to_approve(&m).unwrap_err(),
        "Proposal 8 has the approvals it needs; it waits to be sent."
    );
    m.selected = 2;
    assert_eq!(
        to_approve(&m).unwrap_err(),
        "You have approved proposal 7 already."
    );
    m.selected = 3;
    assert_eq!(
        to_approve(&m).unwrap_err(),
        "There is no proposal to approve."
    );
    // A viewer's: nobody's approval of theirs is asked.
    let mut other = model(vec![proposal(4, "alice", &["alice"], &["carol"], false)]);
    other.user = "dave".to_string();
    assert_eq!(
        to_approve(&other).unwrap_err(),
        "Proposal 4 is not yours to approve."
    );
    assert_eq!(
        to_approve(&model(vec![])).unwrap_err(),
        "There is no proposal to approve."
    );
}

#[test]
fn the_plumbings_words_are_behind_details() {
    let mut m = model(three());
    let plain = text(&m);
    for word in [
        "auth service",
        "auth-multi",
        "union-vote::vote",
        "bytes",
        "2026-12-21",
    ] {
        assert!(
            !plain.contains(word),
            "{word:?} is shown without Details:\n{plain}"
        );
    }
    m.details = true;
    let all = text(&m);
    assert!(all.contains("action union-vote::vote sent by larimerllc, 5 bytes of arguments"));
    assert!(all.contains("open until 2026-12-21T02:15:00Z"));
    assert!(all.contains("Governed by auth service auth-multi; 3 to change who controls it; a proposal stays open 604800 seconds"));
}

#[test]
fn not_read_is_never_shown_as_nothing() {
    let nobody = Model::default();
    assert!(text(&nobody).contains("Nobody is signed in in this terminal."));
    let reading = Model {
        user: "bob".to_string(),
        ..Model::default()
    };
    assert!(text(&reading).contains("Reading your shared accounts…"));
    assert!(!text(&reading).contains("You share no account."));
    let failed = Model {
        user: "bob".to_string(),
        failed: Some("the node did not answer".to_string()),
        ..Model::default()
    };
    assert!(
        text(&failed).contains("! Your shared accounts could not be read: the node did not answer")
    );
    assert!(!text(&failed).contains("You share no account."));
    let none = Model {
        user: "bob".to_string(),
        accounts: Some(vec![]),
        ..Model::default()
    };
    assert!(text(&none).contains("You share no account."));

    let mut refused = model(vec![]);
    assert!(text(&refused).contains("Nothing is waiting."));
    refused.accounts.as_mut().unwrap()[0].open = Err("not authorized".to_string());
    refused.accounts.as_mut().unwrap()[0].record = Ok(None);
    let all = text(&refused);
    assert!(all.contains("! Its proposals could not be read: not authorized"));
    assert!(!all.contains("Nothing is waiting."));
    assert!(all.contains("its rule is not shown to you"));
}

/// THE FAULT: a rule that could not be read said as one the service does
/// not show to this person (the two were one value, and a failed read was
/// dropped into it), or said as nothing at all; and the other way, a rule
/// that is not shown said as a failure.
#[test]
fn a_rule_that_could_not_be_read_is_a_failure_in_its_words_and_never_not_shown() {
    let mut m = model(vec![]);
    m.accounts.as_mut().unwrap()[0].name = "acme".to_string();
    m.accounts.as_mut().unwrap()[0].record =
        Err("the node did not say which code checks a key (503): busy".to_string());
    let all = text(&m);
    assert!(
        all.contains(
            "! Its rule could not be read: the node did not say which code checks a key (503): busy"
        ),
        "{all}"
    );
    assert!(!all.contains("not shown to you"), "{all}");
    // The account's own line says who the person is to it, and no rule.
    assert!(all.contains("acme   you approve and propose\n"), "{all}");
    // What is true of the proposals is still said: they were read.
    assert!(all.contains("Nothing is waiting."), "{all}");
    // Details has no numbers of a rule that was not read.
    m.details = true;
    assert!(
        !text(&m).contains("Governed by auth service"),
        "{}",
        text(&m)
    );

    // Not shown to this person: said as that, and not as a failure.
    m.details = false;
    m.accounts.as_mut().unwrap()[0].record = Ok(None);
    let all = text(&m);
    assert!(
        all.contains("acme   you approve and propose; its rule is not shown to you"),
        "{all}"
    );
    assert!(!all.contains("could not be read"), "{all}");
}

#[test]
fn a_role_through_another_says_so_and_what_was_done_is_said() {
    let mut m = model(three());
    m.accounts.as_mut().unwrap()[0].via = "partners".to_string();
    m.accounts.as_mut().unwrap()[0].level = "view".to_string();
    m.said = Some("You approved proposal 9. It still needs others.".to_string());
    let all = text(&m);
    assert!(all.contains("larimerllc   you may look (through partners); 2 of its 3"));
    assert!(all.contains("! You approved proposal 9. It still needs others."));
}

/// A method is a number, and the plugin answers the text of it: `#` and 13
/// characters for a method with a long name (gofractally/psibase#2718 item 8).
/// That is no name: the line says the service alone, and the number is
/// said where the action is shown whole, behind Details.
#[test]
fn an_action_whose_methods_number_gives_no_name_is_said_by_its_service_alone() {
    let mut p = proposal(9, "alice", &["alice"], &["bob"], false);
    p.actions[0].method = "#jnt2tw77jegaz".to_string();
    assert_eq!(what(&p), "union-vote");
    p.actions.push(p.actions[0].clone());
    assert_eq!(what(&p), "union-vote and 1 more");
    let mut m = model(vec![p]);
    m.details = true;
    assert!(text(&m).contains("action union-vote::#jnt2tw77jegaz sent by larimerllc"));
}

#[test]
fn several_actions_are_counted_and_none_is_said() {
    let mut p = proposal(1, "alice", &["alice"], &["bob"], false);
    assert_eq!(what(&p), "union-vote · vote");
    p.actions.push(p.actions[0].clone());
    p.actions.push(p.actions[0].clone());
    assert_eq!(what(&p), "union-vote · vote and 2 more");
    p.actions.clear();
    assert_eq!(what(&p), "nothing");
}

#[test]
fn what_public_opens_is_said_with_the_account_and_with_the_proposal_not_behind_details() {
    const MEANS: &str = "Anyone signed in can see everything a member with View sees, in every app: balances, files, messages. It is meant for an audit. Whoever looks pays for their own reading.";
    // A proposal whose record would be public: the caution is under it, with Details off.
    let mut p = proposal(7, "alice", &["alice"], &["bob", "carol"], false);
    p.cautions = vec![format!("larimerllc would be public. {MEANS}")];
    let m = model(vec![p]);
    assert!(!m.details);
    let screen = text(&m);
    assert!(
        screen.contains(&format!("        ! larimerllc would be public. {MEANS}")),
        "{screen}"
    );
    // An account that is not public says nothing of it; one that is says the whole sentence.
    assert!(!screen.contains("  Public."));
    let mut m = model(vec![]);
    m.accounts.as_mut().unwrap()[0]
        .record
        .as_mut()
        .unwrap()
        .as_mut()
        .unwrap()
        .public = true;
    assert!(
        text(&m).contains(&format!("  Public. {MEANS}")),
        "{}",
        text(&m)
    );
}

/// The person is the member with their NUMBER (gofractally/psibase#2718
/// item 8): the host says who is signed in by name, and the service says a
/// member whose name does not fit the number as the text of the number
/// (`#` and 13 characters). They are one account.
#[test]
fn a_person_whose_name_the_service_says_as_a_number_is_that_member() {
    // tkbznonku, as the service says them.
    let (person, said) = ("tkbznonku", "#lahl5g6q6hxia");
    let waiting = proposal(9, "alice", &["alice"], &[said, "carol"], false);
    let mut theirs = proposal(7, said, &[said], &["alice"], false);
    theirs.reason = "rent for May".to_string();
    let mut m = model(vec![theirs, waiting]);
    m.user = person.to_string();
    // What they may still approve is for them, first; their own approval is not asked again.
    assert_eq!(shown(&m).iter().map(|p| p.id).collect::<Vec<_>>(), [9, 7]);
    // What they proposed is said as theirs.
    assert!(text(&m).contains("proposed by you"), "{}", text(&m));
    // `a` on the one they approved says so.
    m.selected = 1;
    assert_eq!(
        to_approve(&m),
        Err("You have approved proposal 7 already.".to_string())
    );
}

// ---------------------------------------------------------------------
// THE NAMES OF THE SCREEN (gofractally/psibase#2718 item 8). The plugin's
// reads say an account as the service does: the text of its number, which
// for a name that does not fit the number is `#` and 13 characters and is
// no name. The view has the plugin name them (`names`): EVERY such
// account of the screen in ONE asking, each once, for each read of the
// screen; none where every account's number gives its name. What is whose
// is still told by number.
//
// The view is run here with no client and no chain: it is given a size
// and keys by hand, its app's plugin is PLAYED, and the frame it draws is
// read back as text.

mod played {
    use auth_multi_cli_view::__dispatcher as view;
    use auth_multi_client_api::{api::args, Act, Approval, Proposal, Record, Shared};
    use psibase_client_plugin::envelope::{Envelope, ERROR, HOST, OK};
    use psibase_client_plugin::rt::testing as client;
    use psibase_client_plugin::term::{Frame, Key};
    use psibase_client_plugin::AccountNumber;

    const PLUGIN: &str = "auth-multi";
    /// An account, a person and a service whose names do not fit their numbers.
    const TEAM: &str = "our-team-of-2026-treasur";
    const PERSON: &str = "tkbznonku";
    const SERVICE: &str = "abcdefghijklmnopqrstuvwx";

    /// An account as the service says it: the text of its number.
    fn said(name: &str) -> String {
        AccountNumber::from_text(name).unwrap().text()
    }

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
        user: String,
        shared: Vec<Shared>,
        /// The open proposals of an account, by the text the view asks with.
        open: Vec<(String, Vec<Proposal>)>,
        /// What the plugin calls an account it is handed as the text of a
        /// number; one that is not here is answered as it came.
        called: Vec<(String, String)>,
        /// `names` fails with these words.
        names_fail: Option<String>,
        /// `record` fails with these words.
        record_fail: Option<String>,
        /// Every asking for names: the texts, as asked.
        named: Vec<Vec<String>>,
        screen: String,
    }

    fn proposal(id: u64, account: &str, proposer: &str, can: &[&str], service: &str) -> Proposal {
        Proposal {
            id,
            account: account.to_string(),
            proposer: proposer.to_string(),
            approved: vec![Approval {
                member: proposer.to_string(),
                when: String::new(),
            }],
            can_still_approve: can.iter().map(|m| m.to_string()).collect(),
            approvals: 1,
            approvals_needed: 2,
            actions: vec![Act {
                sender: account.to_string(),
                service: service.to_string(),
                method: "vote".to_string(),
                data: vec![1, 2, 3, 4, 5],
            }],
            ..Proposal::default()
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
                    if envelope.to == HOST {
                        match envelope.method.as_str() {
                            "frame" => {
                                self.screen =
                                    text(&psio::from_pssz::<(Frame,)>(&envelope.body).unwrap().0)
                            }
                            "hint" => {}
                            other => panic!("the view asked the client for {other}"),
                        }
                        continue;
                    }
                    assert_eq!(envelope.to, PLUGIN, "a view asks its own app's plugin");
                    self.answer(&envelope);
                }
            }
            panic!("the view never came to rest");
        }

        fn answer(&mut self, envelope: &Envelope) {
            let body = match envelope.method.as_str() {
                "shared" => psio::to_pssz(&self.shared),
                "record" => {
                    if let Some(why) = &self.record_fail {
                        client::reply(view, envelope.request, ERROR, psio::to_pssz(why));
                        return;
                    }
                    psio::to_pssz(&Some(Record {
                        approvals_needed: 2,
                        approvers: 3,
                        ..Record::default()
                    }))
                }
                "proposals_of" => {
                    let a: args::proposals_of = psio::from_pssz(&envelope.body).unwrap();
                    psio::to_pssz(
                        &self
                            .open
                            .iter()
                            .find(|(account, _)| *account == a.account)
                            .map(|(_, open)| open.clone())
                            .unwrap_or_default(),
                    )
                }
                "names" => {
                    let a: args::names = psio::from_pssz(&envelope.body).unwrap();
                    self.named.push(a.accounts.clone());
                    if let Some(why) = &self.names_fail {
                        client::reply(view, envelope.request, ERROR, psio::to_pssz(why));
                        return;
                    }
                    let names: Vec<String> = a
                        .accounts
                        .iter()
                        .map(|text| {
                            self.called
                                .iter()
                                .find(|(number, _)| number == text)
                                .map_or_else(|| text.clone(), |(_, name)| name.clone())
                        })
                        .collect();
                    psio::to_pssz(&names)
                }
                other => panic!("the view asked its plugin for {other}"),
            };
            client::reply(view, envelope.request, OK, body);
        }

        /// Opens the view, wide enough that no line of it is folded.
        fn open(mut self) -> Played {
            client::reset();
            client::login(view, &self.user, PLUGIN, "c0ffee");
            client::request(view, HOST, 0, "resize", psio::to_pssz(&(200u16, 40u16)));
            self.serve();
            self
        }

        fn key(&mut self, code: &str) {
            let key = Key {
                code: code.to_string(),
                ctrl: false,
                alt: false,
            };
            client::request(view, HOST, 0, "key", psio::to_pssz(&(key,)));
            self.serve();
        }
    }

    /// alice shares the team, and larimerllc through it. Somebody whose
    /// name does not fit their number proposed in both; what the team
    /// would send is a service's whose name does not fit either.
    fn shares() -> Played {
        let shared = |account: &str, level: &str, via: &str| Shared {
            account: account.to_string(),
            level: level.to_string(),
            via: via.to_string(),
            ..Shared::default()
        };
        Played {
            user: "alice".to_string(),
            shared: vec![
                shared(&said(TEAM), "approve", ""),
                shared("larimerllc", "view", &said(TEAM)),
            ],
            open: vec![
                (
                    said(TEAM),
                    vec![proposal(
                        9,
                        &said(TEAM),
                        &said(PERSON),
                        &["alice", "carol"],
                        &said(SERVICE),
                    )],
                ),
                (
                    "larimerllc".to_string(),
                    vec![proposal(
                        4,
                        "larimerllc",
                        &said(PERSON),
                        &["carol"],
                        "union-vote",
                    )],
                ),
            ],
            called: [TEAM, PERSON, SERVICE]
                .map(|name| (said(name), name.to_string()))
                .to_vec(),
            ..Played::default()
        }
    }

    fn sorted(mut texts: Vec<String>) -> Vec<String> {
        texts.sort();
        texts
    }

    #[test]
    fn every_account_of_the_screen_is_said_by_its_name_and_the_plugin_is_asked_once_for_the_screen()
    {
        let mut played = shares().open();
        let screen = played.screen.clone();
        for line in [
            "our-team-of-2026-treasur   you approve and propose; 2 of its 3 approvers must approve",
            "    9  abcdefghijklmnopqrstuvwx · vote   proposed by tkbznonku   1 of 2 approvals",
            "    4  union-vote · vote   proposed by tkbznonku   1 of 2 approvals",
            "larimerllc   you may look (through our-team-of-2026-treasur); 2 of its 3 approvers must approve",
        ] {
            assert!(screen.contains(line), "no {line:?} in:\n{screen}");
        }
        // ONE asking, for the three accounts whose numbers give no name: each once, though two rows say the
        // person and three places the team.
        assert_eq!(played.named.len(), 1);
        assert_eq!(
            sorted(played.named[0].clone()),
            sorted(vec![said(TEAM), said(PERSON), said(SERVICE)])
        );
        // Details says the actions whole: the same accounts, by the same names, and nothing is asked for it.
        played.key("d");
        let screen = played.screen.clone();
        assert!(
            screen.contains("action abcdefghijklmnopqrstuvwx::vote sent by our-team-of-2026-treasur, 5 bytes of arguments"),
            "{screen}"
        );
        assert_eq!(played.named.len(), 1);
        // The screen read again: one asking more.
        played.key("r");
        assert_eq!(played.named.len(), 2);
    }

    #[test]
    fn nothing_is_asked_where_every_accounts_number_gives_its_name() {
        let mut played = shares();
        played.shared.remove(0);
        played.shared[0].via = "partners".to_string();
        played.open.remove(0);
        played.open[0].1[0].proposer = "bob".to_string();
        let played = played.open();
        assert!(
            played.screen.contains("proposed by bob"),
            "{}",
            played.screen
        );
        assert_eq!(played.named, Vec::<Vec<String>>::new());
    }

    #[test]
    fn an_account_the_plugin_has_no_name_for_is_said_as_the_text_of_its_number() {
        let mut played = shares();
        played.called.remove(0);
        let played = played.open();
        let screen = &played.screen;
        assert!(
            screen.contains("#kqeh35ftkuwaa   you approve and propose"),
            "{screen}"
        );
        // (The others of the same asking are named.)
        assert!(screen.contains("proposed by tkbznonku"), "{screen}");
    }

    /// (A view is opened once in a test: what it holds is its thread's.)
    #[test]
    fn where_the_names_cannot_be_had_the_screen_is_shown_as_it_was_read() {
        let mut played = shares();
        played.names_fail = Some("this host names no account".to_string());
        let played = played.open();
        let screen = &played.screen;
        assert_eq!(played.named.len(), 1);
        assert!(
            screen.contains("#kqeh35ftkuwaa   you approve and propose"),
            "{screen}"
        );
    }

    /// THE FAULT: the plugin's failed `record` dropped where the screen is
    /// read (`load`), so that the account is shown with "its rule is not
    /// shown to you" as if the service had said so. The plugin's own words
    /// reach the screen, and the proposals, which were read, are shown.
    #[test]
    fn a_record_the_plugin_could_not_read_reaches_the_screen_in_the_plugins_words() {
        let mut played = shares();
        played.shared.remove(0);
        played.shared[0].via = String::new();
        played.open.remove(0);
        played.open[0].1[0].proposer = "bob".to_string();
        played.record_fail = Some(
            "the node did not say which code checks a key: it was not reached (offline)"
                .to_string(),
        );
        let played = played.open();
        let screen = &played.screen;
        assert!(
            screen.contains(
                "! Its rule could not be read: the node did not say which code checks a key: it was not reached (offline)"
            ),
            "{screen}"
        );
        assert!(!screen.contains("not shown to you"), "{screen}");
        assert!(screen.contains("proposed by bob"), "{screen}");
    }

    /// The person is told what is theirs by NUMBER, named or not: the host
    /// says who is signed in by name, the service by the text of the number.
    #[test]
    fn what_is_the_persons_own_is_theirs_after_the_screen_is_named() {
        let mut played = shares();
        played.user = PERSON.to_string();
        played.open[0].1[0].can_still_approve = vec![said(PERSON)];
        let played = played.open();
        let screen = &played.screen;
        assert!(screen.contains("Waiting for you"), "{screen}");
        assert!(
            screen.contains("    9  abcdefghijklmnopqrstuvwx · vote   proposed by you"),
            "{screen}"
        );
    }
}
