# Bitcoin

One app, the account `btc`, with two parts on one page
(gofractally/psibase#2335):

- **Wallet**: a person's own bitcoin. Its keys are the vault's
  (gofractally/psibase#2334): the page asks the vault for public keys and
  signatures and never holds a private key. It has no part on the chain.
- **Bridge**: bitcoin held in a 2-of-3 wallet, a token here, every deposit
  and payment proven through the Bitcoin relay.

They were two apps (`apps/btc-wallet`, pages only, and `apps/btc-bridge`,
services only). They are one because a deposit IS a payment from the
wallet to the bridge's address, and a withdrawal is paid to the wallet's
own address. The SERVICES are unchanged and stay separate from the relay
(`apps/btc-relay`) and the signing app (`apps/signing`).

Owner: unassigned. State: needs work (see the end). Not installed by
default: a person adds it from the store, and it runs in the dock.

```
apps/bitcoin/
  psibase.json  profile.json  terms-of-service.md  appstore/
  service/            btc: addresses, deposits, withdrawals, batches       -> server/service.wasm
    src/lib.rs          `ui`: what it says as it changes (UI events), to whom it concerns
    src/tests.rs        tests on a simulated chain, with Bitcoin (regtest) made in them
  query/              btc+1                                                -> server/query.wasm
    src/graphql.rs      what the page shows, asked by the client plugin as the signed-in account;
                        one schema, served as pql only (`/pql`, `/pql-schema`)
    src/lib.rs, explorer.rs   REST snapshots and the explorer's lookups (as before)
  client-plugin/      the bridge half of the app, and the way to the wallet's keys  -> client/client-plugin.wasm.br
    api/                its interface, and the schema of its live queries (schema.bin, schema.graphql)
    src/live.rs         what it keeps of the bridge, how the service's events change it, and its answers
    tests/              the node and the wallet's plugin played: live.rs, schema.rs, page_queries.rs
  site/               the page (React, TypeScript; BDK in WebAssembly follows the wallet's coins)
    src/queries/          what the page shows of the bridge, as queries; prepared by the build into src/generated
    src/lib/live.ts       the page's open live queries; hooks/use-live-query.ts for a component
    src/fixtures/         the plugin's own answers (written by its tests), which the page's tests read
    src/lib/bitcoin/      addresses, coins, fees, transactions, the Esplora client; unit tests beside each
    src/lib/keys-vault.ts the only way to a key: the vault, through the client plugin (keys-plugin.ts)
    src/lib/bridge.ts     what the page makes of the bridge's answers; bridge-plugin.ts reaches the plugin
  tools/page-queries.mjs  prepares the page's queries (PSIO's compiler, built here where the build tree has none)
  tests/walk.sh       the first-time walk: sets the bridge up from the command line, then browser.mjs
  tests/browser.mjs   the browser walk, in the dock; each check says the fault it catches
  tests/chain-setup.sh  for the walk's chain only: the Regtest server in the deployed content policy
  tests/side.sh, lib.sh, bitcoin.py   what the walk needs of Bitcoin and of the bridge's open actions (no Bitcoin node)
  build.sh            ./build.sh makes bitcoin.app/; ./build.sh test
```

The rules that need no chain (addresses, batches, fees, policy, proofs) are
the crate `btcbridge-core` in `../btc-relay/core`, with their native tests.

```sh
./build.sh                     # the page, the plugin, the two services, then bitcoin.app/
./build.sh test                # the plugin's tests, the page's, and the service's on a simulated chain
../../tools/check-app bitcoin  # the four checks; deploys signing and btc-relay first
```

On a build tree configured for the Rust tester, `build.sh` runs
`psitest-rs` (it sets `CARGO_PSIBASE_PSITEST` and `PSIBASE_DATADIR`).

## The page

As approved on 2026-12-13 ("build it as shown"):

```
 [ Wallet ]  [ Bridge ]  [ Settings ]        ( Testnet4 v )

 WALLET  your own bitcoin, keys in your vault
   Balance   0.0150 tBTC              [ Send ]  [ Receive ]
   Activity
 BRIDGE  bitcoin held 2-of-3, a token on this network
   On this network   0.0050 BTC  held for you
   [ Move bitcoin in ]            [ Move bitcoin out ]
   In progress
     Deposit   0.0020   3 of 6 confirmations
     Withdraw  0.0010   batch 12, signed 2 of 3
   Relay: Bitcoin block 91,204, 4 minutes ago
```

What the drawing left open, and what was chosen (each is small to change):

- **One page.** The Wallet and Bridge parts are one scrolling page, as
  drawn. The Wallet and Bridge places of the first line are that page at
  the part named (`/` and `/bridge`); Settings is a screen of its own.
- **Settings** holds what the wallet's held: the Bitcoin network, the kind
  of address, the account's wallets, the recovery phrase, the vault, the
  Bitcoin data servers, appearance. Nothing of the bridge is a setting.
- **Send, Receive** are the wallet's screens, unchanged.
- **Move bitcoin in** (`/bridge/in`): an amount; the account's deposit
  address (asked of the bridge the first time: one transaction); then the
  wallet's Send screen, filled in with that address and amount. The person
  reviews and the vault signs, as for any payment.
- **Move bitcoin out** (`/bridge/out`): an amount, the address (the
  wallet's own next unused address unless another is written), the most to
  pay in network fees (0.0001 unless changed); what is set aside is shown
  before the one transaction is sent.
- **In progress**: a deposit is a payment in the wallet's own history to
  one of the account's deposit addresses that the bridge has not credited;
  its confirmations are Bitcoin's as the wallet reads them, "of" what the
  relay requires. A withdrawal is the account's request until it is
  paid; while it is in no batch yet its line has Cancel.
- **Which Bitcoin network.** A bridge holds its bitcoin on ONE network,
  the relay's. Where the wallet is looking at another, the Bridge part
  still shows what is held and says so, with one button that switches the
  wallet; the two Move buttons are offered only on the bridge's network.
- **Regtest.** The relay knows `bitcoin`, `signet` and `regtest`; the
  wallet knew Bitcoin, Testnet4 and Signet. Regtest is added to the
  wallet, offered only where this network's bridge is on it (a development
  chain), read from `http://127.0.0.1:3002` (a developer's own Esplora).
  THE PACKAGED CONTENT POLICY DOES NOT NAME THAT ADDRESS: a deployment on
  a chain whose bridge is on regtest adds it to `connect-src` in the
  folder's `psibase.json` and `site/_csp` before it deploys, as the walk's
  `tests/chain-setup.sh` does for its own chain.

## How the page reaches things

- **The vault**, for the wallet's keys: through the app's own client
  plugin, like everything else (`site/src/lib/keys-vault.ts`,
  `keys-plugin.ts`; the plugin's `wallet_*` methods). The page asks for an
  extended public key at a path, or for signatures of 32-byte digests it
  computed, by the key at a path; the plugin hands the question to the host
  (`host::vault_xpub`, `vault_sign`, ...), which knows whose plugin asks and
  has the vault answer for THIS APP'S OWN keys. The host answers only this
  app's plugin, and only inside a call a page of this app began. The keys
  are the ones the wallet always had: the app's sub-seed `bitcoin` (a
  24-word phrase, BIP32 on secp256k1; `m/84'/coin'/0'` and
  `m/86'/coin'/0'`) and the phrases a person brought in. They are the
  vault's keys OF THIS APP'S ACCOUNT (the vault makes an app's sub-seed
  from the app's account and the name `bitcoin`): the wallet of `btc` is
  another wallet than `bitcoin`'s was, as that was another than
  `btcwallet`'s. A wallet is carried over by its recovery phrase: shown
  by the app at the old account, brought in at the new one. Nobody is
  asked by the vault when a payment is signed: the page's review screen
  is where a person agrees.
- **The bridge**, through the app's own client plugin and nothing else
  (`clientPlugin()`, as the account the page shows). Data goes ONE WAY:

  ```
  service `btc`  --UI events-->  client plugin  --live answers-->  page
        ^                                                            |
        +------------- the plugin's intents (actions) <--------------+
  ```

  WHAT THE PAGE SHOWS is the answer of two live queries, prepared when
  the page is built (`site/src/queries`): `bridge.graphql` (whose answer
  it is, the bridge, what is the account's own) and `credited.graphql`
  (which of the wallet's payments the bridge has credited). The plugin
  answers each at once and again whenever its answer changes; the page
  reads nothing by a call, asks nothing twice, has no Refresh for the
  bridge and no timer that reads it.

  WHAT THE PLUGIN KEEPS it read once from `btc+1` (as the signed-in
  account, at the block of the newest event it has) and then changes by
  what the service SAYS (`service/src/lib.rs`, `ui::BridgeUi`): `Terms`
  to everybody (set up, stopped, a figure changed), and to the account
  concerned `Address`, `Credited`, `Request` (a withdrawal's whole row at
  each step: asked for, in a batch, paid, cancelled) and `Signed` (how
  many of the three have signed its batch). An event is folded into what
  is kept with no read. Two things on the page are ANOTHER APP'S TO SAY,
  and the plugin watches that app's plugin for each (a live query of its
  own, kept open; it follows no events but its own service's): what the
  bridge HOLDS for the account is the wallet's (`tokens`, `heldBy`), and
  the relay's newest block and the confirmations needed are the relay's
  (`btcrelay`, `relay`). Their word is the figure shown.

  WHAT THE PAGE DOES is one of three intents: `deposit_address`,
  `withdraw`, `cancel`. The plugin sends the service's own action
  (`newAddress`, `withdraw`, `cancel`) and the host signs; what changed
  comes back as the service's events, here and on every other device of
  the account. The page fetches nothing of the chain and builds no
  transaction.
- **Bitcoin**, for the wallet: public Esplora servers, fetched by the page
  (named in the content policy). As before; see the end.

## What the bridge depends on

- **`apps/btc-relay`** (`btcrelay`): which Bitcoin blocks are confirmed.
- **`apps/signing`** (`signhash`): the three providers' keys and signatures.
  Each provider runs `apps/signing/offchain/daemon`; it needs no Bitcoin
  node and knows nothing of Bitcoin.
- **`tokens`**: the bridge's token, one unit per satoshi. What the bridge
  credits is HELD FOR the account by the bridge (`btc.<account>.16`),
  which the account may withdraw into its own balance once it has accepted
  the token. A withdrawal's allowance is taken out of what is held. Nothing
  is minted to, credited to or debited from an account's balance.
- **Somebody with a Bitcoin node**, to bring headers and proofs and to
  broadcast the signed transactions. Anyone can.

## Custody and signing

The bridge asks the signing app for three keys it owns, one from each
provider, and is set up on a policy that names exactly those keys for the
Bitcoin network the relay follows. Deposit address `i` is
`wsh(sortedmulti(2, A/0/i, B/0/i, C/0/i))`; change uses branch 1 and the
batch's number. An address is bound to the account that asked for it, for
good; whoever proves a deposit never chooses who is credited.

The bridge determines the whole unsigned transaction: inputs by
(confirmation height, txid, output), payments by request number, version,
lock time, sequences, fee rate and change. `requestSigs` computes each
input's BIP143 digest and asks for it under the provider's key; the
daemons sign finalized digests only; `gather` checks their signatures
against the transaction and, with two signers, assembles it. A fee
replacement (`bump`) keeps every input and payment and reduces change.

## Accounting

```
tracked reserve                  = what the bridge has issued and not retired (liability)
the bridge's own balance         = the allowances locked for withdrawals (escrow)
the token's issued - retired    <= liability
```

checked after every action that moves funds. A withdrawal locks amount +
fee limit + service fee; on proof of payment the amount and the miner's
fee actually paid are retired, the rest of the limit goes back to what is
held for the owner, and the service fee to what is held for the treasury.

## What changed in bringing the bridge over (stage A)

- The old ledger's `mint` to the bridge then `credit` to the user, `debit`
  from the user, and the `withdrawals` sub-account are gone. Issue: `mint`
  (the issuer's own balance) and one transfer into what the bridge holds
  for the account. Lock: one transfer out of it into the bridge's own
  balance. The token has no NFT.
- The query service is `btc+1` (was the account `r-bitcoin`) and
  asks for no flag. It used `isPrivileged` to open the relay's, the signing
  service's and the ledger's tables; it now ASKS them (`btcrelay.findState`,
  `findHeader`, `findAt`; `signhash.findRequest`; `tokens.getToken`). What
  the bridge holds for an account is answered to that account only
  (`heldFor`, added); an account's balance is no longer answered here at all.
- Two read actions added: `getState` (the bridge's state) and
  `findRevision(batch, rev)` (a batch's plan and, once signed, its
  complete transaction): what whoever broadcasts and proves a batch needs,
  without a session at the query service.
- New: tests on a simulated chain (there were none).

## What does not fit the shape yet, and why "needs work"

- **A step on the vault's own page** (the recovery phrase, bringing a
  wallet in, unlocking) takes the tab to the app's own address and back
  (`site/src/slots.tsx`, gofractally/psibase#2514).
- **An answer never says it is pending** (`pending` is always false): a
  withdrawal asked for appears when its transaction is in a block.
- **The plugin still sends the query service text** (`host::read`), which
  its host compiles against the schema `btc+1` publishes (`/pql-schema`;
  the service parses no text and links no async-graphql). The service's
  tables still derive async-graphql's object for their history events.
- **The service's history events** (`Deposited`, `Requested`, ...) are
  still the node's history events; nothing of the page reads them.
- **The plugin's lists are the newest 50 rows, not connections**, and it has
  no terminal view and no card.
- **Moving out takes only from what the bridge holds for the account.**
  Putting more in from the account's own token balance is the wallet's
  (`tokens`) transfer and its question; the plugin does not ask it yet.
- **The page fetches Bitcoin's servers itself**; the per-app list of
  outside hosts a person sets (gofractally/psibase#2456) is not used.
- **The REST query answers everybody** the addresses, requests and batches
  of any account (`/snapshot?owner=`), as it did; the page no longer uses
  it. The pql door answers an account its own rows only.
- **The relay's `protect` is called by this account by name.**
- **Nobody is paid to bring headers and proofs or to broadcast**, and
  nothing in the page does it: somebody with a Bitcoin node must.
- **Not launch-ready**: three providers on one machine are not three
  custodians; no key rotation; no audit.
