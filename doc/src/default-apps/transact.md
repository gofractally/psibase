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
`lookupSession`, `getUser`). A token carries the `authSequence` of its account's row in the
accounts service, as the row had it when the token was made. The token is the account only while
the row has that same number. It is not a test of "behind": any other number ends it.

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

#### How the holder of a token is told that it was passed over

The status and the body of such an answer are those of a request that came with no token. What
tells the two apart is one response header, on whatever answer the request gets:

```
WWW-Authenticate: Bearer error="invalid_token"
```

To its holder it means one thing: sign in again. The node's own HTTP service (`x-http`) adds it,
last, from what the lookup said of the request (`r-transact`: `lookupSession`). No service is
shown it and none can set it: the HTTP server service refuses a service's reply that carries
`WWW-Authenticate`.

**What is said.** A value that the request carried as its bearer (`Authorization: Bearer ...`)
or in the cookie `__Host-SESSION`, that has the form of this service's token, and that was not
taken as a session:

- a token of this node that has ended: its time has run out, it was given up, its account's
  authority has changed, or it was made for another host name than the one asked;
- a token of this form that another key signed. Each node signs with a key of its own, so where
  several nodes answer for one network name, a token that one of them made is no session at the
  next (https://github.com/gofractally/psibase/issues/3382), and its holder signs in again too;
- a guest's token, by the same rule. (A change of an account's keys never ends a guest's token:
  it names no account.)
- the token that names a browser nobody is signed in on (what the cookie `__Secure-ANON` holds),
  where a request carries it as its bearer or in `__Host-SESSION`: it has the form, and it is no
  session.

**What is not said.**

- Nothing, for a request that carries no token or a good one.
- A value that has not the form: anything at all, the bearer of another service of the node (the
  file store's is hex, the admin's begins `padm.`), and a value of three parts whose middle part
  is not this service's token data.
- What the cookies that are no sign-in carry: `__Secure-VISITOR` (whom to bill) and
  `__Secure-ANON` (a browser nobody is signed in on), ended or not. Those two cookies are never
  spoken of.
- An ended cookie on a request that names another origin (an `Origin` header that is not the
  host's own). A browser sends a host's cookie with what a page of another origin asks of that
  host; such a cookie is not the visitor speaking, a good one names nobody there, and the answer
  would tell the asking page that this browser was signed in here. A bearer was attached by the
  caller itself and is said wherever the request comes from.
- A cookie behind a good bearer: the bearer answers and the cookie is not looked at.

An ended bearer beside a good cookie is served as the cookie's account, and the answer says that
the bearer was passed over.

**Never where a cache may keep the answer.** The header is this request's alone, so it is

- never on a `304`;
- never on an answer that carries `ETag`, `Last-Modified` or `Expires`;
- never on an answer that carries `CDN-Cache-Control` or `Surrogate-Control`, whatever either
  says: a store between the server and the client may keep an answer by those, whatever
  `Cache-Control` tells the client;
- never on an answer whose `Cache-Control` does not say `no-store`. Where an answer has several
  `Cache-Control` headers the last decides: a client is sent one value of a header's name, the
  last the answer has, so a `no-store` in an earlier one reaches no cache. `no-store` is said
  by a directive of its own: the word inside a quoted string of another directive
  (`ext="a, no-store, b"`) says nothing;
- and where an answer has no `Cache-Control`, the header comes with `Cache-Control: no-store`.

So a file of a site asked for with an ended token is answered header for header as it is with no
token.

**Across origins.** A page of another origin reads only the response headers an answer names in
`Access-Control-Expose-Headers`. `x-http` adds `WWW-Authenticate` to that list where it adds the
header and nowhere else, joining what the answer already names. Nobody can read an answer for
that who could not read it before.

**Which answers.** Every answer that `x-http` sends after the lookup: a chain service's, at once
or kept back (a pushed transaction that waits for its block is answered by another run than the
one that read the token, and says it all the same); a node-local service's, on the `x-` hosts;
the answer that opens a socket; `x-http`'s own redirect to the network's name and its own `404`.
Not the two answers `x-http` gives before it asks whose the request is (a host name that is none
of this node's; the redirect of a plain connection to `https`), and nothing on a node that is
not yet part of a network, where no token is looked up. And not what the node program answers
itself, in no service's name: its `500` where the run that serves a request fails, and what it
answers under `/native/` on the admin's host (`x-admin`).

A reply that already carries a `Bearer` challenge with an `error` parameter in
`WWW-Authenticate` has that challenge taken off before the answer is sent, whoever wrote it: a
node-local service, or a server behind the node's proxy (`x-proxy`). On an answer of this node
such a challenge means what is written here.

The header's value is read as a client reads it that takes the list member by member, the
members parted by commas outside quoted strings. Only the first word of a member names a
scheme. An `error` parameter that comes after `Bearer`, before another scheme is named, is
Bearer's, whatever stands between: `Bearer realm=a/b, error=...` and `Bearer x, error=...` are
taken off like `Bearer error=...`. A parameter's value names nothing, quoted or bare
(`Basic realm=bearer, error=x` is Basic's and stays).

Only that challenge goes. A header's value is a list of challenges, and what else it holds
stays as it came: a `Bearer` challenge without `error` (the admin's `Bearer realm="psibase"`),
and a challenge of another scheme (a server behind the proxy that asks for a password). A
header that held nothing else is not sent.

A client is sent one `WWW-Authenticate` header, so where the sign is due on an answer that
carries such a challenge the sign joins it in that one header, as one more challenge of its
list: `Basic realm="up", Bearer error="invalid_token"`. Where that value comes through the
proxy of another node of this kind, the `Basic` challenge is passed on, and the `Bearer error`
beside it is that node's own to give: it is there only where that node passed a token over.
Where an answer has several `WWW-Authenticate` headers the sign joins the last, and the earlier
ones do not reach the client: only the last header of a name is sent, as it was before there
was a sign.

**Beside `/common/whoami`.** For an account's token carried to its own host, the header says
nothing that `GET /common/whoami` does not (`{"account":null}`): it only comes unasked. But:

- whoami says null for a good guest token and an ended one alike;
- whoami does not exist on `x-` hosts;
- on a node where visitors must sign in, whoami is still answered (`/common/` is let through
  that gate), and says null for an ended token and for no token alike.

In each of these the header is what tells an ended sign-in from none. On a node where visitors
must sign in, any other request with an ended token is refused as one with no token is (`401`,
"sign-in required"), and that refusal carries the header.

**On the socket of `x-events`** there is no response header. A socket is somebody by a `token`
message and by nothing else: nothing of the request that opens it is read for who it is, neither
a cookie nor an `Authorization` header, so a socket that reads as an account keeps that
account's token. The holder is told in one of two ways, with the same word, `invalid_token`:

- The token a socket keeps is looked at again each time the socket sends a message that brings
  no token of its own and asks a subscription or a query. One that is no longer a session closes
  the socket with a close code of its own, `4401`, and the reason `invalid_token`; nothing of
  the message is applied, and the query is not answered as nobody first. The client signs in
  again and opens a new socket. A message that only unsubscribes is applied without a look.
- A message that brings a `token` whose value is no session is refused whole. Nothing of it is
  applied: the socket keeps whom it was signed in as and what it was subscribed to, and no
  subscription is made. Where the message asks a query, the query is answered in the ordinary
  answer frame, under its own number, with status `401` and the body `invalid_token`, and the
  socket stays open. Where it asks none, the socket is closed, `4401` and `invalid_token`.

The second is for a page whose apps share one socket: each app's own token comes with that
app's query, and one app's ended token is not to close the feed of the others. That app signs
in again and asks again on the same socket.

**Who is shown a token.** No app's service: the HTTP server service takes the authentication
headers and cookies off a request before any service is asked (`stripAuthenticationHeaders`)
and tells the service the account instead. `/common/...` on every host is answered by
`common-api`, never by the host's own service. So the doors that take a token as a VALUE are
`common-api`'s. Two of them ask the same lookup of it before they set anything. At
`/common/set-host-cookie` a token that has ended is refused as any value that is no session
(`403`, "Not a session of this network", for the cookie `SESSION` with a max age above 0). At
`/common/enter`, where the form switches the account a host is entered as (`mode=switch`), it is
refused as any value that is no account's session (`403`, "Not an account's session"). The other
forms posted to `/common/enter`, and `/common/accept-session`, ask nothing: they set the cookies
from any value that has a token's form. A token that has ended signs nobody in that way, since
the cookie is looked up at every request that carries it afterwards. Removing the session cookie
needs no session.

Whatever the token, those three doors also look at the HOST they are asked at, before they set
a session there. A host of the node's own services other than `x-admin`'s takes none (`403`,
"No session is set at a host of the node's own services"), and neither does a host that
reaches the doors and whose name no account holds (`404`, "No account holds this host's name";
see [common-api](common-api.md#account-exists), which also names the hosts that do not reach
them).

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
- What an open socket of `x-events` subscribed to before, while the socket keeps it. A
  subscription reads as the account it was made under, and the token it was made under is not
  looked at again for its sake: what was subscribed then goes on being delivered after the
  token has ended (https://github.com/gofractally/psibase/issues/3381). The socket is closed
  where it next asks a subscription or a query WITHOUT a token of its own, as said above. The
  earlier subscriptions stay, with no look, where the socket afterwards only listens; brings
  its tokens only WITH a query, a subscription or an unsubscribe (a query or a subscription
  then reads as its own token's account, and what the socket had stays the old account's);
  sends each query with a token of its own that has ended (answered `401`, the socket stays
  open); or only unsubscribes from other services. None of these makes anything new in the old
  account's name. They END where the socket is sent a token ALONE, a message with nothing else
  in it (no query, no subscription and no unsubscribe), that makes it somebody else: the empty
  token (signed out) or another account's. That message drops everything the socket was
  subscribed to. A token that comes with an unsubscribe removes what the message names and
  nothing more, and a token that comes alone and is of the same account drops nothing.
- An open connection between two nodes (`x-peers`): the token is looked at once, when the
  connection is made.

## The billing service

A chain needs no billing service, and starts with none. Transact names no billing service in
its code: it calls the account its row names (`setBillingService`, sent by the account
`transact` alone, which on a booted chain answers to the producers), and calls nobody where no
row is: not in a transaction, and nothing is asked of `cpu-limit`. The
null account says none, in what is set and in what `getBillingService` answers: set, it takes
the row away. What a billing service is called with, each call's arguments, and the start
action every billing service answers are listed in one place, the head of
`rust/psibase/src/services/virtual_server.rs`: a billing service is written against that list,
with no change to Transact.

What a billing service stores in any call of the interface is the system's own: no account is
charged for it. Three of the calls are made before a transaction's first action has returned
(`prestartTx`, `setBillableAcc`, `useNetSys`); what the service stores in them is taken out
of what that action is told to have stored and told with the system's bytes of the
settlement.

### A billing service cannot stop the chain

A billing service is a network's own code, and a call that fails takes with it the
transaction it is made in. Two transactions therefore call no billing service at all
(https://github.com/gofractally/psibase/issues/3478), each known by its form alone:

- **The node's own transaction at a block's start.** If it fails there is no block, so
  nothing of a network's code is called in it. A billing service is not told that a block
  starts. It reads the block's number and time itself the next time it is called (in
  `prestartTx` at the earliest) and does then what it does once a block, for the blocks that
  passed without a call too.
- **The one transaction that names the billing service**: exactly one action,
  `transact::setBillingService`, sent by the account `transact`. None of a transaction's
  calls is made in it, to the service that is named or to the one it names, and the clock of
  `cpu-limit` is not read. So a service that aborts in one of its calls, or has no code, can
  be taken away, or another named in its place. In everything else it is a transaction like
  any other: its authority is checked, the default run limit is armed for it, it is recorded
  as applied, and the service it names is started (`startBilling`). The same action beside
  another one, from another sender, or an action of that name on another service, is an
  ordinary transaction.

**What this does not cover.** A billing service that does not return from a call. The run
in which the queue asks it whether a block has room has no time limit, and the limit of a
transaction's run is the billing service's to raise without bound:
https://github.com/gofractally/psibase/issues/3507.

**The way out on a booted chain** is that one transaction, signed by enough producers. On a
booted chain the account `transact` answers to `root`, and `root` to the producers' strong
threshold (more than two thirds of the producers where the chain runs BFT, more than half
where it runs CFT). So the transaction carries the claims of that many producers' own
accounts, and is taken where the billing service aborts in its calls or has no code (one
that does not return from a call is what this does not cover, above:
https://github.com/gofractally/psibase/issues/3507). A proposal is not a way out: the
transactions that make and approve a proposal are ordinary ones, they are billed, and the
service they mean to remove stops them.

What a billing service is no longer told, and how it learns it:

| No longer told | How it learns it |
|---|---|
| That a block starts, and its number (`notifyBlock`, which is no call of the interface any more) | It reads the block's number and time when it is next called. |
| What the node's own transaction at a block's start stored (it was settled like a transaction, with `finishTx` and `sysStored`) | Transact keeps it and hands it on in the system's bytes of the next settlement: see below. Nothing is lost. |
| What that transaction added to the write-only database (the history event of the block's start) | Not told to anybody. No charge rested on it. |
| What the one transaction that names the billing service stored | Not told: that transaction has no settlement. The record of its application is written before its action runs, so the service that comes, which counts what the chain holds in its own start, has counted it. What the transaction stores after the start has returned (its tail, after the action) is told to nobody. |

**The bytes of a block's start.** While a billing service is named, Transact reads the node's
counters at the end of the node's own transaction at a block's start. Where that transaction
stored something net (most do not), it adds what was added and what was removed to one row of
its own (`StartBytesTable`, its table 8). The next transaction that is settled hands the row's
contents on with its own settlement, in `finishTx`'s `system`, and takes the row away. The
row's own bytes are in what it holds from when it is made, and its removal is in the
settlement that takes it, so the billing service is told what the starts stored to the byte.
A chain that names no billing service writes no such row, and the row goes, told to nobody,
when another service is named or none is.

## The run limit of a transaction

Transact gives the run of a transaction a time limit, with or without a billing service
(https://github.com/gofractally/psibase/issues/3471). Before it checks a transaction's
authority it arms the default run limit. It arms it with the host call (`setMaxCpuTime`)
itself and asks no service for it, so the default costs a block nothing: no call and no
recorded answer for a transaction. The default is a row of Transact's own, in nanoseconds:
200 ms until the account `transact` sets another (`setRunLimit`, which is refused every other
sender, and refused a limit under 50 ms; `getRunLimit` reads it).

A billing service that Transact's row names may then set another limit for the transaction it
is told the payer of (`cpu-limit`'s `setCpuLimit`), longer or shorter, and the limit set last
holds. `cpu-limit` takes a limit from the billing service that is named, and from nobody else.

No limit is armed for the transactions of a chain's first block, where an install may be
long, nor for the node's own transaction at the start of a block.

The limit acts only where a block is being produced (and in a trial run or a query): there a
run that is over it is ended, the transaction fails with `transaction timed out`, and the
block goes on without it. It is no rule of blocks: a node that applies a block made elsewhere
applies no limit.

The time of a transaction's checks (the runs of the code its claims name, on its proofs) is
outside this limit: each runs before the transaction, in a context of its own. What holds a
check is the gas the transaction states for its claims, and on a node that produces also the
node's own setting for the time of one proof (`proof-timeout-ms`).

{{#cpp-doc ::SystemService::Transact}}
{{#cpp-doc ::SystemService::AuthInterface}}
