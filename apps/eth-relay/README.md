# Ethereum relay

`ethrelay`: Ethereum's finality on this chain, for apps that need to prove
something happened on Ethereum (the Ethereum bridge). A service other apps
depend on; it has no page.

Owner: btc-eth session. State: live. Not installed by default.

```
apps/eth-relay/
  psibase.json  profile.json  terms-of-service.md  appstore/
  service/            ethrelay: committee, checkpoint, execution roots  -> server/service.wasm
    src/tests.rs        tests on a simulated chain
  validate/           ethrelay+255: checks the evidence; no database     -> server/validate.wasm
  core/               SSZ, BLS, RLP and trie proofs; shared with the relayer
    fixtures/           test evidence, and saved mainnet evidence
    examples/           make_fixture, dev_beacon (a TEST beacon chain)
    tests/fixture.rs    the test evidence is what make_fixture writes now
  offchain/relayer/   submits proofs (see below); NOT deployed
  tests/walk.sh       the first-time walk on a real chain, from the command line
  build.sh            ./build.sh makes eth-relay.app/; ./build.sh test; ./build.sh relayer
```

```sh
./build.sh                       # the relay and its validator, then eth-relay.app/
./build.sh test                  # core's proofs natively, and 3 tests on a simulated chain
./build.sh fixture               # writes core/fixtures/relay-fixture.json again (see below)
../../tools/check-app eth-relay  # the four checks, on a fresh chain
```

The wasm build of the validator compiles `blst` (C), so it needs the
wasi-sdk's compiler: `build.sh` takes it from the build tree's
configuration, or from `WASI_SDK_PREFIX`.

## The test evidence

`core/fixtures/relay-fixture.json` is what the tests here and the bridge's
tests read. It is made in the tree, in two steps, and one command runs
both:

```sh
../eth-bridge/build.sh fixtures
```

1. The bridge's generator (`apps/eth-bridge/offchain/fixtures`) runs the
   checked-in vault in an EVM and writes the blocks, the receipt proofs and
   the vault's account proof to
   `apps/eth-bridge/core/fixtures/vault-fixture.json`. The headers, the
   roots and the proofs are real (that app's README says how).
2. `core/examples/make_fixture.rs` wraps those blocks in a TEST beacon
   chain: a sync committee of one known key, 512 times, on a test network.
   The BLS signatures are real signatures of that key. Each beacon header
   commits to a block's hash, parent, roots and number, and to nothing
   else. `./build.sh fixture` runs this step alone.

`./build.sh test` fails when the checked-in file is not, byte for byte,
what `make_fixture` writes now (`core/tests/fixture.rs`).

`core/fixtures/mainnet-bootstrap.json` and `mainnet-finality.json` are
evidence saved from Ethereum mainnet. Nothing here makes them again.

## Evidence and objective state

The validator (`validate/`, the account `ethrelay+255`, in code
`ethrelay_core::VALIDATOR`) reads no database, writes none and calls no
service. It checks:

- Deneb/Electra/Fulu beacon header, execution payload and committee SSZ proofs;
- sync-committee BLS12-381 signatures, fork domains, canonical points,
  subgroup and infinity rules, and the 342 of 512 threshold;
- RLP execution headers and bounded Merkle-Patricia account and receipt
  membership, successful receipt status, and exact log positions.

Its claim is a 32-byte, domain-separated commitment to the fact. The
witness travels in the transaction's proofs, outside the action. The relay
recomputes the commitment from the fact the action states and requires that
claim in the transaction; then it binds the fact to its own network,
committee and checkpoint. The proof does not get to choose those.

`ethrelay` advances the committee and finality and keeps a bounded ring of
execution roots (16 to 8192). `backfill` authenticates an older execution
header by its child's parent hash. Initialisation is once, by the relay's
own account, with a checkpoint it must have verified independently. At most
seven committee periods may pass without progress; a separate freshness
window gates the apps that read it. Contradictory finality for one slot
freezes the relay. The security is Ethereum's light-client model, not full
validation.

## Public interface: actions

| Action | Who | What |
|---|---|---|
| `init(network_json, checkpoint, fact_json, history_limit, trust_slots, live_slots)` | the relay's own account, once | sets the network and the checkpoint, with its proof |
| `update(fact_json)` | anyone, with the proof | moves the committee and finality forward |
| `backfill(child, fact_json)` | anyone, with the proof | authenticates an older execution header by its child |
| `check(block) -> Header` | another service | the retained header; fails if the relay is not live or the block is not retained |
| `assertLive() -> Relay` | another service | the state; fails if the relay is paused or stale |
| `getState() -> Relay` | anyone | the state; fails before `init` |
| `findState() -> Option<Relay>` | anyone | the state, or none before `init`. For another app's query service, which cannot open this service's tables |
| `findHeader(block) -> Option<Header>` | anyone | a retained header by its block hash, or none; says nothing of liveness |

## The validator needs the producers

A claim can name a service only if its code row has the flag `isVerify`,
and only `setcode` itself (the network's authority) can set it. Deploying
the folder sets the validator's code on `ethrelay+255` and nothing more.
`tests/walk.sh` sets the flag as the test chain's own authority, in a step
marked **what a real network's producers must do**.

## The relayer

`offchain/relayer` (`eth-relayer`) builds and signs a transaction that
carries Ethereum evidence. **Who runs it: anyone** (it holds no custody
key, only the psibase account key of whoever pays for the transaction),
beside an Ethereum beacon node or API for the evidence.

```sh
./build.sh relayer
offchain/relayer/target/release/eth-relayer inspect witness.json
offchain/relayer/target/release/eth-relayer submit NODE_URL bundle.json account-key.pem
```

A bundle is `{"actions": [...], "witnesses": [...]}`. Each witness is
checked on this computer first, then sent as the proof of a claim naming
the validator. An action's arguments are packed from the service's schema:
for a service deployed as a folder, name the schema file with
`ETH_RELAYER_SCHEMAS=ethrelay=<folder>/server/service.schema.json`.

## What does not fit the shape yet

- **A deploy cannot make the validator usable**: the flag is the
  producers'.
- **No query service**: the relay's state is read by other services
  through its actions (`getState`, `check`). A page or a relayer that wants
  to read it without sending a transaction has nothing to ask.
- **A deploy registers no schema**, hence `ETH_RELAYER_SCHEMAS`.
- **The relayer is an outside program**, and the evidence has to come from
  an Ethereum node; nothing in the folder runs either. The walk uses a TEST
  beacon chain (`dev_beacon`: one known key, 512 times) and says so.
- **The icon is a placeholder mark** (the store has drawn none for it).
