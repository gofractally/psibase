# Ethereum relay

`ethrelay`: Ethereum's finality on this chain, for apps that need to prove
something happened on Ethereum (the Ethereum bridge). A service other apps
depend on; it has no page. What a page of another app shows of it (its
finality, the headers it holds) is asked of the relay's client plugin,
live.

Owner: btc-eth session. State: live. Not installed by default.

```
apps/eth-relay/
  psibase.json  profile.json  terms-of-service.md  appstore/
  service/            ethrelay: committee, checkpoint, execution roots  -> server/service.wasm
    src/lib.rs          `ui`: what it says as it changes (two UI events, to everybody)
    src/tests.rs        tests on a simulated chain
  query/              ethrelay+1: the relay's state and its headers, as pql -> server/query.wasm
  client-plugin/      the same, kept and answered live                  -> client/client-plugin.wasm.br
    api/                its interface, and the schema of its live query (schema.bin, schema.graphql)
    tests/              the node played: live.rs, schema.rs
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
./build.sh                       # the relay, its query service, its validator and its plugin, then eth-relay.app/
./build.sh test                  # core's proofs natively (5), the plugin's (15), and 5 tests on a simulated chain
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
../ethereum/build.sh fixtures
```

1. The bridge's generator (`apps/ethereum/offchain/fixtures`) runs the
   checked-in vault in an EVM and writes the blocks, the receipt proofs and
   the vault's account proof to
   `apps/ethereum/core/fixtures/vault-fixture.json`. The headers, the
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
| `shown() -> Option<Shown>` | anyone | the relay as a page shows it, or none before `init`: what the `State` UI event says. For the relay's own query service |
| `shownHeaders(count) -> Vec<ShownHeader>` | anyone | the headers the relay took last (number, hash), the newest taken first, at most 100: what the `Header` UI event says of each. For the relay's own query service |

## What a page shows of it: one way, and live

```
service `ethrelay`  --UI events-->  the relay's client plugin  --live answers-->  another app's plugin  -->  its page
```

The service SAYS what changed, to everybody (`service/src/lib.rs`, `ui::RelayUi`):

| Event | Members | Most bytes | When |
|---|---|---|---|
| `State` | `network` (text, 64), `slot`, `root` (text, 64), `time`, `period`, `kept`, `capacity`, `stale_at`, `expires_at`, `paused`, `reason` (text, 160) | 345 | the relay was set up, finality moved on, it holds one header more, or it stopped. The state whole. At most one for an action, and none when nothing in it changed (a proof sent again) |
| `Header` | `number`, `hash` (text, 64) | 74 | the relay took this execution header (`init`, `update`, `backfill`). One for each header taken, before that action's `State`. None for a header it holds already |

- `network` is the genesis validators root. `slot`, `root` and `time` are
  the finalized beacon block and its slot's time. `kept` of at most
  `capacity` execution headers are held. From `stale_at` (a time of this
  chain's clock) `check` and `assertLive` fail until finality moves on.
  From `expires_at` no `update` is taken. Both are times, not flags:
  nothing is said, and nothing is read, when one passes.
- A hash is said as the relay's rows hold it: 64 lower-case hex digits.
- An action takes at most one header, so it says at most one `Header` and
  one `State`. `backfill` says its `Header`, and a `State` while the relay
  holds fewer than `capacity` (after that `kept` no longer changes). A
  transaction with several actions says each action's. Nothing but the
  transaction's own limits bounds how many that is.
- The query service (`ethrelay+1`, `query/`) answers the same from the
  tables, as pql: `relay { network slot root time period kept capacity
  staleAt expiresAt paused reason }` (null before `init`) and `headers {
  number hash }`, the headers taken last, the newest taken first, at most
  100. It asks the service's `shown` and `shownHeaders`.
- The relay's client plugin keeps both: read once from `ethrelay+1`, then
  each event is put in place with no read. It answers live queries of
  `relay` (with `ready`, false before `init`) and `headers` against the
  schema it publishes (`client-plugin/api/schema.bin`), to anybody: a view
  or another app's plugin. Each answer says whether the node sends the
  plugin the relay's events (`followed`). A visitor is not followed: for
  a visitor the relay is read each time a query is opened.
- The headers are listed as taken, not by number: a parent brought by
  `backfill` comes before its child. The plugin keeps the newest 100, and
  no more than `capacity`.

The tests hold the three to one another. On a simulated chain
(`service/src/tests.rs`) the service must say exactly these events for
`init`, `update`, `backfill`, a proof sent again (none) and a stop, and
the query service must answer the same after each. The plugin's tests
(`client-plugin/tests/live.rs`) play the node with those same events and
that same answer. `tests/walk.sh` asks the deployed query service the
plugin's own query.

## The validator needs the producers

A claim can name a service only if its code row has the flag `isVerify`,
and only `setcode` itself (the network's authority) can set it. Deploying
the folder sets the validator's code on `ethrelay+255` and nothing more.
`tests/walk.sh` sets the flag as the test chain's own authority, in a step
marked **what a real network's producers must do**.

## Evidence in another app's transaction: `attach`

An app whose action needs an Ethereum fact (the Ethereum bridge's
`deposit`, `complete`, `relay`) does not name the validator itself. A
client's host takes evidence for `ethrelay+255` from the relay's own
plugin and from no other (gofractally/psibase#2954), so the other app's
plugin opens its transaction, adds its own action, and hands the
transaction to this plugin:

```
attach(tx, fact, witness) -> claim
```

- `tx` is the open transaction's handle. `fact` is the fact as JSON text,
  at most 32,768 bytes; `witness` is the witness as JSON bytes, at most
  196,608 (`ethrelay_core::MAX_WITNESS`).
- The plugin reads both with the validator's own types
  (`ethrelay-core`, no unknown member, the witness of the fact's kind)
  and refuses what does not read, before its host is asked anything.
- It attaches ONE piece of evidence to that transaction: for
  `ethrelay+255`, the claim `Fact::commitment()`, the witness bytes as
  they were handed over. It adds no action, submits nothing and reads
  nothing, so nobody is asked a question for it.
- It answers the claim (32 bytes). The caller compares it with the claim
  its own action looks for and submits its transaction, or drops it.
- **Whether the witness proves the fact is not looked at in the client.**
  That is the validator's work, on the chain: a transaction whose
  evidence fails it is refused there, whole.
- Anybody's plugin may call it: what it attaches is a proof the chain
  checks, of a fact about Ethereum, and it says nothing of the caller or
  the user.

`client-plugin/tests/attach.rs` holds this behind a played host, with the
test evidence's facts, witnesses and recorded claims.

## The relayer

`offchain/relayer` (`eth-relayer`) builds and signs a transaction that
carries Ethereum evidence. **Who runs it: anyone** (it holds no custody
key, only the psibase account key of whoever pays for the transaction),
beside an Ethereum beacon node or API for the evidence.

```sh
./build.sh relayer
offchain/relayer/target/release/eth-relayer inspect witness.json
offchain/relayer/target/release/eth-relayer submit https://NODE bundle.json account-key.pem
```

**The node's address is `https://` and nothing else.** A node serves
nothing over plain HTTP (such a port only answers a redirect), so given an
`http://` address the relayer says so and stops, before it reads the bundle
or a key and before it connects to anything. It follows no redirect: a node
that answers one is not the node that was named. (So it asks nothing of the
network's bare name, which answers a redirect to the front page: the head
block and the transaction go to `transact.<name>`, a schema is read at
`packages.<name>`.) A network with a
certificate authority of its own (a development chain) is named as for the
`psibase` command: `PSIBASE_CA=<the directory that holds ca.pem, or a PEM
file>`, trusted beside the machine's own authorities.

A bundle is `{"actions": [...], "witnesses": [...]}`. Each witness is
checked on this computer first, then sent as the proof of a claim naming
the validator. An action's arguments are packed from the service's schema:
for a service deployed as a folder, name the schema file with
`ETH_RELAYER_SCHEMAS=ethrelay=<folder>/server/service.schema.json`.

## What does not fit the shape yet

- **A deploy cannot make the validator usable**: the flag is the
  producers'.
- **Nothing opens the plugin's query yet.** The Ethereum bridge's query
  service still asks the relay itself (`findState`, `findHeader`) for what
  the bridge's page shows of it.
- **The plugin has no terminal view**, and the relay still has no page.
- **The relay does not know its newest final execution block.** Its row
  holds the finalized beacon slot and root; no row says which header that
  block carries. So `State` names no execution block, and the headers are
  listed as taken. A header's time is not held either.
- **A hash is said as text**, not as 32 bytes, as the tables hold it.
- **The events were seen on a simulated chain only.** The walk reads the
  query service on a real node; it follows no events.
- **A deploy registers no schema**, hence `ETH_RELAYER_SCHEMAS`.
- **The relayer is an outside program**, and the evidence has to come from
  an Ethereum node; nothing in the folder runs either. The walk uses a TEST
  beacon chain (`dev_beacon`: one known key, 512 times) and says so.
- **The icon is a placeholder mark** (the store has drawn none for it).
