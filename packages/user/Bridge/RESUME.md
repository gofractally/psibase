# Where the bridge work stands (paused 2026-12-08)

Branch `claude/bridge-accept`. This file is a hand-over note for the
pause and is deleted when the work resumes and lands.

## The tip

The commit that adds this file, on top of:

- `79f98bc46e` merge of `claude/relay-accept` at `fb4d896079` (hash-only
  relay; `Voided` closed at 40 bytes; `Record` open at 129).
- `4ec31de40b` interface notes; `4b1ef9cbae` service and query service;
  `91a24e2cce`, `599afcbabb` the rules (bridge-core).

## Done, and verified by my own run

- **bridge-core** on "relay proves a hash": 40 of 40 pass
  (`cargo test --release -p bridge-core`), run after the last change to
  the core (the 40-byte notice). Invariant held after every step of the
  random runs.
- **Service and query service source**: type-check for wasm
  (`cargo check --target wasm32-wasip1 -p bridge -p r-bridge`) against
  relay `25b9271933`. NOT re-checked by me after the merge of
  `fb4d896079`.

## Written by the helper; NOT read and NOT rerun by me

Committed here as work in progress so that nothing is lost.

- `test/relay/src/lib.rs`: the stand-in relay on the hash shape.
- `service/src/tests.rs`: seven stand-in chain tests. The helper reports
  7 of 7 passing in a run made after its last change
  (`/tmp/bridge/standin-hash.log`, which will not survive a restart).
  I have not read the diff or rerun it.
- `service/src/real_tests.rs`: drafted on `relay-testing` at this tip,
  three tests (there and back with wrong-body refusals and the
  first-arrival flow; a Lock expired, voided by the real `relay.void`,
  its notice proven home, refunded once; the same for a Return).
  **These have never compiled or run.** While `real_tests.rs` does not
  compile, neither test module builds, the seven stand-in tests
  included: take `mod real_tests;` (service/src/lib.rs) and the
  `relay-testing` dev-dependency out to run the stand-in set alone.

## Half done, mine: the client plugin

`client-plugin/api/src/lib.rs`, `src/lib.rs`, `src/logic.rs`,
`src/query.rs`, `Cargo.toml` are rewritten for: receive = one press, two
transactions (relay's `prove_into`, then the wallet's actions);
`take_back` (refund plus into the balance, one transaction); `void`;
links that carry the body (base64, `-` and `_`); device keeps bodies.
**It has never been compiled**: the first type-check was stopped for the
pause. `client-plugin/tests/bridge.rs` is still the old shape and will
not build. `cli-view/`, `live/demo.sh`, `MOCK.md` and
`client-plugin/dist` are untouched (old shape).

## Chain tests that have never run

- All of `real_tests.rs` (above).
- On the stand-in, not written: a frozen vault or deposit and a sender
  who is gone, at refund; the twin chain id; a refusal while no channel
  is endorsed; days other than 1; the far edge of the void window; a
  forged notice on the endorsed channel. The core's tests cover each.
- `REFUNDS_VOIDED` switched off: untested anywhere.

## The clock question: not confirmed by me

In the helper's first run a transfer was still received after "one day"
had passed on the receiving tester chain. Its reading: the two tester
chains' clocks differ by some seconds, expiry is set by the sender's
clock and judged by the receiver's, and relay's `CLOCK_MARGIN` does not
apply to acceptance (it only keeps the proof longer on the sending
chain). The test harness now passes a day plus ten minutes. The helper SAW: exactly one day, still
accepted; a day plus 600 s, refused as expired. It did NOT measure the
difference between the two clocks: ten minutes is ample, not a derived
bound. The real-relay draft sets the receiving chain's clock to
`record.expires` exactly instead. I have not
checked this reading myself: confirm it in `relay-core` and by printing
both chains' times in the test before accepting the ten minutes.

## Other things to carry forward

- Where `relayBody` gets the body: the node's stored `sent` event. The
  tester has no `/sql`, so the form of `body` and `toChain` in the
  history rows was seen only through `relayBody` answering correctly.
- Relay's processed row is keyed (expires, channel, seq): on the
  stand-in, two forged records with one number and two expiries would
  both be accepted. No test does that; real proofs cannot.
- Open with the owner: a transfer to a chain that has not endorsed back
  can be neither received nor voided.
- Do not merge head here. The host's `tx_prove` arrives by merging the
  relay branch after it has merged head.

## The next step, exactly

1. Read the helper's diff of `test/relay/src/lib.rs` and
   `service/src/tests.rs`; settle the clock question; rerun the stand-in
   tests (`rs-test-Bridge`); only then treat them as verified.
2. Build and run `real_tests.rs`; fix; read; rerun.
3. Type-check the plugin (`cargo check -p bridge-client-plugin`), then
   rewrite `client-plugin/tests/bridge.rs`, then `cli-view`, `demo.sh`,
   `MOCK.md`; rebuild `client-plugin/dist`.
4. Report every number from runs made after the last change.
