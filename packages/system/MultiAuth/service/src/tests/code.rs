//! Who gives an account its code, on a tester chain. The `setcode` service
//! asks only that the sender is the account, or has its consent. And code
//! an account runs acts as the account with no auth service asked: it
//! calls `accounts::setAuthServ` as the account. So whoever may give an
//! account code may take the whole account, and the two auth services
//! that ask more for a change of who controls an account than for an
//! ordinary action ask it for the actions of `setcode` by which an account
//! comes to run code: `setCode`, `authCode` (the consent another sender
//! then uses), `setCodeStaged`, and `setFlags` (by which a service is let
//! write any account's code). Each test names the fault it is there to
//! catch.
//!
//! An account's MANAGER is as in `owner.rs`, where the owner's take-back
//! of an account from its code is tested.

use super::owner::{about, auth_service_of, module_of, returned, two_keyed, NO_CODE};
use super::*;
use psibase::services::setcode;
use psibase::services::transact::ServiceMethod;

/// The actions of `setcode` that are a change of who controls the account
/// that sends them.
const GIVES_CODE: [&str; 4] = ["setCode", "authCode", "setCodeStaged", "setFlags"];

/// What a consent to any action of `setcode` asks an auth service about.
fn any_action_of_setcode() -> Option<ServiceMethod> {
    Some(ServiceMethod {
        service: setcode::SERVICE,
        method: MethodNumber::new(0),
    })
}

/// The test service's module, as these tests give it to other accounts.
/// Its `relay` calls any action as the account that runs it.
struct Code {
    bytes: Vec<u8>,
    size: u32,
    hash: Checksum256,
}

impl Code {
    fn of_the_test_service(chain: &Chain) -> Self {
        let module = module_of(chain, DEFINER);
        let bytes = psibase::compress_code_quick(&module);
        Code {
            hash: psibase::sha256(&bytes),
            size: module.len() as u32,
            bytes,
        }
    }

    /// `sender` sets the code of `account`.
    fn set_by(&self, sender: AccountNumber, account: AccountNumber) -> Action {
        setcode::Wrapper::pack_from(sender).setCode(
            account,
            0,
            0,
            self.size,
            self.bytes.clone().into(),
        )
    }

    /// `account` sets its own code.
    fn set(&self, account: AccountNumber) -> Action {
        self.set_by(account, account)
    }

    /// `account` consents to one `setCode` of it by any sender.
    fn consent(&self, account: AccountNumber) -> Action {
        setcode::Wrapper::pack_from(account).authCode(account, self.hash.clone(), 0, 0)
    }

    /// `from` stages the code for `account` under `id`.
    fn stage(&self, from: AccountNumber, account: AccountNumber, id: u64) -> Action {
        setcode::Wrapper::pack_from(from).stageCode(
            account,
            id,
            0,
            0,
            self.size,
            self.bytes.clone().into(),
        )
    }

    /// `account` takes the code `from` staged for it under `id`.
    fn take(&self, account: AccountNumber, from: AccountNumber, id: u64) -> Action {
        setcode::Wrapper::pack_from(account).setCodeStaged(from, id, 0, 0, self.hash.clone())
    }
}

/// Anybody calls the code `account` runs, and that code sends
/// `accounts::setAuthServ(to)` as the account.
fn its_code_sets_the_manager(account: AccountNumber, to: AccountNumber) -> Action {
    t_definer::Wrapper::pack_from_to(ASKER, account)
        .relay(accounts::Wrapper::pack_from(account).setAuthServ(to), false)
}

// GIVING AN ACCOUNT CODE IS A CHANGE OF CONTROL, UNDER `auth-sig`. Erin has
// two keys there. Her daily key sends an ordinary action and stages code,
// and is refused `setCode`, `authCode` and `setCodeStaged` as it is
// refused `setAuthServ`. Asked outright, as a staged transaction or a
// `runAs` asks, the manager says no to each of them, to `setFlags` and to
// any action of `setcode`, where it says yes to `stageCode` and
// `setEntry`. Her control key sends them: the code set, the code removed,
// a consent another sender uses, the staged code taken. FAULT: the daily
// key gives the account code (that code then sends `setAuthServ` as the
// account with nobody asked, and whoever holds the daily key has the
// whole account).
#[psibase::test_case(packages("MultiAuth", "TestDefiner", "AuthSig", "AuthDelegate", "Nft"))]
fn giving_an_account_code_needs_the_control_key_of_auth_sig(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    open_account(&chain, ASKER);
    let (control, daily) = (key(6), key(7));
    two_keyed(&chain, ERIN, &control, &daily);
    let no = no_authority(ERIN);
    let code = Code::of_the_test_service(&chain);
    let remove = || psibase::remove_code_action(ERIN);

    ok(push(&chain, vec![mint(ERIN, 901)], &[&daily]));
    ok(push(&chain, vec![code.stage(ASKER, ERIN, 1)], &[]));
    ok(push(&chain, vec![code.stage(ERIN, ERIN, 2)], &[&daily]));
    for action in [
        code.set(ERIN),
        code.consent(ERIN),
        code.take(ERIN, ASKER, 1),
    ] {
        refused(push(&chain, vec![action], &[&daily]), &no);
    }
    // (The whole sentence a deploy signed with the daily key comes back
    // with.)
    refused(
        push(&chain, vec![code.set(ERIN)], &[&daily]),
        "Authorization for erin -> setcode::setcode failed",
    );
    refused(
        push(
            &chain,
            vec![code.consent(ERIN), code.set_by(ASKER, ERIN)],
            &[&daily],
        ),
        &no,
    );
    assert_eq!(chain.code_hash_of(ERIN), None);

    let stands = |method: Option<ServiceMethod>| {
        chain.start_block();
        auth_sig::Wrapper::push_from(&chain, ASKER)
            .isAuthSys(ERIN, vec![ERIN], method)
            .get()
            .unwrap()
    };
    assert!(stands(about(setcode::SERVICE, "stageCode")));
    assert!(stands(about(setcode::SERVICE, "setEntry")));
    for name in GIVES_CODE {
        assert!(!stands(about(setcode::SERVICE, name)), "{name}");
    }
    // (A consent to any action of `setcode` can match one of them.)
    assert!(!stands(any_action_of_setcode()));

    ok(push(&chain, vec![code.set(ERIN)], &[&control]));
    assert_eq!(chain.code_hash_of(ERIN), Some(code.hash.clone()));
    // (To remove the code is `setCode` too.)
    refused(push(&chain, vec![remove()], &[&daily]), &no);
    ok(push(&chain, vec![remove()], &[&control]));
    assert_eq!(chain.code_hash_of(ERIN), None);

    ok(push(
        &chain,
        vec![code.consent(ERIN), code.set_by(ASKER, ERIN)],
        &[&control],
    ));
    assert_eq!(chain.code_hash_of(ERIN), Some(code.hash.clone()));
    ok(push(&chain, vec![remove()], &[&control]));

    ok(push(&chain, vec![code.take(ERIN, ASKER, 1)], &[&control]));
    assert_eq!(chain.code_hash_of(ERIN), Some(code.hash.clone()));
    Ok(())
}

// AN ACCOUNT WITH ONE KEY DEPLOYS WITH IT. `auth-sig` keeps an owner key
// and an active key, and the tools make an account with one key in both
// places (`psibase::set_key_action`, as here, and
// `new_account_key_action`). That key is the owner key, so it gives the
// account code as before. FAULT: a deploy refused to the one key an
// account has.
#[psibase::test_case(packages("MultiAuth", "TestDefiner", "AuthSig", "AuthDelegate", "Nft"))]
fn an_account_with_one_key_deploys_with_it(chain: psibase::Chain) -> Result<(), psibase::Error> {
    open_account(&chain, ASKER);
    let only = key(5);
    chain.new_account(ERIN).unwrap();
    ok(push(
        &chain,
        vec![
            psibase::set_key_action(ERIN, &AnyPublicKey::from_spki(public(&only)).unwrap()),
            psibase::set_auth_service_action(ERIN, auth_sig::SERVICE),
        ],
        &[],
    ));
    let code = Code::of_the_test_service(&chain);

    refused(push(&chain, vec![code.set(ERIN)], &[]), &no_authority(ERIN));
    ok(push(&chain, vec![code.set(ERIN)], &[&only]));
    assert_eq!(chain.code_hash_of(ERIN), Some(code.hash.clone()));
    ok(push(
        &chain,
        vec![psibase::remove_code_action(ERIN)],
        &[&only],
    ));
    assert_eq!(chain.code_hash_of(ERIN), None);
    Ok(())
}

// GIVING AN ACCOUNT CODE IS A CHANGE OF CONTROL, UNDER `auth-multi`. The
// board sends with one approval and changes control with two. One
// member's key sends an ordinary action, stages code, and is refused
// `setCode`, `authCode` and `setCodeStaged`; asked outright, what a walk
// found stands for `stageCode` and for none of them, nor for `setFlags`,
// nor for any action of `setcode`.
// A proposal that takes the staged code is marked a change of control:
// one approval does not send it, and the second does. Two keys deploy
// directly. FAULT: one approver gives the shared account code (and that
// code then sets the account's auth service, alone, where its record asks
// two for a change of control).
#[psibase::test_case(packages("MultiAuth", "TestDefiner", "AuthSig", "AuthDelegate", "Nft"))]
fn giving_an_account_code_needs_the_control_rule_of_auth_multi(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let [a, b, ..] = four_keyed(&chain);
    role_with(&chain, BOARD, approvers(&[ALICE, BOB, CAROL]), 1, 2, false);
    let no = no_authority(BOARD);
    let code = Code::of_the_test_service(&chain);

    ok(push(&chain, vec![mint(BOARD, 911)], &[&a]));
    ok(push(&chain, vec![code.stage(ASKER, BOARD, 1)], &[]));
    ok(push(&chain, vec![code.stage(BOARD, BOARD, 2)], &[&a]));
    for action in [
        code.set(BOARD),
        code.consent(BOARD),
        code.take(BOARD, ASKER, 1),
    ] {
        refused(push(&chain, vec![action], &[&a]), &no);
    }
    assert_eq!(chain.code_hash_of(BOARD), None);

    let stands = |who: &[AccountNumber], method: Option<ServiceMethod>| {
        chain.start_block();
        Wrapper::push_from(&chain, ASKER)
            .isAuthSys(BOARD, who.to_vec(), method)
            .get()
            .unwrap()
    };
    for who in [&[ALICE][..], &[BOARD][..], &[ALICE, BOB][..]] {
        assert!(stands(who, about(setcode::SERVICE, "stageCode")));
        for name in GIVES_CODE {
            assert!(!stands(who, about(setcode::SERVICE, name)), "{name}");
        }
        // (A consent to any action of `setcode` can match one of them.)
        assert!(!stands(who, any_action_of_setcode()));
    }

    // BY A PROPOSAL it is marked a change of control, and the proposer's
    // one approval does not send it. The second approval does.
    ok(push(
        &chain,
        vec![Wrapper::pack_from(ALICE).propose(
            BOARD,
            vec![code.take(BOARD, ASKER, 1)],
            "mine".into(),
            None,
        )],
        &[&a],
    ));
    let deploy = 1;
    assert!(stored(&chain, deploy).unwrap().control);
    refused(send(&chain, BOARD, deploy), &no);
    refused(
        push(
            &chain,
            vec![Wrapper::pack_from(BOARD).sendPreApproved(deploy)],
            &[&a],
        ),
        &not_approved(1, 2),
    );
    assert_eq!(chain.code_hash_of(BOARD), None);
    ok(push(
        &chain,
        vec![Wrapper::pack_from(BOB).approve(deploy)],
        &[&b],
    ));
    ok(send(&chain, BOARD, deploy));
    assert_eq!(chain.code_hash_of(BOARD), Some(code.hash.clone()));

    // Signed directly by enough keys.
    ok(push(
        &chain,
        vec![psibase::remove_code_action(BOARD)],
        &[&a, &b],
    ));
    ok(push(&chain, vec![code.set(BOARD)], &[&a, &b]));
    assert_eq!(chain.code_hash_of(BOARD), Some(code.hash.clone()));
    Ok(())
}

// A SERVICE'S FLAGS ARE GIVEN UNDER THE CONTROL RULE. `setFlags` is sent by
// the `setcode` account alone, and a flag lets a service write any
// account's code. So it is a change of control to whoever decides for the
// `setcode` account: here erin under `auth-sig`, then the board under
// `auth-multi` (the account is theirs through `auth-delg`, which puts
// what is sent as it to their manager). What sends an ordinary action as
// the account is refused `setFlags`; what the manager asks for a change
// of control sets the flag. FAULT: the daily key, or one approver, of
// whoever decides for `setcode` gives a service a flag (and with the flag
// that service gives any account code).
#[psibase::test_case(packages("MultiAuth", "TestDefiner", "AuthSig", "AuthDelegate", "Nft"))]
fn a_services_flags_are_given_under_the_control_rule(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let [a, b, ..] = four_keyed(&chain);
    let (control, daily) = (key(6), key(7));
    two_keyed(&chain, ERIN, &control, &daily);
    role_with(&chain, BOARD, approvers(&[ALICE, BOB, CAROL]), 1, 2, false);
    let no = no_authority(setcode::SERVICE);
    // The flag is given to the decider's own account, which has none.
    let flags_of = |service: AccountNumber| {
        chain
            .kv_get::<CodeRow, _>(CodeRow::DB, &code_key(service))
            .unwrap()
            .map_or(0, |row| row.flags)
    };
    let flag = |service: AccountNumber| {
        setcode::Wrapper::pack().setFlags(service, CodeRow::ALLOW_CALLBACK_MODE)
    };

    // (On this chain `setcode` is under `auth-delg`, and anybody decides
    // for it until it is handed over; then who it was handed to does.)
    let mut hands_over: Vec<&SigningKey> = vec![];
    for (decider, walker, controls, id) in [
        (ERIN, &daily, vec![&control], 961),
        (BOARD, &a, vec![&a, &b], 962),
    ] {
        ok(push(
            &chain,
            vec![auth_delegate::Wrapper::pack_from(setcode::SERVICE).setOwner(decider)],
            &hands_over,
        ));
        assert_eq!(
            auth_service_of(&chain, setcode::SERVICE),
            auth_delegate::SERVICE
        );
        // The walker does send an ordinary action as the account.
        ok(push(&chain, vec![mint(setcode::SERVICE, id)], &[walker]));

        refused(push(&chain, vec![flag(decider)], &[walker]), &no);
        assert_eq!(flags_of(decider), 0);
        ok(push(&chain, vec![flag(decider)], &controls));
        assert_eq!(flags_of(decider), CodeRow::ALLOW_CALLBACK_MODE);
        hands_over = controls;
    }
    Ok(())
}

// THE ROAD FROM CODE TO THE MANAGER ENDS AT ITS FIRST STEP. The road:
// whoever may send an ordinary action as an account, and no change of its
// control, gives the account code whose action sends `setAuthServ` as the
// account; then anybody calls that action, and the account is under a
// manager of the walker's choosing with no auth service asked. Walked for
// erin by her daily key under `auth-sig`, and for the board by one
// approver where control asks two, step by step and in one transaction:
// the first step is refused, so the second finds no code, and the manager
// is who it was. With what the manager asks for a change of control the
// same two steps do go the whole road: the code is the account's then.
// FAULT: the first step goes through for the walker, and the account is
// the walker's.
#[psibase::test_case(packages("MultiAuth", "TestDefiner", "AuthSig", "AuthDelegate", "Nft"))]
fn the_road_from_code_to_the_manager_ends_at_its_first_step(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let [a, b, ..] = four_keyed(&chain);
    let (control, daily) = (key(6), key(7));
    two_keyed(&chain, ERIN, &control, &daily);
    role_with(&chain, BOARD, approvers(&[ALICE, BOB, CAROL]), 1, 2, false);
    let code = Code::of_the_test_service(&chain);

    for (account, walker, controls, manager, id) in [
        (ERIN, &daily, vec![&control], auth_sig::SERVICE, 921),
        (BOARD, &a, vec![&a, &b], crate::SERVICE, 922),
    ] {
        let first = || code.set(account);
        let second = || its_code_sets_the_manager(account, auth_any::SERVICE);
        let no = no_authority(account);
        // The walker does send an ordinary action as the account.
        ok(push(&chain, vec![mint(account, id)], &[walker]));

        refused(push(&chain, vec![first()], &[walker]), &no);
        refused(push(&chain, vec![second()], &[]), NO_CODE);
        refused(push(&chain, vec![first(), second()], &[walker]), &no);
        assert_eq!(chain.code_hash_of(account), None);
        assert_eq!(auth_service_of(&chain, account), manager);

        ok(push(&chain, vec![first()], &controls));
        ok(push(&chain, vec![second()], &[]));
        assert_eq!(auth_service_of(&chain, account), auth_any::SERVICE);
    }
    Ok(())
}

// A STAGED DEPLOY WAITS FOR THE CONTROL RULE. The staged-transaction
// service runs what is staged as an account once the account's manager
// says the acceptances stand for it (`isAuthSys`), and the manager answers
// for a deploy by its rule for a change of control.
// Under `auth-sig` an acceptance does not say with which key it was given,
// so it stands for an ordinary action and for no deploy: whichever of
// erin's two keys signed it, and for dave, who has one key in both places
// and deploys with it directly.
// Under `auth-multi` one member's acceptance stands for a deploy where the
// record's control rule is one, and not where it is two (frank and grace
// are on `auth-any`, so what their teams answer is the teams' own rule).
// A member's acceptance is put to the member's own manager with the action
// too: alice is under `auth-sig`, so hers runs her team's ordinary action
// and not its deploy, though one approval changes control there.
// FAULT: an acceptance that sends an ordinary action runs a staged deploy
// (the daily key, or one approver, then gives the account code through
// the staged-transaction service).
#[psibase::test_case(packages(
    "MultiAuth",
    "TestDefiner",
    "AuthSig",
    "AuthDelegate",
    "Nft",
    "StagedTx"
))]
fn a_staged_deploy_waits_for_the_control_rule(chain: psibase::Chain) -> Result<(), psibase::Error> {
    use psibase::services::staged_tx;
    let [a, .., d] = four_keyed(&chain);
    let (control, daily) = (key(6), key(7));
    two_keyed(&chain, ERIN, &control, &daily);
    let (frank, grace) = (account!("frank"), account!("grace"));
    for person in [frank, grace] {
        open_account(&chain, person);
    }
    let (pair, solo, keyed) = (
        account!("pairboard"),
        account!("soloboard"),
        account!("keyedboard"),
    );
    role_with(&chain, pair, approvers(&[frank, grace]), 1, 2, false);
    role_with(&chain, solo, approvers(&[frank, grace]), 1, 1, false);
    role_with(&chain, keyed, approvers(&[ALICE, BOB]), 1, 1, false);
    let code = Code::of_the_test_service(&chain);

    // `action` staged by the asker and accepted by `accepter`, whose
    // acceptance is signed with `signed`; then the asker has it run.
    let staged_and_accepted = |action: Action, accepter: AccountNumber, signed: &[&SigningKey]| {
        chain.start_block();
        let id = staged_tx::Wrapper::push_from(&chain, ASKER)
            .propose(vec![action], false)
            .get()
            .unwrap();
        let txid = staged_tx::Wrapper::push_from(&chain, ASKER)
            .get_staged_tx(id)
            .get()
            .unwrap()
            .txid;
        ok(push(
            &chain,
            vec![staged_tx::Wrapper::pack_from(accepter).accept(id, txid.clone())],
            signed,
        ));
        staged_tx::Wrapper::push_from(&chain, ASKER).execute(id, txid)
    };
    let waits = |account: AccountNumber| format!("Authorization for {account} failed");

    staged_and_accepted(mint(ERIN, 941), ERIN, &[&daily]).get()?;
    assert_eq!(issuer_of(&chain, 941), Some(ERIN));
    staged_and_accepted(code.set(ERIN), ERIN, &[&daily]).match_error(&waits(ERIN))?;
    staged_and_accepted(code.set(ERIN), ERIN, &[&control]).match_error(&waits(ERIN))?;
    assert_eq!(chain.code_hash_of(ERIN), None);

    staged_and_accepted(mint(DAVE, 942), DAVE, &[&d]).get()?;
    assert_eq!(issuer_of(&chain, 942), Some(DAVE));
    staged_and_accepted(code.set(DAVE), DAVE, &[&d]).match_error(&waits(DAVE))?;
    assert_eq!(chain.code_hash_of(DAVE), None);
    ok(push(&chain, vec![code.set(DAVE)], &[&d]));
    assert_eq!(chain.code_hash_of(DAVE), Some(code.hash.clone()));

    staged_and_accepted(mint(pair, 943), frank, &[]).get()?;
    assert_eq!(issuer_of(&chain, 943), Some(pair));
    staged_and_accepted(code.set(pair), frank, &[]).match_error(&waits(pair))?;
    assert_eq!(chain.code_hash_of(pair), None);
    staged_and_accepted(code.set(solo), frank, &[]).get()?;
    assert_eq!(chain.code_hash_of(solo), Some(code.hash.clone()));

    staged_and_accepted(mint(keyed, 944), ALICE, &[&a]).get()?;
    assert_eq!(issuer_of(&chain, 944), Some(keyed));
    staged_and_accepted(code.set(keyed), ALICE, &[&a]).match_error(&waits(keyed))?;
    assert_eq!(chain.code_hash_of(keyed), None);
    Ok(())
}

// A STAGED DEPLOY THAT IS SET TO RUN BY ITSELF STAYS STAGED. A transaction
// staged with `auto_exec`, as the command-line tool stages one
// (`--proposer`), runs in the acceptance that makes its acceptances stand,
// and a proposal is its proposer's acceptance. So an ordinary action that
// an account under `auth-sig` proposes for itself runs in the proposal. A
// deploy it proposes for itself does not: the proposal is taken, nothing is
// refused, and the transaction stays staged; for erin with either of her
// keys, and for dave with the one key he deploys with directly. The same
// for a team under `auth-multi` whose members sign with keys, when each of
// them has accepted. Asked outright, `execute` is refused, and the proposer
// removes what it staged.
// An install makes an account and gives it code in one staged transaction.
// The new account is not there when the acceptances are weighed, so the
// transaction starts, and it is refused where the code is given: the
// proposal fails with it, nothing is staged and nothing is made.
// FAULT: a deploy runs in its own proposal (the daily key gives the account
// code by proposing it).
#[psibase::test_case(packages(
    "MultiAuth",
    "TestDefiner",
    "AuthSig",
    "AuthDelegate",
    "Nft",
    "StagedTx"
))]
fn a_staged_deploy_set_to_run_by_itself_stays_staged(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    use psibase::services::staged_tx;
    let [a, b, _, d] = four_keyed(&chain);
    let (control, daily) = (key(6), key(7));
    two_keyed(&chain, ERIN, &control, &daily);
    let keyed = account!("keyedboard");
    role_with(&chain, keyed, approvers(&[ALICE, BOB]), 1, 1, false);
    let code = Code::of_the_test_service(&chain);

    // `proposer` stages `action` to run by itself: the id it is staged
    // under.
    let proposed = |proposer: AccountNumber, action: Action, signed: &SigningKey| {
        let propose = staged_tx::Wrapper::pack_from(proposer).propose(vec![action], true);
        let trace = push(&chain, vec![propose], &[signed]);
        psio::from_pssz::<u32>(&returned(&trace, 0)).unwrap()
    };
    let staged = |id: u32| {
        chain.start_block();
        staged_tx::Wrapper::push_from(&chain, ASKER)
            .get_staged_tx(id)
            .get()
            .ok()
    };
    let execute = |id: u32, txid: &Checksum256| {
        staged_tx::Wrapper::push_from(&chain, ASKER).execute(id, txid.clone())
    };
    let waits = |account: AccountNumber| format!("Authorization for {account} failed");
    // `proposer` stages an install to run by itself: `owner` makes `fresh`
    // its own, and `fresh` sets its code.
    let install = |proposer: AccountNumber,
                   owner: AccountNumber,
                   fresh: AccountNumber,
                   signed: &SigningKey| {
        let actions = vec![
            auth_delegate::Wrapper::pack_from(owner).newAccount(
                fresh,
                owner,
                accounts::NewAccountMode::RequireNew,
            ),
            code.set(fresh),
        ];
        push(
            &chain,
            vec![staged_tx::Wrapper::pack_from(proposer).propose(actions, true)],
            &[signed],
        )
    };
    let exists = |account: AccountNumber| {
        chain.start_block();
        accounts::Wrapper::push_from(&chain, ASKER)
            .exists(account)
            .get()
            .unwrap()
    };

    for (account, signed, id, fresh) in [
        (ERIN, &daily, 951, account!("erinsapp")),
        (ERIN, &control, 952, account!("erinsapp2")),
        (DAVE, &d, 953, account!("davesapp")),
    ] {
        let ordinary = proposed(account, mint(account, id), signed);
        assert_eq!(issuer_of(&chain, id), Some(account));
        assert!(staged(ordinary).is_none());

        let deploy = proposed(account, code.set(account), signed);
        let waiting = staged(deploy).expect("the deploy stays staged");
        assert_eq!(chain.code_hash_of(account), None);
        execute(deploy, &waiting.txid).match_error(&waits(account))?;
        ok(push(
            &chain,
            vec![staged_tx::Wrapper::pack_from(account).remove(deploy, waiting.txid)],
            &[signed],
        ));
        assert!(staged(deploy).is_none());

        refused(install(account, account, fresh, signed), &waits(fresh));
        assert!(!exists(fresh));
    }

    let ordinary = proposed(ALICE, mint(keyed, 954), &a);
    assert_eq!(issuer_of(&chain, 954), Some(keyed));
    assert!(staged(ordinary).is_none());

    let deploy = proposed(ALICE, code.set(keyed), &a);
    let waiting = staged(deploy).expect("the team's deploy stays staged");
    ok(push(
        &chain,
        vec![staged_tx::Wrapper::pack_from(BOB).accept(deploy, waiting.txid.clone())],
        &[&b],
    ));
    assert!(staged(deploy).is_some());
    assert_eq!(chain.code_hash_of(keyed), None);
    execute(deploy, &waiting.txid).match_error(&waits(keyed))?;

    let fresh = account!("teamsapp");
    refused(install(ALICE, keyed, fresh, &a), &waits(fresh));
    assert!(!exists(fresh));
    Ok(())
}

// THE PRODUCERS' ACCEPTANCE RUNS NO STAGED DEPLOY WHERE THEY ARE UNDER
// `auth-sig`. What `root` owns (the accounts of the chain's packages) is
// sent on the producers' word: signed with their keys, or staged and
// accepted by them. The producer here is under `auth-sig` with one key in
// both places, as a chain booted with a key has it. Its key signs a deploy
// of an account `root` owns. Its acceptance runs an ordinary action staged
// for that account and not a deploy staged for it: an acceptance does not
// say with which key it was given, and the producer's own manager is asked
// with the action.
// Staged to run by itself, as the command-line tool stages a deploy or an
// install: the ordinary action runs in the producer's acceptance; a deploy
// to an account that exists stays staged behind an acceptance that is
// taken; an install's acceptance is refused where the new account is given
// its code, and nothing is made.
// FAULT: an acceptance of a producer under `auth-sig`, which its active key
// signs, gives an account of the chain's packages code.
#[psibase::test_case(packages(
    "MultiAuth",
    "TestDefiner",
    "AuthSig",
    "AuthDelegate",
    "Nft",
    "StagedTx"
))]
fn the_producers_acceptance_runs_no_staged_deploy_under_auth_sig(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    use psibase::services::{producers, staged_tx};
    use psibase::tester::PRODUCER_ACCOUNT;
    open_account(&chain, ASKER);
    let app = account!("rootsapp");
    owned_account(&chain, app, producers::ROOT);
    let code = Code::of_the_test_service(&chain);
    // (Last: from here nothing is sent as what `root` owns without the key.)
    let only = key(5);
    let spec = || auth_sig::KeySpec::of(public(&only).into());
    ok(push(
        &chain,
        vec![
            auth_sig::Wrapper::pack_from(PRODUCER_ACCOUNT).setKeys(spec(), spec()),
            accounts::Wrapper::pack_from(PRODUCER_ACCOUNT).setAuthServ(auth_sig::SERVICE),
        ],
        &[],
    ));

    let staged_and_accepted = |action: Action| {
        chain.start_block();
        let id = staged_tx::Wrapper::push_from(&chain, ASKER)
            .propose(vec![action], false)
            .get()
            .unwrap();
        let txid = staged_tx::Wrapper::push_from(&chain, ASKER)
            .get_staged_tx(id)
            .get()
            .unwrap()
            .txid;
        ok(push(
            &chain,
            vec![staged_tx::Wrapper::pack_from(PRODUCER_ACCOUNT).accept(id, txid.clone())],
            &[&only],
        ));
        staged_tx::Wrapper::push_from(&chain, ASKER).execute(id, txid)
    };

    refused(push(&chain, vec![mint(app, 971)], &[]), &no_authority(app));
    staged_and_accepted(mint(app, 971)).get()?;
    assert_eq!(issuer_of(&chain, 971), Some(app));
    staged_and_accepted(code.set(app)).match_error(&format!("Authorization for {app} failed"))?;
    assert_eq!(chain.code_hash_of(app), None);

    // SET TO RUN BY ITSELF, as the command-line tool stages an install.
    let staged_to_run = |actions: Vec<Action>| {
        chain.start_block();
        let id = staged_tx::Wrapper::push_from(&chain, ASKER)
            .propose(actions, true)
            .get()
            .unwrap();
        let txid = staged_tx::Wrapper::push_from(&chain, ASKER)
            .get_staged_tx(id)
            .get()
            .unwrap()
            .txid;
        (id, txid)
    };
    let accepted = |id: u32, txid: &Checksum256| {
        push(
            &chain,
            vec![staged_tx::Wrapper::pack_from(PRODUCER_ACCOUNT).accept(id, txid.clone())],
            &[&only],
        )
    };
    let still_staged = |id: u32| {
        chain.start_block();
        staged_tx::Wrapper::push_from(&chain, ASKER)
            .get_staged_tx(id)
            .get()
            .is_ok()
    };
    // An ordinary action runs in the producer's acceptance. A deploy to
    // an account that exists does not: the acceptance is taken, and the
    // transaction stays staged.
    let (id, txid) = staged_to_run(vec![mint(app, 972)]);
    ok(accepted(id, &txid));
    assert_eq!(issuer_of(&chain, 972), Some(app));
    assert!(!still_staged(id));
    let (id, txid) = staged_to_run(vec![code.set(app)]);
    ok(accepted(id, &txid));
    assert!(still_staged(id));
    assert_eq!(chain.code_hash_of(app), None);
    // An install makes the account and gives it code in one staged
    // transaction. The account is not there when the acceptance is
    // weighed, so the transaction starts, and it is refused where the
    // code is given: the acceptance fails with it, and nothing is made.
    let fresh = account!("freshapp");
    let (id, txid) = staged_to_run(vec![
        auth_delegate::Wrapper::pack_from(producers::ROOT).newAccount(
            fresh,
            producers::ROOT,
            accounts::NewAccountMode::RequireNew,
        ),
        code.set(fresh),
    ]);
    refused(
        accepted(id, &txid),
        &format!("Authorization for {fresh} failed"),
    );
    assert!(still_staged(id));
    chain.start_block();
    assert!(!accounts::Wrapper::push_from(&chain, ASKER)
        .exists(fresh)
        .get()?);

    ok(push(&chain, vec![code.set(app)], &[&only]));
    assert_eq!(chain.code_hash_of(app), Some(code.hash.clone()));
    Ok(())
}

// AN ACCEPTANCE ENDS WHEN THE ACCOUNT'S KEYS CHANGE. Erin accepts a staged
// action with her daily key. Then her control key makes itself her daily
// key too (`setActive`): she has one key in both places. The acceptance
// made before no longer stands, and one made after does. FAULT: an
// acceptance outlives the keys it was given under (a key that was the
// daily key would have accepted for an account whose one key it is not).
#[psibase::test_case(packages(
    "MultiAuth",
    "TestDefiner",
    "AuthSig",
    "AuthDelegate",
    "Nft",
    "StagedTx"
))]
fn an_acceptance_ends_when_the_accounts_keys_change(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    use psibase::services::staged_tx;
    open_account(&chain, ASKER);
    let (control, daily) = (key(6), key(7));
    two_keyed(&chain, ERIN, &control, &daily);

    chain.start_block();
    let id = staged_tx::Wrapper::push_from(&chain, ASKER)
        .propose(vec![mint(ERIN, 981)], false)
        .get()?;
    let txid = staged_tx::Wrapper::push_from(&chain, ASKER)
        .get_staged_tx(id)
        .get()?
        .txid;
    let accept = || staged_tx::Wrapper::pack_from(ERIN).accept(id, txid.clone());
    let execute = || staged_tx::Wrapper::push_from(&chain, ASKER).execute(id, txid.clone());
    ok(push(&chain, vec![accept()], &[&daily]));

    ok(push(
        &chain,
        vec![auth_sig::Wrapper::pack_from(ERIN)
            .setActive(auth_sig::KeySpec::of(public(&control).into()))],
        &[&control],
    ));
    refused(
        push(&chain, vec![mint(ERIN, 982)], &[&daily]),
        &no_authority(ERIN),
    );
    execute().match_error(&format!("Authorization for {ERIN} failed"))?;
    assert_eq!(issuer_of(&chain, 981), None);

    ok(push(&chain, vec![accept()], &[&control]));
    execute().get()?;
    assert_eq!(issuer_of(&chain, 981), Some(ERIN));
    Ok(())
}
