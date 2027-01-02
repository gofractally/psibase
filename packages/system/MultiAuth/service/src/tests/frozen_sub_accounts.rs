use super::frozen_address::request;
use super::frozen_sign_in::{account_of, admins, appoints, reads_the_nodes_counts};
use super::owner::{as_owner, holders_of, module_of, owner_key};
use super::owner_change::{alice_and_her_owner, asked_for, each_once, requests_of, told, Told};
use super::owner_freeze::{
    by_its_code, decider_of, freeze, frozen, given_code, hold, is_frozen, open_account_takes_owner,
    row_of, signs_in, CONSENT_BY_A_PRIMARY, NOT_ITS_PRIMARY,
};
use super::*;
use psibase::services::accounts::{NewAccountMode, ACTS_AS_PRIMARY, OWNER_FROZEN};
use psibase::services::{r_ipfs, setcode, staged_tx};

const ALICES: AccountNumber = account!("alice+1");
const ALICES_UNMADE: AccountNumber = account!("alice+7");
const CAROLS: AccountNumber = account!("carol+1");
const CAROLS_UNMADE: AccountNumber = account!("carol+7");

fn stopped(sub: AccountNumber, so: &str) -> String {
    let primary = sub.base();
    format!("{sub} is a sub-account of {primary}, which is frozen by its owner: {so}")
}

fn sends_nothing(sub: AccountNumber) -> String {
    stopped(sub, "nothing can be done as it")
}

fn takes_no_code(sub: AccountNumber) -> String {
    stopped(sub, "the code it runs is not changed")
}

fn a_sub_account_runs_code(sub: AccountNumber) -> String {
    let primary = sub.base();
    format!("{sub}, a sub-account of {primary}, runs code: remove it first")
}

fn makes(sub: AccountNumber, by: AccountNumber) -> Action {
    accounts::Wrapper::pack_from(by).newAccount(sub, auth_any::SERVICE, NewAccountMode::RequireNew)
}

fn exists(chain: &Chain, account: AccountNumber) -> bool {
    accounts::Wrapper::push_from(chain, ASKER)
        .exists(account)
        .get()
        .unwrap()
}

fn goes_under_its_own_key(chain: &Chain, sub: AccountNumber, key: &SigningKey) {
    let spec = || auth_sig::KeySpec::of(public(key).into());
    ok(push(
        chain,
        vec![
            auth_sig::Wrapper::pack_from(sub).setKeys(spec(), spec()),
            accounts::Wrapper::pack_from(sub).setAuthServ(auth_sig::SERVICE),
        ],
        &[],
    ));
}

fn alice_and_carol_each_with_a_sub_account(
    chain: &Chain,
) -> ([SigningKey; 4], SigningKey, [SigningKey; 2]) {
    let (keys, owner) = alice_and_her_owner(chain);
    let of_the_subs = [key(5), key(6)];
    for (sub, primarys, its_own) in [
        (ALICES, &keys[0], &of_the_subs[0]),
        (CAROLS, &keys[2], &of_the_subs[1]),
    ] {
        ok(push(chain, vec![makes(sub, sub.base())], &[primarys]));
        goes_under_its_own_key(chain, sub, its_own);
    }
    (keys, owner, of_the_subs)
}

struct Code {
    size: u32,
    bytes: Vec<u8>,
    hash: Checksum256,
}

fn the_test_services_code(chain: &Chain) -> Code {
    let module = module_of(chain, DEFINER);
    let bytes = psibase::compress_code_quick(&module);
    Code {
        size: module.len() as u32,
        hash: psibase::sha256(&bytes),
        bytes,
    }
}

fn code_with_a_mark(module: &[u8], mark: u8) -> Code {
    let marked = [module, &[0, 3, 1, b'n', mark][..]].concat();
    let bytes = psibase::compress_code_quick(&marked);
    Code {
        size: marked.len() as u32,
        hash: psibase::sha256(&bytes),
        bytes,
    }
}

fn consents(by: AccountNumber, to_code_of: AccountNumber, code: &Code) -> Action {
    setcode::Wrapper::pack_from(by).authCode(to_code_of, code.hash.clone(), 0, 0)
}

fn sets(by: AccountNumber, code_of: AccountNumber, code: &Code) -> Action {
    setcode::Wrapper::pack_from(by).setCode(code_of, 0, 0, code.size, code.bytes.clone().into())
}

fn by_its_primary(action: Action) -> Action {
    transact::Wrapper::pack_from(action.sender.base()).runAs(action, vec![])
}

fn removes_the_code_of(sub: AccountNumber) -> Action {
    as_owner(psibase::remove_code_action(sub))
}

fn removes_its_own_code(sub: AccountNumber) -> Action {
    Action {
        sender: sub,
        ..psibase::remove_code_action(sub)
    }
}

fn removes_all_code(under: AccountNumber) -> Action {
    setcode::Wrapper::pack_from(under).removeAllCode()
}

fn the_owners_two_actions(account: AccountNumber) -> Vec<Action> {
    vec![
        as_owner(removes_all_code(account)),
        as_owner(freeze(account)),
    ]
}

fn code_row_of(chain: &Chain, account: AccountNumber) -> Option<CodeRow> {
    chain
        .kv_get::<CodeRow, _>(CodeRow::DB, &code_key(account))
        .unwrap()
}

fn names_under(primary: AccountNumber) -> impl Iterator<Item = AccountNumber> {
    (0..=255).map(move |n| primary.with_subaccount(Subaccount(n)))
}

fn nothing_runs_code_under(chain: &Chain, primary: AccountNumber) -> bool {
    names_under(primary).all(|name| chain.code_hash_of(name).is_none())
}

fn is_stored(chain: &Chain, code: &CodeRow) -> bool {
    let key = code_by_hash_key(&code.codeHash, code.vmType, code.vmVersion);
    chain
        .kv_get_bytes(DbId::Native, &psio::to_key(&key))
        .is_some()
}

fn asks_the_file_store(app: AccountNumber, as_who: AccountNumber) -> Action {
    r_ipfs::Wrapper::pack_from(as_who).serveAppFile(
        app,
        DAVE,
        "picture.png".to_string(),
        request(app, "GET", "/picture.png"),
    )
}

fn not_the_app(who: AccountNumber, app: AccountNumber) -> String {
    format!("{who} is not the app {app} nor its server")
}

#[psibase::test_case(packages("MultiAuth", "TestDefiner", "AuthSig", "AuthDelegate", "Nft"))]
fn nothing_is_sent_as_a_sub_account_of_a_frozen_account(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let ([a, _, c, _], owner, [alices, carols]) = alice_and_carol_each_with_a_sub_account(&chain);
    for (sub, its_own, primarys, id) in [(ALICES, &alices, &a, 1101), (CAROLS, &carols, &c, 1103)] {
        ok(push(&chain, vec![mint(sub, id)], &[its_own]));
        ok(push(
            &chain,
            vec![by_its_primary(mint(sub, id + 1))],
            &[primarys],
        ));
        assert_eq!(decider_of(&chain, sub), auth_sig::SERVICE, "{sub}");
        assert!(!is_frozen(&chain, sub), "{sub}");
    }
    let before = row_of(&chain, ALICES);
    told(&chain);

    ok(push(&chain, vec![as_owner(freeze(ALICE))], &[&owner]));
    assert_eq!(told(&chain), each_once(&[Told::Froze(ALICE)]));
    assert_eq!(row_of(&chain, ALICES), before);
    assert_eq!(decider_of(&chain, ALICES), accounts::SERVICE);
    assert!(is_frozen(&chain, ALICES));
    let no = sends_nothing(ALICES);
    refused(push(&chain, vec![mint(ALICES, 1105)], &[&alices]), &no);
    refused(
        push(&chain, vec![mint(ALICES, 1105)], &[&alices, &owner]),
        &no,
    );
    refused(
        push(&chain, vec![as_owner(mint(ALICES, 1105))], &[&owner]),
        &no,
    );
    refused(
        push(&chain, vec![by_its_primary(mint(ALICES, 1105))], &[&a]),
        &frozen(ALICE),
    );
    assert_eq!(issuer_of(&chain, 1105), None);

    ok(push(&chain, vec![mint(CAROLS, 1106)], &[&carols]));
    ok(push(
        &chain,
        vec![by_its_primary(mint(CAROLS, 1107))],
        &[&c],
    ));
    assert_eq!(decider_of(&chain, CAROLS), auth_sig::SERVICE);
    assert!(!is_frozen(&chain, CAROLS));
    Ok(())
}

#[psibase::test_case(packages("MultiAuth", "TestDefiner", "AuthSig", "AuthDelegate", "Nft"))]
fn what_is_set_up_in_the_freezes_own_transaction_sends_nothing_after_it(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let (_, owner, [alices, carols]) = alice_and_carol_each_with_a_sub_account(&chain);
    let made_ahead = account!("alice+2");
    let ahead_of_the_freeze = || {
        vec![
            mint(ALICES, 1111),
            as_owner(makes(made_ahead, ALICE)),
            mint(made_ahead, 1112),
            as_owner(freeze(ALICE)),
        ]
    };
    let and_then = |last: Action| {
        let mut actions = ahead_of_the_freeze();
        actions.push(last);
        actions
    };

    for sub in [ALICES, made_ahead] {
        refused(
            push(&chain, and_then(mint(sub, 1113)), &[&alices, &owner]),
            &sends_nothing(sub),
        );
        assert!(!is_frozen(&chain, ALICE), "{sub}");
        assert!(!exists(&chain, made_ahead), "{sub}");
        assert_eq!(issuer_of(&chain, 1111), None, "{sub}");
    }

    ok(push(
        &chain,
        and_then(mint(CAROLS, 1113)),
        &[&alices, &owner, &carols],
    ));
    assert!(is_frozen(&chain, ALICE));
    assert_eq!(issuer_of(&chain, 1111), Some(ALICES));
    assert_eq!(issuer_of(&chain, 1112), Some(made_ahead));
    assert_eq!(issuer_of(&chain, 1113), Some(CAROLS));
    refused(
        push(&chain, vec![mint(ALICES, 1114)], &[&alices]),
        &sends_nothing(ALICES),
    );
    refused(
        push(&chain, vec![mint(made_ahead, 1114)], &[]),
        &sends_nothing(made_ahead),
    );
    assert_eq!(issuer_of(&chain, 1114), None);
    Ok(())
}

#[psibase::test_case(packages("MultiAuth", "TestDefiner", "AuthSig", "AuthDelegate", "Nft"))]
fn a_sub_account_of_a_frozen_account_decides_for_nobody_and_nobody_for_it(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let ([a, b, c, d], owner, [alices, carols]) = alice_and_carol_each_with_a_sub_account(&chain);
    open_account(&chain, ERIN);
    let under = |account: AccountNumber, decider: AccountNumber| {
        vec![
            auth_delegate::Wrapper::pack_from(account).setOwner(decider),
            accounts::Wrapper::pack_from(account).setAuthServ(auth_delegate::SERVICE),
        ]
    };
    let [alices_under_erin, carols_under_erin] = [account!("alice+2"), account!("carol+2")];
    for (sub, primarys) in [(alices_under_erin, &a), (carols_under_erin, &c)] {
        ok(push(&chain, vec![makes(sub, sub.base())], &[primarys]));
        ok(push(&chain, under(sub, ERIN), &[]));
    }
    ok(push(&chain, under(DAVE, ALICES), &[&d]));
    ok(push(&chain, under(BOB, CAROLS), &[&b]));
    let erin_runs = |sub: AccountNumber, id: u32| {
        transact::Wrapper::pack_from(ERIN).runAs(mint(sub, id), vec![])
    };
    ok(push(&chain, vec![mint(DAVE, 1121)], &[&alices]));
    ok(push(&chain, vec![mint(alices_under_erin, 1122)], &[]));
    ok(push(&chain, vec![erin_runs(alices_under_erin, 1123)], &[]));
    assert_eq!(issuer_of(&chain, 1123), Some(alices_under_erin));

    ok(push(&chain, vec![as_owner(freeze(ALICE))], &[&owner]));
    refused(
        push(&chain, vec![mint(DAVE, 1124)], &[&alices]),
        &no_authority(DAVE),
    );
    assert!(!is_frozen(&chain, DAVE));
    refused(
        push(&chain, vec![mint(alices_under_erin, 1124)], &[]),
        &sends_nothing(alices_under_erin),
    );
    refused(
        push(&chain, vec![erin_runs(alices_under_erin, 1124)], &[]),
        NOT_BY_A_WALK,
    );
    assert_eq!(issuer_of(&chain, 1124), None);

    ok(push(&chain, vec![mint(BOB, 1125)], &[&carols]));
    ok(push(&chain, vec![mint(carols_under_erin, 1126)], &[]));
    ok(push(&chain, vec![erin_runs(carols_under_erin, 1127)], &[]));
    assert_eq!(issuer_of(&chain, 1127), Some(carols_under_erin));
    Ok(())
}

#[psibase::test_case(packages("MultiAuth", "TestDefiner", "AuthSig", "AuthDelegate", "Nft"))]
fn the_key_of_a_member_that_is_a_sub_account_of_a_frozen_account_is_no_approval(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let ([_, b, ..], owner, [alices, carols]) = alice_and_carol_each_with_a_sub_account(&chain);
    role(&chain, BOARD, &[ALICES, CAROLS, BOB], 2);
    ok(push(&chain, vec![mint(BOARD, 1191)], &[&alices, &b]));
    ok(push(&chain, vec![mint(BOARD, 1192)], &[&carols, &b]));

    ok(push(&chain, vec![as_owner(freeze(ALICE))], &[&owner]));
    refused(
        push(&chain, vec![mint(BOARD, 1193)], &[&alices, &b]),
        &no_authority(BOARD),
    );
    assert_eq!(issuer_of(&chain, 1193), None);
    ok(push(&chain, vec![mint(BOARD, 1193)], &[&carols, &b]));
    Ok(())
}

#[psibase::test_case(packages(
    "MultiAuth",
    "TestDefiner",
    "AuthSig",
    "AuthDelegate",
    "Nft",
    "StagedTx"
))]
fn a_staged_transaction_of_a_sub_account_is_not_run_once_its_primary_is_frozen(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let (_, owner, [alices, carols]) = alice_and_carol_each_with_a_sub_account(&chain);
    let staged_and_accepted = |sub: AccountNumber, its_own: &SigningKey, mints: u32| {
        chain.start_block();
        let id = staged_tx::Wrapper::push_from(&chain, ASKER)
            .propose(vec![mint(sub, mints)], false)
            .get()
            .unwrap();
        let txid = staged_tx::Wrapper::push(&chain)
            .get_staged_tx(id)
            .get()
            .unwrap()
            .txid;
        ok(push(
            &chain,
            vec![staged_tx::Wrapper::pack_from(sub).accept(id, txid.clone())],
            &[its_own],
        ));
        (id, txid)
    };
    let of_alices = staged_and_accepted(ALICES, &alices, 1131);
    let of_carols = staged_and_accepted(CAROLS, &carols, 1132);
    let execute = |(id, txid): &(u32, Checksum256)| {
        chain.start_block();
        staged_tx::Wrapper::push_from(&chain, ASKER).execute(*id, txid.clone())
    };

    ok(push(&chain, vec![as_owner(freeze(ALICE))], &[&owner]));
    execute(&of_alices).match_error(&format!("Authorization for {ALICES} failed"))?;
    assert_eq!(issuer_of(&chain, 1131), None);

    execute(&of_carols).get()?;
    assert_eq!(issuer_of(&chain, 1132), Some(CAROLS));
    Ok(())
}

#[psibase::test_case(packages("MultiAuth", "TestDefiner", "AuthSig", "AuthDelegate", "Nft"))]
fn the_file_store_is_not_asked_as_a_sub_account_of_a_frozen_app(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let ([_, b, ..], owner, [alices, carols]) = alice_and_carol_each_with_a_sub_account(&chain);
    for (app, sub, its_own) in [(ALICE, ALICES, &alices), (CAROL, CAROLS, &carols)] {
        ok(push(
            &chain,
            vec![asks_the_file_store(app, sub)],
            &[its_own],
        ));
        refused(
            push(&chain, vec![asks_the_file_store(app, BOB)], &[&b]),
            &not_the_app(BOB, app),
        );
    }

    ok(push(&chain, vec![as_owner(freeze(ALICE))], &[&owner]));
    refused(
        push(&chain, vec![asks_the_file_store(ALICE, ALICES)], &[&alices]),
        &sends_nothing(ALICES),
    );
    ok(push(
        &chain,
        vec![asks_the_file_store(CAROL, CAROLS)],
        &[&carols],
    ));
    Ok(())
}

#[psibase::test_case(packages("MultiAuth", "TestDefiner", "AuthSig", "AuthDelegate", "Nft"))]
fn the_file_store_is_not_asked_by_the_code_of_a_sub_account_of_a_frozen_app(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let ([a, _, c, _], owner, _) = alice_and_carol_each_with_a_sub_account(&chain);
    for (sub, primarys) in [(ALICES, &a), (CAROLS, &c)] {
        given_code(&chain, sub, primarys);
        ok(push(
            &chain,
            vec![by_its_code(sub, asks_the_file_store(sub.base(), sub))],
            &[],
        ));
    }
    refused(
        push(
            &chain,
            vec![by_its_code(CAROLS, asks_the_file_store(ALICE, CAROLS))],
            &[],
        ),
        &not_the_app(CAROLS, ALICE),
    );

    refused(
        push(&chain, vec![as_owner(freeze(ALICE))], &[&owner]),
        &a_sub_account_runs_code(ALICES),
    );
    ok(push(
        &chain,
        vec![removes_the_code_of(ALICES), as_owner(freeze(ALICE))],
        &[&owner],
    ));
    assert!(is_frozen(&chain, ALICE));
    assert_eq!(chain.code_hash_of(ALICES), None);
    let asked = push(
        &chain,
        vec![by_its_code(ALICES, asks_the_file_store(ALICE, ALICES))],
        &[],
    );
    assert!(asked.error.is_some());
    ok(push(
        &chain,
        vec![by_its_code(CAROLS, asks_the_file_store(CAROL, CAROLS))],
        &[],
    ));
    Ok(())
}

#[psibase::test_case(packages("MultiAuth", "TestDefiner", "AuthSig", "AuthDelegate", "Nft"))]
fn a_frozen_account_makes_no_sub_account(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let ([a, _, c, _], owner) = alice_and_her_owner(&chain);
    let (alices, carols) = (account!("alice+2"), account!("carol+2"));
    ok(push(&chain, vec![as_owner(freeze(ALICE))], &[&owner]));

    let no = frozen(ALICE);
    refused(push(&chain, vec![makes(alices, ALICE)], &[&a]), &no);
    refused(
        push(&chain, vec![as_owner(makes(alices, ALICE))], &[&owner]),
        &no,
    );
    assert!(!exists(&chain, alices));

    ok(push(&chain, vec![makes(carols, CAROL)], &[&c]));
    assert!(exists(&chain, carols));
    Ok(())
}

#[psibase::test_case(packages("MultiAuth", "TestDefiner", "AuthSig", "AuthDelegate", "Nft"))]
fn a_sub_account_made_after_the_freeze_by_an_earlier_approval_is_frozen_from_the_start(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let ([a, b, c, d], owner) = alice_and_her_owner(&chain);
    let (alices, carols) = (account!("alice+2"), account!("carol+2"));
    let code = the_test_services_code(&chain);
    let approved_and_then_made = |sub: AccountNumber, freezes: bool| {
        let primary = sub.base();
        let mut actions = vec![
            accounts::Wrapper::pack_from(primary).preapproveAcc(sub),
            consents(primary, sub, &code),
        ];
        if freezes {
            actions.push(as_owner(freeze(ALICE)));
        }
        actions.push(makes(sub, BOB));
        actions
    };
    let and_then = |mut actions: Vec<Action>, then: Vec<Action>| {
        actions.extend(then);
        actions
    };

    ok(push(
        &chain,
        and_then(
            approved_and_then_made(carols, false),
            vec![mint(carols, 1141), sets(DAVE, carols, &code)],
        ),
        &[&c, &b, &d],
    ));
    assert_eq!(issuer_of(&chain, 1141), Some(carols));
    assert!(chain.code_hash_of(carols).is_some());

    refused(
        push(
            &chain,
            and_then(
                approved_and_then_made(alices, true),
                vec![mint(alices, 1142)],
            ),
            &[&a, &owner, &b],
        ),
        &sends_nothing(alices),
    );
    refused(
        push(
            &chain,
            and_then(
                approved_and_then_made(alices, true),
                vec![sets(DAVE, alices, &code)],
            ),
            &[&a, &owner, &b, &d],
        ),
        &takes_no_code(alices),
    );
    assert!(!is_frozen(&chain, ALICE));
    assert!(!exists(&chain, alices));

    ok(push(
        &chain,
        approved_and_then_made(alices, true),
        &[&a, &owner, &b],
    ));
    assert!(is_frozen(&chain, ALICE));
    assert!(exists(&chain, alices));
    assert_eq!(decider_of(&chain, alices), accounts::SERVICE);
    refused(
        push(&chain, vec![mint(alices, 1143)], &[]),
        &sends_nothing(alices),
    );
    assert_eq!(chain.code_hash_of(alices), None);
    assert_eq!(issuer_of(&chain, 1143), None);
    Ok(())
}

#[psibase::test_case(packages("MultiAuth", "TestDefiner", "AuthSig", "AuthDelegate", "Nft"))]
fn a_consent_given_ahead_of_the_freeze_gives_a_sub_account_no_code_after_it(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let ([_, b, c, _], owner, [alices, _]) = alice_and_carol_each_with_a_sub_account(&chain);
    let code = the_test_services_code(&chain);
    let stored = code_row_of(&chain, DEFINER).expect("the test service runs code");
    let consent_and_code = |sub: AccountNumber, of_stored_code: bool| {
        let primary = sub.base();
        if !of_stored_code {
            return (consents(primary, sub, &code), sets(BOB, sub, &code));
        }
        let (hash, version) = (stored.codeHash.clone(), stored.vmVersion);
        (
            setcode::Wrapper::pack_from(primary).authCode(sub, hash.clone(), 0, version),
            setcode::Wrapper::pack_from(BOB).setCodeByHash(sub, hash, 0, version),
        )
    };

    let [carols_second, carols_third] = [account!("carol+2"), account!("carol+3")];
    for sub in [carols_second, carols_third] {
        ok(push(&chain, vec![makes(sub, CAROL)], &[&c]));
    }
    let with_no_freeze = [
        (CAROLS, false),
        (carols_second, true),
        (CAROLS_UNMADE, false),
        (account!("carol+8"), true),
    ];
    for (sub, of_stored_code) in with_no_freeze {
        let (consent, code_by_bob) = consent_and_code(sub, of_stored_code);
        ok(push(&chain, vec![consent, code_by_bob], &[&c, &b]));
        assert!(chain.code_hash_of(sub).is_some(), "{sub}");
    }
    refused(
        push(
            &chain,
            vec![
                consents(carols_third, carols_third, &code),
                sets(BOB, carols_third, &code),
            ],
            &[&b],
        ),
        CONSENT_BY_A_PRIMARY,
    );
    assert_eq!(chain.code_hash_of(carols_third), None);
    let rows_before = (row_of(&chain, ALICE), row_of(&chain, ALICES));
    told(&chain);

    let with_the_freeze_between = [
        (ALICES, false),
        (ALICES, true),
        (ALICES_UNMADE, false),
        (ALICES_UNMADE, true),
    ];
    for (sub, of_stored_code) in with_the_freeze_between {
        let (consent, code_by_bob) = consent_and_code(sub, of_stored_code);
        refused(
            push(
                &chain,
                vec![as_owner(consent), as_owner(freeze(ALICE)), code_by_bob],
                &[&owner, &b],
            ),
            &takes_no_code(sub),
        );
        assert!(!is_frozen(&chain, ALICE), "{sub}");
        assert_eq!(chain.code_hash_of(sub), None, "{sub}");
    }
    assert_eq!((row_of(&chain, ALICE), row_of(&chain, ALICES)), rows_before);
    assert!(!exists(&chain, ALICES_UNMADE));
    assert_eq!(told(&chain), (vec![], vec![]));

    ok(push(&chain, vec![as_owner(freeze(ALICE))], &[&owner]));
    refused(
        push(&chain, vec![sets(BOB, ALICES, &code)], &[&b]),
        NOT_ITS_PRIMARY,
    );
    refused(
        push(&chain, vec![sets(ALICES, ALICES, &code)], &[&alices]),
        &sends_nothing(ALICES),
    );
    assert_eq!(chain.code_hash_of(ALICES), None);
    Ok(())
}

#[psibase::test_case(packages("MultiAuth", "TestDefiner", "AuthSig", "AuthDelegate", "Nft"))]
fn the_accounts_service_itself_runs_an_action_as_a_sub_account_of_a_frozen_account(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let (_, owner, [alices, _]) = alice_and_carol_each_with_a_sub_account(&chain);
    let code = the_test_services_code(&chain);
    ok(push(&chain, vec![as_owner(freeze(ALICE))], &[&owner]));
    refused(
        push(&chain, vec![mint(ALICES, 1181)], &[&alices]),
        &sends_nothing(ALICES),
    );
    let runs =
        |action: Action| transact::Wrapper::pack_from(accounts::SERVICE).runAs(action, vec![]);

    ok(push(&chain, vec![runs(mint(ALICES, 1181))], &[]));
    assert_eq!(issuer_of(&chain, 1181), Some(ALICES));
    assert!(is_frozen(&chain, ALICES));

    refused(
        push(&chain, vec![runs(sets(ALICES, ALICES, &code))], &[]),
        NOT_ITS_PRIMARY,
    );
    refused(
        push(&chain, vec![runs(sets(ALICE, ALICES, &code))], &[]),
        &takes_no_code(ALICES),
    );
    assert_eq!(chain.code_hash_of(ALICES), None);
    Ok(())
}

#[psibase::test_case(packages("MultiAuth", "TestDefiner", "AuthSig", "AuthDelegate", "Nft"))]
fn an_account_is_not_frozen_while_a_sub_account_runs_code(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let ([a, _, c, _], owner, _) = alice_and_carol_each_with_a_sub_account(&chain);
    let code = the_test_services_code(&chain);
    let before = row_of(&chain, ALICE);
    told(&chain);
    let the_freeze_is_refused_for = |sub: AccountNumber| {
        refused(
            push(&chain, vec![as_owner(freeze(ALICE))], &[&owner]),
            &a_sub_account_runs_code(sub),
        );
        assert!(!is_frozen(&chain, ALICE), "{sub}");
        assert_eq!(row_of(&chain, ALICE), before, "{sub}");
    };

    ok(push(
        &chain,
        vec![
            consents(ALICE, ALICES_UNMADE, &code),
            sets(CAROL, ALICES_UNMADE, &code),
        ],
        &[&a, &c],
    ));
    assert!(!exists(&chain, ALICES_UNMADE));
    the_freeze_is_refused_for(ALICES_UNMADE);

    given_code(&chain, ALICES, &a);
    the_freeze_is_refused_for(ALICES);
    assert_eq!(told(&chain), (vec![], vec![]));
    for (sub, id) in [(ALICES, 1151), (ALICES_UNMADE, 1152)] {
        ok(push(&chain, vec![by_its_code(sub, mint(sub, id))], &[]));
        assert_eq!(issuer_of(&chain, id), Some(sub));
    }
    Ok(())
}

#[psibase::test_case(packages("MultiAuth", "TestDefiner", "AuthSig", "AuthDelegate", "Nft"))]
fn the_owner_removes_the_code_of_each_sub_account_and_freezes_in_one_transaction(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let ([a, _, c, _], owner, _) = alice_and_carol_each_with_a_sub_account(&chain);
    let code = the_test_services_code(&chain);
    given_code(&chain, CAROLS, &c);
    given_code(&chain, ALICES, &a);
    ok(push(
        &chain,
        vec![
            consents(ALICE, ALICES_UNMADE, &code),
            sets(CAROL, ALICES_UNMADE, &code),
        ],
        &[&a, &c],
    ));
    let whole = || {
        vec![
            removes_the_code_of(ALICES),
            removes_the_code_of(ALICES_UNMADE),
            as_owner(freeze(ALICE)),
        ]
    };
    let without = |left_out: usize| {
        let mut actions = whole();
        actions.remove(left_out);
        actions
    };
    let (removal_of_the_made, removal_of_the_unmade) = (0, 1);

    refused(
        push(&chain, without(removal_of_the_made), &[&owner]),
        &a_sub_account_runs_code(ALICES),
    );
    refused(
        push(&chain, without(removal_of_the_unmade), &[&owner]),
        &a_sub_account_runs_code(ALICES_UNMADE),
    );
    refused(
        push(
            &chain,
            vec![as_owner(by_its_primary(removes_its_own_code(ALICES)))],
            &[&owner],
        ),
        NOT_ITS_PRIMARY,
    );
    assert!(!is_frozen(&chain, ALICE));
    assert!(!exists(&chain, ALICES_UNMADE));
    for sub in [ALICES, ALICES_UNMADE] {
        assert!(chain.code_hash_of(sub).is_some(), "{sub}");
    }

    ok(push(&chain, whole(), &[&owner]));
    assert!(is_frozen(&chain, ALICE));
    assert!(!exists(&chain, ALICES_UNMADE));
    for sub in [ALICES, ALICES_UNMADE] {
        assert_eq!(chain.code_hash_of(sub), None, "{sub}");
        let called = push(&chain, vec![by_its_code(sub, mint(sub, 1161))], &[]);
        assert!(called.error.is_some(), "{sub}");
        assert_eq!(issuer_of(&chain, 1161), None, "{sub}");
    }
    assert!(chain.code_hash_of(CAROLS).is_some());
    ok(push(
        &chain,
        vec![by_its_code(CAROLS, mint(CAROLS, 1162))],
        &[],
    ));
    Ok(())
}

#[psibase::test_case(packages("MultiAuth", "TestDefiner", "AuthSig", "AuthDelegate", "Nft"))]
fn a_code_row_that_names_no_code_does_not_stop_the_freeze(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let ([a, _, c, _], owner) = alice_and_her_owner(&chain);
    let code = the_test_services_code(&chain);
    let (with_flags_alone, with_code) = (account!("alice+3"), account!("alice+255"));
    ok(push(
        &chain,
        vec![setcode::Wrapper::pack_from(setcode::SERVICE)
            .setFlags(with_flags_alone, CodeRow::ALLOW_SUBJECTIVE_MODE)],
        &[],
    ));
    assert!(code_row_of(&chain, with_flags_alone).is_some());
    assert_eq!(chain.code_hash_of(with_flags_alone), None);
    ok(push(
        &chain,
        vec![
            consents(ALICE, with_code, &code),
            sets(CAROL, with_code, &code),
        ],
        &[&a, &c],
    ));

    refused(
        push(&chain, vec![as_owner(freeze(ALICE))], &[&owner]),
        &a_sub_account_runs_code(with_code),
    );
    assert!(!is_frozen(&chain, ALICE));

    ok(push(
        &chain,
        vec![removes_the_code_of(with_code), as_owner(freeze(ALICE))],
        &[&owner],
    ));
    assert!(is_frozen(&chain, ALICE));
    assert!(code_row_of(&chain, with_flags_alone).is_some());
    Ok(())
}

#[psibase::test_case(packages("MultiAuth", "TestDefiner", "AuthSig", "AuthDelegate", "Nft"))]
fn the_owner_removes_all_code_and_freezes_in_two_actions(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let ([a, _, c, _], owner, _) = alice_and_carol_each_with_a_sub_account(&chain);
    let code = the_test_services_code(&chain);
    let (with_flags_alone, the_last) = (account!("alice+3"), account!("alice+255"));
    given_code(&chain, ALICE, &a);
    given_code(&chain, ALICES, &a);
    given_code(&chain, CAROLS, &c);
    for never_made in [ALICES_UNMADE, the_last] {
        ok(push(
            &chain,
            vec![
                consents(ALICE, never_made, &code),
                sets(ALICE, never_made, &code),
            ],
            &[&a],
        ));
    }
    ok(push(
        &chain,
        vec![setcode::Wrapper::pack_from(setcode::SERVICE)
            .setFlags(with_flags_alone, CodeRow::ALLOW_SUBJECTIVE_MODE)],
        &[],
    ));
    let running = code_row_of(&chain, ALICE).expect("alice runs code");
    let flags_alone = code_row_of(&chain, with_flags_alone);
    assert!(flags_alone.is_some());
    assert_eq!(holders_of(&chain, &running), 5);
    let (alice, alices_sub, carols_sub) = (
        row_of(&chain, ALICE),
        row_of(&chain, ALICES),
        row_of(&chain, CAROLS),
    );

    ok(push(&chain, the_owners_two_actions(ALICE), &[&owner]));
    assert!(is_frozen(&chain, ALICE));
    assert!(nothing_runs_code_under(&chain, ALICE));
    assert_eq!(code_row_of(&chain, with_flags_alone), flags_alone);
    assert!(!exists(&chain, ALICES_UNMADE));
    assert!(!exists(&chain, the_last));
    assert_eq!(
        row_of(&chain, ALICE),
        (alice.0, alice.1 + 1, alice.2 | OWNER_FROZEN)
    );
    assert_eq!(
        row_of(&chain, ALICES),
        (alices_sub.0, alices_sub.1 + 1, alices_sub.2)
    );
    for (name, id) in [(ALICE, 1191), (ALICES, 1192), (the_last, 1193)] {
        let called = push(&chain, vec![by_its_code(name, mint(name, id))], &[]);
        assert!(called.error.is_some(), "{name}");
        assert_eq!(issuer_of(&chain, id), None, "{name}");
    }

    assert_eq!(holders_of(&chain, &running), 1);
    assert!(is_stored(&chain, &running));
    assert_eq!(row_of(&chain, CAROLS), carols_sub);
    ok(push(
        &chain,
        vec![by_its_code(CAROLS, mint(CAROLS, 1194))],
        &[],
    ));
    assert_eq!(issuer_of(&chain, 1194), Some(CAROLS));
    Ok(())
}

#[psibase::test_case(packages("MultiAuth", "TestDefiner", "AuthSig", "AuthDelegate", "Nft"))]
fn the_owners_two_actions_land_where_nothing_runs_code(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let (_, owner, _) = alice_and_carol_each_with_a_sub_account(&chain);
    assert!(nothing_runs_code_under(&chain, ALICE));
    let (alice, alices_sub) = (row_of(&chain, ALICE), row_of(&chain, ALICES));

    ok(push(&chain, the_owners_two_actions(ALICE), &[&owner]));
    assert!(is_frozen(&chain, ALICE));
    assert_eq!(
        row_of(&chain, ALICE),
        (alice.0, alice.1, alice.2 | OWNER_FROZEN)
    );
    assert_eq!(row_of(&chain, ALICES), alices_sub);
    Ok(())
}

#[psibase::test_case(packages(
    "MultiAuth",
    "TestDefiner",
    "AuthSig",
    "AuthDelegate",
    "Nft",
    "Merkle"
))]
fn the_owners_two_actions_land_with_code_under_every_name(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let ([a, _, _, _], owner) = alice_and_her_owner(&chain);
    let stored = code_row_of(&chain, DEFINER).expect("the test service runs code");
    let (hash, version) = (stored.codeHash, stored.vmVersion);
    let holders_before = holders_of(&chain, &stored);
    let names: Vec<AccountNumber> = names_under(ALICE).collect();
    for some in names[1..].chunks(64) {
        ok(push(
            &chain,
            some.iter().map(|sub| makes(*sub, ALICE)).collect(),
            &[&a],
        ));
    }
    assert!(exists(&chain, names[255]));
    for some in names.chunks(64) {
        let as_alice = || setcode::Wrapper::pack_from(ALICE);
        let consent_and_code = |name: &AccountNumber| {
            [
                as_alice().authCode(*name, hash, 0, version),
                as_alice().setCodeByHash(*name, hash, 0, version),
            ]
        };
        ok(push(
            &chain,
            some.iter().flat_map(consent_and_code).collect(),
            &[&a],
        ));
    }
    assert_eq!(holders_of(&chain, &stored), holders_before + 256);

    chain.cut_runs(true);
    let under_the_run_limit = push(&chain, the_owners_two_actions(ALICE), &[&owner]);
    chain.cut_runs(false);
    let by_setcode = vec![setcode::SERVICE; 256];
    let proven = called(&under_the_run_limit, account!("merkle"), "emit");
    let told_to_accounts = called(&under_the_run_limit, accounts::SERVICE, "codeChanged");
    ok(under_the_run_limit);
    assert_eq!(proven, by_setcode);
    assert_eq!(told_to_accounts, by_setcode);
    assert!(is_frozen(&chain, ALICE));
    assert!(nothing_runs_code_under(&chain, ALICE));
    assert_eq!(holders_of(&chain, &stored), holders_before);
    assert!(chain.code_hash_of(DEFINER).is_some());
    Ok(())
}

#[psibase::test_case(packages(
    "MultiAuth",
    "TestDefiner",
    "AuthSig",
    "AuthDelegate",
    "Nft",
    "Merkle"
))]
fn the_owners_two_actions_land_with_the_leave_and_code_of_its_own_under_every_name(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let ([a, _, _, _], owner) = alice_and_her_owner(&chain);
    let module = module_of(&chain, DEFINER);
    let names: Vec<AccountNumber> = names_under(ALICE).collect();
    let as_alice = || accounts::Wrapper::pack_from(ALICE);
    for some in names[1..].chunks(64) {
        let under_the_test_service =
            |sub: &AccountNumber| as_alice().newAccount(*sub, DEFINER, NewAccountMode::RequireNew);
        ok(push(
            &chain,
            some.iter().map(under_the_test_service).collect(),
            &[&a],
        ));
    }
    let mut of_its_own = Vec::new();
    for name in &names {
        let code = code_with_a_mark(&module, name.subaccount().0);
        let mut gives_code = vec![sets(ALICE, *name, &code)];
        if name.is_subaccount() {
            gives_code.insert(0, consents(ALICE, *name, &code));
        }
        ok(push(&chain, gives_code, &[&a]));
        let row = code_row_of(&chain, *name).expect("the name runs code");
        assert_eq!(holders_of(&chain, &row), 1, "{name}");
        of_its_own.push(row);
    }
    for some in names[1..].chunks(64) {
        let gives_the_leave = |sub: &AccountNumber| {
            let (auth_service, sequence, _) = row_of(&chain, *sub);
            as_alice().setActAs(*sub, true, auth_service, sequence)
        };
        ok(push(
            &chain,
            some.iter().map(gives_the_leave).collect(),
            &[&a],
        ));
    }
    let acts_as_alice = |sub: &AccountNumber| row_of(&chain, *sub).2 & ACTS_AS_PRIMARY != 0;
    assert!(names[1..].iter().all(acts_as_alice));
    let next = key(5);
    asked_for(&chain, ALICE, &owner, &next, true);
    assert_eq!(requests_of(&chain, ALICE).len(), 1);

    chain.cut_runs(true);
    let with_all_of_it = push(&chain, the_owners_two_actions(ALICE), &[&owner]);
    chain.cut_runs(false);
    let by_setcode = vec![setcode::SERVICE; 256];
    let proven = called(&with_all_of_it, account!("merkle"), "emit");
    let told_to_accounts = called(&with_all_of_it, accounts::SERVICE, "codeChanged");
    ok(with_all_of_it);
    assert_eq!(proven, by_setcode);
    assert_eq!(told_to_accounts, by_setcode);
    assert!(is_frozen(&chain, ALICE));
    assert!(nothing_runs_code_under(&chain, ALICE));
    assert!(!names[1..].iter().any(acts_as_alice));
    assert!(!of_its_own.iter().any(|code| is_stored(&chain, code)));
    assert_eq!(requests_of(&chain, ALICE), vec![]);
    assert!(chain.code_hash_of(DEFINER).is_some());
    Ok(())
}

#[psibase::test_case(packages("MultiAuth", "TestDefiner", "AuthSig", "AuthDelegate", "Nft"))]
fn code_given_to_one_more_sub_account_does_not_stop_the_owners_two_actions(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let ([a, _, _, _], owner, _) = alice_and_carol_each_with_a_sub_account(&chain);
    let code = the_test_services_code(&chain);
    given_code(&chain, ALICES, &a);
    let gives_one_more_code = |sub: AccountNumber| {
        ok(push(
            &chain,
            vec![consents(ALICE, sub, &code), sets(ALICE, sub, &code)],
            &[&a],
        ));
        assert!(chain.code_hash_of(sub).is_some(), "{sub}");
    };
    let by_what_the_owner_saw = vec![removes_the_code_of(ALICES), as_owner(freeze(ALICE))];
    let whatever_is_there = the_owners_two_actions(ALICE);

    gives_one_more_code(ALICES_UNMADE);
    refused(
        push(&chain, by_what_the_owner_saw, &[&owner]),
        &a_sub_account_runs_code(ALICES_UNMADE),
    );
    assert!(!is_frozen(&chain, ALICE));
    assert!(chain.code_hash_of(ALICES).is_some());

    gives_one_more_code(account!("alice+9"));
    ok(push(&chain, whatever_is_there, &[&owner]));
    assert!(is_frozen(&chain, ALICE));
    assert!(nothing_runs_code_under(&chain, ALICE));
    Ok(())
}

#[psibase::test_case(packages("MultiAuth", "TestDefiner", "AuthSig", "AuthDelegate", "Nft"))]
fn a_sub_account_does_not_remove_all_code(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let ([a, _, _, _], _, [alices, _]) = alice_and_carol_each_with_a_sub_account(&chain);
    let not_a_primary = "removeAllCode is sent by a primary account";
    given_code(&chain, ALICE, &a);
    given_code(&chain, ALICES, &a);

    refused(
        push(&chain, vec![removes_all_code(ALICES)], &[&alices]),
        not_a_primary,
    );
    refused(
        push(
            &chain,
            vec![by_its_primary(removes_all_code(ALICES))],
            &[&a],
        ),
        not_a_primary,
    );
    refused(
        push(&chain, vec![removes_its_own_code(ALICES)], &[&alices]),
        NOT_ITS_PRIMARY,
    );
    for name in [ALICE, ALICES] {
        assert!(chain.code_hash_of(name).is_some(), "{name}");
    }

    ok(push(
        &chain,
        vec![psibase::remove_code_action(ALICES)],
        &[&a],
    ));
    assert_eq!(chain.code_hash_of(ALICES), None);
    assert!(chain.code_hash_of(ALICE).is_some());
    Ok(())
}

#[psibase::test_case(packages("MultiAuth", "TestDefiner", "AuthSig", "AuthDelegate", "Nft"))]
fn removing_all_code_leaves_every_other_account_its_code(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let ([a, b, c, _], _, _) = alice_and_carol_each_with_a_sub_account(&chain);
    for (account, manager) in [(ALICE, &a), (ALICES, &a), (CAROL, &c), (CAROLS, &c)] {
        given_code(&chain, account, manager);
    }
    let running = code_row_of(&chain, ALICE).expect("alice runs code");
    assert_eq!(holders_of(&chain, &running), 4);

    ok(push(&chain, vec![removes_all_code(BOB)], &[&b]));
    assert_eq!(holders_of(&chain, &running), 4);

    ok(push(&chain, vec![removes_all_code(CAROL)], &[&c]));
    assert!(nothing_runs_code_under(&chain, CAROL));
    assert_eq!(holders_of(&chain, &running), 2);
    for (name, id) in [(ALICE, 1195), (ALICES, 1196)] {
        assert_eq!(chain.code_hash_of(name), Some(running.codeHash), "{name}");
        ok(push(&chain, vec![by_its_code(name, mint(name, id))], &[]));
        assert_eq!(issuer_of(&chain, id), Some(name), "{name}");
    }

    ok(push(&chain, vec![removes_all_code(ALICE)], &[&a]));
    assert!(nothing_runs_code_under(&chain, ALICE));
    assert!(!is_stored(&chain, &running));
    Ok(())
}

#[psibase::test_case(packages("MultiAuth", "TestDefiner", "AuthSig", "AuthDelegate", "Nft"))]
fn the_administrations_hold_does_not_reach_a_sub_account(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let ([_, _, c, _], _, [_, carols]) = alice_and_carol_each_with_a_sub_account(&chain);
    hold(&chain, CAROL, true);
    refused(
        push(&chain, vec![mint(CAROL, 1171)], &[&c]),
        "carol is held",
    );

    ok(push(&chain, vec![mint(CAROLS, 1172)], &[&carols]));
    assert_eq!(decider_of(&chain, CAROLS), auth_sig::SERVICE);
    assert!(!is_frozen(&chain, CAROLS));

    let code = the_test_services_code(&chain);
    refused(
        push(&chain, vec![sets(CAROLS, CAROLS, &code)], &[&carols]),
        NOT_ITS_PRIMARY,
    );
    refused(
        push(&chain, vec![sets(CAROL, CAROLS, &code)], &[&c]),
        "carol is held",
    );
    assert_eq!(chain.code_hash_of(CAROLS), None);
    hold(&chain, CAROL, false);
    given_code(&chain, CAROLS, &c);
    Ok(())
}

#[psibase::test_case(packages("MultiAuth", "TestDefiner", "AuthSig", "AuthDelegate", "Nft"))]
fn an_account_whose_number_is_near_is_none_of_the_256_names(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let (first, near) = (account!("street-no-1"), account!("street-no-2"));
    assert_eq!(
        (first.value, near.value),
        (0x2783_e7f1_4d5f_1d00, 0x2783_e7f1_4d5f_2900),
        "{near} lies above the 256 names of {first} and among the 65536 numbers that a bound one byte too wide would take; no spelled name has the number 0x100 above another's (the name coder leaves that number to the name below it; of 11217 names searched the nearest two are 0x300 apart)"
    );
    let (the_last, owner) = (first.with_subaccount(Subaccount(255)), owner_key());
    let code = the_test_services_code(&chain);
    for account in [first, near, ASKER] {
        open_account(&chain, account);
    }
    open_account_takes_owner(&chain, first, &owner);
    ok(push(
        &chain,
        vec![
            sets(near, near, &code),
            consents(first, the_last, &code),
            sets(first, the_last, &code),
        ],
        &[],
    ));
    let near_runs = code_row_of(&chain, near);
    assert!(near_runs.is_some());
    refused(
        push(&chain, vec![as_owner(freeze(first))], &[&owner]),
        &a_sub_account_runs_code(the_last),
    );

    ok(push(
        &chain,
        vec![as_owner(removes_all_code(first))],
        &[&owner],
    ));
    assert!(nothing_runs_code_under(&chain, first));
    assert_eq!(code_row_of(&chain, near), near_runs);

    ok(push(&chain, vec![as_owner(freeze(first))], &[&owner]));
    assert!(is_frozen(&chain, first));
    assert!(!is_frozen(&chain, near));
    assert_eq!(code_row_of(&chain, near), near_runs);
    ok(push(&chain, vec![by_its_code(near, mint(near, 1211))], &[]));
    assert_eq!(issuer_of(&chain, 1211), Some(near));
    Ok(())
}

#[psibase::test_case(packages("MultiAuth", "TestDefiner", "AuthSig", "AuthDelegate", "Nft"))]
fn a_held_sub_account_of_a_frozen_account_is_refused_as_held(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let (_, owner, [alices, _]) = alice_and_carol_each_with_a_sub_account(&chain);
    let (as_frozen, as_held) = (sends_nothing(ALICES), format!("{ALICES} is held"));
    let sends = || push(&chain, vec![mint(ALICES, 1221)], &[&alices]);
    ok(push(&chain, vec![as_owner(freeze(ALICE))], &[&owner]));
    refused(sends(), &as_frozen);

    hold(&chain, ALICES, true);
    refused(sends(), &as_held);
    assert!(is_frozen(&chain, ALICES));

    hold(&chain, ALICES, false);
    refused(sends(), &as_frozen);
    assert_eq!(issuer_of(&chain, 1221), None);
    Ok(())
}

#[psibase::test_case(packages("MultiAuth", "TestDefiner", "AuthSig", "AuthDelegate", "Nft"))]
fn the_freeze_and_the_removal_reach_the_sub_accounts_of_a_long_name(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let spelled: AccountName = "a-name-of-many-letters".parse().unwrap();
    let long = spelled.number();
    assert_eq!(long.value, 0xfc11_79c3_214c_f400);
    assert!(long.is_hashed());
    let (made, unmade) = (
        long.with_subaccount(Subaccount(1)),
        long.with_subaccount(Subaccount(255)),
    );
    let owner = owner_key();
    let code = the_test_services_code(&chain);
    chain.new_account(spelled).unwrap();
    open_account(&chain, ASKER);
    open_account_takes_owner(&chain, long, &owner);
    ok(push(&chain, vec![makes(made, long)], &[]));
    ok(push(&chain, vec![mint(made, 1231)], &[]));
    ok(push(
        &chain,
        vec![
            sets(long, made, &code),
            consents(long, unmade, &code),
            sets(long, unmade, &code),
        ],
        &[],
    ));
    refused(
        push(&chain, vec![as_owner(freeze(long))], &[&owner]),
        &a_sub_account_runs_code(made),
    );

    ok(push(&chain, the_owners_two_actions(long), &[&owner]));
    assert!(is_frozen(&chain, long));
    assert!(is_frozen(&chain, made));
    assert!(nothing_runs_code_under(&chain, long));
    refused(
        push(&chain, vec![mint(made, 1232)], &[]),
        &sends_nothing(made),
    );
    assert_eq!(issuer_of(&chain, 1232), None);
    Ok(())
}

#[psibase::test_case(packages("MultiAuth", "TestDefiner", "AuthSig", "AuthDelegate", "Nft"))]
fn removing_all_code_leaves_a_flagged_row_as_set_code_with_no_code_leaves_it(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let ([a, _, _, _], _, _) = alice_and_carol_each_with_a_sub_account(&chain);
    let code = the_test_services_code(&chain);
    let as_setcode = || setcode::Wrapper::pack_from(setcode::SERVICE);
    ok(push(
        &chain,
        vec![
            as_setcode().setFlags(ALICES, CodeRow::ALLOW_SUBJECTIVE_MODE),
            as_setcode().setDefaultVmVersion(VM_VERSION_TAIL_CALLS),
        ],
        &[],
    ));
    let row = || chain.kv_get_bytes(DbId::Native, &psio::to_key(&code_key(ALICES)));
    let row_with_code = || {
        ok(push(
            &chain,
            vec![setcode::Wrapper::pack_from(ALICE).setCode(
                ALICES,
                0,
                VM_VERSION_PERFORMANCE,
                code.size,
                code.bytes.clone().into(),
            )],
            &[&a],
        ));
        row()
    };

    let with_code = row_with_code();
    ok(push(
        &chain,
        vec![psibase::remove_code_action(ALICES)],
        &[&a],
    ));
    let as_set_code_leaves_it = row();
    assert!(as_set_code_leaves_it.is_some());
    assert_ne!(as_set_code_leaves_it, with_code);

    assert_eq!(row_with_code(), with_code);
    ok(push(&chain, vec![removes_all_code(ALICE)], &[&a]));
    assert_eq!(row(), as_set_code_leaves_it);
    Ok(())
}

#[psibase::test_case(packages("MultiAuth", "TestDefiner", "AuthSig", "AuthDelegate", "Nft"))]
fn a_sub_account_of_a_frozen_account_signs_in_and_is_no_admin_of_the_node(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let ([a, _, c, _], owner, [alices, carols]) = alice_and_carol_each_with_a_sub_account(&chain);
    chain.unlock_vault();
    for (primary, its_key, sub) in [(ALICE, &a, ALICES), (CAROL, &c, CAROLS)] {
        assert_eq!(appoints(&chain, primary, true, None), 200);
        let of_the_primary = signs_in(&chain, primary, &[its_key]).unwrap();
        assert_eq!(appoints(&chain, sub, true, Some(&of_the_primary)), 200);
    }
    let appoints_dave_and_reads_counts = |token: &str| {
        let appointed = appoints(&chain, DAVE, true, Some(token));
        let listed = admins(&chain).contains(&DAVE.to_string());
        assert_eq!(appoints(&chain, DAVE, false, None), 200);
        (appointed, listed, reads_the_nodes_counts(&chain, token))
    };
    const AS_AN_ADMIN: (u16, bool, u16) = (200, true, 200);
    const AS_NO_ADMIN: (u16, bool, u16) = (403, false, 403);
    let of_alices = signs_in(&chain, ALICES, &[&alices]).unwrap();
    let of_carols = signs_in(&chain, CAROLS, &[&carols]).unwrap();
    assert_eq!(appoints_dave_and_reads_counts(&of_alices), AS_AN_ADMIN);
    assert_eq!(appoints_dave_and_reads_counts(&of_carols), AS_AN_ADMIN);

    ok(push(&chain, vec![as_owner(freeze(ALICE))], &[&owner]));
    assert!(is_frozen(&chain, ALICES));
    assert!(admins(&chain).contains(&ALICES.to_string()));

    let of_alices_after = signs_in(&chain, ALICES, &[&alices]).unwrap();
    for token in [&of_alices, &of_alices_after] {
        assert_eq!(appoints_dave_and_reads_counts(token), AS_NO_ADMIN);
        assert_eq!(
            account_of(&chain, token),
            format!(r#"{{"account":"{ALICES}"}}"#)
        );
    }
    let of_carols_after = signs_in(&chain, CAROLS, &[&carols]).unwrap();
    for token in [&of_carols, &of_carols_after] {
        assert_eq!(appoints_dave_and_reads_counts(token), AS_AN_ADMIN);
    }
    Ok(())
}
