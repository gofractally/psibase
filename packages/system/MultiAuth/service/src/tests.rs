//! `auth-multi` on a tester chain. Each test names the fault of the
//! implementation it is there to catch.

#![allow(non_snake_case)]

mod billing;
mod demo;
mod invites;
mod queries;
mod story;

use crate::events::Event;
use crate::tables::{Closed, ClosedTable, Member, Proposal, ProposalTable, Record, RecordTable};
use crate::{Wrapper, APPROVE, DEFAULT_LIFETIME, PROPOSE, VIEW};
use crate::{EXECUTED, EXPIRED, MAX_CLOSED, MAX_OPEN, MIN_LIFETIME, REJECTED, WITHDRAWN};
use auth_multi_core::ui::{AuthMultiUi, MemberLevel, Method};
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
            accounts::Wrapper::pack_from(name).setAuthServ(auth_sig::SERVICE),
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

/// The key an account is put under this service with, before anybody
/// has accepted (`role_over`). No member of anything once that is done.
pub fn first_key() -> SigningKey {
    key(200)
}

/// `person` accepts the invite of `account`: unsigned where its auth
/// service takes that (auth-any), otherwise signed with every key the
/// tests give an account, and the first key (a person that is itself an
/// account under this service, or owned by one, answers to those). At
/// most `MAX_CLAIMS` of them.
pub fn accept_invite(chain: &Chain, person: AccountNumber, account: AccountNumber) {
    let accept = || vec![Wrapper::pack_from(person).acceptInvite(account)];
    if push(chain, accept(), &[]).error.is_none() {
        return;
    }
    let keys = [
        first_key(),
        key(1),
        key(2),
        key(3),
        key(4),
        key(5),
        key(6),
        key(9),
    ];
    ok(push(chain, accept(), &keys.iter().collect::<Vec<_>>()));
}

pub fn invites_of(members: &[Member]) -> Vec<crate::Invite> {
    members
        .iter()
        .filter_map(|member| {
            member.account.map(|person| crate::Invite {
                person,
                level: member.level,
                label: member.label.clone(),
            })
        })
        .collect()
}

/// Puts an account that exists (on auth-any) under auth-multi with these
/// members, THE WAY A PERSON BECOMES A MEMBER: its record with one key
/// (`first_key`) and the service; the account invites every member that
/// is an account; each accepts; then the record is set to `members` as
/// they are given (the key leaves, the keys named come in), with the
/// numbers asked.
///
/// The record was then set `2 + (the members that are accounts)` times.
pub fn role_over(
    chain: &Chain,
    name: AccountNumber,
    members: Vec<Member>,
    needed: u8,
    control: u8,
    public: bool,
) {
    let first = first_key();
    ok(push(
        chain,
        vec![
            set_record(name, vec![key_member(&first, "")], 1, 1, false),
            accounts::Wrapper::pack_from(name).setAuthServ(Wrapper::SERVICE),
        ],
        &[],
    ));
    let invites = invites_of(&members);
    if !invites.is_empty() {
        ok(push(
            chain,
            vec![Wrapper::pack_from(name).inviteMembers(name, invites.clone())],
            &[&first],
        ));
        for invite in &invites {
            accept_invite(chain, invite.person, name);
        }
    }
    ok(push(
        chain,
        vec![set_record(name, members, needed, control, public)],
        &[&first],
    ));
}

/// The same for a new account.
pub fn role_with(
    chain: &Chain,
    name: AccountNumber,
    members: Vec<Member>,
    needed: u8,
    control: u8,
    public: bool,
) {
    chain.new_account(name).unwrap();
    role_over(chain, name, members, needed, control, public);
}

/// The account invites `people` by a proposal of `proposer` that
/// `approver` approves, and each of them accepts.
pub fn invite_by_proposal(
    chain: &Chain,
    account: AccountNumber,
    proposer: AccountNumber,
    approver: AccountNumber,
    people: Vec<Member>,
) {
    let id = propose(
        chain,
        proposer,
        account,
        vec![Wrapper::pack_from(account).inviteMembers(account, invites_of(&people))],
    );
    ok(push(chain, approve_and_send(approver, id), &[]));
    for member in &people {
        accept_invite(chain, member.account.unwrap(), account);
    }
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

/// THE SEND: `by` sends `sendPreApproved(id)` as itself, in a
/// transaction of its own (with no key: the tests' people are on
/// auth-any unless a test gives them keys, and then it signs its own
/// `push`). Whoever sends pays; the authority is the proposal's
/// approvals; who may send is who may propose.
pub fn send(chain: &Chain, by: AccountNumber, id: u64) -> TransactionTrace {
    push(chain, vec![Wrapper::pack_from(by).sendPreApproved(id)], &[])
}

/// What the member whose approval completes a proposal sends: the
/// approval and the send, one transaction.
pub fn approve_and_send(by: AccountNumber, id: u64) -> Vec<Action> {
    vec![
        Wrapper::pack_from(by).approve(id),
        Wrapper::pack_from(by).sendPreApproved(id),
    ]
}

/// What a send is refused with while the approvals are not there.
pub fn not_approved(have: usize, needed: usize) -> String {
    format!("proposal is not approved: {have} of {needed} approvals")
}

/// What a send is refused with to somebody who is no member of the
/// proposal's account (and to the account itself), whatever the proposal
/// is; and to a member who may only view.
pub const NOT_SENDER: &str = "only a member who may propose or approve may send";
pub const ONLY_VIEW: &str = "you can view this account but not act for it";

/// What a transaction of an account under this service is refused with
/// when its claims do not satisfy enough members: with no claim, always.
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
    // Whichever member sends it: bob with that key, carol with her own
    // (her sending it is no approval).
    refused(
        push(
            &chain,
            vec![Wrapper::pack_from(BOB).sendPreApproved(id)],
            &[&shared],
        ),
        &not_approved(1, 2),
    );
    refused(
        push(
            &chain,
            vec![Wrapper::pack_from(CAROL).sendPreApproved(id)],
            &[&other],
        ),
        &not_approved(1, 2),
    );
    assert_eq!(issuer_of(&chain, 505), None);
    // Carol's own key is a second one: her approval and the send, in her
    // one transaction.
    ok(push(&chain, approve_and_send(CAROL, id), &[&other]));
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
    // Its sending it is no approval either.
    let bob_sends = || {
        push(
            &chain,
            vec![Wrapper::pack_from(BOB).sendPreApproved(id)],
            &[&b],
        )
    };
    refused(bob_sends(), &not_approved(0, 1));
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
    // The approver does, and then it is sent: by the proposer here, who
    // pays for that and decides nothing.
    ok(push(
        &chain,
        vec![Wrapper::pack_from(ALICE).approve(id)],
        &[&a],
    ));
    ok(bob_sends());
    assert_eq!(issuer_of(&chain, 512), Some(BOARD));
    Ok(())
}

// ---- propose, approve, the send ---------------------------------------------

// FAULT: the last approval runs the actions itself (no separate send
// exists, so a send that fails eats the approval); or the send is the
// account's to push and is refused to the member whose approval
// completed it; or the actions run as the sender, not as the account; or
// the account's auth service is asked for a key the send does not have;
// or a sent proposal can be sent again.
#[psibase::test_case(packages("MultiAuth", "TestDefiner", "AuthSig", "AuthDelegate", "Nft"))]
fn a_proposal_is_sent_once_as_the_account_by_a_transaction_of_whoever_sends_it(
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
    // One of two: a member's send is refused for what it lacks.
    refused(send(&chain, ALICE, id), &not_approved(1, 2));

    // Bob's approval completes it, and still nothing has run.
    assert!(Wrapper::push_from(&chain, BOB).approve(id).get()?);
    assert_eq!(issuer_of(&chain, 701), None);
    assert!(stored(&chain, id).is_some());

    // The send: bob's action, in a transaction of bob's own. The board
    // sends nothing and its auth service is asked nothing (the one
    // question is bob's auth service's, about bob); what ran is the
    // board's actions.
    let trace = send(&chain, BOB, id);
    assert_eq!(asked(&trace), 1);
    assert_eq!(called(&trace, Wrapper::SERVICE, "checkAuthSys"), vec![]);
    assert_eq!(
        called(&trace, Wrapper::SERVICE, "sendPreApproved"),
        vec![BOB]
    );
    assert_eq!(called(&trace, nft::SERVICE, "mint"), vec![BOARD, BOARD]);
    ok(trace);
    assert_eq!(issuer_of(&chain, 701), Some(BOARD));
    assert_eq!(issuer_of(&chain, 702), Some(BOARD));
    assert!(stored(&chain, id).is_none());
    // How it ended says who sent it.
    let ended = closed(&chain, BOARD, id).unwrap();
    assert_eq!((ended.outcome, ended.by), (EXECUTED, BOB));
    assert_eq!(
        ended.approvals.iter().map(|a| a.member).collect::<Vec<_>>(),
        vec![ALICE, BOB]
    );

    // Once, whoever sends it.
    for who in [BOB, ALICE, ASKER] {
        refused(send(&chain, who, id), "no such proposal");
    }
    Wrapper::push_from(&chain, CAROL)
        .approve(id)
        .match_error("no such proposal")?;

    // One approval needed: the proposal still waits for its send.
    let solo = account!("solo");
    role_with(
        &chain,
        solo,
        vec![member(ALICE, APPROVE), member(BOB, PROPOSE)],
        1,
        1,
        false,
    );
    let id = propose(&chain, ALICE, solo, vec![mint(solo, 703)]);
    assert_eq!(issuer_of(&chain, 703), None);
    // A member who approves nothing there sends it (and pays): it runs
    // as the account all the same.
    let trace = send(&chain, BOB, id);
    assert_eq!(called(&trace, nft::SERVICE, "mint"), vec![solo]);
    ok(trace);
    assert_eq!(issuer_of(&chain, 703), Some(solo));
    assert_eq!(closed(&chain, solo, id).unwrap().by, BOB);
    Ok(())
}

// FAULT: sendPreApproved runs a proposal that is not approved, is not
// there, or has expired, for a member who approved it or one who has
// not; or it tells those who may not send (somebody who is no member,
// with a key and with none; the account itself with the keys of enough
// members) how the proposal stands; or what a member that is itself an
// account sends for another account runs as the sender.
#[psibase::test_case(packages("MultiAuth", "TestDefiner", "AuthSig", "AuthDelegate", "Nft"))]
fn the_send_is_refused_for_what_is_not_approved_known_or_in_time(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let [a, b, c, d] = four_keyed(&chain);
    role(&chain, BOARD, &[ALICE, BOB, CAROL], 2);
    let sent_by = |who: AccountNumber, keys: &[&SigningKey], id: u64| {
        push(
            &chain,
            vec![Wrapper::pack_from(who).sendPreApproved(id)],
            keys,
        )
    };
    // Those who may send: alice, who approved it (her proposal); bob and
    // carol, who have not (bob approves it further down).
    let refused_to_members = |id: u64, text: &str| {
        refused(sent_by(ALICE, &[&a], id), text);
        refused(sent_by(BOB, &[&b], id), text);
        refused(sent_by(CAROL, &[&c], id), text);
    };
    // Those who may not.
    let refused_to_others = |id: u64, text: &str| {
        refused(sent_by(DAVE, &[&d], id), text);
        refused(sent_by(ASKER, &[], id), text);
        refused(sent_by(BOARD, &[&a, &b], id), text);
    };
    ok(push(
        &chain,
        vec![Wrapper::pack_from(ALICE).propose(
            BOARD,
            vec![mint(BOARD, 711)],
            "soon".into(),
            Some(MIN_LIFETIME),
        )],
        &[&a],
    ));
    let id = 1;
    assert_eq!(stored(&chain, id).unwrap().account, BOARD);

    // Not approved: the members are told so; the others, that it is not
    // theirs to send.
    refused_to_members(id, &not_approved(1, 2));
    refused_to_others(id, NOT_SENDER);
    // Unknown, to everybody.
    refused_to_members(99, "no such proposal");
    refused_to_others(99, "no such proposal");
    assert_eq!(issuer_of(&chain, 711), None);

    // Approved, then expired before it is sent.
    ok(push(
        &chain,
        vec![Wrapper::pack_from(BOB).approve(id)],
        &[&b],
    ));
    chain.start_block_after(MicroSeconds::from_ticks(
        (MIN_LIFETIME as i64 + 5) * 1_000_000,
    ));
    refused_to_members(id, "proposal expired");
    refused_to_others(id, NOT_SENDER);
    assert_eq!(issuer_of(&chain, 711), None);
    assert_eq!(stored(&chain, id).unwrap().approvals.len(), 2);

    // Another account's approved proposal, sent by the board, which may
    // propose there (signed by two of the board's members: the board
    // pays): it runs as the account it is of, never as the sender.
    let other = account!("other");
    role_with(
        &chain,
        other,
        vec![member(ALICE, APPROVE), member(BOARD, PROPOSE)],
        1,
        1,
        false,
    );
    ok(push(
        &chain,
        vec![Wrapper::pack_from(ALICE).propose(other, vec![mint(other, 712)], "x".into(), None)],
        &[&a],
    ));
    let theirs = 2;
    assert_eq!(stored(&chain, theirs).unwrap().account, other);
    let trace = sent_by(BOARD, &[&a, &b], theirs);
    assert_eq!(called(&trace, nft::SERVICE, "mint"), vec![other]);
    ok(trace);
    assert_eq!(issuer_of(&chain, 712), Some(other));
    assert_eq!(closed(&chain, other, theirs).unwrap().by, BOARD);
    Ok(())
}

// FAULT: anybody may send what is approved (somebody who is no member
// picks the moment the account acts, and puts actions of their own around
// the account's in one transaction); or a member who may only view may;
// or the account itself may; or the send is kept to those who approved
// it, or to those who may approve (a member who may propose, or an
// approver who has not approved, cannot send what the others approved);
// or who may send is not read from the account's people as they are now
// (the proposer of a proposal keeps its send after being made a viewer);
// or those who may not send are told how the proposal stands.
#[psibase::test_case(packages("MultiAuth", "TestDefiner", "AuthSig", "AuthDelegate", "Nft"))]
fn who_may_propose_may_send_whoever_approved_and_nobody_else_may(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let [a, b, c, d] = four_keyed(&chain);
    let e = key(7);
    keyed_account(&chain, ERIN, &e);
    // One approval sends. Alice and bob approve, carol proposes, dave
    // views; erin (with a key) and the asker (with none) are no members.
    let people = |carol: u8, dave: u8| {
        vec![
            member(ALICE, APPROVE),
            member(BOB, APPROVE),
            member(CAROL, carol),
            member(DAVE, dave),
        ]
    };
    role_with(&chain, BOARD, people(PROPOSE, VIEW), 1, 1, false);
    let sent_by = |who: AccountNumber, keys: &[&SigningKey], id: u64| {
        push(
            &chain,
            vec![Wrapper::pack_from(who).sendPreApproved(id)],
            keys,
        )
    };
    let proposed_by = |who: AccountNumber, key: &SigningKey, nft: u32| -> u64 {
        ok(push(
            &chain,
            vec![Wrapper::pack_from(who).propose(BOARD, vec![mint(BOARD, nft)], "x".into(), None)],
            &[key],
        ));
        chain
            .open::<_, ProposalTable>()
            .get_index_by_account()
            .range((BOARD, 0)..=(BOARD, u64::MAX))
            .last()
            .unwrap()
            .id
    };
    let approved_by = |approvals: &[crate::tables::Approval]| -> Vec<AccountNumber> {
        approvals.iter().map(|a| a.member).collect()
    };
    // What a refused send leaves: the proposal as it was, approved by
    // alice and ready, and nothing run.
    let still_ready = |id: u64, nft: u32| {
        assert_eq!(
            approved_by(&stored(&chain, id).unwrap().approvals),
            vec![ALICE]
        );
        assert!(closed(&chain, BOARD, id).is_none());
        assert_eq!(issuer_of(&chain, nft), None);
    };

    // Alice's proposal has the one approval it needs, hers: it is ready.
    let first = proposed_by(ALICE, &a, 741);

    // Somebody who is no member: with no key, with a key of their own,
    // and with an action of their own in front of the send in one
    // transaction (what an outsider's send would be for).
    refused(sent_by(ASKER, &[], first), NOT_SENDER);
    still_ready(first, 741);
    refused(sent_by(ERIN, &[&e], first), NOT_SENDER);
    still_ready(first, 741);
    refused(
        push(
            &chain,
            vec![
                mint(ASKER, 749),
                Wrapper::pack_from(ASKER).sendPreApproved(first),
            ],
            &[],
        ),
        NOT_SENDER,
    );
    assert_eq!(issuer_of(&chain, 749), None);
    still_ready(first, 741);
    // A member who may only view: in the words a viewer who proposes is
    // told.
    refused(sent_by(DAVE, &[&d], first), ONLY_VIEW);
    still_ready(first, 741);
    // The account itself, by the key of one member (enough for an
    // ordinary action of its own): it is no member of itself.
    refused(sent_by(BOARD, &[&a], first), NOT_SENDER);
    still_ready(first, 741);

    // A member who may propose, and approves nothing, sends it: it runs
    // as the account, and her send was no approval.
    let trace = sent_by(CAROL, &[&c], first);
    assert_eq!(called(&trace, nft::SERVICE, "mint"), vec![BOARD]);
    ok(trace);
    assert_eq!(issuer_of(&chain, 741), Some(BOARD));
    let ended = closed(&chain, BOARD, first).unwrap();
    assert_eq!((ended.outcome, ended.by), (EXECUTED, CAROL));
    assert_eq!(approved_by(&ended.approvals), vec![ALICE]);

    // An approver who has not approved it sends the next.
    let second = proposed_by(ALICE, &a, 742);
    ok(sent_by(BOB, &[&b], second));
    assert_eq!(issuer_of(&chain, 742), Some(BOARD));
    let ended = closed(&chain, BOARD, second).unwrap();
    assert_eq!((ended.outcome, ended.by), (EXECUTED, BOB));
    assert_eq!(approved_by(&ended.approvals), vec![ALICE]);

    // Those who may not send are told that, and nothing of how the
    // proposal stands: one that lacks its approval (carol's own: a
    // proposer's carries none) is refused to them in the same words,
    // and to carol for what it lacks. One there is not, is not there.
    let third = proposed_by(CAROL, &c, 743);
    refused(sent_by(ASKER, &[], third), NOT_SENDER);
    refused(sent_by(DAVE, &[&d], third), ONLY_VIEW);
    refused(sent_by(CAROL, &[&c], third), &not_approved(0, 1));
    refused(sent_by(ASKER, &[], 99), "no such proposal");
    refused(sent_by(DAVE, &[&d], 99), "no such proposal");

    // WHO MAY SEND IS WHO MAY PROPOSE NOW. The board changes its people
    // (alice's key is enough: one approval changes control here): dave
    // proposes, carol views. Alice approves carol's proposal.
    ok(push(
        &chain,
        vec![set_record(BOARD, people(VIEW, PROPOSE), 1, 1, false)],
        &[&a],
    ));
    ok(push(
        &chain,
        vec![Wrapper::pack_from(ALICE).approve(third)],
        &[&a],
    ));
    // Carol proposed it, and views now: not hers to send.
    refused(sent_by(CAROL, &[&c], third), ONLY_VIEW);
    still_ready(third, 743);
    // Dave, who could not, can.
    ok(sent_by(DAVE, &[&d], third));
    assert_eq!(issuer_of(&chain, 743), Some(BOARD));
    assert_eq!(closed(&chain, BOARD, third).unwrap().by, DAVE);
    Ok(())
}

// FAULT: checkAuthSys accepts a transaction of the account that carries
// no key because it is, begins with or contains the send of an approved
// proposal (or because such a proposal exists): the account would be the
// one billed for a transaction anybody can push, and other actions could
// ride along with no approval at all.
#[psibase::test_case(packages("MultiAuth", "TestDefiner", "AuthSig", "AuthDelegate", "Nft"))]
fn a_transaction_of_the_account_with_no_key_is_refused_whatever_it_carries(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    board_of_three(&chain);
    let no = no_authority(BOARD);
    let send_of = |id: u64| Wrapper::pack_from(BOARD).sendPreApproved(id);
    let alone = |action: Action| push(&chain, vec![action], &[]);

    // Nothing approved: no proposal at all, then one that is one short.
    refused(alone(send_of(1)), &no);
    let first = propose(&chain, ALICE, BOARD, vec![mint(BOARD, 721)]);
    assert_eq!(first, 1);
    refused(alone(send_of(first)), &no);

    // Approved, two of them: the account's send of one, alone, is
    // refused the same.
    let second = propose(&chain, ALICE, BOARD, vec![mint(BOARD, 722)]);
    assert!(Wrapper::push_from(&chain, BOB).approve(first).get()?);
    assert!(Wrapper::push_from(&chain, BOB).approve(second).get()?);
    refused(alone(send_of(first)), &no);
    refused(alone(send_of(second)), &no);
    // Any other action, alone.
    refused(alone(mint(BOARD, 723)), &no);
    refused(alone(Wrapper::pack_from(BOARD).refresh(BOARD)), &no);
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
    // Somebody else's action first, then the account's send.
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

    // A person sends them, as themselves: both in one transaction here.
    ok(push(
        &chain,
        vec![
            Wrapper::pack_from(CAROL).sendPreApproved(first),
            Wrapper::pack_from(CAROL).sendPreApproved(second),
        ],
        &[],
    ));
    assert_eq!(issuer_of(&chain, 721), Some(BOARD));
    assert_eq!(issuer_of(&chain, 722), Some(BOARD));
    Ok(())
}

// FAULT: the node's check before it runs a transaction
// (transact::checkFirstAuth, which a node's push path asks and the
// tester's push does not) still lets the account's send in with no key
// when something is approved: a transaction nobody signed for, queued at
// the account's cost; or it refuses the send of a person.
#[psibase::test_case(packages("MultiAuth", "TestDefiner", "AuthSig", "AuthDelegate", "Nft"))]
fn the_nodes_first_check_refuses_the_accounts_send_and_takes_a_persons(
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
    let the_accounts = || vec![Wrapper::pack_from(BOARD).sendPreApproved(id)];
    // One of two approvals: not let in.
    refused(first_check(the_accounts()), &no_authority(BOARD));
    // Approved: not let in either, and no other first action is.
    assert!(Wrapper::push_from(&chain, BOB).approve(id).get()?);
    refused(first_check(the_accounts()), &no_authority(BOARD));
    refused(first_check(vec![mint(BOARD, 726)]), &no_authority(BOARD));
    // A person's is, like any action of theirs: the send alone, and the
    // approval with the send behind it.
    ok(first_check(vec![
        Wrapper::pack_from(BOB).sendPreApproved(id)
    ]));
    ok(first_check(approve_and_send(CAROL, id)));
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
    // (refused by the action that failed, in its own words: the send
    // itself was let in)
    refused(send(&chain, BOB, id), "NFT ID already taken");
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
    ok(send(&chain, BOB, long));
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

/// The events of one family since the last call, each with who it was
/// sent to (sorted).
pub type ToldOf<E> = Vec<(E, Vec<u64>)>;

/// EVERY EVENT OF AUTH-MULTI SINCE THE LAST CALL, each with who it was
/// sent to (sorted), in the order it was emitted within its family. The
/// service emits two families: the proposals' and the members' steps
/// (`events::Event`, indices 0 to 6) and what a page holds, whole
/// (`auth_multi_core::ui::AuthMultiUi`, indices 7 and up). This is the
/// one place the tests read them: an event of the service that neither
/// family decodes fails here, and none is left out.
pub fn told_both(chain: &Chain) -> (ToldOf<Event>, ToldOf<AuthMultiUi>) {
    use psibase::UiEvents;
    chain.finish_block();
    let (mut steps, mut whole) = (Vec::new(), Vec::new());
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
        let ui = 1u64
            .checked_shl(index.into())
            .and_then(|bit| AuthMultiUi::decode(bit, data));
        match (Event::from_data(index, data), ui) {
            (Some(event), None) => steps.push((event, readers)),
            (None, Some(event)) => whole.push((event, readers)),
            (None, None) => panic!(
                "an event of auth-multi that is of neither of its families: index {index}, sent to {readers:?}"
            ),
            (Some(step), Some(ui)) => {
                panic!("index {index} is read by both families: {step:?} and {ui:?}")
            }
        }
    }
    (steps, whole)
}

/// The proposals' and the members' steps since the last call
/// (`events::Event`), with their readers. What the pages were told whole
/// in the same steps is read with them (`told_both`) and not returned.
pub fn told(chain: &Chain) -> ToldOf<Event> {
    told_both(chain).0
}

fn sorted(accounts: &[AccountNumber]) -> Vec<u64> {
    let mut list: Vec<u64> = accounts.iter().map(|a| a.value).collect();
    list.sort();
    list
}

/// A record as the pages are told it whole: its members that are
/// accounts in the record's order, no keys, not public.
fn record_changed(
    account: AccountNumber,
    members: &[(AccountNumber, u8)],
    needed: u8,
    control: u8,
) -> AuthMultiUi {
    AuthMultiUi::RecordChanged {
        account,
        members: psio::pssz::BoundedList(
            members
                .iter()
                .map(|(account, level)| MemberLevel {
                    account: *account,
                    level: *level,
                })
                .collect(),
        ),
        keys: 0,
        needed,
        control,
        public: false,
    }
}

/// Of what the pages were told: the records, and who was told they are
/// out.
fn of_the_record(whole: &ToldOf<AuthMultiUi>) -> ToldOf<AuthMultiUi> {
    whole
        .iter()
        .filter(|(event, _)| matches!(event, AuthMultiUi::RecordChanged { .. }))
        .cloned()
        .collect()
}

fn of_the_removed(whole: &ToldOf<AuthMultiUi>) -> ToldOf<AuthMultiUi> {
    whole
        .iter()
        .filter(|(event, _)| matches!(event, AuthMultiUi::Removed { .. }))
        .cloned()
        .collect()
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

    // The board invites dave (carol proposes, bob approves), who accepts:
    // the record adds nobody who has not.
    invite_by_proposal(&chain, BOARD, CAROL, BOB, vec![member(DAVE, APPROVE)]);
    let (steps, whole) = told_both(&chain);
    assert!(steps.iter().any(|(event, readers)| {
        matches!(event, Event::MembersChanged { added, removed, changed, .. }
            if added == &vec![DAVE.value] && removed.is_empty() && changed.is_empty())
            && readers == &sorted(&[ALICE, BOB, CAROL, DAVE, BOARD])
    }));
    // The pages' family, of the same step: the record with dave in it,
    // to the four who are in it and the account; nobody is told they are
    // out.
    assert_eq!(
        of_the_record(&whole),
        vec![(
            record_changed(
                BOARD,
                &[
                    (ALICE, APPROVE),
                    (BOB, APPROVE),
                    (CAROL, APPROVE),
                    (DAVE, APPROVE)
                ],
                2,
                2
            ),
            sorted(&[ALICE, BOB, CAROL, DAVE, BOARD])
        )]
    );
    assert_eq!(of_the_removed(&whole), vec![]);
    // Then (carol proposes, bob approves) it takes alice out and makes
    // carol a viewer.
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
    ok(send(&chain, BOB, change));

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
    let (events, whole) = told_both(&chain);
    let change_event = events
        .iter()
        .find(|(event, _)| matches!(event, Event::MembersChanged { .. }))
        .expect("a members-changed event");
    assert_eq!(
        change_event.0,
        Event::MembersChanged {
            account: BOARD.value,
            added: vec![],
            removed: vec![ALICE.value],
            changed: vec![CAROL.value],
        }
    );
    assert_eq!(change_event.1, sorted(&[ALICE, BOB, CAROL, DAVE, BOARD]));
    // The pages' family, of the same change. Alice, who is out, is told
    // that, she alone, and is not told the record; the record as it is
    // now goes to who is in it now and to the account, and to nobody
    // else.
    assert_eq!(
        of_the_removed(&whole),
        vec![(AuthMultiUi::Removed { account: BOARD }, sorted(&[ALICE]))]
    );
    assert_eq!(
        of_the_record(&whole),
        vec![(
            record_changed(
                BOARD,
                &[(BOB, APPROVE), (DAVE, APPROVE), (CAROL, VIEW)],
                2,
                2
            ),
            sorted(&[BOB, CAROL, DAVE, BOARD])
        )]
    );

    // Alice is back (invited again, and accepts): her old approval does
    // not come back with her.
    invite_by_proposal(&chain, BOARD, BOB, DAVE, vec![member(ALICE, APPROVE)]);
    assert!(stored(&chain, payment).unwrap().approvals.is_empty());
    assert!(!Wrapper::push_from(&chain, BOB).approve(payment).get()?);
    refused(send(&chain, BOB, payment), &not_approved(1, 2));
    assert!(Wrapper::push_from(&chain, ALICE).approve(payment).get()?);
    ok(send(&chain, ALICE, payment));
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
            vec![accounts::Wrapper::pack_from(BOARD).setAuthServ(account!("auth-any"))],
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
    // whichever member sends it: alice with her key (which alone sends
    // an ordinary action as the board), bob with his.
    for (who, key) in [(ALICE, &a), (BOB, &b)] {
        refused(
            push(
                &chain,
                vec![Wrapper::pack_from(who).sendPreApproved(change)],
                &[key],
            ),
            &not_approved(1, 2),
        );
    }
    // The board itself, by alice's key, sends none of its own proposals
    // (it is no member of itself), and somebody with no key neither.
    for (who, keys) in [(BOARD, vec![&a]), (ASKER, vec![])] {
        refused(
            push(
                &chain,
                vec![Wrapper::pack_from(who).sendPreApproved(change)],
                &keys,
            ),
            NOT_SENDER,
        );
    }
    // while an ordinary proposal goes with one.
    ok(push(
        &chain,
        vec![Wrapper::pack_from(ALICE).propose(BOARD, vec![mint(BOARD, 772)], "pay".into(), None)],
        &[&a],
    ));
    ok(push(
        &chain,
        vec![Wrapper::pack_from(BOB).sendPreApproved(2)],
        &[&b],
    ));
    assert_eq!(issuer_of(&chain, 772), Some(BOARD));
    assert_eq!(record_of(&chain, BOARD).unwrap(), before);

    // The second approval: now the change is sent (bob's approval and
    // the send, his one transaction), and it holds.
    ok(push(&chain, approve_and_send(BOB, change), &[&b]));
    let after = record_of(&chain, BOARD).unwrap();
    assert_eq!(after.members, approvers(&[ALICE]));
    assert_eq!(
        (after.needed, after.control, after.changes),
        (1, 1, before.changes + 1)
    );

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
            vec![accounts::Wrapper::pack_from(fresh).setAuthServ(Wrapper::SERVICE)],
            &[],
        ),
        "setRecord first",
    );
    // An account is no member by being named: with a key that could act,
    // too, and whatever the level.
    let k = key(9);
    refused(
        set(
            vec![key_member(&k, "hardware key"), member(ALICE, VIEW)],
            1,
            1,
        ),
        "alice is not a member: invite them",
    );
    assert!(record_of(&chain, fresh).is_none());
    // A key member acts on the direct path.
    ok(set(vec![key_member(&k, "hardware key")], 1, 1));
    ok(push(
        &chain,
        vec![accounts::Wrapper::pack_from(fresh).setAuthServ(Wrapper::SERVICE)],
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
            accounts::Wrapper::pack_from(name).setAuthServ(auth_delegate::SERVICE),
        ],
        &[],
    ));
}

// FAULT: a shared account that owns another through auth-delg is asked
// about the owned account's action with no action named, and counts it at
// `needed`: one member changes the owned account's auth service, which
// the team's record says takes `control` approvals
// (gofractally/psibase#2666).
// (Issue 2666, the delegate graph: the line marked RED fails at
// d0cc2ccd7c.)
#[psibase::test_case(packages("MultiAuth", "TestDefiner", "AuthSig", "AuthDelegate", "Nft"))]
fn an_owned_accounts_control_action_needs_the_owning_teams_control_approvals(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let [a, b, c, _d] = four_keyed(&chain);
    let team = account!("ownsteam");
    role_with(&chain, team, approvers(&[ALICE, BOB, CAROL]), 1, 3, false);
    let app = account!("teamsapp");
    owned_account(&chain, app, team);
    let auth_of_app = || {
        accounts::Wrapper::push(&chain)
            .getAuthOf(app)
            .get()
            .unwrap()
    };
    let leave = || accounts::Wrapper::pack_from(app).setAuthServ(account!("auth-any"));

    // Sent as the owned account, with one member's key: refused.
    refused(push(&chain, vec![leave()], &[&a]), &no_authority(app));
    // Run as the owned account by one member (alice's own runAs is her
    // key's to send): the team does not stand behind it. RED at
    // d0cc2ccd7c.
    refused(
        push(
            &chain,
            vec![transact::Wrapper::pack_from(ALICE).runAs(leave(), Vec::new())],
            &[&a],
        ),
        "runAs: caller is not authorized",
    );
    assert_eq!(auth_of_app(), auth_delegate::SERVICE);
    // A routine action of the owned account is one member's to run.
    ok(push(
        &chain,
        vec![transact::Wrapper::pack_from(ALICE).runAs(mint(app, 701), Vec::new())],
        &[&a],
    ));
    assert_eq!(issuer_of(&chain, 701), Some(app));
    // With the control approvals, sent as the owned account: done.
    ok(push(&chain, vec![leave()], &[&a, &b, &c]));
    assert_eq!(auth_of_app(), account!("auth-any"));
    Ok(())
}

// FAULT: a shared account that accepted a staged transaction (with the
// `needed` approvals: accepting is a routine action) stands for the
// accounts it owns whatever the action staged: one member changes an owned
// account's auth service by staging it. Or the opposite fault: its
// acceptance counts for nothing, and a team stages no routine action of
// an account it owns (gofractally/psibase#2666).
#[psibase::test_case(packages(
    "MultiAuth",
    "TestDefiner",
    "AuthSig",
    "AuthDelegate",
    "Nft",
    "StagedTx"
))]
fn a_teams_acceptance_of_a_staged_transaction_is_worth_what_needed_may_do(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    use psibase::services::staged_tx;
    let [a, _b, _c, _d] = four_keyed(&chain);
    let team = account!("stageteam");
    role_with(&chain, team, approvers(&[ALICE, BOB, CAROL]), 1, 3, false);
    let app = account!("stagedapp");
    owned_account(&chain, app, team);
    let auth_of_app = || {
        accounts::Wrapper::push(&chain)
            .getAuthOf(app)
            .get()
            .unwrap()
    };
    let stage = |action: Action| {
        push(
            &chain,
            vec![staged_tx::Wrapper::pack_from(team).propose(vec![action], true)],
            &[&a],
        )
    };

    // A routine action of the owned account, staged by the team with one
    // member's key: run.
    ok(stage(mint(app, 702)));
    assert_eq!(issuer_of(&chain, 702), Some(app));
    // A change of the owned account's auth service, the same way: staged,
    // perhaps, but not run.
    let _ = stage(accounts::Wrapper::pack_from(app).setAuthServ(account!("auth-any")));
    assert_eq!(auth_of_app(), auth_delegate::SERVICE);
    Ok(())
}

// FAULT: a consent (the `allowedActions` of transact::runAs) is put to
// the account's auth service as a pattern, and a pattern with no method
// named, or no service, is read as an ordinary action. One member, whose
// key is enough for `needed`, consents for the team to "any action of
// accounts" for a service, and the service then changes the team's auth
// service with nobody asked (gofractally/psibase#2666).
#[psibase::test_case(packages("MultiAuth", "TestDefiner", "AuthSig", "AuthDelegate", "Nft"))]
fn a_consent_that_can_cover_a_control_action_needs_the_control_approvals(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    use psibase::services::transact::ServiceMethod;
    let [a, b, c, _d] = four_keyed(&chain);
    let team = account!("consteam");
    role_with(&chain, team, approvers(&[ALICE, BOB, CAROL]), 1, 3, false);
    let auth_of_team = || {
        accounts::Wrapper::push(&chain)
            .getAuthOf(team)
            .get()
            .unwrap()
    };
    let any_of = |service: AccountNumber| ServiceMethod {
        service,
        method: MethodNumber::new(0),
    };
    // alice runs, as the team, a service that sends `action` as the team,
    // and consents for the team to `allowed`.
    let relayed = |action: Action, allowed: ServiceMethod, keys: &[&SigningKey]| {
        push(
            &chain,
            vec![transact::Wrapper::pack_from(ALICE).runAs(
                t_definer::Wrapper::pack_from(team).sendAs(action),
                vec![allowed],
            )],
            keys,
        )
    };
    let leave = || accounts::Wrapper::pack_from(team).setAuthServ(account!("auth-any"));

    // One member: no consent to any action of accounts, nor to any action
    // of any service.
    for allowed in [any_of(accounts::SERVICE), any_of(AccountNumber::new(0))] {
        refused(
            relayed(leave(), allowed, &[&a]),
            "runAs: caller is not authorized",
        );
        assert_eq!(auth_of_team(), Wrapper::SERVICE);
    }
    // One member consents to any action of a service that has no control
    // action, as before.
    ok(relayed(mint(team, 703), any_of(nft::SERVICE), &[&a]));
    assert_eq!(issuer_of(&chain, 703), Some(team));
    let _ = (b, c);
    Ok(())
}

// FAULT: an acceptance of a staged transaction by an account a team owns
// (given with one member's key) outlives that member's key: the response
// is kept with the owned account's auth sequence alone, which a key change
// of a member of its owner does not raise (gofractally/psibase#2671
// through auth-delg and auth-multi).
#[psibase::test_case(packages(
    "MultiAuth",
    "TestDefiner",
    "AuthSig",
    "AuthDelegate",
    "Nft",
    "StagedTx"
))]
fn an_acceptance_by_a_teams_account_ends_when_a_members_key_is_replaced(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    use psibase::services::staged_tx;
    let [a, _b, _c, _d] = four_keyed(&chain);
    open_account(&chain, ERIN);
    let team = account!("keysteam");
    role_with(&chain, team, approvers(&[ALICE, BOB, CAROL]), 1, 3, false);
    let app = account!("keysapp");
    owned_account(&chain, app, team);

    chain.start_block();
    let id = staged_tx::Wrapper::push_from(&chain, ASKER)
        .propose(vec![mint(app, 704), mint(ERIN, 705)], true)
        .get()?;
    let txid = staged_tx::Wrapper::push(&chain)
        .get_staged_tx(id)
        .get()?
        .txid;
    // The owned account accepts, signed with alice's key.
    ok(push(
        &chain,
        vec![staged_tx::Wrapper::pack_from(app).accept(id, txid.clone())],
        &[&a],
    ));
    // alice replaces her key.
    let next = key(77);
    let spec = || auth_sig::KeySpec::of(public(&next).into());
    ok(push(
        &chain,
        vec![auth_sig::Wrapper::pack_from(ALICE).setActive(spec())],
        &[&a],
    ));
    // erin's acceptance is the last one missing, if the owned account's
    // still counted.
    chain.start_block();
    staged_tx::Wrapper::push_from(&chain, ERIN)
        .accept(id, txid)
        .get()?;
    assert_eq!(issuer_of(&chain, 704), None);
    Ok(())
}

// FAULT: a shared account that accepted a staged transaction itself (one
// member's key is enough to accept) hides its members' acceptances: the
// account is among the authorizers, its own word is not enough for a
// control action, and the members who accepted are not counted
// (gofractally/psibase#2666).
#[psibase::test_case(packages(
    "MultiAuth",
    "TestDefiner",
    "AuthSig",
    "AuthDelegate",
    "Nft",
    "StagedTx"
))]
fn a_teams_own_acceptance_does_not_hide_its_members(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    use psibase::services::staged_tx;
    for name in [ALICE, BOB, CAROL, ASKER] {
        open_account(&chain, name);
    }
    // Three members that are accounts, and a key that is a fourth: the
    // key signs for the team itself.
    let k = key(81);
    let team = account!("hideteam");
    let mut members = approvers(&[ALICE, BOB, CAROL]);
    members.push(key_member(&k, "a key"));
    role_with(&chain, team, members, 1, 3, false);
    let auth_of_team = || {
        accounts::Wrapper::push(&chain)
            .getAuthOf(team)
            .get()
            .unwrap()
    };

    chain.start_block();
    let id = staged_tx::Wrapper::push_from(&chain, ASKER)
        .propose(
            vec![accounts::Wrapper::pack_from(team).setAuthServ(account!("auth-any"))],
            true,
        )
        .get()?;
    let txid = staged_tx::Wrapper::push(&chain)
        .get_staged_tx(id)
        .get()?
        .txid;
    // The team accepts, signed with the key (one approval is enough to
    // accept), then each member that is an account does.
    ok(push(
        &chain,
        vec![staged_tx::Wrapper::pack_from(team).accept(id, txid.clone())],
        &[&k],
    ));
    for accepter in [ALICE, BOB] {
        chain.start_block();
        staged_tx::Wrapper::push_from(&chain, accepter)
            .accept(id, txid.clone())
            .get()?;
        assert_eq!(auth_of_team(), Wrapper::SERVICE);
    }
    chain.start_block();
    staged_tx::Wrapper::push_from(&chain, CAROL)
        .accept(id, txid)
        .get()?;
    assert_eq!(auth_of_team(), account!("auth-any"));
    Ok(())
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
    // (x accepts while y still answers to its first key.)
    role_over(&chain, y, approvers(&[x]), 1, 1, false);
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
    role_over(&chain, w, approvers(&[z]), 1, 1, false);
    let trace = push(&chain, vec![mint(w, 608)], &[&a]);
    // transact asks w; w asks auth-delg about z; auth-delg asks w: no.
    assert_eq!(asked(&trace), 3);
    refused(trace, &no_authority(w));
    assert_eq!(issuer_of(&chain, 608), None);
    Ok(())
}

// FAULT: an account that is a member cannot act for the account it is a
// member of through its own proposal (the approval of an account that
// acts by a send of one of its own members is not counted, or cannot be
// given).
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
    refused(send(&chain, DAVE, payment), &not_approved(1, 2));

    // Bob completes the LLC's agreement; its send (bob's transaction) is
    // the LLC's approval at the union.
    assert!(Wrapper::push_from(&chain, BOB).approve(agree).get()?);
    ok(send(&chain, BOB, agree));
    let waiting = stored(&chain, payment).unwrap();
    assert_eq!(
        waiting
            .approvals
            .iter()
            .map(|a| a.member)
            .collect::<Vec<_>>(),
        vec![DAVE, llc]
    );
    // Now the union's send: by erin, a member who has not approved it.
    ok(send(&chain, ERIN, payment));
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
    ok(send(&chain, CAROL, outer));
    let made = chain
        .open::<_, ProposalTable>()
        .get_index_by_account()
        .range((union, 0)..=(union, u64::MAX))
        .next()
        .unwrap();
    assert_eq!((made.proposer, made.approvals[0].member), (llc, llc));
    ok(push(&chain, approve_and_send(ERIN, made.id), &[]));
    assert_eq!(issuer_of(&chain, 622), Some(union));
    Ok(())
}

// FAULT: the send is kept from a member that is itself an account (it
// sends by a proposal of its own, as itself), so the approval that
// completes a proposal, given in a role, needs a second round for the
// send; or the sender that is tested is whoever signed the transaction
// (a member of the inner account and none of the outer), not the account
// the send is an action of.
#[psibase::test_case(packages("MultiAuth", "TestDefiner", "AuthSig", "AuthDelegate", "Nft"))]
fn the_approval_with_its_send_proposed_at_a_member_account_sends_the_outer_proposal(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let (llc, union) = (account!("llc"), account!("union"));
    for name in [ALICE, BOB, CAROL, DAVE, ERIN, ASKER] {
        open_account(&chain, name);
    }
    role(&chain, llc, &[ALICE, BOB, CAROL], 2);
    role(&chain, union, &[llc, DAVE, ERIN], 2);
    let approved_by = |approvals: &[crate::tables::Approval]| -> Vec<AccountNumber> {
        approvals.iter().map(|a| a.member).collect()
    };

    // Dave proposes the union's payment: one of two.
    let payment = propose(&chain, DAVE, union, vec![mint(union, 651)]);
    // Alice, acting as the LLC, gives the approval that completes it
    // WITH ITS SEND: the two, proposed at the LLC as the LLC's actions.
    let pair = propose(&chain, ALICE, llc, approve_and_send(llc, payment));
    assert_eq!(
        approved_by(&stored(&chain, payment).unwrap().approvals),
        vec![DAVE]
    );
    // Bob is a member of the LLC and none of the union: the union's
    // proposal is not his to send,
    refused(send(&chain, BOB, payment), NOT_SENDER);
    // but his approval completes the LLC's proposal, and he sends that:
    // his one transaction. In it the LLC approves the payment and sends
    // it. The outer send is the LLC's action, and the LLC is a member of
    // the union: one round, and the payment is made.
    let trace = push(&chain, approve_and_send(BOB, pair), &[]);
    assert_eq!(called(&trace, Wrapper::SERVICE, "approve"), vec![BOB, llc]);
    assert_eq!(
        called(&trace, Wrapper::SERVICE, "sendPreApproved"),
        vec![BOB, llc]
    );
    assert_eq!(called(&trace, nft::SERVICE, "mint"), vec![union]);
    ok(trace);
    assert_eq!(issuer_of(&chain, 651), Some(union));
    // How each ended says who sent it: the union's, the LLC; the LLC's,
    // bob.
    let ended = closed(&chain, union, payment).unwrap();
    assert_eq!((ended.outcome, ended.by), (EXECUTED, llc));
    // (In the order the approvals were made.)
    assert_eq!(approved_by(&ended.approvals), vec![DAVE, llc]);
    let ended = closed(&chain, llc, pair).unwrap();
    assert_eq!((ended.outcome, ended.by), (EXECUTED, BOB));
    Ok(())
}

// FAULT: while a send runs a proposal's actions, the keys of the
// transaction (the sender's, who only pays) are read as if the account
// had brought them: an approval or a proposal the account then makes at
// another account is tied to the sender's key, and counts or not by who
// paid for the send.
#[psibase::test_case(packages("MultiAuth", "TestDefiner", "AuthSig", "AuthDelegate", "Nft"))]
fn what_a_sent_proposal_does_never_depends_on_whose_key_paid_for_the_send(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let (llc, union) = (account!("llc"), account!("union"));
    let [a, _b, c, _d] = four_keyed(&chain);
    // Carol is a manager of the LLC and, herself, a member of the union
    // the LLC is a member of.
    role(&chain, llc, &[ALICE, CAROL], 2);
    role(&chain, union, &[llc, CAROL, DAVE], 2);
    let signed = |key: &SigningKey, actions: Vec<Action>| push(&chain, actions, &[key]);
    let next = |account: AccountNumber| {
        chain
            .open::<_, ProposalTable>()
            .get_index_by_account()
            .range((account, 0)..=(account, u64::MAX))
            .last()
            .unwrap()
    };

    // Carol proposes the union's payment: her approval, tied to her key.
    ok(signed(
        &c,
        vec![Wrapper::pack_from(CAROL).propose(union, vec![mint(union, 625)], "pay".into(), None)],
    ));
    let payment = next(union);
    assert_eq!(payment.approvals[0].keys.len(), 1);
    // Alice proposes, at the LLC, that the LLC approve it. Carol's
    // approval completes that, and carol sends it: her transaction, her
    // key, and she pays.
    ok(signed(
        &a,
        vec![Wrapper::pack_from(ALICE).propose(
            llc,
            vec![Wrapper::pack_from(llc).approve(payment.id)],
            "agree".into(),
            None,
        )],
    ));
    ok(signed(&c, approve_and_send(CAROL, next(llc).id)));
    // The LLC's approval at the union is the LLC's: no key of carol's
    // is on it,
    let waiting = stored(&chain, payment.id).unwrap();
    assert_eq!(
        waiting
            .approvals
            .iter()
            .map(|a| (a.member, a.keys.len()))
            .collect::<Vec<_>>(),
        vec![(CAROL, 1), (llc, 0)]
    );
    // so it is a second approval beside hers: two of two, and it goes.
    // What carol does herself after a send, in the same transaction, is
    // hers again, by her key.
    ok(signed(
        &c,
        vec![
            Wrapper::pack_from(CAROL).sendPreApproved(payment.id),
            Wrapper::pack_from(CAROL).propose(union, vec![mint(union, 627)], "next".into(), None),
        ],
    ));
    assert_eq!(issuer_of(&chain, 625), Some(union));
    assert_eq!(next(union).approvals[0].keys.len(), 1);

    // The same for a proposal the LLC makes at the union.
    ok(signed(
        &a,
        vec![Wrapper::pack_from(ALICE).propose(
            llc,
            vec![Wrapper::pack_from(llc).propose(
                union,
                vec![mint(union, 626)],
                "from the LLC".into(),
                None,
            )],
            "propose".into(),
            None,
        )],
    ));
    ok(signed(&c, approve_and_send(CAROL, next(llc).id)));
    let made = next(union);
    assert_eq!(
        (
            made.proposer,
            made.approvals[0].member,
            made.approvals[0].keys.len()
        ),
        (llc, llc, 0)
    );
    // Carol's own approval is the second, and she sends it.
    ok(signed(&c, approve_and_send(CAROL, made.id)));
    assert_eq!(issuer_of(&chain, 626), Some(union));
    Ok(())
}

// FAULT: an action a send runs, calling back into this service as the
// account, gets what nobody else would: the proposal that is being sent
// is still there (sent twice, or without end), another proposal of the
// account goes because the account itself sends it (with its approvals
// or without: the account is no member of itself), or the account
// approves its own.
#[psibase::test_case(packages("MultiAuth", "TestDefiner", "AuthSig", "AuthDelegate", "Nft"))]
fn a_sent_action_that_calls_back_into_the_service_gains_nothing(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    board_of_three(&chain);
    let approvals = |id: u64| stored(&chain, id).map(|p| p.approvals.len());

    // A proposal that sends itself: it is gone before its actions run.
    let own = 1;
    let id = propose(
        &chain,
        ALICE,
        BOARD,
        vec![
            mint(BOARD, 791),
            Wrapper::pack_from(BOARD).sendPreApproved(own),
        ],
    );
    assert_eq!(id, own);
    assert!(Wrapper::push_from(&chain, BOB).approve(id).get()?);
    refused(send(&chain, BOB, id), "no such proposal");
    assert_eq!(issuer_of(&chain, 791), None);
    assert_eq!(approvals(id), Some(2));
    assert!(closed(&chain, BOARD, id).is_none());

    // A proposal that sends another of the account's: the account is no
    // member of itself, so it sends none of its own, and is not told
    // how the other stands.
    let other = propose(&chain, ALICE, BOARD, vec![mint(BOARD, 792)]);
    let pushes = propose(
        &chain,
        ALICE,
        BOARD,
        vec![Wrapper::pack_from(BOARD).sendPreApproved(other)],
    );
    assert!(Wrapper::push_from(&chain, BOB).approve(pushes).get()?);
    refused(send(&chain, BOB, pushes), NOT_SENDER);
    assert_eq!(issuer_of(&chain, 792), None);
    assert_eq!((approvals(other), approvals(pushes)), (Some(1), Some(2)));

    // A proposal by which the account approves that other itself: the
    // account is no member of itself.
    let agrees = propose(
        &chain,
        ALICE,
        BOARD,
        vec![Wrapper::pack_from(BOARD).approve(other)],
    );
    assert!(Wrapper::push_from(&chain, BOB).approve(agrees).get()?);
    refused(send(&chain, BOB, agrees), "only a member who may approve");
    assert_eq!(approvals(other), Some(1));

    // Once the other has its approvals it is still not the account's to
    // send: the proposal that would is refused as before and stays, with
    // the other, as they were.
    assert!(Wrapper::push_from(&chain, CAROL).approve(other).get()?);
    let trace = send(&chain, BOB, pushes);
    assert_eq!(
        called(&trace, Wrapper::SERVICE, "sendPreApproved"),
        vec![BOB, BOARD]
    );
    assert_eq!(called(&trace, nft::SERVICE, "mint"), vec![]);
    refused(trace, NOT_SENDER);
    assert_eq!(issuer_of(&chain, 792), None);
    assert_eq!((approvals(other), approvals(pushes)), (Some(2), Some(2)));
    assert!(closed(&chain, BOARD, pushes).is_none());
    // A member sends it: once, as the account, and then it is gone for
    // everybody.
    let trace = send(&chain, BOB, other);
    assert_eq!(called(&trace, nft::SERVICE, "mint"), vec![BOARD]);
    ok(trace);
    assert_eq!(issuer_of(&chain, 792), Some(BOARD));
    assert_eq!(closed(&chain, BOARD, other).unwrap().by, BOB);
    for who in [BOB, CAROL] {
        refused(send(&chain, who, other), "no such proposal");
    }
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
    ok(send(&chain, BOB, naming));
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
    refused(send(&chain, ALICE, id), &not_approved(1, 2));

    // The definer's answer changes: no action of this service ran, and
    // the new members are the ones that count. Alice's approval does not.
    define(&chain, BOARD, &[CAROL, DAVE], 1);
    // (Nor is it hers to send any more: who may send is who the definer
    // says may propose now. Carol may, and has not approved it.)
    refused(send(&chain, ALICE, id), NOT_SENDER);
    refused(send(&chain, CAROL, id), &not_approved(0, 1));
    Wrapper::push_from(&chain, BOB)
        .approve(id)
        .match_error("only a member who may approve")?;
    assert!(Wrapper::push_from(&chain, DAVE).approve(id).get()?);
    ok(send(&chain, DAVE, id));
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
    refused(send(&chain, CAROL, back), "only the definer");
    let undefine = propose(
        &chain,
        CAROL,
        BOARD,
        vec![Wrapper::pack_from(BOARD).setDefiner(BOARD, None)],
    );
    refused(send(&chain, CAROL, undefine), "only the definer");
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
    let expires = stored(&chain, id).unwrap().expires;
    Wrapper::push_from(&chain, BOB).approve(id).get()?;
    // (Carol, who approved nothing, sends it: the event names her.)
    ok(send(&chain, CAROL, id));
    let second = propose(&chain, ALICE, BOARD, vec![mint(BOARD, 642)]);
    let second_expires = stored(&chain, second).unwrap().expires;
    Wrapper::push_from(&chain, ALICE).withdraw(second).get()?;
    let (events, whole) = told_both(&chain);
    let readers = sorted(&[ALICE, BOB, CAROL, BOARD]);
    for (_, to) in &events {
        assert_eq!(to, &readers);
    }
    // The pages' family, of the same steps: each proposal whole as it
    // was made (alice may approve: it carries her approval), to the
    // members and the account and nobody else; and nothing more, since
    // no record changed.
    let made = |id: u64, expires: u32| {
        let what = mint(BOARD, 0);
        AuthMultiUi::ProposalMade {
            id,
            account: BOARD,
            proposer: ALICE,
            reason: psio::pssz::BoundedString("because".to_string()),
            expires,
            control: false,
            approved: true,
            methods: psio::pssz::BoundedList(vec![Method {
                service: what.service,
                method: what.method,
            }]),
        }
    };
    assert_eq!(
        whole,
        vec![
            (made(id, expires), readers.clone()),
            (made(second, second_expires), readers.clone()),
        ]
    );
    let (account, alice, bob, carol) = (BOARD.value, ALICE.value, BOB.value, CAROL.value);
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
                actor: carol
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
