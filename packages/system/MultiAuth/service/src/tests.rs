//! `auth-multi` on a tester chain: the direct path, proposals, who sets
//! the set, the reads, the bounds; and the producers' authority defined by
//! the producers service (`producers.rs`).

#![allow(non_snake_case)]

mod producers;

use crate::events::Event;
use crate::tables::{AuthSet, AuthSetTable, Proposal, ProposalTable};
use crate::{Wrapper, MAX_ACTIONS, MAX_ACTION_BYTES, MAX_LIFETIME, MAX_MEMBERS, MAX_REASON_BYTES};
use crate::{MIN_LIFETIME, NO, RW};
use p256::ecdsa::{signature::hazmat::PrehashSigner, Signature, SigningKey};
use p256::pkcs8::EncodePublicKey;
use psibase::services::{accounts, auth_delegate, auth_sig, nft};
use psibase::*;

pub const ALICE: AccountNumber = account!("alice");
pub const BOB: AccountNumber = account!("bob");
pub const CAROL: AccountNumber = account!("carol");
pub const DAVE: AccountNumber = account!("dave");
pub const BOARD: AccountNumber = account!("board");
/// An account on auth-any that only asks.
pub const ASKER: AccountNumber = account!("asker");
pub const HOUR: u32 = 3600;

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
/// their claims): with none, unsigned.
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

/// Puts a new account under auth-multi: its row first, then the service,
/// then its members into the registry of roles.
pub fn role(chain: &Chain, name: AccountNumber, members: &[AccountNumber], threshold: u8) {
    chain.new_account(name).unwrap();
    ok(push(
        chain,
        vec![
            Wrapper::pack_from(name).setAuth(name, members.to_vec(), threshold),
            accounts::Wrapper::pack_from(name).setAuthServ(Wrapper::SERVICE),
            // (anybody may: the asker, which is on auth-any)
            Wrapper::pack_from(ASKER).refresh(name),
        ],
        &[],
    ));
}

/// The action the tests issue: `sender` mints the NFT `id`. What it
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

pub fn set_of(chain: &Chain, account: AccountNumber) -> Option<AuthSet> {
    chain.open::<_, AuthSetTable>().get_index_pk().get(&account)
}

pub fn stored(chain: &Chain, id: u64) -> Option<Proposal> {
    chain.open::<_, ProposalTable>().get_index_pk().get(&id)
}

pub fn propose(
    chain: &Chain,
    who: AccountNumber,
    account: AccountNumber,
    actions: Vec<Action>,
) -> u64 {
    Wrapper::push_from(chain, who)
        .propose(account, actions, "because".into(), HOUR)
        .get()
        .unwrap()
}

/// Alice, bob, carol and dave on auth-any; board is 2 of alice, bob, carol.
fn board_of_three(chain: &Chain) {
    for name in [ALICE, BOB, CAROL, DAVE, ASKER] {
        open_account(chain, name);
    }
    role(chain, BOARD, &[ALICE, BOB, CAROL], 2);
}

// ---- the direct path -----------------------------------------------------

#[psibase::test_case(packages("MultiAuth", "Roles", "AuthSig", "AuthDelegate", "Nft"))]
fn direct_n_members_keys_and_no_fewer(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let (a, b, c, d) = (key(1), key(2), key(3), key(4));
    keyed_account(&chain, ALICE, &a);
    keyed_account(&chain, BOB, &b);
    keyed_account(&chain, CAROL, &c);
    keyed_account(&chain, DAVE, &d);
    open_account(&chain, ASKER);
    role(&chain, BOARD, &[ALICE, BOB, CAROL], 2);
    let no = "Authorization for board";

    refused(push(&chain, vec![mint(BOARD, 501)], &[]), no);
    // one member: N-1
    refused(push(&chain, vec![mint(BOARD, 501)], &[&a]), no);
    // one member and a key of somebody who is not one
    refused(push(&chain, vec![mint(BOARD, 501)], &[&a, &d]), no);
    assert_eq!(issuer_of(&chain, 501), None);
    // two members: N
    ok(push(&chain, vec![mint(BOARD, 501)], &[&a, &c]));
    assert_eq!(issuer_of(&chain, 501), Some(BOARD));
    // any two
    ok(push(&chain, vec![mint(BOARD, 502)], &[&b, &c]));
    assert_eq!(issuer_of(&chain, 502), Some(BOARD));
    Ok(())
}

// The stated rule for a key two members share: members are counted as
// accounts, so the one key counts for both.
#[psibase::test_case(packages("MultiAuth", "Roles", "AuthSig", "AuthDelegate", "Nft"))]
fn direct_a_shared_key_counts_for_each_member_account(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let (shared, other) = (key(5), key(6));
    keyed_account(&chain, ALICE, &shared);
    keyed_account(&chain, BOB, &shared);
    keyed_account(&chain, CAROL, &other);
    open_account(&chain, ASKER);
    role(&chain, BOARD, &[ALICE, BOB, CAROL], 2);
    ok(push(&chain, vec![mint(BOARD, 503)], &[&shared]));
    assert_eq!(issuer_of(&chain, 503), Some(BOARD));
    // (and a key only one member accepts is still one)
    refused(
        push(&chain, vec![mint(BOARD, 504)], &[&other]),
        "Authorization for board",
    );
    Ok(())
}

// A member is asked through its OWN auth service: one that is on
// auth-delg under another account counts when that account's key signs.
#[psibase::test_case(packages("MultiAuth", "Roles", "AuthSig", "AuthDelegate", "Nft"))]
fn direct_asks_each_members_own_auth_service(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let (g, other) = (key(7), key(8));
    let (gina, desk) = (account!("gina"), account!("desk"));
    keyed_account(&chain, gina, &g);
    keyed_account(&chain, DAVE, &other);
    open_account(&chain, ASKER);
    chain.new_account(desk).unwrap();
    ok(push(
        &chain,
        vec![
            auth_delegate::Wrapper::pack_from(desk).setOwner(gina),
            accounts::Wrapper::pack_from(desk).setAuthServ(auth_delegate::SERVICE),
        ],
        &[],
    ));
    role(&chain, BOARD, &[desk], 1);

    refused(
        push(&chain, vec![mint(BOARD, 505)], &[&other]),
        "Authorization for board",
    );
    ok(push(&chain, vec![mint(BOARD, 505)], &[&g]));
    assert_eq!(issuer_of(&chain, 505), Some(BOARD));
    Ok(())
}

// ---- proposals -------------------------------------------------------------

#[psibase::test_case(packages("MultiAuth", "Roles", "AuthSig", "AuthDelegate", "Nft"))]
fn a_proposal_is_issued_once_as_the_account_when_n_approved(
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
    assert_eq!(stored(&chain, id).unwrap().approvals, vec![ALICE]);
    assert_eq!(issuer_of(&chain, 701), None);

    // The same member again is not a second approval.
    Wrapper::push_from(&chain, ALICE)
        .approve(id)
        .match_error("already approved")?;
    // Nor is somebody who is not a member.
    Wrapper::push_from(&chain, DAVE)
        .approve(id)
        .match_error("only a member")?;
    assert_eq!(stored(&chain, id).unwrap().approvals, vec![ALICE]);
    assert_eq!(issuer_of(&chain, 701), None);

    // The second member: both actions run, sent by the account.
    Wrapper::push_from(&chain, BOB).approve(id).get()?;
    assert_eq!(issuer_of(&chain, 701), Some(BOARD));
    assert_eq!(issuer_of(&chain, 702), Some(BOARD));
    assert!(stored(&chain, id).is_none());

    // The third finds nothing to approve.
    Wrapper::push_from(&chain, CAROL)
        .approve(id)
        .match_error("no such proposal")?;
    Ok(())
}

#[psibase::test_case(packages("MultiAuth", "Roles", "AuthSig", "AuthDelegate", "Nft"))]
fn with_a_threshold_of_one_a_proposal_is_issued_at_once(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    for name in [ALICE, BOB, DAVE, ASKER] {
        open_account(&chain, name);
    }
    role(&chain, BOARD, &[ALICE, BOB], 1);
    let id = propose(&chain, BOB, BOARD, vec![mint(BOARD, 703)]);
    assert_eq!(issuer_of(&chain, 703), Some(BOARD));
    assert!(stored(&chain, id).is_none());
    Ok(())
}

// An action that fails when issued: the approval that would issue it
// fails with it, and the proposal is as it was.
#[psibase::test_case(packages("MultiAuth", "Roles", "AuthSig", "AuthDelegate", "Nft"))]
fn an_action_that_fails_leaves_the_proposal_unapproved(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    board_of_three(&chain);
    // The second action mints an id the first has taken.
    let id = propose(
        &chain,
        ALICE,
        BOARD,
        vec![mint(BOARD, 704), mint(BOARD, 704)],
    );
    let trace = Wrapper::push_from(&chain, BOB).approve(id).trace;
    assert!(trace.error.is_some());
    assert_eq!(stored(&chain, id).unwrap().approvals, vec![ALICE]);
    assert_eq!(issuer_of(&chain, 704), None);
    // An action of a sender the account has no authority over is refused
    // by transact, not issued.
    let id = propose(&chain, ALICE, BOARD, vec![mint(DAVE, 705)]);
    let trace = Wrapper::push_from(&chain, BOB).approve(id).trace;
    assert!(trace.error.is_some());
    assert_eq!(issuer_of(&chain, 705), None);
    Ok(())
}

#[psibase::test_case(packages("MultiAuth", "Roles", "AuthSig", "AuthDelegate", "Nft"))]
fn reject_and_withdraw(chain: psibase::Chain) -> Result<(), psibase::Error> {
    board_of_three(&chain);

    // One rejection of three leaves two who can still approve.
    let id = propose(&chain, ALICE, BOARD, vec![mint(BOARD, 711)]);
    Wrapper::push_from(&chain, DAVE)
        .reject(id)
        .match_error("only a member")?;
    Wrapper::push_from(&chain, BOB).reject(id).get()?;
    assert_eq!(stored(&chain, id).unwrap().rejections, vec![BOB]);
    Wrapper::push_from(&chain, BOB)
        .reject(id)
        .match_error("already rejected")?;
    Wrapper::push_from(&chain, CAROL).approve(id).get()?;
    assert_eq!(issuer_of(&chain, 711), Some(BOARD));

    // Two rejections of three: two approvals can no longer be had. Erased.
    let id = propose(&chain, ALICE, BOARD, vec![mint(BOARD, 712)]);
    Wrapper::push_from(&chain, BOB).reject(id).get()?;
    Wrapper::push_from(&chain, CAROL).reject(id).get()?;
    assert!(stored(&chain, id).is_none());
    Wrapper::push_from(&chain, BOB)
        .approve(id)
        .match_error("no such proposal")?;
    assert_eq!(issuer_of(&chain, 712), None);

    // A member who approved and then rejects no longer approves.
    let id = propose(&chain, ALICE, BOARD, vec![mint(BOARD, 713)]);
    Wrapper::push_from(&chain, ALICE).reject(id).get()?;
    assert!(stored(&chain, id).unwrap().approvals.is_empty());
    Wrapper::push_from(&chain, BOB).approve(id).get()?;
    assert_eq!(issuer_of(&chain, 713), None);

    // Only the proposer withdraws.
    let id = propose(&chain, ALICE, BOARD, vec![mint(BOARD, 714)]);
    Wrapper::push_from(&chain, BOB)
        .withdraw(id)
        .match_error("only the proposer")?;
    assert!(stored(&chain, id).is_some());
    Wrapper::push_from(&chain, ALICE).withdraw(id).get()?;
    assert!(stored(&chain, id).is_none());
    Wrapper::push_from(&chain, BOB)
        .approve(id)
        .match_error("no such proposal")?;
    Ok(())
}

#[psibase::test_case(packages("MultiAuth", "Roles", "AuthSig", "AuthDelegate", "Nft"))]
fn a_proposal_expires_and_anybody_sweeps_it(chain: psibase::Chain) -> Result<(), psibase::Error> {
    board_of_three(&chain);
    let p = |lifetime| {
        Wrapper::push_from(&chain, ALICE).propose(
            BOARD,
            vec![mint(BOARD, 721)],
            "soon".into(),
            lifetime,
        )
    };
    p(MIN_LIFETIME - 1).match_error("lifetime is out of bounds")?;
    p(MAX_LIFETIME + 1).match_error("lifetime is out of bounds")?;
    let long = p(MAX_LIFETIME).get()?;
    let short = p(MIN_LIFETIME).get()?;

    // Nothing has expired: nothing is swept.
    assert_eq!(Wrapper::push_from(&chain, DAVE).sweep(10).get()?, 0);
    assert!(stored(&chain, short).is_some());

    chain.start_block_after(MicroSeconds::from_ticks(
        (MIN_LIFETIME as i64 + 5) * 1_000_000,
    ));
    Wrapper::push_from(&chain, BOB)
        .approve(short)
        .match_error("proposal expired")?;
    Wrapper::push_from(&chain, BOB)
        .reject(short)
        .match_error("proposal expired")?;
    assert_eq!(issuer_of(&chain, 721), None);
    // It is no longer among those that await carol, though not yet swept.
    let waiting = Wrapper::push_from(&chain, CAROL).awaiting(CAROL).get()?;
    assert_eq!(waiting.iter().map(|p| p.id).collect::<Vec<_>>(), vec![long]);

    // Anybody sweeps; only the expired one goes.
    assert_eq!(Wrapper::push_from(&chain, DAVE).sweep(10).get()?, 1);
    assert!(stored(&chain, short).is_none());
    assert!(stored(&chain, long).is_some());
    // The other is still good.
    Wrapper::push_from(&chain, BOB).approve(long).get()?;
    assert_eq!(issuer_of(&chain, 721), Some(BOARD));
    Ok(())
}

// A proposal made under one set, approved after the set changed: what
// counts is who is a member when it is counted.
#[psibase::test_case(packages("MultiAuth", "Roles", "AuthSig", "AuthDelegate", "Nft"))]
fn approvals_of_removed_members_stop_counting(chain: psibase::Chain) -> Result<(), psibase::Error> {
    board_of_three(&chain);
    let id = propose(&chain, ALICE, BOARD, vec![mint(BOARD, 731)]);
    // The board (two of its members approving at once) replaces alice by dave.
    let change = propose(
        &chain,
        BOB,
        BOARD,
        vec![Wrapper::pack_from(BOARD).setAuth(BOARD, vec![BOB, CAROL, DAVE], 2)],
    );
    Wrapper::push_from(&chain, CAROL).approve(change).get()?;
    assert_eq!(
        set_of(&chain, BOARD).unwrap().members,
        vec![BOB, CAROL, DAVE]
    );

    // Alice's approval is still recorded, and no longer counts: bob's is
    // the first of two.
    Wrapper::push_from(&chain, BOB).approve(id).get()?;
    assert_eq!(stored(&chain, id).unwrap().approvals, vec![ALICE, BOB]);
    assert_eq!(issuer_of(&chain, 731), None);
    // Alice is no longer asked, and may no longer approve.
    assert_eq!(
        Wrapper::push_from(&chain, ALICE)
            .mayAct(BOARD, ALICE)
            .get()?,
        NO
    );
    let other = propose(&chain, BOB, BOARD, vec![mint(BOARD, 732)]);
    Wrapper::push_from(&chain, ALICE)
        .approve(other)
        .match_error("only a member")?;
    // Dave, a member now, brings the second.
    Wrapper::push_from(&chain, DAVE).approve(id).get()?;
    assert_eq!(issuer_of(&chain, 731), Some(BOARD));
    Ok(())
}

// ---- who sets the set ------------------------------------------------------

#[psibase::test_case(packages("MultiAuth", "Roles", "AuthSig", "AuthDelegate", "Nft"))]
fn the_account_sets_its_own_set_and_nobody_elses(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    board_of_three(&chain);
    let mine = "changed by the account itself";
    // Nobody makes or changes another account's row: not a stranger, not
    // a member as itself.
    Wrapper::push_from(&chain, DAVE)
        .setAuth(BOARD, vec![DAVE], 1)
        .match_error(mine)?;
    Wrapper::push_from(&chain, ALICE)
        .setAuth(BOARD, vec![ALICE], 1)
        .match_error(mine)?;
    Wrapper::push_from(&chain, DAVE)
        .setAuth(ALICE, vec![DAVE], 1)
        .match_error(mine)?;
    Wrapper::push_from(&chain, DAVE)
        .setDefiner(BOARD, Some(DAVE))
        .match_error(mine)?;
    assert_eq!(
        set_of(&chain, BOARD),
        Some(AuthSet {
            account: BOARD,
            members: vec![ALICE, BOB, CAROL],
            threshold: 2,
            definer: None,
        })
    );
    assert_eq!(set_of(&chain, ALICE), None);
    // An account that has no row cannot select the service.
    accounts::Wrapper::push_from(&chain, DAVE)
        .setAuthServ(Wrapper::SERVICE)
        .match_error("setAuth first")?;
    Ok(())
}

#[psibase::test_case(packages("MultiAuth", "Roles", "AuthSig", "AuthDelegate", "Nft"))]
fn a_defined_set_is_changed_by_its_definer_only(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    board_of_three(&chain);
    let definer = account!("definer");
    open_account(&chain, definer);
    let only = "only the definer";
    // The board (two members signing; they are on auth-any, so unsigned
    // does it) names its definer.
    Wrapper::push_from(&chain, BOARD)
        .setDefiner(BOARD, Some(definer))
        .get()?;

    // From now the members cannot change the set: not directly as the account,
    Wrapper::push_from(&chain, BOARD)
        .setAuth(BOARD, vec![ALICE], 1)
        .match_error(only)?;
    // not by taking the definer away,
    Wrapper::push_from(&chain, BOARD)
        .setDefiner(BOARD, None)
        .match_error(only)?;
    // not by a proposal of their own (the issued action is refused, so
    // the approval that would issue it fails).
    let id = propose(
        &chain,
        ALICE,
        BOARD,
        vec![Wrapper::pack_from(BOARD).setAuth(BOARD, vec![ALICE], 1)],
    );
    assert!(Wrapper::push_from(&chain, BOB)
        .approve(id)
        .trace
        .error
        .is_some());
    // Nor can anybody else.
    Wrapper::push_from(&chain, DAVE)
        .setAuth(BOARD, vec![DAVE], 1)
        .match_error(only)?;
    assert_eq!(
        set_of(&chain, BOARD).unwrap().members,
        vec![ALICE, BOB, CAROL]
    );

    // The definer can, and the set it gives is the one that counts.
    Wrapper::push_from(&chain, definer)
        .setAuth(BOARD, vec![DAVE, CAROL], 1)
        .get()?;
    assert_eq!(
        set_of(&chain, BOARD),
        Some(AuthSet {
            account: BOARD,
            members: vec![DAVE, CAROL],
            threshold: 1,
            definer: Some(definer),
        })
    );
    assert_eq!(
        Wrapper::push_from(&chain, DAVE).mayAct(BOARD, DAVE).get()?,
        RW
    );
    assert_eq!(
        Wrapper::push_from(&chain, ALICE)
            .mayAct(BOARD, ALICE)
            .get()?,
        NO
    );
    assert_eq!(
        Wrapper::push_from(&chain, ALICE).rolesOf(ALICE).get()?,
        Vec::<AccountNumber>::new()
    );
    // The definer is told that it is one, and nobody else is told so.
    assert!(Wrapper::push_from(&chain, definer).isDefiner(BOARD).get()?);
    assert!(!Wrapper::push_from(&chain, DAVE).isDefiner(BOARD).get()?);

    // The definer gives the set back; the account sets it again.
    Wrapper::push_from(&chain, definer)
        .setDefiner(BOARD, None)
        .get()?;
    Wrapper::push_from(&chain, BOARD)
        .setAuth(BOARD, vec![ALICE], 1)
        .get()?;
    assert_eq!(set_of(&chain, BOARD).unwrap().members, vec![ALICE]);
    Ok(())
}

// ---- the registry of roles ---------------------------------------------------

/// What the registry of roles answers `who` (on auth-any, signed in).
pub fn asked_roles(chain: &Chain, who: AccountNumber, query: &str) -> serde_json::Value {
    chain.finish_block();
    let session = chain.login(who, roles::SERVICE).unwrap();
    chain.graphql_auth(roles::SERVICE, query, &session).unwrap()
}

/// The accounts the registry says `who` may act as, in the order of their names.
pub fn registered(chain: &Chain, who: AccountNumber) -> Vec<String> {
    let reply = asked_roles(chain, who, "query { roles { account authService } }");
    let mut accounts: Vec<String> = reply["data"]["roles"]
        .as_array()
        .unwrap_or_else(|| panic!("{reply}"))
        .iter()
        .map(|role| {
            assert_eq!(role["authService"], Wrapper::SERVICE.to_string());
            role["account"].as_str().unwrap().to_string()
        })
        .collect();
    accounts.sort();
    accounts
}

pub fn names(accounts: &[AccountNumber]) -> Vec<String> {
    let mut names: Vec<String> = accounts.iter().map(|a| a.to_string()).collect();
    names.sort();
    names
}

#[psibase::test_case(packages("MultiAuth", "Roles", "AuthSig", "AuthDelegate", "Nft"))]
fn the_registry_of_roles_follows_the_set(chain: psibase::Chain) -> Result<(), psibase::Error> {
    for name in [ALICE, BOB, CAROL, DAVE, ASKER] {
        open_account(&chain, name);
    }
    // A set that is made before the service is selected publishes nothing
    // (the registry would refuse it); `refresh` does, once it is selected.
    chain.new_account(BOARD).unwrap();
    Wrapper::push_from(&chain, BOARD)
        .setAuth(BOARD, vec![ALICE, BOB, CAROL], 2)
        .get()?;
    assert_eq!(registered(&chain, ALICE), names(&[]));
    Wrapper::push_from(&chain, DAVE)
        .refresh(BOARD)
        .match_error("not controlled by auth-multi")?;
    accounts::Wrapper::push_from(&chain, BOARD)
        .setAuthServ(Wrapper::SERVICE)
        .get()?;
    Wrapper::push_from(&chain, DAVE).refresh(BOARD).get()?;
    for who in [ALICE, BOB, CAROL] {
        assert_eq!(registered(&chain, who), names(&[BOARD]));
    }
    assert_eq!(registered(&chain, DAVE), names(&[]));

    // A change of the set: alice out, dave in. Exactly that changes.
    Wrapper::push_from(&chain, BOARD)
        .setAuth(BOARD, vec![BOB, CAROL, DAVE], 2)
        .get()?;
    assert_eq!(registered(&chain, ALICE), names(&[]));
    for who in [BOB, CAROL, DAVE] {
        assert_eq!(registered(&chain, who), names(&[BOARD]));
    }
    let members = "query { members(account: \"board\") }";
    let reply = asked_roles(&chain, DAVE, members);
    let mut listed: Vec<String> = reply["data"]["members"]
        .as_array()
        .unwrap_or_else(|| panic!("{reply}"))
        .iter()
        .map(|m| m.as_str().unwrap().to_string())
        .collect();
    listed.sort();
    assert_eq!(listed, names(&[BOB, CAROL, DAVE]));
    let reply = asked_roles(&chain, ALICE, members);
    assert!(
        reply["data"]["members"].is_null() && reply.get("errors").is_some(),
        "{reply}"
    );

    // A member of two sets has both.
    role(&chain, account!("club"), &[DAVE], 1);
    assert_eq!(registered(&chain, DAVE), names(&[BOARD, account!("club")]));

    // The account leaves auth-multi: its rows stay until somebody clears
    // them, and are no longer answered.
    Wrapper::push_from(&chain, BOARD)
        .setAuth(BOARD, vec![DAVE], 1)
        .get()?;
    ok(push(
        &chain,
        vec![
            auth_delegate::Wrapper::pack_from(BOARD).setOwner(DAVE),
            accounts::Wrapper::pack_from(BOARD).setAuthServ(auth_delegate::SERVICE),
        ],
        &[],
    ));
    assert_eq!(registered(&chain, DAVE), names(&[account!("club")]));
    Ok(())
}

// ---- reads -----------------------------------------------------------------

#[psibase::test_case(packages("MultiAuth", "Roles", "AuthSig", "AuthDelegate", "Nft"))]
fn reads_answer_an_account_about_itself(chain: psibase::Chain) -> Result<(), psibase::Error> {
    board_of_three(&chain);
    let idle = account!("idle");
    chain.new_account(idle).unwrap();
    // A row that is not in force: idle named alice and did not select the service.
    Wrapper::push_from(&chain, idle)
        .setAuth(idle, vec![ALICE], 1)
        .get()?;
    let action = mint(BOARD, 741);
    let id = Wrapper::push_from(&chain, ALICE)
        .propose(BOARD, vec![action.clone()], "to show it".into(), HOUR)
        .get()?;
    let own = "an account is answered about itself";
    let member = "only a member";

    // mayAct: a member, somebody else, a row not in force, no row.
    let may = |account, who| Wrapper::push_from(&chain, who).mayAct(account, who).get();
    assert_eq!(may(BOARD, ALICE)?, RW);
    assert_eq!(may(BOARD, DAVE)?, NO);
    assert_eq!(may(idle, ALICE)?, NO);
    assert_eq!(may(DAVE, ALICE)?, NO);
    // Nobody is told about another account.
    Wrapper::push_from(&chain, DAVE)
        .mayAct(BOARD, ALICE)
        .match_error(own)?;
    Wrapper::push_from(&chain, BOB)
        .mayAct(BOARD, ALICE)
        .match_error(own)?;
    Wrapper::push_from(&chain, DAVE)
        .rolesOf(ALICE)
        .match_error(own)?;
    assert_eq!(
        Wrapper::push_from(&chain, ALICE).rolesOf(ALICE).get()?,
        vec![BOARD]
    );

    // awaiting: bob and carol are shown the proposal as it is; alice, who
    // approved, and dave, who is no member, are shown nothing.
    for who in [BOB, CAROL] {
        let waiting = Wrapper::push_from(&chain, who).awaiting(who).get()?;
        assert_eq!(waiting.len(), 1);
        assert_eq!(waiting[0].id, id);
        assert_eq!(waiting[0].account, BOARD);
        assert_eq!(waiting[0].proposer, ALICE);
        assert_eq!(waiting[0].reason, "to show it");
        assert_eq!(waiting[0].approvals, vec![ALICE]);
        assert_eq!(
            psio::to_pssz(&waiting[0].actions),
            psio::to_pssz(&vec![action.clone()])
        );
    }
    assert!(Wrapper::push_from(&chain, ALICE)
        .awaiting(ALICE)
        .get()?
        .is_empty());
    assert!(Wrapper::push_from(&chain, DAVE)
        .awaiting(DAVE)
        .get()?
        .is_empty());
    Wrapper::push_from(&chain, DAVE)
        .awaiting(BOB)
        .match_error(own)?;

    // proposalsOf and getAuth: members only, and a refusal is the same
    // whether or not there is anything.
    assert_eq!(
        Wrapper::push_from(&chain, CAROL)
            .proposalsOf(BOARD)
            .get()?
            .len(),
        1
    );
    Wrapper::push_from(&chain, DAVE)
        .proposalsOf(BOARD)
        .match_error(member)?;
    Wrapper::push_from(&chain, DAVE)
        .proposalsOf(account!("nobody"))
        .match_error(member)?;
    assert_eq!(
        Wrapper::push_from(&chain, BOB)
            .getAuth(BOARD)
            .get()?
            .threshold,
        2
    );
    Wrapper::push_from(&chain, DAVE)
        .getAuth(BOARD)
        .match_error(member)?;
    Wrapper::push_from(&chain, DAVE)
        .getAuth(account!("nobody"))
        .match_error(member)?;
    // Nor may a non-member propose.
    Wrapper::push_from(&chain, DAVE)
        .propose(BOARD, vec![mint(BOARD, 742)], "mine".into(), HOUR)
        .match_error(member)?;
    Ok(())
}

// The events of a proposal go to the members and the proposer.
#[psibase::test_case(packages("MultiAuth", "Roles", "AuthSig", "AuthDelegate", "Nft"))]
fn events_tell_the_members_and_nobody_else(chain: psibase::Chain) -> Result<(), psibase::Error> {
    board_of_three(&chain);
    chain.finish_block();
    chain.take_events();
    let id = propose(&chain, ALICE, BOARD, vec![mint(BOARD, 751)]);
    Wrapper::push_from(&chain, BOB).approve(id).get()?;
    chain.finish_block();
    let mut told = Vec::new();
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
        let mut members = vec![ALICE.value, BOB.value, CAROL.value];
        members.sort();
        assert_eq!(readers, members);
        told.push(Event::from_data(index, data).expect("one of its events"));
    }
    let (account, alice, bob) = (BOARD.value, ALICE.value, BOB.value);
    assert_eq!(
        told,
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
            Event::Issued {
                id,
                account,
                actor: bob
            },
        ]
    );
    Ok(())
}

// ---- bounds, and what transact asks ------------------------------------------

#[psibase::test_case(packages("MultiAuth", "Roles", "AuthSig", "AuthDelegate", "Nft"))]
fn bounds(chain: psibase::Chain) -> Result<(), psibase::Error> {
    board_of_three(&chain);
    let set = |members: Vec<AccountNumber>, threshold| {
        Wrapper::push_from(&chain, BOARD).setAuth(BOARD, members, threshold)
    };
    set(vec![], 0).match_error("at least one member")?;
    set(vec![ALICE; MAX_MEMBERS + 1], 1).match_error("too many members")?;
    set(vec![ALICE, BOB], 0).match_error("threshold is from 1")?;
    set(vec![ALICE, BOB], 3).match_error("threshold is from 1")?;
    set(vec![ALICE, BOB, ALICE], 2).match_error("named twice")?;
    set(vec![ALICE, BOARD], 1).match_error("not a member of its own set")?;
    set(vec![ALICE, account!("nobody")], 1).match_error("does not exist")?;
    assert_eq!(
        set_of(&chain, BOARD).unwrap().members,
        vec![ALICE, BOB, CAROL]
    );

    let p = |actions: Vec<Action>, reason: String| {
        Wrapper::push_from(&chain, ALICE).propose(BOARD, actions, reason, HOUR)
    };
    let big = |id: u32, bytes: usize| Action {
        sender: BOARD,
        service: nft::SERVICE,
        method: method!("mint"),
        rawData: vec![id as u8; bytes].into(),
    };
    p(vec![], "none".into()).match_error("at least one action")?;
    p(vec![mint(BOARD, 761); MAX_ACTIONS + 1], "many".into()).match_error("too many actions")?;
    p(vec![mint(BOARD, 761)], "r".repeat(MAX_REASON_BYTES + 1))
        .match_error("reason is too long")?;
    p(
        vec![
            big(1, MAX_ACTION_BYTES / 2),
            big(2, MAX_ACTION_BYTES / 2 + 1),
        ],
        "large".into(),
    )
    .match_error("actions are too large")?;
    // At the bounds it is taken.
    p(
        vec![mint(BOARD, 761); MAX_ACTIONS],
        "r".repeat(MAX_REASON_BYTES),
    )
    .get()?;
    p(
        vec![big(1, MAX_ACTION_BYTES / 2), big(2, MAX_ACTION_BYTES / 2)],
        "large".into(),
    )
    .get()?;
    Ok(())
}

// What transact's walk of accounts asks (runAs by another account,
// `transact::isAuth`, staged-tx): N members among the accounts given.
#[psibase::test_case(packages("MultiAuth", "Roles", "AuthSig", "AuthDelegate", "Nft"))]
fn accounts_that_stand_behind_the_account(chain: psibase::Chain) -> Result<(), psibase::Error> {
    board_of_three(&chain);
    let w = || Wrapper::push_from(&chain, DAVE);
    assert_eq!(w().getDlgsSys(BOARD, None).get()?, vec![ALICE, BOB, CAROL]);
    assert!(!w().isAuthSys(BOARD, vec![ALICE], None).get()?);
    assert!(!w().isAuthSys(BOARD, vec![ALICE, DAVE, ALICE], None).get()?);
    assert!(w().isAuthSys(BOARD, vec![CAROL, DAVE, ALICE], None).get()?);
    // 2 of 3: one rejecter leaves two, two leave one.
    assert!(!w().isRejectSys(BOARD, vec![ALICE, DAVE], None).get()?);
    assert!(w().isRejectSys(BOARD, vec![ALICE, BOB], None).get()?);
    Ok(())
}
