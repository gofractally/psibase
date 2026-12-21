# Ethereum bridge

`eth`: ETH held in a 2-of-3 vault on Ethereum, a token here, every
deposit and payment proven through the Ethereum relay.

Owner: btc-eth session. State: needs work (see the end). Not installed by default.
Brought from `claude/ethbridge-stack-4` (3a94d28640) onto today's ledger.

Until 20 December 2026 the account was `ethbridge` and the folder
`apps/eth-bridge`; they are `eth` and `apps/ethereum` now, as the Bitcoin
app's are `btc` and `apps/bitcoin`. A chain that has the old account
installed does not take the new one by an upgrade: `eth` is another
account. Such a chain needs a fresh boot.

```
apps/ethereum/
  psibase.json  profile.json  terms-of-service.md  appstore/
  service/            eth: deposits, withdrawals, batches         -> server/service.wasm
    src/tests.rs        tests on a simulated chain, with the relay and signing beside it
  query/              eth+1: GraphQL (and the REST answers)        -> server/query.wasm
  core/               amounts, the EIP-712 digest, calldata
    fixtures/           vault-fixture.json: the Ethereum test evidence (see below)
  client-plugin/      the client plugin (its own workspace)        -> client/client-plugin.wasm.br
    api/                its interface: what a view links
    tests/bridge.rs     the plugin against a scripted host
  cli/                the terminal view (its own workspace)        -> cli/cli.wasm.br
  site/               the page: plain files, a view of the plugin
  offchain/contracts/ EthVault.sol, its build record and runtime hash; NOT deployed here
  offchain/fixtures/  makes the test evidence: the vault run in an EVM (its own workspace; native, NOT deployed)
  tests/walk.sh       the first-time walk on a real chain, from the command line
  tests/page.mjs      the page's browser test as it was on the source branch; NOT run yet
  build.sh            ./build.sh makes ethereum.app/; ./build.sh test
```

```sh
./build.sh                        # everything, then ethereum.app/
./build.sh test                   # core, the test evidence (16), the plugin (23), the terminal view (6), 2 tests on a simulated chain
./build.sh fixtures               # writes the Ethereum test evidence again (see below)
../../tools/check-app ethereum    # the four checks; deploys signing and eth-relay first
```

## What it depends on

- **`apps/eth-relay`** (`ethrelay`, and its validator `ethrelay+255`): which
  Ethereum blocks are final. A network's producers must have marked the
  validator (`isVerify`); see that app's README.
- **`apps/signing`** (`signhash`): the three providers' keys and signatures.
  Each provider runs `apps/signing/offchain/daemon`.
- **`tokens`**: the bridge's token, named `eth`: the token service writes a
  token `issuer.name`, and the name alone where it is its issuer's account
  name, so this one is `eth`. What the bridge credits is HELD FOR the
  account by the bridge (`eth.<account>.16`), which the account may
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
`eth` owns a distinct key from each provider and uses child path `[0,0]`.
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

## The Ethereum test evidence

The tests have no Ethereum node. They read `core/fixtures/vault-fixture.json`
and, made from it, `../eth-relay/core/fixtures/relay-fixture.json`. One
command writes both again:

```sh
./build.sh fixtures
```

`offchain/fixtures` makes the first file. It needs nothing from outside the
tree but its Rust crates. It runs the checked-in vault
(`offchain/contracts/EthVault.json`) in an EVM (`revm`) on a small test
chain of its own, chain ID 1337:

- block 1: the vault is created for the three test providers' addresses
  (seeds `01..`, `02..`, `03..`; the signing app's keys 1, 2, 3; child 0/0);
- block 2: `deposit` of 1,000,000 units for `alice`, named by the number
  the account has today (computed by `psibase_names`);
- block 3: `execute` of batch 0, 800,000 units, signed by providers 1 and 2.

Every transaction is signed. Every block has a Shanghai header whose hash
is the keccak-256 of its RLP. Its `state_root`, `transactions_root` and
`receipts_root` are the roots of the tries of the accounts after the block,
of its transactions and of their receipts (`alloy-trie` builds the tries
and the proofs). Before a proof is written, the validator's own code
(`ethrelay_core`) must accept it. The digest in the file is the vault's own
answer (`digest`), and the call data is encoded by the general ABI rule, so
the bridge's Rust is not checked against itself.

The relay's `core/examples/make_fixture.rs` then wraps the three blocks in
its TEST beacon chain (one known key, 512 times). That part is synthetic.

`./build.sh test` fails when a checked-in file is not, byte for byte, what
its generator writes now, and when `offchain/contracts/runtime.keccak` is
not the keccak-256 of the checked-in `runtime`. It also asks the vault's
code for its rules (deposit units, who may sign, replay, claims).

`revm` is linked into `offchain/fixtures` only: a workspace of its own,
with its own lock file. The service, the query service, the client plugin
and the terminal view do not depend on it.

### The one step by hand: compiling the vault

`offchain/contracts/EthVault.json` is not made here. It is what the
Solidity compiler **0.8.30** (`0.8.30+commit.73712a01`) makes of
`offchain/contracts/EthVault.sol` with the EVM version `shanghai`, the
optimizer on at 200 runs and no metadata hash. The file records those
settings. The compiler is its own JavaScript build, run by Node with
nothing from npm: `soljson-v0.8.30+commit.73712a01.js` from
`https://binaries.soliditylang.org/bin/` (sha256
`81475c98b6d2094a821fd9d7b6278556d8095ccc23e0b8a1029b1c08a89cd4b2`, as that
site's `list.json` says). Keep the download in a folder of its own.

```sh
node offchain/contracts/compile.mjs <soljson.js> --check   # is EthVault.json what the compiler makes?
node offchain/contracts/compile.mjs <soljson.js>           # prints the record anew
```

The check was run on 20 December 2026: the compiler makes the checked-in
`bytecode` and `runtime` byte for byte. The record printed has `compiler`,
`settings`, `abi`, `bytecode` and `runtime` as `EthVault.json` has them.
Then:

```sh
(cd offchain/fixtures && cargo run -- runtime-keccak)
```

prints the keccak-256 of that `runtime`. Write it into
`offchain/contracts/runtime.keccak`, and with `0x` before it into
`runtimeKeccak` of `EthVault.json`. Then run `./build.sh fixtures`, and
`./build.sh test`.

A change of the vault's code changes its code hash, which the service
accepts by `runtime.keccak`: it is a change of the bridge, not of a test.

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
- **The vault and an Ethereum node are outside programs.** The walk has no
  Ethereum node: it uses the test chain's blocks and proofs (above) and a
  TEST beacon chain.
- **Not launch-ready**: no live vault, no independent providers, no keeper;
  a mainnet launch needs an audit of the vault and of the proof binding.
