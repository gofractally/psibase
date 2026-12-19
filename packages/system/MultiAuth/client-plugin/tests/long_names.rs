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
use auth_multi_client_plugin::api::{
    Act, Invite, Member, Proposal, Rendered, Working, WrapAsk, PUBLIC_MEANS,
};
use auth_multi_client_plugin::{
    hex, invite_members_args, propose_args, set_record_args, wrap_id, PackedInvited,
};
use common::{fresh, fresh_all, said as said_by_the_node, Host, Node, Prepared, APP, SHARED, VIEW};
use psibase_client_plugin::envelope::HOST;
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

// ---------------------------------------------------------------------
// WHAT THE HOST IS TOLD OF AN ACTION (`render`, `wrap`, `working_on`,
// `page`): the line of a question the host asks the person, and the
// address of the page that shows it. An action holds accounts as NUMBERS;
// the line says each by its NAME, asked of the host for the whole line
// together, and the address is written with the account's NAME, which is
// what the page's address takes. An account the host has no name for is
// said as the text of its number and gets NO address: never one that
// opens nothing.

/// One of this service's own actions, as the host hands it.
fn own(sender: &str, method: &str, data: Vec<u8>) -> Act {
    Act {
        sender: sender.to_string(),
        service: APP.to_string(),
        method: method.to_string(),
        data,
    }
}

/// `account` proposes to itself what `service` is to do.
fn proposal_to(account: &str, sends: &[(&str, &str)]) -> Act {
    let actions: Vec<Act> = sends
        .iter()
        .map(|(service, method)| Act {
            sender: account.to_string(),
            service: service.to_string(),
            method: method.to_string(),
            data: vec![1, 2, 3],
        })
        .collect();
    own(
        "alice",
        "propose",
        propose_args(account, &actions, "", None).unwrap(),
    )
}

/// What the host is told of an action: (its line, the address that shows it).
fn rendered(host: &mut Host, action: &Act) -> Result<(String, String), String> {
    let request = host.send("home", HOST, "render", psio::to_pssz(&(action.clone(),)));
    host.reply(request).expect("an answer").map(|bytes| {
        let said = psio::from_pssz::<Rendered>(&bytes).unwrap();
        (said.headline, said.detail)
    })
}

fn line(host: &mut Host, action: &Act) -> String {
    rendered(host, action).unwrap().0
}

#[test]
fn the_line_of_an_action_says_every_account_by_its_name_and_the_host_is_asked_once_for_the_line() {
    let mut host = Host::start(three());
    host.names.register(LONGEST);
    // The account proposed to and the service of what it would send: two accounts, ONE asking.
    assert_eq!(
        rendered(&mut host, &proposal_to(TEAM, &[(HASHED, "credit")])),
        Ok((
            "Propose to our-team-of-2026-treasur: tkbznonku · credit".to_string(),
            "/#/our-team-of-2026-treasur/waiting".to_string()
        ))
    );
    assert_eq!(host.name_calls.len(), 1);
    assert_eq!(
        sorted(host.name_calls[0].clone()),
        sorted(vec![number(TEAM), number(HASHED)])
    );
    // What the host said is kept: the lines below that name the same accounts ask it nothing.
    assert_eq!(
        line(
            &mut host,
            &proposal_to(TEAM, &[("tokens", "credit"), ("tokens", "debit")])
        ),
        "Propose to our-team-of-2026-treasur: 2 actions"
    );
    let teams = psio::to_pssz(&(psibase::AccountNumber::from_exact(TEAM).unwrap(),));
    assert_eq!(
        line(&mut host, &own(HASHED, "acceptInvite", teams.clone())),
        "Join our-team-of-2026-treasur"
    );
    assert_eq!(
        line(&mut host, &own(HASHED, "declineInvite", teams)),
        "Decline to join our-team-of-2026-treasur"
    );
    let taken_back = psio::to_pssz(&(
        psibase::AccountNumber::from_exact(TEAM).unwrap(),
        psibase::AccountNumber::from_exact(HASHED).unwrap(),
    ));
    // (A line is at most 60 characters: the end of this one is cut.)
    assert_eq!(
        line(&mut host, &own(TEAM, "withdrawInvite", taken_back)),
        "Take back the invitation of tkbznonku to our-team-of-2026-t…"
    );
    let member = |account: &str, level: &str| Member {
        account: account.to_string(),
        level: level.to_string(),
        ..Member::default()
    };
    let members = [
        member("alice", "approve"),
        member(HASHED, "approve"),
        member("bob", "view"),
    ];
    assert_eq!(
        line(
            &mut host,
            &own(
                TEAM,
                "setRecord",
                set_record_args(TEAM, &members, 2, 2, false, 604_800).unwrap()
            )
        ),
        "Change who controls our-team-of-2026-treasur: 2 of 2, 3 lis…"
    );
    assert_eq!(host.name_calls.len(), 1);
    // Somebody no line named before.
    let invite = |person: &str| Invite {
        person: person.to_string(),
        level: "view".to_string(),
    };
    assert_eq!(
        line(
            &mut host,
            &own(
                TEAM,
                "inviteMembers",
                invite_members_args(TEAM, &[invite(LONGEST)]).unwrap()
            )
        ),
        "Invite abcdefghijklmnopqrstuvwx to our-team-of-2026-treasur"
    );
    assert_eq!(
        line(
            &mut host,
            &own(
                TEAM,
                "inviteMembers",
                invite_members_args(TEAM, &[invite(LONGEST), invite("bob")]).unwrap()
            )
        ),
        "Invite 2 people to our-team-of-2026-treasur"
    );
    // (A new account's name is said the same way where the host has it.)
    let made = psio::to_pssz(&(
        psibase::AccountNumber::from_exact(TEAM).unwrap(),
        2u8,
        2u8,
        vec![PackedInvited {
            person: psibase::AccountNumber::from_exact(LONGEST).unwrap(),
            level: 3,
        }],
    ));
    assert_eq!(
        line(&mut host, &own("alice", "newAccount", made)),
        "Make the shared account our-team-of-2026-treasur: 2 to appr…"
    );
    // One asking more over all of these, for the one account that was new.
    assert_eq!(host.name_calls[1..], [vec![number(LONGEST)]]);
    // Nothing was asked of the node for any line.
    assert_eq!((host.reads.len(), host.queries.len()), (0, 0));
}

#[test]
fn an_account_the_host_cannot_name_is_said_as_the_text_of_its_number_and_gets_no_address() {
    let mut node = three();
    node.unregistered = vec![TEAM.to_string()];
    let mut host = Host::start(node);
    // An account whose number gives its name back: by that name, and the host is not asked.
    assert_eq!(
        rendered(
            &mut host,
            &proposal_to("larimerllc", &[("tokens", "credit")])
        ),
        Ok((
            "Propose to larimerllc: tokens · credit".to_string(),
            "/#/larimerllc/waiting".to_string()
        ))
    );
    assert_eq!(host.name_calls, Vec::<Vec<u64>>::new());
    // The account the host has no name for: the line stands with the text of the number, and there is NO
    // address (`/#/#kqeh.../waiting` opens nothing). The host was asked.
    assert_eq!(
        rendered(&mut host, &proposal_to(TEAM, &[("tokens", "credit")])),
        Ok((
            format!("Propose to {}: tokens · credit", said_by_the_node(TEAM)),
            String::new()
        ))
    );
    assert_eq!(host.name_calls, [vec![number(TEAM)]]);
    // A numbered account's text is no name the page's address takes: no address either.
    assert_eq!(
        rendered(
            &mut host,
            &proposal_to("larimerllc+3", &[("tokens", "credit")])
        ),
        Ok((
            "Propose to larimerllc+3: tokens · credit".to_string(),
            String::new()
        ))
    );
}

#[test]
fn a_host_that_fails_the_names_fails_the_line_that_had_one_to_name() {
    let mut host = Host::start(three());
    host.names_fail = Some("this host names no account".to_string());
    assert_eq!(
        rendered(&mut host, &proposal_to(TEAM, &[("tokens", "credit")]))
            .map_err(|why| why.contains("this host names no account")),
        Err(true)
    );
    // (Where nothing needs the host, nothing fails.)
    assert_eq!(
        line(
            &mut host,
            &proposal_to("larimerllc", &[("tokens", "credit")])
        ),
        "Propose to larimerllc: tokens · credit"
    );
}

/// What `page` answers the host: the address of the account's own page.
fn page_of_account(host: &mut Host, account: &str) -> Result<String, String> {
    let request = host.send("home", HOST, "page", psio::to_pssz(&(account.to_string(),)));
    host.reply(request)
        .expect("an answer")
        .map(|bytes| psio::from_pssz::<String>(&bytes).unwrap())
}

#[test]
fn the_address_of_an_accounts_page_is_written_with_its_name_whichever_text_the_host_hands() {
    let mut host = Host::start(three());
    assert_eq!(
        page_of_account(&mut host, "larimerllc"),
        Ok("/#/larimerllc/people".to_string())
    );
    let people = "/#/our-team-of-2026-treasur/people".to_string();
    assert_eq!(
        page_of_account(&mut host, &said_by_the_node(TEAM)),
        Ok(people.clone())
    );
    assert_eq!(page_of_account(&mut host, TEAM), Ok(people));
    // What a send of the account is waiting on: the proposal that is open, on the account's page.
    let act = Act {
        sender: TEAM.to_string(),
        service: "tokens".to_string(),
        method: "credit".to_string(),
        data: vec![1, 2, 3],
    };
    let working = |host: &mut Host, account: &str| -> String {
        let request = host.send(
            "home",
            HOST,
            "working_on",
            psio::to_pssz(&(account.to_string(), act.clone())),
        );
        let bytes = host.reply(request).expect("an answer").unwrap();
        psio::from_pssz::<Working>(&bytes).unwrap().link
    };
    host.answers.push((
        "working(".to_string(),
        json!({ "data": { "working": { "state": "deciding", "line": "tokens · credit",
            "proposals": [{ "proposal": "31", "state": "deciding" }] } } })
        .to_string(),
    ));
    assert_eq!(
        working(&mut host, &said_by_the_node(TEAM)),
        "/#/our-team-of-2026-treasur/waiting/31"
    );
    host.answers.clear();
    host.answers.push((
        "working(".to_string(),
        json!({ "data": { "working": { "state": "none", "line": "", "proposals": [] } } })
            .to_string(),
    ));
    assert_eq!(
        working(&mut host, &said_by_the_node(TEAM)),
        "/#/our-team-of-2026-treasur/waiting"
    );
    // The host was asked for the account's name once, for all of these.
    assert_eq!(host.name_calls, [vec![number(TEAM)]]);
}

#[test]
fn an_account_the_host_cannot_name_has_no_address_of_a_page() {
    let mut node = three();
    node.unregistered = vec![TEAM.to_string()];
    let mut host = Host::start(node);
    assert_eq!(
        page_of_account(&mut host, &said_by_the_node(TEAM)),
        Ok(String::new())
    );
    host.answers.push((
        "working(".to_string(),
        json!({ "data": { "working": { "state": "deciding", "line": "tokens · credit",
            "proposals": [{ "proposal": "31", "state": "deciding" }] } } })
        .to_string(),
    ));
    let act = Act {
        sender: TEAM.to_string(),
        service: "tokens".to_string(),
        method: "credit".to_string(),
        data: vec![1, 2, 3],
    };
    let request = host.send(
        "home",
        HOST,
        "working_on",
        psio::to_pssz(&(said_by_the_node(TEAM), act)),
    );
    let bytes = host.reply(request).expect("an answer").unwrap();
    let working = psio::from_pssz::<Working>(&bytes).unwrap();
    // What it is waiting on is said all the same; only the address is none.
    assert_eq!(
        (working.state.as_str(), working.link.as_str()),
        ("deciding", "")
    );
}

/// A send of a shared account waits for the person's word on the approval
/// page, which is shown what each action says (`WrapAsk::headlines`): an
/// action of this service by its line, another service's by its service
/// and method. The accounts of all of them are said by name, asked of the
/// host together.
#[test]
fn what_a_send_would_do_is_said_to_the_approval_page_by_name() {
    let mut host = Host::start(three());
    host.answers.push((
        "mayAct(".to_string(),
        json!({ "data": { "mayAct": "approve" } }).to_string(),
    ));
    let actions = vec![
        own(
            "larimerllc",
            "acceptInvite",
            psio::to_pssz(&(psibase::AccountNumber::from_exact(TEAM).unwrap(),)),
        ),
        Act {
            sender: "larimerllc".to_string(),
            service: said_by_the_node(HASHED),
            method: "vote".to_string(),
            data: vec![7],
        },
    ];
    let request = host.send(
        "home",
        HOST,
        "wrap",
        psio::to_pssz(&("larimerllc".to_string(), String::new(), actions.clone())),
    );
    assert!(host
        .reply(request)
        .expect("an answer")
        .is_err_and(|said| said.starts_with("needs-user: auth-multi ")));
    let id = wrap_id("larimerllc", "alice", &actions);
    let request = host.send(APP, VIEW, "pending_wrap", psio::to_pssz(&(id,)));
    let ask = psio::from_pssz::<Option<WrapAsk>>(&host.reply(request).unwrap().unwrap())
        .unwrap()
        .expect("the send that waits");
    assert_eq!(
        ask.headlines,
        ["Join our-team-of-2026-treasur", "tkbznonku · vote"]
    );
    assert_eq!(host.name_calls.len(), 1);
    assert_eq!(
        sorted(host.name_calls[0].clone()),
        sorted(vec![number(TEAM), number(HASHED)])
    );
}

/// What an approver must be told of a proposal beyond its line (a record
/// that would be public: `Proposal::cautions`) is a sentence of this
/// plugin's, shown as it is (the terminal's view shows it under the
/// proposal): it says the account by its name, in every read that answers
/// proposals. (Each read is asked of a plugin that knows no name yet.)
#[test]
fn what_an_approver_is_warned_of_says_the_account_by_its_name() {
    let members = [Member {
        account: "alice".to_string(),
        level: "approve".to_string(),
        ..Member::default()
    }];
    let public = set_record_args(TEAM, &members, 1, 1, true, 604_800).unwrap();
    let rows: Value = serde_json::from_str(&listed(
        &[(41, &said_by_the_node(TEAM))],
        "setrecord",
        &public,
    ))
    .unwrap();
    let rows = &rows["data"]["proposedBy"];
    let one = |text: &str| psio::to_pssz(&(text.to_string(),));
    let mut warned: Vec<(&str, Vec<String>, Vec<Vec<u64>>)> = Vec::new();
    for (read, field, args, answer) in [
        ("awaiting", "awaiting", one("alice"), rows.clone()),
        ("proposals_of", "proposalsOf", one(TEAM), rows.clone()),
        ("proposed_by", "proposedBy", one("alice"), rows.clone()),
        ("ready_of", "readyOf", one(TEAM), rows.clone()),
        (
            "proposal",
            "proposal",
            psio::to_pssz(&(41u64,)),
            rows[0].clone(),
        ),
    ] {
        auth_multi_client_plugin::names::as_new();
        let mut host = Host::start(three());
        host.answers.push((
            format!("{field}("),
            json!({ "data": { field: answer } }).to_string(),
        ));
        let request = host.send(APP, VIEW, read, args);
        let answer = host.reply(request).unwrap().unwrap();
        let cautions = match read {
            "proposal" => {
                psio::from_pssz::<Option<Proposal>>(&answer)
                    .unwrap()
                    .unwrap()
                    .cautions
            }
            _ => psio::from_pssz::<Vec<Proposal>>(&answer).unwrap()[0]
                .cautions
                .clone(),
        };
        warned.push((read, cautions, host.name_calls.clone()));
    }
    // By name, and the host was asked once for the name.
    let by_name = vec![format!(
        "our-team-of-2026-treasur would be public. {PUBLIC_MEANS}"
    )];
    assert_eq!(
        warned,
        [
            "awaiting",
            "proposals_of",
            "proposed_by",
            "ready_of",
            "proposal"
        ]
        .map(|read| (read, by_name.clone(), vec![vec![number(TEAM)]]))
    );
}
