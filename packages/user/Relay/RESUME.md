# Where the relay work stopped

gofractally/psibase#2448. Written at a pause; delete when the work is
taken up again.

## The tip

Branch `claude/relay-accept`. Its last commit is this file's. Before it:
`a8d1160cb9`, a merge of `bytemaster/head` (`a58b0f087f`) made just
before the pause; before that `e6f044539f`.

## What is done

- relay is given the hash of a body, never the body: `send(toChain,
  toService, bodyHash, days)`, `accept`, `void`, `notify(channel, seq)`,
  `listen`, `listening`, `checkpoint`, `register`. `INTERFACE.md` is the
  reference and is current.
- The processed record is one row keyed (expires, channel, seq).
- `Record` is open, 129 bytes; `Voided` is closed, 40 bytes; both pinned
  in relay-core's test as current.
- rly-echo is the example service (keeps bodies, answers `relayBody`,
  checks the body in `receive`).
- The client plugin: `prove_into`, `void`, `notify`, `carried`, provider
  settings. The carrier program: generic `receive` with the body from
  `relayBody`; `--void`; `--demonstrate`.
- `live/two-chains.sh` and `live/run.sh` are on this design.

## What was run, and at which commit

| What | Result | At |
|---|---|---|
| Chain tests, `cargo-psibase test -p rly-echo` | 19 of 19 | `fb4d896079` |
| relay-core host tests | 14 of 14 | `fb4d896079` |
| Plugin played-host tests | 9 of 9 | `fb4d896079` |
| Live pair, `live/run.sh` | A message each way, a wrong body refused, a second carry doing nothing, a void before expiry refused | `e6f044539f` |

NOTHING HAS BEEN BUILT OR RUN SINCE THE MERGE OF HEAD (`a8d1160cb9`): the
merge was clean, and that is all that is known of it.

## What was in flight: the next steps, in order

1. Build and test after the merge:
   `cd packages/user && cargo test --target aarch64-apple-darwin --target-dir <build>/host-target -p relay-core -p relay-client-plugin`,
   then in the build tree `nice ninja -j3 -k 0 Relay RelayTest` (node 22
   first on PATH), then `cargo-psibase test -p rly-echo -j 3`.
2. Replace the plugin's own declaration of the host call with the
   library's: delete `client-plugin/src/joined.rs`; in `prove_into` use
   `host::join_transaction(tx).evidence(verify_service, claim, proof)`
   for each piece (`rust/psibase_client_plugin/src/host.rs`,
   `SharedTransaction::evidence`). In `client-plugin/tests/relay.rs` the
   played `tx_prove` then decodes
   `psibase_client_plugin::host::api::args::tx_prove`.
3. The clpsi runs, on a fresh pair (`live/two-chains.sh <build> <dir>`,
   with `PSINODE_BIN` set to a node built into a target directory of its
   own; then regenerate `share/psibase/packages/index.json` with
   `make_package_index.sh` if only the Relay targets were built):
   - relay's own seat: `outside allow`, `set_provider`, `carried`, `void`;
   - another app's seat: a transaction opened there, `prove_into`
     attaching `verify-rly`'s evidence, that app's `receive` applied. This
     needs a small client plugin for rly-echo (it has none) and an
     account with a key on the receiving chain. It would be the first
     time a chain applies a transaction with attached evidence.
   clpsi is not built in this build tree; it has to be built from this
   branch.
4. `DEMO.md` still describes the inbox version: bring it to this design.

## What has never run on a live chain

- A message expiring, a void, the notice carried home (`carry --void`),
  `notify`, and a processed record being dropped. A message lives a day
  at least and a live chain's clock cannot be moved: these are in the
  chain tests only.
- `prove_into` and the plugin's `void` and `notify` against a real host:
  played in tests only.
- Anything at all since the merge of head.

## Known and open

- `host::MAX_CLAIM` is 64 bytes; relay's claims are 32-byte digests, so it
  no longer bites.
- The Bridge package on this branch is the old one, kept compiling by two
  lines in its plugin; it cannot receive until the bridge's own rebuild is
  merged.
- Waiting on the owner: whether a record names its channels (which would
  replace `listen` and endorsement); `endorse` is untouched meanwhile.
- Header v2 (`claude/rs-header-v2`): when it lands, relay-core's two
  `BlockHeader` literals, `relay-testing`'s block-log read and merkle's
  re-encoding of headers change to the helpers that branch adds.
- The live pair of this session (8827, 8829; `/tmp/relay/live2`) was
  stopped at the pause. The two older demo nodes on 8823 and 8825 were
  left running.
