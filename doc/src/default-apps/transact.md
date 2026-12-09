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

{{#cpp-doc ::SystemService::Transact}}
{{#cpp-doc ::SystemService::AuthInterface}}
