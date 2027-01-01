//! What the query services answer, and whom.

use super::*;
use serde_json::{json, Value};

/// What `auth-multi+1` answers `user` (signed in), or nobody.
pub fn ask(chain: &Chain, user: Option<AccountNumber>, query: &str) -> Value {
    ask_at(chain, Wrapper::SERVICE, user, query)
}

pub fn ask_at(
    chain: &Chain,
    service: AccountNumber,
    user: Option<AccountNumber>,
    query: &str,
) -> Value {
    chain.finish_block();
    let session = user
        .map(|user| chain.login(user, service).unwrap())
        .unwrap_or_default();
    chain
        .graphql_auth(service, &format!("query {{ {query} }}"), &session)
        .unwrap_or_else(|error| panic!("{query}: {error}"))
}

/// The field's answer; panics if it was refused.
#[track_caller]
pub fn data(reply: &Value, field: &str) -> Value {
    assert!(reply["errors"].is_null(), "{reply}");
    reply["data"][field].clone()
}

/// The field was refused with `text`, and nothing was answered.
#[track_caller]
pub fn denied(reply: &Value, text: &str) {
    assert!(
        reply["errors"].to_string().contains(text),
        "expected a refusal with {text:?}: {reply}"
    );
    if let Some(answers) = reply["data"].as_object() {
        assert!(answers.values().all(Value::is_null), "{reply}");
    }
}

/// The registry's answer to `who` about itself: (account, level), in
/// the order of the accounts' names.
pub fn roles_of(chain: &Chain, who: AccountNumber) -> Vec<(String, String)> {
    let reply = ask_at(
        chain,
        roles::SERVICE,
        Some(who),
        &format!(r#"rolesOf(who: "{who}") {{ account level authService }}"#),
    );
    let mut list: Vec<(String, String)> = data(&reply, "rolesOf")
        .as_array()
        .unwrap()
        .iter()
        .map(|role| {
            (
                role["account"].as_str().unwrap().to_string(),
                role["level"].as_str().unwrap().to_string(),
            )
        })
        .collect();
    list.sort();
    list
}

const PROPOSAL: &str = "id account onBehalfOf pointsAt pointsAtOpen proposer reason expired control \
    approved { member } rejected { member reason } canStillApprove approvalsNeeded approvals \
    complete steps { account have needed proposal } sentAs actions { sender service method rawData }";

pub fn proposals_of(chain: &Chain, user: AccountNumber, account: AccountNumber) -> Value {
    data(
        &ask(
            chain,
            Some(user),
            &format!(r#"proposalsOf(account: "{account}") {{ {PROPOSAL} }}"#),
        ),
        "proposalsOf",
    )
}

pub fn proposal(chain: &Chain, user: AccountNumber, id: u64) -> Value {
    data(
        &ask(
            chain,
            Some(user),
            &format!(r#"proposal(id: {id}) {{ {PROPOSAL} }}"#),
        ),
        "proposal",
    )
}

/// Board: alice approves, bob proposes, carol views; dave is nobody to
/// it. `open` is a public account of alice alone.
fn levels(chain: &Chain) -> AccountNumber {
    for name in [ALICE, BOB, CAROL, DAVE, ERIN, ASKER] {
        open_account(chain, name);
    }
    role_with(
        chain,
        BOARD,
        vec![
            member(ALICE, APPROVE),
            member(ERIN, APPROVE),
            member(BOB, PROPOSE),
            member(CAROL, VIEW),
        ],
        2,
        2,
        false,
    );
    let open = account!("open");
    role_with(chain, open, approvers(&[ALICE]), 1, 1, true);
    open
}

// FAULT: a query answers somebody it is not for: an account's members
// or proposals to a stranger or to nobody, what waits for a person to
// another person, a member list of a public account to the public; or
// two of the states a read of an account is refused in are said as one
// (nobody signed in, no record, not one of its people: each has its own
// sentence, and `standing` answers which it is as a word); or somebody
// who is not signed in is told which accounts have a record; or anybody
// is told whether a proposal they are not shown exists.
#[psibase::test_case(packages("MultiAuth", "TestDefiner", "AuthSig", "AuthDelegate", "Nft"))]
fn each_query_answers_only_those_it_is_for(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let open = levels(&chain);
    let id = propose(&chain, BOB, BOARD, vec![mint(BOARD, 901)]);
    let member_only = "only a member of the account";
    let self_only = "a person is answered about itself";
    let no_session = "sign in to be answered about an account";
    let no_record = "auth-multi has no record of the account";
    // (The three sentences are the declared ones, and none holds another.)
    assert!(auth_multi_core::NOT_MEMBER.ends_with(member_only));
    assert!(auth_multi_core::NO_SESSION.ends_with(no_session));
    assert_eq!(auth_multi_core::NO_RECORD, no_record);
    let standing = |who: Option<AccountNumber>, account: &str| {
        data(
            &ask(&chain, who, &format!(r#"standing(account: "{account}")"#)),
            "standing",
        )
    };
    let proposal_standing = |who: Option<AccountNumber>, id: u64| {
        data(
            &ask(&chain, who, &format!("proposalStanding(id: {id})")),
            "proposalStanding",
        )
    };

    // record, proposalsOf, proposal, history: every member, whatever its
    // level, and the account; nobody else. A stranger is refused as no
    // member, and whoever is not signed in as that.
    for field in [
        format!(
            r#"record(account: "{BOARD}") {{ account approvalsNeeded members {{ account level }} }}"#
        ),
        format!(r#"proposalsOf(account: "{BOARD}") {{ id }}"#),
        format!(r#"proposal(id: {id}) {{ id }}"#),
        format!(r#"history(account: "{BOARD}") {{ id }}"#),
    ] {
        // (The account itself is answered too, by the rule; no session can
        // be the account's own here: it has no key to sign in with.)
        for who in [ALICE, BOB, CAROL] {
            let reply = ask(&chain, Some(who), &field);
            assert!(reply["errors"].is_null(), "{who}: {reply}");
        }
        denied(&ask(&chain, Some(DAVE), &field), member_only);
        denied(&ask(&chain, None, &field), no_session);
    }
    // An account that has no record is said to have none, to whoever is
    // signed in; whoever is not is told that they are not, and nothing of
    // the account.
    for field in [
        r#"record(account: "dave") { account }"#,
        r#"proposalsOf(account: "dave") { id }"#,
        r#"history(account: "nobody") { id }"#,
    ] {
        denied(&ask(&chain, Some(ALICE), field), no_record);
        denied(&ask(&chain, None, field), no_session);
    }
    // A proposal that is not open: in the words for one that is not the
    // asker's to see, and to nobody signed in the same as an open one.
    denied(
        &ask(&chain, Some(ALICE), r#"proposal(id: 999) { id }"#),
        member_only,
    );
    denied(
        &ask(&chain, None, r#"proposal(id: 999) { id }"#),
        no_session,
    );

    // `standing`: which of the states it is, as a word, and never a
    // refusal. Nobody signed in: that, of every account.
    for who in [ALICE, BOB, CAROL] {
        assert_eq!(standing(Some(who), "board"), "member", "{who}");
    }
    assert_eq!(standing(Some(DAVE), "board"), "not-member");
    assert_eq!(standing(Some(ALICE), "dave"), "no-record");
    assert_eq!(standing(Some(ALICE), "nobody"), "no-record");
    let open_name = open.to_string();
    assert_eq!(standing(Some(ALICE), &open_name), "member");
    assert_eq!(standing(Some(DAVE), &open_name), "public");
    for account in ["board", "dave", "nobody", open_name.as_str()] {
        assert_eq!(standing(None, account), "no-session", "{account}");
    }
    for who in [ALICE, BOB, CAROL] {
        assert_eq!(proposal_standing(Some(who), id), "member", "{who}");
    }
    assert_eq!(proposal_standing(Some(DAVE), id), "not-member");
    assert_eq!(proposal_standing(Some(ALICE), 999), "not-member");
    assert_eq!(proposal_standing(None, id), "no-session");
    assert_eq!(proposal_standing(None, 999), "no-session");

    // A public account: anybody reads that it is public and what it
    // takes, and nobody but a member reads who its members are.
    let field = format!(
        r#"record(account: "{open}") {{ public membersHidden approvers yourLevel members {{ account }} }}"#
    );
    for who in [Some(DAVE), None] {
        assert_eq!(
            data(&ask(&chain, who, &field), "record"),
            json!({"public": true, "membersHidden": true, "approvers": 1,
                   "yourLevel": "view", "members": []})
        );
    }
    assert_eq!(
        data(&ask(&chain, Some(ALICE), &field), "record"),
        json!({"public": true, "membersHidden": false, "approvers": 1,
               "yourLevel": "approve", "members": [{"account": "alice"}]})
    );
    // Public is the record, not the proposals.
    denied(
        &ask(
            &chain,
            Some(DAVE),
            &format!(r#"proposalsOf(account: "{open}") {{ id }}"#),
        ),
        member_only,
    );

    // awaiting, proposedBy, waitingCount, sendOutcome: the person about
    // itself, and not a fellow member about it.
    for field in [
        format!(r#"awaiting(person: "{ERIN}") {{ id }}"#),
        format!(r#"proposedBy(person: "{ERIN}") {{ id }}"#),
        format!(r#"waitingCount(person: "{ERIN}", role: "{BOARD}")"#),
        format!(r#"sendOutcome(account: "{BOARD}", person: "{ERIN}") {{ outcome }}"#),
    ] {
        let reply = ask(&chain, Some(ERIN), &field);
        assert!(reply["errors"].is_null(), "{reply}");
        denied(&ask(&chain, Some(ALICE), &field), self_only);
        denied(&ask(&chain, Some(DAVE), &field), self_only);
        denied(&ask(&chain, None, &field), "sign in");
    }

    // mayAct: the person about itself; a member and the role about
    // anybody; a stranger about nobody but itself.
    let may = |asker: Option<AccountNumber>, role: AccountNumber, person: AccountNumber| {
        ask(
            &chain,
            asker,
            &format!(r#"mayAct(role: "{role}", person: "{person}")"#),
        )
    };
    for (person, level) in [
        (ALICE, "approve"),
        (BOB, "propose"),
        (CAROL, "view"),
        (DAVE, "none"),
    ] {
        assert_eq!(data(&may(Some(person), BOARD, person), "mayAct"), level);
        assert_eq!(data(&may(Some(CAROL), BOARD, person), "mayAct"), level);
    }
    denied(&may(Some(DAVE), BOARD, ALICE), self_only);
    denied(&may(None, BOARD, ALICE), "sign in");
    // Anyone views a public account, and only views it.
    assert_eq!(data(&may(Some(DAVE), open, DAVE), "mayAct"), "view");
    assert_eq!(data(&may(Some(ALICE), open, ALICE), "mayAct"), "approve");
    // The action, for another service: the same rule.
    assert_eq!(
        Wrapper::push_from(&chain, BOB).mayAct(BOARD, BOB).get()?,
        PROPOSE
    );
    assert_eq!(
        Wrapper::push_from(&chain, CAROL)
            .mayAct(BOARD, ALICE)
            .get()?,
        APPROVE
    );
    assert_eq!(
        Wrapper::push_from(&chain, DAVE).mayAct(open, DAVE).get()?,
        VIEW
    );
    assert!(Wrapper::push_from(&chain, DAVE)
        .mayAct(BOARD, ALICE)
        .trace
        .error
        .is_some());

    // The registry: a person about itself, or about an account it may
    // act as; not about another person, and not nobody.
    let roles = |asker: Option<AccountNumber>, who: AccountNumber| {
        ask_at(
            &chain,
            roles::SERVICE,
            asker,
            &format!(r#"rolesOf(who: "{who}") {{ account }}"#),
        )
    };
    assert!(roles(Some(ALICE), ALICE)["errors"].is_null());
    assert!(roles(Some(ALICE), BOARD)["errors"].is_null());
    denied(&roles(Some(DAVE), ALICE), "only an account you may act as");
    denied(&roles(Some(DAVE), BOARD), "only an account you may act as");
    denied(&roles(None, ALICE), "sign in");
    Ok(())
}

// FAULT: the query service hands the checker of a member that is a KEY out
// as anything but the 32 bytes stored with the key: as an account's name,
// as the first 8 of them, as hex text, or not at all. A key is made a
// member through the service itself, and the record is read back through
// the query service as it is built: `checker` is the 32 bytes of the hash
// the stored claim names, a list of 32 numbers; `key` is the key's own
// bytes; the account beside it has neither.
#[psibase::test_case(packages("MultiAuth", "TestDefiner", "AuthSig", "AuthDelegate", "Nft"))]
fn a_member_keys_checker_is_answered_as_the_32_bytes_stored_with_it(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    open_account(&chain, ALICE);
    let safe = key(7);
    // The hash the service stores the key under: of the code its type's
    // checker account holds on this chain now.
    let hash = claim(&chain, &safe).verifier;
    role_with(
        &chain,
        BOARD,
        vec![member(ALICE, APPROVE), key_member(&chain, &safe, "safe")],
        1,
        1,
        false,
    );
    let record = data(
        &ask(
            &chain,
            Some(ALICE),
            &format!(
                r#"record(account: "{BOARD}") {{ members {{ account checker key level label }} }}"#
            ),
        ),
        "record",
    );
    // `key` is the key's own bytes, and the BYTES are what is compared: they
    // arrive as hex text, which is read as bytes here. The case of its
    // letters is not held: the query service writes upper case
    // (`psio::to_hex`), and what reads the text takes either case
    // (`psio::from_hex`, the plugins' `unhex`).
    let mut members = record["members"].clone();
    let text = members[1]["key"]
        .as_str()
        .expect("a key's own bytes arrive as hex text");
    let seen = psio::from_hex(text).expect("a key's own bytes arrive as hex text");
    members[1]["key"] = json!(seen);
    let key = public(&safe);
    assert_eq!(
        members,
        json!([
            {"account": "alice", "checker": null, "key": null, "level": "approve", "label": ""},
            {"account": null, "checker": hash.to_vec(), "key": key, "level": "approve", "label": "safe"},
        ])
    );
    // 32 numbers that are bytes, and not the number of the checker's
    // account with zeros after it: a hash names code.
    let checker = record["members"][1]["checker"]
        .as_array()
        .expect("a key's checker is a list of bytes");
    assert_eq!(checker.len(), 32);
    assert!(checker
        .iter()
        .all(|byte| byte.as_u64().is_some_and(|byte| byte < 256)));
    let account = psibase::verifier_for(&public(&safe)).unwrap();
    assert_ne!(hash[..8], account.value.to_le_bytes());
    assert_ne!(hash, [0; 32]);
    Ok(())
}

// FAULT: the page is told something the tables do not say: a wrong
// level, count, step, who can still approve; an expired proposal shown
// as open, or missing from history; a send outcome that does not match
// what the service would do.
#[psibase::test_case(packages("MultiAuth", "TestDefiner", "AuthSig", "AuthDelegate", "Nft"))]
fn the_queries_say_what_the_service_would_do(chain: psibase::Chain) -> Result<(), psibase::Error> {
    levels(&chain);
    let record = data(
        &ask(
            &chain,
            Some(CAROL),
            &format!(
                r#"record(account: "{BOARD}") {{ account status definedBy approvalsNeeded approvers
                   public controlNeeded lifetime changes yourLevel membersHidden
                   members {{ account checker key level label }} }}"#
            ),
        ),
        "record",
    );
    assert_eq!(
        record,
        json!({
            "account": "board", "status": "ok", "definedBy": null, "approvalsNeeded": 2,
            "approvers": 2, "public": false, "controlNeeded": 2, "lifetime": DEFAULT_LIFETIME,
            // (set with its first key, four accepted, set as it is: `role_over`)
            "changes": 6, "yourLevel": "view", "membersHidden": false,
            "members": [
                {"account": "alice", "checker": null, "key": null, "level": "approve", "label": ""},
                {"account": "erin", "checker": null, "key": null, "level": "approve", "label": ""},
                {"account": "bob", "checker": null, "key": null, "level": "propose", "label": ""},
                {"account": "carol", "checker": null, "key": null, "level": "view", "label": ""},
            ]
        })
    );

    let outcome = |person: AccountNumber| {
        data(
            &ask(
                &chain,
                Some(person),
                &format!(
                    r#"sendOutcome(account: "{BOARD}", person: "{person}") {{ outcome approvalsNeededAfter canApprove }}"#
                ),
            ),
            "sendOutcome",
        )
    };
    assert_eq!(
        outcome(ALICE),
        json!({"outcome": "propose-and-approve", "approvalsNeededAfter": 1, "canApprove": ["erin"]})
    );
    assert_eq!(
        outcome(BOB),
        json!({"outcome": "propose", "approvalsNeededAfter": 2, "canApprove": ["alice", "erin"]})
    );
    assert_eq!(outcome(CAROL)["outcome"], "refused");

    // Bob proposes; it waits for alice and erin.
    let id = Wrapper::push_from(&chain, BOB)
        .propose(
            BOARD,
            vec![mint(BOARD, 911)],
            "pay the printer".into(),
            None,
        )
        .get()?;
    let waiting = |person: AccountNumber| {
        data(
            &ask(
                &chain,
                Some(person),
                &format!(r#"waitingCount(person: "{person}", role: "{BOARD}")"#),
            ),
            "waitingCount",
        )
    };
    assert_eq!(waiting(ALICE), 1);
    assert_eq!(waiting(BOB), 0);
    let view = proposal(&chain, CAROL, id);
    assert_eq!(view["proposer"], "bob");
    assert_eq!(view["reason"], "pay the printer");
    assert_eq!(view["approved"], json!([]));
    assert_eq!(view["canStillApprove"], json!(["alice", "erin"]));
    assert_eq!(
        (view["approvals"].clone(), view["approvalsNeeded"].clone()),
        (json!(0), json!(2))
    );
    assert_eq!(view["complete"], false);
    assert_eq!(view["sentAs"], "board");
    assert_eq!(
        view["steps"],
        json!([{"account": "board", "have": 0, "needed": 2, "proposal": id}])
    );
    assert_eq!(view["actions"][0]["sender"], "board");
    assert_eq!(view["actions"][0]["service"], "nft");
    assert_eq!(view["actions"][0]["method"], "mint");
    assert_eq!(
        view["actions"][0]["rawData"],
        psio::to_hex(&mint(BOARD, 911).rawData)
    );
    let proposed_by = data(
        &ask(
            &chain,
            Some(BOB),
            &format!(r#"proposedBy(person: "{BOB}") {{ id }}"#),
        ),
        "proposedBy",
    );
    assert_eq!(proposed_by, json!([{"id": id}]));
    let awaiting = |person: AccountNumber| {
        data(
            &ask(
                &chain,
                Some(person),
                &format!(r#"awaiting(person: "{person}") {{ id account }}"#),
            ),
            "awaiting",
        )
    };
    assert_eq!(awaiting(ALICE), json!([{"id": id, "account": "board"}]));
    assert_eq!(awaiting(BOB), json!([]));

    // Alice approves: it no longer waits for her; erin completes it.
    Wrapper::push_from(&chain, ALICE).approve(id).get()?;
    assert_eq!(awaiting(ALICE), json!([]));
    assert_eq!(waiting(ERIN), 1);
    let view = proposal(&chain, ALICE, id);
    assert_eq!(view["approved"], json!([{"member": "alice"}]));
    assert_eq!(view["canStillApprove"], json!(["erin"]));
    assert_eq!(view["complete"], false);
    Wrapper::push_from(&chain, ERIN).approve(id).get()?;
    assert_eq!(proposal(&chain, ALICE, id)["complete"], true);
    // (The board's own send: the history names nobody for it.)
    ok(send(&chain, BOARD, id));
    assert_eq!(proposals_of(&chain, ALICE, BOARD), json!([]));

    // A rejected one and an expired one, then the history, newest first.
    let rejected = propose(&chain, ALICE, BOARD, vec![mint(BOARD, 912)]);
    Wrapper::push_from(&chain, ERIN)
        .reject(rejected, "not this month".into())
        .get()?;
    let expiring = Wrapper::push_from(&chain, ALICE)
        .propose(
            BOARD,
            vec![mint(BOARD, 913)],
            "soon".into(),
            Some(MIN_LIFETIME),
        )
        .get()?;
    chain.start_block_after(MicroSeconds::from_ticks(
        (MIN_LIFETIME as i64 + 5) * 1_000_000,
    ));
    // Not swept: shown as expired where it is open, and in the history.
    let open = proposals_of(&chain, ALICE, BOARD);
    assert_eq!(open[0]["id"], expiring);
    assert_eq!(open[0]["expired"], true);
    assert_eq!(open[0]["complete"], false);
    assert_eq!(awaiting(ERIN), json!([]));
    let history = |chain: &Chain| {
        data(
            &ask(
                chain,
                Some(CAROL),
                &format!(
                    r#"history(account: "{BOARD}") {{ id outcome by proposer reason closeReason
                       approved {{ member }} methods {{ service method }} }}"#
                ),
            ),
            "history",
        )
    };
    let expected = json!([
        {"id": expiring, "outcome": "expired", "by": null, "proposer": "alice", "reason": "soon",
         "closeReason": "", "approved": [{"member": "alice"}],
         "methods": [{"service": "nft", "method": "mint"}]},
        {"id": rejected, "outcome": "rejected", "by": "erin", "proposer": "alice",
         "reason": "because", "closeReason": "not this month", "approved": [{"member": "alice"}],
         "methods": [{"service": "nft", "method": "mint"}]},
        {"id": id, "outcome": "executed", "by": null, "proposer": "bob",
         "reason": "pay the printer", "closeReason": "",
         "approved": [{"member": "alice"}, {"member": "erin"}],
         "methods": [{"service": "nft", "method": "mint"}]},
    ]);
    assert_eq!(history(&chain), expected);
    // Swept, the history reads the same.
    assert_eq!(Wrapper::push_from(&chain, DAVE).sweep(10).get()?, 1);
    assert_eq!(history(&chain), expected);
    assert_eq!(proposals_of(&chain, ALICE, BOARD), json!([]));
    Ok(())
}

// FAULT: the registry's answer leaves out a role reached through
// another, an account owned through auth-delg, or gives a level higher
// than the lowest along the way; or counts as waiting what does not
// wait for that person.
#[psibase::test_case(packages("MultiAuth", "TestDefiner", "AuthSig", "AuthDelegate", "Nft"))]
fn the_registry_answers_roles_of_roles_with_the_lowest_level(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    levels(&chain);
    // payroll: the board proposes there. site: owned by the board.
    let (payroll, site) = (account!("payroll"), account!("site"));
    role_with(
        &chain,
        payroll,
        vec![member(BOARD, PROPOSE), member(ERIN, APPROVE)],
        1,
        1,
        false,
    );
    owned_account(&chain, site, BOARD);
    // (auth-delg does not tell the registry yet: told here as it would.)
    roles::Wrapper::push_from(&chain, auth_delegate::SERVICE)
        .tell(BOARD, site, APPROVE)
        .get()?;
    propose(&chain, ALICE, BOARD, vec![mint(BOARD, 921)]);
    let fields = "account authService level public owned via deeper waiting";
    let roles = |who: AccountNumber, about: AccountNumber| {
        let mut list = data(
            &ask_at(
                &chain,
                roles::SERVICE,
                Some(who),
                &format!(r#"rolesOf(who: "{about}") {{ {fields} }}"#),
            ),
            "rolesOf",
        )
        .as_array()
        .unwrap()
        .clone();
        list.sort_by_key(|role| role["account"].as_str().unwrap().to_string());
        Value::Array(list)
    };
    let row = |account: &str,
               auth: &str,
               level: &str,
               public: bool,
               owned: bool,
               via: Value,
               deeper: bool,
               waiting: u32| {
        json!({"account": account, "authService": auth, "level": level, "public": public,
               "owned": owned, "via": via, "deeper": deeper, "waiting": waiting})
    };
    // Erin approves at the board (one proposal waits for her) and at
    // payroll; through the board she reaches payroll again (already
    // hers, listed once) and the site.
    assert_eq!(
        roles(ERIN, ERIN),
        json!([
            row(
                "board",
                "auth-multi",
                "approve",
                false,
                false,
                Value::Null,
                true,
                1
            ),
            row(
                "payroll",
                "auth-multi",
                "approve",
                false,
                false,
                Value::Null,
                false,
                0
            ),
            row(
                "site",
                "auth-delg",
                "approve",
                false,
                true,
                json!("board"),
                false,
                0
            ),
        ])
    );
    // Carol views the board: what she reaches through it, she views.
    assert_eq!(
        roles(CAROL, CAROL),
        json!([
            row(
                "board",
                "auth-multi",
                "view",
                false,
                false,
                Value::Null,
                true,
                0
            ),
            row(
                "payroll",
                "auth-multi",
                "view",
                false,
                false,
                json!("board"),
                false,
                0
            ),
            row(
                "site",
                "auth-delg",
                "view",
                false,
                true,
                json!("board"),
                false,
                0
            ),
        ])
    );
    // Alice, having entered the board, asks for the board's roles.
    assert_eq!(
        roles(ALICE, BOARD),
        json!([
            row(
                "payroll",
                "auth-multi",
                "propose",
                false,
                false,
                Value::Null,
                false,
                0
            ),
            row(
                "site",
                "auth-delg",
                "approve",
                false,
                true,
                Value::Null,
                false,
                0
            ),
        ])
    );
    // A public account alice only visited is no role of dave's.
    assert_eq!(roles(DAVE, DAVE), json!([]));

    // The account selects another auth service: its rows are answered
    // no more, at once, and anybody clears them.
    let leave = propose(
        &chain,
        ALICE,
        BOARD,
        vec![accounts::Wrapper::pack_from(BOARD).setAuthServ(account!("auth-any"))],
    );
    assert!(stored(&chain, leave).unwrap().control);
    assert!(Wrapper::push_from(&chain, ERIN).approve(leave).get()?);
    ok(send(&chain, BOARD, leave));
    assert_eq!(
        roles(ERIN, ERIN),
        json!([row(
            "payroll",
            "auth-multi",
            "approve",
            false,
            false,
            Value::Null,
            false,
            0
        )])
    );
    assert_eq!(
        roles::Wrapper::push_from(&chain, DAVE)
            .clear(BOARD, Wrapper::SERVICE, 100)
            .get()?,
        4
    );
    Ok(())
}

/// What `auth-multi+1` answers about `account` and one exact action.
pub fn working(chain: &Chain, account: AccountNumber, action: &Action) -> Value {
    let hash = psio::to_hex(crate::action_hash(
        action.service,
        action.method,
        &action.rawData,
    ));
    data(
        &ask(
            chain,
            Some(ASKER),
            &format!(
                r#"working(account: "{account}", hash: "{hash}") {{ state line proposals {{ proposal state }} }}"#
            ),
        ),
        "working",
    )
}

// FAULT: the index by action is not kept with the proposals: an action
// that is open is not found, or is found after its proposal was
// evicted; a sent one reads as declined; one of two proposals with the
// same action is missed; another account's, or another argument's, is
// found; the answer carries counts or members' names.
#[psibase::test_case(packages("MultiAuth", "TestDefiner", "AuthSig", "AuthDelegate", "Nft"))]
fn working_says_what_the_account_is_doing_about_one_exact_action(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    board_of_three(&chain);
    role(&chain, account!("other"), &[ALICE], 1);
    let state = |action: &Action| working(&chain, BOARD, action);
    let pay = mint(BOARD, 931);

    // The hash is the one the comment defines.
    let mut bytes = pay.service.value.to_le_bytes().to_vec();
    bytes.extend_from_slice(&pay.method.value.to_le_bytes());
    bytes.extend_from_slice(&pay.rawData);
    assert_eq!(
        crate::action_hash(pay.service, pay.method, &pay.rawData),
        psibase::sha256(&bytes)
    );

    // Unknown.
    assert_eq!(
        state(&pay),
        json!({"state": "none", "line": "board has not been asked to send this.", "proposals": []})
    );
    // Two proposals hold it (one beside another action): both found.
    let first = propose(&chain, ALICE, BOARD, vec![pay.clone()]);
    let second = propose(&chain, BOB, BOARD, vec![mint(BOARD, 932), pay.clone()]);
    assert_eq!(
        state(&pay),
        json!({"state": "deciding",
               "line": "board is deciding: its approvers have been asked.",
               "proposals": [{"proposal": first, "state": "deciding"},
                             {"proposal": second, "state": "deciding"}]})
    );
    // Not another argument, not another account.
    assert_eq!(state(&mint(BOARD, 933))["state"], "none");
    assert_eq!(working(&chain, account!("other"), &pay)["state"], "none");
    assert_eq!(working(&chain, ALICE, &pay)["state"], "none");
    // The asker needs to be signed in, and nothing else.
    let hash = psio::to_hex(crate::action_hash(pay.service, pay.method, &pay.rawData));
    denied(
        &ask(
            &chain,
            None,
            &format!(r#"working(account: "board", hash: "{hash}") {{ state }}"#),
        ),
        "sign in",
    );

    // One is withdrawn: the other still decides.
    Wrapper::push_from(&chain, BOB).withdraw(second).get()?;
    assert_eq!(state(&pay)["state"], "deciding");
    assert_eq!(
        state(&pay)["proposals"],
        json!([{"proposal": first, "state": "deciding"}, {"proposal": second, "state": "declined"}])
    );
    // Sent.
    assert!(Wrapper::push_from(&chain, BOB).approve(first).get()?);
    ok(send(&chain, BOARD, first));
    assert_eq!(
        state(&pay),
        json!({"state": "sent", "line": "board sent this.",
               "proposals": [{"proposal": first, "state": "sent"},
                             {"proposal": second, "state": "declined"}]})
    );

    // Declined: rejected; and expired, swept or not.
    let no = mint(BOARD, 934);
    let id = propose(&chain, ALICE, BOARD, vec![no.clone()]);
    Wrapper::push_from(&chain, BOB)
        .reject(id, "no".into())
        .get()?;
    Wrapper::push_from(&chain, CAROL)
        .reject(id, "no".into())
        .get()?;
    assert_eq!(
        state(&no),
        json!({"state": "declined",
               "line": "board decided not to send this, or let it run out.",
               "proposals": [{"proposal": id, "state": "declined"}]})
    );
    let late = mint(BOARD, 935);
    Wrapper::push_from(&chain, ALICE)
        .propose(BOARD, vec![late.clone()], "soon".into(), Some(MIN_LIFETIME))
        .get()?;
    assert_eq!(state(&late)["state"], "deciding");
    chain.start_block_after(MicroSeconds::from_ticks(
        (MIN_LIFETIME as i64 + 5) * 1_000_000,
    ));
    assert_eq!(state(&late)["state"], "declined");
    assert_eq!(Wrapper::push_from(&chain, DAVE).sweep(10).get()?, 1);
    assert_eq!(state(&late)["state"], "declined");

    // What is looked back on is bounded: once its proposal is no longer
    // kept, the action is unknown again.
    for n in 0..MAX_CLOSED as u32 {
        let id = propose(&chain, ALICE, BOARD, vec![mint(BOARD, 1100 + n)]);
        Wrapper::push_from(&chain, ALICE).withdraw(id).get()?;
    }
    assert_eq!(state(&pay)["state"], "none");
    assert_eq!(state(&no)["state"], "none");
    assert_eq!(
        chain
            .open::<_, crate::tables::WorkTable>()
            .get_index_pk()
            .range((BOARD, [0u8; 32], 0)..=(BOARD, [255u8; 32], u64::MAX))
            .count(),
        MAX_CLOSED
    );
    Ok(())
}

// FAULTS: (1) the registry's query knows one auth service by name and
// asks only it, so a role held by any other auth service always reads
// "nothing waits"; (2) a service that has no `roleInfo` is asked
// anyway, which fails the whole answer for the person.
#[psibase::test_case(packages("MultiAuth", "TestDefiner", "AuthSig", "AuthDelegate", "Nft"))]
fn the_registry_asks_whatever_auth_service_holds_the_role(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    board_of_three(&chain);
    propose(&chain, BOB, BOARD, vec![mint(BOARD, 951)]);
    // `union` is held by another auth service, which answers roleInfo;
    // `plain` by auth-any, which has no such action; `owned` by
    // auth-delg, which has none either. Each tells the registry of alice.
    let (union, plain, owned) = (account!("union"), account!("plain"), account!("owned"));
    open_account(&chain, union);
    open_account(&chain, plain);
    owned_account(&chain, owned, ERIN);
    ok(push(
        &chain,
        vec![accounts::Wrapper::pack_from(union).setAuthServ(DEFINER)],
        &[],
    ));
    t_definer::Wrapper::push_from(&chain, ASKER)
        .setWaiting(union, 3, 2)
        .get()?;
    // It has not said that it answers: not asked, nothing waits.
    roles::Wrapper::push_from(&chain, DEFINER)
        .tell(ALICE, union, APPROVE)
        .get()?;
    let waiting_at_union = |chain: &Chain| {
        data(
            &ask_at(
                chain,
                roles::SERVICE,
                Some(ALICE),
                r#"rolesOf(who: "alice") { account waiting }"#,
            ),
            "rolesOf",
        )
        .as_array()
        .unwrap()
        .iter()
        .find(|role| role["account"] == "union")
        .unwrap()["waiting"]
            .clone()
    };
    assert_eq!(waiting_at_union(&chain), 0);
    roles::Wrapper::push_from(&chain, DEFINER)
        .informs(true)
        .get()?;
    assert_eq!(waiting_at_union(&chain), 3);
    for (service, account) in [
        (DEFINER, union),
        (account!("auth-any"), plain),
        (auth_delegate::SERVICE, owned),
    ] {
        roles::Wrapper::push_from(&chain, service)
            .tell(ALICE, account, APPROVE)
            .get()?;
    }
    let mut list = data(
        &ask_at(
            &chain,
            roles::SERVICE,
            Some(ALICE),
            r#"rolesOf(who: "alice") { account authService waiting ready }"#,
        ),
        "rolesOf",
    )
    .as_array()
    .unwrap()
    .clone();
    list.sort_by_key(|role| role["account"].as_str().unwrap().to_string());
    assert_eq!(
        Value::Array(list),
        json!([
            {"account": "board", "authService": "auth-multi", "waiting": 1, "ready": 0},
            {"account": "owned", "authService": "auth-delg", "waiting": 0, "ready": 0},
            {"account": "plain", "authService": "auth-any", "waiting": 0, "ready": 0},
            {"account": "union", "authService": "t-definer", "waiting": 3, "ready": 2},
        ])
    );
    // The contract's "who may ask": the person, and not somebody else.
    assert_eq!(
        t_definer::Wrapper::push_from(&chain, ALICE)
            .roleInfo(union, ALICE)
            .get()?
            .waiting,
        3
    );
    for service in [DEFINER, Wrapper::SERVICE] {
        let asked = Action {
            sender: DAVE,
            service,
            method: MethodNumber::from("roleInfo"),
            rawData: Wrapper::pack_from(DAVE).roleInfo(union, ALICE).rawData,
        };
        refused(
            push(&chain, vec![asked], &[]),
            "a person is answered about itself",
        );
    }
    Ok(())
}

// FAULT: "waiting for you" counts what the person cannot act on: a
// proposal it already approved, or one that has all its approvals and
// only waits to be sent; or the ready ones are told to nobody (or to
// somebody who is no member); or a member who may only view, who is
// told them, may send one.
#[psibase::test_case(packages("MultiAuth", "TestDefiner", "AuthSig", "AuthDelegate", "Nft"))]
fn waiting_is_what_a_person_can_still_approve_and_ready_what_only_waits_to_be_sent(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    for name in [ALICE, BOB, CAROL, DAVE, ERIN, ASKER] {
        open_account(&chain, name);
    }
    let mut members = approvers(&[ALICE, BOB, CAROL]);
    members.push(member(DAVE, VIEW));
    role_with(&chain, BOARD, members, 2, 2, false);
    // (waiting, ready) four ways: the service's action, the two counts
    // of its query service, the registry's row.
    let counts = |person: AccountNumber| {
        let info = Wrapper::push_from(&chain, person)
            .roleInfo(BOARD, person)
            .get()
            .unwrap();
        let count = |field: &str| {
            data(
                &ask(
                    &chain,
                    Some(person),
                    &format!(r#"{field}(person: "{person}", role: "{BOARD}")"#),
                ),
                field,
            )
        };
        assert_eq!(count("waitingCount"), info.waiting, "{person}");
        assert_eq!(count("readyCount"), info.ready, "{person}");
        let rows = data(
            &ask_at(
                &chain,
                roles::SERVICE,
                Some(person),
                &format!(r#"rolesOf(who: "{person}") {{ account waiting ready }}"#),
            ),
            "rolesOf",
        );
        if person != ERIN {
            assert_eq!(
                rows,
                json!([{"account": "board", "waiting": info.waiting, "ready": info.ready}]),
                "{person}"
            );
        }
        (info.waiting, info.ready)
    };
    let ids = |field: &str, person: AccountNumber, argument: &str| {
        data(
            &ask(
                &chain,
                Some(person),
                &format!("{field}({argument}) {{ id }}"),
            ),
            field,
        )
    };

    // One of two approvals, alice's own.
    let id = propose(&chain, ALICE, BOARD, vec![mint(BOARD, 961)]);
    assert_eq!(counts(ALICE), (0, 0), "she approved it already");
    assert_eq!(counts(BOB), (1, 0));
    assert_eq!(counts(CAROL), (1, 0));
    assert_eq!(counts(DAVE), (0, 0), "a viewer approves nothing");
    assert_eq!(counts(ERIN), (0, 0), "no member");
    assert_eq!(
        ids("awaiting", CAROL, r#"person: "carol""#),
        json!([{"id": id}])
    );
    assert_eq!(ids("readyOf", DAVE, r#"account: "board""#), json!([]));

    // Bob's is the second: it has what it needs. It waits for nobody's
    // approval, carol's neither; it is ready, for every member.
    assert!(Wrapper::push_from(&chain, BOB).approve(id).get()?);
    for person in [ALICE, BOB, CAROL, DAVE] {
        assert_eq!(counts(person), (0, 1), "{person}");
    }
    assert_eq!(counts(ERIN), (0, 0), "no member is told nothing");
    assert_eq!(ids("awaiting", CAROL, r#"person: "carol""#), json!([]));
    assert_eq!(
        ids("readyOf", DAVE, r#"account: "board""#),
        json!([{"id": id}])
    );
    assert_eq!(proposals_of(&chain, DAVE, BOARD)[0]["complete"], true);
    denied(
        &ask(&chain, Some(ERIN), r#"readyOf(account: "board") { id }"#),
        "only a member of the account",
    );

    // A second one, short of one: both counts at once.
    let second = propose(&chain, CAROL, BOARD, vec![mint(BOARD, 962)]);
    assert_eq!(counts(CAROL), (0, 1));
    assert_eq!(counts(BOB), (1, 1));
    assert_eq!(counts(DAVE), (0, 1));

    // What is ready is told to the viewer, and is not the viewer's to
    // send: it stays ready, for every member.
    refused(send(&chain, DAVE, id), ONLY_VIEW);
    assert_eq!(counts(DAVE), (0, 1));
    assert_eq!(counts(BOB), (1, 1));
    // Carol, who has not approved it, sends it. Then nothing is ready.
    ok(send(&chain, CAROL, id));
    assert_eq!(issuer_of(&chain, 961), Some(BOARD));
    assert_eq!(counts(DAVE), (0, 0));
    assert_eq!(counts(BOB), (1, 0));
    assert!(stored(&chain, second).is_some());
    Ok(())
}
