# accounts

{{#cpp-doc ::SystemService::Accounts}}
{{#cpp-doc ::SystemService::AccountsStatus}}
{{#cpp-doc ::SystemService::Account}}

## The guest account

Every chain has an account named `guest` that nobody can authorize. It exists so that a visitor who is not signed in can be presented to apps as an account, and an app always has a current user. (Presenting visitors that way is the wallet's part and is not described here.)

`guest` is an ordinary account: it is in the account table like any other, and no service, and nothing in the node, looks at the name. What makes it nobody's account is its auth service alone, `auth-none`, which refuses every authorization. It has no keys, so there is no key that somebody could turn out to hold, and nothing to recover.

So a transaction from `guest` is refused for lack of authorization, whatever it is signed with. That includes `accounts::setAuthServ`: the account cannot be moved to another auth service, because moving it would have to be authorized by the account. It includes `accounts::claimOwner` as well: `guest` has no [owner](#an-accounts-owner) and can take none, so nothing is done as it through an owner's entry either. As a recipient it is like any other account: what is sent to it is held by an account that nobody controls. A token credit, for example, stays a pending credit that the sender can still take back, because the account can never accept it.

## An account's owner

An account has an auth service, which decides day by day whether an action is sent as the account: with the account's key, with the approvals of its members, or however that service decides. (A sub-account that the account lets act as it sends as the account too, signed with the sub-account's own keys, what the account's auth service says the account's own word is enough for: "A sub-account that acts as the account", below.) An account may also have an OWNER, which this service keeps. The owner is a key. It is not asked day by day. It can act as the account without the account's auth service being asked, and so it can replace an auth service that refuses, or whose keys are lost.

The Rust build of this service has it. The C++ build does not yet (`doc/consensus/cpp-follows.md`).

**What is kept.** For an account that has an owner: the owner and a count, `ownerSequence`. The owner is a key as a transaction's claim carries it: the hash of the code that checks keys of its type, all 32 bytes, and the bytes of the key. `ownerSequence` is 1 with the account's first owner and one more at every change of owner. An account that never had an owner has no owner and the count 0. `accounts::ownerOf(account)` answers both, to anybody.

**How an account gets an owner.**

| Action | Who sends it | What it does |
| --- | --- | --- |
| `newOwned(name, authService, mode, owner)` | whoever may send `newAccount` for that name | makes the account, as `newAccount` does, with `owner` as its owner |
| `claimOwner(owner)` | the account, under its auth service, as a change of who controls it | an account with no owner takes `owner`, at once |

In both, the transaction must carry the claim of the owner's key and so be signed with it: a key becomes an owner only in a transaction it signs. `newOwned` leaves an account that exists as it is, its owner too; with `matchExisting` it is refused unless the account's owner is this key. `claimOwner` is refused for an account that has an owner.

**Taking an owner is a change of who controls the account.** The owner's key replaces the account's auth service, so whoever may send `claimOwner` as the account may take the whole account. An auth service that asks more for `accounts::setAuthServ` than for an ordinary action therefore asks the same for `accounts::claimOwner`: `auth-sig` asks the account's owner key (its active key is refused), and `auth-multi` asks the approvals of its control rule. A consent that can match `claimOwner` (the allowed actions of `transact::runAs`) is a consent to a change of control for both. This service does not know another service's tiers: an auth service that has tiers names `claimOwner` wherever it names `setAuthServ`.

**An owner, once set, stays.** No action changes an owner or removes one yet, and `ownerSequence` stays 1: both come with recovery. So whoever may send a change of control as an account at one moment can leave a key of their own as its owner, and no later change of the account's keys or of its auth service removes that key. Those are: whoever holds the owner key of an account under `auth-sig`; code the account runs, which the active key of an account under `auth-sig` can give it ([gofractally/psibase#3643](https://github.com/gofractally/psibase/issues/3643)); whoever decides for an account under `auth-delg`, before handing it on with `auth-delg::setOwner`; anybody, for an account under `auth-any`; and the producers that agree, for an account the producers decide for. Nothing shows an account its owner yet: `ownerOf` answers and the `OwnerChanged` event is sent, and no page reads either.

**The code an owner's key is checked by.** The 32 bytes of the owner's claim must be the hash of the code that a verifier allowed for the key's type holds when the owner is set. Any other hash is refused: a claim on a transaction may name any stored code, and a key kept under code that is no checker would be an owner anybody signs as. This service holds that code from then on (`setcode::holdCode`). It stays stored when the verifier's account is given other code, and the owner goes on signing with a claim of the hash kept with its key. The service is one holder of a code however many owners are under it, and gives no hold back: none of its actions changes or removes an owner.

**A sub-account takes no owner.** `claimOwner` sent as a sub-account is refused, whoever is behind the send: the sub-account under its own auth service, or its base account through `transact::runAs`. `newOwned` for a sub-account's name is refused too (`<account> is a sub-account: it takes no owner; its parent's owner acts through the parent`). So a sub-account has no owner's entry: `asOwner` sent as it is refused as for any account with no owner. (One that its base account lets act as it is refused before that, in other words: no action of `transact` is run on a send of such a sub-account, below.) Its base account runs actions as it through `transact::runAs` as it did, and the owner of the base account acts for it through the base account: `asOwner(transact::runAs(..))`. Not for a held sub-account: `runAs` then asks who decides for it, and that is this service, which says no.

Neither action moves the account's `authSequence`: who signs in as the account day by day is as it was. A change of auth service by the owner, `asOwner(accounts::setAuthServ(..))`, moves it, because `setAuthServ` moves it whoever sends it.

**How the owner acts.** Through `transact::asOwner(action)`, an action of the account whose `action` is sent as the same account. `transact` does not ask the account's auth service about it. It asks this service (`ownerAuth`), which refuses unless the account has an owner and the transaction carries the owner's claim, the same 32 bytes and the same key. It is refused wherever a service calls it: it is only an action of a transaction itself. The owner of an account replaces its auth service with `asOwner(accounts::setAuthServ(..))`; that leaves the owner as it is. Where the account runs code, the owner replaces or removes that code in the same transaction, `asOwner(setcode::setCode(..))`: code an account runs acts as the account with no auth service asked, so code that was given to the account under the old auth service can set the auth service again. The owner also writes the record of the auth service it moves the account to, in the same transaction and before the move: a record the account left there, or one written there while others controlled the account, is in force again otherwise. For `auth-sig` that is `asOwner(auth-sig::setKeys(..))`, which replaces the record kept there, keys and recovery partner, and erases its recovery requests. `setKeys` refuses an account that is under `auth-sig` now, so the owner of an account that never left it sends three actions in one transaction, each through `asOwner`: `accounts::setAuthServ("auth-any")`, `auth-sig::setKeys(..)`, `accounts::setAuthServ("auth-sig")`. Where the account cannot write the record of the service it moves to, the owner's transaction is refused when it tries, and the owner moves the account to a service whose record it can write. That is so at `auth-dyn` for an account that has a management there, which its manager alone changes (`set_mgmt`), and at `auth-multi` for a record that names a definer: `setRecord` is refused, and the definer alone changes it (`setDefiner`).

A service learns from `transact::callFrame` whether the action running in it is the action of an owner's entry, and for which account.

**A sub-account that acts as the account.** An account lets one of its sub-accounts act as it with `setActAs(sub, true, ..)`. An action of a transaction that this sub-account sends is then run with the account as its sender, where the sub-account's auth service says yes to it and the account's auth service says that the account's own word is enough for it; and never an action of this service, or of a service that can itself act as another account (`transact`, `setcode`, `staged-tx`). So such a sub-account takes no owner for the account, reaches no owner's entry and gives the account no code. To give that leave, the sub-account's auth service is asked whether it takes it (`canActAsSys`); no auth service of this tree answers that yet, so the leave is given only to a sub-account under an auth service that does.

The owner gives that leave through the entry too, `asOwner(accounts::setActAs(sub, true, ..))`: the account's auth service is not asked, as for every action of the entry, and the SUB-ACCOUNT's auth service still is, as it is when the account sends the action itself. The owner ends it for one sub-account with `asOwner(accounts::setActAs(sub, false, ..))`, and for every sub-account of the account at once with `asOwner(accounts::signOut())` or `asOwner(accounts::setAuthServ(..))`. The leave ends wherever the account's own `authSequence` moves: besides those two, at a change of the code the account runs (`setcode::setCode`, which the owner sends through the entry as well) and at `accounts::incAuthSeq` by the account's auth service. Taking an owner ends none: `claimOwner` and `newOwned` move no number, and a sub-account that acted as the account before it had an owner goes on acting as it.

**While an account is held** (`freeze`) nothing is sent as it, through the owner's entry either, and it takes no owner: `claimOwner` is refused whoever calls, the account's own code too. Who its owner is can still be read. That hold is this service's own, and only this service's account, `accounts`, sets it. An auth service's own states are not asked by the owner's entry: `auth-sig::pause` and `auth-sig::freeze` stop what is sent under `auth-sig` and do not stop `asOwner`.

**A hold does not stop code the account runs.** What a hold stops is what is sent AS the account: an action of a transaction and an action another account runs as it through `transact::runAs` (both ask who decides for the account, which for a held account is this service, and it says no), and the owner's entry (`ownerAuth` refuses a held account). Nobody reads the hold of the account an action is sent TO: neither `transact` nor the node does, so the code a held account runs still runs when another account calls it, and what that code calls is called as the account, with no auth service asked. And a held SUB-ACCOUNT can still be given code: its base account authorises it (`setcode::authCode`, then `setcode::setCode`), and so does the owner of the base account through the entry; `setcode` reads no hold. That change of code moves the held sub-account's `authSequence`, and takes from it the leave to act as its base account if it had it (`setActAs`), as every change of an account's code does.

**What is told.** Each change of an account's owner is stored as the history event `ownerChanged(account, ownerSequence, owner, cause)` and sent to the account's own connections as the UI event `OwnerChanged`, with the same members. `cause` is 0 where the account was made with the owner and 1 where it took the owner.

### How it is created

By the package that carries this service, `AccountsService`, which every chain has. Its `postinstall.json` sends, after `accounts::init`:

`accounts::newAccount("guest", "auth-none", matchExisting)`, sent by `accounts`, the one account that may create a name this short.

The package depends on `AuthNone`, so the auth service is there. The action may be repeated, and is at every upgrade of the package: it does nothing if `guest` exists and uses `auth-none`, and fails, and the installation with it, if `guest` exists with any other auth service. On a new chain nobody can have taken the name first: the action runs while the chain boots, and an ordinary account cannot create a name of 5 characters.

To check a running chain:

```sh
curl -sS -H 'Content-Type: application/graphql' \
  -d '{ getAccount(accountName: "guest") { accountNum authService } }' \
  https://accounts.NETWORK/graphql
```

must report `"authService": "auth-none"`.

What this does not cover: the accounts that govern the chain can rewrite anything. Whoever controls `root` can replace the code of `auth-none` or `accounts`. That is true of every account on the chain, and nothing about `guest` changes it.
