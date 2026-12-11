# Ethereum bridge

`ethbridge`: ETH held in a 2-of-3 vault on Ethereum, a token here, every
deposit and payment proven through the Ethereum relay.

Owner: unassigned. State: needs work (see the end). Not installed by default.
Brought from `claude/ethbridge-stack-4` (3a94d28640) onto today's ledger.

```
apps/eth-bridge/
  psibase.json  profile.json  terms-of-service.md  appstore/
  service/            ethbridge: deposits, withdrawals, batches   -> server/service.wasm
    src/tests.rs        tests on a simulated chain, with the relay and signing beside it
  query/              ethbridge+1: GraphQL (and the REST answers)  -> server/query.wasm
  core/               amounts, the EIP-712 digest, calldata; fixtures/
  client-plugin/      the client plugin (its own workspace)        -> client/client-plugin.wasm.br
    api/                its interface: what a view links
    tests/bridge.rs     the plugin against a scripted host
  cli/                the terminal view (its own workspace)        -> cli/cli.wasm.br
  site/               the page: plain files, a view of the plugin
  offchain/contracts/ EthVault.sol, its build record and runtime hash; NOT deployed here
  tests/walk.sh       the first-time walk on a real chain, from the command line
  tests/page.mjs      the page's browser test as it was on the source branch; NOT run yet
  build.sh            ./build.sh makes eth-bridge.app/; ./build.sh test
```

```sh
./build.sh                        # everything, then eth-bridge.app/
./build.sh test                   # core, the plugin (23), the terminal view (6), 2 tests on a simulated chain
../../tools/check-app eth-bridge  # the four checks; deploys signing and eth-relay first
```

## What it depends on

- **`apps/eth-relay`** (`ethrelay`, and its validator `ethrelay+255`): which
  Ethereum blocks are final. A network's producers must have marked the
  validator (`isVerify`); see that app's README.
- **`apps/signing`** (`signhash`): the three providers' keys and signatures.
  Each provider runs `apps/signing/offchain/daemon`.
- **`tokens`**: the bridge's token. What the bridge credits is HELD FOR the
  account by the bridge (`ethbridge.<account>.16`), which the account may
  withdraw into its own balance once it has accepted the token. A
  withdrawal's allowance is taken out of what is held; where that is not
  enough, the client plugin ASKS the wallet's plugin for the difference
  (`request_payment`) and adds its own `withdraw` to the same transaction.
  It never builds a transfer itself.
- **`apps/eth-relay/offchain/relayer`**: publishes proofs. Anyone runs it.
- **An Ethereum node** and the vault contract deployed there
  (`offchain/contracts/EthVault.sol`). **Who deploys it: whoever sets the
  bridge up, once**, with the three providers' derived keys.

## ETH custody and accounting

`offchain/contracts/EthVault.sol` is a minimal Solidity 0.8.30 vault. It has no owner sweep,
upgrade, key rotation, arbitrary-call authority or gas reimbursement mechanism.
Three independent providers use the signing app (`signhash`, `apps/signing`).
`ethbridge` owns a distinct key from each provider and uses child path `[0,0]`.
The daemon only sees Psibase key/hash requests and needs no Ethereum RPC.

Initialization requires a finalized account proof of the **compiled runtime code
hash** and the constructor's `Configured` event in the same authenticated block.
The event must match the deployment identity, Ethereum chain ID and all three
bridge-owned derived public keys. The exact Solidity build settings, ABI,
bytecode and runtime hash are retained in `offchain/contracts/EthVault.json` and
`offchain/contracts/runtime.keccak`.

Deposit via `vault.deposit(uint64 recipient)` with an integral number of 10-gwei token units.
The recipient is the exact Psibase account number, not the proof publisher or an
Ethereum address. Plain ETH sends are rejected. A finalized successful deposit
receipt mints once, with the default 0.10% deposit fee split equally between the
treasury and first valid proof publisher. All units and fees are integers.

The native token uses **8 decimals**, Psibase’s supported maximum, so one unit is 10 gwei. An 18-decimal u64
token would hold at most about 18.446744 ETH in total units. The vault rejects
deposits finer than 10 gwei; the bridge never truncates wei silently.

Withdrawals escrow principal plus the initialized service fee. Queued requests
can be cancelled only by their owner. Batches select request IDs in order after
five minutes or the initialized request threshold (1–32). Only one batch is
outstanding at a time. The contract constructs the exact payments and EIP-712
digest, binding chain ID, vault address, deployment identity, nonce and ordered
address/amount pairs. Signers authorize only finalized generic hash requests.
Two signatures are converted to canonical Ethereum form and ordered by recovered
address; anyone may broadcast the resulting calldata and pay Ethereum gas.

The vault **allocates** signed payments to recipient-specific claimable balances.
Anyone can call `claimFor(recipient)` to deliver those funds to that exact address.
A rejecting recipient leaves its own allocation claimable and cannot block the
whole batch. After a finalized `BatchExecuted` proof, Psibase burns paid principal
and transfers the already backed service fee. There are no timeout refunds of
committed withdrawals. Claim gas is paid by the caller, not taken from reserves.

The checked accounting invariants are:

```
tracked unallocated reserve = bridge-issued liability
native withdrawal subaccount = sum of locked request allowances
native token current supply <= bridge-issued liability
```

Allocated ETH is a direct obligation to the signed Ethereum recipient and no
longer backs a Psibase token. The vault's `allocated` counter prevents a later
batch from reusing it. Sparse proofs are not a complete balance/deposit-history
audit. Custody/governance trust remains comparable to the BTC 2-of-3 design.
The token retains bridge mint administration and is unrecallable; do not describe
it as an immutable-admin margin asset.

## What changed in bringing it over

- `tokens2` is `tokens`: a transfer has `flags` and `terms`; the held
  escrow's offer is "trustee and beneficiary may withdraw"; a token has no
  NFT (the bridge is its issuer for good); supply is `issued - retired`.
- The validator is `ethrelay+255`, not `verify-eth`.
- The query service asks for no flag: it used `isPrivileged` to open the
  relay's and the signing service's tables. It now ASKS them
  (`ethrelay.findState`, `ethrelay.findHeader`, `signhash.findRequest`,
  added for this), and ends with `serve_site`.
- The client plugin's withdraw asks the wallet with `request_payment`
  (the wallet's `deposit_into` is gone).

## What does not fit the shape yet, and why "needs work"

- **The page's browser walk is not run.** `tests/page.mjs` is the source
  branch's and expects that branch's sign-in helpers; `tests/walk.sh` is a
  command-line walk of the money flow instead.
- **From a browser a proof cannot be published** (the host carries no
  evidence yet); the page says so. The terminal client or the relayer does.
- **The vault and an Ethereum node are outside programs.** The walk uses the
  fixture's private development EVM (saved proofs) and a TEST beacon chain.
- **Not launch-ready**: no live vault, no independent providers, no keeper;
  a mainnet launch needs an audit of the vault and of the proof binding.
