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
account's token. The holder is told in one of three ways, with the same word, `invalid_token`:

- A socket is held to ONE token: the one of its last `token` message that the node took. When
  that token ends while the socket is open, the node closes the socket, `4401` and
  `invalid_token`, without waiting for the socket to ask anything
  (https://github.com/gofractally/psibase/issues/3381):
  - the token is given up (`POST /logout`, from anywhere): every socket held to it is closed
    then, whether it is subscribed to anything or not;
  - the account's number moves (its keys are replaced, its auth service pauses or freezes
    it as `auth-sig` does, its auth service is set, the code it runs is changed; a hold by
    the accounts service, `accounts::freeze`, and its release do not move it, see "What
    does not end a sign-in"): a socket that is subscribed to something
    and was bound under the number
    as it was before is closed when the block that moves the number becomes the head. Of that
    block it is sent nothing more from the transaction that moves the number on, whatever it
    says meanwhile; what the block's earlier transactions said went out as they were applied.
    The accounts service says the move in an event of its own (`AuthSeqMoved`), and the node
    holds its sockets to that event; nothing is looked up for it;
  - the token expires: the bound is kept with the socket, and a socket past it is closed when
    the node next has something to send it, and is not sent it. Nothing closes it on a timer.

  A close speaks of the token the socket is held to at that moment. A client that renews its
  token on the living connection (a new token of the same account) is held to the renewed one
  from then on; a token the node refuses leaves the socket's own in place.

  One close is NOT `4401`. Where the chain goes on from another branch, the node closes each
  socket whose token was looked at in a block of the branch that was left, with an ordinary
  close: the code `1012` and the reason `branch switched`. What that look found is not true of
  the chain any more, and nothing says that the token has ended: the client connects again, and
  its token is looked at against the chain as it now is.
- The token a socket keeps is looked at again each time the socket sends a message that brings
  no token of its own and asks a subscription or a query, unless the message is refused for what
  its page may ask (below): that refusal comes first, and looks at no token. A token that is no
  longer a session closes the socket with a close code of its own, `4401`, and the reason
  `invalid_token`; nothing of the message is applied, and the query is not answered as nobody
  first. The client signs in again and opens a new socket. A message that only unsubscribes is
  applied without a look.
- A message that brings a `token` whose value is no session is refused whole. Nothing of it is
  applied: the socket keeps whom it was signed in as and what it was subscribed to, and no
  subscription is made. Where the message asks a query, the query is answered in the ordinary
  answer frame, under its own number, with status `401` and the body `invalid_token`, and the
  socket stays open. Where it asks none, the socket is closed, `4401` and `invalid_token`.

The second is for a page whose apps share one socket: each app's own token comes with that
app's query, and one app's ended token is not to close the feed of the others. That app signs
in again and asks again on the same socket.

**What a page may ask on that socket** is no matter of the token, and is decided before any
token is looked at (https://github.com/gofractally/psibase/issues/3424). What a message asks of
a service, by a query or by a subscribe, is asked by the page that opened the socket, which the
node knows by the `Origin` of the opening request. It is held to the rule that page's own
request to the service's host is held to: a page of one app's host may not ask another app's
service. A message that names such a service is refused whole, and nothing of it is applied:

- where it carries a query, the query is answered in the ordinary answer frame, under its own
  number, with status `403` and the words of that rule as the body, and the socket stays open;
- where it carries none, the socket is closed with a close code of its own, `4403`, and those
  words as the reason.

Signing in again changes nothing, and `4403` is not to be tried again: a client that takes it
for a lost connection and comes back with the same subscriptions is closed again. The words
name `/proxy/<service>/` on the page's own host. That is the road for a page's requests; no
events come that way. An app's own page that opens a socket hears its own service and no other
app's, and the chain's block events are among what it does not hear. What an app is shown of
other services' events is decided by the supervisor, whose pages own the signed-in socket.
Refused nothing are the supervisor's pages and those of the node's own services, a service's
own page where it asks its own service, every page where it asks the supervisor's service, and
a client that names no page.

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
| any                         | `accounts::setAuthServ`, also to the same service; a change of  |
|                             | the code the account itself runs (other code, its first, none   |
|                             | any more), by whichever action of `setcode`; `accounts::signOut`|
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
pause of an `auth-sig` account also ends the acceptances that account gave before it, and so
does every other move of the number: a change of the code the account runs ends its sign-ins
and every answer it gave to a staged transaction before.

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
- The producers' joint account (`producers+3`) is entered by enough of the producers, each
  with its own account's keys. A change of the producers, or of a producer's keys, does not
  move the account's number.
- A hold of the account by the accounts service (`accounts::freeze`). A hold stops acting,
  not reading: nothing is sent as the account until `accounts::unfreeze` (code the account
  runs is not stopped by it: [accounts](accounts.md#an-accounts-owner)), and neither the
  hold nor its release moves the account's number or changes its auth service, so its
  sign-ins go on and it takes new ones under the same keys.
- What an open socket of `x-events` subscribed to under ANOTHER TOKEN OF THE SAME ACCOUNT
  than the one it is held to. A socket is held to one token, its last, and is closed when that
  one ends (above). Where the socket has since been given another token of the account (the
  socket of a page of many apps: each app's query comes with the person's token for that app),
  the token an earlier subscription was made under is not looked at again for its sake: what
  was subscribed then goes on being delivered after THAT token was given up or has expired,
  for as long as the socket's own token is a session. The socket is the same account's still,
  by a sign-in that has not ended, and a move of the account's number ends all of it.

  A subscription does NOT outlive the socket being its account. A message after which the
  socket is another account, a guest, or nobody (the empty token) drops every subscription made
  as the account it was, whatever else the message carries: a query, a subscription, an
  unsubscribe that names nothing. What a socket asked as nobody has two forms. A token sent
  WITH a query, a subscription or an unsubscribe that makes the socket an account leaves what
  the socket asked as nobody, which reads what is public. A token sent ALONE, a message with
  nothing else in it, that makes the socket somebody else drops everything the socket was
  subscribed to, what it asked as nobody too.
- A socket that is subscribed to nothing when its account's number moves, or when its token
  expires. It is sent nothing, and is closed where it next asks a subscription or a query.
- A move of the number that the part of the node that delivers events did not see: in a block
  it dropped under load, or in the blocks of a branch the node ran earlier and goes back to.
  Every socket is told to read again and none is closed for it. A socket whose token ended
  that way is closed where it next asks a subscription or a query.
- On a node of the C++ program, until its part follows (`doc/consensus/cpp-follows.md`): a
  socket whose account's number moved, or whose token expired, while it only listens. A token
  that is given up closes its sockets there as well.
- An open connection between two nodes (`x-peers`): the token is looked at once, when the
  connection is made.

## The owner's entry

An account may have an owner, which the accounts service keeps
([accounts](accounts.md#an-accounts-owner)). `asOwner(action)` runs `action` by the word of
the owner of its sender, and returns what it returns.

- It is an action of the account, and `action` is sent as the same account.
- Transact does not ask the account's auth service about it. It asks the accounts service
  (`accounts::ownerAuth`) with the transaction's claims, which refuses unless the account is
  not held, is not frozen by its owner, has an owner, and the owner's claim is among them:
  the same 32 bytes of the hash of its checker's code, and the same key. So the owner's key
  runs nothing through the entry of an account its owner froze
  ([accounts](accounts.md#an-accounts-owner), "The owner's freeze").
- It is refused wherever a service calls it: through `runAs`, inside another `asOwner`, and
  from a service's own code. Only an action that a transaction lists is an owner's entry.
- Every other action of the same transaction is checked as ever: an owner's entry lets
  nothing else through.
- A sub-account has no owner and so no owner's entry. The owner of its base account acts
  for it through the base account: `asOwner` of the base account's `runAs`. Not for a held
  sub-account: `runAs` then asks who decides for it, and the accounts service says no.
- A sub-account that its base account lets act as it (`accounts::setActAs`) reaches no
  owner's entry either, the base account's least of all: no action of this service is run
  on a send of such a sub-account, and it is refused before anybody is asked, in other
  words than an account with no owner is.
- The owner gives a sub-account that leave through the entry, `asOwner` of
  `accounts::setActAs`. The account's auth service is not asked; the SUB-ACCOUNT's auth
  service still is (`canActAsSys`), by the accounts service inside the action. The owner
  ends the leave for one sub-account with `asOwner` of `setActAs(.., false, ..)`, and for
  all of them with `asOwner` of `accounts::signOut` or of `accounts::setAuthServ`; it ends
  wherever the account's own number moves, so at a change of the account's code and at
  `accounts::incAuthSeq` too. Taking an owner moves no number and ends none
  ([accounts](accounts.md#an-accounts-owner)).
- An owner's entry is judged when its turn comes, by the owner the account has then; the
  first action of a transaction is also judged before any of it runs. So where a
  transaction changes an account's owner (`accounts::settle`) and holds an entry of the new
  owner, the settle goes first
  ([accounts](accounts.md#an-accounts-owner), "How an owner is changed").

`callFrame()` tells the service that asks what runs in it: with `top`, an action that the
transaction lists; with `owner`, the action of an owner's entry, and of which account.
Neither for a call that a service makes, and neither for an action run through `runAs`. For
an action that a sub-account sent as its base account (`accounts::setActAs`) the answer is
`top` and no `owner`, and the service sees the base account as the sender: nothing tells it
that a sub-account sent the action. The answer is by the service that asks and not by the
call: a service that lets itself be called again while its action runs is answered the same
in that call, so such a service must not take the answer for its caller's.

So a Rust service does not call `callFrame` itself (a check of the tree's sources holds the
services of this tree to it: `tools/check-service-handles.py`). It asks the service library,
`psibase_service::call_frame()`, which gives this answer for the outermost action of the
service that is running, and neither for an action entered while another action of the
service runs. For that outermost action the answer is as above: `top` or `owner` where this
service ran it as an action of a transaction or of an owner's entry, and neither where
another service called it or it is run through `runAs`. Called raw, `callFrame` answers by
the service, as above: that is what a C++ service is told, and anything else that calls it
without the library.

The Rust build of this service has both. The C++ build does not yet
(`doc/consensus/cpp-follows.md`).

## The billing service

A chain needs no billing service, and starts with none. Transact names no billing service in
its code: it calls the account its row names (`setBillingService`, sent by the account
`transact` alone, which on a booted chain answers to the producers), and calls nobody where no
row is: not in a transaction, and nothing is asked of `cpu-limit`. The
null account says none, in what is set and in what `getBillingService` answers: set, it takes
the row away. What a billing service is called with, each call's record, and the start
action every billing service answers are listed in one place, the head of
`rust/psibase/src/services/billing.rs` (the C++ header is
`services/system/BillingInterface.hpp`): a billing service is written against that list,
with no change to Transact.

A client reads which service bills from the chain, at `transact`'s host: `POST /pql`, the field
`billingService` of the query root (https://github.com/gofractally/psibase/issues/3553). The
answer is the account the row names, or none: nobody bills. The schema the query is compiled
against is at `GET /pql-schema`, and the same field answers GraphQL text at `/graphql`.

Transact makes two calls for a transaction. `startTransaction` comes before the first
authority is checked, with who pays, the size, the gas stated for the claims and the block;
its answer is the transaction's run limit (none: the default stays). `endTransaction` comes
at the end, with the time of the run, what each root action stored, and what the system
stored. It is the last call of a transaction: Transact reads nothing and calls nobody when it
has returned, and what the service stored in it is told with the next transaction's end, as
the system's. Each call takes one record, and a record grows only by optional members at its
end.

What a billing service stores in a call of the interface is the system's own: no account is
charged for it. `startTransaction` is made before a transaction's first action has returned;
what the service stores in it is taken out of what that action is told to have stored and
told with the system's bytes of the end. What it stores while the transaction's actions run
is in that action's figure: Transact takes no mark of a write as the system's from anybody
(the action `systemWrite` is gone), and a billing service that wants such bytes charged to
nobody measures them itself.

### A billing service cannot stop the chain

A billing service is a network's own code, and a call that fails takes with it the
transaction it is made in. Two transactions therefore call no billing service at all
(https://github.com/gofractally/psibase/issues/3478), each known by its form alone:

- **The node's own transaction at a block's start.** If it fails there is no block, so
  nothing of a network's code is called in it. A billing service is not told that a block
  starts. It learns the block's number and time the next time it is called
  (`startTransaction` carries them) and does then what it does once a block, for the blocks
  that passed without a call too.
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
| That a block starts, and its number (`notifyBlock`, which is no call of the interface any more) | The block's number and time are in the record of `startTransaction`, and in the queue's question. |
| What the node's own transaction at a block's start stored (it was settled like a transaction) | Transact keeps it and hands it on in the system's bytes of the next end: see below. Nothing is lost. |
| What that transaction added to the write-only database (the history event of the block's start) | Not told to anybody. No charge rested on it. |
| What the one transaction that names the billing service stored | Not told: that transaction has no settlement. The record of its application is written before its action runs, so the service that comes, which counts what the chain holds in its own start, has counted it. What the transaction stores after the start has returned (its tail, after the action) is told to nobody. |

**The bytes of a block's start.** While a billing service is named, Transact reads the node's
counters at the end of the node's own transaction at a block's start. Where that transaction
stored something net (most do not), it adds what was added and what was removed to one row of
its own (`StartBytesTable`, its table 8). The next transaction that is ended with the billing
service hands the row's contents on with its own end, in `systemStored` of `endTransaction`,
and takes the row away. The row's own bytes are in what it holds from when it is made, and
its removal is in the end that takes it, so the billing service is told what the starts
stored to the byte. A chain that names no billing service writes no such row, and the row
goes, told to nobody, when another service is named or none is.

**What is stored after the last reading** waits in the same row. The last reading a billing
service is told is the one taken before `endTransaction` is called. Transact saves the root
of the event tree last, after `endTransaction` has returned, so that an event of the proven
kind a billing service emits while it settles is under the root. What `endTransaction` itself
stored, and what that save stored, is added to the row where it is not zero net, and told
with the next end: a billing service is told what its own end stored one transaction later,
and once. An ordinary transaction stores nothing net there and writes no row.

## The run limit of a transaction

Transact gives the run of a transaction a time limit, with or without a billing service
(https://github.com/gofractally/psibase/issues/3471). Before it checks a transaction's
authority it arms the default run limit. It arms it with the host call (`setMaxCpuTime`)
itself and asks no service for it, so the default costs a block nothing: no call and no
recorded answer for a transaction. The default is a row of Transact's own, in nanoseconds:
200 ms until the account `transact` sets another (`setRunLimit`, which is refused every other
sender, and refused a limit under 50 ms; `getRunLimit` reads it).

A billing service that Transact's row names may then set another limit for the transaction,
longer or shorter, and the limit set last holds. It does so in its answer to
`startTransaction`, which Transact applies at once, and after that with the one call back of
the interface, `transact::setTransactionLimits`: taken from the service the transaction was
started with and from nobody else, and only from the return of `startTransaction` to the call
of `endTransaction`. A record that names no limit asks for the default again; the answer is
the limits in force. (`cpu-limit` sets no limit: its action `setCpuLimit` is gone.)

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
