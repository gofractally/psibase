//! An owner's freeze of its account on a tester chain
//! (`accounts::ownerFreeze`): who freezes, what is refused from then on,
//! what the freeze ends and what it leaves. Each test names the fault of
//! the implementation it is there to catch.
//!
//! The words are those of `owner.rs`: an account's MANAGER is its auth
//! service with the keys it holds for the account; its OWNER is the key
//! the accounts service keeps for it. A HOLD is the accounts service's
//! own (`accounts::freeze`, which only that service's account sends); a
//! FREEZE here is the owner's.

use super::owner::{
    as_owner, auth_service_of, module_of, no_claim, owned_by, owner_key, owner_of, take_owner,
};
use super::owner_change::{
    alice_and_her_owner, asked_for, change, each_once, next_push_at, no_request, request,
    requests_of, settle, the_owners, time_now, told, Told, DAY,
};
use super::queries::data;
use super::*;
use psibase::services::accounts::{Owner, HELD, OWNER_FROZEN, REQUEST_CANCELLED};
use psibase::services::setcode;

/// What a send as an account its owner froze is refused with.
fn frozen(account: AccountNumber) -> String {
    format!("{account} is frozen by its owner")
}

/// `account` freezes itself: an action of its owner's.
fn freeze(account: AccountNumber) -> Action {
    accounts::Wrapper::pack_from(account).ownerFreeze()
}

/// Whether `account` is frozen, as anybody reads it.
fn is_frozen(chain: &Chain, account: AccountNumber) -> bool {
    accounts::Wrapper::push_from(chain, ASKER)
        .recoveryOf(account)
        .get()
        .unwrap()
        .frozen
}

/// The auth service, the `authSequence` and the state in the row of
/// `account`.
fn row_of(chain: &Chain, account: AccountNumber) -> (AccountNumber, u64, u8) {
    let row = accounts::Wrapper::push_from(chain, ASKER)
        .getAccount(account)
        .get()
        .unwrap()
        .expect("the account has a row");
    (row.authService, row.authSequence, row.state)
}

fn decider_of(chain: &Chain, account: AccountNumber) -> AccountNumber {
    accounts::Wrapper::push_from(chain, ASKER)
        .decider(account)
        .get()
        .unwrap()
}

/// `account`, which is on `auth-any` and has no owner, takes `key` as its
/// owner.
fn open_account_takes_owner(chain: &Chain, account: AccountNumber, key: &SigningKey) {
    ok(push(
        chain,
        vec![accounts::Wrapper::pack_from(account).claimOwner(claim(chain, key))],
        &[key],
    ));
}

/// The accounts service holds `account`, or releases it.
fn hold(chain: &Chain, account: AccountNumber, on: bool) {
    let as_accounts = accounts::Wrapper::pack_from(accounts::SERVICE);
    let action = if on {
        as_accounts.freeze(vec![account], None)
    } else {
        as_accounts.unfreeze(vec![account], None)
    };
    ok(push(chain, vec![action], &[]));
}

// ONLY THE OWNER FREEZES, THROUGH ITS ENTRY. `ownerFreeze` is the
// account's own send through its owner's entry. Sent as the account any
// other way it is refused: under its manager's key, with the owner's key
// beside it; through `runAs`; by a service that the owner's entry runs,
// which sends as itself; and through the entry under another key than the
// owner's. An account that has no owner has nobody to freeze it. None of
// these freezes anybody or tells anything. FAULT: the manager freezes (no
// action undoes a freeze, so whoever holds the manager's key for a moment
// takes the account from its owner for good).
#[psibase::test_case(packages("MultiAuth", "TestDefiner", "AuthSig", "AuthDelegate", "Nft"))]
fn only_the_owners_entry_freezes(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let ([a, b, ..], owner) = alice_and_her_owner(&chain);
    let not_hers = the_owners("ownerFreeze", ALICE);
    told(&chain);

    refused(push(&chain, vec![freeze(ALICE)], &[&a]), &not_hers);
    refused(push(&chain, vec![freeze(ALICE)], &[&a, &owner]), &not_hers);
    let run_as = transact::Wrapper::pack_from(ALICE).runAs(freeze(ALICE), vec![]);
    refused(push(&chain, vec![run_as], &[&a, &owner]), &not_hers);
    refused(
        push(&chain, vec![as_owner(freeze(ALICE))], &[&a]),
        &no_claim(ALICE),
    );
    // A service the owner's entry runs sends as itself.
    let by_a_service = t_definer::Wrapper::pack_from(ALICE).relay(freeze(DEFINER), false);
    refused(
        push(&chain, vec![as_owner(by_a_service)], &[&owner]),
        &the_owners("ownerFreeze", DEFINER),
    );
    // Bob has no owner.
    refused(
        push(&chain, vec![freeze(BOB)], &[&b]),
        &the_owners("ownerFreeze", BOB),
    );
    refused(
        push(&chain, vec![as_owner(freeze(BOB))], &[&b]),
        "bob has no owner",
    );
    for account in [ALICE, BOB, DEFINER] {
        assert!(!is_frozen(&chain, account), "{account}");
    }
    assert_eq!(told(&chain), (vec![], vec![]));
    ok(push(&chain, vec![mint(ALICE, 801)], &[&a]));

    ok(push(&chain, vec![as_owner(freeze(ALICE))], &[&owner]));
    assert!(is_frozen(&chain, ALICE));
    assert!(!is_frozen(&chain, BOB));
    ok(push(&chain, vec![mint(BOB, 802)], &[&b]));
    Ok(())
}

// NOTHING IS SENT AS AN ACCOUNT ITS OWNER FROZE, AND NOTHING UNDOES IT.
// Alice's owner freezes her account. One bit of her row is written and
// nothing else: her manager, and her `authSequence`, the number that ends
// what was signed for her, are what they were, and anybody reads that she
// is frozen (`recoveryOf`) and that the accounts service now decides for
// her (`decider`). The freeze is told once, stored and sent to her alone.
// From then on every send as her is refused in the freeze's words: under
// her manager's key, and through her owner's entry, whatever the action,
// a second freeze and the ones that change who controls her among them.
// Four hundred days on it is the same. FAULT: the freeze stops the
// manager and leaves the entry (whoever copied the owner's key, which is
// what an owner freezes against, goes on acting through it and names the
// next owner); or it stops the entry and leaves the manager; or an action
// of the account, or time, ends it (what the owner can undo, the copy of
// its key undoes).
#[psibase::test_case(packages("MultiAuth", "TestDefiner", "AuthSig", "AuthDelegate", "Nft"))]
fn nothing_is_sent_as_an_account_its_owner_froze(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let ([a, ..], owner) = alice_and_her_owner(&chain);
    let next = key(5);
    let before = row_of(&chain, ALICE);
    assert_eq!((before.0, before.2), (auth_sig::SERVICE, 0));
    assert_eq!(decider_of(&chain, ALICE), auth_sig::SERVICE);
    assert!(!is_frozen(&chain, ALICE));
    told(&chain);

    ok(push(&chain, vec![as_owner(freeze(ALICE))], &[&owner]));
    assert_eq!(told(&chain), each_once(&[Told::Froze(ALICE)]));

    // WHAT IS WRITTEN: one bit of the row.
    let after = (before.0, before.1, OWNER_FROZEN);
    assert_eq!(row_of(&chain, ALICE), after);
    assert!(is_frozen(&chain, ALICE));
    assert_eq!(auth_service_of(&chain, ALICE), auth_sig::SERVICE);
    assert_eq!(decider_of(&chain, ALICE), accounts::SERVICE);
    assert_eq!(owner_of(&chain, ALICE), owned_by(&chain, &owner, 1));

    // NOTHING IS SENT AS IT.
    let no = frozen(ALICE);
    let through_the_entry = || {
        [
            mint(ALICE, 811),
            change(&chain, ALICE, &next),
            accounts::Wrapper::pack_from(ALICE).setAuthServ(auth_any::SERVICE),
            accounts::Wrapper::pack_from(ALICE).signOut(),
            freeze(ALICE),
        ]
    };
    let nothing_is_sent = || {
        refused(push(&chain, vec![mint(ALICE, 811)], &[&a]), &no);
        for action in through_the_entry() {
            refused(push(&chain, vec![as_owner(action)], &[&owner, &next]), &no);
        }
    };
    nothing_is_sent();
    next_push_at(&chain, time_now(&chain) + 400 * DAY);
    nothing_is_sent();

    assert_eq!(issuer_of(&chain, 811), None);
    assert_eq!(row_of(&chain, ALICE), after);
    assert_eq!(requests_of(&chain, ALICE), vec![]);
    assert_eq!(owner_of(&chain, ALICE), owned_by(&chain, &owner, 1));
    assert_eq!(told(&chain), (vec![], vec![]));
    Ok(())
}

// A FREEZE ENDS THE REQUEST THAT STANDS. Alice's owner's key has asked
// for another key as her owner, and that key has accepted. Her owner
// freezes the account: the request is ended, told as a cancelled one and
// before the freeze is, and it is gone from her owner's row, which keeps
// the count of her requests. Past what was its due time nobody settles
// it and its key accepts nothing: her owner is who it was. FAULT: the
// request outlives the freeze (a thief that copied the owner's key asked
// for its own key; the owner froze the account against it; a week on
// anybody settles, and the thief's key is the owner of an account whose
// owner can do nothing).
#[psibase::test_case(packages("MultiAuth", "TestDefiner", "AuthSig", "AuthDelegate", "Nft"))]
fn a_freeze_ends_the_request_that_stands(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let (_, owner) = alice_and_her_owner(&chain);
    let next = key(5);
    let (id, due) = asked_for(&chain, ALICE, &owner, &next, true);
    assert_eq!(requests_of(&chain, ALICE).len(), 1);
    told(&chain);

    ok(push(&chain, vec![as_owner(freeze(ALICE))], &[&owner]));
    assert_eq!(
        told(&chain),
        each_once(&[
            Told::Ended(ALICE, id, REQUEST_CANCELLED),
            Told::Froze(ALICE)
        ])
    );
    assert_eq!(requests_of(&chain, ALICE), vec![]);
    // THE ROW: table 2, by the account. One request was made, none stands.
    let row = chain.kv_get_bytes(
        DbId::Service,
        &psio::to_key(&(accounts::SERVICE, 2u16, 0u8, ALICE)),
    );
    let kept = (
        ALICE,
        1u64,
        Owner::Key(claim(&chain, &owner)),
        1u32,
        Vec::<accounts::Request>::new(),
    );
    assert_eq!(row, Some(psio::to_pssz(&kept)));

    next_push_at(&chain, due);
    refused(
        push(&chain, vec![settle(ALICE, id)], &[]),
        &no_request(ALICE, id),
    );
    refused(
        push(
            &chain,
            vec![accounts::Wrapper::pack_from(ASKER).acceptOwner(ALICE, id)],
            &[&next],
        ),
        &no_request(ALICE, id),
    );
    assert_eq!(owner_of(&chain, ALICE), owned_by(&chain, &owner, 1));
    assert_eq!(told(&chain), (vec![], vec![]));
    Ok(())
}

// THE RELEASE OF A HOLD LEAVES THE OWNER'S FREEZE. The two are two bits
// of one row, and `unfreeze` clears the hold's alone. Alice's owner
// freezes her account, which ends her request; then the accounts service
// holds the account, and releases it past what was the request's due
// time. While both are on, a send as her is refused in the hold's words
// and she reads as frozen; after the release she is frozen as before,
// and the request has not come back: the freeze ended it, and a release
// resumes only what a hold stopped. A second release changes nothing.
// FAULT: the release clears the account's state (whoever can get an
// account held and released undoes its owner's freeze, which no action
// undoes); or it brings a request back with a new due time.
#[psibase::test_case(packages("MultiAuth", "TestDefiner", "AuthSig", "AuthDelegate", "Nft"))]
fn the_release_of_a_hold_leaves_the_owners_freeze(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let ([a, ..], owner) = alice_and_her_owner(&chain);
    let next = key(5);
    let (id, due) = asked_for(&chain, ALICE, &owner, &next, true);
    ok(push(&chain, vec![as_owner(freeze(ALICE))], &[&owner]));
    let row = row_of(&chain, ALICE);
    assert_eq!(row.2, OWNER_FROZEN);
    told(&chain);
    let refused_as = |words: &str| {
        refused(push(&chain, vec![mint(ALICE, 821)], &[&a]), words);
        refused(
            push(&chain, vec![as_owner(mint(ALICE, 821))], &[&owner]),
            words,
        );
    };

    hold(&chain, ALICE, true);
    assert_eq!(row_of(&chain, ALICE), (row.0, row.1, HELD | OWNER_FROZEN));
    assert!(is_frozen(&chain, ALICE));
    refused_as("alice is held");

    next_push_at(&chain, due + DAY);
    hold(&chain, ALICE, false);
    assert_eq!(row_of(&chain, ALICE), row);
    assert!(is_frozen(&chain, ALICE));
    assert_eq!(decider_of(&chain, ALICE), accounts::SERVICE);
    refused_as(&frozen(ALICE));
    assert_eq!(requests_of(&chain, ALICE), vec![]);
    refused(
        push(&chain, vec![settle(ALICE, id)], &[]),
        &no_request(ALICE, id),
    );

    hold(&chain, ALICE, false);
    assert_eq!(row_of(&chain, ALICE), row);
    refused_as(&frozen(ALICE));
    assert_eq!(issuer_of(&chain, 821), None);
    assert_eq!(owner_of(&chain, ALICE), owned_by(&chain, &owner, 1));
    assert_eq!(told(&chain), (vec![], vec![]));
    Ok(())
}

// A FROZEN MEMBER'S KEY IS NO APPROVAL. An account is frozen with all it
// decides for others. Alice is one of three members of an account that
// needs two: her key and bob's carry an action of it. Her owner freezes
// her account, and from then on her key counts for nothing there: the
// service asks who decides for the member, which is the accounts service,
// and that says no. The other two carry what they carry without her.
// FAULT: the member's auth service is asked whatever the freeze (the
// thief an owner froze the account against still acts, with the
// manager's key it holds, for every account she is a member of).
#[psibase::test_case(packages("MultiAuth", "TestDefiner", "AuthSig", "AuthDelegate", "Nft"))]
fn a_frozen_members_key_is_no_approval(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let ([a, b, c, _], owner) = alice_and_her_owner(&chain);
    role(&chain, BOARD, &[ALICE, BOB, CAROL], 2);
    let no = no_authority(BOARD);
    ok(push(&chain, vec![mint(BOARD, 831)], &[&a, &b]));

    ok(push(&chain, vec![as_owner(freeze(ALICE))], &[&owner]));
    refused(push(&chain, vec![mint(BOARD, 832)], &[&a, &b]), &no);
    refused(push(&chain, vec![mint(BOARD, 832)], &[&a, &b, &owner]), &no);
    assert_eq!(issuer_of(&chain, 832), None);
    ok(push(&chain, vec![mint(BOARD, 832)], &[&b, &c]));
    ok(push(&chain, vec![mint(BOARD, 833)], &[&a, &b, &c]));
    assert_eq!(issuer_of(&chain, 833), Some(BOARD));
    Ok(())
}

// THE APPROVAL A MEMBER GAVE DOES NOT COUNT ONCE IT IS FROZEN. Two of
// three: alice proposes and bob approves, so the proposal has what it
// needs. Bob's owner then freezes his account: the count is one of two,
// and the send is refused to the account and to a member. Nothing is
// deleted: the proposal holds both approvals. Carol approves, and it is
// sent on hers and alice's. FAULT: an approval counted as it was stored,
// whatever became of the member since (a thief approves first; the
// owner's freeze that follows denies it nothing).
#[psibase::test_case(packages("MultiAuth", "TestDefiner", "AuthSig", "AuthDelegate", "Nft"))]
fn a_frozen_members_approval_does_not_count(chain: psibase::Chain) -> Result<(), psibase::Error> {
    board_of_three(&chain);
    let owner = owner_key();
    open_account_takes_owner(&chain, BOB, &owner);
    let id = propose(&chain, ALICE, BOARD, vec![mint(BOARD, 841)]);
    assert!(Wrapper::push_from(&chain, BOB).approve(id).get()?);

    ok(push(&chain, vec![as_owner(freeze(BOB))], &[&owner]));
    refused(send(&chain, BOARD, id), &no_authority(BOARD));
    refused(send(&chain, ALICE, id), &not_approved(1, 2));
    assert_eq!(issuer_of(&chain, 841), None);
    assert_eq!(
        stored(&chain, id)
            .unwrap()
            .approvals
            .iter()
            .map(|a| a.member)
            .collect::<Vec<_>>(),
        vec![ALICE, BOB]
    );

    Wrapper::push_from(&chain, CAROL).approve(id).get()?;
    ok(send(&chain, BOARD, id));
    assert_eq!(issuer_of(&chain, 841), Some(BOARD));
    Ok(())
}

// AND NEITHER DOES ITS ACCEPTANCE OF A STAGED TRANSACTION. A team that
// needs one: alice accepts what is staged as the team, and her owner
// then freezes her account. The staged transaction is not run: the
// staged-transaction service asks, of each accepter it reaches, who
// decides for the account, and for a frozen account that is the accounts
// service, which says no. Bob accepts, and it runs on his. FAULT: an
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
fn a_frozen_accounts_acceptance_of_a_staged_transaction_does_not_count(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    use psibase::services::staged_tx;
    for name in [ALICE, BOB, ASKER] {
        open_account(&chain, name);
    }
    let team = account!("oneteam");
    role(&chain, team, &[ALICE, BOB], 1);
    let owner = owner_key();
    open_account_takes_owner(&chain, ALICE, &owner);

    chain.start_block();
    let id = staged_tx::Wrapper::push_from(&chain, ASKER)
        .propose(vec![mint(team, 851)], false)
        .get()?;
    let txid = staged_tx::Wrapper::push(&chain)
        .get_staged_tx(id)
        .get()?
        .txid;
    staged_tx::Wrapper::push_from(&chain, ALICE)
        .accept(id, txid.clone())
        .get()?;
    let execute = || staged_tx::Wrapper::push_from(&chain, ASKER).execute(id, txid.clone());

    ok(push(&chain, vec![as_owner(freeze(ALICE))], &[&owner]));
    execute().match_error(&format!("Authorization for {team} failed"))?;
    assert_eq!(issuer_of(&chain, 851), None);

    staged_tx::Wrapper::push_from(&chain, BOB)
        .accept(id, txid.clone())
        .get()?;
    execute().get()?;
    assert_eq!(issuer_of(&chain, 851), Some(team));
    Ok(())
}

// A FROZEN ACCOUNT DECIDES FOR NOBODY, AND NOBODY DECIDES FOR IT. Two
// accounts under `auth-delg`. Dave is under alice: her key sends as him.
// Carol is under bob: his key sends as her, and he runs actions as her
// (`runAs`). The owners of alice and of carol freeze their accounts.
// Alice's key sends nothing as dave: `auth-delg` asks who decides for
// alice, and that is the accounts service now, which says no. Dave is not
// frozen; the one who stood behind him is. And bob's key sends nothing as
// carol, and his `runAs` is refused. FAULT: `auth-delg`, or `runAs`, asks
// the account's auth service whatever the freeze (the thief an owner
// froze the account against goes on moving the accounts under it; or the
// one its manager answers to empties the frozen account).
#[psibase::test_case(packages("MultiAuth", "TestDefiner", "AuthSig", "AuthDelegate", "Nft"))]
fn a_frozen_account_decides_for_nobody_and_nobody_for_it(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let ([a, b, c, d], alices) = alice_and_her_owner(&chain);
    let carols = key(8);
    take_owner(&chain, CAROL, &c, &carols);
    let under = |account: AccountNumber, decider: AccountNumber| {
        vec![
            auth_delegate::Wrapper::pack_from(account).setOwner(decider),
            accounts::Wrapper::pack_from(account).setAuthServ(auth_delegate::SERVICE),
        ]
    };
    ok(push(&chain, under(DAVE, ALICE), &[&d]));
    ok(push(&chain, under(CAROL, BOB), &[&c]));
    let bob_runs = |id: u32| transact::Wrapper::pack_from(BOB).runAs(mint(CAROL, id), vec![]);
    ok(push(&chain, vec![mint(DAVE, 861)], &[&a]));
    ok(push(&chain, vec![mint(CAROL, 862)], &[&b]));
    ok(push(&chain, vec![bob_runs(863)], &[&b]));
    assert_eq!(issuer_of(&chain, 863), Some(CAROL));

    ok(push(&chain, vec![as_owner(freeze(ALICE))], &[&alices]));
    ok(push(&chain, vec![as_owner(freeze(CAROL))], &[&carols]));
    refused(
        push(&chain, vec![mint(DAVE, 864)], &[&a]),
        &no_authority(DAVE),
    );
    assert!(!is_frozen(&chain, DAVE));
    refused(push(&chain, vec![mint(CAROL, 864)], &[&b]), &frozen(CAROL));
    refused(push(&chain, vec![bob_runs(864)], &[&b]), NOT_BY_A_WALK);
    assert_eq!(issuer_of(&chain, 864), None);
    ok(push(&chain, vec![mint(BOB, 865)], &[&b]));
    Ok(())
}

/// `account` is given the test service's module by its manager's key:
/// code that sends what its caller names, as the account (`relay`).
fn given_code(chain: &Chain, account: AccountNumber, manager: &SigningKey) {
    let module = module_of(chain, DEFINER);
    let code = psibase::compress_code_quick(&module);
    ok(push(
        chain,
        vec![setcode::Wrapper::pack_from(account).setCode(
            account,
            0,
            0,
            module.len() as u32,
            code.into(),
        )],
        &[manager],
    ));
    assert!(chain.code_hash_of(account).is_some());
}

/// Anybody has the code `account` runs send `action` as the account.
fn by_its_code(account: AccountNumber, action: Action) -> Action {
    t_definer::Wrapper::pack_from_to(ASKER, account).relay(action, false)
}

/// What a call of an account that runs no code is refused with.
const NO_CODE: &str = "service account";
/// What `setcode` refuses a sender with that is not the account and has
/// no consent of it.
const NOT_THE_ACCOUNT: &str = "sender must match service account";

/// What the freeze of `account` is refused with while it runs code.
fn runs_code(account: AccountNumber) -> String {
    format!("{account} runs code: remove it first")
}

// AN ACCOUNT THAT RUNS CODE IS NOT FROZEN: ITS OWNER REMOVES THE CODE
// FIRST. Code an account runs is called, not sent as the account: it acts
// as the account with nobody asked, and no freeze stops it. Alice's
// manager's key gave her account code that sends what its caller names.
// Her owner's freeze is refused while the code is there, alone and ahead
// of the code's removal in one transaction, and nothing has changed: she
// is not frozen, her request stands, nothing is told, her manager's key
// sends, and so does her code for whoever calls it. Then, in one
// transaction, her owner removes the code through the entry and freezes
// after it: she is frozen, the call that acted as her finds nothing to
// run, and her `authSequence` has moved once, by the change of her code.
// FAULT: the freeze is taken with the code in place (whoever held the
// manager's key or the owner's before the freeze gave the account code
// that sends what its caller names, and goes on acting as the frozen
// account by calling that code).
#[psibase::test_case(packages("MultiAuth", "TestDefiner", "AuthSig", "AuthDelegate", "Nft"))]
fn an_account_that_runs_code_is_not_frozen(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let ([a, ..], owner) = alice_and_her_owner(&chain);
    let next = key(5);
    given_code(&chain, ALICE, &a);
    ok(push(
        &chain,
        vec![by_its_code(ALICE, mint(ALICE, 871))],
        &[],
    ));
    let (id, due) = asked_for(&chain, ALICE, &owner, &next, true);
    let standing = vec![request(&chain, ALICE, id, &next, due, true)];
    let before = row_of(&chain, ALICE);
    let remove_code = || as_owner(psibase::remove_code_action(ALICE));
    told(&chain);

    let no = runs_code(ALICE);
    refused(push(&chain, vec![as_owner(freeze(ALICE))], &[&owner]), &no);
    refused(
        push(
            &chain,
            vec![as_owner(freeze(ALICE)), remove_code()],
            &[&owner],
        ),
        &no,
    );
    assert!(!is_frozen(&chain, ALICE));
    assert_eq!(row_of(&chain, ALICE), before);
    assert!(chain.code_hash_of(ALICE).is_some());
    assert_eq!(requests_of(&chain, ALICE), standing);
    assert_eq!(told(&chain), (vec![], vec![]));
    ok(push(&chain, vec![mint(ALICE, 872)], &[&a]));
    ok(push(
        &chain,
        vec![by_its_code(ALICE, mint(ALICE, 873))],
        &[],
    ));
    assert_eq!(issuer_of(&chain, 873), Some(ALICE));

    // THE CODE GOES, AND THEN THE FREEZE.
    ok(push(
        &chain,
        vec![remove_code(), as_owner(freeze(ALICE))],
        &[&owner],
    ));
    assert_eq!(
        told(&chain),
        each_once(&[
            Told::Ended(ALICE, id, REQUEST_CANCELLED),
            Told::Froze(ALICE)
        ])
    );
    assert_eq!(chain.code_hash_of(ALICE), None);
    assert!(is_frozen(&chain, ALICE));
    assert_eq!(
        row_of(&chain, ALICE),
        (before.0, before.1 + 1, OWNER_FROZEN)
    );
    refused(
        push(&chain, vec![by_its_code(ALICE, mint(ALICE, 874))], &[]),
        NO_CODE,
    );
    refused(push(&chain, vec![mint(ALICE, 874)], &[&a]), &frozen(ALICE));
    assert_eq!(issuer_of(&chain, 874), None);
    Ok(())
}

// NOBODY GIVES A FROZEN ACCOUNT CODE. A frozen account runs no code, and
// it stays so because every way to give an account code is a send as the
// account. Bob's owner froze his account. A stranger's `setCode` and
// `setCodeByHash` for him are refused by `setcode`: they need the
// account's consent (`authCode`), which is the account's own send in the
// same transaction. And each send as bob is refused as every send as a
// frozen account is, under his manager's key and through his owner's
// entry: the code itself, the consent, and the taking of code somebody
// staged for him (`setCodeStaged`). FAULT: a frozen account is given code
// (code that sends what its caller names, and whoever gave it acts as
// the frozen account for good).
#[psibase::test_case(packages("MultiAuth", "TestDefiner", "AuthSig", "AuthDelegate", "Nft"))]
fn nobody_gives_a_frozen_account_code(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let [_, b, ..] = four_keyed(&chain);
    let owner = owner_key();
    take_owner(&chain, BOB, &b, &owner);
    ok(push(&chain, vec![as_owner(freeze(BOB))], &[&owner]));

    let module = module_of(&chain, DEFINER);
    let size = module.len() as u32;
    let code = psibase::compress_code_quick(&module);
    let hash = psibase::sha256(&code);
    let definers = chain
        .code_hash_of(DEFINER)
        .expect("the test service runs code");
    let at_setcode = |sender: AccountNumber| setcode::Wrapper::pack_from(sender);
    let sets =
        |sender: AccountNumber| at_setcode(sender).setCode(BOB, 0, 0, size, code.clone().into());
    let sets_stored =
        |sender: AccountNumber| at_setcode(sender).setCodeByHash(BOB, definers.clone(), 0, 0);
    let consents = || at_setcode(BOB).authCode(BOB, hash.clone(), 0, 0);

    // A STRANGER, who also stages the code for bob to take.
    refused(push(&chain, vec![sets(ASKER)], &[]), NOT_THE_ACCOUNT);
    refused(push(&chain, vec![sets_stored(ASKER)], &[]), NOT_THE_ACCOUNT);
    ok(push(
        &chain,
        vec![at_setcode(ASKER).stageCode(BOB, 7, 0, 0, size, code.clone().into())],
        &[],
    ));
    let takes_staged = || at_setcode(BOB).setCodeStaged(ASKER, 7, 0, 0, hash.clone());

    // BOB'S OWN SENDS.
    let no = frozen(BOB);
    for action in [sets(BOB), sets_stored(BOB), consents(), takes_staged()] {
        refused(push(&chain, vec![action.clone()], &[&b]), &no);
        refused(push(&chain, vec![as_owner(action)], &[&owner]), &no);
    }
    // The consent, and a stranger's code after it in one transaction.
    refused(push(&chain, vec![consents(), sets(ASKER)], &[&b]), &no);
    assert_eq!(chain.code_hash_of(BOB), None);
    Ok(())
}

// A FROZEN ACCOUNT'S APPROVED PROPOSAL IS NOT SENT. The account is under
// `auth-multi`: two of its three members send as it, with their keys or
// by a proposal that one proposes and another approves. Its owner freezes
// it with a proposal approved and waiting. The members' keys send nothing
// as it, and the proposal is sent by nobody: not by the account's own
// unsigned send, and not by a member, whose send has the service run the
// proposal's actions as the account (`runAs`): the service decides for
// the account no more, so that is refused. FAULT: what an account's auth
// service does as the account is not asked of the freeze (its members, or
// a thief with two of their keys, empty the frozen account by a proposal
// they approved before).
#[psibase::test_case(packages("MultiAuth", "TestDefiner", "AuthSig", "AuthDelegate", "Nft"))]
fn a_frozen_accounts_approved_proposal_is_not_sent(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let [a, b, ..] = four_keyed(&chain);
    let owner = owner_key();
    role(&chain, BOARD, &[ALICE, BOB, CAROL], 2);
    ok(push(
        &chain,
        vec![accounts::Wrapper::pack_from(BOARD).claimOwner(claim(&chain, &owner))],
        &[&a, &b, &owner],
    ));
    let proposes =
        Wrapper::pack_from(ALICE).propose(BOARD, vec![mint(BOARD, 891)], "because".into(), None);
    ok(push(&chain, vec![proposes], &[&a]));
    let id = 1;
    ok(push(
        &chain,
        vec![Wrapper::pack_from(BOB).approve(id)],
        &[&b],
    ));

    ok(push(&chain, vec![as_owner(freeze(BOARD))], &[&owner]));
    let no = frozen(BOARD);
    refused(push(&chain, vec![mint(BOARD, 892)], &[&a, &b]), &no);
    refused(send(&chain, BOARD, id), &no);
    refused(
        push(
            &chain,
            vec![Wrapper::pack_from(ALICE).sendPreApproved(id)],
            &[&a],
        ),
        NOT_BY_A_WALK,
    );
    assert_eq!(issuer_of(&chain, 891), None);
    assert!(stored(&chain, id).is_some());
    Ok(())
}

// A HELD ACCOUNT AND A FROZEN ONE STILL SIGN IN AND READ. Reading stays
// open under both. A sign-in made before goes on reading: neither a hold
// nor a freeze moves the account's `authSequence`, which is what ends a
// sign-in. And a new sign-in is taken: the node's door asks the account's
// auth service itself, and reads neither state. Only what is SENT as the
// account is refused. Alice is frozen by her owner and bob is held; each
// is a member of an account, and is answered as its member on a sign-in
// from before and on a new one. What a chain does now, held as it is: who
// may sign in is for the sign-in's own rules to say.
#[psibase::test_case(packages("MultiAuth", "TestDefiner", "AuthSig", "AuthDelegate", "Nft"))]
fn a_held_account_and_a_frozen_one_still_sign_in_and_read(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    board_of_three(&chain);
    let owner = owner_key();
    open_account_takes_owner(&chain, ALICE, &owner);
    let standing = |session: &str| {
        chain.finish_block();
        let reply: serde_json::Value = chain
            .graphql_auth(
                Wrapper::SERVICE,
                r#"query { standing(account: "board") }"#,
                session,
            )
            .unwrap();
        data(&reply, "standing")
    };
    assert_eq!(standing(""), "no-session");
    let before = [ALICE, BOB].map(|who| chain.login(who, Wrapper::SERVICE).unwrap());

    ok(push(&chain, vec![as_owner(freeze(ALICE))], &[&owner]));
    hold(&chain, BOB, true);
    refused(push(&chain, vec![mint(ALICE, 881)], &[]), &frozen(ALICE));
    refused(push(&chain, vec![mint(BOB, 882)], &[]), "bob is held");

    for session in &before {
        assert_eq!(standing(session), "member");
    }
    for who in [ALICE, BOB] {
        let session = chain.login(who, Wrapper::SERVICE).unwrap();
        assert_eq!(standing(&session), "member", "{who}");
    }
    Ok(())
}
