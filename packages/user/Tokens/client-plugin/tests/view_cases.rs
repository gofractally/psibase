//! tests/view-cases.json: what the plugin answers for a set of states, and
//! the texts every view must show of each (`says`). The file is MADE by
//! this test from the plugin's own functions (run with
//! TOKENS_WRITE_VIEW_CASES=1 to write it again after a deliberate change)
//! and held to them on every run, so it cannot drift from the plugin. The
//! terminal view's tests (cli-view/tests/screen.rs) draw every case and
//! look for every text of its `says`; the page's tests are held to the
//! same file, so the two views show the same words for the same state.
//!
//! THREE LISTS OF TEXTS A CASE MAY HAVE, and how a view's test reads them:
//! - `says`: every view shows every one of these, wherever it draws the case.
//! - `says_among_tokens`: the token's name. Required ONLY where rows of
//!   several tokens are listed together (the every-token list of balances
//!   or of activity, the list of transfers that wait); a screen of ONE
//!   token shows the figure alone and need not repeat the name.
//! - `not_held_yet`: texts the plugin answers (they are in the record)
//!   whose WORDS ARE STILL THE PROJECT OWNER'S TO CHOOSE: no view's test
//!   requires them, and they move into `says` when he has chosen.
//!
//! The cases of the page's own unit tests (ui/src/lib/lib.test.ts:
//! amounts, links, movements, what is listed) are carried here and in
//! tests/words.rs: the logic they tested is the plugin's now.

mod group_cases;

use serde_json::{json, Value};
use tokens_client_plugin::api::{self, draft as kind, Address, Draft};
use tokens_client_plugin::own_list::{self, OwnList, OwnName};
use tokens_client_plugin::show::{self, AccountFacts};
use tokens_client_plugin::ticket::{self, Context};

fn record<T: psio::json::JsonText>(value: &T) -> Value {
    serde_json::from_str(&psio::to_json(value)).expect("the plugin's JSON")
}

fn texts(parts: &[&String]) -> Vec<String> {
    parts
        .iter()
        .filter(|t| !t.is_empty())
        .map(|t| t.to_string())
        .collect()
}

/// A token by what it is called (`label`, the one rule: "psi" is the
/// token `psi` of the account `psi`, "alice.gold" is alice's `gold`,
/// "alice.#9" is one alice has not named).
fn token(id: u32, label: &str, precision: u8) -> api::TokenInfo {
    let (issuer, name) = match label.rsplit_once('.') {
        Some((issuer, number)) if number.starts_with('#') => (issuer, ""),
        Some((issuer, name)) => (issuer, name),
        None => (label, label),
    };
    // (No label: a token the wallet has no record of.)
    assert!(
        label.is_empty()
            || tokens_core::name::label(
                issuer,
                tokens_core::name::TokenName::parse(name).as_ref(),
                id
            ) == label,
        "a case's token is called by the rule: {label}"
    );
    api::TokenInfo {
        id,
        name: name.to_string(),
        label: label.to_string(),
        issuer: issuer.to_string(),
        precision,
        issued: "1000000.0000".into(),
        max_issued: "1000000000.0000".into(),
        ..Default::default()
    }
}

fn psi() -> api::TokenInfo {
    token(1, "psi", 4)
}

/// What every view shows of a row: its words, the figure, and each
/// action's label. The token's name is not among them: it is required
/// where several tokens are listed (`says_among_tokens`), and a row that
/// IS a token's (`what` is its name) is called by it only there.
/// `open`: the row's second line is not held yet (`not_held_yet`).
fn row_says(shown: &api::Shown, token_name: &str, open: bool) -> Value {
    let empty = String::new();
    let what = if shown.what == token_name {
        &empty
    } else {
        &shown.what
    };
    let mut says = texts(&[
        what,
        if open { &empty } else { &shown.detail },
        &shown.figure,
        &shown.status,
    ]);
    says.extend(shown.actions.iter().map(|a| a.label.clone()));
    assert_eq!(
        shown.amount,
        format!("{} {token_name}", shown.figure),
        "the one text is the two"
    );
    json!({ "says": says, "says_among_tokens": [token_name], "not_held_yet": if open { texts(&[&shown.detail]) } else { vec![] } })
}

/// A case with its lists of texts ([`row_says`]).
fn with(mut case: Value, lists: Value) -> Value {
    for (name, list) in lists.as_object().unwrap() {
        case[name] = list.clone();
    }
    case
}

/// What every view shows of a form. (A placeholder and a field's choices
/// are helps a view may show; they are not held to.)
fn form_says(form: &api::Form) -> Vec<String> {
    let mut says = vec![form.title.clone()];
    if !form.problem.is_empty() {
        says.push(form.problem.clone());
        return says;
    }
    for field in &form.fields {
        says.extend(texts(&[&field.label, &field.value, &field.problem]));
    }
    // A link's request: what is asked, and the two buttons' words.
    let (asks, decline) = (
        form.asks.clone().unwrap_or_default(),
        form.decline.clone().unwrap_or_default(),
    );
    says.extend(texts(&[
        &asks,
        &form.note,
        &form.caution,
        &form.action,
        &decline,
    ]));
    says.extend(form.offers.iter().map(|o| o.label.clone()));
    says
}

fn alice() -> Context {
    Context {
        user: "alice".into(),
        token: Some(psi()),
        balance: Some("1204.5000".into()),
        state: api::state::ASK.into(),
        spendable: vec![(psi(), "1204.5000".into()), (token(3, "", 0), "7".into())],
        // Live, and at or past its floor: what it holds has its basis.
        basis: Some(120),
        ..Context::default()
    }
}

fn terms(
    takes: bool,
    withdrawable: bool,
    whole: bool,
    held: &str,
) -> Option<Result<api::CustodyTerms, String>> {
    Some(Ok(api::CustodyTerms {
        takes_deposits: takes,
        withdrawable,
        whole_only: whole,
        opened: true,
        held: held.into(),
        block: 120,
        frozen: false,
    }))
}

/// The same, read on a host that stamps no read: of no block that is known.
fn terms_unstamped(
    takes: bool,
    withdrawable: bool,
    whole: bool,
    held: &str,
) -> Option<Result<api::CustodyTerms, String>> {
    terms(takes, withdrawable, whole, held).map(|t| t.map(|t| api::CustodyTerms { block: 0, ..t }))
}

fn account(address: Address, t: &api::TokenInfo, amount: &str) -> AccountFacts<'static> {
    // (Leaked: a test's rows live as long as the test.)
    let t: &'static api::TokenInfo = Box::leak(Box::new(t.clone()));
    let amount: &'static str = Box::leak(amount.to_string().into_boxed_str());
    AccountFacts {
        me: "alice",
        token: t,
        address,
        amount,
        state: api::state::ASK,
        waiting: "",
        held_for_others: "",
        name: "",
        withdrawable: false,
        whole_only: false,
        frozen: false,
        // (The network of these rows names the base's own billing
        // service, unless a row says another.)
        bills: group_cases::BASE_BILLS,
    }
}

fn sub(name: &str, kind_: u8) -> Address {
    Address {
        trustee: "alice".into(),
        beneficiary: "alice".into(),
        kind: kind_,
        tag: api::tag_of_name(name).unwrap(),
        name: name.into(),
    }
}

fn rows() -> Vec<Value> {
    let mut rows = Vec::new();
    let mut add = |name: &str, row: api::AccountRow| {
        // NOT HELD YET (the project owner's words to choose): a balance's
        // second line ("Arrives after you accept") and what stands under
        // "Kept by @x" ("account type 16").
        let open = row.address.is_own() || !row.keeper.is_empty();
        let lists = row_says(&row.shown, &row.token_name, open);
        rows.push(with(json!({ "name": name, "list": "accounts", "row": record(&row), "group": row.group, "route": row.route }), lists));
    };
    let own = Address::own("alice");
    add(
        "a balance",
        show::account_row(account(own.clone(), &psi(), "1204.5000")),
    );
    add(
        "a balance with something waiting and something held for others",
        show::account_row(AccountFacts {
            waiting: "5.0000",
            held_for_others: "2.5000",
            ..account(own.clone(), &psi(), "100.0000")
        }),
    );
    add(
        "a token chosen to accept, none held yet",
        show::account_row(AccountFacts {
            state: api::state::ACCEPT,
            ..account(own.clone(), &psi(), "0.0000")
        }),
    );
    add(
        "a token the wallet has no record of",
        show::account_row(account(own.clone(), &token(3, "", 0), "7")),
    );
    add(
        "a sub-account that stays when empty",
        show::account_row(AccountFacts {
            name: "savings",
            ..account(sub("savings", api::sub_account::KEPT), &psi(), "250.0000")
        }),
    );
    add(
        "an empty sub-account",
        show::account_row(AccountFacts {
            name: "spare",
            ..account(sub("spare", api::sub_account::KEPT), &psi(), "0.0000")
        }),
    );
    add(
        "a sub-account whose tag is not a name",
        show::account_row(AccountFacts {
            name: "11495104353665842533",
            ..account(
                Address {
                    tag: group_cases::NO_NAME_TAG,
                    name: String::new(),
                    ..sub("x", api::sub_account::PASSING)
                },
                &psi(),
                "1.0000",
            )
        }),
    );
    let kept = |keeper: &str, kind_: u8| Address::held(keeper, "alice", kind_);
    add(
        "what a keeper holds, to take back in part or in full",
        show::account_row(AccountFacts {
            withdrawable: true,
            ..account(kept("exchange", 16), &psi(), "12.5000")
        }),
    );
    add(
        "what a keeper holds, all at once only",
        show::account_row(AccountFacts {
            withdrawable: true,
            whole_only: true,
            ..account(kept("bridge", 17), &psi(), "3.0000")
        }),
    );
    add(
        "what only its keeper can move",
        show::account_row(account(kept("escrowapp", 20), &psi(), "9.0000")),
    );
    // Fuel is the billing service's escrow of its own fuel kind; the same
    // kind under another keeper is whatever that keeper means by it.
    add(
        "fuel",
        show::account_row(account(
            kept("vserver", tokens_client_plugin::logic::FUEL_KIND),
            &psi(),
            "0.3000",
        )),
    );
    add(
        "another keeper's account of the kind fuel has",
        show::account_row(account(
            kept("bridge", tokens_client_plugin::logic::FUEL_KIND),
            &psi(),
            "0.3000",
        )),
    );
    add(
        "a keeper's account the issuer froze",
        show::account_row(AccountFacts {
            withdrawable: true,
            frozen: true,
            ..account(kept("exchange", 16), &psi(), "12.5000")
        }),
    );
    // WHO BILLS IS THE NETWORK'S TO SAY (at the end: the rows above keep
    // their places). On a network that names another account as its
    // billing service, fuel is what THAT account holds; what the base's
    // billing service holds there under the same kind is a keeper's
    // account as any other; and where the network names none, nothing is
    // fuel.
    add(
        "fuel, on a network that names another billing service",
        show::account_row(AccountFacts {
            bills: group_cases::OTHER_BILLS,
            ..account(
                kept(
                    group_cases::OTHER_BILLS,
                    tokens_client_plugin::logic::FUEL_KIND,
                ),
                &psi(),
                "0.3000",
            )
        }),
    );
    add(
        "the base's billing service's account of the kind fuel has, on that network",
        show::account_row(AccountFacts {
            bills: group_cases::OTHER_BILLS,
            ..account(
                kept(
                    group_cases::BASE_BILLS,
                    tokens_client_plugin::logic::FUEL_KIND,
                ),
                &psi(),
                "0.3000",
            )
        }),
    );
    add(
        "an account of the kind fuel has, on a network where nobody bills",
        show::account_row(AccountFacts {
            bills: "",
            ..account(
                kept(
                    group_cases::BASE_BILLS,
                    tokens_client_plugin::logic::FUEL_KIND,
                ),
                &psi(),
                "0.3000",
            )
        }),
    );
    rows
}

fn waiting() -> Vec<Value> {
    let transfer = |incoming: bool| api::PendingTransfer {
        token_id: 1,
        token: "psi".into(),
        creditor: if incoming { "bob" } else { "alice" }.into(),
        debitor: if incoming { "alice" } else { "bob" }.into(),
        amount: "5.0000".into(),
        memo: "for lunch, thanks @carol".into(),
        tag: 0xa1,
        incoming,
        frozen: false,
        settling: None,
    };
    let mut out = Vec::new();
    for (name, incoming, first, from_now_on) in [
        ("a transfer to accept", true, false, false),
        (
            "a first transfer of a token: accepting is agreeing to its terms",
            true,
            true,
            false,
        ),
        (
            "a transfer to accept, where the view asked for the offer",
            true,
            false,
            true,
        ),
        (
            "a transfer the user sent, not accepted yet",
            false,
            false,
            false,
        ),
        (
            "a transfer to the user that the issuer froze",
            true,
            false,
            false,
        ),
    ] {
        let t = api::PendingTransfer {
            frozen: name.contains("froze"),
            ..transfer(incoming)
        };
        let row = api::WaitingRow {
            shown: show::waiting_shown(&t, "psi", first, from_now_on),
            transfer: t,
        };
        let mut lists = row_says(&row.shown, "psi", false);
        // The memo as it was written: shown, and never a name.
        lists["says"]
            .as_array_mut()
            .unwrap()
            .push(json!(row.transfer.memo));
        out.push(with(
            json!({ "name": name, "list": "waiting", "row": record(&row) }),
            lists,
        ));
    }
    out
}

/// A place: who held it, and for whom. One name: that account's balance.
type Place = (&'static str, &'static str);
const fn own(account: &'static str) -> Place {
    (account, account)
}
/// The token's own two addresses are its issuer's: here carol's.
const UNISSUED: Place = ("carol", "carol");
const RETIRED: Place = ("carol", "carol");

fn movement(kind_: &str, from: Place, to: Place, effect: &str, me: &str) -> api::ActivityRow {
    let activity = api::Activity {
        kind: kind_.into(),
        token_id: 1,
        token: "psi".into(),
        from_holder: from.0.into(),
        from_owner: from.1.into(),
        to_holder: to.0.into(),
        to_owner: to.1.into(),
        effect: effect.into(),
        amount: "5.0000".into(),
        memo: String::new(),
        time: "2026-12-03T10:00:01.000Z".into(),
        ..api::Activity::default()
    };
    show::activity_row(activity, &psi(), me)
}

/// Every movement of the page's `describeActivity` tests, as alice reads
/// it unless said: (kind, from, to, effect, reader, the sentence).
const MOVEMENTS: &[(&str, Place, Place, &str, &str, &str)] = &[
    (
        "transferred",
        own("alice"),
        own("bob"),
        "outgoing",
        "alice",
        "Sent to @bob",
    ),
    (
        "transferred",
        own("bob"),
        own("alice"),
        "incoming",
        "alice",
        "Received from @bob",
    ),
    (
        "minted",
        UNISSUED,
        own("carol"),
        "incoming",
        "carol",
        "Minted",
    ),
    (
        "burned",
        own("alice"),
        RETIRED,
        "outgoing",
        "alice",
        "Burned",
    ),
    // As the issuer reads a holder's burn (the retired address is its own).
    (
        "burned",
        own("bob"),
        RETIRED,
        "neither",
        "carol",
        "Burned by @bob",
    ),
    // A transfer that waits, from each side.
    (
        "credited",
        own("alice"),
        ("alice", "bob"),
        "outgoing",
        "alice",
        "Sent to @bob, for them to accept",
    ),
    (
        "debited",
        ("alice", "bob"),
        own("bob"),
        "neither",
        "alice",
        "@bob accepted your transfer",
    ),
    (
        "returned",
        ("alice", "bob"),
        own("alice"),
        "incoming",
        "alice",
        "Transfer to @bob came back",
    ),
    (
        "credited",
        own("bob"),
        ("bob", "alice"),
        "neither",
        "alice",
        "@bob sent this, for you to accept",
    ),
    (
        "debited",
        ("bob", "alice"),
        own("alice"),
        "incoming",
        "alice",
        "Received from @bob",
    ),
    (
        "returned",
        ("bob", "alice"),
        own("bob"),
        "neither",
        "alice",
        "Transfer from @bob went back",
    ),
    // A bystander is not told that a transfer was sent to them.
    (
        "credited",
        ("exchange", "alice"),
        ("exchange", "carol"),
        "neither",
        "alice",
        "@exchange sent @carol 5.0000 out of what it held for you, for them to accept",
    ),
    (
        "credited",
        ("alice", "bob"),
        ("bob", "carol"),
        "neither",
        "alice",
        "@bob sent @carol 5.0000 out of what you held for them, for them to accept",
    ),
    // The issuer taking by its right, by where it was taken from: to
    // destroy it, or into its own balance.
    (
        "taken",
        own("alice"),
        RETIRED,
        "outgoing",
        "alice",
        "Taken by the issuer",
    ),
    (
        "taken",
        own("bob"),
        RETIRED,
        "neither",
        "carol",
        "Taken from @bob",
    ),
    (
        "taken",
        own("bob"),
        own("carol"),
        "incoming",
        "carol",
        "Taken from @bob",
    ),
    (
        "taken",
        ("alice", "bob"),
        RETIRED,
        "neither",
        "alice",
        "The issuer took 5.0000 you held for @bob",
    ),
    (
        "taken",
        ("exchange", "alice"),
        RETIRED,
        "neither",
        "alice",
        "The issuer took 5.0000 that @exchange held for you",
    ),
    (
        "taken",
        ("exchange", "bob"),
        RETIRED,
        "neither",
        "carol",
        "Taken from what @exchange held for @bob",
    ),
    // Fuel is fuel: bought, given, and paid from.
    (
        "fueled",
        own("alice"),
        ("vserver", "alice"),
        "outgoing",
        "alice",
        "Fuel refill",
    ),
    (
        "fueled",
        own("genesis"),
        ("vserver", "alice"),
        "neither",
        "alice",
        "Fuel refill from @genesis",
    ),
    (
        "fueled",
        ("exchange", "alice"),
        ("vserver", "alice"),
        "neither",
        "alice",
        "Fuel refill",
    ),
    (
        "fueled",
        own("alice"),
        ("vserver", "bob"),
        "outgoing",
        "alice",
        "Bought fuel for @bob",
    ),
    (
        "fueled",
        own("carol"),
        ("vserver", "bob"),
        "neither",
        "alice",
        "@carol bought fuel for @bob",
    ),
    (
        "fueled",
        ("exchange", "carol"),
        ("vserver", "bob"),
        "neither",
        "alice",
        "Fuel was added for @bob",
    ),
    // (The billing service taking an escrow whole into the credit it
    // charges: gofractally/psibase#2408. It read "Paid from your fuel".)
    (
        "fuel-used",
        ("vserver", "alice"),
        own("vserver"),
        "neither",
        "alice",
        "@vserver took your fuel into your credit with it",
    ),
    (
        "fuel-used",
        ("vserver", "bob"),
        own("vserver"),
        "neither",
        "alice",
        "@vserver took the fuel of @bob into its credit",
    ),
    (
        "fuel-returned",
        own("vserver"),
        ("vserver", "alice"),
        "neither",
        "alice",
        "@vserver gave fuel back",
    ),
    (
        "fuel-returned",
        own("vserver"),
        ("vserver", "bob"),
        "neither",
        "alice",
        "@vserver gave fuel back to @bob",
    ),
    // A deposit, from each side.
    (
        "held",
        own("alice"),
        ("exchange", "alice"),
        "outgoing",
        "alice",
        "Deposited with @exchange",
    ),
    (
        "held",
        own("exchange"),
        ("exchange", "alice"),
        "neither",
        "alice",
        "@exchange now holds 5.0000 for you",
    ),
    (
        "held",
        own("carol"),
        ("exchange", "alice"),
        "neither",
        "alice",
        "@carol added 5.0000 to what @exchange holds for you",
    ),
    (
        "held",
        own("alice"),
        ("vserver", "bob"),
        "outgoing",
        "alice",
        "Paid into what @vserver holds for @bob",
    ),
    (
        "held",
        own("alice"),
        ("alice", "bob"),
        "outgoing",
        "alice",
        "You set aside 5.0000 as held for @bob",
    ),
    (
        "held",
        own("bob"),
        ("alice", "bob"),
        "neither",
        "alice",
        "@bob deposited 5.0000 with you",
    ),
    (
        "held",
        own("carol"),
        ("alice", "bob"),
        "neither",
        "alice",
        "@carol added 5.0000 to what you hold for @bob",
    ),
    (
        "held",
        own("alice"),
        ("alice", "alice"),
        "outgoing",
        "alice",
        "You set aside 5.0000 for yourself",
    ),
    // Where what left an escrow went, and not who moved it.
    (
        "released",
        ("exchange", "alice"),
        own("alice"),
        "incoming",
        "alice",
        "Taken into your balance from @exchange",
    ),
    // WHAT A PERSON SAW AFTER 7 ARRIVED THROUGH THE BRIDGE (the owner, 9
    // December): the bridge moved some of its own holding into what it
    // holds for them. Never "that @bridge held for @bridge".
    (
        "moved",
        ("bridge", "bridge"),
        ("bridge", "alice"),
        "neither",
        "alice",
        "@bridge now holds 5.0000 for you",
    ),
    (
        "held",
        own("bridge"),
        ("bridge", "alice"),
        "neither",
        "alice",
        "@bridge now holds 5.0000 for you",
    ),
    (
        "released",
        ("bridge", "alice"),
        own("alice"),
        "incoming",
        "alice",
        "Taken into your balance from @bridge",
    ),
    (
        "released",
        ("exchange", "alice"),
        own("exchange"),
        "neither",
        "alice",
        "5.0000 that @exchange held for you went to @exchange's own balance",
    ),
    (
        "released",
        ("exchange", "alice"),
        own("carol"),
        "neither",
        "alice",
        "5.0000 that @exchange held for you went to @carol",
    ),
    (
        "released",
        ("exchange", "bob"),
        own("alice"),
        "incoming",
        "alice",
        "Received from what @exchange held for @bob",
    ),
    (
        "released",
        ("alice", "bob"),
        own("alice"),
        "incoming",
        "alice",
        "5.0000 you held for @bob came back to your balance",
    ),
    (
        "released",
        ("alice", "bob"),
        own("bob"),
        "neither",
        "alice",
        "5.0000 you held for @bob went to their balance",
    ),
    (
        "released",
        ("alice", "bob"),
        own("carol"),
        "neither",
        "alice",
        "5.0000 you held for @bob went to @carol",
    ),
    (
        "released",
        ("alice", "alice"),
        own("alice"),
        "incoming",
        "alice",
        "5.0000 you had set aside came back to your balance",
    ),
    // Between two escrows, of one holder or of two.
    (
        "moved",
        ("exchange", "bob"),
        ("exchange", "alice"),
        "neither",
        "alice",
        "5.0000 that @exchange held for @bob is now held for you",
    ),
    (
        "moved",
        ("exchange", "alice"),
        ("exchange", "bob"),
        "neither",
        "alice",
        "5.0000 that @exchange held for you is now held for @bob",
    ),
    (
        "moved",
        ("alice", "bob"),
        ("alice", "carol"),
        "neither",
        "alice",
        "5.0000 you held for @bob is now held for @carol",
    ),
    (
        "moved",
        ("exchange", "alice"),
        ("exchange", "alice"),
        "neither",
        "alice",
        "5.0000 that @exchange held for you was moved between two escrows",
    ),
    (
        "moved",
        ("alice", "bob"),
        ("exchange", "bob"),
        "neither",
        "alice",
        "5.0000 you held for @bob is now held by @exchange for @bob",
    ),
    (
        "moved",
        ("alice", "bob"),
        ("exchange", "bob"),
        "neither",
        "bob",
        "5.0000 that @alice held for you is now held by @exchange for you",
    ),
    (
        "moved",
        ("alice", "bob"),
        ("exchange", "bob"),
        "neither",
        "exchange",
        "5.0000 that @alice held for @bob is now held by you for @bob",
    ),
    // A kind this wallet does not know is shown as it came.
    (
        "something-new",
        own("alice"),
        own("bob"),
        "neither",
        "alice",
        "something-new",
    ),
];

fn activity() -> Vec<Value> {
    let mut out: Vec<Value> = MOVEMENTS
        .iter()
        .map(|(kind_, from, to, effect, me, sentence)| {
            let row = movement(kind_, *from, *to, effect, me);
            assert_eq!(&row.title, sentence, "{kind_} {from:?} {to:?} as {me}");
            assert_eq!((row.figure.clone(), row.amount.clone()), (format!("{}5.0000", row.sign), "5.0000 psi".to_string()));
            json!({ "name": format!("{kind_}: {sentence}"), "me": me, "row": record(&row), "says": [row.title, row.figure], "says_among_tokens": [row.token_name] })
        })
        .collect();
    // A memo is shown as written and is not a place where a name is marked.
    let mut row = movement("transferred", own("bob"), own("alice"), "incoming", "alice");
    row.memo = "thanks @alice, say hi to @mallory".into();
    row.activity.memo = row.memo.clone();
    out.push(json!({ "name": "a memo that looks like names", "me": "alice", "row": record(&row), "says": [row.title, row.figure, row.memo], "says_among_tokens": [row.token_name] }));
    // A transfer that waited is two movements with a memo each: the one
    // that ended it shows what its sender said beside what was said on
    // accepting it.
    let accepted = api::Activity {
        memo: "thanks".into(),
        sent_memo: "for lunch".into(),
        from_kind: 1,
        waiting_tag: 0xa1,
        by: "alice".into(),
        ..movement(
            "debited",
            ("bob", "alice"),
            own("alice"),
            "incoming",
            "alice",
        )
        .activity
    };
    let row = show::activity_row(accepted, &psi(), "alice");
    assert_eq!(
        (row.memo.as_str(), row.sent_memo.as_str()),
        ("thanks", "for lunch")
    );
    out.push(json!({ "name": "a transfer that waited, accepted: both memos", "me": "alice", "row": record(&row), "says": [row.title, row.figure, row.sent_memo, row.memo], "says_among_tokens": [row.token_name] }));
    // A large amount is grouped; a token the wallet has no record of is named by its number.
    let big = api::Activity {
        amount: "1234567".into(),
        token_id: 3,
        token: "#3".into(),
        ..movement("minted", own("alice"), own("alice"), "incoming", "alice").activity
    };
    let row = show::activity_row(big, &token(3, "", 0), "alice");
    out.push(json!({ "name": "a large amount of a token the wallet has no record of", "me": "alice", "row": record(&row), "says": [row.title, row.figure], "says_among_tokens": [row.token_name] }));
    out
}

/// The amounts of the page's tests, as typed: (text, places (None: not
/// known), the amount read or `None`).
const TYPED: &[(&str, Option<u8>, Option<&str>)] = &[
    ("1.5", Some(4), Some("1.5000")),
    (" 1,000 ", Some(2), Some("1000.00")),
    (".5", Some(1), Some("0.5")),
    (".1", Some(4), Some("0.1000")),
    ("0.1", Some(4), Some("0.1000")),
    ("7", Some(0), Some("7")),
    ("7.", Some(0), Some("7")),
    ("1,000.5", Some(2), Some("1000.50")),
    ("12,345,678", Some(0), Some("12345678")),
    (
        "12345678901.12345678",
        Some(8),
        Some("12345678901.12345678"),
    ),
    (
        "18446744073709551615",
        Some(0),
        Some("18446744073709551615"),
    ),
    ("0", Some(4), Some("0.0000")),
    // A comma is never anything but a thousands separator.
    ("1,5", Some(4), None),
    (",5", Some(4), None),
    ("1,0000", Some(4), None),
    ("1,000,", Some(4), None),
    ("1000,000", Some(4), None),
    ("1.000,5", Some(4), None),
    ("1.5,000", Some(4), None),
    // What the token cannot hold.
    ("", Some(4), None),
    (".", Some(4), None),
    ("-1", Some(4), None),
    ("1e3", Some(4), None),
    ("x", Some(4), None),
    ("x", Some(0), None),
    ("1.23", Some(1), None),
    ("1.5", Some(0), None),
    ("18446744073709551616", Some(0), None),
    // A token whose places are not known.
    (".1", None, Some("0.1")),
    ("1.", None, Some("1")),
    (" 1,000.50 ", None, Some("1000.50")),
    ("12", None, Some("12")),
    (".", None, None),
    ("", None, None),
    ("1,5", None, None),
    ("lots", None, None),
];

fn typed() -> Vec<Value> {
    TYPED
        .iter()
        .map(|(text, places, amount)| {
            let read = show::typed(text, *places);
            assert_eq!(
                Some(read.amount.as_str()).filter(|a| !a.is_empty()),
                *amount,
                "{text:?} with {places:?} places"
            );
            assert_eq!(read.problem.is_empty(), amount.is_some(), "{text:?}");
            json!({ "text": text, "places": places, "typed": record(&read) })
        })
        .collect()
}

fn forms() -> Vec<Value> {
    let mut forms = Vec::new();
    let mut add = |name: &str, draft: Draft, ctx: &Context| {
        let form = ticket::form(&draft, ctx);
        forms.push(json!({ "name": name, "asked": record(&draft), "form": record(&form), "says": form_says(&form) }));
    };
    let a = alice();
    let send = |to: &str, amount: &str, token: &str, memo: &str| Draft {
        account: to.into(),
        amount: amount.into(),
        token_text: token.into(),
        memo: memo.into(),
        ..Draft::of(kind::SEND)
    };
    // A send that names no token is of NONE, unless the user holds
    // exactly one (the plugin's `context` looks the token up by
    // `ticket::token_chosen`, as these contexts do).
    let chosen = |spendable: Vec<(api::TokenInfo, String)>| {
        let asked = ticket::token_chosen(&Draft::of(kind::SEND), &spendable);
        let token = spendable
            .iter()
            .find(|(t, _)| t.id.to_string() == asked)
            .map(|(t, _)| t.clone());
        Context {
            balance: token.as_ref().and_then(|t| {
                spendable
                    .iter()
                    .find(|(s, _)| s.id == t.id)
                    .map(|(_, amount)| amount.clone())
            }),
            token,
            spendable,
            ..a.clone()
        }
    };
    add(
        "an empty send",
        Draft::of(kind::SEND),
        &chosen(a.spendable.clone()),
    );
    add(
        "an empty send where exactly one token is held: that one",
        Draft::of(kind::SEND),
        &chosen(vec![(token(3, "", 0), "7".into())]),
    );
    add(
        "an empty send where no token is held",
        Draft::of(kind::SEND),
        &chosen(vec![]),
    );
    add("a send ready to go", send("bob", "5", "psi", "lunch"), &a);
    add("a send of .1", send("bob", ".1", "psi", ""), &a);
    add("a send of 0.1", send("bob", "0.1", "psi", ""), &a);
    add(
        "a send of 1,000.5 (a comma that groups thousands)",
        send("bob", "1,000.5", "psi", ""),
        &a,
    );
    add(
        "a send to what is not an account name",
        send("Not An Account", "5", "psi", ""),
        &a,
    );
    add(
        "a send to the user's own account",
        send("alice", "5", "psi", ""),
        &a,
    );
    add(
        "a send of more than there is",
        send("bob", "5000", "psi", ""),
        &a,
    );
    add("a send of zero", send("bob", "0.0000", "psi", ""), &a);
    // A token the user has none of: said ONCE, by the token's field.
    let empty = Context {
        balance: Some("0.0000".into()),
        ..a.clone()
    };
    add(
        "a send of a token the user has none of",
        send("bob", "5", "psi", ""),
        &empty,
    );
    add(
        "a burn of a token the user has none of",
        Draft {
            amount: "1".into(),
            token_text: "psi".into(),
            ..Draft::of(kind::BURN)
        },
        &empty,
    );
    add(
        "a send of a token none was last heard of, while the wallet is not live: not refused",
        send("bob", "5", "psi", ""),
        &Context {
            basis: None,
            ..empty.clone()
        },
    );
    // What the plugin holds is only what it has HEARD: while it is not
    // live, or is behind its own last command, nothing is refused on it
    // and nothing is said of it. The chain's refusal is the truth.
    let behind = Context {
        basis: None,
        ..a.clone()
    };
    add(
        "a send of more than was last heard of, while the wallet is not live: not refused",
        send("bob", "5000", "psi", ""),
        &behind,
    );
    add(
        "a burn of more than was last heard of, while the wallet is not live: not refused",
        Draft {
            amount: "5000".into(),
            token_text: "psi".into(),
            ..Draft::of(kind::BURN)
        },
        &behind,
    );
    add(
        "a send with a memo that is too long",
        send("bob", "5", "psi", &"é".repeat(41)),
        &a,
    );
    add(
        "a send of a token that does not exist",
        send("bob", "5", "alice.nope", ""),
        &Context {
            token: None,
            balance: None,
            ..a.clone()
        },
    );
    add(
        "a send of what is not a token",
        send("bob", "5", "cf3", ""),
        &Context {
            token: None,
            balance: None,
            ..a.clone()
        },
    );
    add(
        "a send with nobody signed in",
        send("bob", "5", "psi", ""),
        &Context::default(),
    );
    // Every refusal of a typed amount, said in a form.
    for (text, places, amount) in TYPED {
        if let (Some(places), None, false) = (places, amount, text.trim().is_empty()) {
            let t = token(9, "alice.tst", *places);
            let ctx = Context {
                token: Some(t),
                balance: Some(show::largest_amount(*places)),
                ..a.clone()
            };
            add(
                &format!("a send of {text:?} of a token with {places} places"),
                send("bob", text, "alice.tst", ""),
                &ctx,
            );
        }
    }
    add(
        "a burn",
        Draft {
            amount: "1".into(),
            token_text: "psi".into(),
            ..Draft::of(kind::BURN)
        },
        &a,
    );
    // A keeper: deposit and withdraw, by its terms.
    let keeper = |kind_: &str, amount: &str| Draft {
        amount: amount.into(),
        token_text: "psi".into(),
        account: "exchange".into(),
        type_text: "16".into(),
        ..Draft::of(kind_)
    };
    add(
        "a deposit before the keeper is named",
        Draft {
            token_text: "psi".into(),
            ..Draft::of(kind::DEPOSIT)
        },
        &a,
    );
    add(
        "a deposit with a keeper that gives it back",
        keeper(kind::DEPOSIT, "10"),
        &Context {
            custody: terms(true, true, false, "12.5000"),
            ..a.clone()
        },
    );
    add(
        "a deposit with a keeper that gives it back all at once",
        keeper(kind::DEPOSIT, "10"),
        &Context {
            custody: terms(true, true, true, "0.0000"),
            ..a.clone()
        },
    );
    add(
        "a deposit only the keeper can move afterwards",
        keeper(kind::DEPOSIT, "10"),
        &Context {
            custody: terms(true, false, false, "0.0000"),
            ..a.clone()
        },
    );
    add(
        "a deposit the keeper does not take",
        keeper(kind::DEPOSIT, "10"),
        &Context {
            custody: terms(false, true, false, "0.0000"),
            ..a.clone()
        },
    );
    add(
        "a deposit of a token the user has none of",
        keeper(kind::DEPOSIT, "10"),
        &Context {
            custody: terms(true, true, false, "0.0000"),
            balance: Some("0.0000".into()),
            ..a.clone()
        },
    );
    add(
        "a deposit of more than there is",
        keeper(kind::DEPOSIT, "5000"),
        &Context {
            custody: terms(true, true, false, "0.0000"),
            ..a.clone()
        },
    );
    add(
        "a deposit of a token none was last heard of, while the wallet is not live: not refused",
        keeper(kind::DEPOSIT, "10"),
        &Context {
            custody: terms(true, true, false, "0.0000"),
            balance: Some("0.0000".into()),
            ..behind.clone()
        },
    );
    add(
        "a deposit the keeper did not take when last read, with no block to say when: not refused",
        keeper(kind::DEPOSIT, "10"),
        &Context {
            custody: terms_unstamped(false, true, false, "0.0000"),
            ..a.clone()
        },
    );
    add(
        "a deposit with oneself",
        Draft {
            account: "alice".into(),
            ..keeper(kind::DEPOSIT, "10")
        },
        &a,
    );
    add(
        "a deposit into a type that is the network's own",
        Draft {
            type_text: "2".into(),
            ..keeper(kind::DEPOSIT, "10")
        },
        &a,
    );
    add(
        "a deposit where the keeper's terms could not be read",
        keeper(kind::DEPOSIT, "10"),
        &Context {
            custody: Some(Err("the node did not answer".into())),
            ..a.clone()
        },
    );
    add(
        "a deposit somebody else will own",
        Draft {
            beneficiary: "carol".into(),
            ..keeper(kind::DEPOSIT_FOR, "10")
        },
        &a,
    );
    add(
        "a withdrawal in part",
        keeper(kind::WITHDRAW, "2.5"),
        &Context {
            custody: terms(true, true, false, "12.5000"),
            ..a.clone()
        },
    );
    add(
        "a withdrawal of more than is held",
        keeper(kind::WITHDRAW, "20"),
        &Context {
            custody: terms(true, true, false, "12.5000"),
            ..a.clone()
        },
    );
    add(
        "a withdrawal that leaves only all at once",
        keeper(kind::WITHDRAW, "1"),
        &Context {
            custody: terms(true, true, true, "3.0000"),
            ..a.clone()
        },
    );
    add(
        "a withdrawal where nothing is held",
        keeper(kind::WITHDRAW, "1"),
        &Context {
            custody: terms(true, true, false, "0.0000"),
            ..a.clone()
        },
    );
    add(
        "a withdrawal only the keeper can make",
        keeper(kind::WITHDRAW, "1"),
        &Context {
            custody: terms(true, false, false, "9.0000"),
            ..a.clone()
        },
    );
    add(
        "a withdrawal of more than was read, with no block to say when: not refused",
        keeper(kind::WITHDRAW, "20"),
        &Context {
            custody: terms_unstamped(true, true, false, "12.5000"),
            ..a.clone()
        },
    );
    add(
        "a withdrawal where nothing was read, with no block to say when: not refused",
        keeper(kind::WITHDRAW, "1"),
        &Context {
            custody: terms_unstamped(true, true, false, "0.0000"),
            ..a.clone()
        },
    );
    add(
        "a withdrawal read at a block the wallet is already past: not refused",
        keeper(kind::WITHDRAW, "20"),
        &Context {
            custody: terms(true, true, false, "12.5000"),
            basis: Some(121),
            ..a.clone()
        },
    );
    // A tag is a number: a word typed is refused (a word is a tag only at
    // the user's own sub-accounts, where it is the sub-account's name).
    add(
        "a withdrawal with a word typed as the tag: refused, a tag here is a number",
        Draft {
            tag: "demo".into(),
            ..keeper(kind::WITHDRAW, "1")
        },
        &Context {
            custody: terms(true, true, false, "12.5000"),
            ..a.clone()
        },
    );
    add(
        "a withdrawal with a number typed as the tag",
        Draft {
            tag: "8".into(),
            ..keeper(kind::WITHDRAW, "1")
        },
        &Context {
            custody: terms(true, true, false, "12.5000"),
            ..a.clone()
        },
    );
    // Sub-accounts, and moving between the user's own accounts.
    let named = |kind_: &str, name: &str, amount: &str| Draft {
        name: name.into(),
        token_text: "psi".into(),
        amount: amount.into(),
        ..Draft::of(kind_)
    };
    add(
        "a new sub-account",
        Draft {
            option: "y".into(),
            ..named(kind::NEW_ACCOUNT, "savings", "250")
        },
        &a,
    );
    // The name rule, said by the form before anything is sent (the API's
    // two sentences); capitals are not a problem: the name is lower-cased.
    add(
        "a new sub-account whose name has a space",
        named(kind::NEW_ACCOUNT, "my savings", "1"),
        &a,
    );
    add(
        "a new sub-account whose name is in another script",
        named(kind::NEW_ACCOUNT, "épargne", "1"),
        &a,
    );
    add(
        "a new sub-account whose name has 19 characters",
        named(kind::NEW_ACCOUNT, "abcdefghijklmnopqrs", "1"),
        &a,
    );
    add(
        "a new sub-account whose name does not fit 64 bits",
        named(kind::NEW_ACCOUNT, "q9q9q9q9q9q9q9q9q9", "1"),
        &a,
    );
    add(
        "a new sub-account whose name was typed with capitals",
        named(kind::NEW_ACCOUNT, "Savings", "1"),
        &a,
    );
    add(
        "into a sub-account",
        named(kind::PUT_IN, "savings", "10"),
        &a,
    );
    add(
        "out of a sub-account",
        named(kind::TAKE_OUT, "savings", "10"),
        &Context {
            from_amount: Some("250.0000".into()),
            ..a.clone()
        },
    );
    add(
        "between two sub-accounts, as typed",
        Draft {
            other: "spare".into(),
            ..named(kind::MOVE, "savings", "10")
        },
        &Context {
            from_amount: Some("250.0000".into()),
            ..a.clone()
        },
    );
    add(
        "between two sub-accounts, more than is there",
        Draft {
            other: "spare".into(),
            ..named(kind::MOVE, "savings", "300")
        },
        &Context {
            from_amount: Some("250.0000".into()),
            ..a.clone()
        },
    );
    add("between two sub-accounts, more than was last heard of, while the wallet is not live: not refused", Draft { other: "spare".into(), ..named(kind::MOVE, "savings", "300") }, &Context { from_amount: Some("250.0000".into()), ..behind.clone() });
    add("into a sub-account, more than was last heard of, while the wallet is not live: not refused", named(kind::PUT_IN, "savings", "5000"), &behind);
    let between = |from: Address, to: Address| Draft {
        token: 1,
        from,
        to,
        amount: "10".into(),
        ..Draft::of(kind::MOVE)
    };
    add(
        "a move from the balance into a sub-account (from rows)",
        between(Address::own("alice"), sub("savings", 16)),
        &a,
    );
    add(
        "a move out of a sub-account to the balance (from rows)",
        between(sub("savings", 16), Address::own("alice")),
        &Context {
            from_amount: Some("250.0000".into()),
            ..a.clone()
        },
    );
    add(
        "a move into what a keeper holds (from rows)",
        between(
            Address::own("alice"),
            Address::held("exchange", "alice", 16),
        ),
        &a,
    );
    add(
        "a move out of what a keeper holds (from rows)",
        between(
            Address::held("exchange", "alice", 16),
            Address::own("alice"),
        ),
        &Context {
            from_amount: Some("12.5000".into()),
            ..a.clone()
        },
    );
    add(
        "a move to somebody else's account is not a move",
        between(Address::own("alice"), Address::own("bob")),
        &a,
    );
    // A waiting transfer's own, and what may be offered beside it.
    let row = |kind_: &str, from_now_on: bool| Draft {
        token: 1,
        account: "bob".into(),
        tag: "161".into(),
        from_now_on,
        ..Draft::of(kind_)
    };
    add("accepting a transfer", row(kind::ACCEPT, false), &a);
    add(
        "accepting a transfer where the view asked for the offer",
        row(kind::ACCEPT, true),
        &a,
    );
    // Everything that waits and can be accepted as it is, in one transaction.
    let taken = |rows: usize, eligible: u32| ticket::Claimable {
        rows: (0..rows)
            .map(|i| (1, "bob".to_string(), i as u64 + 1, "1.0000".to_string()))
            .collect(),
        eligible,
        sums: vec![format!("{rows}.0000 psi"), "3.00 alice.cat".to_string()],
    };
    add(
        "accepting every transfer that waits",
        Draft::of(kind::ACCEPT_ALL),
        &Context {
            claimable: Some(taken(5, 5)),
            ..a.clone()
        },
    );
    add(
        "accepting the first of more transfers than one transaction takes",
        Draft::of(kind::ACCEPT_ALL),
        &Context {
            claimable: Some(taken(16, 20)),
            ..a.clone()
        },
    );
    add(
        "accepting every transfer where none can be accepted",
        Draft::of(kind::ACCEPT_ALL),
        &Context {
            claimable: Some(taken(0, 0)),
            ..a.clone()
        },
    );
    add("declining a transfer", row(kind::DECLINE, false), &a);
    add("taking a transfer back", row(kind::CANCEL, false), &a);
    for state in [api::state::ACCEPT, api::state::ASK, api::state::REJECT] {
        add(
            &format!("what happens to what is sent: {state}"),
            Draft {
                token_text: "psi".into(),
                option: state.into(),
                ..Draft::of(kind::TOKEN_STATE)
            },
            &a,
        );
    }
    add(
        "watching a token",
        Draft {
            token_text: "psi".into(),
            option: "on".into(),
            ..Draft::of(kind::WATCH)
        },
        &a,
    );
    // The issuer's.
    let none = Context {
        token: None,
        balance: None,
        ..a.clone()
    };
    add(
        "a new token",
        Draft {
            name: "gold".into(),
            option: "4".into(),
            second: "1,000,000".into(),
            ..Draft::of(kind::CREATE)
        },
        &none,
    );
    add(
        "a new token whose name is typed in capitals: kept in small letters",
        Draft {
            name: "USD-Savings".into(),
            option: "2".into(),
            second: "1000".into(),
            ..Draft::of(kind::CREATE)
        },
        &none,
    );
    add(
        "a new token whose name is not a name",
        Draft {
            name: "my gold".into(),
            option: "4".into(),
            second: "1000".into(),
            ..Draft::of(kind::CREATE)
        },
        &none,
    );
    add(
        "a new token whose name is too long to store",
        Draft {
            name: "q9q9q9q9q9q9q9q9q9".into(),
            option: "4".into(),
            second: "1000".into(),
            ..Draft::of(kind::CREATE)
        },
        &none,
    );
    add(
        "a new token with too many decimals",
        Draft {
            option: "9".into(),
            second: "1".into(),
            ..Draft::of(kind::CREATE)
        },
        &none,
    );
    add(
        "a new token of which none could exist",
        Draft {
            option: "2".into(),
            second: "0".into(),
            ..Draft::of(kind::CREATE)
        },
        &none,
    );
    add(
        "a mint",
        Draft {
            amount: "100".into(),
            token_text: "psi".into(),
            ..Draft::of(kind::MINT)
        },
        &a,
    );
    let mintable = Context {
        mintable: Some("250.0000".into()),
        ..a.clone()
    };
    add(
        "a mint of what can still be minted",
        Draft {
            amount: "250".into(),
            token_text: "psi".into(),
            ..Draft::of(kind::MINT)
        },
        &mintable,
    );
    add(
        "a mint of more than can still be minted",
        Draft {
            amount: "250.0001".into(),
            token_text: "psi".into(),
            ..Draft::of(kind::MINT)
        },
        &mintable,
    );
    add("a mint of more than could be minted when last heard of, while the wallet is not live: not refused", Draft { amount: "251".into(), token_text: "psi".into(), ..Draft::of(kind::MINT) }, &Context { basis: None, ..mintable.clone() });
    add(
        "the issuer takes from a balance and destroys it",
        Draft {
            amount: "1".into(),
            token_text: "psi".into(),
            account: "bob".into(),
            ..Draft::of(kind::TAKE)
        },
        &a,
    );
    add(
        "the issuer takes from a balance into its own",
        Draft {
            amount: "1".into(),
            token_text: "psi".into(),
            account: "bob".into(),
            option: "keep".into(),
            ..Draft::of(kind::TAKE)
        },
        &a,
    );
    add(
        "the issuer takes from what a keeper holds",
        Draft {
            amount: "1".into(),
            token_text: "psi".into(),
            from: Address::held("exchange", "bob", 16),
            ..Draft::of(kind::TAKE)
        },
        &a,
    );
    add(
        "a take that says neither destroy nor keep",
        Draft {
            amount: "1".into(),
            token_text: "psi".into(),
            account: "bob".into(),
            option: "burn".into(),
            ..Draft::of(kind::TAKE)
        },
        &a,
    );
    add(
        "a freeze that says neither on nor off",
        Draft {
            token_text: "psi".into(),
            account: "bob".into(),
            ..Draft::of(kind::FREEZE)
        },
        &a,
    );
    add(
        "freezing a balance",
        Draft {
            token_text: "psi".into(),
            account: "bob".into(),
            option: "on".into(),
            ..Draft::of(kind::FREEZE)
        },
        &a,
    );
    add(
        "unfreezing a balance",
        Draft {
            token_text: "psi".into(),
            account: "bob".into(),
            option: "off".into(),
            ..Draft::of(kind::FREEZE)
        },
        &a,
    );
    add(
        "giving up recalling",
        Draft {
            token_text: "psi".into(),
            option: api::flag::UNRECALLABLE.into(),
            second: "on".into(),
            ..Draft::of(kind::FLAG)
        },
        &a,
    );
    add(
        "giving up freezing",
        Draft {
            token_text: "psi".into(),
            option: api::flag::UNFREEZABLE.into(),
            second: "on".into(),
            ..Draft::of(kind::FLAG)
        },
        &a,
    );
    add(
        "choosing who may hold the token",
        Draft {
            token_text: "psi".into(),
            option: api::flag::APPROVES_HOLDERS.into(),
            second: "on".into(),
            ..Draft::of(kind::FLAG)
        },
        &a,
    );
    add(
        "opening the token to all, for good",
        Draft {
            token_text: "psi".into(),
            option: api::flag::OPEN_TO_ALL.into(),
            second: "on".into(),
            ..Draft::of(kind::FLAG)
        },
        &a,
    );
    add(
        "an icon",
        Draft {
            token_text: "psi".into(),
            second: "/tmp/icon.png".into(),
            ..Draft::of(kind::ICON)
        },
        &a,
    );
    add(
        "an icon that is not an image",
        Draft {
            token_text: "psi".into(),
            second: "notes.txt".into(),
            ..Draft::of(kind::ICON)
        },
        &a,
    );
    for kind_ in [kind::REMOVE_ICON, kind::ACCEPT_TOKEN] {
        add(
            &format!("{kind_} of a token"),
            Draft {
                token_text: "psi".into(),
                ..Draft::of(kind_)
            },
            &a,
        );
    }
    add(
        "what the user offers as a keeper",
        Draft {
            token_text: "psi".into(),
            type_text: "16".into(),
            option: "24".into(),
            ..Draft::of(kind::OFFER)
        },
        &a,
    );
    // Standing permissions: the existing API, as a form like any other.
    let allow = |days: &str| Draft {
        account: "shop".into(),
        token_text: "psi".into(),
        each: "5".into(),
        total: "50".into(),
        days: days.into(),
        ..Draft::of(kind::ALLOW)
    };
    add("letting an app take payments", allow("30"), &a);
    add(
        "letting an app take payments over too many days",
        allow("367"),
        &a,
    );
    add(
        "taking a permission back",
        Draft {
            account: "shop".into(),
            token_text: "psi".into(),
            ..Draft::of(kind::REVOKE)
        },
        &a,
    );
    add(
        "taking back a permission given on a payment request",
        Draft {
            account: "shop".into(),
            token_text: "psi".into(),
            to: Address::held("exchange", "alice", 16),
            ..Draft::of(kind::REVOKE_PAYMENT)
        },
        &a,
    );
    // WHAT ANOTHER APP'S LINK ASKS FOR: the draft `link` answers, whose
    // members are fixed. A view shows what is asked and the two buttons
    // (`action`, `decline`); none of it is typed over.
    let asked = |route: &str, query: &str| {
        let linked = show::link(route, query, ROOT);
        assert!(
            linked.problem.is_empty() && linked.draft.fixed.is_some(),
            "{route}?{query}"
        );
        linked.draft
    };
    add(
        "an invoice",
        asked("/invoice", "to=storeapp&token=1&amount=12.50&memo=order+17"),
        &a,
    );
    add(
        "an invoice that asks the user to pay themselves",
        asked("/invoice", "to=alice&token=1&amount=1"),
        &a,
    );
    add(
        "an invoice for an amount with more places than the token has",
        asked("/invoice", "to=storeapp&token=1&amount=1.23456"),
        &a,
    );
    add(
        "an invoice for more than there is",
        asked("/invoice", "to=storeapp&token=1&amount=5000"),
        &a,
    );
    add(
        "an invoice for a token the user has none of",
        asked("/invoice", "to=storeapp&token=1&amount=1"),
        &empty,
    );
    add(
        "an invoice for more than was last heard of, while the wallet is not live: not refused",
        asked("/invoice", "to=storeapp&token=1&amount=5000"),
        &behind,
    );
    add(
        "an invoice for a token that does not exist",
        asked("/invoice", "to=storeapp&token=99&amount=1"),
        &none,
    );
    add(
        "a permission request",
        asked(
            "/permission-request",
            "app=storeapp&token=1&each=5.00&total=50&days=30",
        ),
        &a,
    );
    add(
        "a permission request for payments to the user's own account",
        asked(
            "/permission-request",
            "app=alice&token=1&each=5.00&total=50&days=30",
        ),
        &a,
    );
    add(
        "a permission request for less in all than for one payment",
        asked(
            "/permission-request",
            "app=storeapp&token=1&each=5.00&total=4&days=30",
        ),
        &a,
    );
    add(
        "a permission request for an amount with more places than the token has",
        asked(
            "/permission-request",
            "app=storeapp&token=1&each=0.00001&total=4&days=30",
        ),
        &a,
    );
    add(
        "a keeper's link to deposit",
        asked("/deposit", "custodian=exchange&kind=16&token=1&amount=10"),
        &Context {
            custody: terms(true, true, false, "12.5000"),
            ..a.clone()
        },
    );
    add(
        "a keeper's link to deposit, the amount left to the user",
        asked("/deposit", "custodian=exchange&kind=16&token=1"),
        &Context {
            custody: terms(true, true, false, "12.5000"),
            ..a.clone()
        },
    );
    add(
        "a keeper's link to withdraw",
        asked("/withdraw", "custodian=exchange&kind=16&token=1&amount=2.5"),
        &Context {
            custody: terms(true, true, false, "12.5000"),
            ..a.clone()
        },
    );
    // THE ACTIONS OF A ROW OF A TOKEN'S GROUPS, each as the row gives its
    // draft (tests/group_cases): what it does in a sentence, the memo or
    // the amount it asks, and its own words on the button.
    let network = Context {
        token: Some(group_cases::psi()),
        ..a.clone()
    };
    // (One case of each: a label says which action it is.)
    let mut drawn = std::collections::BTreeSet::new();
    for case in group_cases::cases() {
        let groups = case.groups();
        let rows = groups
            .yours
            .rows
            .iter()
            .chain(&groups.held_for_you.rows)
            .chain(&groups.held_by_you.rows);
        for row in rows {
            for action in row.actions.iter().chain(&row.more) {
                // (The forms of a sub-account's row and of the issuer's
                // rights have their cases above.)
                if !matches!(
                    action.draft.kind.as_str(),
                    kind::ACCEPT | kind::DECLINE | kind::CANCEL | kind::BETWEEN | kind::ORDER
                ) || case.token.id != 1
                {
                    continue;
                }
                if !drawn.insert((action.label.clone(), action.draft.option.clone())) {
                    continue;
                }
                let name = format!(
                    "a row's action: {} ({}, {})",
                    action.label, row.name, case.name
                );
                add(&name, action.draft.clone(), &network);
            }
        }
    }
    let between = |option: &str, from: Address, to: Address, amount: &str, most: &str| Draft {
        token: 1,
        from,
        to,
        amount: amount.into(),
        second: most.into(),
        option: option.into(),
        ..Draft::of(kind::BETWEEN)
    };
    let held = Address::held("exchange", "alice", 16);
    add(
        "a withdrawal from a row, of more than the row held",
        between(
            api::between::WITHDRAW,
            held.clone(),
            Address::own("alice"),
            "20",
            "12.5000",
        ),
        &a,
    );
    add(
        "a withdrawal from a row, in part",
        between(
            api::between::WITHDRAW,
            held.clone(),
            Address::own("alice"),
            "2.5",
            "12.5000",
        ),
        &a,
    );
    add(
        "a deposit into a row, of more than there is",
        between(
            api::between::DEPOSIT,
            Address::own("alice"),
            held.clone(),
            "5000",
            "",
        ),
        &a,
    );
    add(
        "adding fuel",
        between(
            api::between::FUEL,
            Address::own("alice"),
            Address::held("vserver", "alice", tokens_client_plugin::logic::FUEL_KIND),
            "5",
            "",
        ),
        &a,
    );
    add(
        "a movement between two addresses that are not a row's",
        between(
            api::between::WITHDRAW,
            Address::own("bob"),
            Address::own("alice"),
            "1",
            "",
        ),
        &a,
    );
    add(
        "a standing order asked for outside a row",
        Draft {
            token: 1,
            ..Draft::of(kind::ORDER)
        },
        &a,
    );
    add("a form that does not exist", Draft::of("teleport"), &a);
    forms
}

/// What every view shows of one token's balances in three groups: each
/// group's heading, role and total (or the line that stands for an empty
/// one), each row's other account, name, figure, note, sentences and
/// actions. `says_when_open`, by a row's key: what a view shows of the
/// row once it is opened (a page) or selected (a terminal): its memo
/// whole, its terms as marks, and what is a step away.
fn groups() -> Vec<Value> {
    group_cases::cases()
        .iter()
        .map(|case| {
            let g = case.groups();
            let mut says = vec![g.title.clone()];
            let mut open = serde_json::Map::new();
            let opened = |row: &api::GroupRow| {
                let mut texts = texts(&[&row.memo]);
                texts.extend(row.marks.iter().map(|m| m.text.clone()));
                texts.extend(row.more.iter().map(|a| a.label.clone()));
                json!(texts)
            };
            for group in [&g.yours, &g.held_for_you, &g.held_by_you] {
                says.extend(texts(&[&group.heading, &group.role, &group.total, &group.total_note, &group.empty]));
                if !group.rows.is_empty() {
                    says.extend(texts(&[&group.party_heading, &group.name_heading, &group.amount_heading]));
                }
                for row in &group.rows {
                    says.extend(texts(&[&row.party, &row.name, &row.figure, &row.note]));
                    says.extend(row.detail.iter().cloned());
                    says.extend(row.actions.iter().map(|a| a.label.clone()));
                    open.insert(row.key.clone(), opened(row));
                }
            }
            // The user's own balance is always there: its figure, what is
            // said of it, and (opened) its marks.
            says.extend(texts(&[&g.balance.figure, &g.balance.note, &g.to_claim, &g.more]));
            says.extend(g.notes.iter().cloned());
            open.insert(g.balance.key.clone(), opened(&g.balance));
            json!({ "name": case.name, "me": group_cases::ME, "groups": record(&g), "says": says, "says_when_open": open })
        })
        .collect()
}

/// What every view shows of a token in the list of tokens: its name and
/// its three figures, each under its label; what waits to be claimed.
fn figures() -> Vec<Value> {
    group_cases::cases()
        .iter()
        .filter(|case| case.kept.is_none())
        .map(|case| {
            let f = case.figures();
            let mut says = vec![f.token_name.clone()];
            for figure in &f.figures {
                says.extend([figure.label.clone(), figure.figure.clone()]);
            }
            says.extend(texts(&[&f.to_claim, &f.status]));
            json!({ "name": case.name, "me": group_cases::ME, "row": record(&f), "says": says })
        })
        .collect()
}

/// What the PAGE shows of the same tokens in the person's own list
/// (gofractally/psibase#2848): the token's name, a figure only for what
/// is not zero (`says_not`: the labels it leaves out), what waits to be
/// claimed; and, last, a token the person gave a name of their own, whose
/// unique name stays beside it.
fn listed() -> Vec<Value> {
    let of = |name: &str, f: api::TokenFigures, own: &OwnList| {
        let list = own_list::arrange(vec![f.clone()], false, own).expect("a list");
        let token = &list.groups[0].tokens[0];
        let mut says = texts(&[&token.own_name, &token.token_name]);
        for figure in &token.figures {
            says.extend([figure.label.clone(), figure.figure.clone()]);
        }
        says.extend(texts(&[&token.to_claim, &token.status]));
        let left_out: Vec<String> = f
            .figures
            .iter()
            .filter(|figure| !token.figures.iter().any(|kept| kept.id == figure.id))
            .map(|figure| figure.label.clone())
            .collect();
        json!({ "name": name, "me": group_cases::ME, "list": record(&list), "says": says, "says_not": left_out })
    };
    let cases = group_cases::cases();
    let mut out: Vec<Value> = cases
        .iter()
        .filter(|case| case.kept.is_none())
        .map(|case| of(case.name, case.figures(), &OwnList::default()))
        .collect();
    let named = cases
        .iter()
        .find(|case| case.kept.is_none())
        .expect("a case")
        .figures();
    let own = OwnList {
        names: vec![OwnName {
            token: named.token.id,
            name: "Rainy day".into(),
        }],
        ..OwnList::default()
    };
    out.push(of(
        "a name of the person's own: the token's unique name stays beside it",
        named,
        &own,
    ));
    out
}

const ROOT: &str = "psibase.localhost:8080";

/// The addresses of the page's tests: (route, query), read with [`ROOT`].
fn links() -> Vec<Value> {
    let back = |address: &str| show::percent_encode(address);
    let mut cases: Vec<(String, String)> = vec![
        (
            "/send".into(),
            "to=alice&token=3&amount=1.50&memo=lunch+%26+coffee".into(),
        ),
        ("/send".into(), "amount=.1".into()),
        ("/send".into(), "amount=.0500".into()),
        ("/send".into(), "amount=1.".into()),
        ("/send".into(), "amount=1..2".into()),
        (
            "/send".into(),
            format!(
                "to=Not+An+Account&token=-1&amount=lots&memo={}",
                "x".repeat(81)
            ),
        ),
        ("/send".into(), "token=0".into()),
        ("/send".into(), "token=psi".into()),
        ("/send".into(), "token=ab".into()),
        ("/send".into(), "token=cf3".into()),
        (
            "/invoice".into(),
            "to=storeapp&token=3&amount=12.50&memo=order+17".into(),
        ),
        ("/invoice".into(), "to=storeapp&token=psi&amount=1".into()),
        ("/invoice".into(), "token=3&amount=1".into()),
        (
            "/invoice".into(),
            "to=NOT+AN+ACCOUNT&token=3&amount=1".into(),
        ),
        ("/invoice".into(), "to=storeapp&amount=1".into()),
        ("/invoice".into(), "to=storeapp&token=3".into()),
        ("/invoice".into(), "to=storeapp&token=3&amount=0.00".into()),
        ("/invoice".into(), "to=storeapp&token=3&amount=-5".into()),
        (
            "/deposit".into(),
            "custodian=exchange&kind=16&token=3&amount=12.50".into(),
        ),
        (
            "/withdraw".into(),
            "custodian=exchange&kind=255&token=psi".into(),
        ),
        (
            "/deposit".into(),
            "custodian=exchange&kind=16&token=3&amount=1e9".into(),
        ),
        (
            "/deposit".into(),
            "custodian=exchange&kind=16&token=3&memo=hello&tag=161&beneficiary=mallory&to=mallory"
                .into(),
        ),
        ("/deposit".into(), "kind=16&token=3".into()),
        (
            "/deposit".into(),
            "custodian=NOT+AN+ACCOUNT&kind=16&token=3".into(),
        ),
        ("/deposit".into(), "custodian=exchange&kind=16".into()),
        (
            "/permission-request".into(),
            "app=storeapp&token=3&each=5.00&total=50&days=30&user=alice".into(),
        ),
        (
            "/permission-request".into(),
            "app=storeapp&token=psi&each=1&total=2&days=1".into(),
        ),
        (
            "/permission-request".into(),
            "token=3&each=5.00&total=50&days=30".into(),
        ),
        (
            "/permission-request".into(),
            "app=Store+App&token=3&each=5.00&total=50&days=30".into(),
        ),
        (
            "/permission-request".into(),
            "app=storeapp&each=5.00&total=50&days=30".into(),
        ),
        (
            "/permission-request".into(),
            "app=storeapp&token=3&total=50&days=30".into(),
        ),
        (
            "/permission-request".into(),
            "app=storeapp&token=3&each=5.00&days=30".into(),
        ),
        (
            "/permission-request".into(),
            "app=storeapp&token=3&each=5.00&total=50&days=366".into(),
        ),
        (
            "/permission-request".into(),
            "app=storeapp&token=3&each=5.00&total=50&days=30&user=NOT+ONE".into(),
        ),
        // Every page of the wallet's (ui/src/router.tsx) is an address it
        // reads; one that is no page's is not.
        ("/".into(), String::new()),
        ("/receive".into(), String::new()),
        ("/request".into(), String::new()),
        ("/history".into(), String::new()),
        ("/settings".into(), String::new()),
        ("/issuer".into(), String::new()),
        ("/token/3".into(), String::new()),
        ("/token/3/exchange/16".into(), String::new()),
        ("/token".into(), "token=psi".into()),
        ("/token".into(), "token=mybank.usd-savings".into()),
        ("/token".into(), "token=a--b".into()),
        ("/token/mybank.usd-savings".into(), String::new()),
        ("/send".into(), "to=bob&token=alice.%233".into()),
        ("/send".into(), "to=bob&token=a--b".into()),
        ("/nowhere".into(), String::new()),
    ];
    for kind_ in [
        "", "x", "016", "256", "1000", "-1", "16.0", "0", "1", "2", "15",
    ] {
        cases.push((
            "/deposit".into(),
            format!("custodian=exchange&kind={kind_}&token=3"),
        ));
    }
    for total in ["0", "0.00", "-5", "lots", "1e9"] {
        cases.push((
            "/permission-request".into(),
            format!("app=storeapp&token=3&each=5.00&total={total}&days=30"),
        ));
    }
    for days in ["", "0", "367", "1000", "30.5", "-1", "many"] {
        cases.push((
            "/permission-request".into(),
            format!("app=storeapp&token=3&each=5.00&total=50&days={days}"),
        ));
    }
    // The way back: only to the site of the account that is paid.
    for address in [
        format!("https://storeapp.{ROOT}/thanks?order=17"),
        format!("https://otherapp.{ROOT}/thanks"),
        format!("https://storeapp.{ROOT}.evil.example/thanks"),
        format!("https://evil.example/?x=storeapp.{ROOT}"),
        format!("http://storeapp.{ROOT}/thanks"),
        format!("https://{ROOT}/thanks"),
        format!("https://storeapp.{ROOT}@evil.example/thanks"),
        format!("https://evil.example\\@storeapp.{ROOT}/thanks"),
        "javascript:alert(1)".to_string(),
        "/thanks".to_string(),
        "not an address".to_string(),
    ] {
        cases.push((
            "/invoice".into(),
            format!("to=storeapp&token=3&amount=1&return={}", back(&address)),
        ));
    }
    cases.push((
        "/deposit".into(),
        format!(
            "custodian=exchange&kind=16&token=3&return={}",
            back(&format!("https://exchange.{ROOT}/market/7"))
        ),
    ));
    cases.push((
        "/deposit".into(),
        format!(
            "custodian=exchange&kind=16&token=3&return={}",
            back(&format!("https://otherapp.{ROOT}/market/7"))
        ),
    ));
    cases.push((
        "/permission-request".into(),
        format!(
            "app=storeapp&token=3&each=5.00&total=50&days=30&return={}",
            back(&format!("https://storeapp.{ROOT}/account"))
        ),
    ));
    cases
        .into_iter()
        .map(|(route, query)| {
            let linked = show::link(&route, &query, ROOT);
            // What a view shows of an address that is not what it claims
            // to be; and where the user is afterwards (a way back that is
            // not followed is said as such, WITHOUT its address).
            let says = texts(&[&linked.problem, &linked.back_note]);
            json!({ "route": route, "query": query, "root": ROOT, "linked": record(&linked), "says": says })
        })
        .collect()
}

fn said() -> Vec<Value> {
    let mut said = Vec::new();
    let mut say = |what: &str, of: Value, record_: Value, says: Vec<String>| {
        said.push(json!({ "what": what, "of": of, "record": record_, "says": says }))
    };
    for (status, reason, head, block, heard, now) in [
        (api::sync::STARTING, "", 0u32, 0u32, 0u64, 36_001_000u64),
        (api::sync::LIVE, "", 120, 120, 36_001_000, 36_002_000),
        (api::sync::LIVE, "", 120, 120, 36_001_000, 36_009_000),
        (
            api::sync::STALE,
            "the connection was lost",
            120,
            118,
            36_001_000,
            36_002_000,
        ),
        (
            api::sync::ANSWERED,
            "the node is at its limit of subscribers",
            120,
            120,
            36_001_000,
            36_002_000,
        ),
        (
            api::sync::FAILED,
            "the query is not one of the service's",
            0,
            0,
            0,
            36_002_000,
        ),
    ] {
        let l = show::liveness(status, reason, head, block, heard, now);
        say(
            "liveness",
            json!({ "status": status, "reason": reason, "head": head, "block": block, "heard_ms": heard, "now_ms": now }),
            record(&l),
            vec![l.label.clone()],
        );
    }
    let live = show::liveness(api::sync::LIVE, "", 120, 120, 36_001_000, 36_002_000);
    let newest = || show::Newest {
        creditor: "bob",
        amount: "1250.0000",
        token: 1,
        token_name: "psi",
        memo: "for the bike, @carol says hi",
    };
    for (name, home) in [
        (
            "nobody signed in",
            show::home("", 0, false, 0, false, None, live.clone()),
        ),
        (
            "no tokens yet",
            show::home("alice", 0, false, 0, false, None, live.clone()),
        ),
        (
            "one token",
            show::home("alice", 1, false, 0, false, None, live.clone()),
        ),
        (
            "three tokens, one transfer waiting",
            show::home("alice", 3, false, 1, false, Some(newest()), live.clone()),
        ),
        (
            "more than the plugin holds",
            show::home("alice", 100, true, 100, true, Some(newest()), live.clone()),
        ),
        (
            "two waiting",
            show::home("alice", 2, false, 2, false, Some(newest()), live.clone()),
        ),
    ] {
        let says = texts(&[
            &home.title,
            &home.waiting,
            &home.banner,
            &home.banner_memo,
            &home.banner_hint,
            &home.empty,
            &home.liveness.label,
        ]);
        say("home", json!(name), record(&home), says);
    }
    for (done, block) in [
        ("Sent 5.0000 psi to @bob", Some(12)),
        (
            "It is in your balance, 12.5000 psi from @exchange",
            Some(40),
        ),
        (
            "Token created with 4 decimals, at most 1,000,000.0000",
            None,
        ),
    ] {
        let text = show::receipt_text(done, block);
        let receipt = api::Receipt {
            request: 1,
            transaction: "ab".repeat(32),
            block,
            text: Some(text.clone()),
            names: Some(vec![]),
        };
        say(
            "receipt",
            json!({ "done": done, "block": block }),
            record(&receipt),
            vec![text],
        );
    }
    // A command the host gave up hearing of: a FAILURE of the kind
    // `unknown-outcome` whose sentence is the plugin's (never a receipt).
    // Its ending is the verb's: a send's own, every other's "trying again".
    for (done, send) in [
        ("Sent 5.0000 psi to @bob", true),
        ("Accepted 1.0000 psi from @carol", false),
    ] {
        let text = show::not_known_text(done, send);
        say(
            "not-known",
            json!({ "done": done, "send": send }),
            json!({ "kind": psibase_client_plugin::kind::UNKNOWN_OUTCOME, "error": text }),
            vec![text.clone()],
        );
    }
    said
}

fn cases() -> Value {
    json!({
        "about": "Made by client-plugin/tests/view_cases.rs from the plugin's own functions; never edited by hand. Every view draws every case of `groups`, `figures`, `rows`, `waiting`, `activity`, `forms`, `links` and `said` and must show every text of its `says`. `groups` is one token's balances in three groups (the user's own, held for the user, held by the user for others) and `figures` the same token's row in the list of tokens: the layout of gofractally/psibase#2404; a case of `groups` also has `says_when_open`, by a row's key: what a view shows of that row once it is opened or selected. Of `rows` (what `accounts` answers) a view draws the user's sub-accounts, which is the one list it still makes of them: a balance and what a keeper holds are rows of a token's groups now. `says_among_tokens` (the token's name) is required only where rows of several tokens are listed together; a screen of one token shows the figure alone. `not_held_yet` lists texts the plugin answers whose words are still to be chosen: no view is held to them yet. `typed` is the table of amounts as typed (what `amount_typed` answers): each of its refusals is also said by a form. `listed` is the same tokens in the person's own list as the page draws it (gofractally/psibase#2848; what `tokenList` answers): a figure only for what is not zero, and `says_not` the labels of the figures left out, which the page must not show; the terminal view still lists the three figures (`figures`) and is not held to `listed` yet.",
        "rows": rows(),
        "waiting": waiting(),
        "activity": activity(),
        "forms": forms(),
        "links": links(),
        "said": said(),
        "typed": typed(),
        "groups": groups(),
        "figures": figures(),
        "listed": listed(),
    })
}

/// A ROW OF `accounts` IS FUEL BY WHAT ITS NETWORK NAMES, AND BY NOTHING
/// WRITTEN IN THE WALLET: the same address is "fuel" where its keeper is
/// the account the network names as billing, and "account type 31" where
/// the network names another account, or none. The fault this catches:
/// an account written into the wallet again (the base's `vserver`),
/// which would word the first three of these the other way round.
#[test]
fn an_account_row_is_fuel_only_where_its_keeper_is_the_account_the_network_names() {
    let kind = tokens_client_plugin::logic::FUEL_KIND;
    for (keeper, bills, fuel) in [
        ("fuel", "fuel", true),
        ("vserver", "fuel", false),
        ("fuel", "vserver", false),
        ("vserver", "vserver", true),
        ("vserver", "", false),
        ("fuel", "", false),
    ] {
        let row = show::account_row(AccountFacts {
            bills,
            ..account(Address::held(keeper, "alice", kind), &psi(), "0.3000")
        });
        let expected = match fuel {
            true => (
                "fuel".to_string(),
                format!("It pays for this account's transactions. Only @{keeper} moves it."),
            ),
            false => (
                format!("account type {kind}"),
                format!("It is yours, but only @{keeper} can move it."),
            ),
        };
        assert_eq!(
            (row.shown.detail, row.shown.status, row.group),
            (expected.0, expected.1, format!("Kept by @{keeper}")),
            "what {keeper} holds, on a network that names {bills:?}"
        );
    }
}

#[test]
fn the_cases_every_view_is_held_to_are_what_the_plugin_answers() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/view-cases.json");
    let made = serde_json::to_string_pretty(&cases()).unwrap() + "\n";
    if std::env::var("TOKENS_WRITE_VIEW_CASES").is_ok() {
        std::fs::write(path, &made).unwrap();
    }
    let kept = std::fs::read_to_string(path).unwrap_or_default();
    assert!(kept == made, "tests/view-cases.json is not what the plugin answers now: run this test with TOKENS_WRITE_VIEW_CASES=1 and read the difference");
    // Enough of them: every list, every kind of form, every state of the liveness.
    let cases = cases();
    let count = |list: &str| cases[list].as_array().unwrap().len();
    assert!(count("groups") >= 16 && count("figures") >= 14 && count("listed") >= 15);
    assert!(
        count("rows") >= 11
            && count("waiting") >= 4
            && count("activity") >= 50
            && count("forms") >= 80
            && count("links") >= 60
            && count("said") >= 15
            && count("typed") >= 36
    );
    // Every kind of form has a case.
    for kind_ in ticket::KINDS {
        assert!(
            cases["forms"]
                .as_array()
                .unwrap()
                .iter()
                .any(|f| f["form"]["kind"] == kind_),
            "no case of the form {kind_}"
        );
    }
}

/// A TAG IS A NUMBER, AND A WORD TYPED AS ONE IS REFUSED: a tag is shown
/// as a name only at one of the user's own sub-accounts
/// (`api::tag_name`), so a word typed anywhere else is not turned into
/// the number it is the code of: the form refuses it in one plain
/// sentence, and nothing is sent. The user's own sub-account is still
/// typed by its name.
#[test]
fn a_form_refuses_a_word_typed_as_a_tag_but_at_the_users_own_sub_account() {
    let a = alice();
    let withdraw = |from: &str, kind_: &str, tag: &str| {
        ticket::form(
            &Draft {
                amount: "1".into(),
                token_text: "psi".into(),
                account: from.into(),
                type_text: kind_.into(),
                tag: tag.into(),
                ..Draft::of(kind::WITHDRAW)
            },
            &Context {
                custody: terms(true, true, false, "12.5000"),
                ..a.clone()
            },
        )
    };
    const NOTE: &str = "From: the account that keeps it for you. It comes back into your balance.";
    const REFUSED: &str =
        "A tag here is a number. A word is only the name of one of your own sub-accounts.";
    assert_eq!(api::TAG_IS_NOT_A_WORD, REFUSED);
    let field = |form: &api::Form| {
        form.fields
            .iter()
            .find(|f| f.name == "tag")
            .cloned()
            .unwrap()
    };
    // At a keeper that is not the user: refused, in capitals too, and
    // whatever the word's shape. The form cannot be sent (`place` sends
    // nothing of a form that `refusal` refuses), and no number is said
    // for the word anywhere on it.
    for word in ["demo", " Demo ", "DEMO", "two words", "0xff"] {
        let form = withdraw("exchange", "20", word);
        assert_eq!(field(&form).problem, REFUSED, "{word}");
        assert_eq!(
            ticket::refusal(&form),
            Some(format!("Tag: {REFUSED}")),
            "{word}"
        );
        assert_eq!(form.note, NOTE, "{word}");
        let all = format!("{form:?}");
        assert!(!all.contains("8422771"), "{word}: {all}");
    }
    // So is a word at the user's own address of a type that is no
    // sub-account's, and at somebody else's address of a sub-account's type.
    let kept = api::sub_account::KEPT.to_string();
    assert_eq!(field(&withdraw(&a.user, "20", "demo")).problem, REFUSED);
    assert_eq!(field(&withdraw("exchange", &kept, "demo")).problem, REFUSED);
    // A number, or nothing, passes; the empty field says what a tag is.
    for number in ["8", "8422771", "18446744073709551615", ""] {
        let form = withdraw("exchange", "20", number);
        assert_eq!(field(&form).problem, "", "{number}");
        assert_eq!(field(&form).placeholder, "a number");
        assert_eq!(ticket::refusal(&form), None, "{number}");
        assert_eq!(form.note, NOTE);
    }
    // Digits that are no tag's number: their own sentence.
    assert_eq!(
        field(&withdraw("exchange", "20", "007")).problem,
        ticket::NOT_A_TAGS_NUMBER
    );
    // THE USER'S OWN SUB-ACCOUNT IS TYPED BY ITS NAME (the keeper is the
    // user, the type a sub-account's), in capitals too: the tag's field
    // takes the word, and it is the tag the sub-account's row shows as
    // that name. (This form still refuses the user's own account as a
    // keeper, in the account's field: a sub-account is moved by its own
    // forms, which take its name.)
    for kind_ in [api::sub_account::KEPT, api::sub_account::PASSING] {
        for word in ["demo", " Demo "] {
            let own = withdraw(&a.user, &kind_.to_string(), word);
            assert_eq!(field(&own).problem, "", "{word}");
            let tag = api::typed_tag(&own.draft.tag, kind_, true).unwrap();
            assert_eq!(api::tag_text(tag, kind_, true), "demo");
        }
        // What is no name there is refused as neither.
        let bad = withdraw(&a.user, &kind_.to_string(), "two words");
        assert_eq!(field(&bad).problem, ticket::NOT_A_TAG);
    }
}

// ------------------------------ an account whose name does not fit its number
//
// gofractally/psibase#2718 item 9. An account is a NUMBER. A name that does
// not fit the number is hashed: the number's own text is `#` and 13
// characters, and is never the name. A form's `Context::user` is the NAME
// the host signed the account in with; an address a row hands a form holds
// its accounts as the text of their NUMBERS. Whose an address is, is
// therefore said by comparing numbers (`api::same_account`).

/// The names of issue 2718's rule: one that is hashed, one that reads back.
const HASHED: &str = "tkbznonku";
const READABLE: &str = "tkaghnhqw";
/// Another account whose name is hashed.
const OTHER_HASHED: &str = "mhcfhrdpw";

/// An account as a row's address holds it: the text of its number.
fn written(name: &str) -> String {
    psibase::AccountNumber::from_exact(name)
        .unwrap()
        .to_string()
}

fn the_names_are_what_the_tests_take_them_for() {
    for name in [HASHED, OTHER_HASHED] {
        assert!(
            written(name).starts_with('#') && written(name) != name,
            "{name} is written {}",
            written(name)
        );
    }
    assert_eq!(written(READABLE), READABLE);
}

/// The form of a movement between two rows, for `user` signed in.
fn moved(user: &str, from: Address, to: Address) -> api::Form {
    ticket::form(
        &Draft {
            token: 1,
            amount: "1".into(),
            from,
            to,
            ..Draft::of(kind::MOVE)
        },
        &Context {
            user: user.into(),
            ..alice()
        },
    )
}

/// `owner`'s sub-account "demo", as a row's address holds it.
fn demo_of(owner: &str) -> Address {
    Address {
        kind: api::sub_account::KEPT,
        tag: api::typed_tag("demo", api::sub_account::KEPT, true).unwrap(),
        ..Address::own(written(owner))
    }
}

/// THE FAULT THIS CATCHES (the form of a movement between rows, "both
/// accounts must be yours"): each address's beneficiary, the text of its
/// number, compared with the NAME signed in with. A user whose name is
/// hashed could move nothing between its own accounts from their rows: the
/// form refused with "Both accounts must be yours: to pay somebody, send."
#[test]
fn a_movement_between_a_users_own_rows_is_taken_whether_or_not_its_name_is_hashed() {
    the_names_are_what_the_tests_take_them_for();
    for user in [READABLE, HASHED] {
        let own = Address::own(written(user));
        for (from, to) in [(demo_of(user), own.clone()), (own.clone(), demo_of(user))] {
            let form = moved(user, from, to);
            assert_eq!(form.problem, "", "{user}, written {}", written(user));
        }
        // Somebody else's account at either end is still refused, hashed or not.
        for other in [OTHER_HASHED, "bob"] {
            for (from, to) in [
                (Address::own(written(other)), own.clone()),
                (demo_of(user), Address::own(written(other))),
            ] {
                assert_eq!(
                    moved(user, from, to).problem,
                    "Both accounts must be yours: to pay somebody, send.",
                    "{user} and {other}"
                );
            }
        }
    }
}

/// THE FAULT THIS CATCHES (the same form's sentence): an address's
/// trustee, the text of its number, compared with the NAME signed in with.
/// A user whose name is hashed read its own sub-account as somebody
/// else's keeping: "From what @#lahl5g6q6hxia keeps for you to your
/// balance."
#[test]
fn a_users_own_sub_account_is_called_its_own_whether_or_not_its_name_is_hashed() {
    the_names_are_what_the_tests_take_them_for();
    for user in [READABLE, HASHED] {
        let own = Address::own(written(user));
        assert_eq!(
            moved(user, demo_of(user), own.clone()).note,
            "From your account \"demo\" to your balance.",
            "{user}, written {}",
            written(user)
        );
        assert_eq!(
            moved(user, own.clone(), demo_of(user)).note,
            "From your balance to your account \"demo\".",
            "{user}, written {}",
            written(user)
        );
        // What another account keeps for the user is said so.
        let kept = Address {
            trustee: "exchange".into(),
            beneficiary: written(user),
            kind: 16,
            ..Address::default()
        };
        assert!(
            moved(user, kept, own).note.contains("keeps for you"),
            "{user}"
        );
    }
}
