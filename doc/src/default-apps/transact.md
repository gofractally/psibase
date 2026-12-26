# transact

## HTTP Endpoints

### Push transaction

`POST /push_transaction` pushes a transaction. The user must pack the transaction as [PSSZ](https://github.com/gofractally/psio/blob/main/docs/pssz-spec.md) and pass in the binary as the request body. The `Content-Type` of the request body should be `application/octet-stream`.

#### The level a push is answered at

The `/push_transaction` endpoint takes a `wait_for` query parameter that says when the reply is sent:

| `wait_for` | Answered when | The reply says |
|---|---|---|
| `none` | the push is accepted | the transaction id. Nothing was tried. |
| `speculative` | the trial run against the last published state finishes | the trial's trace and the head it ran against. The transaction is **not applied** and no block is named. |
| `block` | a block containing the transaction is published | the trace of the real application and the block's number and id. A query sent now reads that block: use its number as the query's minimum block (`Psibase-At-Least-Block`). The block may still be forked out. |
| `final` (default) | that block is irreversible | the same, naming the block the transaction is in. |

A trial that fails ends a wait at any level at once. A transaction that passes its trial and fails when a block applies it is answered with the block's error. A transaction that is in no block when its expiration passes is answered as expired.

#### The reply

Once the transaction is accepted the status is 200 and the body is a `PushReply`, as JSON (`application/json`) or PSSZ (`application/octet-stream`); the `Accept` header chooses. Read `outcome`, not the status.

```json
{
    "level": "block",            // none | speculative | block | final
    "outcome": "ok",             // ok | trial_failed | failed | expired
    "id": "...",                 // the transaction id, hex
    "head": null,                // speculative: {"number", "id"} of the head the trial ran against
    "block": {"number": 61, "id": "..."},  // block, final: the block the transaction is in
    "trace": {"actionTraces": [...], "error": null},
    "error": null                // plain words when outcome is not ok
}
```

`outcome` is `ok` when `level` was reached. Otherwise `level` was not reached: `trial_failed` (level `speculative`), `failed` in a block or `expired` (level `block`).

The node itself may end a held request with status 503 and `{"outcome": "lost", "error": "..."}` (the block the reply spoke of was never published) or `{"outcome": "wait_ended", "error": "..."}` (the node is stopping). In both cases the transaction may still be applied; pushing the same bytes again tells.

A request that is refused before the transaction is accepted (malformed, too large, an unknown `wait_for`) has a 4xx or 5xx status and words.

The full contract is `packages/system/Transact/PUSH-LEVELS.md`.

### Login

`POST /login` takes a packed transaction with a single action of the form `user => service::loginSys(root host)`. The transaction must have the `do_not_broadcast_flag` set. The action will not be executed and does not need to exist on the target service. The response is JSON containing a bearer token that can be used for query requests.

| Field        | Type   | Notes     |
| ------------ | ------ | --------- |
| access_token | String | The token |
| token_type   | String | "bearer"  |

The token can be submitted either in an `Authorization` header or in a cookie named `__Host-SESSION`.

#### What ends a sign-in

A token that names an account is good for 30 days at most. It is a sign-in no longer

- once it was given up (`POST /logout`), or
- once the account's authority has changed since the token was made
  (https://github.com/gofractally/psibase/issues/2817).

The second is one comparison, made each time a token is looked up (`r-transact`: `getSession`,
`getUser`). A token carries the `authSequence` of its account's row in the accounts service, as
the row had it when the token was made. The token is the account only while the row has that
same number. It is not a test of "behind": any other number ends it.

| The account's row | The token's number | The token is |
| ----------------- | ------------------ | ------------ |
| there             | the row's number   | the account  |
| there             | another, or none   | nobody       |
| not there         | none               | the account  |
| not there         | a number           | nobody       |

The third line is for a service of the node that has no account on the chain (`x-admin`): the
accounts service refuses a new name that begins `x-` to every sender but itself, so such a name
has no row, and the tokens made for it carry no number. A guest's token names no account and is
not compared. The rule is the same for every token that names an account, whichever header or
cookie brings it.

A token made before this rule carries no number, so it is nobody: the person signs in once more.

A request that needs no sign-in and comes with a token that has ended is answered as it is with
no token. A request that needs a sign-in is answered `401`, as it is with no token.

**Who is shown a token.** No app's service: the HTTP server service takes the authentication
headers and cookies off a request before any service is asked (`stripAuthenticationHeaders`)
and tells the service the account instead. `/common/...` on every host is answered by
`common-api`, never by the host's own service. So the doors that take a token as a VALUE are
`common-api`'s, and each asks the same lookup of it: at `/common/set-host-cookie` a token that
has ended is refused as any value that is no session (`403`, "Not a session of this network",
for the cookie `SESSION` with a max age above 0). Removing that cookie needs no session.

**What moves the number.** The rule of thumb: whatever makes a NEW sign-in under the old keys
refused also ends the sign-ins made before.

| The account's auth service  | What ends the account's sign-ins                                |
| --------------------------- | --------------------------------------------------------------- |
| any                         | `accounts::setAuthServ`, also to the same service; a freeze or  |
|                             | an unfreeze of the account by the accounts service              |
| `auth-sig`                  | a replaced key (`setActive`; a change of the owner key, when it |
|                             | is requested; the keys a recovery partner installs); `freeze`;  |
|                             | a pause, by `pause` or by the request of any change             |
| `auth-delg`                 | `setOwner`                                                      |
| `auth-rcovr`                | `setKey`                                                        |
| `auth-multi`                | a change of the shared account's record: its members, how many  |
|                             | of them are needed                                              |
| `auth-any`                  | nothing: the account has no key                                 |
| `auth-dyn`, `union-vote`    | nothing to end: no sign-in is taken for such an account         |

A change of the owner key that takes effect by time is counted twice: when it is requested, and
again when the first action of `auth-sig` that loads the account's record sees it in effect
(one of the account's own control actions, or `refresh`, which anybody may send). No action runs
at the moment the change takes effect, so the second count can come later than that moment. A
sign-in made under the new keys in between ends at the second count. Known, and left as it is:
the cost is one more sign-in.

An acceptance of a staged transaction rests on the same number (`staged-tx`), so a freeze or a
pause of an `auth-sig` account also ends the acceptances that account gave before it.

**What does not end a sign-in.** A token rests on the number of the account it names and on no
other account's:

- An account of `auth-delg` signs in under its OWNER's keys. When the owner's keys change,
  the owned account's number does not move: a sign-in of the owned account made under the owner's
  old keys goes on, for up to 30 days, until the owned account is given another owner or another
  auth service.
- An account of `auth-multi` is entered by enough of its MEMBERS. A member that is an account
  answers with that account's own keys: when its keys change, the shared account's number does
  not move, and a sign-in of the shared account made under the member's old keys goes on. (A
  member that is a key is part of the shared account's record: replacing it moves the number.)
- The producers' two accounts (`prods-weak`, `prods-strong`) are entered by enough of the
  producers, each with its own account's keys. A change of the producers, or of a producer's
  keys, does not move the number of either account.
- The open socket of `x-events`: the account is taken from the token once, when the socket is
  opened or the token is sent on it. What was subscribed then goes on being delivered after the
  token has ended, until the socket closes. (Queries sent over the socket are checked each time.)
- An open connection between two nodes (`x-peers`): the token is looked at once, when the
  connection is made.

{{#cpp-doc ::SystemService::Transact}}
{{#cpp-doc ::SystemService::AuthInterface}}
