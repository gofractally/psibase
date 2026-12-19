//! LONG NAMES (gofractally/psibase#2608, #2718 item 8): a name has up to 24
//! characters, and a name whose code does not fit its account's number is
//! HASHED: the service says the account as the text of its number (`#` and
//! 13 characters), which is no name, and the host says who is signed in by
//! name. What a page of shared accounts watches (`live`) is held to this:
//!
//! - every account of an answer is shown by its NAME (asked of the host,
//!   for all the accounts of the answer together, and once);
//! - the signed-in person is the member with their NUMBER: what is theirs
//!   to approve, their own approval and their own invites are theirs
//!   whichever text the service says them by;
//! - the service's events, which name accounts by number, land on the same
//!   rows, and nothing is read for them.
//!
//! The node here says every account as the text of its number, as
//! `auth-multi+1` does (`common::said`); the host's answers about names are
//! every host's (`psibase_client_plugin::names::testing::Played`).

mod common;

use auth_multi_client_plugin::api::events::MembersChanged;
use auth_multi_client_plugin::api::{Invite, Member};
use auth_multi_client_plugin::{hex, invite_members_args, set_record_args};
use common::{fresh, fresh_all, said as said_by_the_node, Host, Node, Prepared, APP, SHARED, VIEW};
use serde_json::{json, Value};

/// A short name that is hashed, a name of 24 characters, and another: all
/// three are asked of the host, which only a hashed account is.
const HASHED: &str = "tkbznonku";
const LONGEST: &str = "abcdefghijklmnopqrstuvwx";
const TEAM: &str = "our-team-of-2026-treasur";

fn number(name: &str) -> u64 {
    psibase::AccountNumber::from_exact(name).unwrap().value
}

/// The numbers of one asking, in order (what is asked together is a set).
fn sorted(mut numbers: Vec<u64>) -> Vec<u64> {
    numbers.sort();
    numbers
}

/// ourteam12: alice, tkbznonku and bob approve, 2 of 3 (3 for a change of
/// control). One proposal of bob's is open. The subscriber is tkbznonku.
fn team() -> Node {
    let mut node = Node::default();
    node.block = 40;
    node.reader = HASHED.to_string();
    node.set_record("ourteam12", &[("alice", 3), (HASHED, 3), ("bob", 3)], 2, 3);
    node.propose("ourteam12", "bob", "rent for May", &[("tokens", "credit")]);
    node
}

/// The one answer that came: `{ shared, invites, creating }`, and whether it is pending.
fn all(host: &mut Host, shared: &Prepared, page: u64) -> (Value, bool) {
    let item = host.item(page);
    let data = shared.read(&item.answer)["data"].clone();
    (
        json!({ "shared": data["shared"], "invites": data["invites"], "creating": data["creating"] }),
        item.pending,
    )
}

/// The events of the node's block are sent, the open query is answered
/// once more, and what it says is what a plugin that starts now reads.
fn step(host: &mut Host, shared: &Prepared, page: u64, what: &str, events: Vec<Vec<u8>>) -> Value {
    host.block(events);
    let (held, _) = all(host, shared, page);
    assert_eq!(held, fresh_all(&host.node, &host.user), "{what}");
    held
}

#[test]
fn a_member_whose_number_does_not_give_the_name_back_is_shown_by_name_and_may_approve() {
    let mut host = Host::start_with(team(), HASHED, false);
    let shared = Prepared::new(SHARED);
    let page = host.open(shared.request());
    let (first, _) = all(&mut host, &shared, page);
    // The rows of the page name the member, in the record's order.
    assert_eq!(
        first["shared"][0]["people"],
        json!([{"account": "alice", "level": 3}, {"account": HASHED, "level": 3}, {"account": "bob", "level": 3}])
    );
    // The person IS that member: bob's proposal is theirs to approve.
    assert_eq!(first["shared"][0]["waiting"][0]["yours"], true);
    // The one name that is not read from its number was asked of the host, once.
    assert_eq!(host.name_calls, [vec![number(HASHED)]]);
    // Another member's page names them the same.
    assert_eq!(
        fresh(&host.node, "alice")[0]["people"][1],
        json!({"account": HASHED, "level": 3})
    );
}

#[test]
fn the_events_of_such_members_land_on_their_rows_and_nothing_is_read() {
    let mut host = Host::start_with(team(), HASHED, false);
    let shared = Prepared::new(SHARED);
    let page = host.open(shared.request());
    host.item(page);
    // The person approves in their terminal: on bob's proposal, and no longer theirs to approve.
    let events = host.node.approve(31, HASHED);
    let held = step(&mut host, &shared, page, "approved elsewhere", events);
    assert_eq!(
        held["shared"][0]["waiting"][0]["approved"],
        json!(["bob", HASHED])
    );
    assert_eq!(held["shared"][0]["waiting"][0]["yours"], false);
    // They reject after all: their approval is dropped, and it is theirs to approve again.
    let events = host.node.reject(31, HASHED);
    let held = step(&mut host, &shared, page, "rejected", events);
    assert_eq!(
        (
            &held["shared"][0]["waiting"][0]["approved"],
            &held["shared"][0]["waiting"][0]["rejected"],
            &held["shared"][0]["waiting"][0]["yours"]
        ),
        (&json!(["bob"]), &json!([HASHED]), &json!(true))
    );
    // A NEW MEMBER whose name is long: invited (the members see who) ...
    let events = host
        .node
        .invite_members("ourteam12", &[(LONGEST, 3)], "alice");
    let held = step(&mut host, &shared, page, "invited", events);
    assert_eq!(
        held["shared"][0]["invited"],
        json!([{"account": LONGEST, "level": 3, "by": "alice"}])
    );
    // ... accepts: the record the person is told, with themselves in it, is held ...
    let events = host.node.accept_invite("ourteam12", LONGEST);
    let held = step(&mut host, &shared, page, "accepted", events);
    assert_eq!(
        held["shared"][0]["people"][3],
        json!({"account": LONGEST, "level": 3})
    );
    // ... and approves: on the same proposal's row (as a plugin that starts then reads it).
    let events = host.node.approve(31, LONGEST);
    step(&mut host, &shared, page, "the new member approved", events);
    // The person's level is lowered: they see the proposal, and it is not theirs to approve.
    let events = host.node.set_record(
        "ourteam12",
        &[("alice", 3), (HASHED, 1), ("bob", 3), (LONGEST, 3)],
        2,
        3,
    );
    let held = step(&mut host, &shared, page, "lowered", events);
    assert_eq!(
        (
            &held["shared"][0]["people"][1],
            &held["shared"][0]["waiting"][0]["yours"],
            &held["shared"][0]["waiting"][0]["rejected"]
        ),
        (
            &json!({"account": HASHED, "level": 1}),
            &json!(false),
            &json!([])
        )
    );
    // The person is removed: the account is theirs no more.
    let events = host
        .node
        .set_record("ourteam12", &[("alice", 3), ("bob", 3), (LONGEST, 3)], 2, 3);
    step(&mut host, &shared, page, "removed", events);
    // NOTHING WAS READ for any of it: the one answer of the subscription, and the events.
    assert_eq!((host.reads.len(), host.subscriptions.len()), (0, 1));
}

#[test]
fn the_persons_own_approval_is_pending_until_the_services_event_names_their_number() {
    let mut host = Host::start_with(team(), HASHED, false);
    host.hold_transactions = true;
    let shared = Prepared::new(SHARED);
    let page = host.open(shared.request());
    host.item(page);
    host.approve(31);
    let (held, _) = all(&mut host, &shared, page);
    let waiting = &held["shared"][0]["waiting"][0];
    assert_eq!(
        (&waiting["pending"], &waiting["yours"], &waiting["approved"]),
        (&json!(true), &json!(true), &json!(["bob"]))
    );
    // The chain's word comes as the service's event, which names who approved by number.
    let events = host.node.approve(31, HASHED);
    host.block(events);
    let (held, pending) = all(&mut host, &shared, page);
    let waiting = &held["shared"][0]["waiting"][0];
    assert_eq!(
        (
            pending,
            &waiting["pending"],
            &waiting["yours"],
            &waiting["approved"]
        ),
        (false, &json!(false), &json!(false), &json!(["bob", HASHED]))
    );
    // They take it back in their terminal: it is theirs to approve again, and
    // NOTHING OF THE APPROVAL GIVEN HERE SHOWS ANY MORE (the event of it ended that).
    let events = host.node.reject(31, HASHED);
    host.block(events);
    let (held, pending) = all(&mut host, &shared, page);
    let waiting = &held["shared"][0]["waiting"][0];
    assert_eq!(
        (pending, &waiting["pending"], &waiting["yours"]),
        (false, &json!(false), &json!(true))
    );
}

#[test]
fn an_approval_the_chain_applied_is_held_as_the_persons_before_the_event_comes() {
    let mut host = Host::start_with(team(), HASHED, false);
    host.hold_transactions = true;
    let shared = Prepared::new(SHARED);
    let page = host.open(shared.request());
    host.item(page);
    host.approve(31);
    host.item(page);
    // The chain applied it (the node has it), and the service's event has not come.
    host.node.approve(31, HASHED);
    host.node.block -= 1;
    host.applied();
    let (held, _) = all(&mut host, &shared, page);
    let waiting = &held["shared"][0]["waiting"][0];
    assert_eq!(
        (&waiting["pending"], &waiting["yours"], &waiting["approved"]),
        (&json!(false), &json!(false), &json!(["bob", HASHED]))
    );
}

/// larimerllc (alice, bob), a team whose own name is long (alice, tkbznonku)
/// and zzteam123 (alice): three accounts of alice's.
fn three() -> Node {
    let mut node = Node::default();
    node.block = 40;
    node.set_record("zzteam123", &[("alice", 3)], 1, 1);
    node.set_record(TEAM, &[("alice", 3), (HASHED, 3)], 2, 2);
    node.set_record("larimerllc", &[("alice", 3), ("bob", 3)], 2, 2);
    node
}

#[test]
fn an_account_whose_own_name_is_long_is_shown_by_it_and_its_events_land_on_it() {
    let mut host = Host::start(three());
    let shared = Prepared::new(SHARED);
    let page = host.open(shared.request());
    let (first, _) = all(&mut host, &shared, page);
    // BY NAME, as the schema says of the list: not by the text of a number, which begins with `#`.
    let accounts = |held: &Value| -> Vec<String> {
        held["shared"]
            .as_array()
            .unwrap()
            .iter()
            .map(|group| group["account"].as_str().unwrap().to_string())
            .collect()
    };
    assert_eq!(accounts(&first), ["larimerllc", TEAM, "zzteam123"]);
    // A proposal is made at it, and approved: on its row, and on no other.
    let (id, events) = host
        .node
        .propose(TEAM, HASHED, "a new sign", &[("tokens", "credit")]);
    let held = step(&mut host, &shared, page, "proposed", events);
    assert_eq!(
        (
            &held["shared"][1]["account"],
            &held["shared"][1]["waiting"][0]["proposer"],
            &held["shared"][1]["waiting"][0]["approved"],
            &held["shared"][1]["waiting"][0]["yours"]
        ),
        (&json!(TEAM), &json!(HASHED), &json!([HASHED]), &json!(true))
    );
    // (Approved, and its record changed: each as a plugin that starts then reads it.)
    let events = host.node.approve(id, "alice");
    step(&mut host, &shared, page, "approved", events);
    // Its members change: the views are told the account BY ITS NAME.
    host.told_whole.clear();
    let events = host
        .node
        .set_record(TEAM, &[("alice", 3), (HASHED, 1)], 1, 1);
    step(&mut host, &shared, page, "the record changed", events);
    assert_eq!(told(&host), [TEAM]);
    assert_eq!((host.reads.len(), host.subscriptions.len()), (0, 1));
}

/// The accounts the views were told the members of changed, in order.
fn told(host: &Host) -> Vec<String> {
    host.told_whole
        .iter()
        .filter(|(event, _)| event == "roles_members_changed")
        .map(|(_, body)| psio::from_pssz::<MembersChanged>(body).unwrap().account)
        .collect()
}

#[test]
fn whose_members_changed_is_told_by_name_though_nothing_named_the_account_before() {
    // alice shares larimerllc; nothing she holds names the team.
    let mut node = Node::default();
    node.block = 40;
    node.set_record("larimerllc", &[("alice", 3), ("bob", 3)], 2, 2);
    let mut host = Host::start(node);
    let shared = Prepared::new(SHARED);
    let page = host.open(shared.request());
    host.item(page);
    assert_eq!(host.name_calls.len(), 0);
    // She is made a member of the team: the event of it is the first to name the account.
    let events = host
        .node
        .set_record(TEAM, &[("alice", 3), (HASHED, 3)], 2, 2);
    host.block(events);
    // Asked of the host for the telling, alone (the member is asked when an answer names them) ...
    assert_eq!(host.name_calls[0], [number(TEAM)]);
    // ... and told by the name.
    assert_eq!(told(&host), [TEAM]);
}

#[test]
fn whose_members_changed_is_told_all_the_same_where_the_host_names_no_account() {
    let mut node = Node::default();
    node.block = 40;
    node.set_record("larimerllc", &[("alice", 3), ("bob", 3)], 2, 2);
    let mut host = Host::start(node);
    host.names_fail = Some("this host names no account".to_string());
    let shared = Prepared::new(SHARED);
    let page = host.open(shared.request());
    host.item(page);
    let events = host
        .node
        .set_record(TEAM, &[("alice", 3), (HASHED, 3)], 2, 2);
    host.block(events);
    // Told, as the text of the account's number: who may act changed, whatever it is called.
    assert_eq!(told(&host), [said_by_the_node(TEAM)]);
}

#[test]
fn an_invite_to_a_person_with_such_a_name_is_theirs_and_their_answer_shows_on_it() {
    // tkbznonku is a member of the team alone; the node tells them what they are a reader of.
    let mut node = three();
    node.reader = HASHED.to_string();
    node.set_record("famtrust", &[("bob", 3), ("carol", 3)], 2, 2);
    let mut host = Host::start_with(node, HASHED, false);
    host.hold_transactions = true;
    let shared = Prepared::new(SHARED);
    let page = host.open(shared.request());
    host.item(page);
    // Invited by an account with a short name: among THEIR invites.
    let events = host.node.invite_members("famtrust", &[(HASHED, 3)], "bob");
    let held = step(&mut host, &shared, page, "invited", events);
    assert_eq!(
        held["invites"],
        json!([{"account": "famtrust", "by": "bob", "level": 3, "needed": 2, "wanted": 2,
                "people": [{"account": "bob", "level": 3}, {"account": "carol", "level": 3}],
                "accepting": false, "declining": false}])
    );
    // The team they are a member of invites somebody: no invite of theirs.
    let events = host.node.invite_members(TEAM, &[(LONGEST, 1)], "alice");
    let held = step(&mut host, &shared, page, "another invited", events);
    assert_eq!(
        held["shared"][0]["invited"],
        json!([{"account": LONGEST, "level": 1, "by": "alice"}])
    );
    // Another account invites them, and they decline that in their terminal: the service's
    // event of it ends THEIR invite by itself (no record follows a decline, nothing is read).
    let events = host
        .node
        .invite_members("larimerllc", &[(HASHED, 2)], "alice");
    step(&mut host, &shared, page, "invited again", events);
    let events = host.node.end_invite("larimerllc", HASHED, 2);
    step(
        &mut host,
        &shared,
        page,
        "declined in their terminal",
        events,
    );
    assert_eq!(host.reads.len(), 0);
    // They accept here, by the name the row shows: it shows on that row at once ...
    host.answer_invite("famtrust", true);
    let (held, pending) = all(&mut host, &shared, page);
    assert_eq!(
        (pending, &held["invites"][0]["accepting"]),
        (true, &json!(true))
    );
    // ... and the service's event of it (the invite ended, the record with them in it) ends that.
    let events = host.node.accept_invite("famtrust", HASHED);
    host.block(events);
    let (held, _) = all(&mut host, &shared, page);
    assert_eq!(held, fresh_all(&host.node, HASHED));
}

#[test]
fn an_invite_of_an_account_whose_name_is_long_is_answered_by_that_name() {
    let mut node = Node::default();
    node.block = 40;
    node.reader = "erin".to_string();
    node.set_record("zzteam123", &[("alice", 3)], 1, 1);
    node.set_record(TEAM, &[("alice", 3), (HASHED, 3)], 2, 2);
    node.set_record("larimerllc", &[("alice", 3), ("bob", 3)], 2, 2);
    node.invite_members("zzteam123", &[("erin", 1)], "alice");
    node.invite_members(TEAM, &[("erin", 3)], HASHED);
    node.invite_members("larimerllc", &[("erin", 2)], "bob");
    let mut host = Host::start_with(node, "erin", false);
    host.hold_transactions = true;
    let shared = Prepared::new(SHARED);
    let page = host.open(shared.request());
    let (first, _) = all(&mut host, &shared, page);
    // Her invites, BY NAME as the schema says of the list: the team's is named, and by whom.
    let of = |held: &Value| -> Vec<(String, String)> {
        held["invites"]
            .as_array()
            .unwrap()
            .iter()
            .map(|invite| {
                (
                    invite["account"].as_str().unwrap().to_string(),
                    invite["by"].as_str().unwrap().to_string(),
                )
            })
            .collect()
    };
    let named = |account: &str, by: &str| (account.to_string(), by.to_string());
    assert_eq!(
        of(&first),
        [
            named("larimerllc", "bob"),
            named(TEAM, HASHED),
            named("zzteam123", "alice")
        ]
    );
    // Declined here, by the name the row shows: on that row.
    host.answer_invite(TEAM, false);
    let (held, pending) = all(&mut host, &shared, page);
    assert_eq!(
        (
            pending,
            &held["invites"][1]["declining"],
            &held["invites"][0]["declining"]
        ),
        (true, &json!(true), &json!(false))
    );
    // The chain applied it before its event came: that one is held no more.
    host.node.end_invite(TEAM, "erin", 2);
    host.node.block -= 1;
    host.applied();
    let (held, _) = all(&mut host, &shared, page);
    assert_eq!(
        of(&held),
        [named("larimerllc", "bob"), named("zzteam123", "alice")]
    );
}

#[test]
fn the_names_of_one_answer_are_asked_of_the_host_together_and_once() {
    let mut node = three();
    node.invite_members(TEAM, &[(LONGEST, 3), ("carol", 1)], HASHED);
    let mut host = Host::start(node);
    let shared = Prepared::new(SHARED);
    let page = host.open(shared.request());
    let (first, _) = all(&mut host, &shared, page);
    // (Who is invited, by name as the schema says of the list: the long name is before carol's.)
    assert_eq!(
        first["shared"][1]["invited"],
        json!([{"account": LONGEST, "level": 3, "by": HASHED}, {"account": "carol", "level": 1, "by": HASHED}])
    );
    // ONE asking for the three accounts of the answer whose numbers do not give a name.
    assert_eq!(host.name_calls.len(), 1);
    assert_eq!(
        sorted(host.name_calls[0].clone()),
        sorted(vec![number(TEAM), number(HASHED), number(LONGEST)])
    );
    // What follows names nobody new: the host is not asked again.
    let (_, events) = host.node.propose(TEAM, HASHED, "", &[("tokens", "credit")]);
    step(&mut host, &shared, page, "proposed", events);
    let events = host.node.accept_invite(TEAM, LONGEST);
    step(&mut host, &shared, page, "accepted", events);
    // (A second page that asks the same is answered from what is held and known.)
    let second = host.open(shared.request());
    host.item(second);
    host.withdraw(second);
    assert_eq!(host.name_calls.len(), 1);
    // Somebody new is named by an event: asked then, alone.
    let other = "another-team-member-2026";
    let events = host.node.invite_members(TEAM, &[(other, 1)], "alice");
    host.block(events);
    let (held, _) = all(&mut host, &shared, page);
    assert_eq!(
        held["shared"][1]["invited"],
        json!([{"account": other, "level": 1, "by": "alice"}, {"account": "carol", "level": 1, "by": HASHED}])
    );
    assert_eq!(host.name_calls[1..], [vec![number(other)]]);
}

#[test]
fn an_account_the_host_has_no_spelling_for_is_written_as_the_text_of_its_number() {
    let mut node = team();
    node.invite_members("ourteam12", &[(LONGEST, 1)], HASHED);
    node.unregistered = vec![LONGEST.to_string()];
    let mut host = Host::start_with(node, HASHED, false);
    let shared = Prepared::new(SHARED);
    let page = host.open(shared.request());
    let (first, _) = all(&mut host, &shared, page);
    // The rest of the answer is named all the same.
    assert_eq!(
        first["shared"][0]["invited"],
        json!([{"account": said_by_the_node(LONGEST), "level": 1, "by": HASHED}])
    );
    // It was asked with the others, once: the answer does not wait for a spelling there is none of.
    assert_eq!(host.name_calls.len(), 1);
    assert_eq!(
        sorted(host.name_calls[0].clone()),
        sorted(vec![number(HASHED), number(LONGEST)])
    );
    // The account is registered since: the next answer names it (it was not kept as nameless).
    host.node.unregistered.clear();
    let (_, events) = host
        .node
        .propose("ourteam12", "bob", "", &[("tokens", "credit")]);
    step(&mut host, &shared, page, "proposed", events);
    assert_eq!(host.name_calls[1..], [vec![number(LONGEST)]]);
}

#[test]
fn a_host_that_fails_the_names_fails_the_answer_that_had_one_to_name() {
    let mut host = Host::start_with(team(), HASHED, false);
    host.names_fail = Some("this host names no account".to_string());
    let shared = Prepared::new(SHARED);
    let page = host.open(shared.request());
    assert!(host.items(page).is_empty());
    assert!(host
        .reply(page)
        .unwrap()
        .unwrap_err()
        .contains("this host names no account"));
}

/// What the service lists of alice's proposals: one of each (number, account as the service says it),
/// every one holding the same one action of auth-multi.
fn listed(proposals: &[(u64, &str)], method: &str, data: &[u8]) -> String {
    let rows: Vec<Value> = proposals
        .iter()
        .map(|(id, account)| {
            json!({
                "id": id.to_string(), "account": account, "onBehalfOf": [], "pointsAt": 0,
                "proposer": "alice", "reason": "", "proposed": "2026-12-14T02:15:00Z",
                "expires": "2026-12-21T02:15:00Z", "expired": false, "control": true,
                "approved": [], "rejected": [], "canStillApprove": [], "approvalsNeeded": 2,
                "approvals": 0, "complete": false, "steps": [], "sentAs": account,
                "actions": [{ "sender": account, "service": "auth-multi", "method": method, "rawData": hex(data) }],
            })
        })
        .collect();
    json!({ "data": { "proposedBy": rows } }).to_string()
}

/// A change of an account's people is proposed, and the proposal's number
/// is found among what the service lists of the person's: THE ACCOUNT'S,
/// which the page says by name and the service as the text of its number.
/// (A later proposal of another account that holds the same change is not it.)
#[test]
fn a_change_proposed_to_an_account_whose_name_is_long_is_found_again_by_the_accounts_number() {
    let mut host = Host::start(three());
    let member = |account: &str, level: &str| Member {
        account: account.to_string(),
        level: level.to_string(),
        ..Member::default()
    };
    let members = vec![
        member("alice", "approve"),
        member(HASHED, "approve"),
        member("bob", "view"),
    ];
    let change = set_record_args(TEAM, &members, 2, 2, false, 604_800).unwrap();
    host.answers.push((
        "proposedBy(".to_string(),
        listed(
            &[(41, &said_by_the_node(TEAM)), (57, "larimerllc")],
            "setrecord",
            &change,
        ),
    ));
    let request = host.send(
        APP,
        VIEW,
        "propose_set_record",
        psio::to_pssz(&(
            TEAM.to_string(),
            members,
            2u8,
            2u8,
            false,
            604_800u32,
            "a third".to_string(),
        )),
    );
    assert_eq!(host.reply(request), Some(Ok(psio::to_pssz(&41u64))));
}

#[test]
fn an_invite_proposed_to_an_account_whose_name_is_long_is_found_again_by_the_accounts_number() {
    let mut host = Host::start(three());
    let invites = vec![Invite {
        person: "erin".to_string(),
        level: "view".to_string(),
    }];
    let change = invite_members_args(TEAM, &invites).unwrap();
    host.answers.push((
        "proposedBy(".to_string(),
        listed(
            &[(43, &said_by_the_node(TEAM)), (58, "larimerllc")],
            "invitemembers",
            &change,
        ),
    ));
    let request = host.send(
        APP,
        VIEW,
        "propose_invite_members",
        psio::to_pssz(&(TEAM.to_string(), invites, "the auditor".to_string())),
    );
    assert_eq!(host.reply(request), Some(Ok(psio::to_pssz(&43u64))));
}

/// THE SEND IS THE PERSON'S OWN TRANSACTION (`approve_and_send`, `send`),
/// and whose picture it changes is found by the person's NUMBER: what the
/// chain applied for somebody whose name is long is open no more at once,
/// before the service's events of it come.
#[test]
fn what_a_person_whose_name_is_long_approved_and_sent_is_open_no_more_at_once() {
    let mut host = Host::start_with(team(), HASHED, false);
    host.hold_transactions = true;
    let shared = Prepared::new(SHARED);
    let page = host.open(shared.request());
    host.item(page);
    // The approval that completes bob's proposal, with its send.
    host.approve_and_send(31);
    host.item(page);
    host.applied();
    let (held, _) = all(&mut host, &shared, page);
    assert_eq!(held["shared"][0]["waiting"], json!([]));
}

#[test]
fn what_a_person_whose_name_is_long_sent_is_open_no_more_at_once() {
    // (Bob's proposal has its approvals: alice approved it.)
    let mut node = team();
    node.approve(31, "alice");
    let mut host = Host::start_with(node, HASHED, false);
    host.hold_transactions = true;
    let shared = Prepared::new(SHARED);
    let page = host.open(shared.request());
    host.item(page);
    host.send_now(31);
    host.applied();
    // One new answer, and nothing is open in it.
    let open: Vec<Value> = host
        .items(page)
        .iter()
        .map(|item| shared.read(&item.answer)["data"]["shared"][0]["waiting"].clone())
        .collect();
    assert_eq!(open, [json!([])]);
}

/// THE NAMES OF ACCOUNTS, FOR A PAGE (`names`): a page of the app that was
/// handed accounts as texts (a name, or the text of a number: what the
/// service's one-shot reads and the old plugin's `describe` say) asks for
/// all of them together and is answered each account's NAME, in order.
/// Whichever text an account came as, its answer is the same one.
fn names_of(host: &mut Host, accounts: &[&str]) -> Result<Vec<String>, String> {
    let asked: Vec<String> = accounts.iter().map(|text| text.to_string()).collect();
    let request = host.send(APP, VIEW, "names", psio::to_pssz(&(asked,)));
    host.reply(request)
        .expect("an answer")
        .map(|bytes| psio::from_pssz::<Vec<String>>(&bytes).unwrap())
}

#[test]
fn a_page_is_told_the_names_of_accounts_it_holds_as_the_texts_of_numbers() {
    let mut host = Host::start(three());
    // Somebody a proposal would add: in no record of the service, and an account all the same.
    host.names.register(LONGEST);
    let before = host.name_calls.len();
    let asked = [
        said_by_the_node(HASHED),
        "alice".to_string(),
        said_by_the_node(TEAM),
        said_by_the_node(LONGEST),
        // (What is no account's text is answered as it came.)
        "Keys".to_string(),
        // (An account given by its name is that account.)
        HASHED.to_string(),
    ];
    let asked: Vec<&str> = asked.iter().map(String::as_str).collect();
    assert_eq!(
        names_of(&mut host, &asked),
        Ok([HASHED, "alice", TEAM, LONGEST, "Keys", HASHED]
            .map(str::to_string)
            .to_vec())
    );
    // ONE asking of the host, for the accounts whose numbers give no name, each once.
    assert_eq!(host.name_calls.len(), before + 1);
    assert_eq!(
        sorted(host.name_calls[before].clone()),
        sorted(vec![number(HASHED), number(TEAM), number(LONGEST)])
    );
    // What the host said is kept: the same asked again asks the host nothing.
    assert_eq!(
        names_of(&mut host, &[&said_by_the_node(TEAM)]),
        Ok(vec![TEAM.to_string()])
    );
    assert_eq!(host.name_calls.len(), before + 1);
    // Nothing was asked of the node for any of it.
    assert_eq!((host.reads.len(), host.queries.len()), (0, 0));
}

#[test]
fn an_account_the_host_cannot_name_is_answered_as_the_text_of_its_number_whichever_text_it_came_as()
{
    let mut node = three();
    node.unregistered = vec![HASHED.to_string()];
    let mut host = Host::start(node);
    assert_eq!(
        names_of(
            &mut host,
            &[&said_by_the_node(HASHED), HASHED, &said_by_the_node(TEAM)]
        ),
        Ok(vec![
            said_by_the_node(HASHED),
            said_by_the_node(HASHED),
            TEAM.to_string()
        ])
    );
}

#[test]
fn a_host_that_fails_the_names_fails_the_asking_for_them() {
    let mut host = Host::start(three());
    host.names_fail = Some("this host names no account".to_string());
    assert_eq!(
        names_of(&mut host, &[&said_by_the_node(TEAM)])
            .map_err(|why| why.contains("this host names no account")),
        Err(true)
    );
    // (Where nothing needs the host, nothing fails.)
    assert_eq!(
        names_of(&mut host, &["alice", "Keys"]),
        Ok(vec!["alice".to_string(), "Keys".to_string()])
    );
}
