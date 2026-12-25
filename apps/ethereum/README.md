# Ethereum bridge

`eth`: ETH, and any ERC20 coin the vault registered, held in a 2-of-3
vault on Ethereum, each a token here, every registration, deposit and
payment proven through the Ethereum relay; and the account's own Ethereum
wallet, whose keys are in the user's vault on the device.

**Coins: the vault, the rules, the service, the query service, the client
plugin and both views take any ERC20 coin the vault registered. A coin is
shown as `eth.<name>` once the `eth` account has named its token with the
token service, and as `eth.#<token>` beside its contract's address until
then. What a coin's contract calls itself is never its name** (the end
says what is left).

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
  service/            eth: coins, deposits, withdrawals, batches  -> server/service.wasm
    src/tests.rs        tests on a simulated chain, with the relay and signing beside it
  query/              eth+1: one GraphQL schema, served as pql     -> server/query.wasm
  core/               the vault's four events, amounts, the EIP-712 digest, calldata
    fixtures/           vault-fixture.json: the Ethereum test evidence (see below)
  client-plugin/      the client plugin: holds the bridge, answers live queries -> client/client-plugin.wasm.br
    api/                its interface, and the schema a view's queries are prepared against
                        (schema.bin; schema.graphql is the same with every field described)
    src/queries.rs      what it asks the query service, and how it applies the service's events
    src/wallet.rs       the account's own Ethereum wallet (addresses, what they hold, sending, coins, nodes,
                        beacon nodes)
    src/evm.rs          Ethereum's forms for it: 256-bit numbers, RLP, a type 2 transaction, an address, JSON-RPC
    src/own.rs          a deposit the person brings over themselves: moving in from the wallet, following a
                        deposit, making its proof, publishing it (see "A deposit the person brings over")
    src/evidence.rs     a proof step made from what an Ethereum node and a beacon node answer, and checked
    src/trie.rs         Ethereum's receipts trie, built of a block's receipts, with the proof of one
    tests/              the plugin behind a played host (live.rs, prove.rs), and its schema;
                        wallet.rs: the wallet behind a played vault, a played `outside` call and a played node,
                        and against the development node; wallet_host/: what plays them;
                        own.rs: a deposit brought over, against the development node and its test beacon
                        chain, with the relay's and the bridge's own rules as the chain; evidence.rs: each
                        check against the relay's own validator; data/: slices of real blocks (its README)
                        page_queries.rs: what it answers the page's queries, kept as the page's fixtures
  cli/                the terminal view: a second view of the plugin  -> cli/cli.wasm.br
    tests/screen.rs     the view's queries opened on the plugin itself, its screen read as text
    tests/fixtures/     the plugin's own answers of a deposit brought over (client-plugin/tests/own.rs writes them)
  site/               the page: a third view of the plugin (React), five screens  -> site/
    src/queries/        its eight queries, prepared when it is built (tools/page-queries.mjs -> src/generated/)
    src/components/     the sheets of the Bridge screen (Move in, Move out, Bring another token, a batch),
                        the Wallet's Move in, the deposits a person brings over, the beacon nodes,
                        and how a coin, an address, an amount and a call are drawn: one place each
    src/fixtures/       the plugin's own bytes for each state the page draws: what its tests read
    src/lib/            the plugin's calls, an amount of the bridge's token, an amount of a coin,
                        an address, the state words, Home's question about a host, the vault's
                        own pages: one place each
    src/screens/        Wallet, Bridge, Relay, Settings, About
  offchain/contracts/ EthVault.sol, its build record and runtime hash; NOT deployed here
                      TestCoin.sol, TetherLike.sol: two TEST coins for the development node and the
                        test evidence; TestHostileCoin.sol, TestHostileReceiver.sol: a coin and a
                        receiver that misbehave, for the vault's own tests; and their build records
  offchain/fixtures/  makes the test evidence: the vault run in an EVM (its own workspace; native, NOT deployed)
    tests/vault_rules.rs  the vault's rules, held in that EVM against the hostile coin and receiver
  offchain/devnode/   a TEST TOOL: a development Ethereum node in memory, for the wallet's tests and walk;
                      in its evidence mode it serves the test evidence's own chain, and with `--beacon`
                      a TEST beacon chain around its blocks, for a deposit a person brings over
                      (a member of that workspace; native, NOT deployed, built only by ./build.sh devnode)
  tools/              page-queries.mjs (prepares the page's queries), app-folder.mjs (lays out ethereum.app/)
  tests/              the first-time walk on a real chain (the fourth of tools/check-app's checks)
    walk.sh             the set-up, from the command line; then the two below
    browser.mjs         a person in a browser: the page in Home's frame, the money flow of three coins
                        watched on it (the test evidence's own three batches); then her own Ethereum
                        wallet, against the development node behind an https front; and in it the
                        deposits she moves in from the Wallet and brings over herself, with no relayer
    terminal.mjs        `clpsi open eth` beside the open page, as the same account: a coin's request
                        asked in one shows in the other; a deposit brought over by its hash
    side.sh, lib.sh     everybody else, one step at a time, and the command line's own checks;
                        the development node's faucet
  build.sh            ./build.sh makes ethereum.app/; ./build.sh test
```

The service, the query service, the rules, the client plugin and the
terminal view are one Cargo workspace. The plugin is built for
`wasm32-wasip1` (it links the service's crate, for the actions and the
events), the terminal view for `wasm32-unknown-unknown`. The page is a
workspace of the repository's yarn (`@psibase/ethereum-ui`); building it
needs Node 22 and the repository's build directory (`PSIBASE_BUILD`, for
the tool that prepares its queries).

```sh
./build.sh                        # everything, then ethereum.app/
./build.sh test                   # the rules (5), the test evidence (30), the development node (28), the plugin (96, and one that is run by hand), the page (112), the terminal view (17), 10 tests on a simulated chain
./build.sh fixtures               # writes the Ethereum test evidence again (see below)
./build.sh devnode                # builds the development Ethereum node, a TEST TOOL (see below)
../../tools/check-app ethereum    # the four checks; deploys signing and eth-relay first
VIEW=390x844 ../../tools/check-app ethereum   # the same, its walk in a window of that size
```

## What a client shows, and how it stays true

A client reads the bridge ONCE and is then told each change. Nothing is
read because time passed, and no view decides when to read again.

### What the service says

`eth` emits five UI events (`service/src/lib.rs`, `ui::BridgeUi`), each
the whole of what changed, in the order the changes happened. The service
stores no history event and uses no SQL: what must be found again is a
table row.

| Event | To | Said by | Says |
|---|---|---|---|
| `Terms` | everybody | `init`; `setDepFees`; the first `deposit` at or after an announced fee's time | the Ethereum chain and vault, paused, the fees (the deposit fee and the prover's share of it; one that was announced, with when it begins), the batch size, the treasury, the three providers and their signer addresses |
| `Coin` | everybody | `init` (ETH), `register` (another coin); `deposit`, `withdraw`, `cancel`, `complete` for each coin whose counts moved | the coin as it is now: its token, its contract (all zeros: ETH), the contract's decimals, the token's places, what is in the vault of it and what of that is locked. Never by `makeBatch` or `gather` |
| `Credited` | the owner | `deposit` | the deposit: the vault's id, the coin's token, the amount, what was credited, the fee, the publisher's bounty and who published, the Ethereum block, when |
| `Request` | the owner | `withdraw`, `cancel`, `makeBatch` and `complete` (each request) | the withdrawal as it is now: id, the coin's token, the receiver, amount, fee, when asked and when finished, status (0 queued, 1 in a batch, 2 paid, 3 cancelled), its batch |
| `Batch` | everybody | `makeBatch`, `gather`, `complete` | the batch as it is now: nonce, status (0 outstanding, 1 settled), which signers' signatures are gathered (bits), when made and settled, the block that settled it, its digest, its payments (token, receiver, units; never the request or whose) and, once two are gathered, the two signatures the vault is called with |

An action that is refused says nothing. An address is 20 bytes and a hash
32, not text, and a batch has at most 32 payments and two signatures, so
each event's data is bounded: `Terms` 150 bytes, `Coin` 43, `Credited`
101, `Request` 83, and the largest, a `Batch` of 32 payments with both
signatures, 1,346 of the 2,048 an event may be (`ui::MAX_*_DATA`, held by
a test; a payment is 35 bytes of it, a signature 65). Each is sent to one
account or to everybody. The bridge's one outstanding batch is the `Batch`
that is not settled: no event of its own says it. What the bridge holds
for an account is a row of the token service and is NOT in these events:
the wallet's plugin says it. So is a coin's name. And what is REMOVED is
not said (below).

### What the query service answers

`eth+1` serves one GraphQL schema as pql (`query/src/graphql.rs`), at
`/graphql` of the bridge's own host, and the app's folder. It has no REST
path and never writes.

| Field | To | Answers |
|---|---|---|
| `bridge` | anybody | the terms, the three signers and the outstanding batch; null before `init` |
| `coins(after)`, `coin(token)` | anybody | the coins by their tokens, at most 50 at a time (`after`: the last token of the page before), and one coin: token, contract, decimals, places, what is in the vault and what of it is locked |
| `mine(owner)` | that account, signed in on the bridge's own host | what the bridge holds for it of ETH, its deposits (the newest 50) and its withdrawals (the newest 50), each with its coin's token |
| `held(owner, tokens)` | that account, the same way | what the bridge holds for it of each of at most 50 coins |
| `batches` | anybody | the newest 20 batches, each with its payments and without their requests |
| `batch(nonce)` | anybody | the batch (as `batches` answers it), for each signer whether its provider has published its signature (asked of the signing app, as of the read), and the call once two are gathered |
| `credited(ids)` | anybody | for each of at most 32 of the vault's deposit ids, whether it is credited (from the guard, so also for a deposit whose row is gone) |
| `relay` | anybody | what the Ethereum relay holds that a proof of finality must agree with, as the relay answers it (its `findState`): the network as JSON, the period, that period's committee's root and the next one's, the finalized slot and root; null before the relay is set up |

`mine` and `held` asked by another account, by nobody, through another
app's host or through `/proxy/` are refused in the same words. A batch's
payments are public because the providers must see what they sign and the
call that anybody may send to Ethereum carries them; the request ids are
not in it, so nothing links a payment to an account but the owner's own
withdrawal.

An address, a hash, a signature and a call are BYTES in the schema: four
scalars (`Address` 20 bytes, `Hash` 32, `Signature` 65, `Bytes`), which
pql carries as their bytes. psio's GraphQL has no answer for a plain
`[u8; 20]` member (`the trait bound [u8; 20]: psio::graphql::Output is not
satisfied`), so each is a type declared a scalar, as the token service's
`TransferData` is. JSON has no bytes: a door that writes an answer as JSON
writes a list of numbers or hex digits, and a reader takes either (the
client plugin and the walk do).

### What the client plugin holds

The plugin (`client-plugin/`) is a contract-2 plugin. A view prepares its
queries against `client-plugin/api/schema.bin` and opens each with `live`;
it is answered at once and again whenever what it selects changed
(`Live`: the block, `pending`, `followed`, the answer).

- It reads the query service once (what is everybody's; what is the
  account's own), keeps what it read for every open query, and puts each
  `BridgeUi` event into it with no read (`src/queries.rs`: the fold). It
  holds EVERY coin, each deposit and withdrawal with its coin's token and
  each batch with all its payments, and ANSWERS EVERY COIN AS ITSELF:
  `coins` lists them (the first 50 by token), every deposit, withdrawal,
  payment and kept amount carries its coin, and a batch's `sums` say what
  it pays coin by coin. An amount is in its own coin's units (`places`
  decimal places). Nothing of one coin is answered as another's, and a
  row of a coin past the first 50 is left out, not shown as ETH's.
  (`bridge.token`, `bridge.reserve` and `bridge.locked` are still ETH's.)
- WHAT A COIN IS CALLED is the token service's word and nobody else's.
  The plugin keeps ONE live query of the Tokens app's plugin open for the
  tokens of all the bridge's coins (`tokens(ids)` with `heldBy`: one
  request however many coins; opened again when the set of coins
  changes). A coin's `name` and `label` are what it says: `eth`,
  `eth.usdt`, and `eth.#<token>` while the token has no name (`name` is
  then null). It follows the token service: named while a view is open,
  the coin is `eth.<name>` there with nothing pressed. Where the wallet
  has not said (a visitor, whom its plugin does not answer), the label is
  `eth.#<token>`, and `eth` for ETH's own token, which the service named
  when it made it.
- WHAT A COIN'S CONTRACT SAYS OF ITSELF IS A STRANGER'S WORD. `said` is
  the symbol the contract answered when the account added that coin to
  its own Ethereum wallet on this device (`evm::said`; the wallet's list
  of coins), null otherwise, and only for this app's own view. It is
  never the name or the label: a view shows it in quotes, as the
  contract's own claim.
- Its schema is the query service's fields, and: `user` (who is signed
  in); `relay`, the Ethereum relay as the relay's own plugin says it (a
  live query of `ethrelay`'s plugin; null until it answered, the field's
  failure when it stopped answering); `mine.held`, one entry a coin,
  which follows the wallet's word on what the bridge holds for the
  account of each (the same live query of the wallet's plugin; where the
  wallet is silent, ONE read of the query service's `held(owner,
  tokens)` for all of them); `mine.kept` (below); on a coin
  `withdrawalFee`, the bridge's fee for ETH and nothing for another coin
  (the service's rule, said here so that no view holds it); and on a
  withdrawal `canCancel` and `pending`.
- `mine.kept` is what the vault keeps of a coin for an address: a payment
  the receiving address refused stays in the vault until somebody sends
  it on. That is Ethereum's to say, not the bridge's (to the bridge the
  payment is paid). The plugin asks the vault (`claimable(coin,
  recipient)`) only inside `wallet_read`, a call a view made, of the node
  the account's own wallet reads, for the coin and address of each of
  the account's PAID withdrawals, the newest 16 pairs. So it shows once
  the Wallet has read Ethereum, is as of that read, is kept when a later
  read fails, and a client with no vault (a terminal) has none.
- `batch(nonce)` is read each time a view opens a query that selects it,
  and again when the bridge says the batch. Between the two nothing says
  that a provider published a signature.
- `user` and `mine` are for this app's own view: asked by anybody else,
  those fields fail. What is public is anybody's.
- A visitor follows nothing: what it is shown is read when a query opens
  (`followed: false`). After a lost subscription and after a sign-in,
  everything is read again, once.

What the user does is an intent, in the coin's own units, answering the
transaction's id: `withdraw(token, address, amount)` (of any coin of the
bridge's; the fee is the coin's `withdrawalFee`; when the bridge holds
too little of it, the wallet's plugin adds exactly what is missing to the
same transaction), `cancel(request)`, `make_batch()`, `gather(batch,
signer)`, `prove(steps)`. A withdrawal asked for or cancelled here shows
at once, of its coin, marked `pending`, until the service says the
request or the transaction is refused. Five calls are for the user's own
Ethereum wallet and are never sent from here; each answers an `EthCall`
(chain id, where it goes, the value in wei, the data as bytes, and what
it does in words), from what the plugin holds, and is refused with
nothing held:

- `deposit_call(token, amount)`: for ETH the vault's `deposit(account)`
  with the ETH; for another coin the vault's `depositToken(coin, amount,
  account)`, which sends no ETH.
- `approve_call(token, amount)`: the coin's own `approve(vault, amount)`,
  a call TO THE COIN'S CONTRACT. The spender is the vault and nobody
  else, and the amount exactly what was asked. The vault takes a coin
  only after it was allowed, so a coin is moved in by this call and then
  the deposit.
- `register_call(contract)`: the vault's `register(coin)` for a
  contract's address the person gives. Anybody may bring any coin.
  Refused in words for what is no address, for ETH's (all zeros), for the
  vault's own and for a coin the bridge has already. It reads no node:
  nothing is said of what the contract calls itself.
- `batch_call(nonce)`: the bridge's own call, whole, whatever coins it
  pays; its words say each coin's sum, with the coin's places and label,
  and to how many recipients.
- `claim_call(token, recipient)`: the vault's `claimFor(coin, recipient)`
  for that coin (all zeros: ETH) and address.

The plugin holds
no Ethereum key. The bridge's part of it reaches nothing outside its
host; the wallet's part (below) asks an Ethereum node, through the
client's `outside` call and only inside a call a page made.

`prove(steps)` takes what a proof source answers (one step, a list, or
`{"steps": [...]}`; a step is `{"fact", "witness", "block"?, "batch"?,
"child"?}`) and publishes each step as one transaction, the next when
the one before was applied. The terminal view reads the steps from a
file the user names. A receipt whose event is `Registered` (by its topic)
is published as the service's `register`, and ONLY where the bridge's
rules take the event as the vault's own (`ethbridge_core::registered`,
with the vault the bridge is bound to): for any other emitter the step is
refused and nothing is published. A receipt with a `batch` is `complete`;
any other is `deposit`.

A step's transaction has two authors. The bridge's plugin opens it and
adds its own action, and nothing else. The evidence is the relay's: the
bridge's plugin hands the open transaction to the relay's plugin
(`attach(tx, fact, witness)`), which attaches the witness for its own
validator, `ethrelay+255`, with the claim (the fact's commitment by the
relay's code) and answers that claim. A host takes evidence for an app's
validator from that app's own plugin and from no other
(gofractally/psibase#2954), so the bridge's plugin never names the
validator to its host. It submits only when the claim it was answered is
the one its action looks for; when the relay's plugin or the host
refuses, or the claim is another, the transaction is dropped and the
step fails with nothing published.

### The views

- **The terminal view** (`cli/`, `clpsi open eth`): six screens (Bridge,
  Deposit, Withdraw, Activity, Explorer, Relay), all drawn from six live
  queries of the plugin (`cli/src/queries.rs`). It has no fetch, cache or
  event handler, and no key that reads this network again (`r` on the
  Deposit screen asks the plugin to read ETHEREUM, for a deposit the
  person brings over: "A deposit the person brings over themselves").
  EVERY COIN: the first
  screen lists the coins, one line each (its label; what is held of it,
  what is in the vault and what is locked, with the coin's own places),
  and under a coin nobody named its contract and, in quotes, what that
  contract calls itself. Deposit and Withdraw list the coins and act on
  the one chosen (Up and Down; ETH first): `d` shows a coin's two calls,
  `b` the vault's register call for a contract's address, `w` withdraws
  the coin. Activity names each row's coin and has a third list, what
  the vault keeps (empty in a terminal: above), where `c` shows the
  claim's call. A call's data is folded to the screen's width. Of the account's own
  Ethereum wallet it shows ONE LINE, on its first screen, in the plugin's
  words: a terminal has no vault, so the addresses and coins are in the
  browser. (It calls `wallet_open` once as it opens, which is how the
  plugin learns that this client has no vault.)
- **The page** (`site/`, at `eth.<network>`, drawn in Home's frame; opened
  as a tab of its own it hands the tab to Home at the same place): five
  screens, all drawn from eight live queries of the plugin
  (`site/src/queries/`, prepared when the page is built against
  `client-plugin/api/schema.bin`) and read through the generated types.
  Its places are Wallet, Bridge, Relay and a gear, Settings; About is
  where every "i" leads, and a link in Settings.
  - **Wallet** (`/`): the account's own Ethereum wallet, below.
  - **Bridge** (`/bridge`): what the bridge holds for the account of
    each coin, one line a coin: its label, and for a coin on Ethereum its
    contract's address whole, what that contract calls itself in quotes
    where the account's wallet knows it, and "Not named by the bridge."
    until its token has a name. Move in takes a coin and an amount, then
    shows what to send from the person's own Ethereum wallet: for ETH
    the vault's deposit; for another coin TWO calls in their order, the
    coin's approve and the vault's deposit. Move out takes a coin, an
    address and an amount, and shows the coin's own fee and what will be
    taken before the press. "Bring another token" takes a contract's
    address and shows the vault's register call for it. "Under way":
    each withdrawal and deposit with its coin and its state in a few
    words (credited; waiting for a batch; in batch N, signed k of 3;
    paid; cancelled), what the chain has not said yet marked so, Cancel
    where the plugin says `canCancel`; a withdrawal in a batch opens the
    batch in place, under that row (what it pays in all where it pays
    more than one coin, each payment with its coin, who signed, and the
    call that executes it once two have). "Kept by the vault", only when
    the plugin says any: the amount and its coin, the address it is
    there for, and Claim, which shows the call that sends it on. And the
    vault's totals, a line a coin. To nobody signed in: the totals, and
    words to sign in. A bridge not set up, or stopped, is said, with
    nothing to press.
  - **Relay** (`/relay`): the relay's final slot and its time, the headers
    it holds of how many, when it goes stale, whether it is stopped and
    why, and the blocks as they become final. The mark is "live" only
    when the answer is followed and the relay is current.
  - **Settings** (`/settings`, the gear): the Ethereum nodes and the
    keys, below.
  - **About** (`/about`): the bridge's terms as it says them, how a
    move in and a move out go, and what the wallet is, whom it asks, where
    its keys are and what it does not do. Every "i" on the others leads
    here, at the part that says it.

  It has no fetch, timer, cache or event handler, and holds no list of
  coins of its own: the coins on the screen are those of the plugin's
  answer now. Of the bridge it calls seven of the plugin's functions
  (`withdraw`, `cancel`, `deposit_call`, `approve_call`, `register_call`,
  `batch_call`, `claim_call`), of the wallet the eleven below, of a
  deposit the person brings over the nine of that part, and no other
  plugin. Nothing in it reads again by itself: where a query ended
  or is not followed there is "Read again", which opens it again. What it
  works out for itself is one sum (the amount and the coin's fee, both
  the plugin's), an amount of a coin written and read with that coin's
  places (`site/src/lib/coin-amount.ts`, the plugin's rule and words,
  tested on the plugin's own cases), and an address's checksum form. Its
  tests (`./build.sh test`) draw every state from the plugin's own bytes
  (`site/src/fixtures/`, which `client-plugin/tests/page_queries.rs`
  writes and holds to what the plugin answers) behind a played plugin.

| Service action | Plugin intent | Terminal screen, key | Page |
|---|---|---|---|
| (Ethereum) `vault.deposit(account)`, `vault.depositToken(coin, amount, account)` | `deposit_call(token, amount)`: shown, not sent | Deposit (2) `d` | Bridge, Move in |
| (Ethereum) the coin's `approve(vault, amount)` | `approve_call(token, amount)`: shown, not sent | Deposit (2) `d`, the first of a coin's two calls | Bridge, Move in, "1. Allow the vault" |
| (Ethereum) `vault.register(coin)` | `register_call(contract)`: shown, not sent | Deposit (2) `b` | Bridge, Bring another token |
| `register(block, fact)` with its evidence: anybody proves a coin's registration | `prove(steps)`, where the event is the vault's own | Relay (6) `p`, a file's path | |
| `deposit(block, fact)` with its evidence | `prove(steps)`; `deposit_bring(hash)`, with the proof the plugin made itself | Relay (6) `p`; Deposit (2) `o` | Wallet and Bridge, a deposit's "Bring it over" |
| (Ethereum) the same deposit and approve, SENT: signed by the person's vault | `movein_quote`, `movein_send` | (a terminal has no vault) | Wallet, Move in |
| `withdraw(token, receiver, amount)` | `withdraw(token, address, amount)` | Withdraw (3) `w`, of the coin chosen | Bridge, Move out |
| `cancel(request)` | `cancel(request)` | Activity (4) `c` | Bridge, a row's Cancel |
| `makeBatch()` | `make_batch()` | Relay (6) `m` | |
| `gather(batch, signer)` | `gather(batch, signer)` | a batch on Explorer (5), `g` | |
| (Ethereum) `vault.execute(...)` | `batch_call(nonce)`: shown, not sent | a batch, `x` | Bridge, a row's batch |
| (Ethereum) `vault.claimFor(coin, recipient)` | `claim_call(token, recipient)`: shown, not sent | Relay (6) `c` (of the coin chosen); Activity (4), what the vault keeps, `c` | Bridge, a kept payment's Claim |
| `complete(batch, block, fact)`, `relay(fact, child)` with their evidence | `prove(steps)`; `relay` also by `deposit_bring`, for the finality and the headers under a deposit | Relay (6) `p`; Deposit (2) `o` | a deposit's "Bring it over" |
| `clean(n)`: anybody removes up to 64 expired records | | | |
| `requestKeys`, `init` | the service account's own, once: not a user's | | |

## The account's own Ethereum wallet

The plugin also holds a wallet on Ethereum itself (`client-plugin/src/wallet.rs`,
`src/evm.rs`): addresses whose keys are in the user's vault on the device,
what they hold as an Ethereum node says it, sending, the coins a person
added, and the nodes that are asked. It is on the Ethereum network the
bridge is bound to (`bridge.chainId`) and no other. **What an address
holds is the node's word: this part of the wallet proves none of it.**

**No key is here.** A public key comes from the vault (`vault_xpub`, seed
`ethereum`, path m/44'/60'/0'/0/n) and an address is made of it at once
(the last 20 bytes of Keccak-256 of the uncompressed key); a digest goes
to the vault (`vault_sign`, ECDSA) and 64 bytes come back, to which the
plugin finds `v` by recovering the signer both ways and taking the one
that is the address. Neither a private key nor a phrase is ever in the
plugin, and the 78 bytes the vault answers are not kept.

**Who is asked, and when.** The vault and an Ethereum node are asked ONLY
inside six intents, each while the call a page made is open. Nothing
else reaches either: no timer, no event, no live query's own answer. A
test opens the queries, delivers events and hours of time, starts the
plugin again, makes every other call, and holds every request the played
client saw to this table (`tests/wallet.rs`, `REACH`).

| Intent | Asks | Does |
|---|---|---|
| `wallet_open(seed, more)` | the vault: `vault_status`, `vault_names`, `vault_xpub` | says the vault's state; with it ready, lists its wallets, shows the one named (empty: the one shown before) and takes its first address, or `more` more (20 at most), which are KEPT on the device |
| `wallet_read()` | a node | one read: the chain id, each address's ETH and count, `balanceOf` for each coin on the list, the receipt of each send not yet in a block; JSON-RPC batches of at most 100 calls, each under the client's 1 MiB bound |
| `wallet_token(contract)` | a node | what a contract says of itself: `symbol()`, `name()`, `decimals()`, once |
| `wallet_quote(from, coin, to, amount)` | a node | what a send would cost now: the count, the gas (`eth_estimateGas` and a fifth more), the base fee and the tip; the most a gas pays is twice the base fee and the tip. Nothing is signed |
| `wallet_send(from, coin, to, amount)` | the vault (`vault_sign`), then a node | signs exactly the transaction last quoted (a type 2 transaction; a coin is `transfer(to, amount)` on its contract) and sends it to the node that quoted (`eth_sendRawTransaction`); answers its hash |
| `wallet_ticket(kind)` | the vault: `vault_names`, `vault_ticket` | a ticket for the vault's own page: 1 to show the phrase of the wallet shown, 2 to bring a phrase in under the next free `imported/<n>` |

Five more touch only what is kept on the device: `wallet_add_token(contract)`
(adds the contract `wallet_token` last answered about, with what it said;
it reads nothing), `wallet_remove_token(contract)`, `servers_pick(address)`,
`servers_own(address)`, `servers_next(on)`. Every one of the eleven is for
this app's own view: called by another app's page it is refused, as
`mine` is.

**What is kept, and where.** On the device, for the account, in five
persistent tables of the plugin: the addresses (public; an address and
its place, never a key), which wallet is shown, the choices about the
nodes of each network, the coins added on each network with what each
contract said of itself, and the newest 50 sends of each network (one
that is in no block yet never makes way for a newer one). In memory
only, gone when the plugin starts again: what the addresses hold and
when that was read, the vault's state as it last said it, each node's
state, the last quote.

**The schema** adds two fields, for this app's own view only (asked by
anybody else they fail; null for nobody signed in and where the bridge
is not set up):

- `wallet`: the network; the vault's state (0 none on this device, 1
  locked, 2 ready, 3 it could not be asked, 4 no view has asked yet, 5
  this client has no vault at all, as a terminal) and that state in the
  plugin's words; the wallets (`ethereum`, and each `imported/...`) and
  the one shown; its addresses, each with its count and what it holds of
  each coin; the coins (ETH, then each added); the sends, each `sent`,
  `in a block` (which) or `failed`; whether a node is being asked now;
  when it was last read (`asOf`), which node answered, and what the last
  read has to say in words.
- `servers`: the nodes for the network (the ones the app names, then the
  person's own), which is asked first, whether the next is asked when
  one does not answer, and for each: whether the person allowed this app
  to reach it as the client last said (`not-allowed` is its own state,
  never "not answering"), whether it answered and why not in words, and
  when it last answered.

**Amounts are 256 bits, exact**: 32 bytes with the big end first, in the
schema and in the intents (the pql tools carry bytes: the page's
generated reader gives a `Uint8Array`). A page formats them; the plugin
never writes a decimal.

**The nodes.** For Ethereum itself (chain 1) the app names
`ethereum-rpc.publicnode.com`, `ethereum.rpc.thirdweb.com` and
`public-eth.nownodes.io`; for Sepolia (11155111)
`ethereum-sepolia-rpc.publicnode.com` and `sepolia.rpc.thirdweb.com`; for
any other network none. Each was asked on 21 December 2026, as a browser
asks from another site, all nine methods the wallet uses in one request,
and answered them all. Many public nodes do not: some take at most three
or five questions in one request, some want a key, one lacks
`eth_maxPriorityFeePerGas`, one does not answer another site's page, and
two that were on this list before were found closed or limited that day.
The list will go out of date again: "Your own" is the way round it. "Your own" is one `https` address for a network: a name of
at least two labels, a port if any, a path. Every one of them, the app's
own too, is reached only if the person has allowed this app to reach
that host: the app's content policy names no outside host, and the page
makes no request at all. A node that answers for another network is
refused in words and counts as not answering; with "use the next one"
on (the default), the next node allowed is asked in the same read.

**A node is a stranger.** What it answers is checked for its form, its
words are cut before they are shown, and what a contract says of itself
(its symbol, its name) is DATA, to be shown in quotes beside the
contract's address: any contract may say "USDT". A contract that answers
no decimals has none, and an amount of it is the whole number it is.

**What is NOT in this part.** Coins that came in are seen only as what
an address holds: there is no list of them. Any proof of what a node says
an address holds (a deposit into the bridge is proven: the next part). A
single raw private key; a Ledger's other path; a BIP39 passphrase.
Speeding up or cancelling a send, and any contract call but an ERC20
`transfer`. A send whose outcome the node did not say (it stopped
answering after it was sent to) is kept as sent, and the intent says so.

### The wallet on the page

The page draws the two fields and calls the eleven intents; it adds no
rule of its own. `site/src/screens/wallet.tsx`, `settings.tsx`, and
`site/src/components/{send,add-token,vault-note,not-allowed}.tsx`.

- **Wallet** (`/`): the network; the vault's state in the plugin's words,
  and where the vault is locked or not on this device, the client's own
  screen for it as a link; the address shown, whole and in the checksum
  form, with Copy (and a choice where the wallet has more than one);
  Receive, which says the address again; "Coins" with when it was read
  and "Read again"; each coin's amount; Send; "Add a token"; and what
  the wallet sent, each `sent`, `in block N` or `failed in block N`.
- **Send** is two presses. Review asks the plugin what it would cost now
  (`wallet_quote`) and shows the fee, the most it can cost and which node
  said so; Send (`wallet_send`) is there only for what was reviewed, and
  anything typed after a review drops it. A refusal is the plugin's
  words, and what was typed stays.
- **Add a token** is two presses too: the contract's address, then what
  the contract says of itself (`wallet_token`), each word in quotes
  beside the address, and only then Add (`wallet_add_token`).
- **Settings**: the nodes of the network (the ones the app names, then
  "Your own"), which is asked first, "use the next one", and each one's
  state as it was when it was last asked (not allowed; not answering and
  why; answering and when; not asked yet). Keys: which of the vault's
  wallets is shown, "Another address", "Show the recovery phrase" and
  "Bring in a phrase".

**When the page asks.** `wallet_open` then `wallet_read` when the Wallet
is opened and when the person comes back to it (the page library's
`dock.onVisibility`); `wallet_read` alone on "Read again", after a token
is added and after Home allowed a host; Settings asks `wallet_open` only,
never a node. Each is an event of the person's. Nothing else on the page
calls either, and a test holds every call the played plugin saw to that.

**An amount of a coin** is written by one function, `coinText(units,
places)` in `site/src/lib/coin-amount.ts`: exact, for 0 to 77 places,
with the trailing zeros and a bare point left off, and no grouping of
digits. What is typed is read by its inverse there (`coinUnits`), which
refuses in words what is not a number of that coin.

**A host that is not allowed.** The plugin says it, for that host, and
the screen adds that allowing it is Home's to ask. The asking is ONE
file, `site/src/lib/ask-home.ts`: where the page library has
`dock.hosts.allowList(domains, { ask: true })` the screen has "Ask
Home", which asks once on a press about the hosts that are not allowed
(at most 8) and reads again on a yes; where it has not, the screen says
"This network cannot ask yet." **The page library in this tree has no
`allowList`**, so that sentence is what a person sees today, and a host
is allowed only from outside the page (the walk allows its own in the
client's frame, as the client's own walk does).

**The vault's own pages.** Opening the vault, showing the recovery phrase
and bringing a phrase in are not this page's: they are the client's
sign-in page (`supervisor.<network>/sign-in.html?step=vault`) and the
vault's own page (`vault.<network>/?account=..&export=<ticket>` or
`&import=`), each with the way back to this app in Home. The page draws
each as a link that opens a tab of its own (`site/src/lib/vault-pages.ts`):
a framed app cannot take the tab it is drawn in to another app's page,
and Home opens such a link for a host that keeps its own address. A
ticket is asked for on one press (`wallet_ticket`) and the link is the
second; the ticket is dropped when the person comes back.

**No QR code.** The Bitcoin page draws one with a component inside its
own source (`apps/bitcoin/site/src/components/qr.tsx`) and a package only
that page depends on. Using it here would mean building this page from
another app's source, or copying the file: so Receive shows the address
in text, with Copy, and no picture.

## A deposit the person brings over themselves

A deposit is credited when its proof is published here. Anybody may
publish it; **the person can do it themselves, from this app, and rely on
nobody else** (`client-plugin/src/own.rs`, `src/evidence.rs`,
`src/trie.rs`). The Wallet moves a coin in with one review and one press;
a deposit sent from any wallet is named by its transaction's hash; and
when Ethereum has made it final, one press ("Bring it over") publishes the
proof, and the bridge credits the account the deposit names. Whoever
publishes is paid the publisher's part of the bridge's fee
(`publisherBps` of it: half, as the walk's bridge is set up), so here that
part is the person's own.

**Nothing is read because time passed.** A deposit's state changes only by
a read the person caused: a screen that lists deposits was opened, the
person came back to it (the page library's `dock.onVisibility`), or "Read
again" was pressed. A row says when to come back. No timer, no event and
no live query's own answer reaches an outside host; a test holds every
request the played client saw to the intent it was asked in
(`tests/own.rs`, `REACH`), with a quarter of an hour of the client's clock
gone by while two deposits are on their way.

| Intent | Asks | Does |
|---|---|---|
| `movein_quote(from, token, units)` | an Ethereum node | THE REVIEW, with nothing signed: the address's count, what it holds, the fees and, for a coin, what the vault may already take of it (`allowance`). Answers every Ethereum transaction the press would send, in order, each in words with the most its fee can be; the bridge's fee, the publisher's part of it, and what the account is credited. Refused in words: more than the address holds, no ETH for the fees, what the node says would fail |
| `movein_send(from, token, units)` | the vault (`vault_sign`, ONE asking for all the transactions), then that node | sends exactly what was last reviewed for these three, each transaction in order (`eth_sendRawTransaction`), and lists the deposit as sent. The review is taken by the call: a second one finds none and sends nothing |
| `deposit_add(hash)` | as `deposit_read` | lists the deposit of that Ethereum transaction (64 hex digits, with or without `0x`) and reads |
| `deposit_read()` | an Ethereum node; a beacon node where finality has to be proven | ONE READ of every deposit on the list that is not over: below. Publishes nothing |
| `deposit_bring(hash)` | nobody outside | BRING IT OVER: publishes the proof the last read made, and nothing else. Refused where no proof is ready, and while one is under way |
| `deposit_forget(hash)` | nobody | takes a deposit off the list |
| `beacons_pick(address)`, `beacons_own(address)`, `beacons_next(on)` | nobody | the beacon nodes, as `servers_*` are the Ethereum nodes |

**For a coin a move in is two or three transactions**: where the vault is
already allowed an unspent amount that is not the one asked, that
allowance is set to nothing first (Tether's contract refuses to change an
allowance that is not zero); then the coin's `approve(vault, amount)` for
exactly the amount; then the vault's `depositToken`. An allowance that is
already exactly the amount is not asked for again. For ETH it is the
vault's `deposit` alone. The node cannot estimate a transaction that
follows one not yet in a block, so the gas of an `approve` after a reset
(100,000) and of a `depositToken` after an `approve` (300,000) are STATED
BOUNDS; what is not used is not paid for.

**One read** (`deposit_read`), for each deposit that is not over:

1. Its receipt, from the Ethereum node picked. No receipt: sent, not in a
   block. A transaction that failed, or one that holds no `Deposit` event
   OF THE BRIDGE'S OWN VAULT by the bridge's own rule
   (`ethbridge_core::deposit`, the function the service reads a proof
   with): nothing to bring over, in words.
2. The bridge's query service: which of the deposits it has credited
   (`credited(ids)`, asked 32 at a time, which is that query's own bound:
   one that is credited, by anybody's proof, is not proven again), and
   what the relay holds that a proof of finality must agree with
   (`relay`: its network, its period's committee and the next one's, its
   finalized block). A transaction that made MORE THAN 32 deposits is
   said to be more than a proof from an app brings over at once, and that
   a relayer can bring them over. The headers the relay holds are the
   relay's own plugin's live answer: no node is asked for them.
3. Where the relay holds a block at or after the deposit's and is not
   about to go stale, the proof walks back from that block and NO BEACON
   NODE IS ASKED. Otherwise the beacon node is asked twice: its newest
   finality update (`/eth/v1/beacon/light_client/finality_update`), and
   the updates from the period before the relay's through the newest
   finality's own period (`/eth/v1/beacon/light_client/updates`). The
   second is where the keys of the committee that signed come from (a
   period's committee is the one the period before names as the next),
   and they are part of the proof; and where the relay is one or more
   sync-committee periods behind, each of those periods' updates is a
   step that brings it through. Each is held to the network and the
   committee THE RELAY holds, never to what the beacon node names, and to
   everything the relay's validator checks but the committee's signature
   (below). A finalized block before the deposit's: "In Ethereum block N.
   Ethereum has made final up to block M", and when to come back.
   HOW FAR BEHIND A RELAY MAY BE is the relay's own word, not a number
   here: it takes no finality once it has gone longer without one than
   it trusts one for (`expiresAt`, as its plugin shows it; its operator
   sets it up anew then). From two minutes before that moment the row
   says so and nothing is offered. A beacon node whose newest finality is
   more than seven periods after the relay's is refused as not of now
   (seven periods are the longest a relay can be set to trust).
   FROM GLOAS, by the relay's schedule, a finality update names the
   Ethereum block it builds on by its hash and nothing more of it: that
   block's header is asked of the person's Ethereum node
   (`eth_getBlockByHash`), held here to that hash, and carried in the
   step. A node that does not have the block, or answers another for it,
   is said of that node by its name.
4. The execution headers from that block back to the deposit's, asked 16
   at a time, EACH ENCODED AND HASHED HERE and held to the hash its child
   names (a node's own `hash` member is not read). At most 128 in one
   proof: a deposit further back takes a second read and press, and the
   row says so.
5. Every receipt of the deposit's block, asked 24 at a time
   (`eth_getTransactionReceipt`: a whole block's `eth_getBlockReceipts`
   does not fit a client's 1 MiB in general); a batch whose answer is
   longer is asked in two halves, down to one receipt. The receipts' trie
   is built here (`src/trie.rs`) and ITS ROOT MUST BE THE ONE THE PROVEN
   HEADER NAMES, before anything is offered. A node that left a receipt
   out, changed one or answered another block's costs the person the read
   and nothing else. Then the receipt's proof, checked as the relay's
   validator checks it (`ReceiptProof::check`), whose fact must be that
   deposit by the bridge's rule.

The row then says "proof ready", and what the press sends: how many proof
steps in how many transactions.

**What a row proves, and what is the node's word.** Until a row says
"proof ready", everything on it is as the person's Ethereum node says. A
proof, once made, proves THE DEPOSIT THE ROW SHOWS: the vault's event
(its number, coin, amount and account), in a receipt under a header the
relay holds or will hold. That this deposit was made by the transaction
whose hash was named stays the node's word: a block's receipts are keyed
by a transaction's place, not by its hash, and no header commits to the
hash from an app's reach. So for a deposit named by its hash the person
reads the row (the amount, the coin, the account) before the press; and
for a deposit THIS WALLET SENT, what was sent is kept, and a receipt that
shows another deposit under its hash, or none, is not believed (the row
says so, and to pick another node). A deposit is shown as "credited" only
where its receipt was proven on this device; one that the bridge has
credited already, as the node says which deposit it is, is "nothing to
bring over", with the node named and "That it made it is not checked on
this device."

**A deposit's states** (`moves.deposits[].state`): 0 sent; 1 in a block
(`block`); 2 final on Ethereum (a proof could not be made, and why); 3
proof ready (`steps`, `transactions`, and `short`: how many blocks the
relay is still short of the deposit's after them); 4 credited; 5 nothing
to bring over. `said` is the plugin's sentence for a person, and
`bringing` is true while a press is under way.

**Bring it over** publishes the steps the read made, in their order,
through the same path as `prove` (the bridge's plugin opens the
transaction and adds its action; the relay's plugin attaches the
evidence), IN AS FEW TRANSACTIONS AS A HOST'S BOUNDS ALLOW: at most 8
pieces of evidence and 1 MiB of proofs and claims a transaction
(`host::MAX_EVIDENCE`, `MAX_PROOFS_TOTAL`), and at most one finality
update, which begins its transaction. What a transaction's fuel comes to
is not known beforehand: the row says how many steps go in how many
transactions. The relay as its own plugin shows it at the press is
compared with the relay the proof was made for; where it has moved on
(somebody else's proof), NOTHING IS SENT and a read makes the proof anew.
A transaction the chain refuses ends the press there, in words; what was
applied before it stays.

**A client whose host takes no evidence for an app's validator publishes
nothing.** Every step's evidence is for `ethrelay+255`, attached by the
relay's own plugin. A host takes it by the rule that lets an app's own
plugin name its validator (gofractally/psibase#2954, commit 0314f0bd18),
which this branch's base has: the walk publishes its proofs through it
(see "What was run in a real client"). A host without that rule holds
what a piece of evidence may name to an app's name
(`rust/psibase_broker/src/broker.rs`, `valid_app`, in `tx_prove`), and a
validator's name is not one. There the press ends with the host's words
(`"ethrelay+255" is not an account's name`) and "nothing was published";
the row goes back to "final on Ethereum" with that sentence, and a read
makes the proof again (seen in a real client on an older base, in the
run of 22 December 2026, 03:05). The same holds for `prove`.

**What is checked on the device, and the one thing that is not.**
Everything the relay's validator checks of a witness is checked here
first, by the relay's own code where it has it (`ethrelay_core`: a
header's hash, a receipt's proof) and for a finality update by
`evidence::update_fact`, which is `Update::check` LESS THE COMMITTEE'S BLS
SIGNATURE: the plugin links no BLS. A test holds that function to the
validator's own check, case by case (`tests/evidence.rs`). So a beacon
node that lies about anything but the signature is refused on the device.
One that answers a well-formed update with a signature that is not the
committee's gets as far as the chain: the validator refuses the
transaction's evidence before any action runs, nothing is published, and
the row says so.

**Another account signs in while a call waits.** One client serves
whoever is signed in, and each of these calls waits several times: for
the device's tables, the bridge, the relay's plugin, an outside node, the
vault, the chain. After every one of those waits, and before its answer
is looked at, the call holds the account to the one it began for. Where
somebody else is signed in by then the call ends there ("another account
signed in meanwhile"): nobody is asked anything more, nothing more is
handed to this network or to an Ethereum node, and nothing is written or
shown under the other account. That holds inside one asking too: the
next node is not tried where the first gave no answer, and the second
request of a read that takes two is not sent (the wallet's own reads
among them). A proof of two transactions whose first
was published before that publishes no second: it would be the other
account's transaction, at its cost. One thing may run to its end: the
reading of what the device keeps, which is read for whoever is signed in
when it begins and is dropped where that changed. The tests hold each
call's exact list of waits and sign another account in at each
(`tests/own.rs`, `another_account_signs_in_while_...`), so a wait added
later is a failing test until it is listed.

**What is kept, and where.** The list is ON THIS DEVICE ONLY, for the
account, in one more persistent table of the plugin (`OwnDeposit`: the
transaction's hash, its coin, amount and account as last read, its state,
its block; at most 20 a network, and one that is over makes way first,
taken off in the same write as the new row is written: where all twenty
are still on their way, one more is refused, at a move in before the
vault is asked to sign).
`moves.kept` says so in words, and a view shows them. A proof is not
kept: a read makes it again. On another device the person names the
deposit by its hash.

**The schema** adds two fields, for this app's own view only: `moves`
(the list, `reading`, and what the last read has to say that is of no one
deposit) and `beacons` (the beacon nodes for the network, as `servers`
lists the Ethereum nodes). For Ethereum itself the app names
`ethereum-beacon-api.publicnode.com` and `lodestar-mainnet.chainsafe.io`;
for Sepolia `ethereum-sepolia-beacon-api.publicnode.com` and
`lodestar-sepolia.chainsafe.io`; for any other network none. A beacon
node is an outside host like any other: asked through the client's
`outside` call, `https://` by name only, and a host the person never
allowed is said to be NOT ALLOWED, never "not answering". And the
other way about, for both lists of nodes: one that gives no answer is no
longer said to be not allowed because the client refused it before (the
person may have allowed it since): nothing is claimed of that then.

**On the page.** The Wallet has "Move in" (`components/move-in-wallet.tsx`:
Review, then Move in, as Send is two presses). The Wallet and the Bridge
screen list "Moving in" where the person follows a deposit
(`components/deposits.tsx`, `hooks/use-own-deposits.ts`): each row's
amount, state, account and the plugin's sentence, "Bring it over" where
the proof is ready, "Read again", and "Take off the list" for every row
but one whose press is under way (the one rule, the terminal view's
too). The
Bridge screen's Move in still shows the call for a wallet of the person's
own, and under it takes the deposit's transaction hash. Settings lists the
beacon nodes under the Ethereum nodes (`components/beacon-nodes.tsx`).
The page tells the plugin (`deposit_read`) whenever one of the two
screens is opened or come back to, and on "Read again"; nothing else.
WHETHER ANYTHING IS THEN READ is the plugin's to know (a deposit on its
way: where there is none it asks nobody), and the page holds no rule
about it.

**In the terminal view.** The Deposit screen (2) lists the same rows from
its sixth query, each with its account and the first digits of its hash:
`h` names a deposit by its hash (which reads), `r` reads, and NOTHING
ELSE READS there (opening the screen does not). `o` brings over the one
deposit whose proof is ready and `x` takes the one that can go off the
list; where there are several, each asks WHICH, by the first digits of
its hash, and says which it took. `n` and `e` name the person's own
Ethereum node and beacon node (`clpsi outside allow eth <host>` allows a
host there). A terminal has no vault, so it sends nothing to Ethereum: it
brings over what was sent elsewhere.

**What an app cannot prove today.** A block with ONE receipt longer than
1 MiB (a client's bound on an outside host's answer): the row says so,
and that a relayer can bring it over. Of 80 blocks asked on 21 December
2026 (40 of Ethereum's, 26,683,273 to 26,683,312, and 40 of Sepolia's,
12,387,144 to 12,387,183) none had one: the longest single receipt was
318,833 bytes; six of Ethereum's 40 had ALL their receipts together over
1 MiB (up to 1,738,367 bytes), which is why they are asked in parts.

**Who shows the relay the next committee.** The relay learns the next
period's committee only from an update that names it AND whose finalized
block is not before the one the relay holds (`ethrelay`'s `update`:
"Ethereum finalized slot regression/skip"); without it, at its period's
end it takes no update at all, and its operator has to set it up anew. A
beacon node's newest finality update names no next committee; the update
that does is the period's "best" one (`updates?start_period=`), which
stands early in its period: asked on 21 December 2026, Ethereum's was at
slot 65 of 8192 of the period before and at slot 1452 of the current one
(the newest finality was then at slot 6848), and Sepolia's at slot 64 of
both. So a proof made here carries THE NEWEST PERIOD'S OWN UPDATE before
the newest finality (in the newest's place where its finality is the
newest already) whenever the newest finality alone would leave the relay
without the next committee: above all when the proof is what brings the
relay into a new period, which that update does itself, naming the
committee after. It costs the first person of each period one more
transaction. The update is left out, and the newest finality is brought
all the same, where the beacon node has none of that period yet, where
it does not hold, or where the relay would not take it.

WHAT IS LEFT: a relay that somebody brought into its period by a newest
finality alone (a relayer run without a period, or an app from before
this) and that has since been moved past the period's update. Nothing a
person's proof carries can show it the next committee then, and it stops
at the period's end. Closing that needs a change of the relay's own rule
(to take the next committee from an update whose finality is older than
its own, without moving back), which is not made here. NOT RUN: any of
this against a real network's relay; it is read from the relay's rules
and those answers, and held by tests on the test beacon chain
(`client-plugin/tests/own.rs`).

## What it depends on

- **`apps/eth-relay`** (`ethrelay`, and its validator `ethrelay+255`): which
  Ethereum blocks are final. A network's producers must have marked the
  validator (`isVerify`); see that app's README.
- **`apps/signing`** (`signhash`): the three providers' keys and signatures.
  Each provider runs `apps/signing/offchain/daemon`.
- **`tokens`**: the bridge's tokens, one a coin, each made by the bridge
  (8 decimal places for ETH; for another coin the places the vault fixed
  when it registered it: the coin's decimals where they are 8 or fewer,
  else 8, and fewer where the coin's supply would not fit a quarter of 64
  bits at that). The token service writes a token `issuer.name`, and the
  name alone where it is its issuer's account name: ETH's token is named
  `eth` by `init`. Another coin's token has no name until the `eth`
  account gives it one (the token service's own action: the bridge has no
  naming action, and what a contract says its name is is never taken), so
  it is `eth.#<number>` until then and `eth.<name>` after. What a wallet
  shows of a token is registered with the token service where the token
  is made (`describe`), and no wallet asks the bridge's code for it:
  ETH's is "Ether, kept 1 for 1 by the bridge"; a coin's is the contract
  it stands for, whole and in the checksum form ("Ethereum coin
  0x5b18…6b24" written out, 56 characters), which is what a person
  compares before they trust a coin's name. The `eth` account may put
  other words there when it names the coin. What the bridge holds for an
  account is named "Held for you" (`nameKind` of kind 16), so that a
  wallet says those words and not "type 16". No token has a display
  name, and no picture is registered yet. What the bridge
  credits is HELD FOR the account by the bridge (`<token>.<account>.16`,
  of each coin's token), which the account may
  withdraw into its own balance once it has accepted the token. A
  withdrawal's allowance is taken out of what is held; where that is not
  enough, the client plugin ASKS the wallet's plugin for the difference
  (`request_payment`) and adds its own `withdraw` to the same transaction.
  It never builds a transfer itself.
- **`apps/eth-relay/offchain/relayer`**: publishes proofs. Anyone runs it.
- **An Ethereum node** and the vault contract deployed there
  (`offchain/contracts/EthVault.sol`). **Who deploys it: whoever sets the
  bridge up, once**, with the three providers' derived keys.
- **The user's vault** (the client's `vault_*` calls), for the wallet's
  keys, and **the client's `outside` call** with the person's list of
  hosts this app may reach, for the wallet's Ethereum node. A terminal
  has no vault: there the wallet says so.

## ETH custody and accounting

`offchain/contracts/EthVault.sol` is a minimal Solidity 0.8.30 vault for ETH and
any ERC20 coin. It has no owner sweep, upgrade, key rotation, arbitrary-call
authority or gas reimbursement mechanism.
Three independent providers use the signing app (`signhash`, `apps/signing`).
`eth` owns a distinct key from each provider and uses child path `[0,0]`.
The daemon only sees Psibase key/hash requests and needs no Ethereum RPC.

**A coin is untrusted.** Anybody registers one on the vault
(`register(coin)`: the vault reads its decimals once and fixes the unit, and
says `Registered`); anybody proves that event to the bridge (`register(block,
fact)`), which makes the coin's token and its row. The bridge has no list of
good coins and takes nothing a contract says of itself but its decimals, as the
vault recorded them. A deposit of a coin counts what the VAULT RECEIVED (its
balance after less its balance before), in whole units, so a coin that keeps a
fee on a transfer is counted as it arrived. Each coin is counted apart: a batch
can never pay out more units of a coin than were deposited of it. Not supported:
a coin whose balances change without a transfer (a rebasing coin).

Initialization requires a finalized account proof of the **compiled runtime code
hash** and the constructor's `Configured` event in the same authenticated block.
The event must match the deployment identity, Ethereum chain ID and all three
bridge-owned derived public keys. The exact Solidity build settings, ABI,
bytecode and runtime hash are retained in `offchain/contracts/EthVault.json` and
`offchain/contracts/runtime.keccak`.

Deposit ETH via `vault.deposit(uint64 recipient)` with an integral number of 10-gwei token units,
and a coin via `vault.depositToken(coin, amount, recipient)` after approving the vault.
The recipient is the exact Psibase account number, not the proof publisher or an
Ethereum address. Plain ETH sends are rejected. A finalized successful deposit
receipt mints once, of the coin's own token, less the deposit fee (in that coin):
1% from the first day, split equally between the treasury and first valid proof
publisher. All units and fees are integers.

**The deposit fee can be changed, with a day's notice.** The bridge's own account
announces another fee and prover's share (`setDepFees(fee_bps, publisher_bps)`,
hundredths of a percent; the fee is 1% at most). It is the fee of every deposit
PROVEN a day later or after, and of none before: a deposit is charged the fee
of the moment its proof is brought over, not of the moment it was sent, so
whoever read the terms has a day to bring theirs over. Announced again before
its time, the day begins again. Nothing changes because time passed: the terms
(the `Terms` event, and `bridge { feeBps publisherBps nextFeeBps
nextPublisherBps nextFeeAt }`) say the fee and the announced one with its time
as the row has them, and the first deposit proven at that time or after makes
the announced fee the fee and says the terms again; so does another
announcement made after that time. An announcement is taken back by announcing
the fee as it is. The page's About and Move in, the review of a move in from
the Wallet (where the account would be credited another amount), and the
terminal's Bridge screen say an announced fee with when it begins. A deposit of a coin whose
registration the bridge has not been shown is refused, in words that say to
prove its registration first; nothing is lost: it is credited when it is
proven again after that.

**Credited once, for good.** That a deposit of the vault's was credited is one
bit of a table of its own (`Credited`: 256 of the vault's deposit numbers a row,
40 bytes; a million deposits are 3,907 rows, 156,280 bytes), which is never
removed: a deposit whose history row is long gone is still refused as credited.

The native token uses **8 decimals**, Psibase’s supported maximum, so one unit is 10 gwei. An 18-decimal u64
token would hold at most about 18.446744 ETH in total units. The vault rejects
deposits finer than 10 gwei; the bridge never truncates wei silently.

`withdraw(token, receiver, amount)` escrows the principal, and for ETH the
initialized service fee as well: the flat `withdrawal_fee` is in units of `eth`
and is charged on withdrawals of `eth` ONLY (a withdrawal of another coin costs
nothing here). The receiver is 20 bytes; the zero address and the vault itself
are refused. Queued requests can be cancelled only by their owner. Batches select
request IDs in order, whatever their coins, after five minutes or the initialized
request threshold (1–32). Only one batch is outstanding at a time. The service
constructs the exact payments and the EIP-712 digest (domain version 2), binding
chain ID, vault address, deployment identity, nonce and the ordered coin,
receiver and amount of each payment. Signers authorize only finalized generic
hash requests. Two signatures are converted to canonical Ethereum form and
ordered by recovered address; anyone may broadcast the resulting calldata and
pay Ethereum gas.

The vault **sends each signed payment at once**, with a fixed allowance of gas
(150,000), reading no more than one word of what a coin answers.
A payment that fails (a receiver that refuses ETH, a coin that refuses or
answers false) is **kept** by the vault for that receiver, and the batch goes on:
no receiver and no coin can block a batch. Anyone can call `claimFor(coin,
recipient)` to deliver what was kept to that exact address. A kept payment is
PAID all the same for the bridge: after a finalized `BatchExecuted` proof,
Psibase burns the paid principal and transfers the already backed service fee.
There are no timeout refunds of committed withdrawals. Claim gas is paid by the
caller, not taken from reserves.

The accounting is each coin's own (its row: `reserve`, `liability`, `locked`),
and every action that changes a coin's counts checks, FOR EACH COIN IT TOUCHED,
before it ends:

```
the coin's reserve = the coin's bridge-issued liability
what the bridge holds in the coin's withdrawal subaccount = the coin's locked allowances
the coin's token's current supply <= the coin's liability
```

A coin whose count is wrong stops every action on that coin, and no other coin
(a test makes one coin's row wrong and sees it). `gather` changes no count and
checks none; `makeBatch` checks the coins of the batch it makes.

**History is removed after 548 days.** A credited deposit, a finished request
(paid or cancelled) and a settled batch are history: each is kept 548 days from
when it was credited, finished or settled (the block's time, on the row, with an
index by it). Each NEW record of history of a kind (a deposit credited; a
request cancelled or paid; a batch settled) removes up to 2 expired records of
that kind, oldest first; `clean(n)` removes up to 64 more of any kind (deposits,
then requests, then batches) for whoever calls. An open request and an
outstanding batch never expire. Removing emits nothing, as in the token
service: a client that has followed the events for that long holds rows a new
reader is no longer answered. Every loop has a stated bound; nothing collects a
table.

What the vault keeps for a receiver is a direct obligation to that Ethereum
address and no longer backs a Psibase token. Sparse proofs are not a complete
balance/deposit-history audit. Custody/governance trust remains comparable to the BTC 2-of-3 design.
The bridge mints and burns each of its tokens, which is its work, and has
given up all three of an issuer's rights over what others hold: it can neither
take a token back, freeze it nor cancel it (`UNRECALLABLE`, `UNFREEZABLE`,
`UNCANCELLABLE`, set where each token is created). Whoever holds the account
`eth` can still replace the bridge's program.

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
  the two test coins and a receiver that refuses ETH are created; both
  coins are registered on the vault;
- block 2: three deposits for `alicesmith`, named by the number the account
  has today (computed by `psibase_names`): 1,000,000 units of ETH,
  500,000,000 of TestCoin and 250,000,000 of TetherLike (each coin approved
  first);
- block 3: `execute` of three batches, each signed by providers 1 and 2:
  batch 0, 800,000 units of ETH; batch 1, ETH and both coins to two
  receivers; batch 2, ETH to the refusing receiver (KEPT by the vault) and
  a coin.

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
not the keccak-256 of the checked-in `runtime`. It also holds the vault's
rules in that EVM (`offchain/fixtures/tests/vault_rules.rs`), against a
coin and a receiver written to misbehave (`TestHostileCoin.sol`,
`TestHostileReceiver.sol`): a coin that keeps a fee, answers false, answers
nothing, answers too much, burns all its gas, or calls the vault back; a
receiver that refuses, burns all its gas or calls back. One of them pins
the least gas `execute` needs for a batch of 32 payments that are all
hostile, in four mixes (6,272,422; 6,218,347; 5,932,653; 6,253,217), each
below 150,000 + 240,000 a payment and, doubled, below the 16,777,216 a
transaction may use.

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

### The two test coins

`offchain/contracts/TestCoin.sol` and `TetherLike.sol` are TEST coins for
the development node below and for the test evidence, and nothing of the
bridge depends on them.
The first is an ERC20 as the standard says it, with 18 decimals. The
second behaves as Tether does where Tether departs from the standard: 6
decimals, and `transfer`, `transferFrom` and `approve` answer nothing. It
also says of itself what Tether says ("Tether USD", "USDT"); it is not
Tether, and that it can say so is why a wallet shows what a contract says
in quotes beside its address.

Their build records (`TestCoin.json`, `TetherLike.json`) are made and
checked as the vault's is, by the same compiler with the same settings:

```sh
node offchain/contracts/compile.mjs <soljson.js> --check            # every contract of the folder against its record
node offchain/contracts/compile.mjs <soljson.js> TestCoin           # prints one record anew
```

The check was run on 21 December 2026 for all five records of the folder
(the vault, the two test coins, the hostile coin and the hostile
receiver): the compiler makes each checked-in `bytecode` and `runtime`
byte for byte. The development node's tests hold what is at each coin's
address to its record's `runtime`.

`TestHostileCoin.sol` and `TestHostileReceiver.sol` are for the vault's
own tests and nothing else: neither is in the test evidence's blocks, in
the development node or in anything deployed.

## The development Ethereum node: a test tool

**`offchain/devnode` is a TEST TOOL. Never use it with anything of
value.** It is not a node of any network. It keeps nothing when it stops.
Anybody who can reach its port can do anything on it. The one funded key
is a test key its caller made.

It is the test chain of `offchain/fixtures`, used as a library (the EVM is
`revm`; a block has true roots; a transaction is the signed EIP-1559 bytes
a real node is sent, and its signer is recovered from them), with the two
test coins created on it, behind Ethereum's JSON-RPC over plain HTTP on
`127.0.0.1`. One request or a batch; any origin may ask. The methods:
`eth_chainId`, `eth_blockNumber`, `eth_getBalance`,
`eth_getTransactionCount`, `eth_call`, `eth_estimateGas`, `eth_gasPrice`,
`eth_maxPriorityFeePerGas`, `eth_feeHistory`, `eth_sendRawTransaction`,
`eth_getTransactionReceipt`, `eth_getTransactionByHash`,
`eth_getBlockByNumber`, `eth_getBlockByHash`, `eth_getLogs`.

```sh
./build.sh devnode      # builds it, and says where it is
eth-devnode serve --key-file <file> [--port <port>] [--chain-id <id>]
eth-devnode give-eth --port <port> --key-file <file> <address> <wei>
eth-devnode give-coins --port <port> --key-file <file> <coin> <address> <units>
eth-devnode serve --evidence [--port <port>]             # the test evidence's own chain (below)
eth-devnode serve --evidence --beacon <network.json>     # and a TEST beacon chain around its blocks (below)
eth-devnode give-eth --evidence --port <port> <address> <wei>
eth-devnode give-coins --evidence --port <port> <coin> <address> <units>
```

`serve` listens on the port given, or on a free one, and says one line of
JSON: the port, the chain id (1337 unless another is given), the funded
address and each coin's address. The account of the key in `<file>` (32
bytes in hex, which the caller wrote; the program never says it) holds
1,000,000 ETH and the whole supply of both coins, 1,000,000,000 of each.
The two `give` commands are ordinary transactions of that account, signed
where they run and sent with `eth_sendRawTransaction`: the node has no
door that makes money from nothing.

**Its evidence mode.** `serve --evidence` serves the chain the test
evidence was made on, as its generator runs it (`offchain/fixtures`, used
as a library; the generator itself is not changed and the evidence is not
written again): chain 1337, the vault at the address the evidence's proofs
name, the two coins registered with it, the three deposits credited and
the three batches executed, the first payment of the third kept by the
vault for the address that refused it. So the vault there answers
`claimable(coin, recipient)` as the vault of the evidence would. It takes
no key file: its funded account is the generator's own deployer (a TEST
key that library makes; nothing of it is written here), which holds what
the evidence's run left it. `--key-file` with `--evidence`, and a chain id
other than 1337, are refused. Its line of JSON adds `evidence`, `vault`
and `refuser`. The walk uses this mode, so that her Wallet's read asks the
very vault the walk's bridge is bound to.

**Its test beacon chain.** `--beacon <network.json>` (the relay's network
as JSON: genesis root, genesis time, forks) makes the node answer, on the
same port, the two routes a light client asks a beacon node: `GET
/eth/v1/beacon/light_client/finality_update` and
`/eth/v1/beacon/light_client/updates?start_period=&count=`
(`src/beacon.rs`). It is A TEST CHAIN OF ONE KNOWN KEY, signing as all
512 members of every sync committee by the rule the relay's own test
beacon uses (`dev_beacon`), on the clock of that network: a slot's
execution block is the node's newest block dated before the slot's end,
and the newest finalized slot is three behind the clock, so a block is
final there 24 to 36 seconds after its date (Ethereum takes about a
quarter of an hour); the evidence's own blocks are final from the start.
The headers, state roots and branches are true to the layout the relay's
validator checks, and the signature is a real BLS signature of that test
committee: the relay takes its updates exactly as it takes a real
network's, with the test committee in place of Ethereum's. Where the
network's schedule has a Gloas fork, a finalized header of a slot from
the fork on is in Gloas's form: no payload header, and in its place the
hash of the execution block (`execution_block_hash`) with its branch;
that block's header is then asked of the node itself
(`eth_getBlockByHash`), as a relayer or a person's own proof asks a real
Ethereum node. `--clock <file>` is FOR A TEST THAT MOVES THE TIME ITSELF:
the node's time is then the seconds that file says, read at every
request, and not the machine's; a block is dated by it and the beacon
chain's slot is counted from it, so the plugin's tests of a deposit on
its way wait for nothing and do not depend on how long the machine takes
(the walk runs on the machine's own clock). Its line of
JSON adds `"beacon": true`. This links `blst` (a C library, through
`ethrelay-core`'s `bls`) into the TEST TOOL, and into nothing that is
deployed. In the walk the proofs of the deposits a person brings over
themselves are MADE from this node (its blocks, and this beacon chain),
on her device, and published by her press ("What was run in a real
client"). Every other proof the walk's chain takes is the evidence
file's.

What it does not do. A transaction is in a block of its own at once, or
refused: there is no pool, and nothing is ever pending. Only the latest
state is kept: a balance, a nonce, a call or an estimate asked of an older
block is refused in words. An estimate is what the call spends before any
refund when run with a whole block's gas; a real node searches for the
least limit that succeeds, and for a transfer of ETH or of a coin the two
agree (a test sends with exactly the estimate, and with one gas less).
Only type 2 transactions with an empty access list are taken. There are
no filters but `eth_getLogs`, no accounts of its own, no consensus:
nothing here is final in any sense but its test beacon chain's.

Nothing but `./build.sh devnode` builds the program, and it is no part of
`ethereum.app/`. `./build.sh test` runs its tests (the chain's additions
in `offchain/fixtures/tests/chain.rs`, one of them against a transaction
of Ethereum's own transaction tests; `offchain/devnode/tests`), each of
which starts and stops its own node on a free port.

## What changed in bringing it over

- `tokens2` is `tokens`: a transfer has `flags` and `terms`; the held
  escrow's offer is "trustee and beneficiary may withdraw"; a token has no
  NFT (the bridge is its issuer for good); supply is `issued - retired`.
- The validator is `ethrelay+255`, not `verify-eth`, and its evidence is
  attached by the relay's plugin, not by the bridge's (see `prove`).
- The query service asks for no flag: it used `isPrivileged` to open the
  relay's and the signing service's tables. It now ASKS the signing
  service (`signhash.findRequest`), and ends with `serve_site`.
- The client plugin's withdraw asks the wallet with `request_payment`
  (the wallet's `deposit_into` is gone).
- On 20 December 2026 the app moved to the live-query model, as the
  Bitcoin app and the Ethereum relay: declared UI events in place of the
  four history events, the query service pql only, the plugin a store
  with live queries, pending state and typed intents, the terminal view
  a second view of it.

## What is not done, and what was not run

- **Coins: what is left.** The vault, the rules, the service, the query
  service, the plugin and both views take any ERC20 coin (tests: the
  whole life of ETH and of two coins on a simulated chain; the walk moves
  three coins on a real node). Not done:
  - The app's own wallet sends a deposit and a coin's approve (Wallet,
    Move in) and the plugin makes and publishes a deposit's proof ("A
    deposit the person brings over themselves"). It does not send a
    registration, a batch's execution or a claim: each of those calls is
    SHOWN, for an Ethereum wallet of the person's own. And the proof of a
    registration or of a batch's execution is still somebody's file:
    `prove` takes its steps from a file, in the terminal view.
  - A coin is drawn as text. The issuer's plugin draws no coin for it,
    here or in Home's Wallet (`account_kinds`).
  - Nothing in the app names a coin: the `eth` account does, with the
    token service's `setName`, once for a token. The walk does it from
    the command line.
  - Bring another token reads no node: it says nothing of what the
    contract calls itself, its decimals, or whether it is a coin at all
    (the vault reads the contract's decimals and supply itself, when the
    call is sent).
  - What the vault keeps shows only once the account's Wallet has read
    Ethereum, for the newest 16 pairs of coin and address its paid
    withdrawals went to, and never in a terminal (a terminal has no
    vault, so no wallet reads there).
  - The first 50 coins by token are answered and shown; a row of a later
    coin is left out. Nothing pages past them.
  - What a coin's contract calls itself is shown only for a coin the
    account added to its own Ethereum wallet on this device.
- **The largest answers.** Held by a test of the plugin
  (`client-plugin/tests/page_queries.rs`), for the page's three queries
  of the bridge at the bounds (50 coins each with a name of 18
  characters, an account's 50 deposits and 50 withdrawals, 20 batches of
  32 payments of 32 coins): what is everybody's 40,247 bytes, the
  account's own 14,779, a batch with its call 10,441. Most of the first
  is the batches' sums, each with its coin's label. Not in them: what
  the contracts say of themselves and what the vault keeps.
- **Removed history is not said.** After 548 days a client that followed
  the events holds rows a new reader is not answered (above).
- **On the simulated chain no deposit or batch can be proven 548 days
  later** (the relay's trust period is far shorter), so the removal of
  two expired deposits by a new deposit, and of two settled batches by a
  newly settled one, is tested with rows the test itself puts in the
  chain's state with times in 1970; requests are removed by a real
  `cancel` 548 days on, and `clean` there removes real rows of all three
  kinds.
- **Rows older than the bounds are not served.** The query service
  answers an account's newest 50 deposits and 50 withdrawals and the
  newest 20 batches; there is no paging to older ones, in the schema or
  in a view.
- **Nothing says that a provider published a signature.** The signing app
  tells the bridge nothing, so no event of the bridge's says it: a
  batch's `published` is as of when its detail was read (when a view
  opened it, or the bridge last said the batch). In the terminal view,
  leaving a batch and opening it again reads it again.
- **The page does less than the terminal view, of the bridge.** Its
  wallet moves in to the bridge and a deposit is brought over on it; for
  the rest the page still shows each call (to bring a coin, to execute a
  batch, to send on what the vault kept) for a wallet of the person's
  own. It has no `prove`, `make_batch` or `gather`: publishing a proof
  from a file, making a batch and gathering a signature are the terminal
  view's. It lists what the plugin holds (an account's
  newest 50 of each) with no search and no paging, and a deposit carries
  no time, so "Under way" is the withdrawals, then the deposits, each
  newest first.
- **What was run in a real client, and what was not.** The walk
  (`tests/walk.sh`, in `tools/check-app ethereum`) runs the page in
  Chromium, in Home's frame, against a real node, as a person who signed
  up there as `alicesmith` and added the app from the store. Everybody
  else is played by `tests/side.sh`, one step at a time, and after each
  the open page is looked at with nothing pressed and no reload.
  THE MONEY FLOW IS THE TEST EVIDENCE'S OWN SCRIPT, with its two more
  coins and its three batches, payment for payment (each batch's
  execution is proven with the evidence's own proof): the relay moving
  on; the ETH deposit credited; a move out of 0.008 asked on the page,
  and a second one cancelled there; the vault's registration of each
  coin proven, and the page lists it with nothing pressed as `eth.#3`
  and `eth.#4`, each beside its contract, "Not named by the bridge.";
  both coins' deposits proven, and 4.995 and 249.75 are held, each with
  its coin's own places; the `eth` account names token 4 `usdt` with the
  token service's `setName`, and the page says `eth.usdt` with nothing
  pressed, while the other stays `eth.#3`; Move in for `eth.usdt` shows
  the coin's approve (to the coin, the vault as spender) and then the
  vault's deposit; Bring another token refuses a coin the bridge has and
  shows the vault's register call for another address; batch 0 (ETH)
  made, signed and settled; batch 1 of three coins: 0.001 eth and 3
  `eth.#3` asked on the page, the latter then seen in the terminal view
  (every coin's line with its own places, and the request in Activity),
  200 `eth.usdt` asked IN THE TERMINAL VIEW and seen on the open page;
  the batch's part opened under the row pressed, with what it pays coin
  by coin and a call whose data is the very call the evidence's vault
  executed; batch 2 of two coins, of which the vault KEPT the ETH for an
  address that refuses it: both rows say paid, nothing shows as kept
  until her Wallet has read Ethereum, and then "Kept by the vault" shows
  0.0005 eth there to claim for that address, with the call that sends
  it on; and at the end, beside each coin, what its contract calls
  itself, in quotes, as her Wallet's list has it ("TEST" beside `eth.#3`,
  "USDT" beside `eth.usdt`). A BATCH IS OF THREE on the walk's chain
  (the evidence's batch 1 is), so batches 0 and 2 are made five minutes
  after their oldest request: the walk does the coins' part in the first
  wait and the wallet's part in the second. Then the screens at 390 wide
  and dark; `clpsi open eth` beside the open page as the same account (a
  move out asked in the terminal shows on the page, its Cancel pressed
  on the page shows in the terminal); and the app's own address typed
  as a tab, which ends in Home. The walk's headers say what is held at
  each step.
  **Her own Ethereum wallet is walked in the same page**, after the
  bridge's flow: the app opens on the Wallet with her address from her
  vault and no passkey prompt; Settings names no built-in node for chain
  1337, refuses plain http in the plugin's words, and takes her own; the
  Wallet reads it when she opens the screen; the faucet gives her 2 ETH
  and both coins, and for 72 seconds with the page open and nothing
  pressed the node's front sees no request and the page does not change;
  Read again shows the ETH; each coin is added by its contract, with what
  the contract says of itself in quotes before it is added; ETH and each
  coin are sent with the quote first, each row "sent" at once and "in
  block N" after a read; the node itself, asked directly, holds what the
  page says to the last wei; the Wallet, Receive, Send, Add a token and
  Settings at 390 wide and dark; a host she never allowed is said to be
  not allowed (and the front sees no request for it), a node that
  stopped is said to be not answering, and neither loses what was read;
  "Show the recovery phrase" opens a tab of its own at the vault's page
  (the walk stops that tab's request: no phrase is shown or read); the
  terminal view says its one line of the wallet; and at the end her
  address is the one the walk makes, by its own Keccak-256, of her
  vault's public key at m/44'/60'/0'/0/0.
  **Her own deposits are walked there too, to the end** (run of 22
  December 2026, 08:28, Chromium at 1280x800, at commit 4d6638cb07: 114
  steps, all passed). No relayer runs in
  this part and `side.sh` proves nothing. Settings names no built-in
  beacon node for chain 1337, refuses plain http in the plugin's words,
  and takes the front as her own beacon node without asking it. Move in
  from the Wallet reviews 0.02 ETH as ONE transaction with the most its
  fee can be, the bridge's fee (0.00002 eth, of which 0.00001 for whoever
  brings it over) and what she gets; one press sends exactly that
  transaction, and HER VAULT ASKS HER NOTHING for it (no passkey prompt,
  no sheet of Home's); the row says "sent" with no read. For 72 seconds
  with the page open the front sees no request, while the test beacon
  chain makes the block final. She comes back: one read (her node; the
  beacon node's two routes, once each) makes the proof on her device,
  "Bring it over sends 2 proof steps in 1 transaction of this network.",
  and the relay and the vault are what they were. 50 of the Tether-like
  coin is reviewed as TWO transactions (approve of exactly 50, then the
  deposit) and sent with one press, again with no prompt and no sheet;
  on the node she holds 50 less, the vault 50 more, and the allowance is
  spent; read at once its row says its block and "Ethereum has made
  final up to block 10"; after the wait one read on the Bridge screen
  makes both proofs (the coin's 2 steps; the first one's 4, with two
  headers further back). The Bridge screen, the Wallet, the review of a
  coin's move in and Settings fit at 390 wide (the review's words ran
  out of their part there in the run before, and the list's items now
  wrap). Named by its hash on the Bridge screen: what is no hash is
  refused in words, her send of 0.25 ETH is "no deposit into the
  bridge's vault", the evidence's own deposit is "Credited." for her,
  and each of the two is taken off the list. A third deposit (0.03 ETH,
  sent from the Wallet) is named IN THE TERMINAL VIEW by its hash, with
  `n` and `e` naming her two nodes and `clpsi outside allow` her host:
  its line says "proof ready", 2 steps in 1 transaction, and the open
  page shows nothing new. BRING IT OVER, pressed on the Bridge screen
  for her first deposit, publishes its proof in ONE transaction of this
  network as `alicesmith` (4 proof steps: Ethereum's finality as the
  test beacon chain signed it, the headers back to her deposit's block,
  her deposit's receipt) and asks no node; with nothing else pressed the
  row says credited (1.5 s after the press in that run), 0.02045 eth is
  held for her (0.01998 credited, and the 0.00001 for whoever brings a
  deposit over, which is her), and no passkey is asked for. She comes
  back to the Bridge screen: the relay has moved on since the coin's
  proof was made (her own first proof moved it), the read makes that
  proof anew for the relay as it is now, and its Bring it over credits
  it in 1 step: 99.725 `eth.usdt` held for her, 100 in the vault. THE
  THIRD DEPOSIT IS BROUGHT OVER IN THE TERMINAL VIEW: its device kept
  the deposit and not its proof, `r` reads again, `o` publishes 2 steps
  in 1 transaction signed by the terminal's key for her, its line says
  credited, and the open page shows it credited with nothing pressed
  and no reload, and 0.050435 eth held. On the page her own row of that
  deposit says credited by itself (this device had proven its receipt,
  and the bridge says the credit to her account), and Read again leaves
  it so. Each deposit is then taken off the list with its own press. At
  the end the bridge's query service, asked as her, lists the 3 deposits
  she brought over herself, each with its fee and its bounty to
  `alicesmith`, before the three the publisher proved.
  NOT RUN IN ANY REAL CLIENT: a real beacon node asked by the app;
  Home's question about a beacon node (the walk's is the same host as
  her Ethereum node, allowed already); another account signing in while
  a call waits (the plugin's tests play it at every wait of every
  call); a relay a period behind, a deposit more than 128 blocks back, a
  block whose receipts take more than one answer, a proof in more than
  one transaction, an allowance of another amount set to nothing first
  (each is a test of the plugin's).
  WHAT PLAYS ETHEREUM THERE: the development node (below) in its
  evidence mode, behind an
  https front the walk starts, with the network's own certificate,
  at `outside.<the network's name>:<a free port>`. NOT
  `outside.localhost`: the walk's browser (Home's e2e `lib.mjs`) looks up
  no name outside the network's. The host is put on her list of outside
  hosts from the client's own frame, since this tree's page library has
  no question for Home to ask (the page says "This network cannot ask
  yet." and the walk holds that). The front serves the certificate and
  key the network's node has (it is for every name under the network's):
  that key is the one the walk's browser is told to take, so the walk
  does not depend on what the machine's keychain trusts, and no
  certificate is signed for it.
  NOT RUN of the wallet: Home's question about a host; a locked vault,
  or none on the device (the link to the client's sign-in page); the
  vault's own page past the tab opened for it, and bringing a phrase in;
  a second address; a node built in for a network, asked by the app
  (each was asked the wallet's nine methods by hand on 21 December 2026,
  as a browser asks from another site: never through the client, by a
  test or by the walk); a send that fails in its block.
  NOT RUN: Safari, or any WebKit (in Playwright's WebKit the
  network's own sign-up with a secret key did not end in Home on the
  walk's chain, so the walk stops at its first step there); the wallet's
  question when a withdrawal asks for more than the bridge holds for the
  account; an Ethereum wallet sending any call the page shows (a
  deposit, a coin's approve, the vault's register, a batch, a claim: the
  walk holds what each call is, and sends none); the terminal view's
  `prove` (of a deposit, an execution or a coin's registration),
  `make_batch`, `gather`, its Deposit and Bring calls and its kept list
  against a node (the plugin's and the view's tests play them); a coin
  as a visitor sees it; a coin past the first 50; a session lost, or a
  node that stops sending events, while the page is open. The plugin's,
  the page's and the terminal view's own tests stay behind a played host
  (the node, the wallet's and the relay's plugins are the tests'; for
  the page, the plugin's answers are its own bytes, played).
- **The vault and an Ethereum node are outside programs.** For the
  bridge's flow the walk takes no proof from an Ethereum node: it uses
  the test chain's blocks and proofs (above) and a TEST beacon chain.
  For the wallet its Ethereum is the development node in its evidence
  mode: the evidence's own chain, so the vault there is the one the
  bridge is bound to and says what it keeps. The proofs of the deposits
  she moves in from the Wallet there are made by her own plugin, from
  that node's blocks and its TEST beacon chain, and published by her
  press (above); no real Ethereum
  node and no real beacon node was asked by the app in any test or walk
  (the public ones were asked by hand, for the fixtures of
  `client-plugin/tests/data` and the figures above).
- **Not launch-ready**: no live vault, no independent providers, no keeper;
  a mainnet launch needs an audit of the vault and of the proof binding.
