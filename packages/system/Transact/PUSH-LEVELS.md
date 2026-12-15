# push_transaction: the four levels on the wire

gofractally/psibase#2419. This is the contract between RTransact (the service),
the two nodes and every caller. `applied` is gone; there is no alias.

## Request

```
POST /push_transaction?wait_for=<level>[&after=N]      on the transact host
Content-Type: application/octet-stream                 (a packed SignedTransaction, as today)
Accept: application/json | application/octet-stream
```

| `wait_for` | answered when |
|---|---|
| `none` | the push is accepted (well formed, within the size limits, not tried yet) |
| `speculative` | provisionally accepted: the trial run against the last published state has passed on this node and the transaction was handed to the producers (see "What `speculative` promises") |
| `block` | a block containing the transaction is published: a query sent now reads it |
| `final` | that block is irreversible |

* No `wait_for`: `final`.
* Any other value, `applied` included: `400`, `text/plain`,
  `wait_for is one of none, speculative, block, final`.
* `after=N` (#2368) is unchanged. A caller that waits for `block` has no use
  for it: its next push is tried against a head that has the block.

## Reply

Refusals before the transaction is accepted are what they are today: a
status of 4xx/5xx and words (`text/plain` or `text/html`). Nothing was tried.
(Proposed: a refusal of the TRANSACTION with status 500 is the refusal
object below, as JSON, and no longer words.)

Once accepted, the service answers with status **200** and a `PushReply`.
A caller reads `outcome`, never the status alone.

```
PushReply {
  level:   "none" | "speculative" | "block" | "final"   what this reply speaks of
  outcome: "ok" | "trial_failed" | "failed" | "expired"
  id:      string            the transaction id, 64 lower-case hex digits
  head:    Block?            speculative only: the head the trial ran against
  block:   Block?            block, final: the block the transaction is IN
  trace:   TransactionTrace? of the trial (speculative) or of the application
                             in the block (block, final); pruned as today
  error:   string?           present iff outcome != "ok": plain words
  events:  [UiEventBody]?    the UI events of that same run (#2408)
}
Block { number: u32, id: string (64 hex) }
```

* JSON (`application/json`, the default): members that do not apply are
  absent or null. Packed (`application/octet-stream`): the same struct in
  PSSZ, members in this order. The struct is `SystemService::PushReply` in
  `RTransact.hpp`; the Rust twin goes beside the Rust callers.
* `outcome: "ok"`: the level named by `level` was reached.
  Any other outcome: the level named by `level` was NOT reached, and this
  request says nothing more.

### What each level carries when reached (`outcome: "ok"`)

| `level` | members | sent from | meaning |
|---|---|---|---|
| `none` | `id` | the push itself | accepted. Not tried. Everything can still happen. |
| `speculative` | `id`, `head`, `trace`, `events` | `onSpecTrx` / `onVerify`, whichever is last | the trial passed on top of `head`, on this node. **Not applied.** No `block` member, ever: a caller cannot mistake it for done. See "What `speculative` promises". |
| `block` | `id`, `block`, `trace`, `events` | `onBlock` of that block | applied in `block`, which is published (the node holds the reply until it is: N1). `trace` and `events` are what block production saw, never the trial's. `block.number` is the caller's query floor (`Psibase-At-Least-Block`, #2425). May still be forked out. |
| `final` | `id`, `block`, `trace`, `events` | `onBlock`, as today | the same, and `block` is irreversible. `block` is the containing block, not the block at which it became final. |

### What `speculative` promises

`speculative` with `outcome: "ok"` is a PROVISIONAL accepted: it looks good
to this node; forwarded; waiting to hear from the producers. In full: the
trial passed on this node and the transaction was sent to the producers;
it is not in a block and this node may be the only holder; wait for `block`
or `final` if it must survive this node stopping.

* The node answers after BOTH the trial and the signature checks, and
  after it has handed the transaction to the producers (`sendProds`), in
  that order (gofractally/psibase#2478).
* Until a producer has it, this node holds the only copy, in memory. A
  node that stops just after answering can take the transaction with it:
  it is then in no block, and its sender sends it again. (Measured once: 2
  of 1,580 answered transfers, on a leader stopped with kill -9.)
* What each node on the way and each producer says of the transaction
  afterwards, and how that reaches the submitter, is the transaction's
  record: `TX-STATUS.md`, "What each node reports back".
* A caller that shows this level to a person says exactly that: looks good
  here, sent on, waiting to hear from the producers. Nothing shown for it
  may read as done.

### When `trace` is a marker, and when it is absent

A reply never fails for the size of its trace. A trace of more than
3.25 MiB packed (a transaction of about 1.6 MiB of arguments or more), or one
that nests calls deeper than the chain allows, is neither kept nor sent:
`trace` is then a marker with the same `error` (or none) and exactly one
action trace, whose sender and service are `transact+1`, whose console
text says in words that the action traces were omitted and why. `level`,
`outcome`, `id`, `block` and `error` are complete as for any reply.

`trace` is absent on `none`, on `expired`, and on a `speculative` reply for
which no trial's trace is at hand (a transaction that is not tried; a second
push of a transaction that is already queued).

What bounds the callbacks: a chain's block holds at most 8 MiB
(`maxBlockSize`'s ceiling; 4 MiB by default), so that is the largest
transaction they are run for; its trace is about 16 MiB, handed to the
service as the callback's argument in its 32 MiB of memory. The service
reads the trace where it lies and holds nothing else of that size beside it.
A trace that does not fit in the service's memory at all (a transaction of
16 MiB or more, which no block holds and only a tester can apply) cannot be
handed to the callback: that is the node's to refuse, not the service's.

`head` in the body is **the trial's**: the head the trial run read. The
service records it in `onSpecTrx` (a run and its continuation read one head,
so `getStatus().head` there is it) and writes that into `head` whichever
callback sends the reply. The signature checks are other runs and may read a
later head, so the `Psibase-Block` stamp of the reply is the head of the run
that SENT it: at or above `head.number`, not necessarily equal. A caller
reads `head` from the body. `head` is absent where no trial was made or its
head is not known to the run that answers (a transaction that is not tried; a
second push of a transaction that is already queued; a failure before the
trial ended).

### Outcomes from the service that end a request early (status 200)

| `outcome` | `level` | members | when |
|---|---|---|---|
| `trial_failed` | `speculative` | `id`, `head`, `trace`, `error`, `events` | the trial run or a signature check failed. Answered at once under `speculative`, `block` and `final`. Nothing is queued. |
| `failed` | `block` | `id`, `trace`, `error` | the trial passed and the transaction failed when this node applied it in a block (`onTrx` with an error). `trace` is the block's. It is in no block. Under `speculative` the caller was already answered and is not told. |
| `expired` | `block` | `id`, `error` | its expiration passed (by the time of an irreversible block) and it is in no block. This bounds every wait. A sequenced transaction (gofractally/psibase#2512) has no expiration: it is `expired` when an irreversible block is more than 120 blocks after its reference block, and, at the end of the block that makes it so, when a transaction of its account with the same or a later sequence is applied (`error` then says "A later transaction of this account was applied; sign it again."). |

### The refusal object: proposed, not yet seen by the owner

The definition is `doc/consensus/host-api.md`, section 16: the members,
the type (one for JSON and for the packed reply; it is stated there and
not here), and what each member holds. This section says where the object
appears on this wire and gives the answers. It is written by RTransact in
ONE place (`makePushRefusal`) and read by one reader in each client
(common-lib `refusal.ts`, the `transact` plugin's `refusal.rs`,
clpsi's `refusal.rs`), so that changing it is cheap.

```
{ "cause": "service" | "node",
  "error": { "trxId": hex, "actionIndex": u32, "service": name, "method": name, "bytes": hex },
  "text":  string }
```

What a reader has to know of it (section 16 is the authority):

* `cause`: `"service"` when the trace's `cause` is 0 (a service's own
  abort), `"node"` otherwise.
* `error.bytes`: for a service, the hex of its words; for the node, FOUR
  bytes: the node's cause code (`causes` in `doc/consensus/host-api.json`)
  as a u32, low byte first (`"0a000000"` is 10).
* `actionIndex`, `service`, `method`: the top-level action that failed,
  Transact's statement of what it called. `method` is the lower-case text
  of the method's number (`"newaccount"`). All three have no value when
  the failure is outside an action, and also when the node kept no calls,
  when a signature check failed, and for a held push refused by the first
  check.
* A member with no value is written `null` by RTransact; a reader takes
  `null` and an absent member alike.
* `text`: for a service, its words, bare: no variant index before them,
  and the node adds nothing (no "service 'x' aborted with message: ").
  For the node, its text where a trace is kept, otherwise the cause's name.
* Hex is lower-case.

It appears in three places, and is the same object in each:

1. **Refused, nothing kept** (status 500, `Content-Type:
   application/json`): the object is the whole body. RTransact's own
   refusal, with no trace: the used-sequence refusal is the case.
2. **A failed trial** (status 200, `outcome: "trial_failed"`): the
   `PushReply` as it is today, `error` still the words, plus one trailing
   optional member `refusal` holding the object. `refusal` is `null` when
   the trial passed. A client tells "the node kept nothing of it" from "it
   was tried and failed" by the status, and reads who refused and where
   with the same reader.
3. **Transact's own refusal inside the push request** (an expiry, an
   authorization, a sender that does not exist): RTransact's `serve` run
   fails, RTransact writes no body, and the node answers, status 500.
   **Before: the words as text, not JSON. Now (section 16; built in the
   Rust node, psinode-http `serve_refusal`): the object without the id**,
   that is with `trxId` the empty string, since the node knows no
   transaction, cause and bytes as above, no action. A node or tester
   that does not build it still answers the words, so a reader takes a 500
   whose body is not JSON as that refusal: cause `service`, no id, no
   action, the body's words as `text`. (The same abort for a HELD push
   arrives as a trace and is a failed trial, 2, with the id and no
   action.)

The answers:

```
(1) a service's abort in the second top-level action
{"cause":"service","error":{"trxId":"<64 hex>","actionIndex":1,"service":"accounts","method":"newaccount","bytes":"6163636f756e7420616c726561647920657869737473"},"text":"account already exists"}

(2) a node cause (cause 10: an action for an account with no service)
{"cause":"node","error":{"trxId":"<64 hex>","actionIndex":1,"service":"alice","method":"nop","bytes":"0a000000"},"text":"unknown service account: alice"}

(3) RTransact's own refusal, with no trace (status 500): a used sequence
{"cause":"service","error":{"trxId":"<64 hex>","actionIndex":null,"service":null,"method":null,"bytes":"<hex of the words>"},"text":"transaction sequence 49 is not above the last of alice, 59: this or a later transaction of the account was applied"}

(4) a failed trial (status 200)
{"level":"speculative","outcome":"trial_failed","id":"<64 hex>","head":{...},"block":null,"trace":{...},"error":"account already exists","refusal":{ ...the object of (1) or (2)... }}

(5) a duplicate: a failed trial (status 200) with the id and no action; no head and no trace where no trial was made
{"level":"speculative","outcome":"trial_failed","id":"<64 hex>","head":null,"block":null,"trace":null,"error":"duplicate transaction","refusal":{"cause":"service","error":{"trxId":"<64 hex>","actionIndex":null,"service":null,"method":null,"bytes":"6475706c6963617465207472616e73616374696f6e"},"text":"duplicate transaction"}}

(6) Transact's own refusal inside the push request (status 500)
words:     transaction has expired                      (as text, not JSON: where the object is not built)
object:    {"cause":"service","error":{"trxId":"","actionIndex":null,"service":null,"method":null,"bytes":"<hex of the words>"},"text":"transaction has expired"}
```

What this touches in the rest of this document, and what is not settled:

* "Refusals before the transaction is accepted are ... words" (Reply,
  above) no longer holds for RTransact's own status 500: its body is JSON.
  It still holds for (6) where the object is not built, and for the other
  statuses (4xx, 503, the 409 of a push that was not tried).
* A **duplicate** is a failed trial (`trial_failed`, status 200: "Which
  node has the record", below), so its refusal is the `refusal` member of
  the reply, (5). The status 500 with no trace is the refusal for a used
  **sequence**, (3). No level's promise changes: the levels speak of
  `outcome` and `level`, and `refusal` only says more about a failure that
  was already answered.
* `failed` (applied in a block and failed there) and `expired` carry no
  `refusal`: the trace of the block, where there is one, has the number
  (`trace.cause`).
* The packed form of `refusal` is the type of section 16 (Rust:
  `PushRefusal` in `rust/psibase/src/rpc.rs`, which clpsi reads it as;
  C++: `PushRefusal.hpp` beside this service).
* `refusal` is the LAST member of `PushReply`: after `error`, and after
  `events` where that member is built.

### Outcomes from the node (status 503, `application/json`)

The node ends a held request itself; it knows neither the id nor the level,
so the body is only:

```
{"outcome": "lost",       "error": "<plain words>"}
{"outcome": "wait_ended", "error": "<plain words>"}
```

| `outcome` | when |
|---|---|
| `lost` | the service answered `block` or `final` from `onBlock` of block N, and N was never published as this node's head (the leader gave up the block, or another fork won first). The held reply is dropped; the caller is told nothing was confirmed. |
| `wait_ended` | the node closes the request with the outcome unknown: it is stopping (after its last block is published), or it ends a held request for a reason of its own. |

After either, the transaction may still be applied. There is no lookup by
id. A caller that must know **pushes the same bytes again**: while the
transaction is in a block that is not yet final it is answered from the
record (`block`: ok, with that block), on a node that has the record; if it
is still queued the caller joins the wait; if it failed in a block on this
node (`failed`) it is answered at once with that failure again, from the
record, whatever the push waits for, and is not tried again (a retry is a
new transaction); once it is final and forgotten
the trial refuses it as a duplicate (`trial_failed`, the error says it is
already in the chain); and past its expiration it is `expired`.

**Which node has the record** (gofractally/psibase#2511). The record of an
application is made on a node where somebody waited for the transaction
when it was applied, and nowhere else: not on a producer that had the
transaction from another producer, and not where its only caller asked for
`speculative` and was answered. A push to a node that has no record of a
transaction that is in its chain is refused as a duplicate, at once,
whether the block is final or not: `trial_failed`, level `speculative`,
and the error ends in `duplicate transaction`, in the words of a refused
trial. Where the node still had the transaction queued no trial is run for
that answer, and it has no `head` and no `trace`. A push that arrives after
the transaction was applied and before its block is published is told the
same when that block is published. No push is held for a transaction that
its node can know is in the chain.

That is the answer for a transaction that is not sequenced: its row in the
chain says that it, and no other, was applied. Of a **sequenced**
transaction (gofractally/psibase#2512) the chain keeps only its account's
last sequence, so a node without the record knows that the sequence is
used, by this transaction or by another of the account, and says that, as
soon:

* a push to such a node is refused before anything is kept for it: status
  500, `transaction sequence S is not above the last of <account>, L: this
  or a later transaction of the account was applied`;
* a push that arrives after the transaction was applied and before its
  block is published joins the wait, and is answered when that block is
  published: `expired`, level `block`, and `error` is "This transaction, or
  another of its account with the same sequence, was applied." (or "A later
  transaction of this account was applied; sign it again." when the
  account's last sequence is above its own).

Which of the two it was is in the account's `applied` events, and on a node
that has the record.

### What is NOT an outcome

* **The open block is abandoned / the node stops producing** while the
  transaction is only in a block being built: `block` is answered from
  `onBlock` only, so nothing was said. The transaction is offered again
  (`UnappliedTransactionTable` follows forks) and the request goes on
  waiting until it is in a block or expired (N5).
* **A published block is forked out** while a `final` request waits: the
  request is still in `TraceClientTable` (session, does not follow forks);
  the record of the application (`TxSuccessTable`, write-only state, follows
  forks) is the new fork's, so it is gone; the transaction is offered again
  and the request is answered `final` with the block it ends up in, or
  `failed` / `expired`. The service needs no fork signal and detects
  nothing: every table it answers from already is the new fork's (N4:
  neither the service nor the node does anything). A caller that was
  answered `block` and whose block is then undone is told by the event
  socket's `EventsReset`, as for any read.
* **A node that does not produce** does not forward. Present behaviour, on
  both nodes: a transaction pushed to a node that is not a producer is tried
  there (a failed trial is answered at once, as anywhere) and then kept; it
  is handed to nobody, so it reaches a block only if it also reaches a
  producer some other way. The request is answered as on a producer if a
  block with the transaction arrives (`acceptTransaction` and `acceptBlock`
  run then), and otherwise ends as `expired` when the transaction's
  expiration has passed. (`rust/node/psibrowser/src/forward.rs` says the
  same, and hands the node's transactions to its peers by their own
  `/push_transaction` for that reason.) **Open question:** whether such a
  node should forward what it is given to the producers. "Refuses at once
  when it cannot see blocks" waits for #2370 and is not in this landing.
* **A producer that applies a kept transaction after its expiration** (seen
  live: block production stopped while a push waited, and resumed after the
  expiration): the block's application fails with `transaction has expired`
  and the reply is `failed` (level `block`, with that error and the block's
  trace), not `expired`. `expired` is what a request gets when the
  transaction was never offered to a block.

### One object, no stream

The reply is **one object**, sent when the level asked for is reached or an
outcome ends the request. No NDJSON, nothing new from the node. Weighed
against every caller there is:

* a form that wants its errors early: a failed trial ends a `block` request
  at once;
* a page that shows "sent, in a block, final": "sent" is the page's own, "in
  a block" is the `block` reply, and "final" is read from the `BlockEvent`
  every block already carries on the event socket (`commitNum >=
  block.number`), which also covers a block that is undone;
* the CLI and the testers: one level each.

A stream would add a second way to learn each of these, native work in both
nodes (a service-driven reply in parts), and the one case a single object
never has: a line already sent that turns out untrue (a `block` line, then a
fork). The issue's "Progress on one response" is withdrawn in its body.

### Headers, and the block stamp of #2357

* `Psibase-In-Block` is **removed** from both nodes. The containing block is
  `block` in the body, with its id, which the header never had.
* `Psibase-Block` / `Psibase-Block-Id` stay what they are on every answer.
  On `speculative`: the head of the run that sent the reply, at or above
  `head.number` (the trial's head is `head` in the body). On `block`
  and `final`: the block whose `onBlock` sent the reply, held until it is
  published; so the stamp is at or above `block.number`, and for `block` it
  equals `block`. A query sent on receipt reads `block` or later.

## What the service needs from the node

Both nodes. N-numbers are the Rust node agent's.

1. **N1/N3, the hold.** Everything sent to a socket during the
   `acceptBlock` callback (`onBlock`) of block (N, id) is held, in order,
   until a head is published whose chain has (N, id), then sent stamped N;
   if another block is published at N each such socket gets, once,
   `503 {"outcome":"lost",...}` as above. A `failed` reply, sent from
   `onTrx`, is not held: it names no block.
2. **N2, the trial's head.** Nothing new: a run-queue row's action and its
   continuation run on one head, so `getStatus().head` in `onSpecTrx` is the
   trial's head. The node carries no head from one row to another; the
   service keeps it.
3. **N5, stopping.** Held requests closed on shutdown are answered
   `503 {"outcome":"wait_ended",...}` rather than cut.
4. **`Psibase-In-Block` removed** from reply stamping
   (`psinode-http/src/handle_request.rs`, `BlockStamp::in_block`,
   `libraries/psibase_http/handle_request.cpp`).
5. **The UI events of a run** (`events`, #2408): the trial's and the block
   application's events handed to `onSpecTrx` / `onTrx` beside the trace. A
   trial delivers nothing today. Until then `events` is absent. Not needed
   for the levels themselves.

Nothing for N4 (forks) and nothing for N6 (no stream).

## The node half

Both nodes have it. The Rust node and the C++ node hold what a service
sends during `onBlock` until that block is published as the head (1), answer
`lost` when another block is published at that number, and answer
`wait_ended` to a request a service still holds when the node stops (3).
Neither sends `Psibase-In-Block` (4). So a query sent on receipt of a
`block` reply reads that block or later on either node; the tests of that
promise, of `lost` and of `wait_ended` are the nodes' own
(`rust-node-block-reply`, `rust-node-wait-ended`, `psinode_test_block_reply`,
`psinode_test_wait_ended`).

`events` waits for (5).
