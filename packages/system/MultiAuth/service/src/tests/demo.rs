//! The demo state of tools/roles-demo/roles-demo.sh, made here the way
//! the script makes it on a live chain, and read the way the pages read
//! it. Also checks the script's packed actions (actions.json).

use super::queries::{ask, ask_at, data};
use super::*;
use serde_json::{json, Value};

const ACME: AccountNumber = account!("acme");

fn acme_members(dave: u8) -> Vec<Member> {
    let mut members = approvers(&[ALICE, BOB, CAROL]);
    members.push(Member {
        account: Some(DAVE),
        key: None,
        level: dave,
        label: "auditor".into(),
    });
    members
}

fn mint_one() -> Action {
    nft::Wrapper::pack_from(ACME).mint(None)
}

fn make_dave_a_proposer() -> Action {
    set_record(ACME, acme_members(PROPOSE), 2, 2, false)
}

// FAULT: the script's packed actions are not what the services pack
// (the demo's proposals would hold actions that fail when sent); or the
// state the script builds does not read, through the queries, as the
// pages are told it does.
#[psibase::test_case(packages("MultiAuth", "TestDefiner", "AuthSig", "AuthDelegate", "Nft"))]
fn the_demo_state_reads_as_the_pages_are_told(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let script: Value = serde_json::from_str(include_str!(
        "../../../../../../tools/roles-demo/actions.json"
    ))
    .unwrap();
    assert_eq!(script["mint"], psio::to_hex(&mint_one().rawData));
    assert_eq!(
        script["make_dave_a_proposer"],
        psio::to_hex(&make_dave_a_proposer().rawData)
    );

    for name in [ALICE, BOB, CAROL, DAVE, ASKER] {
        open_account(&chain, name);
    }
    role_with(&chain, ACME, acme_members(VIEW), 2, 2, false);
    let propose = |who: AccountNumber, reason: &str, action: Action, lifetime: Option<u32>| {
        Wrapper::push_from(&chain, who)
            .propose(ACME, vec![action], reason.into(), lifetime)
            .get()
            .unwrap()
    };
    let expired = propose(
        ALICE,
        "Mint a badge for the spring fair",
        mint_one(),
        Some(MIN_LIFETIME),
    );
    let executed = propose(ALICE, "Mint the membership badge", mint_one(), None);
    assert!(Wrapper::push_from(&chain, BOB).approve(executed).get()?);
    ok(send(&chain, BOB, executed));
    let open = propose(ALICE, "Mint a badge for the new office", mint_one(), None);
    let control = propose(CAROL, "Let dave propose", make_dave_a_proposer(), None);
    chain.start_block_after(MicroSeconds::from_ticks(
        (MIN_LIFETIME as i64 + 5) * 1_000_000,
    ));
    assert_eq!(Wrapper::push_from(&chain, DAVE).sweep(10).get()?, 1);

    // Home's menu.
    let menu = |who: AccountNumber| {
        data(
            &ask_at(
                &chain,
                roles::SERVICE,
                Some(who),
                &format!(r#"rolesOf(who: "{who}") {{ account level waiting }}"#),
            ),
            "rolesOf",
        )
    };
    assert_eq!(
        menu(BOB),
        json!([{"account": "acme", "level": "approve", "waiting": 2}])
    );
    assert_eq!(
        menu(ALICE),
        json!([{"account": "acme", "level": "approve", "waiting": 1}])
    );
    assert_eq!(
        menu(DAVE),
        json!([{"account": "acme", "level": "view", "waiting": 0}])
    );

    // The Waiting tab, for bob; and what dave, who only views, reads.
    let waiting = data(
        &ask(
            &chain,
            Some(BOB),
            r#"awaiting(person: "bob") { id reason control approvals approvalsNeeded }"#,
        ),
        "awaiting",
    );
    assert_eq!(
        waiting,
        json!([
            {"id": open, "reason": "Mint a badge for the new office", "control": false,
             "approvals": 1, "approvalsNeeded": 2},
            {"id": control, "reason": "Let dave propose", "control": true,
             "approvals": 1, "approvalsNeeded": 2},
        ])
    );
    let history = data(
        &ask(
            &chain,
            Some(DAVE),
            r#"history(account: "acme") { id outcome reason }"#,
        ),
        "history",
    );
    assert_eq!(
        history,
        json!([
            {"id": executed, "outcome": "executed", "reason": "Mint the membership badge"},
            {"id": expired, "outcome": "expired", "reason": "Mint a badge for the spring fair"},
        ])
    );
    // The open change of control goes through like any other, and then
    // dave may propose.
    assert!(Wrapper::push_from(&chain, ALICE).approve(control).get()?);
    ok(send(&chain, ALICE, control));
    assert_eq!(
        menu(DAVE),
        json!([{"account": "acme", "level": "propose", "waiting": 0}])
    );
    Ok(())
}
