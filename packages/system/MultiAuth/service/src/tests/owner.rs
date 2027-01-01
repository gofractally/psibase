//! An account's owner and the owner's entry on a tester chain:
//! `accounts::newOwned`, `claimOwner`, `ownerOf` and `ownerAuth`, and
//! `transact::asOwner` and `callFrame`. They are tested here because this
//! suite has what they need: keys that sign, accounts under several auth
//! services, and a test service that can be called and can call. Each test
//! names the fault of the implementation it is there to catch.
//!
//! An account's MANAGER, in these tests' words, is its auth service with
//! the keys it holds for the account: who decides day by day. Its OWNER is
//! the key the accounts service keeps for it.

use super::*;
use psibase::services::accounts::{
    NewAccountMode, Owner, Ownership, Request, OWNER_CLAIMED, OWNER_CREATED,
};
use psibase::services::setcode;
use psibase::services::transact::{CallFrame, ServiceMethod};
use t_definer::Relayed;

/// A second account that runs the test service's code.
pub(super) const RELAY: AccountNumber = account!("t-relay");

const NOBODY: Ownership = Ownership {
    owner: None,
    ownerSequence: 0,
};

/// What a key that did not sign is refused with as an owner.
const NOT_SIGNED: &str = "the owner's key is not among the claims of the transaction";
/// What the owner's entry is refused with anywhere but in a transaction's
/// own list of actions.
const NOT_CALLED: &str = "asOwner is an action of a transaction itself";

/// What a key is refused with as an owner where its claim names other
/// code than a checker of its type holds now.
pub(super) const NOT_A_CHECKER: &str =
    "the owner's key must name the code a verifier allowed for its type holds now";

/// The owner's key of these tests: no account's manager has it.
pub(super) fn owner_key() -> SigningKey {
    key(9)
}

pub(super) fn owner_of(chain: &Chain, account: AccountNumber) -> Ownership {
    accounts::Wrapper::push_from(chain, ASKER)
        .ownerOf(account)
        .get()
        .unwrap()
}

pub(super) fn owned_by(chain: &Chain, key: &SigningKey, sequence: u64) -> Ownership {
    Ownership {
        owner: Some(Owner::Key(claim(chain, key))),
        ownerSequence: sequence,
    }
}

/// What the owner's entry of `account` is refused with while the
/// transaction does not carry the owner's claim.
pub(super) fn no_claim(account: AccountNumber) -> String {
    format!("the transaction does not carry the claim of the owner's key of {account}")
}

/// `action` through the owner's entry of its sender.
pub(super) fn as_owner(action: Action) -> Action {
    transact::Wrapper::pack_from(action.sender).asOwner(action)
}

/// `account`, which has no owner, takes `key` as its owner: signed by its
/// manager's key and by `key`.
pub(super) fn take_owner(
    chain: &Chain,
    account: AccountNumber,
    manager: &SigningKey,
    key: &SigningKey,
) {
    ok(push(
        chain,
        vec![accounts::Wrapper::pack_from(account).claimOwner(claim(chain, key))],
        &[manager, key],
    ));
}

/// An account whose manager is `auth-sig` with two keys: `control` for a
/// change of who controls the account, `daily` for everything else.
/// (`auth-sig` calls them its owner key and its active key. Both are the
/// manager's: neither is the owner the accounts service keeps.)
fn two_keyed(chain: &Chain, name: AccountNumber, control: &SigningKey, daily: &SigningKey) {
    chain.new_account(name).unwrap();
    let spec = |key: &SigningKey| auth_sig::KeySpec::of(public(key).into());
    ok(push(
        chain,
        vec![
            auth_sig::Wrapper::pack_from(name).setKeys(spec(control), spec(daily)),
            accounts::Wrapper::pack_from(name).setAuthServ(auth_sig::SERVICE),
        ],
        &[],
    ));
}

pub(super) fn auth_service_of(chain: &Chain, account: AccountNumber) -> AccountNumber {
    accounts::Wrapper::push_from(chain, ASKER)
        .getAuthOf(account)
        .get()
        .unwrap()
}

/// What an auth service is asked about: an action by its name.
fn about(service: AccountNumber, method: &str) -> Option<ServiceMethod> {
    Some(ServiceMethod {
        service,
        method: MethodNumber::from(method),
    })
}

/// How many holders the `setcode` service counts for `code`: the accounts
/// that run it and the services that hold it.
pub(super) fn holders_of(chain: &Chain, code: &CodeRow) -> u32 {
    let mut key = psio::to_key(&(setcode::SERVICE, 0u16, 0u8));
    key.extend_from_slice(&psio::to_key(&(
        code.codeHash.clone(),
        code.vmType,
        code.vmVersion,
    )));
    let row = chain
        .kv_get_bytes(DbId::Service, &key)
        .expect("the code is counted");
    let (_, _, _, _, holders): (Checksum256, u8, u8, u32, u32) = psio::from_pssz(&row).unwrap();
    holders
}

/// What action `index` of a transaction returned, packed.
#[track_caller]
pub(super) fn returned(trace: &TransactionTrace, index: usize) -> Vec<u8> {
    assert_eq!(trace.error_text(), None);
    let root = trace.action_traces.last().expect("the transaction ran");
    let mut results: Vec<Vec<u8>> = psio::from_pssz(&root.raw_retval).unwrap();
    results.swap_remove(index)
}

/// What the action the owner's entry ran returned, where the entry is
/// action `index` of a transaction: the entry returns those bytes.
#[track_caller]
pub(super) fn returned_inside(trace: &TransactionTrace, index: usize) -> Vec<u8> {
    psio::from_pssz(&returned(trace, index)).unwrap()
}

pub(super) fn frame_in(bytes: &[u8]) -> CallFrame {
    psio::from_pssz(bytes).unwrap()
}

pub(super) fn relayed_in(bytes: &[u8]) -> (CallFrame, CallFrame) {
    let relayed: Relayed = psio::from_pssz(bytes).unwrap();
    (frame_in(&relayed.returned), relayed.after)
}

/// The module `service` runs.
pub(super) fn module_of(chain: &Chain, service: AccountNumber) -> Vec<u8> {
    let row = chain
        .kv_get::<CodeRow, _>(CodeRow::DB, &code_key(service))
        .unwrap()
        .expect("the service has code");
    chain
        .kv_get::<CodeByHashRow, _>(
            DbId::Native,
            &code_by_hash_key(&row.codeHash, row.vmType, row.vmVersion),
        )
        .unwrap()
        .expect("the code is stored")
        .module()
        .expect("the stored code inflates to its module")
}

/// An owner change as both events carry it: the account, its
/// `ownerSequence`, its owner and the cause.
type Change = (AccountNumber, u64, Option<Owner>, u8);

/// THE OWNER CHANGES THE ACCOUNTS SERVICE TOLD OF since the last call: the
/// ones it stored (the history event `ownerChanged`, which names no
/// reader), and the ones it sent, each with who it was sent to (the UI
/// event `OwnerChanged`, bit 4).
fn owner_changes(chain: &Chain) -> (Vec<Change>, Vec<(Change, Vec<u64>)>) {
    use accounts::psio_history_events::args::ownerChanged;
    chain.finish_block();
    let name = MethodNumber::from("ownerChanged").value.to_le_bytes();
    let (mut stored, mut sent) = (Vec::new(), Vec::new());
    for e in chain.take_events() {
        if e.service != accounts::SERVICE {
            continue;
        }
        let (audience, body) = event_wire::unpack(&e.event).expect("a packed event");
        let (_, bit, data) = event_wire::unpack_body(body).expect("an event body");
        let history = e.kind == event_wire::Kind::History as u32;
        let arguments = match (history, bit) {
            (true, _) if data.starts_with(&name) => &data[name.len()..],
            (false, 4) => data,
            _ => continue,
        };
        let event: ownerChanged = psio::from_pssz(arguments).expect("the event's arguments");
        let change = (event.account, event.ownerSequence, event.owner, event.cause);
        let event_wire::Audience::Accounts(readers) = audience else {
            panic!("an owner change sent to everybody")
        };
        if history {
            assert_eq!(readers, Vec::<u64>::new());
            stored.push(change);
        } else {
            sent.push((change, readers));
        }
    }
    (stored, sent)
}

/// One change, stored once and sent once to the account alone.
fn told_once(change: Change) -> (Vec<Change>, Vec<(Change, Vec<u64>)>) {
    let reader = vec![change.0.value];
    (vec![change.clone()], vec![(change, reader)])
}

// AN ACCOUNT THAT NEVER TOOK AN OWNER IS AS IT WAS: it has none, its
// manager's key sends as it and no other key does, and there is no
// owner's entry for it whoever signs. FAULT: an account with no owner
// answers one; or the owner's entry runs for it (by its manager's key, or
// unsigned), which would be a road around the manager for nobody.
#[psibase::test_case(packages("MultiAuth", "TestDefiner", "AuthSig", "AuthDelegate", "Nft"))]
fn an_account_with_no_owner_is_as_it_was(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let [a, ..] = four_keyed(&chain);
    assert_eq!(owner_of(&chain, ALICE), NOBODY);
    assert_eq!(owner_of(&chain, account!("nobody-here")), NOBODY);

    let no = no_authority(ALICE);
    refused(push(&chain, vec![mint(ALICE, 701)], &[]), &no);
    refused(push(&chain, vec![mint(ALICE, 701)], &[&owner_key()]), &no);
    assert_eq!(asked(&push(&chain, vec![mint(ALICE, 701)], &[&a])), 1);
    assert_eq!(issuer_of(&chain, 701), Some(ALICE));

    let no_owner = "alice has no owner";
    for keys in [vec![], vec![&a]] {
        refused(
            push(&chain, vec![as_owner(mint(ALICE, 702))], &keys),
            no_owner,
        );
    }
    assert_eq!(issuer_of(&chain, 702), None);

    // `guest`, whose auth service refuses everything, takes no owner.
    let guest = account!("guest");
    let take = accounts::Wrapper::pack_from(guest).claimOwner(claim(&chain, &owner_key()));
    refused(
        push(&chain, vec![take], &[&owner_key()]),
        &no_authority(guest),
    );
    refused(
        push(&chain, vec![as_owner(mint(guest, 703))], &[&owner_key()]),
        "guest has no owner",
    );
    assert_eq!(owner_changes(&chain), (vec![], vec![]));

    for name in [
        "newOwned",
        "claimOwner",
        "ownerOf",
        "ownerAuth",
        "ownerChanged",
        "changeOwner",
        "acceptOwner",
        "cancelRequest",
        "settle",
        "recoveryOf",
        "requestsOf",
        "requestMade",
        "requestAccepted",
        "requestEnded",
        "asOwner",
        "callFrame",
        "watchCheck",
        "seenInCheck",
        "frame",
        "frameOfCall",
        "sendInUserCheck",
        "relay",
    ] {
        assert_eq!(
            MethodNumber::from(name).to_string(),
            name.to_lowercase(),
            "the number of {name} spells another name"
        );
    }
    Ok(())
}

// AN ACCOUNT IS MADE WITH ITS OWNER (`newOwned`): by whoever may make the
// account, and only in a transaction the owner's key signed. It has the
// owner from its first moment (`ownerSequence` 1), the change is stored
// and sent once, and the owner acts as it. An account that exists is left
// as it is, its owner too. FAULT: a key becomes an owner without having
// signed; the owner is not written, or not told; `newOwned` lets a sender
// make an account `newAccount` refuses it; a second `newOwned` replaces
// the owner of an account that exists, or `matchExisting` answers "it is
// there as asked" for an account another key owns.
#[psibase::test_case(packages("MultiAuth", "TestDefiner", "AuthSig", "AuthDelegate", "Nft"))]
fn an_account_is_made_with_its_owner(chain: psibase::Chain) -> Result<(), psibase::Error> {
    four_keyed(&chain);
    open_account(&chain, ERIN);
    let (owner, other) = (owner_key(), key(5));
    let made = account!("carolina");
    let new_owned = |sender, name, mode, key: &SigningKey| {
        accounts::Wrapper::pack_from(sender).newOwned(
            name,
            auth_any::SERVICE,
            mode,
            claim(&chain, key),
        )
    };
    let exists = |name| {
        accounts::Wrapper::push_from(&chain, ASKER)
            .getAccount(name)
            .get()
            .unwrap()
            .is_some()
    };
    use NewAccountMode::{KeepExisting, MatchExisting, RequireNew};
    assert_eq!(owner_changes(&chain), (vec![], vec![]));

    // The key has not signed: nothing is made.
    for keys in [vec![], vec![&other]] {
        refused(
            push(
                &chain,
                vec![new_owned(ASKER, made, RequireNew, &owner)],
                &keys,
            ),
            NOT_SIGNED,
        );
    }
    assert!(!exists(made));
    // Who may make an account is as for `newAccount`: a short name is not
    // anybody's to take.
    for action in [
        new_owned(ASKER, account!("frank"), RequireNew, &owner),
        accounts::Wrapper::pack_from(ASKER).newAccount(
            account!("frank"),
            auth_any::SERVICE,
            RequireNew,
        ),
    ] {
        refused(
            push(&chain, vec![action], &[&owner]),
            "account name must be at least 8 characters",
        );
    }

    let trace = push(
        &chain,
        vec![new_owned(ASKER, made, RequireNew, &owner)],
        &[&owner],
    );
    assert!(psio::from_pssz::<bool>(&returned(&trace, 0)).unwrap());
    assert_eq!(owner_of(&chain, made), owned_by(&chain, &owner, 1));
    assert_eq!(
        owner_changes(&chain),
        told_once((
            made,
            1,
            Some(Owner::Key(claim(&chain, &owner))),
            OWNER_CREATED
        ))
    );
    // An account like any other, under the auth service it was made with,
    // and its owner acts as it.
    ok(push(&chain, vec![mint(made, 711)], &[]));
    ok(push(&chain, vec![as_owner(mint(made, 712))], &[&owner]));
    assert_eq!(issuer_of(&chain, 712), Some(made));

    // AN ACCOUNT THAT EXISTS IS LEFT AS IT IS.
    let again =
        |mode, key: &SigningKey| push(&chain, vec![new_owned(ASKER, made, mode, key)], &[key]);
    assert!(!psio::from_pssz::<bool>(&returned(&again(KeepExisting, &other), 0)).unwrap());
    assert!(!psio::from_pssz::<bool>(&returned(&again(MatchExisting, &owner), 0)).unwrap());
    refused(again(MatchExisting, &other), "account already exists");
    refused(again(RequireNew, &owner), "account already exists");
    // An account with no owner is not one that has this owner.
    refused(
        push(
            &chain,
            vec![new_owned(accounts::SERVICE, ERIN, MatchExisting, &owner)],
            &[&owner],
        ),
        "account already exists",
    );
    assert_eq!(owner_of(&chain, made), owned_by(&chain, &owner, 1));
    assert_eq!(owner_of(&chain, ERIN), NOBODY);
    assert_eq!(owner_changes(&chain), (vec![], vec![]));
    Ok(())
}

// AN ACCOUNT WITH NO OWNER TAKES ONE (`claimOwner`): under its manager,
// in a transaction the owner's key signed too, at once. Then it has an
// owner and takes no other, not under its manager and not by its owner's
// entry. FAULT: the key that is to be the owner is enough without the
// manager (anybody makes themselves the owner of any account); a key
// that did not sign becomes an owner (an owner nobody holds the key of,
// or somebody else's key); an account that has an owner is given another
// (the manager replaces the owner, who is then no check on it); the
// change is not told, or told twice.
#[psibase::test_case(packages("MultiAuth", "TestDefiner", "AuthSig", "AuthDelegate", "Nft"))]
fn an_account_with_no_owner_takes_one_under_its_manager(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let [a, ..] = four_keyed(&chain);
    let (owner, other) = (owner_key(), key(5));
    let take =
        |key: &SigningKey| accounts::Wrapper::pack_from(ALICE).claimOwner(claim(&chain, key));
    owner_changes(&chain);

    // Not under the manager: the key that is to be the owner signs alone.
    refused(
        push(&chain, vec![take(&owner)], &[&owner]),
        &no_authority(ALICE),
    );
    // The key has not signed, with or without another key beside the
    // manager's.
    refused(push(&chain, vec![take(&owner)], &[&a]), NOT_SIGNED);
    refused(push(&chain, vec![take(&owner)], &[&a, &other]), NOT_SIGNED);
    assert_eq!(owner_of(&chain, ALICE), NOBODY);
    assert_eq!(owner_changes(&chain), (vec![], vec![]));

    ok(push(&chain, vec![take(&owner)], &[&a, &owner]));
    assert_eq!(owner_of(&chain, ALICE), owned_by(&chain, &owner, 1));
    assert_eq!(owner_of(&chain, BOB), NOBODY);
    assert_eq!(
        owner_changes(&chain),
        told_once((
            ALICE,
            1,
            Some(Owner::Key(claim(&chain, &owner))),
            OWNER_CLAIMED
        ))
    );
    // THE ROW, as it lies in the service's database: table 2, by the
    // account. No request was ever made for her, and none is pending.
    let row = |account: AccountNumber| {
        let key = psio::to_key(&(accounts::SERVICE, 2u16, 0u8, account));
        chain.kv_get_bytes(DbId::Service, &key)
    };
    let kept = (
        ALICE,
        1u64,
        Owner::Key(claim(&chain, &owner)),
        0u32,
        Vec::<Request>::new(),
    );
    assert_eq!(row(ALICE), Some(psio::to_pssz(&kept)));
    assert_eq!(row(BOB), None);

    // IT HAS AN OWNER AND TAKES NO OTHER.
    let has = "alice has an owner";
    refused(push(&chain, vec![take(&other)], &[&a, &other]), has);
    refused(push(&chain, vec![take(&owner)], &[&a, &owner]), has);
    refused(
        push(&chain, vec![as_owner(take(&other))], &[&owner, &other]),
        has,
    );
    assert_eq!(owner_of(&chain, ALICE), owned_by(&chain, &owner, 1));
    assert_eq!(owner_changes(&chain), (vec![], vec![]));
    Ok(())
}

// THE OWNER ACTS AS THE ACCOUNT WHERE ITS MANAGER REFUSES. Alice's manager
// is `auth-sig` with her key; a transaction her owner's key alone signs is
// refused by it. The same action through the owner's entry runs, as alice,
// and no auth service is asked at all: the accounts service is asked for
// the owner. The entry returns what the action returns, and it is for its
// own action alone: another action of the same transaction is the
// manager's to allow as ever. FAULT: the manager is asked about the
// owner's entry (an owner cannot act once the manager's key is lost or
// refuses); or an owner's entry in a transaction lets its other actions
// through unasked.
#[psibase::test_case(packages("MultiAuth", "TestDefiner", "AuthSig", "AuthDelegate", "Nft"))]
fn the_owner_acts_where_the_manager_refuses(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let [a, ..] = four_keyed(&chain);
    let owner = owner_key();
    take_owner(&chain, ALICE, &a, &owner);
    let no = no_authority(ALICE);

    refused(push(&chain, vec![mint(ALICE, 721)], &[&owner]), &no);
    assert_eq!(issuer_of(&chain, 721), None);

    let trace = push(&chain, vec![as_owner(mint(ALICE, 721))], &[&owner]);
    assert_eq!(
        psio::from_pssz::<u32>(&returned_inside(&trace, 0)).unwrap(),
        721
    );
    assert_eq!(issuer_of(&chain, 721), Some(ALICE));
    assert_eq!(asked(&trace), 0);
    assert_eq!(
        called(&trace, accounts::SERVICE, "ownerAuth"),
        vec![transact::SERVICE]
    );
    assert_eq!(called(&trace, nft::SERVICE, "mint"), vec![ALICE]);

    // The entry is for its own action.
    let both = || vec![as_owner(mint(ALICE, 722)), mint(ALICE, 723)];
    refused(push(&chain, both(), &[&owner]), &no);
    assert_eq!(issuer_of(&chain, 722), None);
    let trace = push(&chain, both(), &[&owner, &a]);
    assert_eq!(asked(&trace), 1);
    assert_eq!(
        called(&trace, accounts::SERVICE, "ownerAuth"),
        vec![transact::SERVICE]
    );
    assert_eq!(issuer_of(&chain, 723), Some(ALICE));
    // Each entry of a transaction is asked about.
    let trace = push(
        &chain,
        vec![as_owner(mint(ALICE, 724)), as_owner(mint(ALICE, 725))],
        &[&owner],
    );
    assert_eq!(called(&trace, accounts::SERVICE, "ownerAuth").len(), 2);
    assert_eq!(issuer_of(&chain, 725), Some(ALICE));
    Ok(())
}

// THE OWNER'S ENTRY NEEDS THE OWNER'S CLAIM ON THE TRANSACTION: the whole
// 32 bytes of its checker's code hash and every byte of the key. Not the
// manager's key, not another key, not no key. FAULT: the entry runs for
// any signer (whoever holds any key takes any owned account); or a claim
// is taken for the owner's by part of it (a key under other checking
// code, or a key that begins with the owner's).
#[psibase::test_case(packages("MultiAuth", "TestDefiner", "AuthSig", "AuthDelegate", "Nft"))]
fn the_owners_entry_needs_the_owners_claim(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let [a, b, ..] = four_keyed(&chain);
    let (owner, other) = (owner_key(), key(5));
    take_owner(&chain, ALICE, &a, &owner);
    let no = no_claim(ALICE);

    for keys in [vec![], vec![&a], vec![&other], vec![&a, &b, &other]] {
        refused(push(&chain, vec![as_owner(mint(ALICE, 731))], &keys), &no);
    }
    assert_eq!(issuer_of(&chain, 731), None);
    // Among other claims, wherever it stands.
    ok(push(
        &chain,
        vec![as_owner(mint(ALICE, 731))],
        &[&other, &owner, &b],
    ));
    assert_eq!(issuer_of(&chain, 731), Some(ALICE));

    // WHAT `transact` ASKS, asked directly, of claims no signer can put
    // on a transaction.
    let auth = |claims: Vec<Claim>| {
        accounts::Wrapper::push_from(&chain, ASKER)
            .ownerAuth(ALICE, claims)
            .trace
    };
    let whole = claim(&chain, &owner);
    ok(auth(vec![whole.clone()]));
    ok(auth(vec![claim(&chain, &a), whole.clone()]));
    let mut other_code = whole.clone();
    other_code.verifier[31] ^= 1;
    let mut other_bytes = whole.clone();
    *other_bytes.rawData.last_mut().unwrap() ^= 1;
    let mut longer = whole.clone();
    longer.rawData.push(0);
    let mut shorter = whole.clone();
    shorter.rawData.pop();
    for claims in [
        vec![],
        vec![other_code],
        vec![other_bytes],
        vec![longer],
        vec![shorter],
    ] {
        refused(auth(claims), &no);
    }
    Ok(())
}

// THE OWNER'S ENTRY ACTS FOR ITS OWN ACCOUNT: the action it runs is sent
// as the account that sends the entry, and the claim is that account's
// owner's. FAULT: alice's owner sends an action as bob (one owner's key
// acts as every account); or bob's entry is let through by the claim of
// alice's owner.
#[psibase::test_case(packages("MultiAuth", "TestDefiner", "AuthSig", "AuthDelegate", "Nft"))]
fn the_owners_entry_acts_for_its_own_account(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let [a, b, ..] = four_keyed(&chain);
    let (alices, bobs) = (owner_key(), key(8));
    take_owner(&chain, ALICE, &a, &alices);
    take_owner(&chain, BOB, &b, &bobs);
    let not_its_own = "asOwner: the action is sent as the account that sends asOwner";
    let as_bob_by_alice = || vec![transact::Wrapper::pack_from(ALICE).asOwner(mint(BOB, 741))];

    refused(push(&chain, as_bob_by_alice(), &[&alices]), not_its_own);
    refused(
        push(&chain, as_bob_by_alice(), &[&alices, &bobs, &a, &b]),
        not_its_own,
    );
    refused(
        push(&chain, vec![as_owner(mint(BOB, 741))], &[&alices]),
        &no_claim(BOB),
    );
    assert_eq!(issuer_of(&chain, 741), None);
    ok(push(&chain, vec![as_owner(mint(BOB, 741))], &[&bobs]));
    assert_eq!(issuer_of(&chain, 741), Some(BOB));
    Ok(())
}

// THE OWNER'S ENTRY IS AN ACTION OF THE TRANSACTION ITSELF. It is refused
// wherever a service calls it: through `runAs` (which alice's manager may
// ask for), inside another owner's entry, and from a service's own code,
// in a transaction and inside an owner's entry. FAULT: a call of `asOwner`
// runs its action (no check of the owner was made for it: the check is
// made for the actions a transaction lists, so whoever may call as alice
// would act as her owner, and be told so by `callFrame`).
#[psibase::test_case(packages("MultiAuth", "TestDefiner", "AuthSig", "AuthDelegate", "Nft"))]
fn the_owners_entry_is_an_action_of_the_transaction_itself(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let [a, ..] = four_keyed(&chain);
    let owner = owner_key();
    take_owner(&chain, ALICE, &a, &owner);
    let entry = || as_owner(mint(ALICE, 751));
    let run_as = || vec![transact::Wrapper::pack_from(ALICE).runAs(entry(), vec![])];
    let relay = |sender| t_definer::Wrapper::pack_from(sender).relay(entry(), false);

    refused(push(&chain, run_as(), &[&a]), NOT_CALLED);
    refused(push(&chain, run_as(), &[&a, &owner]), NOT_CALLED);
    refused(push(&chain, vec![as_owner(entry())], &[&owner]), NOT_CALLED);
    refused(push(&chain, vec![relay(ASKER)], &[&owner]), NOT_CALLED);
    refused(
        push(&chain, vec![as_owner(relay(ALICE))], &[&owner]),
        NOT_CALLED,
    );
    // After an entry of the same transaction that went through.
    refused(
        push(
            &chain,
            vec![as_owner(mint(ALICE, 752)), relay(ASKER)],
            &[&owner],
        ),
        NOT_CALLED,
    );
    assert_eq!(issuer_of(&chain, 751), None);
    assert_eq!(issuer_of(&chain, 752), None);
    ok(push(&chain, vec![entry()], &[&owner]));
    assert_eq!(issuer_of(&chain, 751), Some(ALICE));
    Ok(())
}

// A HELD ACCOUNT HAS NO OWNER'S ENTRY, AND TAKES NO OWNER: while the
// accounts service holds an account (`accounts::freeze`) nothing is done
// as it, by its owner either, and who controls it does not change. It
// takes no owner by a transaction, and none by its own code, which calls
// as the account with no auth service asked (the test service, held, is
// called by somebody else and calls `claimOwner` as itself). Who its
// owner is can still be read, and the release gives both back. FAULT: the
// hold stops the manager and not the owner (a held account is emptied
// through its owner's entry); or a held service takes an owner by its own
// code (whoever can make it call has, after the release, a key that
// replaces its manager).
#[psibase::test_case(packages("MultiAuth", "TestDefiner", "AuthSig", "AuthDelegate", "Nft"))]
fn a_held_account_has_no_owners_entry(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let [a, b, ..] = four_keyed(&chain);
    let owner = owner_key();
    take_owner(&chain, ALICE, &a, &owner);
    let accounts_service = || accounts::Wrapper::pack_from(accounts::SERVICE);
    let by_its_own_code = || {
        t_definer::Wrapper::pack_from(ASKER).relay(
            accounts::Wrapper::pack_from(DEFINER).claimOwner(claim(&chain, &owner)),
            false,
        )
    };

    ok(push(
        &chain,
        vec![accounts_service().freeze(vec![ALICE, BOB, DEFINER], None)],
        &[],
    ));
    refused(
        push(&chain, vec![as_owner(mint(ALICE, 761))], &[&owner]),
        "alice is held",
    );
    refused(
        push(&chain, vec![as_owner(mint(ALICE, 761))], &[&owner, &a]),
        "alice is held",
    );
    assert_eq!(issuer_of(&chain, 761), None);
    assert_eq!(owner_of(&chain, ALICE), owned_by(&chain, &owner, 1));
    refused(
        push(
            &chain,
            vec![accounts::Wrapper::pack_from(BOB).claimOwner(claim(&chain, &owner))],
            &[&b, &owner],
        ),
        "bob is held",
    );
    assert_eq!(owner_of(&chain, BOB), NOBODY);
    refused(
        push(&chain, vec![by_its_own_code()], &[&owner]),
        "t-definer is held",
    );
    assert_eq!(owner_of(&chain, DEFINER), NOBODY);

    ok(push(
        &chain,
        vec![accounts_service().unfreeze(vec![ALICE, BOB, DEFINER], None)],
        &[],
    ));
    ok(push(&chain, vec![as_owner(mint(ALICE, 761))], &[&owner]));
    assert_eq!(issuer_of(&chain, 761), Some(ALICE));
    take_owner(&chain, BOB, &b, &owner);
    ok(push(&chain, vec![by_its_own_code()], &[&owner]));
    assert_eq!(owner_of(&chain, DEFINER), owned_by(&chain, &owner, 1));
    Ok(())
}

// AUTH-SIG'S PAUSE AND FREEZE DO NOT STOP THE OWNER'S ENTRY. They are
// states the manager keeps for an account under it: paused, its keys send
// `freeze` and nothing else; frozen, `proposeRecovery` and nothing else.
// The owner's entry asks no auth service, so it asks neither state: in
// each, an ordinary action signed with alice's key is refused, and the
// same action through her owner's entry runs with no auth service asked.
// (The hold that does stop the entry is the accounts service's own: the
// test above.) Held as the entry is now: it goes red if the entry comes
// to ask the manager's state, or if a paused or frozen account sends
// under `auth-sig`.
#[psibase::test_case(packages("MultiAuth", "TestDefiner", "AuthSig", "AuthDelegate", "Nft"))]
fn auth_sigs_pause_and_freeze_do_not_stop_the_owners_entry(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    use auth_sig::AccountState::{Frozen, Normal, Paused};
    let [a, ..] = four_keyed(&chain);
    let owner = owner_key();
    take_owner(&chain, ALICE, &a, &owner);
    let no = no_authority(ALICE);
    let at_auth_sig = || auth_sig::Wrapper::pack_from(ALICE);
    let state_of_alice = || {
        auth_sig::Wrapper::push_from(&chain, ASKER)
            .getRecord(ALICE)
            .get()
            .unwrap()
            .unwrap()
            .state
    };
    assert_eq!(state_of_alice(), Normal);
    ok(push(&chain, vec![mint(ALICE, 762)], &[&a]));

    for (stop, state, id) in [
        (at_auth_sig().pause(), Paused, 763),
        (at_auth_sig().freeze(), Frozen, 764),
    ] {
        ok(push(&chain, vec![stop], &[&a]));
        assert_eq!(state_of_alice(), state);
        refused(push(&chain, vec![mint(ALICE, id)], &[&a]), &no);
        assert_eq!(issuer_of(&chain, id), None);

        let trace = push(&chain, vec![as_owner(mint(ALICE, id))], &[&owner]);
        assert_eq!(trace.error_text(), None);
        assert_eq!(asked(&trace), 0);
        assert_eq!(issuer_of(&chain, id), Some(ALICE));
        assert_eq!(state_of_alice(), state);
    }
    Ok(())
}

// THE OWNER REPLACES THE MANAGER: `asOwner(accounts::setAuthServ(..))`.
// Alice's manager is `auth-sig` with her key. Her owner, whose key alone
// signs, puts her under `auth-delg` with bob as the one who decides. From
// then on her old manager's key sends nothing as her, bob's does, and her
// owner is who it was: it still acts, and it is not her manager. FAULT:
// the manager's change is the manager's alone to make (an owner cannot
// take an account back from a manager that refuses or is lost); or the
// change of manager moves or drops the owner.
#[psibase::test_case(packages("MultiAuth", "TestDefiner", "AuthSig", "AuthDelegate", "Nft"))]
fn the_owner_replaces_the_manager(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let [a, b, ..] = four_keyed(&chain);
    let owner = owner_key();
    take_owner(&chain, ALICE, &a, &owner);
    let auth_of_alice = || {
        accounts::Wrapper::push_from(&chain, ASKER)
            .getAuthOf(ALICE)
            .get()
            .unwrap()
    };
    assert_eq!(auth_of_alice(), auth_sig::SERVICE);
    let no = no_authority(ALICE);

    let trace = push(
        &chain,
        vec![
            as_owner(auth_delegate::Wrapper::pack_from(ALICE).setOwner(BOB)),
            as_owner(accounts::Wrapper::pack_from(ALICE).setAuthServ(auth_delegate::SERVICE)),
        ],
        &[&owner],
    );
    assert_eq!(trace.error_text(), None);
    assert_eq!(asked(&trace), 0);
    assert_eq!(auth_of_alice(), auth_delegate::SERVICE);

    refused(push(&chain, vec![mint(ALICE, 771)], &[&a]), &no);
    assert_eq!(issuer_of(&chain, 771), None);
    ok(push(&chain, vec![mint(ALICE, 771)], &[&b]));
    assert_eq!(issuer_of(&chain, 771), Some(ALICE));

    assert_eq!(owner_of(&chain, ALICE), owned_by(&chain, &owner, 1));
    ok(push(&chain, vec![as_owner(mint(ALICE, 772))], &[&owner]));
    assert_eq!(issuer_of(&chain, 772), Some(ALICE));
    refused(push(&chain, vec![mint(ALICE, 773)], &[&owner]), &no);
    Ok(())
}

/// What a call of an account that runs no code is refused with.
const NO_CODE: &str = "service account";

/// What anybody sends to take alice by her code: its `relay`, which sends
/// as alice, makes bob who decides for her under `auth-delg`.
fn alice_is_taken_by_her_code() -> Vec<Action> {
    let relayed =
        |action: Action| t_definer::Wrapper::pack_from_to(ASKER, ALICE).relay(action, false);
    vec![
        relayed(auth_delegate::Wrapper::pack_from(ALICE).setOwner(BOB)),
        relayed(accounts::Wrapper::pack_from(ALICE).setAuthServ(auth_delegate::SERVICE)),
    ]
}

/// Alice, with an owner, taken by her code. Her manager's key gave her
/// account the test service's module, and code an account runs acts as
/// the account with no manager asked: somebody called it, and she is
/// under bob. Returns her key, bob's key and the hash of the code.
fn alice_taken_by_her_code(chain: &Chain) -> (SigningKey, SigningKey, Checksum256) {
    let [a, b, ..] = four_keyed(chain);
    take_owner(chain, ALICE, &a, &owner_key());
    let module = module_of(chain, DEFINER);
    let code = psibase::compress_code_quick(&module);
    let hash = psibase::sha256(&code);
    ok(push(
        chain,
        vec![setcode::Wrapper::pack_from(ALICE).setCode(
            ALICE,
            0,
            0,
            module.len() as u32,
            code.into(),
        )],
        &[&a],
    ));
    assert_eq!(chain.code_hash_of(ALICE), Some(hash.clone()));

    ok(push(chain, alice_is_taken_by_her_code(), &[]));
    assert_eq!(auth_service_of(chain, ALICE), auth_delegate::SERVICE);
    refused(
        push(chain, vec![mint(ALICE, 780)], &[&a]),
        &no_authority(ALICE),
    );
    ok(push(chain, vec![mint(ALICE, 780)], &[&b]));
    (a, b, hash)
}

// THE OWNER TAKES THE ACCOUNT BACK FROM ITS CODE. Alice runs code that
// made bob her manager for whoever called it. Her owner, with its key
// alone and in one transaction, removes the code and puts her manager
// back, both through the owner's entry, and no auth service is asked.
// After it the code is gone: the call that made bob her manager finds
// nothing to run, bob's key sends nothing as her, and hers does. No
// rule of a service is new here, so no fault is named: the test below
// holds what a take-back without the code's removal comes to.
#[psibase::test_case(packages("MultiAuth", "TestDefiner", "AuthSig", "AuthDelegate", "Nft"))]
fn the_owner_takes_the_account_back_from_its_code(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let (a, b, _) = alice_taken_by_her_code(&chain);
    let owner = owner_key();
    let no = no_authority(ALICE);

    let trace = push(
        &chain,
        vec![
            as_owner(psibase::remove_code_action(ALICE)),
            as_owner(accounts::Wrapper::pack_from(ALICE).setAuthServ(auth_sig::SERVICE)),
        ],
        &[&owner],
    );
    assert_eq!(trace.error_text(), None);
    assert_eq!(asked(&trace), 0);
    assert_eq!(chain.code_hash_of(ALICE), None);
    assert_eq!(auth_service_of(&chain, ALICE), auth_sig::SERVICE);

    refused(push(&chain, alice_is_taken_by_her_code(), &[]), NO_CODE);
    assert_eq!(auth_service_of(&chain, ALICE), auth_sig::SERVICE);
    refused(push(&chain, vec![mint(ALICE, 781)], &[&b]), &no);
    ok(push(&chain, vec![mint(ALICE, 781)], &[&a]));
    assert_eq!(owner_of(&chain, ALICE), owned_by(&chain, &owner, 1));
    Ok(())
}

// A TAKE-BACK THAT LEAVES THE CODE DOES NOT HOLD. The same account, and
// the owner only puts her manager back. The code is still alice's and
// acts as her with no manager asked: anybody calls it again, and bob is
// her manager as before. So the owner of an account that runs code
// replaces or removes the code in the transaction that puts the manager
// back, as the test above does; done so afterwards, it holds. (What
// happens on a chain, held as it is: no fault of an implementation is
// behind it.)
#[psibase::test_case(packages("MultiAuth", "TestDefiner", "AuthSig", "AuthDelegate", "Nft"))]
fn a_take_back_that_leaves_the_code_does_not_hold(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let (a, b, code) = alice_taken_by_her_code(&chain);
    let owner = owner_key();
    let no = no_authority(ALICE);
    let manager_back =
        || as_owner(accounts::Wrapper::pack_from(ALICE).setAuthServ(auth_sig::SERVICE));

    ok(push(&chain, vec![manager_back()], &[&owner]));
    assert_eq!(auth_service_of(&chain, ALICE), auth_sig::SERVICE);
    assert_eq!(chain.code_hash_of(ALICE), Some(code));
    ok(push(&chain, vec![mint(ALICE, 791)], &[&a]));
    refused(push(&chain, vec![mint(ALICE, 792)], &[&b]), &no);

    ok(push(&chain, alice_is_taken_by_her_code(), &[]));
    assert_eq!(auth_service_of(&chain, ALICE), auth_delegate::SERVICE);
    refused(push(&chain, vec![mint(ALICE, 792)], &[&a]), &no);
    ok(push(&chain, vec![mint(ALICE, 792)], &[&b]));

    ok(push(
        &chain,
        vec![as_owner(psibase::remove_code_action(ALICE)), manager_back()],
        &[&owner],
    ));
    refused(push(&chain, alice_is_taken_by_her_code(), &[]), NO_CODE);
    assert_eq!(auth_service_of(&chain, ALICE), auth_sig::SERVICE);
    ok(push(&chain, vec![mint(ALICE, 793)], &[&a]));
    Ok(())
}

/// What `auth-sig::setKeys` refuses an account that is under it with.
const UNDER_AUTH_SIG: &str = "account already uses auth-sig";

/// Alice writes her keys of `auth-sig` over the record it keeps for her:
/// `control` for a change of who controls her, `daily` for everything else.
fn alice_writes_keys(control: &SigningKey, daily: &SigningKey) -> Action {
    let spec = |key: &SigningKey| auth_sig::KeySpec::of(public(key).into());
    auth_sig::Wrapper::pack_from(ALICE).setKeys(spec(control), spec(daily))
}

/// Alice taken by her code, and keys written for her meanwhile. Bob, who
/// decides for her now, sends `auth-sig::setKeys` as her with keys of his
/// own: the action asks for no key, and refuses only an account that is
/// under `auth-sig` now. Returns her old key and the two keys written.
fn alice_taken_and_keys_written(chain: &Chain) -> (SigningKey, [SigningKey; 2]) {
    let (a, b, _) = alice_taken_by_her_code(chain);
    let theirs = [key(7), key(8)];
    ok(push(
        chain,
        vec![alice_writes_keys(&theirs[0], &theirs[1])],
        &[&b],
    ));
    assert_eq!(auth_service_of(chain, ALICE), auth_delegate::SERVICE);
    (a, theirs)
}

// A TAKE-BACK THAT WRITES NO KEYS DOES NOT HOLD. Not a rule of a service:
// the fault a take-back must avoid. While alice was under bob he wrote
// keys of his own as hers at `auth-sig`. Her owner removes her code and
// puts her manager back, and writes no keys: the record that waits at
// `auth-sig` is in force again as it is. Her own key sends nothing as
// her, the key bob wrote for everyday use does, and the key he wrote for
// control puts her under him again. The test below is the take-back that
// holds.
#[psibase::test_case(packages("MultiAuth", "TestDefiner", "AuthSig", "AuthDelegate", "Nft"))]
fn a_take_back_that_writes_no_keys_does_not_hold(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let (a, [theirs_control, theirs_daily]) = alice_taken_and_keys_written(&chain);
    let owner = owner_key();

    let trace = push(
        &chain,
        vec![
            as_owner(psibase::remove_code_action(ALICE)),
            as_owner(accounts::Wrapper::pack_from(ALICE).setAuthServ(auth_sig::SERVICE)),
        ],
        &[&owner],
    );
    assert_eq!(trace.error_text(), None);
    assert_eq!(chain.code_hash_of(ALICE), None);
    assert_eq!(auth_service_of(&chain, ALICE), auth_sig::SERVICE);

    refused(
        push(&chain, vec![mint(ALICE, 801)], &[&a]),
        &no_authority(ALICE),
    );
    ok(push(&chain, vec![mint(ALICE, 801)], &[&theirs_daily]));
    assert_eq!(issuer_of(&chain, 801), Some(ALICE));

    ok(push(
        &chain,
        vec![accounts::Wrapper::pack_from(ALICE).setAuthServ(auth_delegate::SERVICE)],
        &[&theirs_control],
    ));
    assert_eq!(auth_service_of(&chain, ALICE), auth_delegate::SERVICE);
    Ok(())
}

// THE TAKE-BACK THAT HOLDS WRITES THE KEYS. The same account, and the
// same keys written meanwhile. Her owner, with its key alone and in one
// transaction, removes her code, writes her keys at `auth-sig` and then
// puts her manager back, all three through the owner's entry: `setKeys`
// replaces the record that waits there. After it the keys bob wrote send
// nothing as her, nor does her old one; the new keys send, and the
// record names no recovery partner. FAULT (of the take-back, the test
// above): the transaction writes no keys, and this test is red at its
// first refusal.
#[psibase::test_case(packages("MultiAuth", "TestDefiner", "AuthSig", "AuthDelegate", "Nft"))]
fn the_owner_takes_the_account_back_and_writes_its_keys(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let (a, [theirs_control, theirs_daily]) = alice_taken_and_keys_written(&chain);
    let (owner, control, daily) = (owner_key(), key(5), key(6));
    let no = no_authority(ALICE);

    let trace = push(
        &chain,
        vec![
            as_owner(psibase::remove_code_action(ALICE)),
            as_owner(alice_writes_keys(&control, &daily)),
            as_owner(accounts::Wrapper::pack_from(ALICE).setAuthServ(auth_sig::SERVICE)),
        ],
        &[&owner],
    );
    assert_eq!(trace.error_text(), None);
    assert_eq!(asked(&trace), 0);
    assert_eq!(chain.code_hash_of(ALICE), None);
    assert_eq!(auth_service_of(&chain, ALICE), auth_sig::SERVICE);

    for old in [&theirs_daily, &theirs_control, &a] {
        refused(push(&chain, vec![mint(ALICE, 811)], &[old]), &no);
    }
    assert_eq!(issuer_of(&chain, 811), None);
    ok(push(&chain, vec![mint(ALICE, 811)], &[&daily]));
    ok(push(&chain, vec![mint(ALICE, 812)], &[&control]));

    let record = auth_sig::Wrapper::push_from(&chain, ASKER)
        .getRecord(ALICE)
        .get()
        .unwrap()
        .unwrap();
    assert_eq!(record.partner, None);
    assert_eq!(owner_of(&chain, ALICE), owned_by(&chain, &owner, 1));
    Ok(())
}

// THE KEYS OF AN ACCOUNT THAT NEVER LEFT `auth-sig`. Somebody else holds
// alice's key there, and her owner wants keys of its own choosing in
// force. `setKeys` alone is refused, through the owner's entry as
// anywhere: it refuses an account that is under `auth-sig` now. The
// road, in one transaction and all through the owner's entry: move her
// to `auth-any`, which takes any account, write the keys, move her back.
// The three are one transaction, so nobody sends as her while she is
// under `auth-any`. After it the old key sends nothing as her and the
// new keys send. No rule of a service is new here, so no fault is named.
#[psibase::test_case(packages("MultiAuth", "TestDefiner", "AuthSig", "AuthDelegate", "Nft"))]
fn the_owner_writes_the_keys_of_an_account_under_auth_sig(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let [a, ..] = four_keyed(&chain);
    let (owner, control, daily) = (owner_key(), key(5), key(6));
    take_owner(&chain, ALICE, &a, &owner);
    let no = no_authority(ALICE);
    let keys = || as_owner(alice_writes_keys(&control, &daily));
    let moved_to =
        |service: AccountNumber| as_owner(accounts::Wrapper::pack_from(ALICE).setAuthServ(service));

    refused(push(&chain, vec![keys()], &[&owner]), UNDER_AUTH_SIG);
    ok(push(&chain, vec![mint(ALICE, 821)], &[&a]));

    let trace = push(
        &chain,
        vec![
            moved_to(auth_any::SERVICE),
            keys(),
            moved_to(auth_sig::SERVICE),
        ],
        &[&owner],
    );
    assert_eq!(trace.error_text(), None);
    assert_eq!(asked(&trace), 0);
    assert_eq!(auth_service_of(&chain, ALICE), auth_sig::SERVICE);

    refused(push(&chain, vec![mint(ALICE, 822)], &[&a]), &no);
    assert_eq!(issuer_of(&chain, 822), None);
    ok(push(&chain, vec![mint(ALICE, 822)], &[&daily]));
    ok(push(&chain, vec![mint(ALICE, 823)], &[&control]));
    assert_eq!(owner_of(&chain, ALICE), owned_by(&chain, &owner, 1));
    Ok(())
}

// A SERVICE IS TOLD WHAT RUNS IN IT (`transact::callFrame`): that the
// action is one of the transaction's own, or the action of an owner's
// entry and whose, or neither. The test service asks in an action
// (`frame`), after an action it called (`relay`), and inside its auth
// check (`watchCheck`); a second account runs the same code, to call it
// from outside. FAULT, each a way for a service to take a call for the
// owner's word: a call made by another service is answered as the action
// around it; an action run through `runAs` is (whoever may ask `runAs` as
// alice acts as her owner inside her owner's entry); the answer of one
// action is still given when it has returned, to an auth check of the
// next; or an owner's entry is answered as an ordinary action (no service
// can tell the owner from the manager).
//
// `transact` answers BY THE SERVICE THAT ASKS, so a service that lets
// itself be called while its action runs is answered in that deeper call
// what is true of the action around it. A SERVICE THEREFORE ASKS ITS
// LIBRARY (`psibase_service::call_frame`, the test service's
// `frameOfCall`), which answers as `transact` does for the outermost
// action of the service that runs and NEITHER for a deeper one. FAULT:
// the library's question answers a deeper call as the outermost (whatever an
// owner's action calls, and calls the service back, acts there as the
// owner).
#[psibase::test_case(packages("MultiAuth", "TestDefiner", "AuthSig", "AuthDelegate", "Nft"))]
fn a_service_is_told_what_runs_in_it(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let [a, ..] = four_keyed(&chain);
    let owner = owner_key();
    take_owner(&chain, ALICE, &a, &owner);
    chain.deploy_service(RELAY, &module_of(&chain, DEFINER))?;
    let frame = |sender| t_definer::Wrapper::pack_from(sender).frame();
    let relay = |sender, at, through| {
        t_definer::Wrapper::pack_from_to(sender, at).relay(frame(sender), through)
    };
    let own = CallFrame {
        top: true,
        owner: None,
    };
    let owners = CallFrame {
        top: false,
        owner: Some(ALICE),
    };
    let neither = CallFrame::default();
    assert_eq!(
        neither,
        CallFrame {
            top: false,
            owner: None
        }
    );

    // AN ACTION OF THE TRANSACTION, unsigned and signed, and the action
    // of an owner's entry.
    let trace = push(&chain, vec![frame(ASKER)], &[]);
    assert_eq!(frame_in(&returned(&trace, 0)), own);
    let trace = push(&chain, vec![frame(ALICE)], &[&a]);
    assert_eq!(frame_in(&returned(&trace, 0)), own);
    let trace = push(&chain, vec![as_owner(frame(ALICE))], &[&owner]);
    assert_eq!(frame_in(&returned_inside(&trace, 0)), owners);

    // ONE CALL DEEPER, from another service: neither, while that service
    // is told of its own action.
    let trace = push(&chain, vec![relay(ASKER, RELAY, false)], &[]);
    assert_eq!(
        relayed_in(&returned(&trace, 0)),
        (neither.clone(), own.clone())
    );
    let trace = push(
        &chain,
        vec![as_owner(relay(ALICE, RELAY, false))],
        &[&owner],
    );
    assert_eq!(
        relayed_in(&returned_inside(&trace, 0)),
        (neither.clone(), owners.clone())
    );

    // THROUGH `runAs`: neither, also where the service that asks is the
    // one the action around it runs in; and that action is told as
    // before once the call has returned.
    let trace = push(&chain, vec![relay(ASKER, DEFINER, true)], &[]);
    assert_eq!(
        relayed_in(&returned(&trace, 0)),
        (neither.clone(), own.clone())
    );
    let trace = push(
        &chain,
        vec![as_owner(relay(ALICE, DEFINER, true))],
        &[&owner],
    );
    assert_eq!(
        relayed_in(&returned_inside(&trace, 0)),
        (neither.clone(), owners.clone())
    );
    let trace = push(
        &chain,
        vec![transact::Wrapper::pack_from(ALICE).runAs(frame(ALICE), vec![])],
        &[&a],
    );
    assert_eq!(frame_in(&returned_inside(&trace, 0)), neither);

    // THE ANSWER IS BY THE SERVICE THAT ASKS: a service that lets itself
    // be called while its action runs is answered the same in that call.
    let trace = push(&chain, vec![relay(ASKER, DEFINER, false)], &[]);
    assert_eq!(relayed_in(&returned(&trace, 0)), (own.clone(), own.clone()));
    let trace = push(
        &chain,
        vec![as_owner(relay(ALICE, DEFINER, false))],
        &[&owner],
    );
    assert_eq!(
        relayed_in(&returned_inside(&trace, 0)),
        (owners.clone(), owners.clone())
    );

    // THE LIBRARY'S QUESTION: as `transact` answers for an action of the
    // transaction and for the action of an owner's entry; neither for a
    // call from another service; and NEITHER IN THE SERVICE'S OWN DEEPER
    // CALL, where the raw question above answers as the action around it.
    let of_call = |sender| t_definer::Wrapper::pack_from(sender).frameOfCall();
    let relay_of_call =
        |sender, at| t_definer::Wrapper::pack_from_to(sender, at).relay(of_call(sender), false);
    let trace = push(&chain, vec![of_call(ASKER)], &[]);
    assert_eq!(frame_in(&returned(&trace, 0)), own);
    let trace = push(&chain, vec![as_owner(of_call(ALICE))], &[&owner]);
    assert_eq!(frame_in(&returned_inside(&trace, 0)), owners);
    for at in [RELAY, DEFINER] {
        let trace = push(&chain, vec![relay_of_call(ASKER, at)], &[]);
        assert_eq!(
            relayed_in(&returned(&trace, 0)),
            (neither.clone(), own.clone())
        );
        let trace = push(&chain, vec![as_owner(relay_of_call(ALICE, at))], &[&owner]);
        assert_eq!(
            relayed_in(&returned_inside(&trace, 0)),
            (neither.clone(), owners.clone())
        );
    }

    // INSIDE AN AUTH CHECK: neither, after an action of the transaction
    // and after an owner's entry that ran in the service that is asked.
    open_account(&chain, ERIN);
    ok(push(
        &chain,
        vec![
            accounts::Wrapper::pack_from(ERIN).setAuthServ(DEFINER),
            t_definer::Wrapper::pack_from(ASKER).watchCheck(),
        ],
        &[],
    ));
    ok(push(&chain, vec![frame(ASKER), mint(ERIN, 781)], &[]));
    ok(push(
        &chain,
        vec![as_owner(frame(ALICE)), mint(ERIN, 782)],
        &[&owner],
    ));
    assert_eq!(issuer_of(&chain, 782), Some(ERIN));
    assert_eq!(
        t_definer::Wrapper::push_from(&chain, ASKER)
            .seenInCheck()
            .get()?,
        vec![neither.clone(), neither]
    );
    Ok(())
}

// TAKING AN OWNER IS A CHANGE OF CONTROL, UNDER `auth-sig`. Erin's manager
// keeps two keys for her. Her daily key sends an ordinary action and is
// refused a change of her manager (`setAuthServ`). It is refused
// `claimOwner` the same, beside the key that is to be the owner and
// wrapped in `runAs`; her control key takes the owner. The same holds for
// an account erin decides for through `auth-delg`. And a consent that
// names `claimOwner` is a consent to a change of control: asked outright,
// as a staged transaction or a `runAs` asks, the manager says no to it
// where it says yes to an ordinary action. FAULT: the daily key takes an owner
// (whoever holds it then replaces the manager through the owner's entry,
// and has the whole account, which that key is refused as `setAuthServ`);
// or an approval that does not say with which key stands for `claimOwner`.
#[psibase::test_case(packages("MultiAuth", "TestDefiner", "AuthSig", "AuthDelegate", "Nft"))]
fn taking_an_owner_needs_the_control_key_of_auth_sig(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    open_account(&chain, ASKER);
    let (control, daily, owner) = (key(6), key(7), owner_key());
    two_keyed(&chain, ERIN, &control, &daily);
    let no = no_authority(ERIN);
    let take = || accounts::Wrapper::pack_from(ERIN).claimOwner(claim(&chain, &owner));
    let leave = || accounts::Wrapper::pack_from(ERIN).setAuthServ(auth_any::SERVICE);

    ok(push(&chain, vec![mint(ERIN, 801)], &[&daily]));
    refused(push(&chain, vec![leave()], &[&daily]), &no);
    refused(push(&chain, vec![take()], &[&daily, &owner]), &no);
    refused(push(&chain, vec![take()], &[&owner, &daily]), &no);
    refused(
        push(
            &chain,
            vec![transact::Wrapper::pack_from(ERIN).runAs(take(), vec![])],
            &[&daily, &owner],
        ),
        &no,
    );
    assert_eq!(owner_of(&chain, ERIN), NOBODY);

    let stands = |method: Option<ServiceMethod>| {
        chain.start_block();
        auth_sig::Wrapper::push_from(&chain, ASKER)
            .isAuthSys(ERIN, vec![ERIN], method)
            .get()
            .unwrap()
    };
    assert!(stands(about(nft::SERVICE, "mint")));
    assert!(stands(about(accounts::SERVICE, "ownerOf")));
    assert!(!stands(about(accounts::SERVICE, "setAuthServ")));
    assert!(!stands(about(accounts::SERVICE, "claimOwner")));

    refused(push(&chain, vec![take()], &[&control]), NOT_SIGNED);
    ok(push(&chain, vec![take()], &[&control, &owner]));
    assert_eq!(owner_of(&chain, ERIN), owned_by(&chain, &owner, 1));

    // AN ACCOUNT ERIN DECIDES FOR (`auth-delg`): what is sent as it is put
    // to erin's manager, which holds it to the same.
    let hers = account!("erins-own");
    owned_account(&chain, hers, ERIN);
    let take_for_hers = || accounts::Wrapper::pack_from(hers).claimOwner(claim(&chain, &owner));
    ok(push(&chain, vec![mint(hers, 802)], &[&daily]));
    refused(
        push(&chain, vec![take_for_hers()], &[&daily, &owner]),
        &no_authority(hers),
    );
    ok(push(&chain, vec![take_for_hers()], &[&control, &owner]));
    assert_eq!(owner_of(&chain, hers), owned_by(&chain, &owner, 1));
    Ok(())
}

// TAKING AN OWNER IS A CHANGE OF CONTROL, UNDER `auth-multi`. The board
// sends with one approval and changes control with two. One member's key
// is refused `claimOwner` as it is refused `setAuthServ`; two take the
// owner. Asked outright, what a walk found (a member, the account's own
// word, two members) stands for an ordinary action and not for
// `claimOwner`; and a proposal of it is marked a change of control, which
// one approval does not send. FAULT: one approver takes an owner for the
// shared account (and then the whole account through the owner's entry,
// alone, where its record asks two for a change of control).
#[psibase::test_case(packages("MultiAuth", "TestDefiner", "AuthSig", "AuthDelegate", "Nft"))]
fn taking_an_owner_needs_the_control_rule_of_auth_multi(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let [a, b, ..] = four_keyed(&chain);
    let owner = owner_key();
    role_with(&chain, BOARD, approvers(&[ALICE, BOB, CAROL]), 1, 2, false);
    let no = no_authority(BOARD);
    let take = || accounts::Wrapper::pack_from(BOARD).claimOwner(claim(&chain, &owner));
    let leave = || accounts::Wrapper::pack_from(BOARD).setAuthServ(auth_any::SERVICE);

    ok(push(&chain, vec![mint(BOARD, 811)], &[&a]));
    refused(push(&chain, vec![leave()], &[&a]), &no);
    refused(push(&chain, vec![take()], &[&a, &owner]), &no);
    refused(push(&chain, vec![take()], &[&owner, &b]), &no);
    assert_eq!(owner_of(&chain, BOARD), NOBODY);

    let stands = |who: &[AccountNumber], method: Option<ServiceMethod>| {
        chain.start_block();
        Wrapper::push_from(&chain, ASKER)
            .isAuthSys(BOARD, who.to_vec(), method)
            .get()
            .unwrap()
    };
    for who in [&[ALICE][..], &[BOARD][..], &[ALICE, BOB][..]] {
        assert!(stands(who, about(nft::SERVICE, "mint")));
        assert!(stands(who, about(accounts::SERVICE, "ownerOf")));
        assert!(!stands(who, about(accounts::SERVICE, "setAuthServ")));
        assert!(!stands(who, about(accounts::SERVICE, "claimOwner")));
    }

    // BY A PROPOSAL it is marked a change of control, and the proposer's
    // one approval does not send it.
    ok(push(
        &chain,
        vec![Wrapper::pack_from(ALICE).propose(BOARD, vec![take()], "mine".into(), None)],
        &[&a],
    ));
    assert!(stored(&chain, 1).unwrap().control);
    refused(
        push(
            &chain,
            vec![Wrapper::pack_from(BOARD).sendPreApproved(1)],
            &[&a],
        ),
        &not_approved(1, 2),
    );
    assert_eq!(owner_of(&chain, BOARD), NOBODY);

    ok(push(&chain, vec![take()], &[&a, &b, &owner]));
    assert_eq!(owner_of(&chain, BOARD), owned_by(&chain, &owner, 1));
    Ok(())
}

// THE ROAD AROUND THE MANAGER ENDS AT ITS FIRST STEP. The road: whoever
// may send an ordinary action as an account, and no change of its
// control, takes an owner for it with a key of their own (`claimOwner`),
// and with that key puts the account under a manager of their choosing
// (`asOwner(setAuthServ)`). Walked for erin by her daily key under
// `auth-sig`, and for the board by one approver where control asks two,
// step by step and in one transaction: the first step is refused, so the
// second finds no owner, and the manager is who it was. FAULT: the first
// step goes through, and the account is the walker's.
#[psibase::test_case(packages("MultiAuth", "TestDefiner", "AuthSig", "AuthDelegate", "Nft"))]
fn the_road_around_the_manager_ends_at_its_first_step(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let [a, ..] = four_keyed(&chain);
    let (control, daily, walkers) = (key(6), key(7), owner_key());
    two_keyed(&chain, ERIN, &control, &daily);
    role_with(&chain, BOARD, approvers(&[ALICE, BOB, CAROL]), 1, 2, false);

    for (account, key, manager, id) in [
        (ERIN, &daily, auth_sig::SERVICE, 821),
        (BOARD, &a, crate::SERVICE, 822),
    ] {
        let first = || accounts::Wrapper::pack_from(account).claimOwner(claim(&chain, &walkers));
        let second =
            || as_owner(accounts::Wrapper::pack_from(account).setAuthServ(auth_any::SERVICE));
        let no = no_authority(account);
        // The walker does send an ordinary action as the account.
        ok(push(&chain, vec![mint(account, id)], &[key]));

        refused(push(&chain, vec![first()], &[key, &walkers]), &no);
        refused(
            push(&chain, vec![second()], &[&walkers]),
            &format!("{account} has no owner"),
        );
        refused(push(&chain, vec![first(), second()], &[key, &walkers]), &no);
        assert_eq!(owner_of(&chain, account), NOBODY);
        assert_eq!(auth_service_of(&chain, account), manager);
        // Nothing is sent as the account without its manager.
        refused(push(&chain, vec![mint(account, 823)], &[&walkers]), &no);
    }
    Ok(())
}

// THE ACCOUNTS SERVICE KEEPS THE CODE AN OWNER'S KEY IS CHECKED BY. An
// owner's claim names its checker's code by hash, and a transaction's
// claim may name any stored code. So a key becomes an owner only under
// the code a checker of its type holds at that moment, and the accounts
// service holds that code from then on: once, however many owners are
// under it. When the checker's account is given other code (here the
// same module, stored as other bytes) the first code stays stored and
// each owner goes on signing with the claim kept with its key. A new
// owner then names the new code: the first is no checker's any more, and
// neither is code that says yes to every proof. FAULT: nothing keeps the
// code (the first new version of a checker leaves every owner unable to
// sign: the code its claim names is gone); or a key becomes an owner
// under whatever stored code its claim names (whoever makes an account
// for somebody names that person's key under code that accepts any
// proof, and acts as the account's owner without the key).
#[psibase::test_case(packages("MultiAuth", "TestDefiner", "AuthSig", "AuthDelegate", "Nft"))]
fn the_code_an_owners_key_is_checked_by_is_kept(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    // (No account here is under a service that stores a key: the accounts
    // service alone holds code for these keys.)
    for name in [ALICE, BOB, CAROL, ASKER] {
        open_account(&chain, name);
    }
    let (owner, second, third) = (owner_key(), key(8), key(5));
    let checker = psibase::verifier_for(&public(&owner)).unwrap();
    let code_of_checker = || {
        chain
            .kv_get::<CodeRow, _>(CodeRow::DB, &code_key(checker))
            .unwrap()
            .expect("the checker holds code")
    };
    let first_code = code_of_checker();
    let under_first = |key: &SigningKey| Claim {
        verifier: first_code.codeHash.clone(),
        rawData: public(key).into(),
    };
    let take = |account: AccountNumber, claim: &Claim| {
        accounts::Wrapper::pack_from(account).claimOwner(claim.clone())
    };
    let holders = holders_of(&chain, &first_code);

    ok(push(
        &chain,
        vec![take(ALICE, &under_first(&owner))],
        &[&owner],
    ));
    assert_eq!(holders_of(&chain, &first_code), holders + 1);
    ok(push(
        &chain,
        vec![take(BOB, &under_first(&second))],
        &[&second],
    ));
    assert_eq!(holders_of(&chain, &first_code), holders + 1);

    // THE CHECKER'S ACCOUNT IS GIVEN OTHER CODE.
    let module = module_of(&chain, checker);
    let other_bytes = [
        psibase::code_not_compressed(&module),
        psibase::compress_code_quick(&module),
    ]
    .into_iter()
    .find(|stored| psibase::sha256(stored) != first_code.codeHash)
    .unwrap();
    setcode::Wrapper::push_from(&chain, checker)
        .setCode(checker, 0, 0, module.len() as u32, other_bytes.into())
        .get()?;
    assert_ne!(code_of_checker().codeHash, first_code.codeHash);
    // The account let go of the first code, and the accounts service did
    // not.
    assert_eq!(holders_of(&chain, &first_code), holders);

    // EACH OWNER SIGNS WITH THE CLAIM KEPT WITH ITS KEY, and not with a
    // claim of the code the checker's account holds now.
    for (account, key, id) in [(ALICE, &owner, 841), (BOB, &second, 842)] {
        ok(push_claimed(
            &chain,
            vec![as_owner(mint(account, id))],
            vec![under_first(key)],
            &[key],
        ));
        assert_eq!(issuer_of(&chain, id), Some(account));
    }
    refused(
        push(&chain, vec![as_owner(mint(ALICE, 843))], &[&owner]),
        &no_claim(ALICE),
    );

    // A NEW OWNER NAMES THE CODE A CHECKER HOLDS NOW. The first code is
    // stored, and the chain takes a transaction signed under it: it is
    // the accounts service that refuses the key.
    let old = under_first(&third);
    refused(
        push_claimed(
            &chain,
            vec![take(CAROL, &old)],
            vec![old.clone()],
            &[&third],
        ),
        NOT_A_CHECKER,
    );
    let made = accounts::Wrapper::pack_from(ASKER).newOwned(
        account!("carolina"),
        auth_any::SERVICE,
        NewAccountMode::RequireNew,
        old.clone(),
    );
    refused(
        push_claimed(&chain, vec![made], vec![old], &[&third]),
        NOT_A_CHECKER,
    );

    // CODE THAT SAYS YES TO EVERY PROOF IS NO CHECKER. It answers the one
    // byte 01 to whatever it is called with (wat2wasm):
    // (module (import "env" "setRetval" (func $setRetval (param i32 i32)))
    //         (memory (export "memory") 1)
    //         (data (i32.const 0) "\01")
    //         (func (export "start") (param i64))
    //         (func (export "called") (param i64 i64 i64 i32 i32)
    //           (call $setRetval (i32.const 0) (i32.const 1)))
    //         (func (export "psibase_alloc") (param i32) (result i32) i32.const 1024))
    let says_yes_module: Vec<u8> = vec![
        0x00, 0x61, 0x73, 0x6d, 0x01, 0x00, 0x00, 0x00, 0x01, 0x17, 0x04, 0x60, 0x02, 0x7f, 0x7f,
        0x00, 0x60, 0x01, 0x7e, 0x00, 0x60, 0x05, 0x7e, 0x7e, 0x7e, 0x7f, 0x7f, 0x00, 0x60, 0x01,
        0x7f, 0x01, 0x7f, 0x02, 0x11, 0x01, 0x03, 0x65, 0x6e, 0x76, 0x09, 0x73, 0x65, 0x74, 0x52,
        0x65, 0x74, 0x76, 0x61, 0x6c, 0x00, 0x00, 0x03, 0x04, 0x03, 0x01, 0x02, 0x03, 0x05, 0x03,
        0x01, 0x00, 0x01, 0x07, 0x2b, 0x04, 0x06, 0x6d, 0x65, 0x6d, 0x6f, 0x72, 0x79, 0x02, 0x00,
        0x05, 0x73, 0x74, 0x61, 0x72, 0x74, 0x00, 0x01, 0x06, 0x63, 0x61, 0x6c, 0x6c, 0x65, 0x64,
        0x00, 0x02, 0x0d, 0x70, 0x73, 0x69, 0x62, 0x61, 0x73, 0x65, 0x5f, 0x61, 0x6c, 0x6c, 0x6f,
        0x63, 0x00, 0x03, 0x0a, 0x13, 0x03, 0x02, 0x00, 0x0b, 0x08, 0x00, 0x41, 0x00, 0x41, 0x01,
        0x10, 0x00, 0x0b, 0x05, 0x00, 0x41, 0x80, 0x08, 0x0b, 0x0b, 0x07, 0x01, 0x00, 0x41, 0x00,
        0x0b, 0x01, 0x01,
    ];
    let says_yes = account!("says-yes");
    chain.new_account(says_yes).unwrap();
    setcode::Wrapper::push_from(&chain, says_yes)
        .setCode(
            says_yes,
            0,
            0,
            says_yes_module.len() as u32,
            psibase::code_not_compressed(&says_yes_module).into(),
        )
        .get()?;
    let under_yes = Claim {
        verifier: chain
            .code_hash_of(says_yes)
            .expect("the account holds code"),
        rawData: public(&third).into(),
    };
    refused(
        push_claimed(
            &chain,
            vec![take(CAROL, &under_yes)],
            vec![under_yes.clone()],
            &[&third],
        ),
        NOT_A_CHECKER,
    );
    assert_eq!(owner_of(&chain, CAROL), NOBODY);
    assert_eq!(owner_of(&chain, account!("carolina")), NOBODY);

    ok(push(
        &chain,
        vec![take(CAROL, &claim(&chain, &third))],
        &[&third],
    ));
    assert_eq!(owner_of(&chain, CAROL), owned_by(&chain, &third, 1));
    Ok(())
}

/// What an owner is refused with for a sub-account.
fn takes_none(sub: AccountNumber) -> String {
    format!("{sub} is a sub-account: it takes no owner")
}

/// Alice with her key, and a sub-account of hers under `auth-any`: its
/// own auth service lets anything through that is sent as it.
fn alice_and_her_sub_account(chain: &Chain) -> (SigningKey, AccountNumber) {
    let [a, ..] = four_keyed(chain);
    let sub = account!("alice+1");
    ok(push(
        chain,
        vec![accounts::Wrapper::pack_from(ALICE).newAccount(
            sub,
            auth_any::SERVICE,
            NewAccountMode::RequireNew,
        )],
        &[&a],
    ));
    (a, sub)
}

/// `action` run as its sender by alice, the sender's base account.
fn by_its_base(action: Action) -> Action {
    transact::Wrapper::pack_from(ALICE).runAs(action, vec![])
}

// A SUB-ACCOUNT TAKES NO OWNER, SENT AS ITSELF. Its own auth service lets
// `claimOwner` through, and the accounts service refuses it. So it has no
// owner and no owner's entry: `asOwner` sent as it is refused as for any
// account with no owner. FAULT: a sub-account takes an owner (what a
// sub-account is linked to for its sign-in lets `claimOwner` through with
// a key of its own, and that key then acts as the sub-account through the
// owner's entry whatever its base account does, which has no action that
// removes an owner).
#[psibase::test_case(packages("MultiAuth", "TestDefiner", "AuthSig", "AuthDelegate", "Nft"))]
fn a_sub_account_takes_no_owner(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let (_, sub) = alice_and_her_sub_account(&chain);
    let owner = owner_key();
    let take = accounts::Wrapper::pack_from(sub).claimOwner(claim(&chain, &owner));

    refused(push(&chain, vec![take], &[&owner]), &takes_none(sub));
    assert_eq!(owner_of(&chain, sub), NOBODY);
    refused(
        push(&chain, vec![as_owner(mint(sub, 851))], &[&owner]),
        &format!("{sub} has no owner"),
    );
    assert_eq!(issuer_of(&chain, 851), None);
    // What is sent as it is its own auth service's to allow, as ever.
    ok(push(&chain, vec![mint(sub, 851)], &[]));
    Ok(())
}

// A SUB-ACCOUNT IS GIVEN NO OWNER BY ITS BASE ACCOUNT: alice runs
// `claimOwner` as her sub-account (`transact::runAs`), with her key and
// the key that is to be the owner, and it is refused as the sub-account's
// own send is. FAULT: the refusal is for the sub-account's own send only,
// and whoever sends as the base account gives the sub-account an owner.
#[psibase::test_case(packages("MultiAuth", "TestDefiner", "AuthSig", "AuthDelegate", "Nft"))]
fn a_sub_account_is_given_no_owner_by_its_base_account(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let (a, sub) = alice_and_her_sub_account(&chain);
    let owner = owner_key();
    let take = accounts::Wrapper::pack_from(sub).claimOwner(claim(&chain, &owner));

    refused(
        push(&chain, vec![by_its_base(take)], &[&a, &owner]),
        &takes_none(sub),
    );
    assert_eq!(owner_of(&chain, sub), NOBODY);
    Ok(())
}

// A SUB-ACCOUNT IS NOT MADE WITH AN OWNER: `newOwned` for a sub-account's
// name is refused to its base account, which makes it with `newAccount`,
// and nothing is made. FAULT: a sub-account that takes no owner is made
// with one.
#[psibase::test_case(packages("MultiAuth", "TestDefiner", "AuthSig", "AuthDelegate", "Nft"))]
fn a_sub_account_is_not_made_with_an_owner(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let (a, _) = alice_and_her_sub_account(&chain);
    let owner = owner_key();
    let unmade = account!("alice+2");
    let make = |with_owner: bool| {
        let as_alice = accounts::Wrapper::pack_from(ALICE);
        let mode = NewAccountMode::RequireNew;
        if with_owner {
            as_alice.newOwned(unmade, auth_any::SERVICE, mode, claim(&chain, &owner))
        } else {
            as_alice.newAccount(unmade, auth_any::SERVICE, mode)
        }
    };
    let exists = || {
        accounts::Wrapper::push_from(&chain, ASKER)
            .getAccount(unmade)
            .get()
            .unwrap()
            .is_some()
    };

    refused(
        push(&chain, vec![make(true)], &[&a, &owner]),
        &takes_none(unmade),
    );
    assert!(!exists());
    assert_eq!(owner_of(&chain, unmade), NOBODY);
    ok(push(&chain, vec![make(false)], &[&a]));
    assert!(exists());
    Ok(())
}

// A BASE ACCOUNT RUNS AN ACTION AS ITS SUB-ACCOUNT AS IT DID: alice, by
// `transact::runAs` with her own key, and no auth service is asked about
// the sub-account. And the owner of the base account acts for the
// sub-account through the base account: `asOwner` of that `runAs`, signed
// by the owner's key alone, with no auth service asked at all. FAULT: the
// rule that a sub-account takes no owner changes what its base account
// does as it; or the words of that rule are not so (the base account's
// owner has no road to the sub-account).
#[psibase::test_case(packages("MultiAuth", "TestDefiner", "AuthSig", "AuthDelegate", "Nft"))]
fn a_base_account_runs_as_its_sub_account_as_before(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let (a, sub) = alice_and_her_sub_account(&chain);
    let owner = owner_key();

    let trace = push(&chain, vec![by_its_base(mint(sub, 861))], &[&a]);
    assert_eq!(trace.error_text(), None);
    assert_eq!(asked(&trace), 1);
    assert_eq!(issuer_of(&chain, 861), Some(sub));
    refused(
        push(&chain, vec![by_its_base(mint(sub, 862))], &[&owner]),
        &no_authority(ALICE),
    );

    take_owner(&chain, ALICE, &a, &owner);
    let trace = push(
        &chain,
        vec![as_owner(by_its_base(mint(sub, 862)))],
        &[&owner],
    );
    assert_eq!(trace.error_text(), None);
    assert_eq!(asked(&trace), 0);
    assert_eq!(issuer_of(&chain, 862), Some(sub));
    Ok(())
}
