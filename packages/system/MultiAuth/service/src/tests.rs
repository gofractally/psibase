//! `auth-multi` on a tester chain. Each test names the fault of the
//! implementation it is there to catch.

#![allow(non_snake_case)]

mod billing;
mod demo;
mod queries;
mod story;

use crate::events::Event;
use crate::tables::{Closed, ClosedTable, Member, Proposal, ProposalTable, Record, RecordTable};
use crate::{Wrapper, APPROVE, DEFAULT_LIFETIME, PROPOSE, VIEW};
use crate::{EXECUTED, EXPIRED, MAX_CLOSED, MAX_OPEN, MIN_LIFETIME, REJECTED, WITHDRAWN};
use p256::ecdsa::{signature::hazmat::PrehashSigner, Signature, SigningKey};
use p256::pkcs8::EncodePublicKey;
use psibase::services::{accounts, auth_delegate, auth_sig, nft, transact};
use psibase::*;

pub const ALICE: AccountNumber = account!("alice");
pub const BOB: AccountNumber = account!("bob");
pub const CAROL: AccountNumber = account!("carol");
pub const DAVE: AccountNumber = account!("dave");
pub const ERIN: AccountNumber = account!("erin");
pub const BOARD: AccountNumber = account!("board");
/// An account on auth-any that only asks.
pub const ASKER: AccountNumber = account!("asker");
pub const DEFINER: AccountNumber = account!("t-definer");

// Public, deterministic test keys; never keys of anything real.
pub fn key(n: u8) -> SigningKey {
    SigningKey::from_bytes((&[n; 32]).into()).unwrap()
}

pub fn public(key: &SigningKey) -> Vec<u8> {
    key.verifying_key()
        .to_public_key_der()
        .unwrap()
        .as_bytes()
        .to_vec()
}

pub fn claim(key: &SigningKey) -> Claim {
    Claim {
        service: psibase::verifier_for(&public(key)).unwrap(),
        rawData: public(key).into(),
    }
}

pub fn sign(key: &SigningKey, digest: &[u8]) -> Vec<u8> {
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
pub fn push(chain: &Chain, actions: Vec<Action>, keys: &[&SigningKey]) -> TransactionTrace {
    // (A new block: the same actions pushed again are another transaction.)
    chain.start_block();
    let mut tx = Transaction {
        tapos: Default::default(),
        actions,
        claims: keys.iter().map(|k| claim(k)).collect(),
    };
    chain.fill_tapos(&mut tx, 2);
    let bytes = psio::to_pssz(&tx);
    let digest = psibase::sha256(&bytes);
    let proofs = keys.iter().map(|k| sign(k, &digest[..]).into()).collect();
    chain.push(&SignedTransaction {
        transaction: psio::pssz::Nested::unchecked(bytes),
        proofs,
        subjectiveData: None,
    })
}

#[track_caller]
pub fn ok(trace: TransactionTrace) {
    trace.ok().unwrap();
}

/// The transaction failed, and the chain said `text`.
#[track_caller]
pub fn refused(trace: TransactionTrace, text: &str) {
    trace.match_error(text).unwrap();
}

/// How many times an auth service was asked in a transaction.
pub fn asked(trace: &TransactionTrace) -> usize {
    fn walk(trace: &ActionTrace) -> usize {
        let here = (trace.action.method == MethodNumber::from("checkAuthSys")) as usize;
        here + trace
            .inner_traces
            .iter()
            .map(|inner| match &inner.inner {
                InnerTraceEnum::ActionTrace(trace) => walk(trace),
                _ => 0,
            })
            .sum::<usize>()
    }
    trace.action_traces.iter().map(walk).sum()
}

/// The senders of every call of `service::method` in a transaction.
pub fn called(
    trace: &TransactionTrace,
    service: AccountNumber,
    method: &str,
) -> Vec<AccountNumber> {
    fn walk(
        trace: &ActionTrace,
        service: AccountNumber,
        method: MethodNumber,
        found: &mut Vec<AccountNumber>,
    ) {
        if trace.action.service == service && trace.action.method == method {
            found.push(trace.action.sender);
        }
        for inner in &trace.inner_traces {
            if let InnerTraceEnum::ActionTrace(trace) = &inner.inner {
                walk(trace, service, method, found);
            }
        }
    }
    let mut found = Vec::new();
    for action in &trace.action_traces {
        walk(action, service, MethodNumber::from(method), &mut found);
    }
    found
}

/// An account on `auth-any`: whoever sends as it is taken at its word.
pub fn open_account(chain: &Chain, name: AccountNumber) {
    chain.new_account(name).unwrap();
}

/// An account on `auth-sig` with one key.
pub fn keyed_account(chain: &Chain, name: AccountNumber, key: &SigningKey) {
    chain.new_account(name).unwrap();
    let spec = || auth_sig::KeySpec::of(public(key).into());
    ok(push(
        chain,
        vec![
            auth_sig::Wrapper::pack_from(name).setKeys(spec(), spec()),
            accounts::Wrapper::pack_from(name).setManager(auth_sig::SERVICE),
        ],
        &[],
    ));
}

pub fn member(account: AccountNumber, level: u8) -> Member {
    Member {
        account: Some(account),
        key: None,
        level,
        label: String::new(),
    }
}

pub fn key_member(key: &SigningKey, label: &str) -> Member {
    Member {
        account: None,
        key: Some(claim(key)),
        level: APPROVE,
        label: label.into(),
    }
}

pub fn approvers(accounts: &[AccountNumber]) -> Vec<Member> {
    accounts.iter().map(|a| member(*a, APPROVE)).collect()
}

pub fn set_record(
    account: AccountNumber,
    members: Vec<Member>,
    needed: u8,
    control: u8,
    public: bool,
) -> Action {
    Wrapper::pack_from(account).setRecord(
        account,
        members,
        needed,
        control,
        public,
        DEFAULT_LIFETIME,
    )
}

/// Puts a new account under auth-multi: its record first, then the
/// service, then its members into the registry of roles.
pub fn role_with(
    chain: &Chain,
    name: AccountNumber,
    members: Vec<Member>,
    needed: u8,
    control: u8,
    public: bool,
) {
    chain.new_account(name).unwrap();
    ok(push(
        chain,
        vec![
            set_record(name, members, needed, control, public),
            accounts::Wrapper::pack_from(name).setManager(Wrapper::SERVICE),
            // (anybody may: the asker, which is on auth-any)
            Wrapper::pack_from(ASKER).refresh(name),
        ],
        &[],
    ));
}

/// `needed` of `members`, all approvers; a change of control needs the
/// same number.
pub fn role(chain: &Chain, name: AccountNumber, members: &[AccountNumber], needed: u8) {
    role_with(chain, name, approvers(members), needed, needed, false);
}

/// The action the tests send: `sender` mints the NFT `id`. What it
/// leaves says who sent it: the NFT's issuer.
pub fn mint(sender: AccountNumber, id: u32) -> Action {
    nft::Wrapper::pack_from(sender).mint(Some(id))
}

pub fn issuer_of(chain: &Chain, id: u32) -> Option<AccountNumber> {
    nft::Wrapper::push_from(chain, ASKER)
        .getNft(id)
        .get()
        .unwrap()
        .map(|nft| nft.issuer)
}

pub fn record_of(chain: &Chain, account: AccountNumber) -> Option<Record> {
    chain.open::<_, RecordTable>().get_index_pk().get(&account)
}

pub fn stored(chain: &Chain, id: u64) -> Option<Proposal> {
    chain.open::<_, ProposalTable>().get_index_pk().get(&id)
}

pub fn closed(chain: &Chain, account: AccountNumber, id: u64) -> Option<Closed> {
    chain
        .open::<_, ClosedTable>()
        .get_index_pk()
        .get(&(account, id))
}

pub fn propose(
    chain: &Chain,
    who: AccountNumber,
    account: AccountNumber,
    actions: Vec<Action>,
) -> u64 {
    Wrapper::push_from(chain, who)
        .propose(account, actions, "because".into(), None)
        .get()
        .unwrap()
}

/// THE SEND: one unsigned transaction, one action, sent by the account.
pub fn send(chain: &Chain, account: AccountNumber, id: u64) -> TransactionTrace {
    push(
        chain,
        vec![Wrapper::pack_from(account).sendPreApproved(id)],
        &[],
    )
}

/// What an unsigned transaction of an account under this service is
/// refused with, when it is not the send of an approved proposal.
pub fn no_authority(account: AccountNumber) -> String {
    format!("Authorization for {}", account)
}

/// Alice, bob, carol, dave and erin on auth-any; board is 2 of alice,
/// bob, carol.
pub fn board_of_three(chain: &Chain) {
    for name in [ALICE, BOB, CAROL, DAVE, ERIN, ASKER] {
        open_account(chain, name);
    }
    role(chain, BOARD, &[ALICE, BOB, CAROL], 2);
}

/// Alice, bob, carol and dave on auth-sig with keys 1 to 4.
fn four_keyed(chain: &Chain) -> [SigningKey; 4] {
    let keys = [key(1), key(2), key(3), key(4)];
    for (name, key) in [ALICE, BOB, CAROL, DAVE].into_iter().zip(&keys) {
        keyed_account(chain, name, key);
    }
    open_account(chain, ASKER);
    keys
}

// ---- the direct path -----------------------------------------------------

// FAULT: the approvals needed are not enforced on a signed transaction
// (one member's key is enough), or a key of somebody who is no member is
// counted.
#[psibase::test_case(packages("MultiAuth", "TestDefiner", "AuthSig", "AuthDelegate", "Nft"))]
fn direct_needs_the_keys_of_n_distinct_approvers(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let [a, b, c, d] = four_keyed(&chain);
    role(&chain, BOARD, &[ALICE, BOB, CAROL], 2);
    let no = no_authority(BOARD);

    refused(push(&chain, vec![mint(BOARD, 501)], &[]), &no);
    // one member: N-1
    refused(push(&chain, vec![mint(BOARD, 501)], &[&a]), &no);
    // one member and a key of somebody who is not one
    refused(push(&chain, vec![mint(BOARD, 501)], &[&a, &d]), &no);
    assert_eq!(issuer_of(&chain, 501), None);
    // two members: N
    ok(push(&chain, vec![mint(BOARD, 501)], &[&a, &c]));
    assert_eq!(issuer_of(&chain, 501), Some(BOARD));
    // any two, and with a stranger's key beside them
    ok(push(&chain, vec![mint(BOARD, 502)], &[&d, &b, &c]));
    assert_eq!(issuer_of(&chain, 502), Some(BOARD));
    Ok(())
}

// FAULT: a member that is an account is asked through its MANAGER whatever
// the level of the question (gofractally/psibase#2593): the manager of a
// member that set an owner then stands behind an owner-level action of the
// shared account, which the member's owner alone may.
#[psibase::test_case(packages("MultiAuth", "TestDefiner", "AuthSig", "AuthDelegate", "Nft"))]
fn a_member_account_answers_at_the_level_asked(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let a = key(31);
    keyed_account(&chain, ALICE, &a);
    open_account(&chain, ASKER);
    let team = account!("ownerteam");
    role_with(&chain, team, vec![member(ALICE, APPROVE)], 1, 1, false);
    // alice's manager is her key; her owner refuses everything.
    ok(push(
        &chain,
        vec![accounts::Wrapper::pack_from(ALICE).setOwner(account!("auth-none"))],
        &[&a],
    ));

    // A routine action of the team: alice's manager is enough.
    ok(push(&chain, vec![mint(team, 601)], &[&a]));
    assert_eq!(issuer_of(&chain, 601), Some(team));
    // An owner-level action of the team: alice's owner is asked, and
    // refuses.
    let leave = |team| accounts::Wrapper::pack_from(team).setManager(account!("auth-any"));
    refused(push(&chain, vec![leave(team)], &[&a]), &no_authority(team));
    assert_eq!(
        accounts::Wrapper::push(&chain).getAuthOf(team).get()?,
        Wrapper::SERVICE
    );
    // A member that set no owner: its one authority stands behind it.
    let b = key(32);
    keyed_account(&chain, BOB, &b);
    let other = account!("plainteam");
    role_with(&chain, other, vec![member(BOB, APPROVE)], 1, 1, false);
    ok(push(&chain, vec![leave(other)], &[&b]));
    assert_eq!(
        accounts::Wrapper::push(&chain).getAuthOf(other).get()?,
        account!("auth-any")
    );
    Ok(())
}

// FAULT: a consent PATTERN that covers a change of control (the null
// service; the null method of accounts, transact, setcode or this service)
// is counted at `needed`, so one approver consents, through runAs's
// allowed actions, to what the record says takes `control` approvals
// (gofractally/psibase#2593).
#[psibase::test_case(packages("MultiAuth", "TestDefiner", "AuthSig", "AuthDelegate", "Nft"))]
fn a_pattern_that_covers_a_change_of_control_needs_the_control_approvals(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    for name in [ALICE, BOB, CAROL, ASKER] {
        open_account(&chain, name);
    }
    let team = account!("patterns");
    role_with(&chain, team, approvers(&[ALICE, BOB, CAROL]), 1, 3, false);
    let stands = |authorizers: &[AccountNumber], service: AccountNumber, method: &str| {
        Wrapper::push(&chain)
            .isAuthSys(
                team,
                authorizers.to_vec(),
                Some(transact::ServiceMethod {
                    service,
                    method: if method.is_empty() {
                        MethodNumber::new(0)
                    } else {
                        MethodNumber::from(method)
                    },
                }),
            )
            .get()
            .unwrap()
    };
    let any = AccountNumber::new(0);
    for (service, method) in [
        (any, ""),
        (any, "setManager"),
        (accounts::SERVICE, ""),
        (transact::SERVICE, ""),
        (account!("setcode"), ""),
        (account!("setcode"), "setCode"),
        (Wrapper::SERVICE, ""),
    ] {
        assert!(
            !stands(&[ALICE], service, method),
            "one approver stands behind {service}::{method}"
        );
        assert!(
            stands(&[ALICE, BOB, CAROL], service, method),
            "all three do not stand behind {service}::{method}"
        );
    }
    // A pattern, and an action, that change nothing of control: `needed`.
    assert!(stands(&[ALICE], nft::SERVICE, ""));
    assert!(stands(&[ALICE], nft::SERVICE, "mint"));
    Ok(())
}

// FAULT: a shared account that owns another through auth-delg is asked
// about the owned account's action with no action named, and counts it at
// `needed`: one member does to the owned account what the team's record
// says takes `control` approvals (gofractally/psibase#2593).
#[psibase::test_case(packages("MultiAuth", "TestDefiner", "AuthSig", "AuthDelegate", "Nft"))]
fn an_owned_accounts_control_action_needs_the_owning_teams_control_approvals(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let [a, b, c, _d] = four_keyed(&chain);
    let team = account!("ownsteam");
    role_with(&chain, team, approvers(&[ALICE, BOB, CAROL]), 1, 3, false);
    let app = account!("teamsapp");
    auth_delegate::Wrapper::push_from(&chain, ASKER)
        .newAccount(app, team, accounts::NewAccountMode::RequireNew)
        .get()?;
    chain.start_block();
    let manager_of_app = || {
        accounts::Wrapper::push(&chain)
            .getAuthOf(app)
            .get()
            .unwrap()
    };
    let leave = || accounts::Wrapper::pack_from(app).setManager(account!("auth-any"));
    let set_code =
        || psibase::services::setcode::Wrapper::pack_from(app).setCode(app, 0, 0, Vec::new());
    // Who owns the app is kept by auth-delg, the app's manager, and an
    // action an account sends to its manager is its owner's: owner-level
    // FOR THE APP, though it is no control action of the team's own.
    // (Fourth read of gofractally/psibase#2613, finding 1: with this
    // action the loop below, and the line after it, fail at c08a564fdc.)
    let rehome = || auth_delegate::Wrapper::pack_from(app).setOwner(ALICE);
    let owner_of_app = || {
        auth_delegate::Wrapper::push(&chain)
            .getOwner(app)
            .get()
            .unwrap()
    };

    // Sent as the owned account, with one member's key: refused.
    refused(push(&chain, vec![leave()], &[&a]), &no_authority(app));
    refused(push(&chain, vec![set_code()], &[&a]), &no_authority(app));
    // Run as the owned account by one member (alice's own runAs is her
    // owner key's to send, and it is): the team does not stand behind it.
    for action in [leave(), set_code(), rehome()] {
        refused(
            push(
                &chain,
                vec![transact::Wrapper::pack_from(ALICE).runAs(action, Vec::new())],
                &[&a],
            ),
            "runAs: caller is not authorized",
        );
    }
    // The same action sent as the owned account, with one member's key.
    refused(push(&chain, vec![rehome()], &[&a]), &no_authority(app));
    assert_eq!(manager_of_app(), auth_delegate::SERVICE);
    assert_eq!(owner_of_app(), Some(team));
    // A routine action of the owned account is one member's to run.
    ok(push(
        &chain,
        vec![transact::Wrapper::pack_from(ALICE).runAs(mint(app, 701), Vec::new())],
        &[&a],
    ));
    assert_eq!(issuer_of(&chain, 701), Some(app));
    // With the control approvals, sent as the owned account: done.
    ok(push(&chain, vec![leave()], &[&a, &b, &c]));
    assert_eq!(manager_of_app(), account!("auth-any"));
    Ok(())
}

// FAULT: where this service is an account's owner beside another manager,
// an action the account sends to that manager, which the transaction
// service asks the owner about, is counted at `needed`
// (gofractally/psibase#2593).
#[psibase::test_case(packages("MultiAuth", "TestDefiner", "AuthSig", "AuthDelegate", "Nft"))]
fn an_action_sent_to_another_manager_needs_the_control_approvals(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let (a, b) = (key(51), key(52));
    keyed_account(&chain, ALICE, &a);
    keyed_account(&chain, BOB, &b);
    open_account(&chain, ASKER);
    // Its manager is auth-any; its owner is this service, 1 of 2 to send
    // and 2 of 2 for control.
    let held = account!("heldbyteam");
    open_account(&chain, held);
    ok(push(
        &chain,
        vec![
            set_record(held, approvers(&[ALICE, BOB]), 1, 2, false),
            accounts::Wrapper::pack_from(held).setOwner(Wrapper::SERVICE),
        ],
        &[],
    ));
    // An action of the manager's service, sent by the account.
    let to_manager = || psibase::services::auth_any::Wrapper::pack_from(held).canAuthUserSys(held);
    refused(push(&chain, vec![to_manager()], &[&a]), &no_authority(held));
    ok(push(&chain, vec![to_manager()], &[&a, &b]));
    Ok(())
}

// FAULT: where this service is an account's OWNER beside another manager,
// the record the account has here is changed by a member at its LOWER
// level. The record is a setting the account has with its owner's service:
// an action an account sends to the service in its owner slot is its
// owner's, as one it sends to its manager is, and each member's yes to it
// is that member's owner's to give (gofractally/psibase#2593).
// (Read of the level design for gofractally/psibase#2613, point 1: the
// line marked RED fails at c08a564fdc. The transaction service tells an
// action's level by the manager alone, so a member on auth-sig, asked
// about itself with this action, answers for its active key.)
#[psibase::test_case(packages("MultiAuth", "TestDefiner", "AuthSig", "AuthDelegate", "Nft"))]
fn the_record_of_an_account_this_service_owns_needs_its_members_owner_keys(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    // alice has an owner key and another, active key.
    let (owner, active) = (key(61), key(62));
    let spec = |key: &SigningKey| auth_sig::KeySpec::of(public(key).into());
    chain.new_account(ALICE).unwrap();
    ok(push(
        &chain,
        vec![
            auth_sig::Wrapper::pack_from(ALICE).setKeys(spec(&owner), spec(&active)),
            accounts::Wrapper::pack_from(ALICE).setManager(auth_sig::SERVICE),
        ],
        &[],
    ));
    open_account(&chain, BOB);
    open_account(&chain, ASKER);
    // The account has a key of its own at its manager, auth-sig. Its owner
    // is this service: alice alone, to send and for control.
    let own = key(63);
    let held = account!("ownedbyteam");
    keyed_account(&chain, held, &own);
    let record_with = |who: AccountNumber, public: bool| {
        set_record(held, vec![member(who, APPROVE)], 1, 1, public)
    };
    ok(push(
        &chain,
        vec![
            record_with(ALICE, false),
            accounts::Wrapper::pack_from(held).setOwner(Wrapper::SERVICE),
        ],
        &[&own],
    ));
    assert_eq!(
        accounts::Wrapper::push(&chain).getAuthOf(held).get()?,
        auth_sig::SERVICE
    );
    assert_eq!(
        accounts::Wrapper::push(&chain).getOwnerRow(held).get()?,
        Some(Wrapper::SERVICE)
    );
    let members_of = || -> Vec<Option<AccountNumber>> {
        let record = record_of(&chain, held).unwrap();
        record.members.iter().map(|member| member.account).collect()
    };

    // The manager's yes is not the owner's: the account's own key does not
    // change the record.
    refused(
        push(&chain, vec![record_with(BOB, false)], &[&own]),
        "this action needs the authority of the owner of",
    );
    // alice's owner key does.
    ok(push(&chain, vec![record_with(ALICE, true)], &[&owner]));
    assert!(record_of(&chain, held).unwrap().public);
    assert_eq!(members_of(), [Some(ALICE)]);
    // Her active key does not hand the account to bob. RED at c08a564fdc.
    refused(
        push(&chain, vec![record_with(BOB, false)], &[&active]),
        &no_authority(held),
    );
    assert_eq!(members_of(), [Some(ALICE)]);
    Ok(())
}

// FAULT: the account's code, which speaks for the account, is set at
// `needed`; or the record is changed with the manager's authority where
// this service is the account's owner (gofractally/psibase#2593).
#[psibase::test_case(packages("MultiAuth", "TestDefiner", "AuthSig", "AuthDelegate", "Nft"))]
fn code_and_the_record_are_control(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let (a, b) = (key(41), key(42));
    keyed_account(&chain, ALICE, &a);
    keyed_account(&chain, BOB, &b);
    open_account(&chain, ASKER);
    let team = account!("codeteam");
    role_with(&chain, team, approvers(&[ALICE, BOB]), 1, 2, false);
    let set_code =
        || psibase::services::setcode::Wrapper::pack_from(team).setCode(team, 0, 0, Vec::new());
    refused(push(&chain, vec![set_code()], &[&a]), &no_authority(team));
    ok(push(&chain, vec![set_code()], &[&a, &b]));

    // An account whose OWNER is this service and whose manager says yes to
    // anything: the record is not the manager's to change.
    let solo = account!("soloowned");
    open_account(&chain, solo);
    ok(push(
        &chain,
        vec![
            set_record(solo, approvers(&[ALICE]), 1, 1, false),
            accounts::Wrapper::pack_from(solo).setOwner(Wrapper::SERVICE),
        ],
        &[],
    ));
    let needs_owner = "this action needs the authority of the owner of soloowned";
    refused(
        push(
            &chain,
            vec![set_record(solo, approvers(&[BOB]), 1, 1, false)],
            &[],
        ),
        needs_owner,
    );
    refused(
        push(
            &chain,
            vec![Wrapper::pack_from(solo).setDefiner(solo, Some(ASKER))],
            &[],
        ),
        needs_owner,
    );
    Ok(())
}

// FAULT: approvers are counted as accounts (or as members) without
// regard to the claim that satisfied them, so one key that two members
// share is two approvals: on the direct path, between a key member and
// an account member, and among the approvals of a proposal.
#[psibase::test_case(packages("MultiAuth", "TestDefiner", "AuthSig", "AuthDelegate", "Nft"))]
fn a_key_two_members_share_counts_once(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let (shared, other) = (key(5), key(6));
    keyed_account(&chain, ALICE, &shared);
    keyed_account(&chain, BOB, &shared);
    keyed_account(&chain, CAROL, &other);
    open_account(&chain, ASKER);
    role(&chain, BOARD, &[ALICE, BOB, CAROL], 2);
    let no = no_authority(BOARD);

    // Directly: the one key is alice's and bob's, and is one approval.
    refused(push(&chain, vec![mint(BOARD, 503)], &[&shared]), &no);
    assert_eq!(issuer_of(&chain, 503), None);
    ok(push(&chain, vec![mint(BOARD, 503)], &[&shared, &other]));
    assert_eq!(issuer_of(&chain, 503), Some(BOARD));

    // A key member and an account member with that same key.
    let mixed = account!("mixed");
    role_with(
        &chain,
        mixed,
        vec![key_member(&shared, "the key"), member(ALICE, APPROVE)],
        2,
        2,
        false,
    );
    refused(
        push(&chain, vec![mint(mixed, 504)], &[&shared]),
        &no_authority(mixed),
    );
    assert_eq!(issuer_of(&chain, 504), None);

    // By proposal: alice proposes and bob approves, each in a transaction
    // of its own signed with the shared key. One approval.
    let trace = push(
        &chain,
        vec![Wrapper::pack_from(ALICE).propose(
            BOARD,
            vec![mint(BOARD, 505)],
            "one key".into(),
            None,
        )],
        &[&shared],
    );
    ok(trace);
    let id = chain
        .open::<_, ProposalTable>()
        .get_index_pk()
        .iter()
        .next()
        .unwrap()
        .id;
    ok(push(
        &chain,
        vec![Wrapper::pack_from(BOB).approve(id)],
        &[&shared],
    ));
    assert_eq!(stored(&chain, id).unwrap().approvals.len(), 2);
    refused(send(&chain, BOARD, id), &no);
    // (and the action itself says so, reached by enough keys)
    refused(
        push(
            &chain,
            vec![Wrapper::pack_from(BOARD).sendPreApproved(id)],
            &[&shared, &other],
        ),
        "proposal is not approved: 1 of 2 approvals",
    );
    assert_eq!(issuer_of(&chain, 505), None);
    // Carol's own key is a second one.
    ok(push(
        &chain,
        vec![Wrapper::pack_from(CAROL).approve(id)],
        &[&other],
    ));
    ok(send(&chain, BOARD, id));
    assert_eq!(issuer_of(&chain, 505), Some(BOARD));
    Ok(())
}

// FAULT: checkAuthSys counts every member, whatever its level, so a
// viewer's or a proposer's key authorizes the account's transaction; or
// a viewer may propose, or a proposer approve.
#[psibase::test_case(packages("MultiAuth", "TestDefiner", "AuthSig", "AuthDelegate", "Nft"))]
fn view_and_propose_members_do_not_authorize(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let [a, b, c, _d] = four_keyed(&chain);
    role_with(
        &chain,
        BOARD,
        vec![
            member(ALICE, APPROVE),
            member(BOB, PROPOSE),
            member(CAROL, VIEW),
        ],
        1,
        1,
        false,
    );
    let no = no_authority(BOARD);
    refused(push(&chain, vec![mint(BOARD, 511)], &[&b]), &no);
    refused(push(&chain, vec![mint(BOARD, 511)], &[&c]), &no);
    refused(push(&chain, vec![mint(BOARD, 511)], &[&b, &c]), &no);
    assert_eq!(issuer_of(&chain, 511), None);
    ok(push(&chain, vec![mint(BOARD, 511)], &[&a]));
    assert_eq!(issuer_of(&chain, 511), Some(BOARD));

    let proposing = |who: AccountNumber, key: &SigningKey, nft: u32| {
        push(
            &chain,
            vec![Wrapper::pack_from(who).propose(BOARD, vec![mint(BOARD, nft)], "x".into(), None)],
            &[key],
        )
    };
    // A viewer proposes nothing; somebody who is no member neither.
    refused(
        proposing(CAROL, &c, 512),
        "you can view this account but not act for it",
    );
    refused(
        proposing(DAVE, &key(4), 512),
        "only a member who may propose",
    );
    // A proposer proposes, and its proposal carries no approval.
    ok(proposing(BOB, &b, 512));
    let id = chain
        .open::<_, ProposalTable>()
        .get_index_pk()
        .iter()
        .next()
        .unwrap()
        .id;
    assert!(stored(&chain, id).unwrap().approvals.is_empty());
    refused(send(&chain, BOARD, id), &no);
    // Neither it nor the viewer approves.
    for (who, key) in [(BOB, &b), (CAROL, &c)] {
        refused(
            push(&chain, vec![Wrapper::pack_from(who).approve(id)], &[key]),
            "only a member who may approve",
        );
        refused(
            push(
                &chain,
                vec![Wrapper::pack_from(who).reject(id, "no".into())],
                &[key],
            ),
            "only a member who may approve",
        );
    }
    // The approver does, and then it is sent.
    ok(push(
        &chain,
        vec![Wrapper::pack_from(ALICE).approve(id)],
        &[&a],
    ));
    ok(send(&chain, BOARD, id));
    assert_eq!(issuer_of(&chain, 512), Some(BOARD));
    Ok(())
}

// ---- propose, approve, the send ---------------------------------------------

// FAULT: the last approval runs the actions itself (so the approver is
// billed and no separate send exists); or the send needs a signature; or
// the actions run as somebody other than the account; or a sent
// proposal can be sent again.
#[psibase::test_case(packages("MultiAuth", "TestDefiner", "AuthSig", "AuthDelegate", "Nft"))]
fn a_proposal_is_sent_once_as_the_account_by_an_unsigned_transaction(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    board_of_three(&chain);
    let id = propose(
        &chain,
        ALICE,
        BOARD,
        vec![mint(BOARD, 701), mint(BOARD, 702)],
    );
    // The proposer's approval is one; nothing has run.
    let waiting = stored(&chain, id).unwrap();
    assert_eq!(
        waiting
            .approvals
            .iter()
            .map(|a| a.member)
            .collect::<Vec<_>>(),
        vec![ALICE]
    );
    assert!(!waiting.control);
    assert_eq!(issuer_of(&chain, 701), None);
    // One of two: the send is not authorized.
    refused(send(&chain, BOARD, id), &no_authority(BOARD));

    // Bob's approval completes it, and still nothing has run.
    assert!(Wrapper::push_from(&chain, BOB).approve(id).get()?);
    assert_eq!(issuer_of(&chain, 701), None);
    assert!(stored(&chain, id).is_some());

    // The send: the account is the sender of the one action, and the
    // transaction carries no claim and no proof.
    let trace = send(&chain, BOARD, id);
    // transact was asked once (the board's auth service, about the
    // board), and what ran is the board's action.
    assert_eq!(asked(&trace), 1);
    assert_eq!(
        called(&trace, Wrapper::SERVICE, "sendPreApproved"),
        vec![BOARD]
    );
    assert_eq!(called(&trace, nft::SERVICE, "mint"), vec![BOARD, BOARD]);
    ok(trace);
    assert_eq!(issuer_of(&chain, 701), Some(BOARD));
    assert_eq!(issuer_of(&chain, 702), Some(BOARD));
    assert!(stored(&chain, id).is_none());
    let ended = closed(&chain, BOARD, id).unwrap();
    assert_eq!(ended.outcome, EXECUTED);
    assert_eq!(
        ended.approvals.iter().map(|a| a.member).collect::<Vec<_>>(),
        vec![ALICE, BOB]
    );

    // Once.
    refused(send(&chain, BOARD, id), &no_authority(BOARD));
    Wrapper::push_from(&chain, CAROL)
        .approve(id)
        .match_error("no such proposal")?;

    // One approval needed: the proposal still waits for its send.
    let solo = account!("solo");
    role(&chain, solo, &[ALICE], 1);
    let id = propose(&chain, ALICE, solo, vec![mint(solo, 703)]);
    assert_eq!(issuer_of(&chain, 703), None);
    ok(send(&chain, solo, id));
    assert_eq!(issuer_of(&chain, 703), Some(solo));
    Ok(())
}

// FAULT: sendPreApproved runs a proposal that is not approved, is not
// there, has expired, or is another account's; or anybody but the
// account may send it.
#[psibase::test_case(packages("MultiAuth", "TestDefiner", "AuthSig", "AuthDelegate", "Nft"))]
fn the_send_is_refused_for_what_is_not_approved_known_or_in_time(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    // Keyed members, so that the action itself can be reached by a
    // transaction the members signed, past checkAuthSys.
    let [a, b, _c, _d] = four_keyed(&chain);
    role(&chain, BOARD, &[ALICE, BOB, CAROL], 2);
    let signed_send = |id: u64| {
        push(
            &chain,
            vec![Wrapper::pack_from(BOARD).sendPreApproved(id)],
            &[&a, &b],
        )
    };
    let by = |who: AccountNumber, key: &SigningKey, action: Action| {
        let _ = who;
        push(&chain, vec![action], &[key])
    };
    ok(by(
        ALICE,
        &a,
        Wrapper::pack_from(ALICE).propose(
            BOARD,
            vec![mint(BOARD, 711)],
            "soon".into(),
            Some(MIN_LIFETIME),
        ),
    ));
    let id = 1;
    assert_eq!(stored(&chain, id).unwrap().account, BOARD);

    // Not approved: unsigned it is not authorized, signed it is refused
    // by the action.
    refused(send(&chain, BOARD, id), &no_authority(BOARD));
    refused(
        signed_send(id),
        "proposal is not approved: 1 of 2 approvals",
    );
    // Unknown.
    refused(send(&chain, BOARD, 99), &no_authority(BOARD));
    refused(signed_send(99), "no such proposal");
    // Somebody else sends it: a member, signed.
    refused(
        by(ALICE, &a, Wrapper::pack_from(ALICE).sendPreApproved(id)),
        "the send is the account's own",
    );
    assert_eq!(issuer_of(&chain, 711), None);

    // Approved, then expired before it is sent.
    ok(by(BOB, &b, Wrapper::pack_from(BOB).approve(id)));
    chain.start_block_after(MicroSeconds::from_ticks(
        (MIN_LIFETIME as i64 + 5) * 1_000_000,
    ));
    refused(send(&chain, BOARD, id), &no_authority(BOARD));
    refused(signed_send(id), "proposal expired");
    assert_eq!(issuer_of(&chain, 711), None);

    // Another account's approved proposal is not this account's send.
    let other = account!("other");
    role(&chain, other, &[ALICE], 1);
    ok(by(
        ALICE,
        &a,
        Wrapper::pack_from(ALICE).propose(other, vec![mint(other, 712)], "x".into(), None),
    ));
    let theirs = 2;
    assert_eq!(stored(&chain, theirs).unwrap().account, other);
    refused(send(&chain, BOARD, theirs), &no_authority(BOARD));
    refused(signed_send(theirs), "the send is the account's own");
    ok(send(&chain, other, theirs));
    assert_eq!(issuer_of(&chain, 712), Some(other));
    Ok(())
}

// FAULT: checkAuthSys accepts an unsigned transaction of the account
// because ONE of its actions is the send of an approved proposal (or
// because such a proposal exists), so other actions ride along with no
// approval at all.
#[psibase::test_case(packages("MultiAuth", "TestDefiner", "AuthSig", "AuthDelegate", "Nft"))]
fn an_unsigned_transaction_of_the_account_is_the_one_send_and_nothing_else(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    board_of_three(&chain);
    let first = propose(&chain, ALICE, BOARD, vec![mint(BOARD, 721)]);
    let second = propose(&chain, ALICE, BOARD, vec![mint(BOARD, 722)]);
    assert!(Wrapper::push_from(&chain, BOB).approve(first).get()?);
    assert!(Wrapper::push_from(&chain, BOB).approve(second).get()?);
    let no = no_authority(BOARD);
    let send_of = |id: u64| Wrapper::pack_from(BOARD).sendPreApproved(id);

    // Any other action, alone.
    refused(push(&chain, vec![mint(BOARD, 723)], &[]), &no);
    refused(
        push(&chain, vec![Wrapper::pack_from(BOARD).refresh(BOARD)], &[]),
        &no,
    );
    // The send with another action after it, or before it.
    refused(
        push(&chain, vec![send_of(first), mint(BOARD, 723)], &[]),
        &no,
    );
    refused(
        push(&chain, vec![mint(BOARD, 723), send_of(first)], &[]),
        &no,
    );
    // Two sends, each of an approved proposal.
    refused(
        push(&chain, vec![send_of(first), send_of(second)], &[]),
        &no,
    );
    // Somebody else's action first, then the send.
    refused(
        push(
            &chain,
            vec![Wrapper::pack_from(ASKER).sweep(1), send_of(first)],
            &[],
        ),
        &no,
    );
    // Nothing ran and nothing was used up.
    for nft in [721, 722, 723] {
        assert_eq!(issuer_of(&chain, nft), None);
    }
    assert!(stored(&chain, first).is_some() && stored(&chain, second).is_some());

    // Each alone is the send.
    ok(send(&chain, BOARD, first));
    ok(send(&chain, BOARD, second));
    assert_eq!(issuer_of(&chain, 721), Some(BOARD));
    assert_eq!(issuer_of(&chain, 722), Some(BOARD));
    Ok(())
}

// FAULT: the node's check before it runs a transaction
// (transact::checkFirstAuth, which a node's push path asks and the
// tester's push does not) refuses the unsigned send, so a live node
// never takes it; or that check lets in an unsigned transaction of an
// account that has nothing approved.
#[psibase::test_case(packages("MultiAuth", "TestDefiner", "AuthSig", "AuthDelegate", "Nft"))]
fn the_nodes_first_check_lets_the_unsigned_send_in_only_when_something_is_approved(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    board_of_three(&chain);
    let id = propose(&chain, ALICE, BOARD, vec![mint(BOARD, 725)]);
    let first_check = |actions: Vec<Action>| {
        chain.start_block();
        let mut tx = Transaction {
            tapos: Default::default(),
            actions,
            claims: vec![],
        };
        chain.fill_tapos(&mut tx, 2);
        let id = psibase::sha256(&psio::to_pssz(&tx));
        chain.run_action(
            RunMode::RPC,
            false,
            transact::Wrapper::pack_from(ASKER).checkFirstAuth(id, tx),
        )
    };
    let the_send = || vec![Wrapper::pack_from(BOARD).sendPreApproved(id)];
    // One of two approvals: not let in.
    refused(first_check(the_send()), &no_authority(BOARD));
    // Another first action is never let in, approved proposal or not.
    assert!(Wrapper::push_from(&chain, BOB).approve(id).get()?);
    refused(first_check(vec![mint(BOARD, 726)]), &no_authority(BOARD));
    // The send is.
    ok(first_check(the_send()));
    // Sent: nothing is approved any more, and it is not let in again.
    ok(send(&chain, BOARD, id));
    refused(first_check(the_send()), &no_authority(BOARD));
    Ok(())
}

// FAULT: a send whose action fails erases the proposal or its approvals
// anyway.
#[psibase::test_case(packages("MultiAuth", "TestDefiner", "AuthSig", "AuthDelegate", "Nft"))]
fn a_send_that_fails_leaves_the_proposal_and_its_approvals(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    board_of_three(&chain);
    ok(push(&chain, vec![mint(ALICE, 731)], &[]));
    // The second action fails: that NFT exists.
    let id = propose(
        &chain,
        ALICE,
        BOARD,
        vec![mint(BOARD, 732), mint(BOARD, 731)],
    );
    assert!(Wrapper::push_from(&chain, BOB).approve(id).get()?);
    assert!(send(&chain, BOARD, id).error.is_some());
    assert_eq!(issuer_of(&chain, 732), None);
    let kept = stored(&chain, id).unwrap();
    assert_eq!(kept.approvals.len(), 2);
    assert!(closed(&chain, BOARD, id).is_none());
    Ok(())
}

// FAULT: a proposal's actions may be sent as somebody other than the
// account (the service would lend the account's authority to them).
#[psibase::test_case(packages("MultiAuth", "TestDefiner", "AuthSig", "AuthDelegate", "Nft"))]
fn a_proposal_holds_only_actions_the_account_sends(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    board_of_three(&chain);
    Wrapper::push_from(&chain, ALICE)
        .propose(BOARD, vec![mint(DAVE, 741)], "as dave".into(), None)
        .match_error("a proposal's actions are sent by the account")?;
    Wrapper::push_from(&chain, ALICE)
        .propose(BOARD, vec![], "nothing".into(), None)
        .match_error("at least one action")?;
    // And no more than MAX_OPEN wait at once.
    for n in 0..MAX_OPEN as u32 {
        propose(&chain, ALICE, BOARD, vec![mint(BOARD, 800 + n)]);
    }
    Wrapper::push_from(&chain, ALICE)
        .propose(BOARD, vec![mint(BOARD, 900)], "one more".into(), None)
        .match_error("too many open proposals")?;
    Ok(())
}

// ---- reject, withdraw, expire: how a proposal ends ----------------------------

// FAULT: a rejection does not take back an approval; a proposal closes
// on the first rejection, or never; the reason is lost; somebody other
// than the proposer withdraws; an expired proposal can still be
// approved, or is swept before its time; how it ended is not kept.
#[psibase::test_case(packages("MultiAuth", "TestDefiner", "AuthSig", "AuthDelegate", "Nft"))]
fn reject_withdraw_and_expiry_end_a_proposal_and_say_how(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    board_of_three(&chain);
    let id = propose(&chain, ALICE, BOARD, vec![mint(BOARD, 751)]);
    // One of three rejects: two can still approve. It stays.
    Wrapper::push_from(&chain, CAROL)
        .reject(id, "too much".into())
        .get()?;
    let kept = stored(&chain, id).unwrap();
    assert_eq!(kept.rejections[0].member, CAROL);
    assert_eq!(kept.rejections[0].reason, "too much");
    Wrapper::push_from(&chain, CAROL)
        .reject(id, "again".into())
        .match_error("already rejected")?;
    // The proposer rejects too, which takes its approval back: now only
    // bob could approve, of the two needed. Closed, with who and why.
    Wrapper::push_from(&chain, ALICE)
        .reject(id, "changed my mind".into())
        .get()?;
    assert!(stored(&chain, id).is_none());
    let ended = closed(&chain, BOARD, id).unwrap();
    assert_eq!(
        (ended.outcome, ended.by, ended.closeReason.as_str()),
        (REJECTED, ALICE, "changed my mind")
    );
    assert!(ended.approvals.is_empty());
    Wrapper::push_from(&chain, BOB)
        .approve(id)
        .match_error("no such proposal")?;

    // Withdrawn by its proposer, and by nobody else.
    let id = propose(&chain, ALICE, BOARD, vec![mint(BOARD, 752)]);
    Wrapper::push_from(&chain, BOB)
        .withdraw(id)
        .match_error("only the proposer")?;
    Wrapper::push_from(&chain, ALICE).withdraw(id).get()?;
    assert_eq!(closed(&chain, BOARD, id).unwrap().outcome, WITHDRAWN);

    // Expiry.
    let long = propose(&chain, ALICE, BOARD, vec![mint(BOARD, 753)]);
    assert_eq!(
        stored(&chain, long).unwrap().expires - stored(&chain, long).unwrap().proposed,
        DEFAULT_LIFETIME
    );
    let short = Wrapper::push_from(&chain, ALICE)
        .propose(
            BOARD,
            vec![mint(BOARD, 754)],
            "soon".into(),
            Some(MIN_LIFETIME),
        )
        .get()?;
    Wrapper::push_from(&chain, ALICE)
        .propose(
            BOARD,
            vec![mint(BOARD, 755)],
            "x".into(),
            Some(MIN_LIFETIME - 1),
        )
        .match_error("lifetime is out of bounds")?;
    // Nothing has expired: nothing is swept.
    assert_eq!(Wrapper::push_from(&chain, DAVE).sweep(10).get()?, 0);
    chain.start_block_after(MicroSeconds::from_ticks(
        (MIN_LIFETIME as i64 + 5) * 1_000_000,
    ));
    Wrapper::push_from(&chain, BOB)
        .approve(short)
        .match_error("proposal expired")?;
    Wrapper::push_from(&chain, BOB)
        .reject(short, "late".into())
        .match_error("proposal expired")?;
    // Anybody sweeps; only the expired one goes.
    assert_eq!(Wrapper::push_from(&chain, DAVE).sweep(10).get()?, 1);
    assert!(stored(&chain, short).is_none());
    assert_eq!(closed(&chain, BOARD, short).unwrap().outcome, EXPIRED);
    assert!(stored(&chain, long).is_some());
    // The other is still good.
    assert!(Wrapper::push_from(&chain, BOB).approve(long).get()?);
    ok(send(&chain, BOARD, long));
    assert_eq!(issuer_of(&chain, 753), Some(BOARD));

    // Only the last MAX_CLOSED are kept.
    let mut last = 0;
    for n in 0..MAX_CLOSED as u32 + 2 {
        last = propose(&chain, ALICE, BOARD, vec![mint(BOARD, 1000 + n)]);
        Wrapper::push_from(&chain, ALICE).withdraw(last).get()?;
    }
    let kept: Vec<Closed> = chain
        .open::<_, ClosedTable>()
        .get_index_pk()
        .range((BOARD, 0)..=(BOARD, u64::MAX))
        .collect();
    assert_eq!(kept.len(), MAX_CLOSED);
    assert_eq!(kept.last().unwrap().id, last);
    assert!(closed(&chain, BOARD, long).is_none());
    Ok(())
}

// ---- members change -------------------------------------------------------------

/// The events of auth-multi since the last call, with their readers.
pub fn told(chain: &Chain) -> Vec<(Event, Vec<u64>)> {
    chain.finish_block();
    let mut list = Vec::new();
    for e in chain.take_events() {
        if e.service != Wrapper::SERVICE {
            continue;
        }
        let (audience, body) = event_wire::unpack(&e.event).expect("a packed event");
        let (_, index, data) = event_wire::unpack_body(body).expect("an event body");
        let mut readers = match audience {
            event_wire::Audience::Accounts(readers) => readers,
            event_wire::Audience::Public => panic!("a public event"),
        };
        readers.sort();
        list.push((
            Event::from_data(index, data).expect("one of its events"),
            readers,
        ));
    }
    list
}

fn sorted(accounts: &[AccountNumber]) -> Vec<u64> {
    let mut list: Vec<u64> = accounts.iter().map(|a| a.value).collect();
    list.sort();
    list
}

// FAULT: the approval of somebody who was removed still counts (now, or
// again once it is a member again); the registry keeps saying the
// removed person may act as the account, or is not told of the new one;
// no event tells the removed person's session.
#[psibase::test_case(packages("MultiAuth", "TestDefiner", "AuthSig", "AuthDelegate", "Nft"))]
fn a_removed_members_approval_is_dropped_and_the_registry_and_sessions_are_told(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    board_of_three(&chain);
    assert_eq!(
        queries::roles_of(&chain, ALICE),
        vec![("board".to_string(), "approve".to_string())]
    );
    assert_eq!(queries::roles_of(&chain, DAVE), vec![]);
    let payment = propose(&chain, ALICE, BOARD, vec![mint(BOARD, 761)]);
    told(&chain);

    // The board (carol proposes, bob approves) replaces alice by dave,
    // and makes carol a viewer.
    let change = propose(
        &chain,
        CAROL,
        BOARD,
        vec![set_record(
            BOARD,
            vec![
                member(BOB, APPROVE),
                member(DAVE, APPROVE),
                member(CAROL, VIEW),
            ],
            2,
            2,
            false,
        )],
    );
    assert!(stored(&chain, change).unwrap().control);
    assert!(Wrapper::push_from(&chain, BOB).approve(change).get()?);
    ok(send(&chain, BOARD, change));

    // Alice's approval is gone from the payment, not merely uncounted.
    assert!(stored(&chain, payment).unwrap().approvals.is_empty());
    // The registry: alice no longer, dave now, carol at her new level.
    assert_eq!(queries::roles_of(&chain, ALICE), vec![]);
    assert_eq!(
        queries::roles_of(&chain, DAVE),
        vec![("board".to_string(), "approve".to_string())]
    );
    assert_eq!(
        queries::roles_of(&chain, CAROL),
        vec![("board".to_string(), "view".to_string())]
    );
    // The event: to everybody who was or is a member, and the account.
    let events = told(&chain);
    let change_event = events
        .iter()
        .find(|(event, _)| matches!(event, Event::MembersChanged { .. }))
        .expect("a members-changed event");
    assert_eq!(
        change_event.0,
        Event::MembersChanged {
            account: BOARD.value,
            added: vec![DAVE.value],
            removed: vec![ALICE.value],
            changed: vec![CAROL.value],
        }
    );
    assert_eq!(change_event.1, sorted(&[ALICE, BOB, CAROL, DAVE, BOARD]));

    // Alice is put back: her old approval does not come back with her.
    let back = propose(
        &chain,
        BOB,
        BOARD,
        vec![set_record(
            BOARD,
            approvers(&[ALICE, BOB, DAVE]),
            2,
            2,
            false,
        )],
    );
    assert!(Wrapper::push_from(&chain, DAVE).approve(back).get()?);
    ok(send(&chain, BOARD, back));
    assert!(stored(&chain, payment).unwrap().approvals.is_empty());
    assert!(!Wrapper::push_from(&chain, BOB).approve(payment).get()?);
    refused(send(&chain, BOARD, payment), &no_authority(BOARD));
    assert!(Wrapper::push_from(&chain, ALICE).approve(payment).get()?);
    ok(send(&chain, BOARD, payment));
    assert_eq!(issuer_of(&chain, 761), Some(BOARD));
    Ok(())
}

// FAULT: the record, the definer or the account's auth service is
// changed with the approvals an ordinary send needs (or with none): by
// a signed transaction, by a proposal, or wrapped in transact::runAs;
// or by somebody who is not the account.
#[psibase::test_case(packages("MultiAuth", "TestDefiner", "AuthSig", "AuthDelegate", "Nft"))]
fn a_change_of_control_needs_the_control_rule(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let [a, b, _c, d] = four_keyed(&chain);
    // One approval sends; two change control.
    role_with(&chain, BOARD, approvers(&[ALICE, BOB, CAROL]), 1, 2, false);
    let no = no_authority(BOARD);
    let new_record = || set_record(BOARD, approvers(&[ALICE]), 1, 1, false);
    let before = record_of(&chain, BOARD).unwrap();

    // Signed directly. One key sends an ordinary action...
    ok(push(&chain, vec![mint(BOARD, 771)], &[&a]));
    // ...and does not change the record, the definer or the auth service,
    refused(push(&chain, vec![new_record()], &[&a]), &no);
    refused(
        push(
            &chain,
            vec![Wrapper::pack_from(BOARD).setDefiner(BOARD, Some(DEFINER))],
            &[&a],
        ),
        &no,
    );
    refused(
        push(
            &chain,
            vec![accounts::Wrapper::pack_from(BOARD).setManager(account!("auth-any"))],
            &[&a],
        ),
        &no,
    );
    // nor wrapped in runAs.
    refused(
        push(
            &chain,
            vec![transact::Wrapper::pack_from(BOARD).runAs(new_record(), vec![])],
            &[&a],
        ),
        &no,
    );
    // Somebody else, with its own key, is not the account.
    refused(
        push(
            &chain,
            vec![Wrapper::pack_from(DAVE).setRecord(
                BOARD,
                approvers(&[DAVE]),
                1,
                1,
                false,
                DEFAULT_LIFETIME,
            )],
            &[&d],
        ),
        "changed by the account itself",
    );
    assert_eq!(record_of(&chain, BOARD).unwrap(), before);

    // By proposal: it is marked, and one approval does not send it,
    ok(push(
        &chain,
        vec![Wrapper::pack_from(ALICE).propose(BOARD, vec![new_record()], "mine".into(), None)],
        &[&a],
    ));
    let change = 1;
    assert!(stored(&chain, change).unwrap().control);
    refused(send(&chain, BOARD, change), &no);
    refused(
        push(
            &chain,
            vec![Wrapper::pack_from(BOARD).sendPreApproved(change)],
            &[&a],
        ),
        "proposal is not approved: 1 of 2 approvals",
    );
    // while an ordinary proposal goes with one.
    ok(push(
        &chain,
        vec![Wrapper::pack_from(ALICE).propose(BOARD, vec![mint(BOARD, 772)], "pay".into(), None)],
        &[&a],
    ));
    ok(send(&chain, BOARD, 2));
    assert_eq!(issuer_of(&chain, 772), Some(BOARD));
    assert_eq!(record_of(&chain, BOARD).unwrap(), before);

    // The second approval: now the change is sent, and it holds.
    ok(push(
        &chain,
        vec![Wrapper::pack_from(BOB).approve(change)],
        &[&b],
    ));
    ok(send(&chain, BOARD, change));
    let after = record_of(&chain, BOARD).unwrap();
    assert_eq!(after.members, approvers(&[ALICE]));
    assert_eq!((after.needed, after.control, after.changes), (1, 1, 2));

    // And signed directly by enough keys it passes too.
    role_with(
        &chain,
        account!("second"),
        approvers(&[ALICE, BOB, CAROL]),
        1,
        2,
        false,
    );
    let second = account!("second");
    ok(push(
        &chain,
        vec![set_record(second, approvers(&[BOB]), 1, 1, true)],
        &[&a, &b],
    ));
    assert!(record_of(&chain, second).unwrap().public);
    Ok(())
}

// FAULT: a record that could never act is accepted: no approver, more
// approvals needed than approvers, a key that only views, a member
// named twice, the account as its own member, a control rule weaker
// than a send.
#[psibase::test_case(packages("MultiAuth", "TestDefiner", "AuthSig", "AuthDelegate", "Nft"))]
fn a_record_that_cannot_act_is_refused(chain: psibase::Chain) -> Result<(), psibase::Error> {
    for name in [ALICE, BOB, CAROL, ASKER] {
        open_account(&chain, name);
    }
    let fresh = account!("fresh");
    open_account(&chain, fresh);
    let set = |members: Vec<Member>, needed: u8, control: u8| {
        push(
            &chain,
            vec![set_record(fresh, members, needed, control, false)],
            &[],
        )
    };
    refused(set(vec![], 1, 1), "at least one approver");
    refused(
        set(vec![member(ALICE, VIEW), member(BOB, PROPOSE)], 1, 1),
        "at least one approver",
    );
    refused(
        set(approvers(&[ALICE, BOB]), 3, 3),
        "from 1 to the number of approvers",
    );
    refused(set(approvers(&[ALICE, BOB]), 0, 1), "from 1 to the number");
    refused(
        set(approvers(&[ALICE, BOB]), 2, 1),
        "the control rule is from the approvals needed",
    );
    refused(
        set(approvers(&[ALICE, ALICE]), 1, 1),
        "a member is named twice",
    );
    refused(
        set(approvers(&[fresh, ALICE]), 1, 1),
        "not a member of its own record",
    );
    refused(
        set(approvers(&[account!("nobody")]), 1, 1),
        "does not exist",
    );
    let mut viewing_key = key_member(&key(9), "k");
    viewing_key.level = VIEW;
    refused(
        set(vec![member(ALICE, APPROVE), viewing_key], 1, 1),
        "a key is always an approver",
    );
    let both = Member {
        account: Some(ALICE),
        key: Some(claim(&key(9))),
        level: APPROVE,
        label: String::new(),
    };
    refused(set(vec![both], 1, 1), "a key or an account");
    refused(
        set(vec![member(ALICE, 4)], 1, 1),
        "a level is 1 (view), 2 (propose) or 3 (approve)",
    );
    assert!(record_of(&chain, fresh).is_none());
    // The service is not selected without a record.
    refused(
        push(
            &chain,
            vec![accounts::Wrapper::pack_from(fresh).setManager(Wrapper::SERVICE)],
            &[],
        ),
        "setRecord first",
    );
    // A key member acts on the direct path.
    let k = key(9);
    ok(set(
        vec![key_member(&k, "hardware key"), member(ALICE, VIEW)],
        1,
        1,
    ));
    ok(push(
        &chain,
        vec![accounts::Wrapper::pack_from(fresh).setManager(Wrapper::SERVICE)],
        &[],
    ));
    refused(
        push(&chain, vec![mint(fresh, 781)], &[]),
        &no_authority(fresh),
    );
    refused(
        push(&chain, vec![mint(fresh, 781)], &[&key(8)]),
        &no_authority(fresh),
    );
    ok(push(&chain, vec![mint(fresh, 781)], &[&k]));
    assert_eq!(issuer_of(&chain, 781), Some(fresh));
    Ok(())
}

// ---- nesting ----------------------------------------------------------------------

/// `name` under auth-delg, owned by `owner`.
pub fn owned_account(chain: &Chain, name: AccountNumber, owner: AccountNumber) {
    chain.new_account(name).unwrap();
    ok(push(
        chain,
        vec![
            auth_delegate::Wrapper::pack_from(name).setOwner(owner),
            accounts::Wrapper::pack_from(name).setManager(auth_delegate::SERVICE),
        ],
        &[],
    ));
}

// FAULT: a member that is an account under this service or auth-delg
// is not asked (nesting does not work); or it is asked without bound: a
// chain deeper than MAX_DEPTH, or a cycle, runs until the chain's limit
// of nested calls instead of being refused after a fixed number of
// questions.
#[psibase::test_case(packages("MultiAuth", "TestDefiner", "AuthSig", "AuthDelegate", "Nft"))]
fn a_nested_member_is_honoured_to_a_bounded_depth_and_a_cycle_is_refused(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let (a, stranger) = (key(1), key(2));
    keyed_account(&chain, ALICE, &a);
    open_account(&chain, ASKER);

    // r5 is alice alone; r4 is r5 alone; ... r0 is r1 alone.
    let names = [
        account!("r0"),
        account!("r1"),
        account!("r2"),
        account!("r3"),
        account!("r4"),
        account!("r5"),
    ];
    role(&chain, names[5], &[ALICE], 1);
    for i in (0..5).rev() {
        role(&chain, names[i], &[names[i + 1]], 1);
    }
    // Honoured: alice's key is r5's authority, and r4's through it.
    ok(push(&chain, vec![mint(names[5], 601)], &[&a]));
    let trace = push(&chain, vec![mint(names[4], 602)], &[&a]);
    // (transact asks r4; r4 asks r5; r5 asks alice's auth-sig)
    assert_eq!(asked(&trace), 3);
    ok(trace);
    refused(
        push(&chain, vec![mint(names[4], 603)], &[&stranger]),
        &no_authority(names[4]),
    );
    // Five of this service deep (r1 to r5) is the limit...
    let trace = push(&chain, vec![mint(names[1], 604)], &[&a]);
    assert_eq!(asked(&trace), 6);
    ok(trace);
    assert_eq!(issuer_of(&chain, 604), Some(names[1]));
    // ...and six is refused: r5 is not asked about alice at all.
    let trace = push(&chain, vec![mint(names[0], 605)], &[&a]);
    assert_eq!(asked(&trace), 6);
    refused(trace, &no_authority(names[0]));
    assert_eq!(issuer_of(&chain, 605), None);

    // Through auth-delg: desk is owned by alice, and is the one member.
    let (desk, front) = (account!("desk"), account!("front"));
    owned_account(&chain, desk, ALICE);
    role(&chain, front, &[desk], 1);
    ok(push(&chain, vec![mint(front, 606)], &[&a]));

    // A cycle of two: x is y alone, y is x alone. Whatever is signed,
    // the answer is no after three questions: transact asks x, x asks
    // y, y asks x, which is being asked and says no.
    let (x, y) = (account!("x"), account!("y"));
    open_account(&chain, y);
    role(&chain, x, &[y], 1);
    ok(push(
        &chain,
        vec![
            set_record(y, approvers(&[x]), 1, 1, false),
            accounts::Wrapper::pack_from(y).setManager(Wrapper::SERVICE),
        ],
        &[],
    ));
    for keys in [vec![], vec![&a], vec![&a, &stranger]] {
        let trace = push(&chain, vec![mint(x, 607)], &keys);
        // (with no claim there is nothing to ask a member about)
        let expected = if keys.is_empty() {
            1
        } else {
            1 + 2 * keys.len()
        };
        assert_eq!(asked(&trace), expected, "{} keys", keys.len());
        refused(trace, &no_authority(x));
    }

    // A cycle through auth-delg: z is owned by w, and is w's one member.
    let (w, z) = (account!("w"), account!("z"));
    open_account(&chain, w);
    owned_account(&chain, z, w);
    ok(push(
        &chain,
        vec![
            set_record(w, approvers(&[z]), 1, 1, false),
            accounts::Wrapper::pack_from(w).setManager(Wrapper::SERVICE),
        ],
        &[],
    ));
    let trace = push(&chain, vec![mint(w, 608)], &[&a]);
    // transact asks w; w asks auth-delg about z; auth-delg asks w: no.
    assert_eq!(asked(&trace), 3);
    refused(trace, &no_authority(w));
    assert_eq!(issuer_of(&chain, 608), None);
    Ok(())
}

// FAULT: an account that is a member cannot act for the account it is a
// member of through its own proposal (the approval of an account that
// acts by an unsigned send is not counted, or cannot be given).
#[psibase::test_case(packages("MultiAuth", "TestDefiner", "AuthSig", "AuthDelegate", "Nft"))]
fn an_account_approves_at_another_account_by_a_proposal_of_its_own(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let (llc, union) = (account!("llc"), account!("union"));
    for name in [ALICE, BOB, CAROL, DAVE, ERIN, ASKER] {
        open_account(&chain, name);
    }
    role(&chain, llc, &[ALICE, BOB, CAROL], 2);
    role(&chain, union, &[llc, DAVE, ERIN], 2);

    // Dave proposes the union's payment. Alice proposes, at the LLC,
    // that the LLC approve it.
    let payment = propose(&chain, DAVE, union, vec![mint(union, 621)]);
    let agree = propose(
        &chain,
        ALICE,
        llc,
        vec![Wrapper::pack_from(llc).approve(payment)],
    );
    // Alice is no member of the union.
    Wrapper::push_from(&chain, ALICE)
        .approve(payment)
        .match_error("only a member who may approve")?;
    refused(send(&chain, union, payment), &no_authority(union));

    // Bob completes the LLC's agreement; the LLC's send is its approval
    // at the union.
    assert!(Wrapper::push_from(&chain, BOB).approve(agree).get()?);
    ok(send(&chain, llc, agree));
    let waiting = stored(&chain, payment).unwrap();
    assert_eq!(
        waiting
            .approvals
            .iter()
            .map(|a| a.member)
            .collect::<Vec<_>>(),
        vec![DAVE, llc]
    );
    // Now the union's send.
    ok(send(&chain, union, payment));
    assert_eq!(issuer_of(&chain, 621), Some(union));

    // And the LLC proposes at the union the same way.
    let outer = propose(
        &chain,
        ALICE,
        llc,
        vec![Wrapper::pack_from(llc).propose(
            union,
            vec![mint(union, 622)],
            "from the LLC".into(),
            None,
        )],
    );
    assert!(Wrapper::push_from(&chain, CAROL).approve(outer).get()?);
    ok(send(&chain, llc, outer));
    let made = chain
        .open::<_, ProposalTable>()
        .get_index_by_account()
        .range((union, 0)..=(union, u64::MAX))
        .next()
        .unwrap();
    assert_eq!((made.proposer, made.approvals[0].member), (llc, llc));
    assert!(Wrapper::push_from(&chain, ERIN).approve(made.id).get()?);
    ok(send(&chain, union, made.id));
    assert_eq!(issuer_of(&chain, 622), Some(union));
    Ok(())
}

// ---- members defined by another service ----------------------------------------------

fn define(chain: &Chain, account: AccountNumber, members: &[AccountNumber], needed: u8) {
    t_definer::Wrapper::push_from(chain, ASKER)
        .define(
            account,
            // (This service's own types, as the definer was built with
            // them: the crate under test is another build of the same.)
            t_definer::auth_multi::MemberSet {
                members: members
                    .iter()
                    .map(|account| t_definer::auth_multi::tables::Member {
                        account: Some(*account),
                        key: None,
                        level: APPROVE,
                        label: String::new(),
                    })
                    .collect(),
                needed,
                control: needed,
            },
        )
        .get()
        .unwrap();
}

// FAULT: a record that names a definer still uses a stored list (the
// definer's later answer changes nothing), or the members can still
// change the record themselves, or the registry is never told the
// definer's members.
#[psibase::test_case(packages("MultiAuth", "TestDefiner", "AuthSig", "AuthDelegate", "Nft"))]
fn members_defined_by_another_service_are_asked_each_time(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    board_of_three(&chain);
    define(&chain, BOARD, &[ALICE, BOB], 2);
    // Naming a definer is a change of control: a proposal of the board.
    let naming = propose(
        &chain,
        ALICE,
        BOARD,
        vec![Wrapper::pack_from(BOARD).setDefiner(BOARD, Some(DEFINER))],
    );
    assert!(stored(&chain, naming).unwrap().control);
    assert!(Wrapper::push_from(&chain, BOB).approve(naming).get()?);
    told(&chain);
    ok(send(&chain, BOARD, naming));
    let record = record_of(&chain, BOARD).unwrap();
    assert_eq!(record.definer, Some(DEFINER));
    assert!(record.members.is_empty());
    // Carol is no longer a member: the registry and the event say so.
    assert_eq!(queries::roles_of(&chain, CAROL), vec![]);
    assert!(told(&chain).iter().any(|(event, _)| matches!(
        event,
        Event::MembersChanged { removed, .. } if removed == &vec![CAROL.value]
    )));
    Wrapper::push_from(&chain, CAROL)
        .propose(BOARD, vec![mint(BOARD, 631)], "x".into(), None)
        .match_error("only a member who may propose")?;

    // The definer's members decide.
    let id = propose(&chain, ALICE, BOARD, vec![mint(BOARD, 631)]);
    refused(send(&chain, BOARD, id), &no_authority(BOARD));

    // The definer's answer changes: no action of this service ran, and
    // the new members are the ones that count. Alice's approval does not.
    define(&chain, BOARD, &[CAROL, DAVE], 1);
    refused(send(&chain, BOARD, id), &no_authority(BOARD));
    Wrapper::push_from(&chain, BOB)
        .approve(id)
        .match_error("only a member who may approve")?;
    assert!(Wrapper::push_from(&chain, DAVE).approve(id).get()?);
    ok(send(&chain, BOARD, id));
    assert_eq!(issuer_of(&chain, 631), Some(BOARD));

    // The registry is told when anybody says the answer changed.
    assert_eq!(queries::roles_of(&chain, DAVE), vec![]);
    Wrapper::push_from(&chain, ASKER).refresh(BOARD).get()?;
    assert_eq!(
        queries::roles_of(&chain, DAVE),
        vec![("board".to_string(), "approve".to_string())]
    );
    assert_eq!(queries::roles_of(&chain, ALICE), vec![]);
    let events = told(&chain);
    assert!(events.iter().any(|(event, _)| matches!(
        event,
        Event::MembersChanged { added, removed, .. }
            if added == &sorted_as_given(&[CAROL, DAVE]) && removed == &sorted_as_given(&[ALICE, BOB])
    )));

    // The members cannot take the record back: not by a proposal of
    // their own (its send fails), nor can anybody else.
    let back = propose(
        &chain,
        CAROL,
        BOARD,
        vec![set_record(BOARD, approvers(&[CAROL]), 1, 1, false)],
    );
    assert!(send(&chain, BOARD, back).error.is_some());
    let undefine = propose(
        &chain,
        CAROL,
        BOARD,
        vec![Wrapper::pack_from(BOARD).setDefiner(BOARD, None)],
    );
    assert!(send(&chain, BOARD, undefine).error.is_some());
    Wrapper::push_from(&chain, DAVE)
        .setDefiner(BOARD, None)
        .match_error("only the definer")?;
    assert_eq!(record_of(&chain, BOARD).unwrap().definer, Some(DEFINER));

    // The definer gives the members back: its answer becomes the list.
    Wrapper::push_from(&chain, DEFINER)
        .setDefiner(BOARD, None)
        .get()?;
    let record = record_of(&chain, BOARD).unwrap();
    assert_eq!(record.definer, None);
    assert_eq!(record.members, approvers(&[CAROL, DAVE]));
    assert_eq!((record.needed, record.control), (1, 1));
    Ok(())
}

fn sorted_as_given(accounts: &[AccountNumber]) -> Vec<u64> {
    accounts.iter().map(|a| a.value).collect()
}

// ---- events -------------------------------------------------------------------------

// FAULT: a proposal's events reach somebody who is not a member, or do
// not reach the members; or one of them is not emitted.
#[psibase::test_case(packages("MultiAuth", "TestDefiner", "AuthSig", "AuthDelegate", "Nft"))]
fn a_proposals_events_go_to_the_members_and_nobody_else(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    board_of_three(&chain);
    told(&chain);
    let id = propose(&chain, ALICE, BOARD, vec![mint(BOARD, 641)]);
    Wrapper::push_from(&chain, BOB).approve(id).get()?;
    ok(send(&chain, BOARD, id));
    let second = propose(&chain, ALICE, BOARD, vec![mint(BOARD, 642)]);
    Wrapper::push_from(&chain, ALICE).withdraw(second).get()?;
    let events = told(&chain);
    let readers = sorted(&[ALICE, BOB, CAROL, BOARD]);
    for (_, to) in &events {
        assert_eq!(to, &readers);
    }
    let (account, alice, bob) = (BOARD.value, ALICE.value, BOB.value);
    assert_eq!(
        events.into_iter().map(|(e, _)| e).collect::<Vec<_>>(),
        vec![
            Event::Proposed {
                id,
                account,
                actor: alice
            },
            Event::Approved {
                id,
                account,
                actor: bob
            },
            Event::Sent {
                id,
                account,
                actor: 0
            },
            Event::Proposed {
                id: second,
                account,
                actor: alice
            },
            Event::Withdrawn {
                id: second,
                account,
                actor: alice
            },
        ]
    );
    Ok(())
}
