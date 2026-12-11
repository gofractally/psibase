# Bitcoin bridge

`btcbridge`: bitcoin held in a 2-of-3 wallet, a token here, every deposit
and payment proven through the Bitcoin relay.

Owner: unassigned. State: needs work (stage A: the chain side; no page).
Not installed by default. Brought from `claude/btc-bridge-retire`
(e2f282e042) onto today's ledger.

```
apps/btc-bridge/
  psibase.json  profile.json  terms-of-service.md  appstore/
  service/            btcbridge: addresses, deposits, withdrawals, batches   -> server/service.wasm
    src/tests.rs        tests on a simulated chain, with Bitcoin (regtest) made in them
  query/              btcbridge+1: REST snapshots and the explorer's lookups -> server/query.wasm
  tests/walk.sh       the first-time walk of the money flow on a real chain, from the command line
  tests/bitcoin.py    what the walk needs of Bitcoin: blocks, a payment, proofs (no Bitcoin node)
  build.sh            ./build.sh makes btc-bridge.app/; ./build.sh test
```

The rules that need no chain (addresses, batches, fees, policy, proofs) are
the crate `btcbridge-core` in `../btc-relay/core`, with their 42 native tests.

```sh
./build.sh                        # the two services, then btc-bridge.app/
./build.sh test                   # 3 tests on a simulated chain
../../tools/check-app btc-bridge  # the four checks; deploys signing and btc-relay first
```

## What it depends on

- **`apps/btc-relay`** (`btcrelay`): which Bitcoin blocks are confirmed.
- **`apps/signing`** (`signhash`): the three providers' keys and signatures.
  Each provider runs `apps/signing/offchain/daemon`; it needs no Bitcoin
  node and knows nothing of Bitcoin.
- **`tokens`**: the bridge's token, one unit per satoshi. What the bridge
  credits is HELD FOR the account by the bridge (`btcbridge.<account>.16`),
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

## What changed in bringing it over (stage A)

- The old ledger's `mint` to the bridge then `credit` to the user, `debit`
  from the user, and the `withdrawals` sub-account are gone. Issue: `mint`
  (the issuer's own balance) and one transfer into what the bridge holds
  for the account. Lock: one transfer out of it into the bridge's own
  balance. The token has no NFT.
- The query service is `btcbridge+1` (was the account `r-btcbridge`) and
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

- **No page, no client plugin, no terminal view (stage B).** The legacy page
  and plugins were not brought: legacy pages are going. Until then a user's
  withdrawal needs tokens already held by the bridge for them; asking the
  wallet's plugin for a payment into the escrow is the client plugin's job.
- **The query service is REST and answers everybody** the addresses,
  requests and batches of any account (`/snapshot?owner=`), as it did. On a
  network where chain content is private that is to be decided, with the
  rework to GraphQL and connections.
- **The relay's `protect` is called by this account by name.**
- **Nobody is paid to bring headers and proofs or to broadcast.**
- **The harness of the source branch** (`demo/btcbridge`: Bitcoin Core,
  Homepage, the old Exchange demo) is not brought; the walk replaces its
  money flow without a Bitcoin node. A run against a regtest Bitcoin Core
  (the optional fifth check) is not written.
- **Not launch-ready**: three providers on one machine are not three
  custodians; no key rotation; no audit.
