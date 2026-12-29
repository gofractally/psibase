# replay-signers: progress

Branch `claude/replay-signers-apps`, on `claude/replay-two-modes-signers` = 1d8e40e498 (rebased once, clean).

## 2026-12-12 03:43 CST: the endpoint is pushed (017067d5b)

`GET /common/tapos/head` (CommonApi) answers, all four members from one state (the head):

    {"refBlockIndex":7,"refBlockSuffix":3141592653,"blockNum":135,"time":"2027-01-15T08:00:00.750000Z"}

- Member names exactly: `refBlockIndex`, `refBlockSuffix`, `blockNum`, `time`, in that order.
- `blockNum`: a JSON number. `time`: a JSON string.
- THE TIME'S FORM: `"2027-01-15T08:00:00.750000Z"`. RFC 3339 UTC, a fraction of EXACTLY SIX digits
  (the header's time is in microseconds; a whole second is `.000000`), a trailing `Z`.
  It is written by `psio::to_json(head.time)`, nothing by hand.
  Confirmed by reading psio (`external/psio/cpp/include/psio/time.hpp`: `time_text_digits_v`, `write_civil`;
  `json.hpp:56`: "an RFC 3339 UTC string ... with exactly the unit's fraction digits") and by the Rust twin's
  test (`rust/psibase/src/time.rs` `json_is_psio_text`: `"2026-11-22T10:15:30.000000Z"`).
  So the SDK's test string is the form. STILL TO DO: print a real answer from a running chain (below, when done).
- No head block yet: `404`, `text/plain`, body `There is no head block yet`.
- CommonApi.wasm with this compiles (build/CommonApi.wasm).

## Not pushed yet (in the working tree)

The Transact admin plugin (sequenced by default), supervisor re-sign, common-lib `tapos.ts`, SimpleUI,
owner-tx, Vault invite claim, clpsi, mining proxy, carrier, eth relayers and tests, docs.

## 2026-12-12 04:16 CST: a real answer, from a psinode-rs chain of this build

    GET https://transact.replay-signers.localhost:8941/common/tapos/head
    {"refBlockIndex":72,"refBlockSuffix":2841395783,"blockNum":72,"time":"2026-12-12T10:15:59.000000Z"}

Six fraction digits, trailing Z: as read. Pushed since: b1174011a (accounts:query get-tx-sequence, the Transact
admin plugin sequenced, the supervisor's one re-sign, common-lib tapos.ts, SimpleUI, owner-tx, the Vault's claim,
the browser walk). Full build of the tree: green. Vitest: Supervisor 792, Vault 159; common-lib 106.

## 2026-12-12 05:10 CST: done

Tip f8eddf32a, pushed. Browser walk (packages/user/Supervisor/ui/e2e/replay-modes.mjs) on a psinode-rs chain of this
build: 9 steps pass; the sign-up step fails at XSignup's signer (45 s ahead: "transaction was submitted too early").
Landing set on the Rust tester: 61 of 62; t-XSignup-test is the one red (known). Chain stopped, its directory removed.

## 2026-12-12 05:45 CST: browser sign-up proven (second builder)

- `claude/replay-signers-apps` = fa2fd2320, PUSHED (app side: sign-in/prepared.ts, account.ts, Vault passkey/signup.ts + page.ts, e2e/replay-signup.mjs).
- `claude/replay-signup-local` = 6e5fbce61, LOCAL ONLY, never push: the apps branch + e7c09d7b4 (the C++ XKeys/XSignup commit of another session; merged clean).
- t-XSignup-test, t-XKeys-test: pass on both testers. Landing set on the Rust tester, local branch: 62 of 62 (build/logs/landing-signup.log).
- Walk: /tmp/replay-signup/e2e/run.sh <log> (chain: tools/tokens-demo/demo-chain.sh 8941 /tmp/replay-signup/chain with PSINODE_BIN=psinode-rs, PSIBASE_HOST=replay-signers.localhost). 7 of 7; replay-modes.mjs 10 of 10. Chain stopped and removed.
- No page calls /create. The page-carried, node-signed transactions are /partner/* only.
