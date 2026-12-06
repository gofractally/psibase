# accounts

{{#cpp-doc ::SystemService::Accounts}}
{{#cpp-doc ::SystemService::AccountsStatus}}
{{#cpp-doc ::SystemService::Account}}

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
