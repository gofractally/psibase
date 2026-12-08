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
| `speculative` | the trial run against the last published state has finished |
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
| `speculative` | `id`, `head`, `trace`, `events` | `onSpecTrx` / `onVerify`, whichever is last | the trial passed on top of `head`. **Not applied.** No `block` member, ever: a caller cannot mistake it for done. |
| `block` | `id`, `block`, `trace`, `events` | `onBlock` of that block | applied in `block`, which is published (the node holds the reply until it is: N1). `trace` and `events` are what block production saw, never the trial's. `block.number` is the caller's query floor (`Psibase-At-Least-Block`, #2425). May still be forked out. |
| `final` | `id`, `block`, `trace`, `events` | `onBlock`, as today | the same, and `block` is irreversible. `block` is the containing block, not the block at which it became final. |

`head` is in the body AND in the stamp. The node stamps the `speculative`
reply `Psibase-Block` / `Psibase-Block-Id` with the head its run read; the
service writes the same head into `head` (from `getStatus` in that run), so a
caller that sees no headers (a plugin behind the supervisor) has it.

### Outcomes from the service that end a request early (status 200)

| `outcome` | `level` | members | when |
|---|---|---|---|
| `trial_failed` | `speculative` | `id`, `head`, `trace`, `error`, `events` | the trial run or a signature check failed. Answered at once under `speculative`, `block` and `final`. Nothing is queued. |
| `failed` | `block` | `id`, `trace`, `error` | the trial passed and the transaction failed when this node applied it in a block (`onTrx` with an error). `trace` is the block's. It is in no block. Under `speculative` the caller was already answered and is not told. |
| `expired` | `block` | `id`, `error` | its expiration passed (by the time of an irreversible block) and it is in no block. This bounds every wait. |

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
record (`block`: ok, with that block); if it is still queued the caller
joins the wait; once it is final and forgotten the trial refuses it as a
duplicate (`trial_failed`, the error says it is already in the chain); and
past its expiration it is `expired`.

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
* **A node that does not produce**: the push is handed to the producers as
  today; `acceptTransaction` and `acceptBlock` run when the block arrives,
  and the request is answered exactly as on a producer. "Refuses at once
  when it cannot see blocks" waits for #2370 and is not in this landing;
  until then such a wait ends as `expired`.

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
  On `speculative`: the head the trial ran against (= `head`). On `block`
  and `final`: the block whose `onBlock` sent the reply, held until it is
  published; so the stamp is at or above `block.number`, and for `block` it
  equals `block`. A query sent on receipt reads `block` or later.

## What the service needs from the node

Both nodes. N-numbers are the Rust node agent's.

1. **N1/N3, the hold.** A reply sent from the `acceptBlock` callback
   (`onBlock`) of block N is held until N is published as this node's head,
   then sent stamped N; if N is never published it is dropped and the request
   is answered `503 {"outcome":"lost",...}` as above.
2. **N2, the trial's head.** The run of `onSpecTrx` / `onVerify` reads the
   head the trial read (`getStatus().head` there is that head), and its
   reply is stamped with it. If the callback can run on a later head than
   the trial did, the callback must be given the trial's head instead.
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

## On a node without the node half

The service is complete on today's node for `none`, `speculative`,
`trial_failed`, `failed`, `expired`, `final`, and `block` in everything but
one promise: without the hold (1), a `block` reply can reach the caller a
moment before a query can read the block, as fact 2 says of every reply from
`onBlock` today. The test of that promise ("a query sent on receipt of a
`block` reply reads that block or later"), of `lost` and of `wait_ended` are
the node's; the service's tests name them as waiting for (1) and (3).
`events` waits for (5).
