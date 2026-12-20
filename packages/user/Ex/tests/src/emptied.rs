//! AN EMPTIED POOL ROW DOES NOT STOP THE MARKET (`actions-2.md` at K4, 9m
//! and rule 24, the lines of 19 Dec: "no action fails because the POOL
//! row cannot make a payment that is not the action's purpose"). The
//! model's typed test of that name (`model/tests/hand2.rs`), on a chain.
//!
//! THE STATE is the shared vector `due-cover-excess` to its step 22,
//! played by the stage 2 driver, every step compared and audited. One
//! account has brought the POOL row of the quote token to 82 atoms, by an
//! entry of an exact amount and a claim.
//!
//! 19 Dec, ruling C (3), WHY 82 AND NOT THE MODEL'S 12. The model's typed
//! test makes its state (`pool_row_scenario(true)`) UNDER THE DEBT LIMIT
//! AS IT WAS READ BEFORE (its fault `DebtLimitOfReserve`, planted while
//! the script runs and taken off at its end): with the rules as built no
//! entry leaves that row under 51 atoms, the excess of its "thirty days
//! on". A chain has only the rules as built, so this test stands where
//! the VECTOR does: its row of 82 atoms, and the time of its own next
//! step, 1,084,473 s on, when the excess is 99.
//!
//! 1,084,473 s ON, the first action of the market makes a clock step that
//! charges, and its K1 covers carol's whole debt by a sale that raises 99
//! quote more than she owes: an excess the row does not hold. Sent
//! untested (the rule before), that transfer fails in the token service,
//! and with it EVERY action of the market that makes its clock step: one
//! account has stopped the market. With the due figure the 99 are owed to
//! carol and every action goes on.
//!
//! EVERY ACTION OF THE MODEL'S LIST, EACH FROM THAT SAME STATE, AND THE
//! MODEL OF THIS TREE ANSWERS EACH WHEN THE TEST RUNS: the vector to its
//! step 22 and the one action after it, by the model's CHECKED run
//! (`ex_model::vector::write`). What the chain says of an action is
//! compared with that answer; the list's own words are compared with it
//! too, so that the list cannot outlive the model unseen. The model plays
//! each on a copy of its state; a chain has no copies, so each is sent in
//! a transaction of TWO actions: the action, then one that is always
//! refused in words no action of the list says (`open` of a token that
//! does not exist: `no token`). The transaction is undone either way, so
//! the next finds the state the last found. Its refusal says what the
//! first action did: `no token`, it was ACCEPTED; anything else is the
//! first action's own refusal.
//!
//! Then the play goes on for good, as the vector's does: a poke (the
//! cover, 99 owed), carol's `claimDue` (`pool is lent out`), a repayment
//! of bob's into the row, her `claimDue` paid, and `nothing to claim`.

use super::bench::*;
use super::driver::{folder, fresh_chain, num, SHIFT};
use super::driver2::{actions_of, push, push_all, stepped};
use crate::rules::{pool_row, spot};
use psibase::*;
use serde_json::{json, Value};

/// The vector's time of the emptied row (the model's `EMPTIED_AT`).
const EMPTIED_AT: u32 = 7_777_621;
/// How long after it the vector's own next step comes: the poke whose
/// cover raises more over carol's debt than the row holds.
const COVERED_AFTER: u32 = 1_084_473;
/// What the POOL row of the quote token holds once dave has emptied it.
const ROW: u64 = 82;

#[test]
fn an_emptied_pool_row_does_not_stop_the_market() {
    let path = format!("{}/due-cover-excess.vec.json", folder("vectors/stage2"));
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
    let mut vector: Value = serde_json::from_str(&text).unwrap();
    // To its step 22: dave's claim for order 1, which leaves the row with 82 atoms. Its step 23 is the poke
    // this test's actions stand beside: its time, what its cover sends, and (step 28, her claim paid) what
    // it leaves owed.
    let at = EMPTIED_AT + COVERED_AFTER;
    let steps = vector["steps"].as_array_mut().unwrap();
    assert_eq!(
        (
            steps[22]["action"].as_str(),
            num(&steps[22]["time"]),
            steps[23]["action"].as_str(),
            num(&steps[23]["time"]),
            steps[28]["action"].as_str(),
        ),
        (
            Some("claim"),
            EMPTIED_AT as u64,
            Some("poke"),
            at as u64,
            Some("claimDue")
        ),
        "the vector `due-cover-excess` is not the scenario this test was written on"
    );
    let amounts = |step: &Value| -> Vec<u64> {
        step["expect"]["transfers"]
            .as_array()
            .expect("the step's transfers")
            .iter()
            .map(|t| num(&t["amount"]))
            .collect()
    };
    let (covered, owed) = (amounts(&steps[23]), amounts(&steps[28])[0]);
    assert!(
        owed > ROW,
        "the excess, {owed}, is not more than the row holds"
    );
    steps.truncate(23);
    // (The model's names; the chain's are the rig's.)
    let scenario = vector.clone();
    let (vector, people) = super::people::on_chain(&vector).unwrap();
    let (run, _) = stepped(fresh_chain(), &vector)
        .unwrap_or_else(|why| panic!("the scenario: {why}\n  ({})", people.legend()));
    let who = |name: &str| acct(people.name(name).unwrap_or(name));
    let (alice, bob, carol) = (who("alice"), who("bob"), who("carol"));
    let m = run.b.market(1);
    let pool = pool_row(EX, 1);
    let due = |b: &Bench| {
        (
            b.position(carol, 1).map_or(0, |p| p.due_quote),
            b.debts(1)[1].due,
        )
    };
    assert_eq!(
        run.b.at(m.quote, pool),
        ROW,
        "the POOL row of the quote token"
    );
    assert_eq!(due(&run.b), (0, 0));

    // 1,084,473 s ON, one block.
    run.b
        .chain
        .start_block_at(BlockTime::from_ticks(SHIFT + at));

    let any_buy = json!({ "quote": "18446744073709551615", "base": "1" });
    let any_sell = json!({ "quote": "1", "base": "18446744073709551615" });
    let take = |mode: u8, side: u8, price: &Value| {
        json!({ "market": 1, "mode": mode, "side": side, "amount": "1000",
            "worstPrice": price, "atLeast": "0" })
    };
    let order = |side: u8, amount: &str, quote: &str, kind: u8| {
        json!({ "order": { "market": 1, "mode": 0, "side": side, "amount": amount,
            "limit": { "quote": quote, "base": "8" }, "kind": kind } })
    };
    let margin = |token: u8, amount: &str| json!({ "market": 1, "token": token, "amount": amount });
    let poke = || json!({ "market": 1 });
    // The model's list, in its order, and beside each the words of the action's own rule (None: accepted).
    // Bob's margin take would borrow of a row that holds 82 (9m: the borrow is its means);
    // carol's `payBack` finds nothing owed once its clock step's cover repaid her whole debt; dave's `claim`
    // has nothing else to do (order 1 stays on the book); his notice and alice's exit claim have no object.
    let listed: [(&str, &str, Value, Option<&str>); 27] = [
        ("alice", "poke", poke(), None),
        ("alice", "take", take(0, 0, &any_buy), None),
        ("alice", "take", take(0, 1, &any_sell), None),
        (
            "bob",
            "take",
            take(1, 0, &any_buy),
            Some("pool is lent out"),
        ),
        // An order that rests, one that crosses, a lend order.
        ("alice", "placeLimit", order(1, "1000", "1040", 0), None),
        ("alice", "placeLimit", order(0, "1000", "1040", 0), None),
        ("alice", "placeLimit", order(0, "1000000", "792", 2), None),
        (
            "alice",
            "enterPool",
            json!({ "market": 1, "base": "1000", "quote": "122650", "atLeast": "0" }),
            None,
        ),
        (
            "alice",
            "enterInProportion",
            json!({ "market": 1, "token": 2, "amount": "1000000",
                "atMost": "18446744073709551615" }),
            None,
        ),
        (
            "bob",
            "payBack",
            json!({ "market": 1, "amount": "1000000", "worstPrice": any_sell }),
            None,
        ),
        (
            "carol",
            "payBack",
            json!({ "market": 1, "amount": "1000", "worstPrice": any_sell }),
            Some("nothing owed"),
        ),
        ("alice", "cover", json!({ "market": 1, "max": 8 }), None),
        ("dave", "cancel", json!({ "order": "1" }), None),
        ("dave", "cancelAll", json!({ "market": 1 }), None),
        (
            "dave",
            "claim",
            json!({ "order": "1" }),
            Some("pool is lent out"),
        ),
        (
            "dave",
            "giveNotice",
            json!({ "order": "1" }),
            Some("not needed"),
        ),
        (
            "alice",
            "claimExit",
            json!({ "market": 1 }),
            Some("nothing to claim"),
        ),
        ("alice", "cancelExit", json!({ "market": 1 }), None),
        (
            "dave",
            "exitPool",
            json!({ "market": 1, "shares": "1000", "atLeast": { "base": "0", "quote": "0" } }),
            None,
        ),
        // Carol's own way out through `ex`: more collateral, a repayment of all she owes.
        ("carol", "toMargin", margin(1, "100000"), None),
        ("carol", "toMargin", margin(2, "500000"), None),
        ("carol", "credit", poke(), None),
        // Bob's repayment, which would put tokens into the row.
        ("bob", "toMargin", margin(2, "1000000"), None),
        ("bob", "toMargin", margin(1, "1000"), None),
        ("bob", "toSpot", margin(1, "1000"), None),
        ("bob", "withdrawMargin", margin(1, "1000"), None),
        ("bob", "credit", poke(), None),
    ];
    // What a transaction of (the action, then the action that is always refused) answers.
    const ACCEPTED: &str = "no token";
    let would = |sender: AccountNumber, action: Action| {
        let never = crate::Wrapper::pack_from(sender).open(run.token(999));
        refusal(&push_all(&run.b.chain, vec![action, never]))
    };
    let (mut accepted, mut refused) = (0, 0);
    let mut unlike = Vec::new();
    for (name, action, args, words) in listed {
        // THE MODEL'S ANSWER, on its own copy of the state: the vector to its step 22, then this action.
        let mut play = scenario.clone();
        play["steps"]
            .as_array_mut()
            .unwrap()
            .push(json!({ "time": at, "sender": name, "action": action, "args": args.clone() }));
        let answered = ex_model::vector::write(&play, ex_model::Faults::NONE)
            .unwrap_or_else(|t| panic!("the model's checked run of {name}'s {action} {args}: {t}"));
        let says = answered["steps"][23]["expect"]["refused"]
            .as_str()
            .map(str::to_string);
        if says.as_deref() != words {
            unlike.push(format!(
                "{name}'s {action} {args}: the model answers {says:?}, this list says {words:?}"
            ));
        }
        let sender = who(name);
        let (mut actions, _) = actions_of(&run, sender, action, &args);
        assert_eq!(actions.len(), 1, "{action} is one action");
        let got = would(sender, actions.pop().unwrap());
        assert_eq!(
            got.as_deref(),
            Some(says.as_deref().unwrap_or(ACCEPTED)),
            "{name}'s {action} {args}: `{ACCEPTED}` is the second action's refusal and says the first was accepted ({})",
            people.legend()
        );
        match says {
            None => accepted += 1,
            Some(_) => refused += 1,
        }
    }
    assert!(
        unlike.is_empty(),
        "THE LIST OF THIS TEST IS NOT THE MODEL'S ANY MORE: {unlike:#?}"
    );
    // The owner's `setParams` of the market makes its clock step too.
    let params = crate::MarginParams {
        minDebtPpm: 1,
        ..run.b.params(1).expect("the market's parameters")
    };
    assert_eq!(
        would(EX, crate::Wrapper::pack_from(EX).setParams(1, params)).as_deref(),
        Some(ACCEPTED),
        "the owner's setParams"
    );
    assert_eq!((accepted, refused), (22, 5));
    // Nothing of them stands: the row, the figures, carol's debt.
    assert_eq!(run.b.at(m.quote, pool), ROW);
    assert_eq!(due(&run.b), (0, 0));
    assert!(run.b.position(carol, 1).is_some_and(|p| p.ds_quote > 0));

    // THE PLAY GOES ON, as the vector's step 23. Alice's poke: the clock's K1 covers carol whole (3,299 base
    // leave her row with fee and penalty; reward 1); the excess of 99 is OWED, nothing of it is sent, and
    // the row is as it was.
    let sent = |trace: &TransactionTrace, what: &str| {
        assert_eq!(refusal(trace), None, "{what}");
        let mut sent = Vec::new();
        collect(&trace.action_traces, &mut sent);
        sent
    };
    let ex = |sender: AccountNumber| crate::Wrapper::pack_from(sender);
    let poked = sent(&push(&run.b.chain, ex(alice).poke(1)), "alice's poke");
    assert_eq!((covered.as_slice(), owed), ([3_299, 1].as_slice(), 99));
    assert_eq!(
        poked.iter().map(|s| s.amount).collect::<Vec<_>>(),
        covered,
        "the transfers of the poke's cover: {poked:?}"
    );
    assert_eq!(run.b.at(m.quote, pool), ROW);
    let hers = run.b.position(carol, 1).expect("carol's row stays");
    assert_eq!((hers.ds_quote, hers.held_quote), (0, 0));
    assert_eq!(due(&run.b), (owed, owed));
    // She claims what she is due once the row holds it.
    assert_eq!(
        refusal(&push(&run.b.chain, ex(carol).claimDue(1))).as_deref(),
        Some("pool is lent out")
    );
    sent(
        &push(&run.b.chain, ex(bob).toMargin(1, m.quote, 1_000)),
        "bob's repayment",
    );
    let claimed = sent(
        &push(&run.b.chain, ex(carol).claimDue(1)),
        "carol's claimDue",
    );
    assert_eq!(claimed.len(), 1, "{claimed:?}");
    assert_eq!(
        (
            claimed[0].token,
            claimed[0].from,
            claimed[0].to,
            claimed[0].amount,
            claimed[0].data.get("w").and_then(|w| w.as_str())
        ),
        (m.quote, pool, spot(EX, carol), owed, Some("due"))
    );
    assert_eq!(due(&run.b), (0, 0));
    assert_eq!(
        refusal(&push(&run.b.chain, ex(carol).claimDue(1))).as_deref(),
        Some("nothing to claim")
    );
    // What the bench holds of every row, whatever this test asked.
    run.b.chain.finish_block();
    let mut faults = run.b.audit();
    faults.extend(run.b.audit2());
    assert!(faults.is_empty(), "the audit at the end: {faults:#?}");
}
