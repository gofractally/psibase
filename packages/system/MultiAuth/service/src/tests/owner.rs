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
use psibase::services::accounts::{NewAccountMode, Owner, Ownership, OWNER_CLAIMED, OWNER_CREATED};
use psibase::services::transact::CallFrame;
use t_definer::Relayed;

/// A second account that runs the test service's code.
const RELAY: AccountNumber = account!("t-relay");

const NOBODY: Ownership = Ownership {
    owner: None,
    ownerSequence: 0,
};

/// What a key that did not sign is refused with as an owner.
const NOT_SIGNED: &str = "the owner's key is not among the claims of the transaction";
/// What the owner's entry is refused with anywhere but in a transaction's
/// own list of actions.
const NOT_CALLED: &str = "asOwner is an action of a transaction itself";

/// The owner's key of these tests: no account's manager has it.
fn owner_key() -> SigningKey {
    key(9)
}

fn owner_of(chain: &Chain, account: AccountNumber) -> Ownership {
    accounts::Wrapper::push_from(chain, ASKER)
        .ownerOf(account)
        .get()
        .unwrap()
}

fn owned_by(chain: &Chain, key: &SigningKey, sequence: u64) -> Ownership {
    Ownership {
        owner: Some(Owner::Key(claim(chain, key))),
        ownerSequence: sequence,
    }
}

/// What the owner's entry of `account` is refused with while the
/// transaction does not carry the owner's claim.
fn no_claim(account: AccountNumber) -> String {
    format!("the transaction does not carry the claim of the owner's key of {account}")
}

/// `action` through the owner's entry of its sender.
fn as_owner(action: Action) -> Action {
    transact::Wrapper::pack_from(action.sender).asOwner(action)
}

/// `account`, which has no owner, takes `key` as its owner: signed by its
/// manager's key and by `key`.
fn take_owner(chain: &Chain, account: AccountNumber, manager: &SigningKey, key: &SigningKey) {
    ok(push(
        chain,
        vec![accounts::Wrapper::pack_from(account).claimOwner(claim(chain, key))],
        &[manager, key],
    ));
}

/// What action `index` of a transaction returned, packed.
#[track_caller]
fn returned(trace: &TransactionTrace, index: usize) -> Vec<u8> {
    assert_eq!(trace.error_text(), None);
    let root = trace.action_traces.last().expect("the transaction ran");
    let mut results: Vec<Vec<u8>> = psio::from_pssz(&root.raw_retval).unwrap();
    results.swap_remove(index)
}

/// What the action the owner's entry ran returned, where the entry is
/// action `index` of a transaction: the entry returns those bytes.
#[track_caller]
fn returned_inside(trace: &TransactionTrace, index: usize) -> Vec<u8> {
    psio::from_pssz(&returned(trace, index)).unwrap()
}

fn frame_in(bytes: &[u8]) -> CallFrame {
    psio::from_pssz(bytes).unwrap()
}

fn relayed_in(bytes: &[u8]) -> (CallFrame, CallFrame) {
    let relayed: Relayed = psio::from_pssz(bytes).unwrap();
    (frame_in(&relayed.returned), relayed.after)
}

/// The module `service` runs.
fn module_of(chain: &Chain, service: AccountNumber) -> Vec<u8> {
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
        "asOwner",
        "callFrame",
        "watchCheck",
        "seenInCheck",
        "frame",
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
    // account.
    let row = |account: AccountNumber| {
        let key = psio::to_key(&(accounts::SERVICE, 2u16, 0u8, account));
        chain.kv_get_bytes(DbId::Service, &key)
    };
    let kept = (ALICE, 1u64, Owner::Key(claim(&chain, &owner)));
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

// A HELD ACCOUNT HAS NO OWNER'S ENTRY, and takes no owner by a
// transaction: while the accounts service holds an account
// (`accounts::freeze`) nothing is done as it, by its owner either. Who
// its owner is can still be read, and the release gives the entry back.
// FAULT: the hold stops the manager and not the owner (a held account is
// emptied through its owner's entry).
#[psibase::test_case(packages("MultiAuth", "TestDefiner", "AuthSig", "AuthDelegate", "Nft"))]
fn a_held_account_has_no_owners_entry(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let [a, b, ..] = four_keyed(&chain);
    let owner = owner_key();
    take_owner(&chain, ALICE, &a, &owner);
    let accounts_service = || accounts::Wrapper::pack_from(accounts::SERVICE);

    ok(push(
        &chain,
        vec![accounts_service().freeze(vec![ALICE, BOB], None)],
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

    ok(push(
        &chain,
        vec![accounts_service().unfreeze(vec![ALICE, BOB], None)],
        &[],
    ));
    ok(push(&chain, vec![as_owner(mint(ALICE, 761))], &[&owner]));
    assert_eq!(issuer_of(&chain, 761), Some(ALICE));
    take_owner(&chain, BOB, &b, &owner);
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
