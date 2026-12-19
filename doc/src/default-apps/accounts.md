# accounts

{{#cpp-doc ::SystemService::Accounts}}
{{#cpp-doc ::SystemService::AccountsStatus}}
{{#cpp-doc ::SystemService::Account}}

## The owner of an account

An account has one auth service, its manager. Whatever is sent as the account is authorized by the manager: its actions, its code, `transact::runAs`, its settings, and `setAuthServ`, which replaces the manager itself.

An account may also have an owner: another account that holds its ownership. The owner has one privilege, and the manager has one limit:

- Only the owner changes who the owner is. Where an owner is set, `offerOwner` and `withdrawOffer` sent as the account are refused, whether the manager authorized them or the account's own code sent them.
- The owner replaces the account's manager with `setManagerOf(account, authService)`.

The owner acts as itself. Its actions are sent by the owner's account and authorized by the owner's own auth service, as any other action of that account is. Nothing is sent as the owned account on the owner's word: to do something as the account, the owner first makes an auth service that answers to it the account's manager, and then acts as the account through that manager. Those are two transactions' worth of steps, and the first one is visible on the account (its auth service and its auth sequence change).

An account with no owner is its own: its manager names the first owner with `offerOwner`.

### Moving an ownership

| Action | Sent by | Effect |
| --- | --- | --- |
| `offerOwner(account, to)` | the owner, or the account while it has no owner | records the offer; replaces an offer that stood |
| `acceptOwner(account)` | the account the offer names | the offer's receiver is the owner from here on |
| `declineOwner(account)` | the account the offer names | removes the offer |
| `withdrawOffer(account)` | the owner, or the account while it has no owner | removes the offer |

Nothing changes until the receiver accepts.

An offer is its giver's of the moment it was made. It is kept with the giver's auth sequence, and it is void once that has changed: the giver's keys or its auth service were replaced, or the giver was frozen. `acceptOwner` refuses a void offer; the giver, as it is now, makes it again. So whoever could send as the giver once leaves nothing that is taken later.

The ownership of a frozen account does not move: `acceptOwner` is refused while the account, or the giver of the offer, is frozen. A frozen account's owner may still offer its ownership, and the offer is taken once the account is unfrozen. An ownership offered to the account itself and accepted by it leaves the account with no owner. An ownership is never dropped any other way: an owner that can no longer act leaves the account with its manager and with nothing else changed.

`getOwner(account)` and `getOwnerOffer(account)` report the owner and the offer that stands.

Auth services that keep a stronger level for changes of control count `offerOwner` and `setManagerOf` at that level: `auth-sig` asks for the owner key, `auth-multi` for the `control` number of approvals. That is the level of the account that sends them, so it covers both an account offering its own ownership and an owner acting on an account it owns. `acceptOwner` is an ordinary action.

A frozen account's manager is not replaced by its owner, and its manager comes back, when it is unfrozen, under the owner it had.

### Events

Two UI events, each delivered to the account, the owner before and the receiver:

- `OwnerOffered { account, holder, to }` when an offer is recorded.
- `OwnerSet { account, previous, holder }` when an offer is accepted. `previous` and `holder` are the account itself where it had, or now has, no owner.

## The guest account

Every chain has an account named `guest` that nobody can authorize. It exists so that a visitor who is not signed in can be presented to apps as an account, and an app always has a current user. (Presenting visitors that way is the wallet's part and is not described here.)

`guest` is an ordinary account: it is in the account table like any other, and no service, and nothing in the node, looks at the name. What makes it nobody's account is its auth service alone, `auth-none`, which refuses every authorization. It has no keys, so there is no key that somebody could turn out to hold, and nothing to recover.

So a transaction from `guest` is refused for lack of authorization, whatever it is signed with. That includes `accounts::setAuthServ`: the account cannot be moved to another auth service, because moving it would have to be authorized by the account. As a recipient it is like any other account: what is sent to it is held by an account that nobody controls. A token credit, for example, stays a pending credit that the sender can still take back, because the account can never accept it.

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
