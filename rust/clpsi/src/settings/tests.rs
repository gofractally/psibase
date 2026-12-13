//! The tests of the frame and the presses. Each says which fault of the
//! implementation it catches; "Shown failing" names the planted fault it
//! was run against and seen to fail on (SETTINGS.md, "Tests").

use super::dummy::{Dummy, Scenario};
use super::screens::{Filter, Only, SECTIONS};
use super::spend::{DAY, HOUR, WEEK};
use super::text::{width_of, write, Block, Paint};
use super::*;

/// What a test's person never needs: a password. Panics if asked.
fn no_secret(prompt: &str) -> Result<String, String> {
    panic!("asked for a secret: {prompt}")
}

/// A command as a person types it, run against the hooks: `clpsi settings …` or `clpsi activity …`.
fn typed(
    hooks: &mut dyn Hooks,
    line: &str,
    secret: &mut dyn FnMut(&str) -> Result<String, String>,
) -> Answer<Shown> {
    run_line(hooks, line, secret)
}
fn press(hooks: &mut Dummy, words: &str) -> Answer<Shown> {
    typed(hooks, &format!("clpsi settings {words}"), &mut no_secret)
}
fn text_of(hooks: &dyn Hooks, place: &Place, width: usize) -> String {
    write(&draw(hooks, place, width), Paint::Plain)
}
/// Everything a set of hooks answers that a press could change.
fn state(hooks: &Dummy) -> String {
    format!(
        "{:?}",
        (
            hooks.appearance(),
            hooks.grants(),
            hooks.spends(),
            hooks.spend_all(),
            hooks.spend_default(),
            hooks.activity_keeping(),
            hooks.describe_first(),
            hooks.connections(),
            hooks.outside_list(),
            hooks.vault(),
            hooks.published_keys(),
            hooks.staged()
        )
    )
}

// FAULT CAUGHT: a line wider than the terminal in the frame itself: the
// title with who is signed in, the two columns of the wide frame, the
// pane laid for the whole width instead of what the side leaves. With
// the long names and hosts of `heavy`, at the narrowest and widest a
// terminal is drawn for and on both sides of where the frame turns wide.
// Shown failing: with the pane laid at `width - SIDE` (two columns too
// many), 120 columns fails.
#[test]
fn every_screen_fits_the_width_it_is_drawn_for() {
    for scenario in Scenario::ALL {
        let hooks = Dummy::new(scenario);
        for (name, place) in places(&hooks) {
            for width in [NARROWEST, 79, 80, WIDE - 1, WIDE, WIDEST, 300] {
                for line in draw(&hooks, &place, width) {
                    assert!(
                        width_of(&line) <= width.min(WIDEST),
                        "{name}, {} at {width}: {:?}",
                        scenario.name(),
                        write(&[line.clone()], Paint::Plain)
                    );
                }
            }
        }
    }
}

/// A command a screen shows that names a thing to type: one that fills it in.
const FILLED: [(&str, &str); 11] = [
    ("clpsi settings limits all <PSI> hour|day|week <ask above, PSI>", "clpsi settings limits all 7 week 0.25"),
    ("clpsi settings limits app <app> <PSI> hour|day|week [transactions a minute]", "clpsi settings limits app chat 0.5 hour 20"),
    ("clpsi settings limits app <app> always-ask", "clpsi settings limits app chat always-ask"),
    ("clpsi settings limits app <app> default", "clpsi settings limits app chat default"),
    ("clpsi activity --app <app>", "clpsi activity --app chat"),
    ("clpsi settings limits new-app <PSI> hour|day|week [transactions a minute]", "clpsi settings limits new-app 2 hour"),
    ("clpsi settings activity keep <days> <entries>", "clpsi settings activity keep 30 1000"),
    ("clpsi settings connections add <stun:|turn:|turns: address> [username]", "clpsi settings connections add stun:new.example"),
    ("clpsi settings vault idle <seconds>", "clpsi settings vault idle 300"),
    ("clpsi activity [--app <app>] [--state failed|refused|open] [--search <an app, a service or an action>]", "clpsi activity --app chat --state refused --search tokens"),
    ("clpsi settings general appearance dark|auto|light", "clpsi settings general appearance light"),
];

fn commands(blocks: &[Block]) -> Vec<String> {
    super::commands(blocks)
        .into_iter()
        .map(|(_, command)| command)
        .collect()
}

// FAULT CAUGHT: A SCREEN THAT SHOWS A COMMAND clpsi DOES NOT TAKE. A
// row's press is a line of text under it; nothing but this ties that
// text to what `settings` and `activity` parse. Every command every
// screen shows, in every scenario, is run against fresh hooks of the
// same scenario and must be taken (a refusal by the hooks for a reason
// of the data is not this test's; a refusal that starts "clpsi … takes"
// or names no section is). A command with something to fill in must be
// in `FILLED`, so that a new one cannot be added unrun.
// Shown failing: with "relay-only" spelled "relay_only" in `settings`.
#[test]
fn every_command_a_screen_shows_is_one_clpsi_takes() {
    let mut run = 0;
    for scenario in Scenario::ALL {
        let hooks = Dummy::new(scenario);
        for (name, place) in places(&hooks) {
            for shown in commands(&blocks(&hooks, &place)) {
                let lines: Vec<String> =
                    match FILLED.iter().find(|(template, _)| *template == shown) {
                        Some((_, filled)) => vec![filled.to_string()],
                        // (A last word of alternatives, "on|test|remove": each of them.)
                        None => match shown.rsplit_once(' ') {
                            Some((before, last))
                                if last.contains('|')
                                    && !shown.contains('<')
                                    && !shown.contains('[') =>
                            {
                                last.split('|')
                                    .map(|one| format!("{before} {one}"))
                                    .collect()
                            }
                            _ => vec![shown.clone()],
                        },
                    };
                for line in lines {
                    assert!(!line.contains('<') && !line.contains('[') && !line.contains('|'), "{name} shows a command with something to fill in that FILLED does not have: {shown}");
                    let mut fresh = Dummy::new(scenario);
                    // (Only the vault's two presses of a password are given one; any other that asks fails.)
                    let of_a_password =
                        line.ends_with(" vault unlock") || line.ends_with(" vault password");
                    let mut the_password = |_: &str| Ok(super::dummy::PASSWORD.to_string());
                    let secret: &mut dyn FnMut(&str) -> Result<String, String> = if of_a_password {
                        &mut the_password
                    } else {
                        &mut no_secret
                    };
                    match typed(&mut fresh, &line, secret) {
                        Ok(_) | Err(Fault::NotYet(_)) => {}
                        Err(Fault::Said(why)) => assert!(
                            !why.contains(" takes") && !why.contains("has no section"),
                            "{name} ({}) shows `{shown}`, and `{line}` is refused: {why}",
                            scenario.name()
                        ),
                    }
                    run += 1;
                }
            }
        }
    }
    // (The test ran something: a change that made `commands` find nothing would otherwise pass.)
    assert!(run > 150, "{run}");
}

// FAULT CAUGHT: A PRESS THAT CHANGES ANOTHER SETTING THAN THE ONE NAMED:
// "ring" switching "reach" (the web's own note: ringing implies reaching,
// so the two are easy to cross), on and off the wrong way round, a rate
// written as the budget's period, "always ask" losing the budget, the
// wrong server switched, the line with another `via` removed.
// Shown failing: with "ring" mapped to `GrantKind::Media` in `settings`.
#[test]
fn a_press_changes_the_setting_it_names_and_no_other() {
    let mut hooks = Dummy::new(Scenario::Typical);
    let on =
        |rows: &[GrantRow], app: &str| rows.iter().find(|row| row.app == app).map(|row| row.on);

    press(&mut hooks, "general appearance dark").unwrap();
    assert_eq!(hooks.appearance(), Ok(Look::Dark));

    let before = hooks.grants().unwrap();
    assert_eq!(
        (
            on(&before.reach, "chat"),
            on(&before.ring, "chat"),
            on(&before.media, "chat")
        ),
        (Some(true), Some(false), Some(true))
    );
    press(&mut hooks, "apps ring chat on").unwrap();
    press(&mut hooks, "apps media chat off").unwrap();
    let after = hooks.grants().unwrap();
    assert_eq!(
        (
            on(&after.reach, "chat"),
            on(&after.ring, "chat"),
            on(&after.media, "chat")
        ),
        (Some(true), Some(true), Some(false))
    );
    assert_eq!(
        (on(&after.reach, "mail"), on(&after.ring, "mail")),
        (Some(false), Some(false))
    );
    press(&mut hooks, "apps remove-host psitube nordhost.example").unwrap();
    assert_eq!(
        hooks
            .grants()
            .unwrap()
            .hosts
            .iter()
            .map(|row| row.domain.as_str())
            .collect::<Vec<_>>(),
        ["kumo.example"]
    );

    let limit_of = |hooks: &Dummy, app: &str| {
        hooks
            .spends()
            .unwrap()
            .into_iter()
            .find(|spend| spend.app == app)
            .unwrap()
            .limit
            .unwrap()
    };
    press(&mut hooks, "limits app mail 0.5 week 20").unwrap();
    assert_eq!(
        limit_of(&hooks, "mail"),
        Limit {
            budget: "0.5".into(),
            per: WEEK,
            rate: Some(20),
            ask: false
        }
    );
    press(&mut hooks, "limits app mail 0.75 hour").unwrap();
    assert_eq!(
        limit_of(&hooks, "mail"),
        Limit {
            budget: "0.75".into(),
            per: HOUR,
            rate: None,
            ask: false
        }
    );
    press(&mut hooks, "limits app forum always-ask").unwrap();
    assert_eq!(
        limit_of(&hooks, "forum"),
        Limit {
            budget: "2.00".into(),
            per: WEEK,
            rate: Some(30),
            ask: true
        }
    );
    press(&mut hooks, "limits new-app 2 hour").unwrap();
    assert_eq!(
        hooks.spend_default().unwrap(),
        Limit {
            budget: "2".into(),
            per: HOUR,
            rate: None,
            ask: false
        }
    );
    press(&mut hooks, "limits app forum default").unwrap();
    assert_eq!(limit_of(&hooks, "forum"), hooks.spend_default().unwrap());
    assert_eq!(
        limit_of(&hooks, "chat"),
        Limit {
            budget: "1".into(),
            per: DAY,
            rate: Some(10),
            ask: false
        }
    );
    press(&mut hooks, "limits all 7 week 0.25").unwrap();
    let all = hooks.spend_all().unwrap();
    assert_eq!(
        (all.budget.as_str(), all.per, all.ask_above.as_str()),
        ("7", WEEK, "0.25")
    );

    press(&mut hooks, "activity describe-first on").unwrap();
    press(&mut hooks, "activity keep 30 1000").unwrap();
    let keeping = hooks.activity_keeping().unwrap();
    assert_eq!(
        (hooks.describe_first(), keeping.days, keeping.entries),
        (Ok(true), 30, 1000)
    );

    let stun = "stun:stun.home.example:3478";
    let turn = "turn:relay.home.example:5349?transport=tcp";
    press(&mut hooks, &format!("connections server {turn} on")).unwrap();
    press(&mut hooks, &format!("connections server {stun} off")).unwrap();
    press(&mut hooks, "connections first own").unwrap();
    press(&mut hooks, "connections relay-only on").unwrap();
    let relays = hooks.connections().unwrap().relays;
    assert_eq!(
        relays
            .servers
            .iter()
            .map(|server| (server.url.as_str(), server.on))
            .collect::<Vec<_>>(),
        [(stun, false), (turn, true)]
    );
    assert_eq!((relays.first, relays.relay_only), (First::Own, true));
    press(&mut hooks, &format!("connections server {stun} remove")).unwrap();
    assert_eq!(
        hooks
            .connections()
            .unwrap()
            .relays
            .servers
            .iter()
            .map(|server| server.url.as_str())
            .collect::<Vec<_>>(),
        [turn]
    );

    // (Two lines that differ only in whose plugin contacts the host: the one named goes.)
    let mut heavy = Dummy::new(Scenario::Heavy);
    let lines = |hooks: &Dummy| {
        hooks
            .outside_list()
            .unwrap()
            .into_iter()
            .filter(|line| line.host == "eth-rpc.a-provider.example")
            .map(|line| (line.app, line.via))
            .collect::<Vec<_>>()
    };
    assert_eq!(lines(&heavy), [("bridge".to_string(), "ipfs".to_string())]);
    typed(
        &mut heavy,
        "clpsi settings connections remove-host bridge eth-rpc.a-provider.example",
        &mut no_secret,
    )
    .unwrap();
    assert_eq!(lines(&heavy).len(), 1, "removed the line of another plugin");
    typed(
        &mut heavy,
        "clpsi settings connections remove-host bridge eth-rpc.a-provider.example --via ipfs",
        &mut no_secret,
    )
    .unwrap();
    assert_eq!(lines(&heavy).len(), 0);

    let shown = press(&mut hooks, "keys remove chat").unwrap();
    assert!(shown
        .said
        .unwrap()
        .contains("One transaction of your account's"));
    assert_eq!(
        hooks.published_keys().unwrap()[0],
        KeyRow {
            app: "chat".into(),
            state: KeyState::Removed
        }
    );
    press(&mut hooks, "vault idle 300").unwrap();
    assert_eq!(hooks.vault().unwrap().status.idle_seconds, 300);
    assert!(!hooks.vault().unwrap().status.locked);
    press(&mut hooks, "vault lock").unwrap();
    assert!(hooks.vault().unwrap().status.locked);
}

// FAULT CAUGHT: SOMETHING TYPED WRONG THAT IS WRITTEN ALL THE SAME, or
// half of it: a budget of zero, a period that is none of the three, a
// rate that is no number, an "ask above" of nothing, keeping for no days,
// an app that is no account, a switch that is neither on nor off, a
// server that is not in the list, a vault that would lock in a second.
// Each is refused in words and NOTHING the hooks answer has changed.
// (The limits are one record the web reads too: what Home would drop on
// reading must not be written from here.)
// Shown failing: with the `amount_fault` check taken out of "limits all".
#[test]
fn what_is_typed_wrong_is_refused_and_nothing_changes() {
    let mut hooks = Dummy::new(Scenario::Typical);
    let before = state(&hooks);
    for wrong in [
        "general appearance sepia",
        "apps reach chat maybe",
        "apps reach Chat! on",
        "apps shout chat on",
        "limits app chat 0 day",
        "limits app chat 1 fortnight",
        "limits app chat 1 day 0",
        "limits app chat 1 day ten",
        "limits app chat 1 day 601",
        "limits app chat 1.00001 day",
        "limits app chat 1 day 10 extra",
        "limits app no_such_app! 1 day",
        "limits all 5 day 0",
        "limits all 5 day",
        "limits all 0 day 0.1",
        "limits new-app -1 day",
        "activity keep 0 5000",
        "activity keep 90 99",
        "activity keep ninety 5000",
        "activity describe-first yes",
        "connections relay-only maybe",
        "connections first neither",
        "connections server stun:not-in-the-list.example off",
        "connections add nothing-like-a-server",
        "vault idle 5",
        "vault idle 86401",
        "vault idle soon",
        "vault open-sesame",
        "nosuch",
    ] {
        match press(&mut hooks, wrong) {
            Err(Fault::Said(why)) => assert!(!why.is_empty()),
            other => panic!("`{wrong}` was not refused: {other:?}"),
        }
        assert_eq!(
            state(&hooks),
            before,
            "`{wrong}` was refused and changed something"
        );
    }
}

// FAULT CAUGHT: THE LOG CLEARED WITHOUT THE QUESTION. "clear" asks, as
// the web asks, and clears nothing; only with the yes is it cleared.
// Shown failing: with `if with.yes` made `if true`.
#[test]
fn clearing_the_log_asks_first() {
    let mut hooks = Dummy::new(Scenario::Typical);
    let shown = press(&mut hooks, "activity clear").unwrap();
    assert_eq!(shown.place, Place::Section("activity", true));
    assert_eq!(hooks.activity_keeping().unwrap().held, Some(7));
    assert_eq!(hooks.activity(100, None).unwrap().len(), 7);
    let asked = text_of(&hooks, &shown.place, 80);
    assert!(
        asked.contains("Clear all 7 entries from this terminal?")
            && asked.contains("clpsi settings activity clear --yes"),
        "{asked}"
    );
    let shown = press(&mut hooks, "activity clear --yes").unwrap();
    assert_eq!(
        (
            shown.said.as_deref(),
            hooks.activity_keeping().unwrap().held,
            hooks.activity(100, None).unwrap().len()
        ),
        (Some("Cleared."), Some(0), 0)
    );
    // (Nothing to clear: said, and no question is drawn for it.)
    assert!(matches!(
        press(&mut hooks, "activity clear"),
        Err(Fault::Said(_))
    ));
}

// FAULT CAUGHT: THE PERSON ASKED FOR A PASSWORD THAT GOES NOWHERE (where
// connections are not built the press is refused BEFORE the question), or
// asked for one where none is needed (a STUN server has none), or a relay
// added without asking. Shown failing: with the `hooks.connections()?`
// before the question taken out.
#[test]
fn a_password_is_asked_for_only_where_it_will_be_used() {
    let mut asked = 0;
    let mut secret = |_: &str| {
        asked += 1;
        Ok("pw".to_string())
    };
    let mut unbuilt = Dummy::new(Scenario::AsWeb);
    assert!(typed(
        &mut unbuilt,
        "clpsi settings connections add turn:relay.example:3478 alice",
        &mut secret
    )
    .unwrap_err()
    .is_not_yet());
    let mut hooks = Dummy::new(Scenario::Empty);
    typed(
        &mut hooks,
        "clpsi settings connections add stun:stun.example:3478",
        &mut secret,
    )
    .unwrap();
    assert_eq!(asked, 0);
    let mut secret = |_: &str| {
        asked += 1;
        Ok("pw".to_string())
    };
    typed(
        &mut hooks,
        "clpsi settings connections add turn:relay.example:3478 alice",
        &mut secret,
    )
    .unwrap();
    assert_eq!(asked, 1);
    assert_eq!(hooks.connections().unwrap().relays.servers.len(), 2);
    // (A relay with no username: refused by the rule for a relay, and nobody was asked.)
    assert!(matches!(
        typed(
            &mut hooks,
            "clpsi settings connections add turn:other.example",
            &mut no_secret
        ),
        Err(Fault::Said(_))
    ));
}

// FAULT CAUGHT: A FIGURE OF USE DRAWN WHERE NOTHING COUNTS USE ("0.00 of
// 1 PSI", an empty meter, "ends in"), which reads as "this app used
// nothing" when the truth is "nobody is counting"; and the sections that
// nothing answers drawn empty ("You have published no key") instead of
// "Not available yet". Shown failing: with `spend.spent.as_deref()` given
// a fallback of "0.00" in the limits screen.
#[test]
fn where_nothing_counts_no_figure_is_drawn_and_it_is_said() {
    let hooks = Dummy::new(Scenario::AsWeb);
    let limits = text_of(&hooks, &Place::Section("limits", false), 80);
    assert!(limits.contains("Not in force yet."), "{limits}");
    assert!(
        !limits
            .lines()
            .any(|line| line.contains(" of ") && line.contains(" PSI"))
            && !limits.contains("[#")
            && !limits.contains("[.")
            && !limits.contains("ends in")
            && !limits.contains("Limit reached"),
        "{limits}"
    );
    // (The limits themselves are the account's, and are shown.)
    assert!(limits.contains("2.00 PSI each week · 30 a minute"));
    let keys = text_of(&hooks, &Place::Section("keys", false), 80);
    assert!(
        keys.contains("Not available yet.") && !keys.contains("published no key"),
        "{keys}"
    );
    let section = text_of(&hooks, &Place::Section("activity", false), 80);
    assert!(
        section.contains("Not kept yet") && !section.contains("entries\n    $ clpsi activity"),
        "{section}"
    );
    let list = text_of(&hooks, &Place::Activity(Filter::default()), 80);
    assert!(
        list.contains("Not available yet.") && !list.contains("Nothing signed"),
        "{list}"
    );
    // (And what IS answered there is shown: the list of outside hosts is the client's own.)
    let connections = text_of(&hooks, &Place::Section("connections", false), 80);
    assert!(
        connections.contains("Not available yet.") && connections.contains("kumo.example"),
        "{connections}"
    );
}

// FAULT CAUGHT: a screen drawn, or a setting changed, for nobody: after
// "Sign out" the hooks have no account, and a press must not reach them.
// Shown failing: with the signed-in check before a press taken out (the
// dummy then "changes" the appearance of nobody).
#[test]
fn nobody_signed_in_is_shown_nothing_and_changes_nothing() {
    let mut hooks = Dummy::new(Scenario::Typical);
    let shown = press(&mut hooks, "vault sign-out").unwrap();
    assert_eq!(hooks.session().account, None);
    assert!(
        hooks.vault().unwrap().status.locked,
        "signed out, and the vault still open"
    );
    let text = text_of(&hooks, &shown.place, 80);
    assert!(
        text.contains("Nobody is signed in") && !text.contains("General"),
        "{text}"
    );
    let before = state(&hooks);
    assert!(matches!(
        press(&mut hooks, "general appearance dark"),
        Err(Fault::Said(_))
    ));
    assert_eq!(state(&hooks), before);
}

// FAULT CAUGHT: the wide frame with nothing open beside the list (the
// web opens the first section), the mark on another section than the one
// open, or the narrow list drawn with a section's rows in it.
#[test]
fn wide_has_the_list_beside_a_section_and_narrow_one_or_the_other() {
    let hooks = Dummy::new(Scenario::Typical);
    let marked = |text: &str| {
        text.lines()
            .filter(|line| line.starts_with("> "))
            .map(|line| line[2..].split("  ").next().unwrap().to_string())
            .collect::<Vec<_>>()
    };
    let wide = text_of(&hooks, &Place::Overview, 120);
    assert_eq!(marked(&wide), ["General"]);
    assert!(wide.contains("( ) Dark   (*) Auto   ( ) Light"));
    let wide = text_of(&hooks, &Place::Section("limits", false), 120);
    assert_eq!(marked(&wide), ["Fuel limits"]);
    assert!(
        wide.contains("For a new app")
            && SECTIONS.iter().all(|section| wide.contains(section.name))
    );
    let narrow = text_of(&hooks, &Place::Overview, 80);
    assert!(
        SECTIONS
            .iter()
            .all(|section| narrow.contains(&format!("$ clpsi settings {}", section.id)))
            && !narrow.contains("(*) Auto"),
        "{narrow}"
    );
    let narrow = text_of(&hooks, &Place::Section("limits", false), 80);
    assert!(
        narrow.starts_with("< Settings") && !narrow.contains("Published keys"),
        "{narrow}"
    );
}

// FAULT CAUGHT: the filter's states crossed (the web: Failed is refused
// by the chain or expired; Refused is by the person or by the client;
// Not settled is sent with no outcome), a search that misses the app the
// plugin belongs to, the transaction's id or an action, or that is told
// apart by the case it was typed in.
// Shown failing: with `Outcome::Expired` taken out of `Only::Failed`.
#[test]
fn the_list_shows_what_the_filter_names() {
    let hooks = Dummy::new(Scenario::Heavy);
    let rows = hooks.activity(100, None).unwrap();
    let outcomes = |only: Only| {
        let mut seen: Vec<Outcome> = Vec::new();
        for row in rows.iter().filter(|row| {
            screens::shows(
                &Filter {
                    only,
                    ..Filter::default()
                },
                row,
            )
        }) {
            if !seen.contains(&row.outcome) {
                seen.push(row.outcome);
            }
        }
        seen.sort_by_key(|outcome| format!("{outcome:?}"));
        seen
    };
    assert_eq!(
        outcomes(Only::Failed),
        [Outcome::ChainRefused, Outcome::Expired]
    );
    assert_eq!(
        outcomes(Only::Refused),
        [Outcome::RefusedLocal, Outcome::RefusedPerson]
    );
    assert_eq!(outcomes(Only::Open), [Outcome::Pushed]);
    assert_eq!(outcomes(Only::All).len(), 6);
    let found = |search: &str| {
        rows.iter()
            .filter(|row| {
                screens::shows(
                    &Filter {
                        search: search.into(),
                        ..Filter::default()
                    },
                    row,
                )
            })
            .count()
    };
    let through_ipfs = rows
        .iter()
        .filter(|row| row.via == "ipfs" || row.app == "ipfs")
        .count();
    assert!(
        through_ipfs > rows.iter().filter(|row| row.app == "ipfs").count(),
        "the scenario has a row through another app's plugin"
    );
    assert_eq!(
        found("ipfs"),
        rows.iter()
            .filter(|row| row.via == "ipfs"
                || row.app == "ipfs"
                || row.actions.iter().any(|a| a.service == "ipfs"))
            .count()
    );
    assert_eq!(
        found("  Tokens.Credit "),
        rows.iter()
            .filter(|row| row
                .actions
                .iter()
                .any(|a| a.service == "tokens" && a.method == "credit"))
            .count()
    );
    assert_eq!(found(&rows[0].tx_id.clone().unwrap()), 1);
    assert_eq!(found("nothing-matches"), 0);
}

// FAULT CAUGHT: times shown in UTC whatever the person's clock says, so
// that an entry of this morning stands under "Yesterday" (or the offset
// taken as seconds, which moves nothing). The same log an hour and a
// half before midnight UTC, read 2 hours east: today, at 00:50.
// Shown failing: with the `* 60` taken out of `screens::at`.
#[test]
fn days_and_times_are_the_persons_clocks() {
    let mut hooks = Dummy::new(Scenario::Typical);
    // (The dummy's now is 15:20 UTC; its entry a6 was signed 131 minutes before: 13:09 UTC.)
    let utc = text_of(&hooks, &Place::Activity(Filter::default()), 80);
    assert!(utc.contains("13:09 @forum"), "{utc}");
    // (11 hours east it is 02:20 tomorrow, and 13:09 UTC is 00:09 of that same day: still "Today".
    // The entry of 78 minutes ago too; the one of 20 hours ago, 19:15 UTC, is 06:15 "Yesterday".)
    hooks.offset = 11 * 60;
    let east = text_of(&hooks, &Place::Activity(Filter::default()), 80);
    let today = east.split("Yesterday").next().unwrap();
    assert!(
        today.contains("00:09 @forum") && today.contains("01:02 @chat"),
        "{east}"
    );
    assert!(
        east.split("Yesterday")
            .nth(1)
            .unwrap()
            .contains("06:15 @tokens"),
        "{east}"
    );
}

/// Home's own list of its Settings sections, read from its source: (id, name, about) of each.
#[cfg_attr(not(web_settings_in_tree), allow(dead_code))]
fn the_webs_sections(source: &str) -> Vec<[String; 3]> {
    let list = source
        .split_once("const SECTIONS")
        .expect("Home's settings.ts has no `const SECTIONS`: teach this test where the list went")
        .1;
    let list = list.split_once("\n];").expect("the list's end").0;
    list.lines()
        .filter(|line| line.trim_start().starts_with("[\""))
        .map(|line| {
            let quoted: Vec<&str> = line.split('"').skip(1).step_by(2).collect();
            [
                quoted[0].to_string(),
                quoted[1].to_string(),
                quoted[2].to_string(),
            ]
        })
        .collect()
}

// FAULT CAUGHT: THE TWO SETTINGS DRIFTING APART UNSEEN: the web renames
// a section, adds one, drops one, reorders them or rewords what one is
// about, and the terminal goes on with the old list (or the other way
// round). The web's list is READ FROM HOME'S SOURCE in this tree, not
// written out here. The terminal's own sections come after the web's.
// One difference is allowed, and only that one: the web's "this device"
// is "this terminal" here.
// IGNORED, and shown so, while Home's settings.ts is not in the tree
// (`build.rs`); it runs by itself from the day it is.
// Shown failing (with the file of the web branch put in the tree for the
// run): with "Fuel limits" named "Limits" in `screens.rs`.
#[test]
#[cfg_attr(
    not(web_settings_in_tree),
    ignore = "Home's ui/src/settings/settings.ts is not in this tree: nothing to compare with"
)]
fn the_sections_are_the_ones_homes_source_lists_and_then_the_terminals_own() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../packages/user/Home/ui/src/settings/settings.ts"
    );
    let web = the_webs_sections(&std::fs::read_to_string(path).expect(path));
    assert!(web.len() >= 3, "too few sections read from {path}: {web:?}");
    let ours: Vec<[String; 3]> = SECTIONS
        .iter()
        .map(|section| {
            [
                section.id.to_string(),
                section.name.to_string(),
                section.about.to_string(),
            ]
        })
        .collect();
    let as_a_terminal_says: Vec<[String; 3]> = web
        .iter()
        .map(|[id, name, about]| {
            [
                id.clone(),
                name.clone(),
                about.replace("this device", "this terminal"),
            ]
        })
        .collect();
    assert_eq!(ours[..web.len().min(ours.len())], as_a_terminal_says[..]);
    let own: Vec<&str> = ours[web.len()..]
        .iter()
        .map(|section| section[0].as_str())
        .collect();
    assert_eq!(
        own,
        ["vault"],
        "the terminal's own sections, after the web's"
    );
}

// FAULT CAUGHT: the client's own name given for the web's ("Home" said to
// do what clpsi does: stop a transaction, add an action, count fuel).
// Over every screen of every scenario.
#[test]
fn the_words_are_the_owners() {
    for scenario in Scenario::ALL {
        let hooks = Dummy::new(scenario);
        for (name, place) in places(&hooks) {
            let text = text_of(&hooks, &place, 80).to_lowercase();
            for banned in ["stopped by home", "added by home", "from home\n"] {
                assert!(!text.contains(banned), "{name}: {banned:?}");
            }
        }
    }
}

// FAULT CAUGHT: THE VAULT'S LOCK PRESSED WRONG. A password asked for and
// then thrown away (the vault has none to check, or is unlocked already,
// or has no lock at all: the refusal must come BEFORE the question); a
// new password taken though the two typings differ, or an empty one; a
// wrong password unlocking, or not counted; how long it stays unlocked
// changed while it is locked; and the sentence that says what "unlocked"
// lets other programs do missing from the unlocked screen, or shown on
// the locked one.
// Shown failing: with the "two were not the same" check taken out.
#[test]
fn the_vaults_lock_asks_only_what_it_will_use_and_says_what_unlocked_means() {
    use super::dummy::PASSWORD;
    use super::screens::WHILE_UNLOCKED;
    let vault = |hooks: &Dummy| hooks.vault().unwrap().status;
    let screen = |hooks: &Dummy| {
        text_of(hooks, &Place::Section("vault", false), 80)
            .replace('\n', " ")
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
    };
    let give = |answers: &[&str]| {
        let mut answers: Vec<String> = answers.iter().rev().map(|s| s.to_string()).collect();
        move |_: &str| {
            answers
                .pop()
                .ok_or_else(|| "asked for more than was typed".to_string())
        }
    };

    // No password yet: unlocking is refused without a question; so is a password typed two ways, or an empty one.
    let mut hooks = Dummy::new(Scenario::Empty);
    assert!(!vault(&hooks).has_password && vault(&hooks).locked);
    assert!(matches!(
        press(&mut hooks, "vault unlock"),
        Err(Fault::Said(_))
    ));
    let before = state(&hooks);
    for typed_twice in [["new one", "new 0ne"], ["", ""]] {
        let refused = typed(
            &mut hooks,
            "clpsi settings vault password",
            &mut give(&typed_twice),
        );
        assert!(matches!(refused, Err(Fault::Said(_))), "{typed_twice:?}");
        assert_eq!(state(&hooks), before, "{typed_twice:?}");
        assert!(
            typed(
                &mut hooks,
                "clpsi settings vault unlock",
                &mut give(&[typed_twice[0]])
            )
            .is_err(),
            "{typed_twice:?} became the password"
        );
    }
    typed(
        &mut hooks,
        "clpsi settings vault password",
        &mut give(&["new one", "new one"]),
    )
    .unwrap();
    assert!(vault(&hooks).has_password && vault(&hooks).locked);

    // Locked: the sentence is not shown, the idle time is not changed, a wrong password is counted and opens nothing.
    assert!(
        !screen(&hooks).contains(WHILE_UNLOCKED),
        "{}",
        screen(&hooks)
    );
    assert!(press(&mut hooks, "vault idle 300").is_err());
    assert_eq!(vault(&hooks).idle_seconds, 900);
    assert!(typed(
        &mut hooks,
        "clpsi settings vault unlock",
        &mut give(&["new 0ne"])
    )
    .is_err());
    assert!(vault(&hooks).locked);
    assert_eq!(vault(&hooks).wrong_tries, 1);
    typed(
        &mut hooks,
        "clpsi settings vault unlock",
        &mut give(&["new one"]),
    )
    .unwrap();
    assert!(!vault(&hooks).locked);

    // Unlocked: the sentence is shown; unlocking again asks nothing; the password changes only with the old one.
    assert!(
        screen(&hooks).contains(WHILE_UNLOCKED),
        "{}",
        screen(&hooks)
    );
    assert!(matches!(
        press(&mut hooks, "vault unlock"),
        Err(Fault::Said(_))
    ));
    assert!(typed(
        &mut hooks,
        "clpsi settings vault password",
        &mut give(&["not it", "next", "next"])
    )
    .is_err());
    typed(
        &mut hooks,
        "clpsi settings vault password",
        &mut give(&["new one", "next", "next"]),
    )
    .unwrap();
    press(&mut hooks, "vault lock").unwrap();
    assert!(typed(
        &mut hooks,
        "clpsi settings vault unlock",
        &mut give(&["new one"])
    )
    .is_err());
    typed(
        &mut hooks,
        "clpsi settings vault unlock",
        &mut give(&["next"]),
    )
    .unwrap();
    let _ = PASSWORD;
}

// FAULT CAUGHT: A SERVICE'S WORDS SHOWN AS clpsi'S OWN, or a table's
// cells run together on the way to the screen: each line of a
// description stands behind a bar under clpsi's "Described by @service",
// two cells of a row are still two spaces apart after the screen is laid
// out (the layout runs the spaces of its own words together), a line too
// long for the terminal goes on behind a different bar instead of
// reading as a second line, and a description that is not the
// allow-list's writing shows none of its words.
// Shown failing: with the description's lines given to the screen as
// quiet words (`Block::Under`) instead of quoted ones.
#[test]
fn a_services_words_stand_behind_a_bar_with_their_cells_apart() {
    let hooks = Dummy::new(Scenario::Typical);
    let all = hooks.activity(1000, None).unwrap();
    let mut seen = (false, false);
    for row in &all {
        let entry = hooks.activity_entry(&row.id).unwrap().unwrap();
        let text = text_of(&hooks, &Place::Entry(row.id.clone()), 80);
        for action in entry.actions.iter().chain(&entry.appended) {
            match (
                action.name.service.as_str(),
                action.name.method.as_str(),
                action.described,
            ) {
                ("tokens", "credit", Described::Described) => {
                    seen.0 = true;
                    for line in [
                        "\u{2502} Send 2.0000 PSI to @bob",
                        "\u{2502} Memo  \u{201c}lunch\u{201d}",
                        "\u{2502} From  @alice",
                        "\u{2502} ! A transfer cannot be taken back.",
                    ] {
                        assert!(
                            text.lines().any(|shown| shown.trim() == line),
                            "{line:?} in:\n{text}"
                        );
                    }
                    assert!(text.contains("Described by @tokens ("), "{text}");
                    // (At the narrowest, what does not fit goes on behind the broken bar, and no character is lost.)
                    let narrow = text_of(&hooks, &Place::Entry(row.id.clone()), NARROWEST);
                    let behind: String = narrow
                        .lines()
                        .filter_map(|line| {
                            line.trim()
                                .strip_prefix("\u{2502} ")
                                .or(line.trim().strip_prefix("\u{254e} "))
                                .or(line.trim().strip_prefix('\u{254e}'))
                        })
                        .collect();
                    assert!(
                        behind.contains("! A transfer cannot be taken back."),
                        "{narrow}"
                    );
                }
                ("keys", "publish", Described::Described) => {
                    seen.1 = true;
                    let flat = text.split_whitespace().collect::<Vec<_>>().join(" ");
                    assert!(
                        flat.contains("Its words are not shown here")
                            && !flat.contains("Publish a key")
                            && !flat.contains("example.com"),
                        "{text}"
                    );
                }
                _ => {}
            }
        }
    }
    assert!(
        seen.0 && seen.1,
        "the scenario has no described transfer, or no description that is refused: {seen:?}"
    );
}
