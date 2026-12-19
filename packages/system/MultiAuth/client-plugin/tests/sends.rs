//! THE SEND OF AN APPROVED PROPOSAL IS THE PERSON'S OWN TRANSACTION
//! (`approve_and_send`, `send`), against a played host that keeps every
//! transaction it is handed: no node and no broker.
//!
//! - The approval that completes a proposal goes with the send: ONE
//!   transaction, the approval first.
//! - Where the chain refuses that, the approval goes alone, and what the
//!   service says of the proposal afterwards decides what is answered:
//!   complete and not sent (with the chain's own reason), or simply not
//!   yet complete.
//! - Nothing more is sent after anything that is not the chain's refusal.
//! - `send` is the send alone.
//!
//! What the service does with these transactions is its own suite's
//! (packages/system/MultiAuth/service/src/tests/billing.rs).

mod common;

use auth_multi_client_plugin::api::Approved;
use common::{fresh, sample, Host, Prepared, SHARED};
use serde_json::{json, Value};

/// The proposal of `sample()`: bob's, of larimerllc (2 of alice, bob, carol).
const ID: u64 = 31;

fn id_of(data: &[u8]) -> Option<u64> {
    psio::from_pssz::<(u64,)>(data).ok().map(|(id,)| id)
}

/// What the node answers `proposal(id)` with after an approval.
fn proposal_says(complete: bool) -> Option<String> {
    Some(
        json!({"data": {"proposal": {"id": ID.to_string(), "account": "larimerllc", "complete": complete}}})
            .to_string(),
    )
}

fn answer(host: &mut Host, request: u64) -> Result<Approved, String> {
    host.reply(request)
        .expect("an answer")
        .map(|bytes| psio::from_pssz::<Approved>(&bytes).unwrap())
}

fn waiting(host: &mut Host, shared: &Prepared, page: u64) -> Value {
    let item = host.items(page).pop().expect("an answer of the live query");
    shared.read(&item.answer)["data"]["shared"][0]["waiting"].clone()
}

// FAULT: the completing approval is sent without the send, or as two
// transactions, or the send first; or the proposal still shows as open
// (or as pending) after the chain applied both.
#[test]
fn the_approval_that_completes_a_proposal_carries_the_send_in_one_transaction() {
    let mut host = Host::start(sample());
    host.hold_transactions = true;
    let shared = Prepared::new(SHARED);
    let page = host.open(shared.request());
    host.item(page);
    let request = host.approve_and_send(ID);
    // (It shows at once, as not yet confirmed.)
    assert!(host.item(page).pending);
    assert_eq!(
        host.sent_methods(),
        vec![vec!["approve", "sendPreApproved"]]
    );
    assert_eq!(
        host.submitted[0]
            .iter()
            .map(|action| id_of(&action.data))
            .collect::<Vec<_>>(),
        vec![Some(ID), Some(ID)]
    );
    host.applied();
    assert_eq!(
        answer(&mut host, request),
        Ok(Approved {
            sent: true,
            complete: true,
            not_sent: String::new()
        })
    );
    // One transaction, and nothing was asked of the node for it.
    assert_eq!(host.submitted.len(), 1);
    assert_eq!((host.reads.len(), host.queries.len()), (0, 0));
    // It is open no more, before the service's events say so; they change
    // nothing more when they come.
    assert_eq!(waiting(&mut host, &shared, page), json!([]));
    host.node.block -= 1;
    let mut events = host.node.approve(ID, "alice");
    host.node.block -= 1;
    events.extend(host.node.close(ID, 2, "alice"));
    assert_eq!(
        fresh(&host.node, "alice")[0]["waiting"],
        json!([]),
        "the node has it sent"
    );
    host.block(events);
    assert!(host.items(page).is_empty());
}

// FAULT: a send the chain refuses costs the approval (nothing more is
// sent, and the person approves again); or the approval alone is sent
// with the send once more; or the answer says "sent"; or the chain's own
// reason for the send is lost.
#[test]
fn a_send_the_chain_refuses_does_not_cost_the_approval_which_goes_alone() {
    let mut host = Host::start(sample());
    host.hold_transactions = true;
    let shared = Prepared::new(SHARED);
    let page = host.open(shared.request());
    host.item(page);
    let request = host.approve_and_send(ID);
    assert!(host.item(page).pending);
    // The chain refuses the two together: an action of the proposal failed.
    host.refused("chain: the matter is closed");
    assert!(host.reply(request).is_none(), "not answered yet");
    assert_eq!(
        host.sent_methods(),
        vec![vec!["approve", "sendPreApproved"], vec!["approve"]]
    );
    assert_eq!(id_of(&host.submitted[1][0].data), Some(ID));
    // The approval alone is applied. The service says the proposal is
    // complete: it was the send that was refused.
    host.query_answer = proposal_says(true);
    host.applied();
    assert_eq!(
        answer(&mut host, request),
        Ok(Approved {
            sent: false,
            complete: true,
            not_sent: "the matter is closed".to_string()
        })
    );
    assert_eq!(host.submitted.len(), 2);
    // Held: approved by the person, still open, not pending.
    let held = waiting(&mut host, &shared, page);
    assert_eq!(held[0]["approved"], json!(["bob", "alice"]));
    assert_eq!(held[0]["pending"], false);
}

// FAULT: "not sent" is said of a proposal that simply needs others still
// (what the view showed was behind: the chain's refusal of the two
// together is then no failure of anything).
#[test]
fn where_the_proposal_is_not_complete_after_the_approval_nothing_is_said_to_have_failed() {
    let mut host = Host::start(sample());
    host.hold_transactions = true;
    let request = host.approve_and_send(ID);
    host.refused("chain: proposal is not approved: 2 of 3 approvals");
    host.query_answer = proposal_says(false);
    host.applied();
    assert_eq!(
        answer(&mut host, request),
        Ok(Approved {
            sent: false,
            complete: false,
            not_sent: String::new()
        })
    );
    assert_eq!(
        host.sent_methods(),
        vec![vec!["approve", "sendPreApproved"], vec!["approve"]]
    );
}

// FAULT: after a failure that is not the chain's refusal (the person
// said no; no reply came, so it may have been applied; nobody's key) a
// second transaction is signed and sent that nobody asked for.
#[test]
fn nothing_more_is_sent_after_what_is_not_the_chains_refusal() {
    for why in [
        "declined: you did not approve the transaction",
        "unknown-outcome: no reply came",
        "not-signed-in: sign in first",
        "host: no key",
        // (No kind: the answering module's own words, not the chain's.)
        "it could not be sent",
    ] {
        let mut host = Host::start(sample());
        host.hold_transactions = true;
        let shared = Prepared::new(SHARED);
        let page = host.open(shared.request());
        let before = host.item(page);
        let request = host.approve_and_send(ID);
        assert!(host.item(page).pending, "{why}");
        host.refused(why);
        assert_eq!(answer(&mut host, request), Err(why.to_string()), "{why}");
        assert_eq!(host.submitted.len(), 1, "{why}");
        // What it was about shows as it is held: not pending, not approved.
        assert_eq!(host.item(page), before, "{why}");
    }
}

// FAULT: when the approval alone is refused too, the answer says it was
// approved, or the first refusal's reason is given for it, or the
// proposal goes on showing as pending.
#[test]
fn an_approval_the_chain_refuses_alone_too_is_not_approved_and_says_why() {
    let mut host = Host::start(sample());
    host.hold_transactions = true;
    let shared = Prepared::new(SHARED);
    let page = host.open(shared.request());
    let before = host.item(page);
    let request = host.approve_and_send(ID);
    assert!(host.item(page).pending);
    // (Out of fuel is the chain's refusal as well: the approval alone
    // costs less than the two, and is tried.)
    host.refused("out-of-fuel: alice has no fuel left");
    assert!(host.reply(request).is_none());
    assert_eq!(
        host.sent_methods(),
        vec![vec!["approve", "sendPreApproved"], vec!["approve"]]
    );
    host.refused("chain: proposal expired");
    assert_eq!(
        answer(&mut host, request),
        Err("chain: proposal expired".to_string())
    );
    assert_eq!(host.submitted.len(), 2);
    assert_eq!(host.item(page), before);
    assert_eq!(host.queries.len(), 0);
}

// FAULT: "send" carries an approval (refused: already approved), or is
// not the person's own transaction; or a proposal the chain sent still
// shows as open; or one whose send was refused is shown as gone.
#[test]
fn send_is_the_send_alone_and_the_proposal_is_open_until_the_chain_applied_it() {
    let mut node = sample();
    // (Complete at the node: alice approved it already, elsewhere.)
    node.approve(ID, "alice");
    let mut host = Host::start(node);
    host.hold_transactions = true;
    let shared = Prepared::new(SHARED);
    let page = host.open(shared.request());
    let before = host.item(page);
    // Refused: it stays as it was, and nothing more is sent.
    let request = host.send_now(ID);
    assert_eq!(host.sent_methods(), vec![vec!["sendPreApproved"]]);
    assert_eq!(id_of(&host.submitted[0][0].data), Some(ID));
    host.refused("chain: the matter is closed");
    assert_eq!(
        host.reply(request).unwrap().unwrap_err(),
        "chain: the matter is closed"
    );
    assert_eq!(host.submitted.len(), 1);
    assert!(host.items(page).is_empty(), "nothing changed");
    // Applied: open no more, at once.
    let request = host.send_now(ID);
    host.applied();
    assert!(host.reply(request).unwrap().is_ok());
    assert_eq!(
        host.sent_methods(),
        vec![vec!["sendPreApproved"], vec!["sendPreApproved"]]
    );
    let after = host.item(page);
    assert_ne!(after, before);
    assert_eq!(
        shared.read(&after.answer)["data"]["shared"][0]["waiting"],
        json!([])
    );
}
