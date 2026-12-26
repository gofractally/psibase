//! `union-vote` on a tester chain. Each test names the fault of the
//! implementation it is there to catch.

#![allow(non_snake_case)]

use crate::tables::{Member, Motion, MotionTable, Union, UnionTable};
use crate::{Wrapper, EXECUTED, EXPIRED, MAX_PAST, OPEN, WITHDRAWN};
use p256::ecdsa::{signature::hazmat::PrehashSigner, Signature, SigningKey};
use p256::pkcs8::EncodePublicKey;
use psibase::services::{accounts, auth_sig, nft};
use psibase::*;

const UNION: AccountNumber = account!("tradeunion");
const LLC: AccountNumber = account!("larimerllc");
const DAVE: AccountNumber = account!("dave");
const ERIN: AccountNumber = account!("erin");
const FRANK: AccountNumber = account!("franksons");
const HARBOR: AccountNumber = account!("harborcoop");
/// Somebody who is no member.
const MALLORY: AccountNumber = account!("mallory");

/// The voting period of the test union, seconds.
const PERIOD: u32 = 3 * 24 * 60 * 60;

const NOT_MEMBER: &str = "only a member of the union";
const CLOSED: &str = "the motion is closed";
const NOT_PASSED: &str = "the motion has not passed";

// Public, deterministic test keys; never keys of anything real.
fn key(n: u8) -> SigningKey {
    SigningKey::from_bytes((&[n; 32]).into()).unwrap()
}

fn public(key: &SigningKey) -> Vec<u8> {
    key.verifying_key()
        .to_public_key_der()
        .unwrap()
        .as_bytes()
        .to_vec()
}

/// A transaction's claim for `key`: it names the code that checks the key
/// by the id of that code, read from the chain (never the checker
/// account's number).
fn claim(chain: &Chain, key: &SigningKey) -> Claim {
    chain.key_claim(&public(key))
}

fn sign(key: &SigningKey, digest: &[u8]) -> Vec<u8> {
    let signature: Signature = key.sign_prehash(digest).unwrap();
    // The verifiers only accept the low-S form.
    signature
        .normalize_s()
        .unwrap_or(signature)
        .to_bytes()
        .to_vec()
}

/// Pushes `actions` as one transaction signed with `keys` (and carrying
/// their claims): with none, UNSIGNED, with no claim at all.
fn push(chain: &Chain, actions: Vec<Action>, keys: &[&SigningKey]) -> TransactionTrace {
    // (A new block: the same actions pushed again are another transaction.)
    chain.start_block();
    let mut tx = Transaction {
        tapos: Default::default(),
        actions,
        claims: keys.iter().map(|k| claim(chain, k)).collect(),
    };
    chain.fill_tapos(&mut tx, 2);
    // (A claim names code by its id here, and no need goes by an id: the
    // budget is for the verifier of each key's type.)
    let verifiers: Vec<_> = keys
        .iter()
        .map(|k| psibase::verifier_for(&public(k)).unwrap())
        .collect();
    tx.tapos.claimBudget = chain.signature_budget(&verifiers);
    let bytes = psio::to_pssz(&tx);
    // The keys sign for the block the header names (the head), by its
    // whole id (gofractally/psibase#3275)
    let digest = chain.signed_hash(&bytes);
    let proofs = keys.iter().map(|k| sign(k, &digest[..]).into()).collect();
    chain.push(&SignedTransaction {
        transaction: psio::pssz::Nested::unchecked(bytes),
        proofs,
        subjectiveData: None,
    })
}

#[track_caller]
fn ok(trace: TransactionTrace) {
    trace.ok().unwrap();
}

/// The transaction failed, and the chain said `text`.
#[track_caller]
fn refused(trace: TransactionTrace, text: &str) {
    trace.match_error(text).unwrap();
}

/// What a transaction sent as the union is refused with when the union's
/// auth service says no.
fn no_authority() -> String {
    format!("Authorization for {}", UNION)
}

fn members(list: &[(AccountNumber, u32)]) -> Vec<Member> {
    list.iter()
        .map(|(account, votes)| Member {
            account: *account,
            votes: *votes,
        })
        .collect()
}

/// Puts the new account `name` under union-vote: its union first, then
/// the service, then its members into the registry of roles.
fn union_of(chain: &Chain, name: AccountNumber, list: &[(AccountNumber, u32)]) {
    chain.new_account(name).unwrap();
    ok(push(
        chain,
        vec![
            Wrapper::pack_from(name).setUnion(name, members(list), PERIOD),
            accounts::Wrapper::pack_from(name).setAuthServ(Wrapper::SERVICE),
            // (anybody may)
            Wrapper::pack_from(MALLORY).refresh(name),
        ],
        &[],
    ));
}

/// The demo's union: 60 votes held by five members, all on auth-any
/// (whoever sends as them is taken at their word), and mallory outside.
/// Half of all votes is 30.
fn trade_union(chain: &Chain) {
    for name in [LLC, DAVE, ERIN, FRANK, HARBOR, MALLORY] {
        chain.new_account(name).unwrap();
    }
    union_of(
        chain,
        UNION,
        &[(LLC, 12), (DAVE, 20), (ERIN, 16), (FRANK, 6), (HARBOR, 6)],
    );
}

/// The action the motions hold: the union mints the NFT `id`. What it
/// leaves says who sent it: the NFT's issuer.
fn mint(sender: AccountNumber, id: u32) -> Action {
    nft::Wrapper::pack_from(sender).mint(Some(id))
}

fn issuer_of(chain: &Chain, id: u32) -> Option<AccountNumber> {
    nft::Wrapper::push_from(chain, MALLORY)
        .getNft(id)
        .get()
        .unwrap()
        .map(|nft| nft.issuer)
}

fn stored(chain: &Chain, id: u64) -> Option<Motion> {
    chain.open::<_, MotionTable>().get_index_pk().get(&id)
}

fn union_row(chain: &Chain, account: AccountNumber) -> Option<Union> {
    chain.open::<_, UnionTable>().get_index_pk().get(&account)
}

fn propose(chain: &Chain, who: AccountNumber, actions: Vec<Action>, voteYes: bool) -> u64 {
    Wrapper::push_from(chain, who)
        .propose(UNION, "Pay the printer".into(), actions, voteYes)
        .get()
        .unwrap()
}

/// `who` votes; whether the motion has passed with it.
fn vote(chain: &Chain, who: AccountNumber, id: u64, yes: bool) -> bool {
    Wrapper::push_from(chain, who).vote(id, yes).get().unwrap()
}

fn execute(chain: &Chain, who: AccountNumber, id: u64) -> TransactionTrace {
    push(chain, vec![Wrapper::pack_from(who).execute(id)], &[])
}

fn after(chain: &Chain, seconds: u32) {
    chain.start_block_after(MicroSeconds::from_ticks(seconds as i64 * 1_000_000));
}

/// The members the registry holds for `account` under this service.
fn told(chain: &Chain, account: AccountNumber) -> Vec<(AccountNumber, u8)> {
    let mut rows: Vec<(AccountNumber, u8)> = chain
        .open::<_, roles::tables::RoleTable>()
        .get_index_pk()
        .iter()
        .filter(|row| row.account == account && row.authService == Wrapper::SERVICE)
        .map(|row| (row.user, row.level))
        .collect();
    rows.sort_by_key(|(user, _)| user.to_string());
    rows
}

// FAULT: the yes votes are counted by members (heads) instead of by the
// votes they hold; or against the votes cast instead of against all.
#[psibase::test_case(packages("UnionVote", "Nft"))]
fn a_motion_passes_by_votes_held_not_by_heads(chain: psibase::Chain) -> Result<(), psibase::Error> {
    trade_union(&chain);

    // Three of five members, holding 24 of 60 votes, say yes; nobody
    // says no. A count of heads (3 of 5), or of the votes cast (24 of
    // 24), would pass it.
    let small = propose(&chain, LLC, vec![mint(UNION, 601)], false);
    assert!(!vote(&chain, LLC, small, true));
    assert!(!vote(&chain, FRANK, small, true));
    assert!(!vote(&chain, HARBOR, small, true));
    refused(execute(&chain, FRANK, small), NOT_PASSED);
    assert_eq!(issuer_of(&chain, 601), None);

    // Two of five members, holding 36 of 60, say yes; the three others
    // say no. A count of heads (2 of 5) would refuse it.
    let large = propose(&chain, LLC, vec![mint(UNION, 602)], false);
    assert!(!vote(&chain, LLC, large, false));
    assert!(!vote(&chain, FRANK, large, false));
    assert!(!vote(&chain, HARBOR, large, false));
    assert!(!vote(&chain, DAVE, large, true));
    assert!(vote(&chain, ERIN, large, true));
    ok(execute(&chain, FRANK, large));
    assert_eq!(issuer_of(&chain, 602), Some(UNION));
    Ok(())
}

// FAULT: "more than half" is written "at least half".
#[psibase::test_case(packages("UnionVote", "Nft"))]
fn exactly_half_of_all_votes_is_not_enough(chain: psibase::Chain) -> Result<(), psibase::Error> {
    for name in [DAVE, ERIN, FRANK, MALLORY] {
        chain.new_account(name).unwrap();
    }
    union_of(&chain, UNION, &[(DAVE, 5), (ERIN, 4), (FRANK, 1)]);
    let id = propose(&chain, DAVE, vec![mint(UNION, 611)], true);
    // 5 of 10
    refused(execute(&chain, DAVE, id), NOT_PASSED);
    assert_eq!(issuer_of(&chain, 611), None);
    // 6 of 10
    assert!(vote(&chain, FRANK, id, true));
    ok(execute(&chain, DAVE, id));
    assert_eq!(issuer_of(&chain, 611), Some(UNION));
    Ok(())
}

// FAULT: a member's second vote is taken (its votes are counted twice,
// or it changes what it said after the others relied on it).
#[psibase::test_case(packages("UnionVote", "Nft"))]
fn a_member_votes_once(chain: psibase::Chain) -> Result<(), psibase::Error> {
    trade_union(&chain);
    let id = propose(&chain, LLC, vec![mint(UNION, 621)], false);
    assert!(!vote(&chain, DAVE, id, true));
    // Dave's 20 twice would be 40 of 60.
    refused(
        push(&chain, vec![Wrapper::pack_from(DAVE).vote(id, true)], &[]),
        "already voted",
    );
    refused(
        push(&chain, vec![Wrapper::pack_from(DAVE).vote(id, false)], &[]),
        "already voted",
    );
    let motion = stored(&chain, id).unwrap();
    assert_eq!(motion.votes.len(), 1);
    assert!(motion.votes[0].yes);
    refused(execute(&chain, DAVE, id), NOT_PASSED);
    assert_eq!(issuer_of(&chain, 621), None);
    Ok(())
}

// FAULT: `propose` or `vote` does not ask whether the sender is a member
// (anybody opens motions at the union, or a stranger's vote is stored).
#[psibase::test_case(packages("UnionVote", "Nft"))]
fn only_a_member_proposes_and_votes(chain: psibase::Chain) -> Result<(), psibase::Error> {
    trade_union(&chain);
    refused(
        push(
            &chain,
            vec![Wrapper::pack_from(MALLORY).propose(
                UNION,
                "Pay mallory".into(),
                vec![mint(UNION, 631)],
                true,
            )],
            &[],
        ),
        NOT_MEMBER,
    );
    assert_eq!(stored(&chain, 1), None);

    let id = propose(&chain, DAVE, vec![mint(UNION, 631)], false);
    refused(
        push(
            &chain,
            vec![Wrapper::pack_from(MALLORY).vote(id, true)],
            &[],
        ),
        NOT_MEMBER,
    );
    assert_eq!(stored(&chain, id).unwrap().votes, vec![]);
    Ok(())
}

// FAULT: `checkAuthSys` accepts a member's key (or every member's key)
// for a transaction sent as the union; or accepts an unsigned
// transaction of the union that is not the carrying out of a passed
// motion (another action, an action beside it, a motion not passed).
#[psibase::test_case(packages("UnionVote", "Nft", "AuthSig"))]
fn a_members_signature_does_not_act_for_the_union(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let (dave, erin) = (key(1), key(2));
    for (name, key) in [(DAVE, &dave), (ERIN, &erin)] {
        chain.new_account(name).unwrap();
        let spec = || auth_sig::KeySpec::of(public(key).into());
        ok(push(
            &chain,
            vec![
                auth_sig::Wrapper::pack_from(name).setKeys(spec(), spec()),
                accounts::Wrapper::pack_from(name).setAuthServ(auth_sig::SERVICE),
            ],
            &[],
        ));
    }
    chain.new_account(MALLORY).unwrap();
    // Dave and erin hold every vote of this union.
    union_of(&chain, UNION, &[(DAVE, 20), (ERIN, 16)]);
    let no = no_authority();

    refused(push(&chain, vec![mint(UNION, 641)], &[]), &no);
    refused(push(&chain, vec![mint(UNION, 641)], &[&dave]), &no);
    refused(push(&chain, vec![mint(UNION, 641)], &[&dave, &erin]), &no);
    // Changing the union is no exception.
    refused(
        push(
            &chain,
            vec![Wrapper::pack_from(UNION).setUnion(UNION, members(&[(DAVE, 1)]), PERIOD)],
            &[&dave, &erin],
        ),
        &no,
    );
    assert_eq!(issuer_of(&chain, 641), None);

    // A motion that has not passed: its carrying out, sent by the union
    // with no signature, is not let in either.
    let trace = push(
        &chain,
        vec![Wrapper::pack_from(DAVE).propose(UNION, "Mint".into(), vec![mint(UNION, 641)], false)],
        &[&dave],
    );
    ok(trace);
    let id = 1;
    assert_eq!(stored(&chain, id).unwrap().state, OPEN);
    ok(push(
        &chain,
        vec![Wrapper::pack_from(ERIN).vote(id, true)],
        &[&erin],
    ));
    // 16 of 36
    refused(execute(&chain, UNION, id), &no);

    // Passed (36 of 36): still only the one action is let in.
    ok(push(
        &chain,
        vec![Wrapper::pack_from(DAVE).vote(id, true)],
        &[&dave],
    ));
    refused(push(&chain, vec![mint(UNION, 642)], &[]), &no);
    refused(
        push(
            &chain,
            vec![Wrapper::pack_from(UNION).execute(id), mint(UNION, 642)],
            &[],
        ),
        &no,
    );
    assert_eq!(issuer_of(&chain, 641), None);
    assert_eq!(issuer_of(&chain, 642), None);
    // The one action: the union carries out its motion, unsigned.
    ok(execute(&chain, UNION, id));
    assert_eq!(issuer_of(&chain, 641), Some(UNION));
    // And having done so the union is let in for nothing more.
    refused(execute(&chain, UNION, id), &no);
    Ok(())
}

// FAULT: the union's unsigned transaction is let in because the union has
// SOME motion that passed, whichever action is asked about: a second
// action rides on another motion's passing.
#[psibase::test_case(packages("UnionVote", "Nft"))]
fn the_unsigned_send_is_one_action(chain: psibase::Chain) -> Result<(), psibase::Error> {
    trade_union(&chain);
    let first = propose(&chain, DAVE, vec![mint(UNION, 645)], true);
    assert!(vote(&chain, ERIN, first, true));
    let second = propose(&chain, DAVE, vec![mint(UNION, 646)], true);
    assert!(vote(&chain, ERIN, second, true));
    refused(
        push(
            &chain,
            vec![
                Wrapper::pack_from(UNION).execute(first),
                Wrapper::pack_from(UNION).execute(second),
            ],
            &[],
        ),
        &no_authority(),
    );
    assert_eq!(issuer_of(&chain, 645), None);
    ok(execute(&chain, UNION, first));
    ok(execute(&chain, UNION, second));
    assert_eq!(issuer_of(&chain, 646), Some(UNION));
    Ok(())
}

/// What the query service answers anybody.
fn ask(chain: &Chain, query: &str) -> serde_json::Value {
    chain.finish_block();
    let reply: serde_json::Value = chain.graphql(Wrapper::SERVICE, query).unwrap();
    assert!(reply.get("errors").is_none(), "{reply}");
    reply["data"].clone()
}

fn number(value: &serde_json::Value) -> u64 {
    value
        .as_u64()
        .or_else(|| value.as_str().and_then(|digits| digits.parse().ok()))
        .unwrap_or_else(|| panic!("not a number: {value}"))
}

// FAULT (query service): a motion's totals are counted otherwise than
// the service counts them; `awaiting` lists a motion its member has
// voted on, one that ended, or one of a union it is no member of;
// `level` says a stranger may act; `working` does not find the motion
// that holds an action, or says "sent" of one that was not carried out.
#[psibase::test_case(packages("UnionVote", "Nft"))]
fn the_queries_say_what_the_service_counts(chain: psibase::Chain) -> Result<(), psibase::Error> {
    trade_union(&chain);
    let id = propose(&chain, LLC, vec![mint(UNION, 721)], true);
    assert!(!vote(&chain, FRANK, id, false));
    let other = propose(&chain, DAVE, vec![mint(UNION, 722)], false);
    ok(push(
        &chain,
        vec![Wrapper::pack_from(DAVE).close(other)],
        &[],
    ));

    let data = ask(
        &chain,
        r#"query { union(account: "tradeunion") { totalVotes needed period governed members { account votes } } }"#,
    );
    let union = &data["union"];
    assert_eq!(number(&union["totalVotes"]), 60);
    assert_eq!(number(&union["needed"]), 31);
    assert_eq!(number(&union["period"]), PERIOD as u64);
    assert_eq!(union["governed"], true);
    assert_eq!(union["members"][1]["account"], "dave");
    assert_eq!(number(&union["members"][1]["votes"]), 20);
    assert_eq!(
        ask(&chain, r#"query { union(account: "mallory") { account } }"#)["union"],
        serde_json::Value::Null
    );

    let motion = |chain: &Chain| {
        ask(
            chain,
            &format!(
                r#"query {{ motion(id: "{id}") {{ account proposer title yes no total needed passed cannotPass executed closed state secondsLeft votes {{ member yes votes }} notVoted {{ account votes }} actions {{ sender service method }} }} }}"#
            ),
        )["motion"]
            .clone()
    };
    let m = motion(&chain);
    assert_eq!(m["account"], "tradeunion");
    assert_eq!(m["proposer"], "larimerllc");
    assert_eq!(m["title"], "Pay the printer");
    assert_eq!(
        (number(&m["yes"]), number(&m["no"]), number(&m["total"])),
        (12, 6, 60)
    );
    assert_eq!(number(&m["needed"]), 31);
    assert_eq!(
        (&m["passed"], &m["executed"], &m["closed"]),
        (&false.into(), &false.into(), &false.into())
    );
    assert_eq!(m["state"], "open");
    assert!(number(&m["secondsLeft"]) > 0 && number(&m["secondsLeft"]) <= PERIOD as u64);
    assert_eq!(m["votes"].as_array().unwrap().len(), 2);
    assert_eq!(m["votes"][0]["member"], "larimerllc");
    assert_eq!(number(&m["votes"][0]["votes"]), 12);
    assert_eq!(m["notVoted"].as_array().unwrap().len(), 3);
    assert_eq!(m["actions"][0]["sender"], "tradeunion");
    assert_eq!(m["actions"][0]["service"], "nft");
    assert_eq!(m["actions"][0]["method"], "mint");

    let waits = |chain: &Chain, who: AccountNumber| -> Vec<u64> {
        ask(
            chain,
            &format!(r#"query {{ awaiting(member: "{who}") {{ id }} }}"#),
        )["awaiting"]
            .as_array()
            .unwrap()
            .iter()
            .map(|m| number(&m["id"]))
            .collect()
    };
    // The motion dave withdrew waits for nobody.
    assert_eq!(waits(&chain, DAVE), vec![id]);
    assert_eq!(waits(&chain, LLC), Vec::<u64>::new());
    assert_eq!(waits(&chain, FRANK), Vec::<u64>::new());
    assert_eq!(waits(&chain, MALLORY), Vec::<u64>::new());

    let level = |who: AccountNumber| {
        ask(
            &chain,
            &format!(r#"query {{ level(account: "tradeunion", person: "{who}") }}"#),
        )["level"]
            .clone()
    };
    assert_eq!(level(DAVE), "approve");
    assert_eq!(level(MALLORY), "none");

    let working = |chain: &Chain, action: &Action| {
        let hash = crate::action_hash(action.service, action.method, &action.rawData);
        ask(
            chain,
            &format!(
                r#"query {{ working(account: "tradeunion", hash: "{}") {{ state headline motion }} }}"#,
                psio::hex::to_hex_lower(&hash)
            ),
        )["working"]
            .clone()
    };
    let w = working(&chain, &mint(UNION, 721));
    assert_eq!(w["state"], "deciding");
    assert_eq!(w["headline"], "Vote open: 12 of 60 yes, 31 to pass");
    assert_eq!(number(&w["motion"]), id);
    // The withdrawn motion's action: declined. An action no motion holds: none.
    assert_eq!(working(&chain, &mint(UNION, 722))["state"], "declined");
    let none = working(&chain, &mint(UNION, 723));
    assert_eq!(none["state"], "none");
    assert_eq!(none["motion"], serde_json::Value::Null);

    // Passed, then carried out.
    assert!(vote(&chain, DAVE, id, true));
    let m = motion(&chain);
    assert_eq!(
        (number(&m["yes"]), &m["passed"], &m["executed"]),
        (32, &true.into(), &false.into())
    );
    assert_eq!(working(&chain, &mint(UNION, 721))["state"], "deciding");
    assert_eq!(waits(&chain, ERIN), vec![id]);
    ok(execute(&chain, MALLORY, id));
    let m = motion(&chain);
    assert_eq!(
        (&m["passed"], &m["executed"], &m["closed"]),
        (&true.into(), &true.into(), &true.into())
    );
    assert_eq!(m["state"], "executed");
    assert_eq!(number(&m["secondsLeft"]), 0);
    assert_eq!(working(&chain, &mint(UNION, 721))["state"], "sent");
    assert_eq!(waits(&chain, ERIN), Vec::<u64>::new());
    Ok(())
}

// FAULT: `execute` (or `vote`) does not look at the closing time: a
// motion is carried out, or gathers the votes it lacked, after its
// voting period.
#[psibase::test_case(packages("UnionVote", "Nft"))]
fn a_motion_whose_period_ended_is_not_carried_out(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    trade_union(&chain);
    // One that passed in time but was not carried out in time.
    let passed = propose(&chain, DAVE, vec![mint(UNION, 651)], true);
    assert!(vote(&chain, ERIN, passed, true));
    // One that lacks votes at the end.
    let short = propose(&chain, DAVE, vec![mint(UNION, 652)], true);

    after(&chain, PERIOD - 60);
    // Still within the period: nothing is closed yet.
    refused(
        push(&chain, vec![Wrapper::pack_from(MALLORY).close(short)], &[]),
        "only by its proposer",
    );

    after(&chain, 120);
    refused(execute(&chain, DAVE, passed), CLOSED);
    refused(execute(&chain, UNION, passed), &no_authority());
    refused(
        push(
            &chain,
            vec![Wrapper::pack_from(ERIN).vote(short, true)],
            &[],
        ),
        CLOSED,
    );
    assert_eq!(issuer_of(&chain, 651), None);
    assert_eq!(issuer_of(&chain, 652), None);

    // Anybody closes it now; it is kept as expired, and stays closed.
    ok(push(
        &chain,
        vec![Wrapper::pack_from(MALLORY).close(passed)],
        &[],
    ));
    let motion = stored(&chain, passed).unwrap();
    assert_eq!(motion.state, EXPIRED);
    assert!(motion.ended >= motion.closes);
    refused(execute(&chain, DAVE, passed), CLOSED);
    Ok(())
}

// FAULT: `execute` sends the motion's actions as somebody else (the one
// who pushed it, the service), sends only the first, or leaves the
// motion open so that it is carried out twice.
#[psibase::test_case(packages("UnionVote", "Nft"))]
fn execute_sends_the_actions_as_the_union_once(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    trade_union(&chain);
    let id = propose(&chain, DAVE, vec![mint(UNION, 661), mint(UNION, 662)], true);
    assert!(vote(&chain, ERIN, id, true));
    // Pushed by somebody who is not even a member.
    ok(execute(&chain, MALLORY, id));
    assert_eq!(issuer_of(&chain, 661), Some(UNION));
    assert_eq!(issuer_of(&chain, 662), Some(UNION));
    let motion = stored(&chain, id).unwrap();
    assert_eq!(motion.state, EXECUTED);
    assert!(motion.ended >= motion.opened);

    refused(execute(&chain, MALLORY, id), CLOSED);
    refused(
        push(&chain, vec![Wrapper::pack_from(FRANK).vote(id, true)], &[]),
        CLOSED,
    );
    Ok(())
}

// FAULT: a motion's actions may name another sender (a member proposes
// "as dave, mint", and the union's passing it would send it as dave).
#[psibase::test_case(packages("UnionVote", "Nft"))]
fn a_motion_holds_only_the_unions_own_actions(chain: psibase::Chain) -> Result<(), psibase::Error> {
    trade_union(&chain);
    refused(
        push(
            &chain,
            vec![Wrapper::pack_from(ERIN).propose(
                UNION,
                "As dave".into(),
                vec![mint(DAVE, 671)],
                true,
            )],
            &[],
        ),
        "sent by the union",
    );
    refused(
        push(
            &chain,
            vec![Wrapper::pack_from(ERIN).propose(UNION, "Nothing".into(), vec![], true)],
            &[],
        ),
        "at least one action",
    );
    Ok(())
}

// FAULT: opening a motion counts as the proposer's yes when it did not
// say so; or `voteYes` is ignored.
#[psibase::test_case(packages("UnionVote", "Nft"))]
fn opening_a_motion_is_a_vote_only_when_it_says_so(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    trade_union(&chain);
    // Dave (20) opens without voting; erin's 16 are then all there is.
    let silent = propose(&chain, DAVE, vec![mint(UNION, 681)], false);
    assert_eq!(stored(&chain, silent).unwrap().votes, vec![]);
    assert!(!vote(&chain, ERIN, silent, true));
    refused(execute(&chain, DAVE, silent), NOT_PASSED);
    // The proposer may still vote, once.
    assert!(vote(&chain, DAVE, silent, true));

    // Dave opens and votes yes in one action; erin's 16 make 36.
    let said = propose(&chain, DAVE, vec![mint(UNION, 682)], true);
    let votes = stored(&chain, said).unwrap().votes;
    assert_eq!(votes.len(), 1);
    assert_eq!((votes[0].member, votes[0].yes), (DAVE, true));
    refused(
        push(&chain, vec![Wrapper::pack_from(DAVE).vote(said, true)], &[]),
        "already voted",
    );
    assert!(vote(&chain, ERIN, said, true));
    Ok(())
}

// FAULT: the registry is not told (at set-up, or when a motion changes
// the members); or the votes of somebody who is no longer a member still
// count toward a motion.
#[psibase::test_case(packages("UnionVote", "Nft"))]
fn the_members_are_told_to_the_registry_and_changed_by_motion(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    trade_union(&chain);
    let all = |level| {
        let mut list = vec![
            (DAVE, level),
            (ERIN, level),
            (FRANK, level),
            (HARBOR, level),
            (LLC, level),
        ];
        list.sort_by_key(|(user, _): &(AccountNumber, u8)| user.to_string());
        list
    };
    assert_eq!(told(&chain, UNION), all(roles::APPROVE));

    // Dave votes yes on a payment, 20 of 60 ...
    let payment = propose(&chain, DAVE, vec![mint(UNION, 691)], true);
    // ... and a second motion, carried by erin, the LLC and frank (34 of
    // 60), removes dave; erin's weight goes to 30.
    let change = propose(
        &chain,
        ERIN,
        vec![Wrapper::pack_from(UNION).setUnion(
            UNION,
            members(&[(LLC, 12), (ERIN, 30), (FRANK, 6), (HARBOR, 6)]),
            PERIOD,
        )],
        true,
    );
    assert!(!vote(&chain, LLC, change, true));
    assert!(vote(&chain, FRANK, change, true));
    ok(execute(&chain, MALLORY, change));

    let union = union_row(&chain, UNION).unwrap();
    assert_eq!(union.changes, 2);
    assert_eq!(union.members.len(), 4);
    let mut now = vec![
        (ERIN, roles::APPROVE),
        (FRANK, roles::APPROVE),
        (HARBOR, roles::APPROVE),
        (LLC, roles::APPROVE),
    ];
    now.sort_by_key(|(user, _)| user.to_string());
    assert_eq!(told(&chain, UNION), now);

    // Dave is out: he votes on nothing, and the 20 he cast count for
    // nothing. The payment has the LLC's 12 and the small members' 12
    // of 54: with dave's 20 it would be 44.
    refused(
        push(
            &chain,
            vec![Wrapper::pack_from(DAVE).vote(payment, true)],
            &[],
        ),
        NOT_MEMBER,
    );
    assert!(!vote(&chain, LLC, payment, true));
    assert!(!vote(&chain, FRANK, payment, true));
    assert!(!vote(&chain, HARBOR, payment, true));
    refused(execute(&chain, MALLORY, payment), NOT_PASSED);
    // Erin's 30 carry it: 54 of 54.
    assert!(vote(&chain, ERIN, payment, true));
    ok(execute(&chain, MALLORY, payment));
    assert_eq!(issuer_of(&chain, 691), Some(UNION));
    Ok(())
}

// FAULT: a motion still open is closed by somebody other than its
// proposer (a member who dislikes it removes it before the vote), or a
// withdrawn motion can still be carried out.
#[psibase::test_case(packages("UnionVote", "Nft"))]
fn only_the_proposer_withdraws_an_open_motion(chain: psibase::Chain) -> Result<(), psibase::Error> {
    trade_union(&chain);
    let id = propose(&chain, DAVE, vec![mint(UNION, 701)], true);
    assert!(vote(&chain, ERIN, id, true));
    refused(
        push(&chain, vec![Wrapper::pack_from(FRANK).close(id)], &[]),
        "only by its proposer",
    );
    assert_eq!(stored(&chain, id).unwrap().state, OPEN);
    ok(push(&chain, vec![Wrapper::pack_from(DAVE).close(id)], &[]));
    assert_eq!(stored(&chain, id).unwrap().state, WITHDRAWN);
    refused(execute(&chain, DAVE, id), CLOSED);
    assert_eq!(issuer_of(&chain, 701), None);
    Ok(())
}

// FAULT: ended motions are kept without bound (every motion ever made
// stays in the union's list), or the newest is erased instead of the
// oldest.
#[psibase::test_case(packages("UnionVote", "Nft"))]
fn the_oldest_ended_motions_make_room(chain: psibase::Chain) -> Result<(), psibase::Error> {
    trade_union(&chain);
    let mut ids = Vec::new();
    for _ in 0..MAX_PAST + 2 {
        let id = propose(&chain, DAVE, vec![mint(UNION, 711)], false);
        ok(push(&chain, vec![Wrapper::pack_from(DAVE).close(id)], &[]));
        ids.push(id);
    }
    assert_eq!(stored(&chain, ids[0]), None);
    assert_eq!(stored(&chain, ids[1]), None);
    assert!(stored(&chain, ids[2]).is_some());
    assert!(stored(&chain, *ids.last().unwrap()).is_some());
    Ok(())
}

/// What `roleInfo` answers `sender` of `role` for `person`.
fn role_info(
    chain: &Chain,
    sender: AccountNumber,
    role: AccountNumber,
    person: AccountNumber,
) -> Result<crate::RoleInfo, psibase::Error> {
    Wrapper::push_from(chain, sender)
        .roleInfo(role, person)
        .get()
}

// FAULT: `waiting` counts what the member voted on, or what already
// passed, or motions that ended, or counts for somebody who is not a
// member; `ready` counts what has not passed, or what ended, or is told
// to somebody outside; or anybody is answered about anybody.
#[psibase::test_case(packages("UnionVote", "Nft"))]
fn the_registry_is_told_what_waits_for_a_members_vote(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    trade_union(&chain);
    // (waiting, ready) of the union for `who`, asked by itself.
    let counts = |who| {
        let info = role_info(&chain, who, UNION, who).unwrap();
        (info.waiting, info.ready)
    };
    assert_eq!(counts(DAVE), (0, 0));
    // A union is not a public account: nothing here makes one, and the menu must not say so.
    assert!(!role_info(&chain, DAVE, UNION, DAVE)?.public);

    // BEFORE VOTES. Three motions: the llc opens the first with its yes,
    // the second without a vote; dave opens the third with his yes.
    let first = propose(&chain, LLC, vec![mint(UNION, 631)], true);
    let second = propose(&chain, LLC, vec![mint(UNION, 632)], false);
    let third = propose(&chain, DAVE, vec![mint(UNION, 633)], true);
    assert_eq!(counts(LLC), (2, 0));
    assert_eq!(counts(DAVE), (2, 0));
    assert_eq!(counts(ERIN), (3, 0));
    // A no is a vote as well.
    vote(&chain, ERIN, second, false);
    assert_eq!(counts(ERIN), (2, 0));
    // Somebody outside is told nothing, and an account that is not a
    // union has nothing and is not public.
    assert_eq!(counts(MALLORY), (0, 0));
    let none = role_info(&chain, DAVE, MALLORY, DAVE)?;
    assert_eq!((none.public, none.waiting, none.ready), (false, 0, 0));
    // The same for an account that does not exist, and for the
    // registry's query service asking about one: never a refusal.
    for sender in [DAVE, roles::QUERY_SERVICE] {
        let none = role_info(&chain, sender, account!("nounion"), DAVE)?;
        assert_eq!((none.public, none.waiting, none.ready), (false, 0, 0));
    }
    // The package said to the registry that this service answers.
    assert!(chain
        .open::<_, roles::tables::InformsTable>()
        .get_index_pk()
        .get(&Wrapper::SERVICE)
        .is_some());

    // AT PASS. Dave's 20 and erin's 16 are 36 of 60 on the third: it
    // waits for nobody's vote any more (frank and the llc have not
    // voted on it), and every member is told it is ready; mallory is not.
    assert!(vote(&chain, ERIN, third, true));
    assert_eq!(counts(ERIN), (1, 1));
    assert_eq!(counts(DAVE), (2, 1));
    assert_eq!(counts(LLC), (1, 1));
    assert_eq!(counts(FRANK), (2, 1));
    assert_eq!(counts(MALLORY), (0, 0));
    // Carried out, it is ready no more.
    ok(execute(&chain, MALLORY, third));
    assert_eq!(counts(ERIN), (1, 0));
    assert_eq!(counts(FRANK), (2, 0));
    // A motion withdrawn waits for nobody.
    ok(push(
        &chain,
        vec![Wrapper::pack_from(LLC).close(first)],
        &[],
    ));
    assert_eq!(counts(FRANK), (1, 0));
    assert_eq!(counts(DAVE), (1, 0));
    // Nor does one whose voting period ended, closed or not; and one
    // that passed and was not carried out in time is not ready.
    // (Dave's 20 and the llc's 12 are 32 of 60 on the second.)
    assert!(!vote(&chain, DAVE, second, true));
    assert!(vote(&chain, LLC, second, true));
    assert_eq!(counts(HARBOR), (0, 1));
    after(&chain, PERIOD + 1);
    assert_eq!(counts(HARBOR), (0, 0));
    assert_eq!(counts(DAVE), (0, 0));

    // A person is answered about itself; the registry's query service
    // about anybody; nobody else.
    propose(&chain, LLC, vec![mint(UNION, 634)], false);
    let told = role_info(&chain, roles::QUERY_SERVICE, UNION, DAVE)?;
    assert_eq!((told.public, told.waiting, told.ready), (false, 1, 0));
    for sender in [MALLORY, ERIN] {
        let error = role_info(&chain, sender, UNION, DAVE).unwrap_err();
        assert!(
            error
                .to_string()
                .contains("a person is answered about itself"),
            "{error}"
        );
    }
    Ok(())
}

/// The member changes this service told in the blocks finished since
/// the last call: for each, the account it carries and who it went to.
fn heard(chain: &Chain) -> Vec<(AccountNumber, Vec<AccountNumber>)> {
    chain.start_block();
    chain
        .take_events()
        .iter()
        .filter(|emitted| emitted.service == Wrapper::SERVICE)
        .map(|emitted| {
            assert_eq!(emitted.kind, 0, "a live event, never a stored one");
            let (audience, body) = event_wire::unpack(&emitted.event).unwrap();
            let (service, index, data) = event_wire::unpack_body(body).unwrap();
            assert_eq!(service, Wrapper::SERVICE.value);
            assert_eq!(index, crate::events::MEMBERS_CHANGED);
            let account = crate::events::members_changed(index, data).expect("its data");
            // What the client plugin's tests are held to: the number 6,
            // and for tradeunion these very bytes (the same literal is in
            // client-plugin/tests/events.rs).
            assert_eq!(index, 6);
            if account == UNION {
                assert_eq!(psio::to_hex(data), "0800000AD58C17D71F");
            }
            let event_wire::Audience::Accounts(mut readers) = audience else {
                panic!("a member change is told to everybody")
            };
            readers.sort();
            (
                account,
                readers.into_iter().map(AccountNumber::new).collect(),
            )
        })
        .collect()
}

fn sorted(mut accounts: Vec<AccountNumber>) -> Vec<AccountNumber> {
    accounts.sort_by_key(|a| a.value);
    accounts
}

/// The union carries out `actions` by a motion of dave's that erin
/// passes (36 of 60 while both are members with 20 and 16).
fn by_motion(chain: &Chain, actions: Vec<Action>) {
    let id = propose(chain, DAVE, actions, true);
    assert!(vote(chain, ERIN, id, true));
    ok(execute(chain, MALLORY, id));
}

// FAULT: a change of a union's members or of their votes is not told; or
// something is told when nothing of the members changed (a motion, a
// vote, a new voting period, a second `refresh`); or the event carries
// another account than the union that changed; or it goes to everybody,
// or not to a member who was removed.
#[psibase::test_case(packages("UnionVote", "Nft"))]
fn a_change_of_members_or_votes_is_told_once_with_the_union_and_nothing_else_is(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    trade_union(&chain);
    let everyone = sorted(vec![UNION, LLC, DAVE, ERIN, FRANK, HARBOR]);
    // The union was set (its first members), and then came under this
    // service (who may act as it changed): each is told, to the account
    // and its members.
    assert_eq!(
        heard(&chain),
        [(UNION, everyone.clone()), (UNION, everyone.clone())]
    );

    // Nothing changed: telling the registry again, a motion, votes, a
    // motion carried out, a motion withdrawn.
    ok(push(
        &chain,
        vec![Wrapper::pack_from(MALLORY).refresh(UNION)],
        &[],
    ));
    by_motion(&chain, vec![mint(UNION, 901)]);
    let gone = propose(&chain, DAVE, vec![mint(UNION, 902)], false);
    ok(push(
        &chain,
        vec![Wrapper::pack_from(DAVE).close(gone)],
        &[],
    ));
    assert_eq!(heard(&chain), []);
    // The same members with the same votes, and another voting period.
    let same = [(LLC, 12), (DAVE, 20), (ERIN, 16), (FRANK, 6), (HARBOR, 6)];
    by_motion(
        &chain,
        vec![Wrapper::pack_from(UNION).setUnion(UNION, members(&same), PERIOD / 2)],
    );
    assert_eq!(union_row(&chain, UNION).unwrap().period, PERIOD / 2);
    assert_eq!(heard(&chain), []);

    // Only the votes change (frank's 6 become 8): told once.
    by_motion(
        &chain,
        vec![Wrapper::pack_from(UNION).setUnion(
            UNION,
            members(&[(LLC, 12), (DAVE, 20), (ERIN, 16), (FRANK, 8), (HARBOR, 6)]),
            PERIOD,
        )],
    );
    assert_eq!(heard(&chain), [(UNION, everyone.clone())]);

    // Another union changes: the event carries THAT account, and goes to
    // its own members.
    let dockers = account!("dockers");
    union_of(&chain, dockers, &[(DAVE, 1), (MALLORY, 1)]);
    let theirs = sorted(vec![dockers, DAVE, MALLORY]);
    assert_eq!(
        heard(&chain),
        [(dockers, theirs.clone()), (dockers, theirs)]
    );

    // A member is removed (harbor), one is added (mallory): told once,
    // to the members after and before, harbor among them.
    by_motion(
        &chain,
        vec![Wrapper::pack_from(UNION).setUnion(
            UNION,
            members(&[(LLC, 12), (DAVE, 20), (ERIN, 16), (FRANK, 8), (MALLORY, 6)]),
            PERIOD,
        )],
    );
    assert_eq!(
        heard(&chain),
        [(
            UNION,
            sorted(vec![UNION, LLC, DAVE, ERIN, FRANK, HARBOR, MALLORY])
        )]
    );
    Ok(())
}
