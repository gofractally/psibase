//! `auth-multi` on a tester chain. Each test names the fault of the
//! implementation it is there to catch.

#![allow(non_snake_case)]

mod billing;
mod demo;
mod frozen_address;
mod frozen_sign_in;
mod frozen_sub_accounts;
mod invites;
mod owner;
mod owner_change;
mod owner_freeze;
mod queries;
mod site;
mod story;

use crate::events::Event;
use crate::tables::{Closed, ClosedTable, Member, Proposal, ProposalTable, Record, RecordTable};
use crate::{Wrapper, APPROVE, DEFAULT_LIFETIME, PROPOSE, VIEW};
use crate::{EXECUTED, EXPIRED, MAX_CLOSED, MAX_OPEN, MIN_LIFETIME, REJECTED, WITHDRAWN};
use auth_multi_core::ui::{AuthMultiUi, MemberLevel, Method};
use p256::ecdsa::{signature::hazmat::PrehashSigner, Signature, SigningKey};
use p256::pkcs8::EncodePublicKey;
use psibase::services::{accounts, auth_any, auth_delegate, auth_sig, nft, transact};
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

/// The claim a transaction carries for `key`, and the form a member that
/// is this key is stored in. Its 32 bytes are THE HASH OF THE CODE the key
/// type's checker account holds on this chain now, read from the chain as
/// a signer reads it (doc/consensus/claims-build.md, 3.3 and 3.4): never
/// the checker account's number, which names no code.
pub fn claim(chain: &Chain, key: &SigningKey) -> Claim {
    let checker = psibase::verifier_for(&public(key)).unwrap();
    let code = chain
        .kv_get::<CodeRow, _>(CodeRow::DB, &code_key(checker))
        .unwrap()
        .expect("the checker of the key's type holds code on this chain");
    Claim {
        verifier: code.codeHash,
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
    let claims = keys.iter().map(|k| claim(chain, k)).collect();
    push_claimed(chain, actions, claims, keys)
}

/// `push`, with the claim of each key as given, in the keys' order: for a
/// key whose claim names other code than its type's checker holds now.
pub fn push_claimed(
    chain: &Chain,
    actions: Vec<Action>,
    claims: Vec<Claim>,
    keys: &[&SigningKey],
) -> TransactionTrace {
    // (A new block: the same actions pushed again are another transaction.)
    chain.start_block();
    push_in_block(chain, actions, claims, keys)
}

/// `push_claimed` in the block that is being built: for two transactions
/// of one block.
pub fn push_in_block(
    chain: &Chain,
    actions: Vec<Action>,
    claims: Vec<Claim>,
    keys: &[&SigningKey],
) -> TransactionTrace {
    let mut tx = Transaction {
        tapos: Default::default(),
        actions,
        claims,
    };
    chain.fill_tapos(&mut tx, 2);
    // (A claim names code by its hash here, and no need goes by a hash:
    // the budget is for the verifier of each key's type.)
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

pub fn key_member(chain: &Chain, key: &SigningKey, label: &str) -> Member {
    Member {
        account: None,
        key: Some(claim(chain, key)),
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
            set_record(name, vec![key_member(chain, &first, "")], 1, 1, false),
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
    ok(push(
        chain,
        vec![Wrapper::pack_from(approver).approve(id)],
        &[],
    ));
    ok(send(chain, account, id));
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

/// THE SEND, by one of the two who may send: one transaction with no
/// key, one action, `by -> sendPreApproved(id)`.
/// BY THE PROPOSAL'S ACCOUNT it is the account's own unsigned send, which
/// the account is billed for: the send that is tried first.
/// BY A MEMBER it is the member's own transaction, which the member is
/// billed for (the tests' people are on auth-any unless a test gives
/// them keys, and then it signs its own `push`).
pub fn send(chain: &Chain, by: AccountNumber, id: u64) -> TransactionTrace {
    push(chain, vec![Wrapper::pack_from(by).sendPreApproved(id)], &[])
}

/// What an unsigned transaction of an account under this service is
/// refused with, when it is not the send of an approved proposal.
pub fn no_authority(account: AccountNumber) -> String {
    format!("Authorization for {}", account)
}

/// What a send is refused with while the approvals are not there.
pub fn not_approved(have: usize, needed: usize) -> String {
    format!("proposal is not approved: {have} of {needed} approvals")
}

/// What a send is refused with to somebody who is neither the proposal's
/// account nor a member of it who may propose, whatever the proposal is;
/// and to a member who may only view.
pub const NOT_SENDER: &str = "only a member who may propose or approve may send";
pub const ONLY_VIEW: &str = "you can view this account but not act for it";
/// What a member's send is refused with when anything is around it: in
/// its transaction; and, made from inside a proposal that is being sent,
/// in that proposal or around the send of that proposal.
pub const NOT_ALONE: &str = "a member's send must be the only action of its transaction";
pub const NOT_ALONE_IN_PROPOSAL: &str =
    "a member's send must be the only action of its proposal, and that proposal sent alone";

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

// A HELD MEMBER'S KEY IS NO APPROVAL. While the accounts service holds a
// member that is an account (`accounts::freeze`), the service asks who
// decides for the member, which is the accounts service, and that says
// no: the member's key counts for nothing, the other members carry what
// they carry without it, and once the member is released its key counts
// again. FAULT: the member's auth service is asked whatever the hold (a
// held account still acts for the accounts it is a member of).
#[psibase::test_case(packages("MultiAuth", "TestDefiner", "AuthSig", "AuthDelegate", "Nft"))]
fn a_held_members_key_is_no_approval(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let [a, b, c, _] = four_keyed(&chain);
    role(&chain, BOARD, &[ALICE, BOB, CAROL], 2);
    let no = no_authority(BOARD);
    let accounts_service = || accounts::Wrapper::pack_from(accounts::SERVICE);

    ok(push(
        &chain,
        vec![accounts_service().freeze(vec![ALICE], None)],
        &[],
    ));
    refused(push(&chain, vec![mint(BOARD, 511)], &[&a, &b]), &no);
    assert_eq!(issuer_of(&chain, 511), None);
    // the two others, and with the held member's key beside theirs
    ok(push(&chain, vec![mint(BOARD, 511)], &[&b, &c]));
    ok(push(&chain, vec![mint(BOARD, 512)], &[&a, &b, &c]));
    assert_eq!(issuer_of(&chain, 512), Some(BOARD));

    ok(push(
        &chain,
        vec![accounts_service().unfreeze(vec![ALICE], None)],
        &[],
    ));
    ok(push(&chain, vec![mint(BOARD, 513)], &[&a, &b]));
    assert_eq!(issuer_of(&chain, 513), Some(BOARD));
    Ok(())
}

// THE APPROVAL A MEMBER GAVE DOES NOT COUNT WHILE THE MEMBER IS HELD. Two
// of three: alice proposes and bob approves, so the proposal has what it
// needs. Bob is then held (`accounts::freeze`): the count is one of two,
// and the send is refused to the account and to a member. Nothing is
// deleted: the proposal holds both approvals, and once bob is released
// it is sent as it stands. FAULT: an approval counted as it was stored,
// whatever became of the member since (a thief approves first; the hold
// that follows denies it nothing).
#[psibase::test_case(packages("MultiAuth", "TestDefiner", "AuthSig", "AuthDelegate", "Nft"))]
fn a_held_members_approval_does_not_count_until_its_release(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    board_of_three(&chain);
    let accounts_service = || accounts::Wrapper::pack_from(accounts::SERVICE);
    let id = propose(&chain, ALICE, BOARD, vec![mint(BOARD, 521)]);
    assert!(Wrapper::push_from(&chain, BOB).approve(id).get()?);

    ok(push(
        &chain,
        vec![accounts_service().freeze(vec![BOB], None)],
        &[],
    ));
    refused(send(&chain, BOARD, id), &no_authority(BOARD));
    refused(send(&chain, ALICE, id), &not_approved(1, 2));
    assert_eq!(issuer_of(&chain, 521), None);
    assert_eq!(
        stored(&chain, id)
            .unwrap()
            .approvals
            .iter()
            .map(|a| a.member)
            .collect::<Vec<_>>(),
        vec![ALICE, BOB]
    );

    ok(push(
        &chain,
        vec![accounts_service().unfreeze(vec![BOB], None)],
        &[],
    ));
    ok(send(&chain, BOARD, id));
    assert_eq!(issuer_of(&chain, 521), Some(BOARD));
    Ok(())
}

// AND NEITHER DOES ITS ACCEPTANCE OF A STAGED TRANSACTION. A team that
// needs one: alice accepts what is staged as the team, and is then held.
// The staged transaction is not run: the staged-transaction service asks,
// of each accepter it reaches, who decides for the account, and for a
// held account that is the accounts service, which says no. Nothing is
// deleted: once alice is released her acceptance runs it. FAULT: an
// acceptance counted as it was stored, whatever became of the account
// that gave it.
#[psibase::test_case(packages(
    "MultiAuth",
    "TestDefiner",
    "AuthSig",
    "AuthDelegate",
    "Nft",
    "StagedTx"
))]
fn a_held_members_acceptance_of_a_staged_transaction_does_not_count(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    use psibase::services::staged_tx;
    for name in [ALICE, BOB, ASKER] {
        open_account(&chain, name);
    }
    let team = account!("oneteam");
    role(&chain, team, &[ALICE, BOB], 1);
    let accounts_service = || accounts::Wrapper::pack_from(accounts::SERVICE);

    chain.start_block();
    let id = staged_tx::Wrapper::push_from(&chain, ASKER)
        .propose(vec![mint(team, 531)], false)
        .get()?;
    let txid = staged_tx::Wrapper::push(&chain)
        .get_staged_tx(id)
        .get()?
        .txid;
    staged_tx::Wrapper::push_from(&chain, ALICE)
        .accept(id, txid.clone())
        .get()?;
    let execute = || staged_tx::Wrapper::push_from(&chain, ASKER).execute(id, txid.clone());

    ok(push(
        &chain,
        vec![accounts_service().freeze(vec![ALICE], None)],
        &[],
    ));
    execute().match_error(&format!("Authorization for {team} failed"))?;
    assert_eq!(issuer_of(&chain, 531), None);

    ok(push(
        &chain,
        vec![accounts_service().unfreeze(vec![ALICE], None)],
        &[],
    ));
    execute().get()?;
    assert_eq!(issuer_of(&chain, 531), Some(team));
    Ok(())
}

// A KEY TWO MEMBERS SHARE IS ONE MEMBER ON THE DIRECT PATH AND TWO SEATS ON
// A PROPOSAL. FAULT, directly: approvers are counted as accounts (or as
// members) without regard to the claim that satisfied them, so one key
// that two members share is two approvals, also between a key member and
// an account member. ON A PROPOSAL approvals are counted by seat: each of
// the two accounts approves as itself, with the one key, and they are two
// (before, an approval was kept with its transaction's keys and the two
// were one).
#[psibase::test_case(packages("MultiAuth", "TestDefiner", "AuthSig", "AuthDelegate", "Nft"))]
fn a_key_two_members_share_is_one_member_directly_and_two_seats_of_a_proposal(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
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
        vec![
            key_member(&chain, &shared, "the key"),
            member(ALICE, APPROVE),
        ],
        2,
        2,
        false,
    );
    refused(
        push(&chain, vec![mint(mixed, 504)], &[&shared]),
        &no_authority(mixed),
    );
    assert_eq!(issuer_of(&chain, 504), None);

    // By proposal: alice proposes, in a transaction of its own signed with
    // the shared key. One seat: bob, whose key it also is, has not approved.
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
    let seats = |id: u64| -> Vec<AccountNumber> {
        let kept = stored(&chain, id).unwrap();
        kept.approvals.iter().map(|a| a.member).collect()
    };
    assert_eq!(seats(id), vec![ALICE]);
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
    // The same seat does not approve twice.
    refused(
        push(
            &chain,
            vec![Wrapper::pack_from(ALICE).approve(id)],
            &[&shared],
        ),
        "already approved",
    );
    assert_eq!(issuer_of(&chain, 505), None);
    // Bob approves as itself, by the same key: the second seat.
    ok(push(
        &chain,
        vec![Wrapper::pack_from(BOB).approve(id)],
        &[&shared],
    ));
    assert_eq!(seats(id), vec![ALICE, BOB]);
    ok(send(&chain, BOARD, id));
    assert_eq!(issuer_of(&chain, 505), Some(BOARD));

    // One transaction that holds both approvals, signed once: each is the
    // act of its own seat. (An account that needs all three; carol
    // proposes.)
    let all = account!("allthree");
    role(&chain, all, &[ALICE, BOB, CAROL], 3);
    ok(push(
        &chain,
        vec![Wrapper::pack_from(CAROL).propose(
            all,
            vec![mint(all, 506)],
            "one transaction".into(),
            None,
        )],
        &[&other],
    ));
    let both = chain
        .open::<_, ProposalTable>()
        .get_index_pk()
        .iter()
        .map(|proposal| proposal.id)
        .max()
        .unwrap();
    assert_eq!(seats(both), vec![CAROL]);
    ok(push(
        &chain,
        vec![
            Wrapper::pack_from(ALICE).approve(both),
            Wrapper::pack_from(BOB).approve(both),
        ],
        &[&shared],
    ));
    assert_eq!(seats(both), vec![CAROL, ALICE, BOB]);
    ok(send(&chain, all, both));
    assert_eq!(issuer_of(&chain, 506), Some(all));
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
// proposal can be sent again, by the account or by a member; or how it
// ended names somebody for the account's own send (it names nobody: the
// account itself, the proposer and whoever approved last are not named).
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
    // How it ended names nobody: the account's own send, as it always
    // was (a member who sends it and pays is named: further down).
    let ended = closed(&chain, BOARD, id).unwrap();
    assert_eq!((ended.outcome, ended.by), (EXECUTED, AccountNumber::new(0)));
    assert_eq!(
        ended.approvals.iter().map(|a| a.member).collect::<Vec<_>>(),
        vec![ALICE, BOB]
    );

    // Once: not by the account again, and not by a member after it.
    refused(send(&chain, BOARD, id), &no_authority(BOARD));
    for who in [ALICE, BOB] {
        refused(send(&chain, who, id), "no such proposal");
    }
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
// there, has expired, or is another account's (sent by an account that
// is no member there); or somebody who is neither the account nor a
// member of it may send it.
#[psibase::test_case(packages("MultiAuth", "TestDefiner", "AuthSig", "AuthDelegate", "Nft"))]
fn the_send_is_refused_for_what_is_not_approved_known_or_in_time(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    // Keyed members, so that the action itself can be reached by a
    // transaction the members signed, past checkAuthSys.
    let [a, b, _c, d] = four_keyed(&chain);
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
    // Somebody else sends it, signed: a member is refused for what it
    // lacks, like the account; somebody who is no member, with a key or
    // with none, is told only that it is not theirs to send.
    refused(
        by(ALICE, &a, Wrapper::pack_from(ALICE).sendPreApproved(id)),
        &not_approved(1, 2),
    );
    refused(
        by(DAVE, &d, Wrapper::pack_from(DAVE).sendPreApproved(id)),
        NOT_SENDER,
    );
    refused(send(&chain, ASKER, id), NOT_SENDER);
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
    // (signed by two of the board's members: the board is no member of
    // the other account)
    refused(signed_send(theirs), NOT_SENDER);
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
            transact::Wrapper::pack_from(ASKER).checkFirstAuth(id, tx, None),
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

/// What the node's first check says of an unsigned transaction of
/// `actions` that came through its gateway with `signed_in` signed in
/// (`None`: nobody): `transact::checkFirstAuth` with what a gateway tells.
fn first_check_at_a_gateway(
    chain: &Chain,
    actions: Vec<Action>,
    signed_in: Option<AccountNumber>,
) -> TransactionTrace {
    chain.start_block();
    let mut tx = Transaction {
        tapos: Default::default(),
        actions,
        claims: vec![],
    };
    chain.fill_tapos(&mut tx, 2);
    let id = psibase::sha256(&psio::to_pssz(&tx));
    let gateway = transact::Gateway {
        signedIn: signed_in,
    };
    chain.run_action(
        RunMode::RPC,
        false,
        transact::Wrapper::pack_from(ASKER).checkFirstAuth(id, tx, Some(gateway)),
    )
}

// FAULT: at a node's gateway a member whose account is left to its host
// (auth-any with host data) is not met by its own sign-in where the
// transaction carries no claim: no member is asked. Or one sign-in is two
// approvals where the second member is an account the first owns: the
// sign-in goes along with every key's question.
#[psibase::test_case(packages("MultiAuth", "TestDefiner", "AuthSig", "AuthDelegate", "Nft"))]
fn at_a_gateway_one_sign_in_is_one_member_and_needs_no_claim(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    for name in [ALICE, BOB, ASKER] {
        open_account(&chain, name);
    }
    // Carol is alice's. `hostalone` needs alice; `hostpair` needs both.
    owned_account(&chain, CAROL, ALICE);
    let (alone, pair) = (account!("hostalone"), account!("hostpair"));
    role(&chain, alone, &[ALICE], 1);
    role(&chain, pair, &[ALICE, CAROL], 2);
    // Alice is left to her host.
    ok(push(
        &chain,
        vec![auth_any::Wrapper::pack_from(ALICE).setHost(vec![1, 2, 3])],
        &[],
    ));
    let check = |team: AccountNumber, signed_in: Option<AccountNumber>| {
        first_check_at_a_gateway(&chain, vec![mint(team, 741)], signed_in)
    };

    // One needed: alice's sign-in, with no claim.
    ok(check(alone, Some(ALICE)));
    // Nobody's sign-in, another's and the shared account's own are not.
    refused(check(alone, None), &no_authority(alone));
    refused(check(alone, Some(BOB)), &no_authority(alone));
    refused(check(alone, Some(alone)), &no_authority(alone));
    // Two needed, of alice and the account she owns: her one sign-in is
    // one approval.
    refused(check(pair, Some(ALICE)), &no_authority(pair));
    // In a block no gateway asks: an unsigned transaction of the account
    // is refused as it was, whoever is signed in anywhere.
    refused(
        push(&chain, vec![mint(alone, 742)], &[]),
        &no_authority(alone),
    );
    assert_eq!(issuer_of(&chain, 742), None);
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

// ---- the send by a member (for an account that cannot pay for its own) ----------

// FAULT: anybody may send what is approved in a transaction of their own
// (somebody who is no member picks the moment the account acts, and puts
// actions of their own around the account's in one transaction); or a
// member who may only view may; or the member's send is kept to those
// who approved it, or to those who may approve (a member who may
// propose, or an approver who has not approved, cannot send what the
// others approved: an account with no fuel then never acts); or who may
// send is not read from the account's people as they are now (the
// proposer of a proposal keeps its send after being made a viewer); or
// those who may not send are told how the proposal stands; or what a
// member sent is sent again, by the account or by another member.
#[psibase::test_case(packages("MultiAuth", "TestDefiner", "AuthSig", "AuthDelegate", "Nft"))]
fn a_member_who_may_propose_may_send_whoever_approved_and_no_other_person_may(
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
    // A member who may propose, and approves nothing, sends it: it runs
    // as the account, and her send was no approval.
    let trace = sent_by(CAROL, &[&c], first);
    assert_eq!(called(&trace, nft::SERVICE, "mint"), vec![BOARD]);
    ok(trace);
    assert_eq!(issuer_of(&chain, 741), Some(BOARD));
    let ended = closed(&chain, BOARD, first).unwrap();
    assert_eq!((ended.outcome, ended.by), (EXECUTED, CAROL));
    assert_eq!(approved_by(&ended.approvals), vec![ALICE]);
    // Once: the account's own send of it is let in no more, and another
    // member's finds nothing.
    refused(send(&chain, BOARD, first), &no_authority(BOARD));
    refused(sent_by(BOB, &[&b], first), "no such proposal");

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

// FAULT: a member's send is taken with actions of the member's, or of
// anybody's, around it in one transaction (before it, after it, another
// send beside it), so that one member takes, at no risk, from what an
// action the others approved moves; or it is taken from inside another
// action, where the transaction is one action and that action is not
// the send (a service that runs it for the member, the member asking
// transact to run it, a member that is a service from its own code); or
// from inside the auth check of a transaction that is the one send of
// ANOTHER proposal (a member that is its own auth service has code that
// runs before its action); or a member that is a service is kept from
// sending alone.
#[psibase::test_case(packages("MultiAuth", "TestDefiner", "AuthSig", "AuthDelegate", "Nft"))]
fn a_members_send_is_the_only_action_of_its_transaction(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    for name in [ALICE, BOB, CAROL, ASKER] {
        open_account(&chain, name);
    }
    // One approval sends. Alice approves; carol and the service
    // `t-definer` may propose, and so may send.
    role_with(
        &chain,
        BOARD,
        vec![
            member(ALICE, APPROVE),
            member(CAROL, PROPOSE),
            member(DEFINER, PROPOSE),
        ],
        1,
        1,
        false,
    );
    // Alice's proposal has the one approval it needs, hers: it is ready.
    let ready = |nft: u32| propose(&chain, ALICE, BOARD, vec![mint(BOARD, nft)]);
    let by = |who: AccountNumber, id: u64| Wrapper::pack_from(who).sendPreApproved(id);
    // What a refused transaction leaves: the proposal as it was, approved
    // and ready, and nothing run.
    let stands = |id: u64, nft: u32| {
        let approved: Vec<_> = stored(&chain, id)
            .unwrap()
            .approvals
            .iter()
            .map(|a| a.member)
            .collect();
        assert_eq!(approved, vec![ALICE]);
        assert!(closed(&chain, BOARD, id).is_none());
        assert_eq!(issuer_of(&chain, nft), None);
    };
    let (first, second) = (ready(801), ready(802));

    // AN ACTION OF THE MEMBER'S BEFORE THE SEND; after it; both.
    for (actions, mints) in [
        (vec![mint(CAROL, 811), by(CAROL, first)], vec![811]),
        (vec![by(CAROL, first), mint(CAROL, 812)], vec![812]),
        (
            vec![mint(CAROL, 813), by(CAROL, first), mint(CAROL, 814)],
            vec![813, 814],
        ),
        // Another send of hers beside it.
        (vec![by(CAROL, first), by(CAROL, second)], vec![]),
        // Somebody else's action beside it.
        (vec![mint(ASKER, 815), by(CAROL, first)], vec![815]),
    ] {
        refused(push(&chain, actions, &[]), NOT_ALONE);
        for nft in mints {
            assert_eq!(issuer_of(&chain, nft), None);
        }
        stands(first, 801);
        stands(second, 802);
    }

    // FROM INSIDE ANOTHER ACTION: the transaction is ONE action, and that
    // action is not the send. Carol asks transact to run it;
    let run_for_carol = |action: Action, allowed: Vec<transact::ServiceMethod>| {
        push(
            &chain,
            vec![transact::Wrapper::pack_from(CAROL).runAs(action, allowed)],
            &[],
        )
    };
    refused(run_for_carol(by(CAROL, first), Vec::new()), NOT_ALONE);
    stands(first, 801);
    // a service's code makes carol's send, by her consent to that one
    // method (she runs the service's action as herself);
    refused(
        run_for_carol(
            t_definer::Wrapper::pack_from(CAROL).sendAs(by(CAROL, first)),
            vec![transact::ServiceMethod {
                service: Wrapper::SERVICE,
                method: MethodNumber::from("sendPreApproved"),
            }],
        ),
        NOT_ALONE,
    );
    stands(first, 801);
    // a member that is a service, from its own code.
    refused(
        push(
            &chain,
            vec![t_definer::Wrapper::pack_from(ASKER).sendAs(by(DEFINER, first))],
            &[],
        ),
        NOT_ALONE,
    );
    stands(first, 801);

    // ALONE, the same sends are taken: carol's,
    let trace = push(&chain, vec![by(CAROL, first)], &[]);
    assert_eq!(called(&trace, nft::SERVICE, "mint"), vec![BOARD]);
    ok(trace);
    assert_eq!(issuer_of(&chain, 801), Some(BOARD));
    assert_eq!(closed(&chain, BOARD, first).unwrap().by, CAROL);
    // and the service's, as the one action of a transaction of its own.
    ok(push(&chain, vec![by(DEFINER, second)], &[]));
    assert_eq!(issuer_of(&chain, 802), Some(BOARD));
    assert_eq!(closed(&chain, BOARD, second).unwrap().by, DEFINER);

    // FROM INSIDE THE AUTH CHECK OF A TRANSACTION THAT IS ONE SEND. The
    // service is its own auth service now: its code runs before its
    // action. Armed, that code sends ANOTHER proposal, as the service.
    // The transaction is one action, a send by this member, and it is not
    // the send that is being made: refused, whole.
    ok(push(
        &chain,
        vec![accounts::Wrapper::pack_from(DEFINER).setAuthServ(DEFINER)],
        &[],
    ));
    let (third, fourth) = (ready(803), ready(804));
    t_definer::Wrapper::push_from(&chain, ASKER)
        .sendInCheck(fourth)
        .get()?;
    refused(push(&chain, vec![by(DEFINER, third)], &[]), NOT_ALONE);
    stands(third, 803);
    stands(fourth, 804);
    Ok(())
}

// FAULT: the member's send is kept from a member that is itself an
// account (it sends by a proposal of its own, as itself); or the sender
// that is tested is whoever sent the transaction (a member of the inner
// account and none of the outer), not the account the send is an action
// of; or A MEMBER THAT IS AN ACCOUNT WRAPS THE SEND: its proposal holds
// the send and something else (its own approval of what it sends, a
// mint before, a mint after), or holds the send alone and is itself sent
// from inside a proposal that holds more; or what is counted is the
// outer transaction (one action: the send of the member's proposal) and
// not the proposal that runs; or a chain of proposals that are each one
// send, sent alone, is refused.
#[psibase::test_case(packages("MultiAuth", "TestDefiner", "AuthSig", "AuthDelegate", "Nft"))]
fn a_member_that_is_an_account_sends_by_a_proposal_of_its_own(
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
    // A proposal of the LLC with the two approvals it needs (alice's and
    // bob's): ready.
    let of_the_llc = |actions: Vec<Action>| -> u64 {
        let id = propose(&chain, ALICE, llc, actions);
        assert!(Wrapper::push_from(&chain, BOB).approve(id).get().unwrap());
        id
    };
    let llc_sends = |id: u64| Wrapper::pack_from(llc).sendPreApproved(id);

    // Dave proposes the union's payment: one of two.
    let payment = propose(&chain, DAVE, union, vec![mint(union, 651)]);
    // What a refused transaction leaves of it: not sent, with these
    // approvals.
    let payment_stands = |approvals: &[AccountNumber]| {
        assert_eq!(
            approved_by(&stored(&chain, payment).unwrap().approvals),
            approvals
        );
        assert!(closed(&chain, union, payment).is_none());
        assert_eq!(issuer_of(&chain, 651), None);
    };

    // THE SEND WITH SOMETHING BESIDE IT IN THE LLC'S PROPOSAL: the LLC's
    // approval, which completes the payment, and the send. Refused
    // whoever sends the LLC's proposal: bob, in a transaction of one
    // action, and the LLC itself, unsigned. Nothing of it is applied: the
    // approval neither.
    let pair = of_the_llc(vec![
        Wrapper::pack_from(llc).approve(payment),
        llc_sends(payment),
    ]);
    for sender in [BOB, llc] {
        refused(send(&chain, sender, pair), NOT_ALONE_IN_PROPOSAL);
        payment_stands(&[DAVE]);
        assert!(stored(&chain, pair).is_some());
    }

    // The LLC approves by a proposal that is the approval, which it sends
    // itself. (In the order the approvals were made.)
    let approval = of_the_llc(vec![Wrapper::pack_from(llc).approve(payment)]);
    ok(send(&chain, llc, approval));
    payment_stands(&[DAVE, llc]);
    // Bob is a member of the LLC and none of the union: the union's
    // proposal is not his to send.
    refused(send(&chain, BOB, payment), NOT_SENDER);

    // The send with a mint of the LLC's before it; after it.
    let before = of_the_llc(vec![mint(llc, 652), llc_sends(payment)]);
    let after = of_the_llc(vec![llc_sends(payment), mint(llc, 653)]);
    for id in [before, after] {
        refused(send(&chain, BOB, id), NOT_ALONE_IN_PROPOSAL);
        payment_stands(&[DAVE, llc]);
        assert!(stored(&chain, id).is_some());
    }
    assert_eq!(issuer_of(&chain, 652), None);
    assert_eq!(issuer_of(&chain, 653), None);

    // THE SEND ALONE IN ITS PROPOSAL, AND THAT PROPOSAL SENT FROM INSIDE
    // ONE THAT HOLDS MORE: the wrap one step further out. Refused the
    // same, whoever sends the outer one.
    let lone = of_the_llc(vec![llc_sends(payment)]);
    let wrap = of_the_llc(vec![mint(llc, 654), llc_sends(lone), mint(llc, 655)]);
    for sender in [BOB, llc] {
        refused(send(&chain, sender, wrap), NOT_ALONE_IN_PROPOSAL);
        payment_stands(&[DAVE, llc]);
        assert!(stored(&chain, lone).is_some());
        assert!(stored(&chain, wrap).is_some());
    }
    assert_eq!(issuer_of(&chain, 654), None);
    assert_eq!(issuer_of(&chain, 655), None);

    // ALONE: the LLC's proposal is the send and nothing else, and bob, a
    // member of the LLC, sends it in a transaction of one action (and
    // pays for it). The outer send is the LLC's action, and the LLC is a
    // member of the union.
    let trace = send(&chain, BOB, lone);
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
    assert_eq!(approved_by(&ended.approvals), vec![DAVE, llc]);
    let ended = closed(&chain, llc, lone).unwrap();
    assert_eq!((ended.outcome, ended.by), (EXECUTED, BOB));

    // A CHAIN OF PROPOSALS THAT ARE EACH ONE SEND, sent alone by the
    // LLC's own unsigned send: nothing is around any of them. (Dave and
    // erin approve the union's second payment themselves.)
    let second = propose(&chain, DAVE, union, vec![mint(union, 656)]);
    assert!(Wrapper::push_from(&chain, ERIN).approve(second).get()?);
    let inner = of_the_llc(vec![llc_sends(second)]);
    let outer = of_the_llc(vec![llc_sends(inner)]);
    let trace = send(&chain, llc, outer);
    assert_eq!(
        called(&trace, Wrapper::SERVICE, "sendPreApproved"),
        vec![llc, llc, llc]
    );
    ok(trace);
    assert_eq!(issuer_of(&chain, 656), Some(union));
    assert_eq!(closed(&chain, union, second).unwrap().by, llc);
    Ok(())
}

// FAULT: a member that is an account wraps the send ON THE DIRECT PATH,
// where enough of its own members sign one transaction of the account's:
// with its send of the other account's proposal as one action among
// others; or with the send of its own proposal, which is that one send,
// as one action among others (the account's own send of its own proposal
// is not held to anything, and what it runs is taken as sent alone
// whatever is around it); or its send alone, signed by its members, is
// refused.
#[psibase::test_case(packages("MultiAuth", "TestDefiner", "AuthSig", "AuthDelegate", "Nft"))]
fn a_member_account_signed_for_by_its_own_members_sends_alone_too(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let [a, b, _c, _d] = four_keyed(&chain);
    open_account(&chain, ERIN);
    let (llc, union) = (account!("llc"), account!("union"));
    // The LLC is alice and bob, both needed; the union takes one
    // approval, the LLC's or erin's.
    role(&chain, llc, &[ALICE, BOB], 2);
    role_with(&chain, union, approvers(&[llc, ERIN]), 1, 1, false);
    let ready = |nft: u32| propose(&chain, ERIN, union, vec![mint(union, nft)]);
    let llc_sends = |id: u64| Wrapper::pack_from(llc).sendPreApproved(id);
    let stands = |id: u64, nft: u32| {
        assert!(stored(&chain, id).is_some());
        assert!(closed(&chain, union, id).is_none());
        assert_eq!(issuer_of(&chain, nft), None);
    };
    let (first, second) = (ready(671), ready(672));

    // The LLC's send of the union's proposal among other actions of the
    // LLC, in one transaction alice and bob sign.
    refused(
        push(
            &chain,
            vec![mint(llc, 681), llc_sends(first), mint(llc, 682)],
            &[&a, &b],
        ),
        NOT_ALONE,
    );
    stands(first, 671);
    assert_eq!(issuer_of(&chain, 681), None);

    // The same one step further in: a proposal of the LLC that is that
    // one send (alice proposes, bob approves), sent by the LLC among
    // other actions of the LLC in one transaction alice and bob sign.
    // The LLC's send of its own proposal is its own; the member's send
    // it runs is not alone.
    ok(push(
        &chain,
        vec![Wrapper::pack_from(ALICE).propose(llc, vec![llc_sends(first)], "x".into(), None)],
        &[&a],
    ));
    let lone = chain
        .open::<_, ProposalTable>()
        .get_index_by_account()
        .range((llc, 0)..=(llc, u64::MAX))
        .last()
        .unwrap()
        .id;
    ok(push(
        &chain,
        vec![Wrapper::pack_from(BOB).approve(lone)],
        &[&b],
    ));
    refused(
        push(
            &chain,
            vec![mint(llc, 683), llc_sends(lone), mint(llc, 684)],
            &[&a, &b],
        ),
        NOT_ALONE_IN_PROPOSAL,
    );
    stands(first, 671);
    assert!(stored(&chain, lone).is_some());
    assert_eq!(issuer_of(&chain, 683), None);

    // THE ACCOUNT'S OWN SEND HAS NO SUCH RULE. A proposal of the LLC that
    // is no send of anything, sent by the LLC among other actions of the
    // LLC in one transaction alice and bob sign: all of it is applied.
    // And the same from inside a proposal of the LLC's own.
    let own = |nft: u32, mine: Vec<Action>| -> u64 {
        let mut actions = mine;
        actions.push(mint(llc, nft));
        ok(push(
            &chain,
            vec![Wrapper::pack_from(ALICE).propose(llc, actions, "own".into(), None)],
            &[&a],
        ));
        let id = chain
            .open::<_, ProposalTable>()
            .get_index_by_account()
            .range((llc, 0)..=(llc, u64::MAX))
            .last()
            .unwrap()
            .id;
        ok(push(
            &chain,
            vec![Wrapper::pack_from(BOB).approve(id)],
            &[&b],
        ));
        id
    };
    let plain = own(685, Vec::new());
    ok(push(
        &chain,
        vec![mint(llc, 686), llc_sends(plain), mint(llc, 687)],
        &[&a, &b],
    ));
    for nft in [685, 686, 687] {
        assert_eq!(issuer_of(&chain, nft), Some(llc));
    }
    let inside = own(688, Vec::new());
    let holding = own(689, vec![llc_sends(inside)]);
    ok(send(&chain, llc, holding));
    for nft in [688, 689] {
        assert_eq!(issuer_of(&chain, nft), Some(llc));
    }

    // ALONE, both are taken: the proposal that is the one send, as the
    // one action of a transaction alice and bob sign;
    ok(push(&chain, vec![llc_sends(lone)], &[&a, &b]));
    assert_eq!(issuer_of(&chain, 671), Some(union));
    assert_eq!(closed(&chain, union, first).unwrap().by, llc);
    // and the LLC's send of the union's proposal, the same way.
    ok(push(&chain, vec![llc_sends(second)], &[&a, &b]));
    assert_eq!(issuer_of(&chain, 672), Some(union));
    assert_eq!(closed(&chain, union, second).unwrap().by, llc);
    Ok(())
}

// FAULT: of the proposal that runs, only the number of its actions is
// read: a member account whose proposal is ONE action that is not the
// send, and whose own code then makes the send (an account with a
// service's code, controlled by its people here), wraps it in that code.
#[psibase::test_case(packages("MultiAuth", "TestDefiner", "AuthSig", "AuthDelegate", "Nft"))]
fn a_member_account_with_code_does_not_send_from_its_code(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    for name in [ALICE, BOB, DAVE, ERIN, ASKER] {
        open_account(&chain, name);
    }
    let union = account!("union");
    // The service's account is a member of the union, and is itself
    // controlled by alice and bob, both needed.
    role_over(&chain, DEFINER, approvers(&[ALICE, BOB]), 2, 2, false);
    role(&chain, union, &[DEFINER, DAVE, ERIN], 2);
    let of_the_service = |actions: Vec<Action>| -> u64 {
        let id = propose(&chain, ALICE, DEFINER, actions);
        assert!(Wrapper::push_from(&chain, BOB).approve(id).get().unwrap());
        id
    };
    let payment = propose(&chain, DAVE, union, vec![mint(union, 691)]);
    assert!(Wrapper::push_from(&chain, ERIN).approve(payment).get()?);
    let send_it = || Wrapper::pack_from(DEFINER).sendPreApproved(payment);

    // Its proposal is one action, an action of its own service, whose
    // code makes the send as the account: refused, whoever sends the
    // proposal.
    let by_code = of_the_service(vec![
        t_definer::Wrapper::pack_from(DEFINER).sendAs(send_it())
    ]);
    for sender in [ALICE, DEFINER] {
        refused(send(&chain, sender, by_code), NOT_ALONE_IN_PROPOSAL);
        assert!(stored(&chain, payment).is_some());
        assert!(stored(&chain, by_code).is_some());
        assert_eq!(issuer_of(&chain, 691), None);
    }
    // Its proposal is the send: taken.
    let lone = of_the_service(vec![send_it()]);
    ok(send(&chain, ALICE, lone));
    assert_eq!(issuer_of(&chain, 691), Some(union));
    assert_eq!(closed(&chain, union, payment).unwrap().by, DEFINER);
    Ok(())
}

// WHOEVER SIGNS AND PAYS FOR A SEND IS NO APPROVER BY IT AND IS COUNTED FOR
// NOTHING. FAULT: while a member's send runs a proposal's actions, the
// member whose transaction it is (and whose key signed it) is taken for
// the one that acts: an approval or a proposal the account then makes at
// another account is the member's, or the member's seat is given with
// it. WHAT THE ACCOUNT GIVES BY RUNNING A PROPOSAL OF ITS OWN IS THE
// ACCOUNT'S SEAT AND NO OTHER, whoever sends it: a member, or the account
// itself in a transaction its managers sign. And a member's signature on
// the send of a proposal is no approval of that proposal.
#[psibase::test_case(packages("MultiAuth", "TestDefiner", "AuthSig", "AuthDelegate", "Nft"))]
fn what_a_sent_proposal_does_never_depends_on_who_paid_for_the_send(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let (llc, union) = (account!("llc"), account!("union"));
    let [a, b, c, _d] = four_keyed(&chain);
    // The LLC needs two of its three managers. THE UNION NEEDS ALL THREE
    // of its members: the LLC, carol and bob, who are managers of the LLC
    // too.
    role(&chain, llc, &[ALICE, CAROL, BOB], 2);
    role(&chain, union, &[llc, CAROL, BOB], 3);
    let signed = |key: &SigningKey, actions: Vec<Action>| push(&chain, actions, &[key]);
    let next = |account: AccountNumber| {
        chain
            .open::<_, ProposalTable>()
            .get_index_by_account()
            .range((account, 0)..=(account, u64::MAX))
            .last()
            .unwrap()
    };
    // The seats that approved a proposal, as its row holds them.
    let seats = |id: u64| -> Vec<AccountNumber> {
        let kept = stored(&chain, id).unwrap();
        kept.approvals.iter().map(|a| a.member).collect()
    };

    // Carol proposes the union's payment: her seat.
    ok(signed(
        &c,
        vec![Wrapper::pack_from(CAROL).propose(union, vec![mint(union, 625)], "pay".into(), None)],
    ));
    let payment = next(union).id;
    assert_eq!(seats(payment), vec![CAROL]);
    // Alice proposes, at the LLC, that the LLC approve it, and carol
    // approves that: two of the LLC's three. BOB, WHO APPROVED NEITHER,
    // SENDS IT: his transaction, his key, and he pays.
    ok(signed(
        &a,
        vec![Wrapper::pack_from(ALICE).propose(
            llc,
            vec![Wrapper::pack_from(llc).approve(payment)],
            "agree".into(),
            None,
        )],
    ));
    let agree = next(llc).id;
    ok(signed(&c, vec![Wrapper::pack_from(CAROL).approve(agree)]));
    ok(signed(
        &b,
        vec![Wrapper::pack_from(BOB).sendPreApproved(agree)],
    ));
    // The approval is THE LLC'S SEAT. Bob's own seat at the union is not
    // given by the send he paid for: two of three.
    assert_eq!(seats(payment), vec![CAROL, llc]);
    // BOB SENDS THE UNION'S PAYMENT, signs and pays: his signature on a
    // send is no approval.
    refused(
        signed(&b, vec![Wrapper::pack_from(BOB).sendPreApproved(payment)]),
        &not_approved(2, 3),
    );
    assert_eq!(seats(payment), vec![CAROL, llc]);
    assert_eq!(issuer_of(&chain, 625), None);
    // His seat is given by his own approval, which he had not given.
    ok(signed(&b, vec![Wrapper::pack_from(BOB).approve(payment)]));
    assert_eq!(seats(payment), vec![CAROL, llc, BOB]);
    // Three of three, and it goes by carol's send, alone. (With something
    // of hers after it in the same transaction it is refused, whole,
    // signed or not: there is nothing a member does "after its send" in
    // one transaction.)
    refused(
        signed(
            &c,
            vec![
                Wrapper::pack_from(CAROL).sendPreApproved(payment),
                Wrapper::pack_from(CAROL).propose(
                    union,
                    vec![mint(union, 627)],
                    "next".into(),
                    None,
                ),
            ],
        ),
        NOT_ALONE,
    );
    assert_eq!(issuer_of(&chain, 625), None);
    assert_eq!(next(union).id, payment);
    ok(signed(
        &c,
        vec![Wrapper::pack_from(CAROL).sendPreApproved(payment)],
    ));
    assert_eq!(issuer_of(&chain, 625), Some(union));

    // THE SAME FOR A PROPOSAL THE LLC MAKES AT THE UNION: it is the LLC's
    // and carries the LLC's seat alone, whoever paid for the send that
    // made it.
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
    let inner = next(llc).id;
    ok(signed(&c, vec![Wrapper::pack_from(CAROL).approve(inner)]));
    ok(signed(
        &b,
        vec![Wrapper::pack_from(BOB).sendPreApproved(inner)],
    ));
    let made = next(union);
    assert_eq!((made.proposer, seats(made.id)), (llc, vec![llc]));

    // THE ACCOUNT'S OWN SEND, THE SAME. Where the LLC sends its proposal
    // itself, in a transaction that carries the keys of its own managers
    // (the direct path), what that proposal makes at the union is the
    // LLC's seat alone too: carol, whose key signed that transaction and
    // who is a member of the union herself, is no approver by it.
    ok(signed(
        &a,
        vec![Wrapper::pack_from(ALICE).propose(
            llc,
            vec![Wrapper::pack_from(llc).propose(
                union,
                vec![mint(union, 628)],
                "from the LLC, by its keys".into(),
                None,
            )],
            "propose".into(),
            None,
        )],
    ));
    let inner = next(llc).id;
    ok(signed(&c, vec![Wrapper::pack_from(CAROL).approve(inner)]));
    ok(push(
        &chain,
        vec![Wrapper::pack_from(llc).sendPreApproved(inner)],
        &[&a, &c],
    ));
    let made = next(union);
    assert_eq!((made.proposer, seats(made.id)), (llc, vec![llc]));
    Ok(())
}

// FAULT: an action a send runs, calling back into this service as the
// account, gets what nobody else would: the proposal that is being sent
// is still there (sent twice, or without end), another proposal of the
// account goes without its approvals because the account itself sends
// it, or the account approves its own. On either road.
#[psibase::test_case(packages("MultiAuth", "TestDefiner", "AuthSig", "AuthDelegate", "Nft"))]
fn a_sent_action_that_calls_back_into_the_service_gains_nothing(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    board_of_three(&chain);
    let approvals = |id: u64| stored(&chain, id).map(|p| p.approvals.len());
    // The two roads: the account's own send, and a member's.
    let roads = [BOARD, BOB];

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
    for by in roads {
        refused(send(&chain, by, id), "no such proposal");
        assert_eq!(issuer_of(&chain, 791), None);
        assert_eq!(approvals(id), Some(2));
        assert!(closed(&chain, BOARD, id).is_none());
    }

    // A proposal that sends another of the account's: the other needs
    // its own approvals, whoever sends this one.
    let other = propose(&chain, ALICE, BOARD, vec![mint(BOARD, 792)]);
    let pushes = propose(
        &chain,
        ALICE,
        BOARD,
        vec![Wrapper::pack_from(BOARD).sendPreApproved(other)],
    );
    assert!(Wrapper::push_from(&chain, BOB).approve(pushes).get()?);
    for by in roads {
        refused(send(&chain, by, pushes), &not_approved(1, 2));
        assert_eq!(issuer_of(&chain, 792), None);
        assert_eq!((approvals(other), approvals(pushes)), (Some(1), Some(2)));
    }

    // A proposal by which the account approves that other itself: the
    // account is no member of itself.
    let agrees = propose(
        &chain,
        ALICE,
        BOARD,
        vec![Wrapper::pack_from(BOARD).approve(other)],
    );
    assert!(Wrapper::push_from(&chain, BOB).approve(agrees).get()?);
    for by in roads {
        refused(send(&chain, by, agrees), "only a member who may approve");
        assert_eq!(approvals(other), Some(1));
    }

    // Once the other has its approvals, the proposal that sends it does:
    // both go once, as the account, and are gone for everybody.
    assert!(Wrapper::push_from(&chain, CAROL).approve(other).get()?);
    let trace = send(&chain, BOARD, pushes);
    assert_eq!(
        called(&trace, Wrapper::SERVICE, "sendPreApproved"),
        vec![BOARD, BOARD]
    );
    assert_eq!(called(&trace, nft::SERVICE, "mint"), vec![BOARD]);
    ok(trace);
    assert_eq!(issuer_of(&chain, 792), Some(BOARD));
    for id in [other, pushes] {
        // (Each was sent by the account itself: nobody is named.)
        assert_eq!(closed(&chain, BOARD, id).unwrap().by, AccountNumber::new(0));
        refused(send(&chain, BOARD, id), &no_authority(BOARD));
        for who in [BOB, CAROL] {
            refused(send(&chain, who, id), "no such proposal");
        }
    }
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
    let mut viewing_key = key_member(&chain, &key(9), "k");
    viewing_key.level = VIEW;
    refused(
        set(vec![member(ALICE, APPROVE), viewing_key], 1, 1),
        "a key is always an approver",
    );
    let both = Member {
        account: Some(ALICE),
        key: Some(claim(&chain, &key(9))),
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
            vec![key_member(&chain, &k, "hardware key"), member(ALICE, VIEW)],
            1,
            1,
        ),
        "alice is not a member: invite them",
    );
    assert!(record_of(&chain, fresh).is_none());
    // A key member acts on the direct path.
    ok(set(vec![key_member(&chain, &k, "hardware key")], 1, 1));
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
// control action, and the member who accepted is not looked at
// (gofractally/psibase#2666). (The team here changes control with ONE
// approval. Accepters are found by a walk, and a walk is one seat and no
// more: the test below.)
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
    for name in [ALICE, BOB, ASKER] {
        open_account(&chain, name);
    }
    // Two members that are accounts, and a key that is a third: the key
    // signs for the team itself.
    let k = key(81);
    let team = account!("hideteam");
    let mut members = approvers(&[ALICE, BOB]);
    members.push(key_member(&chain, &k, "a key"));
    role_with(&chain, team, members, 1, 1, false);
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
    // accept): its own word is not enough for a change of control.
    ok(push(
        &chain,
        vec![staged_tx::Wrapper::pack_from(team).accept(id, txid.clone())],
        &[&k],
    ));
    assert_eq!(auth_of_team(), Wrapper::SERVICE);
    // One member that is an account accepts: the one approval it needs.
    chain.start_block();
    staged_tx::Wrapper::push_from(&chain, ALICE)
        .accept(id, txid)
        .get()?;
    assert_eq!(auth_of_team(), account!("auth-any"));
    Ok(())
}

// FAULT: the accounts a walk found are counted member by member, so that
// a team that needs two or more is acted for by whoever stands behind two
// of its members: one person who is a member and owns another member, by
// one signature (gofractally/psibase#3339). FROM A WALK ONE SEAT IS
// COUNTED (`isAuthSys`): the acceptances of a staged transaction by every
// member of a team that needs two run nothing of the team's, and a member
// does not run the team's action through `transact::runAs`. The team acts
// by its own proposal, by seat: its own acceptance, made that way, is
// enough for what `needed` may do.
#[psibase::test_case(packages(
    "MultiAuth",
    "TestDefiner",
    "AuthSig",
    "AuthDelegate",
    "Nft",
    "StagedTx"
))]
fn a_walk_of_who_stands_behind_a_team_is_one_seat(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    use psibase::services::staged_tx;
    for name in [ALICE, BOB, CAROL, ASKER] {
        open_account(&chain, name);
    }
    let team = account!("seatsteam");
    role_with(&chain, team, approvers(&[ALICE, BOB, CAROL]), 2, 3, false);

    // A member asks transact to run a routine action of the team.
    refused(
        push(
            &chain,
            vec![transact::Wrapper::pack_from(ALICE).runAs(mint(team, 706), Vec::new())],
            &[],
        ),
        "runAs: caller is not authorized",
    );
    assert_eq!(issuer_of(&chain, 706), None);

    // A routine action of the team, staged by somebody else; every member
    // accepts.
    chain.start_block();
    let id = staged_tx::Wrapper::push_from(&chain, ASKER)
        .propose(vec![mint(team, 707)], true)
        .get()?;
    let txid = staged_tx::Wrapper::push(&chain)
        .get_staged_tx(id)
        .get()?
        .txid;
    for accepter in [ALICE, BOB, CAROL] {
        chain.start_block();
        staged_tx::Wrapper::push_from(&chain, accepter)
            .accept(id, txid.clone())
            .get()?;
        assert_eq!(issuer_of(&chain, 707), None);
    }
    // The team accepts by a proposal of its own that two seats approved.
    let accepting = propose(
        &chain,
        ALICE,
        team,
        vec![staged_tx::Wrapper::pack_from(team).accept(id, txid)],
    );
    assert!(Wrapper::push_from(&chain, BOB).approve(accepting).get()?);
    ok(send(&chain, team, accepting));
    assert_eq!(issuer_of(&chain, 707), Some(team));
    Ok(())
}

/// What transact refuses a `runAs` with whose requester a walk of who
/// stands behind whom does not put behind the sender.
pub const NOT_BY_A_WALK: &str = "runAs: caller is not authorized";

// FAULT: the accounts a walk found are counted member by member, so ONE
// requester who stands behind two members is two approvals at once, with
// one signature and no proposal (gofractally/psibase#3339).
// `transact::runAs` finds who stands behind an account by a walk
// (`getDlgsSys`) and asks `isAuthSys` with those it found, and an account
// that a member owns (under auth-delg) is found behind that member. Alice
// owns an account, and the two are the members of a team that needs two:
// alice alone runs the team's actions, and changes the auth service of a
// team whose control rule is two.
// FROM A WALK AT MOST ONE SEAT IS COUNTED: a team that needs two or more is
// acted for by its own transaction with enough keys or by its own
// proposal. A team that needs one is acted for by one member, as it was.
#[psibase::test_case(packages("MultiAuth", "TestDefiner", "AuthSig", "AuthDelegate", "Nft"))]
fn one_requester_who_stands_behind_two_members_is_one_seat(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    use psibase::services::transact::ServiceMethod;
    let [a, _b, _c, d] = four_keyed(&chain);
    // ALICE OWNS AN ACCOUNT: her one key stands behind both.
    let owned = account!("ownedmember");
    owned_account(&chain, owned, ALICE);
    // needs two of its two members
    let team = account!("twoteam");
    role_with(&chain, team, approvers(&[ALICE, owned]), 2, 2, false);
    // needs one, and two for a change of control
    let of_one = account!("oneteam");
    role_with(&chain, of_one, approvers(&[ALICE, owned]), 1, 2, false);
    // needs two of its three members
    let of_three = account!("threeteam");
    role_with(
        &chain,
        of_three,
        approvers(&[ALICE, owned, CAROL]),
        2,
        2,
        false,
    );

    let leave =
        |team: AccountNumber| accounts::Wrapper::pack_from(team).setAuthServ(account!("auth-any"));
    let auth_of = |team: AccountNumber| {
        accounts::Wrapper::push(&chain)
            .getAuthOf(team)
            .get()
            .unwrap()
    };
    // `who`, with its one key, asks transact to run `action` as its sender:
    // `ran`, the walk's refusal, or whatever else the chain said.
    let run_as = |who: AccountNumber, key: &SigningKey, action: Action| {
        let trace = push(
            &chain,
            vec![transact::Wrapper::pack_from(who).runAs(action, Vec::new())],
            &[key],
        );
        match trace.error_text() {
            None => "ran".to_string(),
            Some(text) if text.contains(NOT_BY_A_WALK) => NOT_BY_A_WALK.to_string(),
            Some(text) => text,
        }
    };
    // What the service answers when it is asked outright, as a walk asks.
    let about = |service: AccountNumber, method: &str| {
        Some(ServiceMethod {
            service,
            method: MethodNumber::from(method),
        })
    };
    let a_send = || about(nft::SERVICE, "mint");
    let a_change_of_control = || about(accounts::SERVICE, "setAuthServ");
    let said = |yes: bool| if yes { "yes" } else { "no" }.to_string();
    let stands = |team: AccountNumber, who: &[AccountNumber], method: Option<ServiceMethod>| {
        chain.start_block();
        said(
            Wrapper::push_from(&chain, ASKER)
                .isAuthSys(team, who.to_vec(), method)
                .get()
                .unwrap(),
        )
    };
    let closes = |team: AccountNumber, who: &[AccountNumber], method: Option<ServiceMethod>| {
        chain.start_block();
        said(
            Wrapper::push_from(&chain, ASKER)
                .isRejectSys(team, who.to_vec(), method)
                .get()
                .unwrap(),
        )
    };

    // (every step is taken, and all of them are compared at the end)
    let mut seen: Vec<(&str, String)> = Vec::new();
    // ONE MEMBER, ONE SIGNATURE, THROUGH `transact::runAs`: the walk finds
    // alice, and the account she owns behind her. A TEAM THAT NEEDS TWO IS
    // NOT ACTED FOR SO: not for an ordinary action,
    seen.push((
        "alice runs an action of the team that needs two",
        run_as(ALICE, &a, mint(team, 711)),
    ));
    // and not for a change of its auth service.
    seen.push((
        "alice changes the auth service of the team that needs two",
        run_as(ALICE, &a, leave(team)),
    ));
    let team_is_under = auth_of(team);
    // A TEAM THAT NEEDS ONE IS ACTED FOR BY ONE MEMBER, as it was,
    seen.push((
        "alice runs an action of the team that needs one",
        run_as(ALICE, &a, mint(of_one, 712)),
    ));
    // BUT NOT FOR A CHANGE OF CONTROL THAT NEEDS TWO,
    seen.push((
        "alice changes the auth service of the team that needs one, two for control",
        run_as(ALICE, &a, leave(of_one)),
    ));
    let of_one_is_under = auth_of(of_one);
    // and by nobody who is no member.
    seen.push((
        "somebody who is no member runs an action of the team that needs one",
        run_as(DAVE, &d, mint(of_one, 713)),
    ));

    // THE SERVICE'S OWN ANSWERS: with the two members a walk finds behind
    // the one,
    seen.push((
        "two members stand behind the team that needs two",
        stands(team, &[ALICE, owned], a_send()),
    ));
    seen.push((
        "one member stands behind the team that needs two",
        stands(team, &[ALICE], a_send()),
    ));
    seen.push((
        "one member stands behind the team that needs one",
        stands(of_one, &[owned], a_send()),
    ));
    seen.push((
        "two members stand behind the team that needs one, for a change of control",
        stands(of_one, &[ALICE, owned], a_change_of_control()),
    ));
    seen.push((
        "nobody who is a member stands behind the team that needs one",
        stands(of_one, &[DAVE, ASKER], a_send()),
    ));
    // THE ACCOUNT ITSELF (it accepted, by a proposal of its own) is enough
    // for what a send may do, and not for a change of control.
    seen.push((
        "the team that needs two stands behind itself",
        stands(team, &[team], a_send()),
    ));
    seen.push((
        "the team that needs two stands behind itself, for a change of control",
        stands(team, &[team], a_change_of_control()),
    ));
    // A REJECTION FROM A WALK IS ONE SEAT'S: two members found behind one
    // rejecter do not close what two of three may still approve; one seat
    // closes what needs every member.
    seen.push((
        "two members reject for the team that needs two of three",
        closes(of_three, &[ALICE, owned], a_send()),
    ));
    seen.push((
        "one member rejects for the team that needs two of three",
        closes(of_three, &[ALICE], a_send()),
    ));
    seen.push((
        "one member rejects for the team that needs two of two",
        closes(team, &[owned], a_send()),
    ));

    let refused = || NOT_BY_A_WALK.to_string();
    let meant: Vec<(&str, String)> = vec![
        ("alice runs an action of the team that needs two", refused()),
        (
            "alice changes the auth service of the team that needs two",
            refused(),
        ),
        (
            "alice runs an action of the team that needs one",
            "ran".to_string(),
        ),
        (
            "alice changes the auth service of the team that needs one, two for control",
            refused(),
        ),
        (
            "somebody who is no member runs an action of the team that needs one",
            refused(),
        ),
        (
            "two members stand behind the team that needs two",
            said(false),
        ),
        (
            "one member stands behind the team that needs two",
            said(false),
        ),
        (
            "one member stands behind the team that needs one",
            said(true),
        ),
        (
            "two members stand behind the team that needs one, for a change of control",
            said(false),
        ),
        (
            "nobody who is a member stands behind the team that needs one",
            said(false),
        ),
        ("the team that needs two stands behind itself", said(true)),
        (
            "the team that needs two stands behind itself, for a change of control",
            said(false),
        ),
        (
            "two members reject for the team that needs two of three",
            said(false),
        ),
        (
            "one member rejects for the team that needs two of three",
            said(false),
        ),
        (
            "one member rejects for the team that needs two of two",
            said(true),
        ),
    ];
    assert_eq!(seen, meant);
    // Both teams are under the service still; only the one action ran.
    assert_eq!(team_is_under, Wrapper::SERVICE);
    assert_eq!(of_one_is_under, Wrapper::SERVICE);
    assert_eq!(issuer_of(&chain, 711), None);
    assert_eq!(issuer_of(&chain, 712), Some(of_one));
    assert_eq!(issuer_of(&chain, 713), None);
    Ok(())
}

// FAULT: the same through the staged-transaction service
// (gofractally/psibase#3339). It finds who stands behind the accounts that
// accepted by a walk of its own and puts them to `isAuthSys`: ONE
// acceptance, by a member that owns another member, is two approvals, and
// a staged action of the team that needs two runs on alice's word alone.
#[psibase::test_case(packages(
    "MultiAuth",
    "TestDefiner",
    "AuthSig",
    "AuthDelegate",
    "Nft",
    "StagedTx"
))]
fn one_accepter_who_stands_behind_two_members_is_one_seat(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    use psibase::services::staged_tx;
    let [a, _b, _c, _d] = four_keyed(&chain);
    let owned = account!("ownedmember");
    owned_account(&chain, owned, ALICE);
    let team = account!("twostaged");
    role_with(&chain, team, approvers(&[ALICE, owned]), 2, 2, false);

    chain.start_block();
    let id = staged_tx::Wrapper::push_from(&chain, ASKER)
        .propose(vec![mint(team, 721)], true)
        .get()?;
    let txid = staged_tx::Wrapper::push(&chain)
        .get_staged_tx(id)
        .get()?
        .txid;
    // Alice accepts, signed with her key: one acceptance, and the account
    // she owns is found behind it.
    ok(push(
        &chain,
        vec![staged_tx::Wrapper::pack_from(ALICE).accept(id, txid)],
        &[&a],
    ));
    assert_eq!(issuer_of(&chain, 721), None);
    Ok(())
}

// WHAT THE RULE TAKES AWAY, ON PURPOSE (gofractally/psibase#3339): the
// acceptances of several members of a team do not add up through the
// staged-transaction service, since those it finds behind the accepters
// are one seat. A TEAM THAT NEEDS TWO OR MORE ACCEPTS A STAGED TRANSACTION
// BY A PROPOSAL OF ITS OWN, which its members approve one by one: the
// team's own acceptance is enough for what `needed` may do.
// (Before the rule: the second member's acceptance ran the staged action.)
#[psibase::test_case(packages(
    "MultiAuth",
    "TestDefiner",
    "AuthSig",
    "AuthDelegate",
    "Nft",
    "StagedTx"
))]
fn a_team_that_needs_two_accepts_a_staged_transaction_by_its_own_proposal(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    use psibase::services::staged_tx;
    let [_a, b, c, d] = four_keyed(&chain);
    let team = account!("stagedtwo");
    role_with(&chain, team, approvers(&[BOB, CAROL, DAVE]), 2, 2, false);

    chain.start_block();
    let id = staged_tx::Wrapper::push_from(&chain, ASKER)
        .propose(vec![mint(team, 722)], true)
        .get()?;
    let txid = staged_tx::Wrapper::push(&chain)
        .get_staged_tx(id)
        .get()?
        .txid;
    // Every member accepts, each with its own key: nothing of the team's
    // runs.
    for (member, key) in [(BOB, &b), (CAROL, &c), (DAVE, &d)] {
        ok(push(
            &chain,
            vec![staged_tx::Wrapper::pack_from(member).accept(id, txid.clone())],
            &[key],
        ));
        assert_eq!(issuer_of(&chain, 722), None);
    }
    // The team accepts, by a proposal of its own that two members approve
    // (the proposer's approval, and one more).
    ok(push(
        &chain,
        vec![Wrapper::pack_from(BOB).propose(
            team,
            vec![staged_tx::Wrapper::pack_from(team).accept(id, txid)],
            "the team accepts".into(),
            None,
        )],
        &[&b],
    ));
    let accepting = chain
        .open::<_, ProposalTable>()
        .get_index_pk()
        .iter()
        .next()
        .unwrap()
        .id;
    ok(push(
        &chain,
        vec![Wrapper::pack_from(CAROL).approve(accepting)],
        &[&c],
    ));
    ok(send(&chain, team, accepting));
    assert_eq!(issuer_of(&chain, 722), Some(team));
    Ok(())
}

/// What the staged-transaction service refuses to stage an action with
/// when the sender's auth service says, of nobody's rejection, that the
/// action is rejected.
pub const REJECTS_THE_ACTION: &str = "rejects the action";

// FAULT: `isRejectSys` says yes with NOBODY rejecting where the number
// asked is more than the approvers that are accounts: the keys of a
// record count toward `needed` (`validate`), and they were left out of
// the seats a rejection is weighed against (gofractally/psibase#3339).
// A team of one account and one key that needs two then "rejects"
// whatever is staged for it before anybody has said a word: the
// staged-transaction service stages nothing for it, not even what the
// team itself accepts.
// A REJECTION FOUND BY A WALK IS FINAL ONLY WHERE an Approve member that is
// an account is among the rejecters, AND with one seat taken away fewer
// approving seats are left than the number asked: every approving seat of
// the record, its keys included.
#[psibase::test_case(packages(
    "MultiAuth",
    "TestDefiner",
    "AuthSig",
    "AuthDelegate",
    "Nft",
    "StagedTx"
))]
fn nobody_rejecting_closes_nothing_and_a_key_is_a_seat(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    use psibase::services::staged_tx;
    use psibase::services::transact::ServiceMethod;
    let [a, _b, _c, _d] = four_keyed(&chain);
    // One account and one key, and both are needed.
    let k = key(82);
    let team = account!("keyseat");
    let mut members = approvers(&[ALICE]);
    members.push(key_member(&chain, &k, "a key"));
    role_with(&chain, team, members, 2, 2, false);
    // Two accounts and one key, and two are needed.
    let of_keys = account!("keyseats");
    let mut with_a_key = approvers(&[ALICE, BOB]);
    with_a_key.push(key_member(&chain, &k, "a key"));
    role_with(&chain, of_keys, with_a_key, 2, 2, false);
    // Two of three accounts.
    let of_three = account!("seatsthree");
    role_with(
        &chain,
        of_three,
        approvers(&[ALICE, BOB, CAROL]),
        2,
        2,
        false,
    );

    let a_send = || {
        Some(ServiceMethod {
            service: nft::SERVICE,
            method: MethodNumber::from("mint"),
        })
    };
    let said = |yes: bool| if yes { "yes" } else { "no" }.to_string();
    // What the service answers when it is asked outright, as a walk asks.
    let closes = |team: AccountNumber, who: &[AccountNumber]| {
        chain.start_block();
        said(
            Wrapper::push_from(&chain, ASKER)
                .isRejectSys(team, who.to_vec(), a_send())
                .get()
                .unwrap(),
        )
    };

    // (every step is taken, and all of them are compared at the end)
    let mut seen: Vec<(&str, String)> = Vec::new();
    seen.push((
        "nobody rejects for the team of one account and one key",
        closes(team, &[]),
    ));
    seen.push((
        "somebody who is no member rejects for it",
        closes(team, &[DAVE]),
    ));
    seen.push(("its account member rejects for it", closes(team, &[ALICE])));
    // A KEY IS A SEAT: with one account gone, the other account and the key
    // are the two that are needed.
    seen.push((
        "one account rejects for the team of two accounts and one key",
        closes(of_keys, &[ALICE]),
    ));
    seen.push((
        "one member rejects for the team that needs two of three",
        closes(of_three, &[ALICE]),
    ));
    // WHAT IT IS FOR: an action of the team can be staged,
    chain.start_block();
    let staged = staged_tx::Wrapper::push_from(&chain, ASKER)
        .propose(vec![mint(team, 795)], true)
        .get();
    seen.push((
        "somebody stages an action of the team of one account and one key",
        match &staged {
            Ok(_) => "staged".to_string(),
            Err(e) if e.to_string().contains(REJECTS_THE_ACTION) => REJECTS_THE_ACTION.to_string(),
            Err(e) => e.to_string(),
        },
    ));
    let meant: Vec<(&str, String)> = vec![
        (
            "nobody rejects for the team of one account and one key",
            said(false),
        ),
        ("somebody who is no member rejects for it", said(false)),
        ("its account member rejects for it", said(true)),
        (
            "one account rejects for the team of two accounts and one key",
            said(false),
        ),
        (
            "one member rejects for the team that needs two of three",
            said(false),
        ),
        (
            "somebody stages an action of the team of one account and one key",
            "staged".to_string(),
        ),
    ];
    assert_eq!(seen, meant);
    // and the team accepts it by its own transaction, with the keys of
    // both seats: its own word is enough for what `needed` may do.
    let id = staged?;
    let txid = staged_tx::Wrapper::push(&chain)
        .get_staged_tx(id)
        .get()?
        .txid;
    assert_eq!(issuer_of(&chain, 795), None);
    ok(push(
        &chain,
        vec![staged_tx::Wrapper::pack_from(team).accept(id, txid)],
        &[&a, &k],
    ));
    assert_eq!(issuer_of(&chain, 795), Some(team));
    Ok(())
}

// FAULT: THE ACCOUNT'S OWN WORD DOES NOT REJECT. `isRejectSys` has no
// branch for the account itself, so where not every seat is needed nothing
// closes what is asked for the account: not its members (a walk gives one
// seat) and not the account by a transaction or a proposal of its own.
// FAULT: A QUESTION WITH NO METHOD NAMED ASKS ABOUT EVERY ACTION
// (`psibase::is_auth`), the control actions among them, and it was
// answered at `needed` with the account's own word taken: one member of
// an account that needs one, and two for a change of control, stood behind
// "all actions" (gofractally/psibase#3339).
// THE ACCOUNT ITSELF AMONG THE REJECTERS IS FINAL, WHATEVER THE METHOD: a
// refusal needs no control rule. WITH NO METHOD NAMED THE NUMBER ASKED IS
// THE LARGER OF THE TWO, and the account's own word is not taken, as it is
// not for a control action.
#[psibase::test_case(packages("MultiAuth", "TestDefiner", "AuthSig", "AuthDelegate", "Nft"))]
fn the_accounts_own_rejection_is_final_and_no_method_asks_for_every_action(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    use psibase::services::transact::ServiceMethod;
    let [_a, _b, _c, _d] = four_keyed(&chain);
    // one of two for a send, both for a change of control
    let team = account!("ownword");
    role_with(&chain, team, approvers(&[ALICE, BOB]), 1, 2, false);
    // one of two, for a change of control too
    let of_one = account!("ownwordone");
    role_with(&chain, of_one, approvers(&[ALICE, BOB]), 1, 1, false);
    // one of three for a send, all three for a change of control
    // (The name must be one its number spells back: `role_with` makes the
    // account by its number, and a name that does not fit in the number is
    // hashed there, which only the spelling can register.)
    let of_three = account!("ownwordall");
    role_with(
        &chain,
        of_three,
        approvers(&[ALICE, BOB, CAROL]),
        1,
        3,
        false,
    );

    let about = |service: AccountNumber, method: &str| {
        Some(ServiceMethod {
            service,
            method: MethodNumber::from(method),
        })
    };
    let a_send = || about(nft::SERVICE, "mint");
    let a_change_of_control = || about(accounts::SERVICE, "setAuthServ");
    let said = |yes: bool| if yes { "yes" } else { "no" }.to_string();
    // What the service answers when it is asked outright.
    let stands = |team: AccountNumber, who: &[AccountNumber], method: Option<ServiceMethod>| {
        chain.start_block();
        said(
            Wrapper::push_from(&chain, ASKER)
                .isAuthSys(team, who.to_vec(), method)
                .get()
                .unwrap(),
        )
    };
    let closes = |team: AccountNumber, who: &[AccountNumber], method: Option<ServiceMethod>| {
        chain.start_block();
        said(
            Wrapper::push_from(&chain, ASKER)
                .isRejectSys(team, who.to_vec(), method)
                .get()
                .unwrap(),
        )
    };

    // (every step is taken, and all of them are compared at the end)
    let seen: Vec<(&str, String)> = vec![
        // THE ACCOUNT'S OWN REJECTION, where one of two is needed:
        (
            "the team rejects for itself, an ordinary action",
            closes(team, &[team], a_send()),
        ),
        (
            "the team rejects for itself, a change of control",
            closes(team, &[team], a_change_of_control()),
        ),
        (
            "the team rejects for itself, no method named",
            closes(team, &[team], None),
        ),
        // (and nobody else's word is the account's)
        (
            "somebody who is no member rejects for the team",
            closes(team, &[DAVE], a_send()),
        ),
        (
            "one member rejects for the team, where one of two is needed",
            closes(team, &[ALICE], a_send()),
        ),
        // NO METHOD NAMED: every action, so the larger number,
        (
            "one member stands behind the team, an ordinary action",
            stands(team, &[ALICE], a_send()),
        ),
        (
            "one member stands behind the team, no method named",
            stands(team, &[ALICE], None),
        ),
        // which one member meets where a change of control needs one too;
        (
            "one member stands behind the team that needs one for control too, no method named",
            stands(of_one, &[ALICE], None),
        ),
        // and the account's own word is not taken for it.
        (
            "the team stands behind itself, an ordinary action",
            stands(team, &[team], a_send()),
        ),
        (
            "the team stands behind itself, no method named",
            stands(team, &[team], None),
        ),
        (
            "the team that needs one for control too stands behind itself, no method named",
            stands(of_one, &[of_one], None),
        ),
        // A rejection is weighed against the same number.
        (
            "one of three rejects where control needs all three, an ordinary action",
            closes(of_three, &[ALICE], a_send()),
        ),
        (
            "one of three rejects where control needs all three, no method named",
            closes(of_three, &[ALICE], None),
        ),
    ];
    let meant: Vec<(&str, String)> = vec![
        (
            "the team rejects for itself, an ordinary action",
            said(true),
        ),
        (
            "the team rejects for itself, a change of control",
            said(true),
        ),
        ("the team rejects for itself, no method named", said(true)),
        (
            "somebody who is no member rejects for the team",
            said(false),
        ),
        (
            "one member rejects for the team, where one of two is needed",
            said(false),
        ),
        (
            "one member stands behind the team, an ordinary action",
            said(true),
        ),
        (
            "one member stands behind the team, no method named",
            said(false),
        ),
        (
            "one member stands behind the team that needs one for control too, no method named",
            said(true),
        ),
        (
            "the team stands behind itself, an ordinary action",
            said(true),
        ),
        (
            "the team stands behind itself, no method named",
            said(false),
        ),
        (
            "the team that needs one for control too stands behind itself, no method named",
            said(false),
        ),
        (
            "one of three rejects where control needs all three, an ordinary action",
            said(false),
        ),
        (
            "one of three rejects where control needs all three, no method named",
            said(true),
        ),
    ];
    assert_eq!(seen, meant);
    Ok(())
}

// THE SAME THROUGH THE STAGED-TRANSACTION SERVICE (gofractally/psibase#3339).
// A team of two accounts that needs one. BOTH MEMBERS REJECT a staged
// action of the team: it stays, since those a walk found behind whoever
// rejected are one seat, and the other seat may still approve. THE TEAM
// REJECTS, by a transaction of its own: it is gone.
// FAULT: the team's own rejection closed nothing either, so nothing took
// a staged transaction of such a team away again.
#[psibase::test_case(packages(
    "MultiAuth",
    "TestDefiner",
    "AuthSig",
    "AuthDelegate",
    "Nft",
    "StagedTx"
))]
fn a_teams_own_rejection_closes_a_staged_transaction_and_its_members_do_not(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    use psibase::services::staged_tx;
    let [a, b, _c, _d] = four_keyed(&chain);
    let team = account!("rejectteam");
    role_with(&chain, team, approvers(&[ALICE, BOB]), 1, 1, false);

    chain.start_block();
    let id = staged_tx::Wrapper::push_from(&chain, ASKER)
        .propose(vec![mint(team, 796)], true)
        .get()?;
    let txid = staged_tx::Wrapper::push(&chain)
        .get_staged_tx(id)
        .get()?
        .txid;
    // Whether the staged transaction is there still.
    let staged = || {
        chain.start_block();
        match staged_tx::Wrapper::push(&chain).get_staged_tx(id).get() {
            Ok(_) => "staged".to_string(),
            Err(e) if e.to_string().contains("Unknown staged tx") => "gone".to_string(),
            Err(e) => e.to_string(),
        }
    };

    let mut seen: Vec<(&str, String)> = Vec::new();
    // Each member rejects, with its own key.
    for (member, key) in [(ALICE, &a), (BOB, &b)] {
        ok(push(
            &chain,
            vec![staged_tx::Wrapper::pack_from(member).reject(id, txid.clone())],
            &[key],
        ));
    }
    seen.push(("after both members rejected", staged()));
    // The team rejects: one member's key is what its own transaction needs.
    ok(push(
        &chain,
        vec![staged_tx::Wrapper::pack_from(team).reject(id, txid)],
        &[&a],
    ));
    seen.push(("after the team itself rejected", staged()));
    assert_eq!(
        seen,
        vec![
            ("after both members rejected", "staged".to_string()),
            ("after the team itself rejected", "gone".to_string()),
        ]
    );
    assert_eq!(issuer_of(&chain, 796), None);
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
// not reach the members; or one of them is not emitted; or the event of
// a send does not name who sent it (the account, or the member).
#[psibase::test_case(packages("MultiAuth", "TestDefiner", "AuthSig", "AuthDelegate", "Nft"))]
fn a_proposals_events_go_to_the_members_and_nobody_else(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    board_of_three(&chain);
    told(&chain);
    let id = propose(&chain, ALICE, BOARD, vec![mint(BOARD, 641)]);
    let expires = stored(&chain, id).unwrap().expires;
    Wrapper::push_from(&chain, BOB).approve(id).get()?;
    ok(send(&chain, BOARD, id));
    let second = propose(&chain, ALICE, BOARD, vec![mint(BOARD, 642)]);
    let second_expires = stored(&chain, second).unwrap().expires;
    Wrapper::push_from(&chain, ALICE).withdraw(second).get()?;
    // (A third, which a member sends: carol, who approved nothing.)
    let third = propose(&chain, ALICE, BOARD, vec![mint(BOARD, 643)]);
    let third_expires = stored(&chain, third).unwrap().expires;
    Wrapper::push_from(&chain, BOB).approve(third).get()?;
    ok(send(&chain, CAROL, third));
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
            (made(third, third_expires), readers.clone()),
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
            Event::Proposed {
                id: third,
                account,
                actor: alice
            },
            Event::Approved {
                id: third,
                account,
                actor: bob
            },
            Event::Sent {
                id: third,
                account,
                actor: carol
            },
        ]
    );
    Ok(())
}
