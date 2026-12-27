# Bitcoin relay

`btcrelay`: Bitcoin's block headers on this chain, for apps that need to
prove something happened on Bitcoin (the Bitcoin bridge). A service other
apps depend on; it has no page. What a page of another app shows of it
(its newest block) is asked of the relay's client plugin, live.

Owner: unassigned. State: live. Not installed by default. Brought from
`claude/btc-bridge-retire` (e2f282e042: `packages/user/BtcRelay/service`, and
`packages/user/BtcBridge/core`, which both it and the bridge are built on).

```
apps/btc-relay/
  psibase.json  profile.json  terms-of-service.md  appstore/
  service/            btcrelay: headers, the selected chain, confirmations  -> server/btcrelay.wasm
    src/lib.rs          `ui`: what it says as it changes (one UI event, to everybody)
    src/tests.rs        tests on a simulated chain, with regtest headers mined in them
  query/              btcrelay+1: the relay's state, served as pql           -> server/btcrelay-query.wasm
  client-plugin/      the relay's state, kept and answered live              -> client/client-plugin.wasm.br
    api/                its interface, and the schema of its live query (schema.bin, schema.graphql)
    tests/              the node played: live.rs, schema.rs
  core/               Bitcoin rules that need no chain (see below)
    tests/              42 native tests, with saved mainnet and signet blocks
  tests/walk.sh       the first-time walk on a real chain, from the command line
  build.sh            ./build.sh makes btc-relay.app/; ./build.sh test
```

```sh
./build.sh                       # the relay, then btc-relay.app/
./build.sh test                  # core natively (43), the plugin's (11), and 5 tests on a simulated chain
../../tools/check-app btc-relay  # the four checks, on a fresh chain
```

The psibase crates come from this repository, not from crates.io:
`./build.sh` writes `.cargo/config.toml` (`tools/configure.mjs`), which
points each at the checkout. Run it once before any `cargo` command of your
own. Without that file cargo takes `psibase 0.29.0` from crates.io, which is
older than the tree (it knows nothing of long account names) and must not
be used.

## Public interface: actions

| Action | Who | What |
|---|---|---|
| `init(network, checkpoint_height, context, required)` | the relay's own account, once | the network (`bitcoin`, `signet`, `regtest`), the trusted block and the headers before it that the timestamp and difficulty rules need, and how many confirmations a proof needs (1 to 144) |
| `headers(headers)` | anyone | up to 32 headers, each on a block the relay has, with its proof of work |
| `signetHeaders(blocks)` | anyone | signet: each header with its coinbase transaction and Merkle branch, from which the block's signature is verified |
| `protect(block)` | `btc` only | a block the bridge has relied on: a fork that would undo it pauses the relay |
| `setRequired(required)` | the relay's own account | the confirmation depth; on mainnet it may only be raised |
| `check(block) -> HeaderRow` | another service | the header, if the relay is live and the block is confirmed on the selected chain; fails otherwise |
| `assertLive()` | another service | fails if the relay is paused or its tip is more than six hours old |
| `getState() -> Relay` | anyone | the state; fails before `init` |
| `findState() -> Option<Relay>`, `findHeader(block) -> Option<HeaderRow>`, `findAt(height) -> Option<HeaderRow>` | anyone | the same rows (by hash, or by height on the selected chain), or none. For another app's query service, which cannot open this service's tables |
| `shown() -> Option<Shown>` | anyone | the relay as a page shows it (network, newest block's height and time, confirmations, stopped and why), or none before `init`: what the UI event says. For the relay's own query service |
| `shownHeaders(count) -> Vec<ShownHeader>` | anyone | the newest blocks of the selected chain as a page lists them (height, hash, the block's own time), newest first, at most 100, none before the trusted block: what the `Header` UI event says of each. For the relay's own query service |

## What a page shows of it: one way, and live

```
service `btcrelay`  --UI event-->  the relay's client plugin  --live answers-->  another app's plugin  -->  its page
```

- The service SAYS its state, whole and to everybody, each time what a
  page shows of it changes (`ui::RelayUi::State`: set up, another newest
  block, another number of confirmations, stopped). One event for all the
  headers of a transaction; none for headers that change nothing shown.
- The relay's client plugin keeps that state: read once from `btcrelay+1`
  (`relay { network height time required paused reason }`), then replaced
  by each event with no read. It answers ONE live query, `relay`, against
  the schema it publishes (`client-plugin/api/schema.bin`), to anybody: a
  view or another app's plugin.
- The Bitcoin app's plugin keeps that query open
  (`psibase_client_plugin::live::watch("btcrelay", ...)`) and shows the
  relay's newest block beside the bridge. It follows no events but its
  own service's, and reads the relay never.

## Rules

Initialisation commits a trusted block, its height, the network and the
timestamp and difficulty context, once, by the relay's own account. After
that headers are permissionless. The relay checks proof of work; the
target's sign, overflow and limit; the link to the parent; the median of
the last eleven timestamps and the two-hour future limit; and, on mainnet
and signet, the exact difficulty change every 2016 blocks. Fork choice is by
accumulated work, not height. A fork is followed back at most 129 blocks,
and never below a block the bridge has protected: either pauses the relay.

Whoever sets it up must choose a genuinely trusted block: on mainnet a
recent one verified independently. Headers plus inclusion proofs are what a
light wallet checks (SPV), not validation of transactions or of the coin
set.

## core

`core/` (the crate `btcbridge-core`) holds what needs no chain: header and
proof-of-work rules for the three networks, signet's block signatures (BIP
325), transaction-inclusion proofs, and ALSO the Bitcoin bridge's own rules
(deposit addresses, batches, fees, policy). It is here because the relay is
the lower of the two apps and the bridge depends on it; splitting the
bridge's half out is not done.

## What does not fit the shape yet

- **`protect` names one account in code**: only `btc` may call it. A
  second app that relies on the relay cannot protect what it relied on.
- **The plugin has no terminal view**, and the relay still has no page.
- **Nobody is paid to bring headers.** The legacy page's header sync (and
  its plugin, not brought: legacy pages are going) did it from a browser; a
  keeper is not built. The walk brings headers it mines itself.
- **The walk's Bitcoin network is regtest, mined by the walk**, not Bitcoin
  Core. An end-to-end run against a regtest Bitcoin Core is the optional
  fifth check of the Bitcoin bridge.
- **The icon is a placeholder mark** (the store has drawn none for it).
