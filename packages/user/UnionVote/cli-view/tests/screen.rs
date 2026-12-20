//! What the terminal shows of a union. Each test names the fault it is
//! there to catch.

use union_vote_cli_view::{bar, length, lines, motion_lines, standing, Model};
use union_vote_client_api::{Member, Motion, Union};

fn motion() -> Motion {
    Motion {
        id: 12,
        title: "Pay 500 to printer".into(),
        proposer: "larimerllc".into(),
        state: "open".into(),
        passed: false,
        yes: 12,
        no: 6,
        total: 60,
        needed: 31,
        closes: "2026-12-17T09:48:00Z".into(),
        seconds_left: 2 * 86_400 + 23 * 3_600,
        voted: String::new(),
        you_moved: false,
    }
}

fn union() -> Union {
    Union {
        account: "tradeunion".into(),
        found: true,
        members: [
            ("larimerllc", 12),
            ("dave", 20),
            ("erin", 16),
            ("franksons", 6),
            ("harborcoop", 6),
        ]
        .into_iter()
        .map(|(account, votes)| Member {
            account: account.into(),
            votes,
            you: account == "dave",
            number: account.into(),
        })
        .collect(),
        total: 60,
        needed: 31,
        period: 3 * 86_400,
        yours: 20,
        motions: vec![motion()],
        number: "tradeunion".into(),
    }
}

fn shown(model: &Model) -> String {
    lines(model).join("\n")
}

fn model(unions: Vec<Union>) -> Model {
    Model {
        user: "dave".into(),
        unions: Some(unions),
        ..Model::default()
    }
}

// FAULT: the bar is drawn by the number of members, or of votes cast,
// instead of by votes held out of all votes; or the pass mark is missing.
#[test]
fn the_bar_is_by_votes_held_of_all_votes() {
    // 12 of 60 yes: 6 of 30 cells; 6 of 60 no: 3 cells; the mark at 31 of 60: cell 15.
    assert_eq!(bar(&motion(), 30), "######.........|...........xxx");
    let none = Motion {
        yes: 0,
        no: 0,
        ..motion()
    };
    assert_eq!(bar(&none, 30), "...............|..............");
    let all = Motion {
        yes: 60,
        no: 0,
        ..motion()
    };
    assert_eq!(bar(&all, 30), "#".repeat(30));
}

// FAULT: a motion that has passed reads as still needing votes; an ended
// one reads as open; one that passed but was not sent in time reads as
// carried out.
#[test]
fn where_a_motion_stands_is_said_in_words() {
    assert_eq!(standing(&motion()), "2 days 23 hours left to vote");
    let passed = Motion {
        passed: true,
        yes: 36,
        ..motion()
    };
    assert!(standing(&passed).starts_with("PASSED, waits to be sent"));
    let sent = Motion {
        state: "executed".into(),
        ..passed.clone()
    };
    assert_eq!(standing(&sent), "Carried out");
    let late = Motion {
        state: "expired".into(),
        seconds_left: 0,
        ..passed
    };
    assert_eq!(standing(&late), "Passed, not sent in time");
    let failed = Motion {
        state: "expired".into(),
        seconds_left: 0,
        ..motion()
    };
    assert_eq!(standing(&failed), "Did not pass");
}

// FAULT: the member is not told that an open motion waits for their
// vote, or is told so after voting, or about a motion that ended.
#[test]
fn an_open_motion_you_have_not_voted_on_is_marked() {
    let waiting = motion_lines(&motion(), false);
    assert!(waiting[0].starts_with("! Motion 12"));
    assert!(waiting[2].contains("you have not voted"));
    let voted = motion_lines(
        &Motion {
            voted: "yes".into(),
            ..motion()
        },
        false,
    );
    assert!(voted[0].starts_with("  Motion 12"));
    assert!(voted[2].contains("you voted yes"));
    let ended = motion_lines(
        &Motion {
            state: "expired".into(),
            ..motion()
        },
        false,
    );
    assert!(ended[0].starts_with("  Motion 12"));
    assert!(ended[2].contains("you did not vote"));
}

// FAULT: a member's votes, the total or the pass mark are left out or
// mixed up; plumbing words are shown without Details.
#[test]
fn a_union_shows_members_votes_and_the_rule() {
    let text = shown(&model(vec![union()]));
    assert!(text.contains(
        "tradeunion   5 members, 60 votes; a motion passes at 31; voting stays open 3 days"
    ));
    assert!(text.contains("You hold 20 votes here."));
    assert!(text.contains("  larimerllc               12 votes"));
    assert!(text.contains("  dave                     20 votes"));
    assert!(text.contains("yes 12  no 6  of 60 votes; 31 pass it"));
    assert!(text.contains("Nothing is sent from here"));
    assert!(!text.contains("auth service"));
    assert!(!text.contains("state open"));
    let details = shown(&Model {
        details: true,
        ..model(vec![union()])
    });
    assert!(details.contains("auth service union-vote"));
    assert!(details.contains("state open   closes 2026-12-17T09:48:00Z"));
}

// FAULT: a chain that could not be read is shown as "no unions"; nobody
// signed in is shown somebody's unions.
#[test]
fn not_read_is_not_none() {
    assert!(shown(&model(Vec::new())).contains("You are not a member of a union."));
    let failed = shown(&Model {
        user: "dave".into(),
        failed: Some("the node did not answer".into()),
        ..Model::default()
    });
    assert!(failed.contains("! Your unions could not be read: the node did not answer"));
    assert!(!failed.contains("not a member"));
    let nobody = shown(&Model {
        unions: Some(vec![union()]),
        ..Model::default()
    });
    assert!(nobody.contains("Nobody is signed in"));
    assert!(!nobody.contains("tradeunion"));
}

#[test]
fn lengths_read_as_on_the_page() {
    assert_eq!(length(3 * 86_400), "3 days");
    assert_eq!(length(86_400 + 3_600), "1 day 1 hour");
    assert_eq!(length(5 * 3_600 + 600), "5 hours 10 minutes");
    assert_eq!(length(120), "2 minutes");
    assert_eq!(length(40), "40 seconds");
}
