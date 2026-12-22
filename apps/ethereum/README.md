# Ethereum bridge

`eth`: ETH, and any ERC20 coin the vault registered, held in a 2-of-3
vault on Ethereum, each a token here, every registration, deposit and
payment proven through the Ethereum relay; and the account's own Ethereum
wallet, whose keys are in the user's vault on the device.

**Coins: the vault, the rules, the service and the query service take any
ERC20 coin. The client plugin holds every coin and the views show ETH
only** (the end says what is left).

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
    src/wallet.rs       the account's own Ethereum wallet (addresses, what they hold, sending, coins, nodes)
    src/evm.rs          Ethereum's forms for it: 256-bit numbers, RLP, a type 2 transaction, an address, JSON-RPC
    tests/              the plugin behind a played host (live.rs, prove.rs), and its schema;
                        wallet.rs: the wallet behind a played vault, a played `outside` call and a played node,
                        and against the development node; wallet_host/: what plays them;
                        page_queries.rs: what it answers the page's queries, kept as the page's fixtures
  cli/                the terminal view: a second view of the plugin  -> cli/cli.wasm.br
    tests/screen.rs     the view's queries opened on the plugin itself, its screen read as text
  site/               the page: a third view of the plugin (React), five screens  -> site/
    src/queries/        its six queries, prepared when it is built (tools/page-queries.mjs -> src/generated/)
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
  offchain/devnode/   a TEST TOOL: a development Ethereum node in memory, for the wallet's tests and walk
                      (a member of that workspace; native, NOT deployed, built only by ./build.sh devnode)
  tools/              page-queries.mjs (prepares the page's queries), app-folder.mjs (lays out ethereum.app/)
  tests/              the first-time walk on a real chain (the fourth of tools/check-app's checks)
    walk.sh             the set-up, from the command line; then the two below
    browser.mjs         a person in a browser: the page in Home's frame, the money flow watched on it;
                        then her own Ethereum wallet, against the development node behind an https front
    terminal.mjs        `clpsi open eth` beside the open page, as the same account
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
./build.sh test                   # the rules (5), the test evidence (27), the development node (14), the plugin (57), the page (92), the terminal view (8), 9 tests on a simulated chain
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
| `Terms` | everybody | `init` | the Ethereum chain and vault, paused, the fees, the batch size, the treasury, the three providers and their signer addresses |
| `Coin` | everybody | `init` (ETH), `register` (another coin); `deposit`, `withdraw`, `cancel`, `complete` for each coin whose counts moved | the coin as it is now: its token, its contract (all zeros: ETH), the contract's decimals, the token's places, what is in the vault of it and what of that is locked. Never by `makeBatch` or `gather` |
| `Credited` | the owner | `deposit` | the deposit: the vault's id, the coin's token, the amount, what was credited, the fee, the publisher's bounty and who published, the Ethereum block, when |
| `Request` | the owner | `withdraw`, `cancel`, `makeBatch` and `complete` (each request) | the withdrawal as it is now: id, the coin's token, the receiver, amount, fee, when asked and when finished, status (0 queued, 1 in a batch, 2 paid, 3 cancelled), its batch |
| `Batch` | everybody | `makeBatch`, `gather`, `complete` | the batch as it is now: nonce, status (0 outstanding, 1 settled), which signers' signatures are gathered (bits), when made and settled, the block that settled it, its digest, its payments (token, receiver, units; never the request or whose) and, once two are gathered, the two signatures the vault is called with |

An action that is refused says nothing. An address is 20 bytes and a hash
32, not text, and a batch has at most 32 payments and two signatures, so
each event's data is bounded: `Terms` 138 bytes, `Coin` 43, `Credited`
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
  each batch with all its payments. WHAT IT ANSWERS A VIEW IS ETH: the
  bridge's totals are ETH's counts, `mine` lists the deposits and
  withdrawals of ETH, and a batch's count, sum and payments are those of
  ETH. Nothing of another coin is shown as ETH, and none is shown yet.
- Its schema is the query service's fields, and: `user` (who is signed
  in); `relay`, the Ethereum relay as the relay's own plugin says it (a
  live query of `ethrelay`'s plugin; null until it answered, the field's
  failure when it stopped answering); `mine.held`, which follows the
  wallet's word on what the bridge holds for the account (a live query of
  the wallet's plugin); and on a withdrawal `canCancel` and `pending`.
- `batch(nonce)` is read each time a view opens a query that selects it,
  and again when the bridge says the batch. Between the two nothing says
  that a provider published a signature.
- `user` and `mine` are for this app's own view: asked by anybody else,
  those fields fail. What is public is anybody's.
- A visitor follows nothing: what it is shown is read when a query opens
  (`followed: false`). After a lost subscription and after a sign-in,
  everything is read again, once.

What the user does is an intent, in the token's units, answering the
transaction's id: `withdraw(address, amount)` (of ETH; when the bridge holds too
little, the wallet's plugin adds exactly what is missing to the same
transaction), `cancel(request)`, `make_batch()`, `gather(batch, signer)`,
`prove(steps)`. A withdrawal asked for or cancelled here shows at once,
marked `pending`, until the service says the request or the transaction
is refused. Three calls are for the user's own Ethereum wallet and are
never sent from here: `deposit_call(amount)`, `batch_call(nonce)`,
`claim_call(recipient)` answer an `EthCall` (chain id, the vault, the
value in wei, the data as bytes, and what it does in words), from what
the plugin holds; with nothing held they are refused. A batch's call is
the bridge's own and whole, whatever coins it pays; its words say the sum
of ETH and, plainly, to how many recipients it pays other coins.
`claim_call` is the vault's `claimFor(coin, recipient)` for ETH (the coin
of all zeros). The plugin holds
no Ethereum key. The bridge's part of it reaches nothing outside its
host; the wallet's part (below) asks an Ethereum node, through the
client's `outside` call and only inside a call a page made.

`prove(steps)` takes what a proof source answers (one step, a list, or
`{"steps": [...]}`; a step is `{"fact", "witness", "block"?, "batch"?,
"child"?}`) and publishes each step as one transaction, the next when
the one before was applied. The terminal view reads the steps from a
file the user names.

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
  Deposit, Withdraw, Activity, Explorer, Relay), all drawn from five live
  queries of the plugin (`cli/src/queries.rs`). It has no fetch, cache or
  event handler, and no key that reads again. Of the account's own
  Ethereum wallet it shows ONE LINE, on its first screen, in the plugin's
  words: a terminal has no vault, so the addresses and coins are in the
  browser. (It calls `wallet_open` once as it opens, which is how the
  plugin learns that this client has no vault.)
- **The page** (`site/`, at `eth.<network>`, drawn in Home's frame; opened
  as a tab of its own it hands the tab to Home at the same place): five
  screens, all drawn from six live queries of the plugin
  (`site/src/queries/`, prepared when the page is built against
  `client-plugin/api/schema.bin`) and read through the generated types.
  Its places are Wallet, Bridge, Relay and a gear, Settings; About is
  where every "i" leads, and a link in Settings.
  - **Wallet** (`/`): the account's own Ethereum wallet, below.
  - **Bridge** (`/bridge`): what the bridge holds for the account, as an amount
    of the token `eth`; Move in (an amount, then the call to the vault for
    the person's own Ethereum wallet: network, address, ETH, data) and
    Move out (an address and an amount; the fee and what will be taken
    before the press); "Under way", each withdrawal and deposit with its
    state in a few words (credited; waiting for a batch; in batch N,
    signed k of 3; paid; cancelled), what the chain has not said yet
    marked so, Cancel where the plugin says `canCancel`; a withdrawal in
    a batch opens the batch in place (its payments, who signed, and the
    call that executes it once two have); and the bridge's totals. To
    nobody signed in: the totals, and words to sign in. A bridge not set
    up, or stopped, is said, with nothing to press.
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

  It has no fetch, timer, cache or event handler. Of the bridge it calls
  four of the plugin's functions (`withdraw`, `cancel`, `deposit_call`,
  `batch_call`), of the wallet the eleven below, and no other plugin.
  Nothing in it reads again by itself: where a query ended or is not
  followed there is "Read again", which opens it again. What it works out
  for itself is one sum (the amount and the fee), the units of an amount
  typed (the plugin's rule and words, `site/src/lib/amount.ts`, tested on
  the plugin's own cases), an amount of a coin written and read
  (`site/src/lib/coin-amount.ts`), and an address's checksum form. Its
  tests (`./build.sh test`) draw every state from the plugin's own bytes
  (`site/src/fixtures/`, which `client-plugin/tests/page_queries.rs`
  writes and holds to what the plugin answers) behind a played plugin.

| Service action | Plugin intent | Terminal screen, key | Page |
|---|---|---|---|
| (Ethereum) `vault.deposit(account)` | `deposit_call(amount)`: shown, not sent | Deposit (2) `d` | Bridge, Move in |
| `register(block, fact)` with its evidence: anybody proves a coin's registration | | | |
| `deposit(block, fact)` with its evidence | `prove(steps)` | Relay (6) `p`, a file's path | |
| `withdraw(token, receiver, amount)` | `withdraw(address, amount)`: of ETH | Withdraw (3) `w` | Bridge, Move out |
| `cancel(request)` | `cancel(request)` | Activity (4) `c` | Bridge, a row's Cancel |
| `makeBatch()` | `make_batch()` | Relay (6) `m` | |
| `gather(batch, signer)` | `gather(batch, signer)` | a batch on Explorer (5), `g` | |
| (Ethereum) `vault.execute(...)` | `batch_call(nonce)`: shown, not sent | a batch, `x` | Bridge, a row's batch |
| (Ethereum) `vault.claimFor(coin, recipient)` | `claim_call(recipient)`: of ETH; shown, not sent | Relay (6) `c` | |
| `complete(batch, block, fact)`, `relay(fact, child)` with their evidence | `prove(steps)` | Relay (6) `p` | |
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
an address holds: there is no list of them. Moving in to the bridge from
this wallet (the bridge's Move in still shows a call for a wallet of the
person's own). Any proof of what a node says, and the beacon servers. A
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
  it is `eth.#<number>` until then and `eth.<name>` after. What the bridge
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
receipt mints once, of the coin's own token, with the default 0.10% deposit fee
(in that coin) split equally between the treasury and first valid proof
publisher. All units and fees are integers. A deposit of a coin whose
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
the development node below, and nothing of the bridge depends on them.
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
`eth_getBlockByNumber`, `eth_getLogs`.

```sh
./build.sh devnode      # builds it, and says where it is
eth-devnode serve --key-file <file> [--port <port>] [--chain-id <id>]
eth-devnode give-eth --port <port> --key-file <file> <address> <wei>
eth-devnode give-coins --port <port> --key-file <file> <coin> <address> <units>
```

`serve` listens on the port given, or on a free one, and says one line of
JSON: the port, the chain id (1337 unless another is given), the funded
address and each coin's address. The account of the key in `<file>` (32
bytes in hex, which the caller wrote; the program never says it) holds
1,000,000 ETH and the whole supply of both coins, 1,000,000,000 of each.
The two `give` commands are ordinary transactions of that account, signed
where they run and sent with `eth_sendRawTransaction`: the node has no
door that makes money from nothing.

What it does not do. A transaction is in a block of its own at once, or
refused: there is no pool, and nothing is ever pending. Only the latest
state is kept: a balance, a nonce, a call or an estimate asked of an older
block is refused in words. An estimate is what the call spends before any
refund when run with a whole block's gas; a real node searches for the
least limit that succeeds, and for a transfer of ETH or of a coin the two
agree (a test sends with exactly the estimate, and with one gas less).
Only type 2 transactions with an empty access list are taken. There are
no filters but `eth_getLogs`, no accounts of its own, no consensus:
nothing here is final in any sense.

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

- **Coins other than ETH are not in the views yet.** The vault, the rules,
  the service and the query service take any ERC20 coin (tests: the whole
  life of ETH and of two coins on a simulated chain). The client plugin
  holds every coin and shows ETH: its schema, the page and the terminal
  view have no coin but ETH, no intent withdraws another coin, no call is
  made for depositing one (`depositToken`), `claim_call` is for ETH, and
  `mine.held` is of ETH. A deposit, a withdrawal or a payment of another
  coin is not listed (never as ETH); a batch's call says in words that it
  pays other coins. The walk moves ETH only and registers no coin on its
  chain. A coin has no name here until the `eth` account names its token.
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
  wallet does not move in to the bridge: the page still shows the call
  (to move in, to execute a batch) for a wallet of the person's own. It has no
  `prove`, `make_batch`, `gather` or `claim_call`: publishing a proof,
  making a batch, gathering a signature and claiming a failed payment are
  the terminal view's. It lists what the plugin holds (an account's
  newest 50 of each) with no search and no paging, and a deposit carries
  no time, so "Under way" is the withdrawals, then the deposits, each
  newest first.
- **What was run in a real client, and what was not.** The walk
  (`tests/walk.sh`, in `tools/check-app ethereum`) runs the page in
  Chromium, in Home's frame, against a real node, as a person who signed
  up there as `alicesmith` and added the app from the store: the relay
  moving on, the deposit credited, a move out asked on the page, its
  batch made, signed and settled, and a second one cancelled, each
  looked at on the open page with nothing pressed and no reload as
  `tests/side.sh` plays everybody else; the screens at 390 wide and
  dark; `clpsi open eth` beside the open page as the same account (a
  move out asked in the terminal shows on the page, its Cancel pressed
  on the page shows in the terminal); and the app's own address typed
  as a tab, which ends in Home. The walk's headers say what is held at
  each step.
  **Her own Ethereum wallet is walked in the same page**, after the
  bridge's flow: the app opens on the Wallet with her address from her
  vault and no passkey prompt; Settings names no built-in node for chain
  1337, refuses plain http in the plugin's words, and takes her own; the
  Wallet reads it when she opens the screen; the faucet gives her 2 ETH
  and both test coins, and for 72 seconds with the page open and nothing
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
  WHAT PLAYS ETHEREUM THERE: the development node (below), behind an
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
  account; an Ethereum wallet sending a call the page shows; the
  terminal view's `prove`, `make_batch`, `gather` and `claim_call`
  against a node (the plugin's tests play them); a session lost, or a
  node that stops sending events, while the page is open. The plugin's,
  the page's and the terminal view's own tests stay behind a played host
  (the node, the wallet's and the relay's plugins are the tests'; for
  the page, the plugin's answers are its own bytes, played).
- **The vault and an Ethereum node are outside programs.** For the bridge
  the walk has no Ethereum node: it uses the test chain's blocks and
  proofs (above) and a TEST beacon chain. For the wallet its Ethereum is
  the development node, which knows nothing of the bridge's vault: the
  two share the chain id (1337) and nothing else.
- **Not launch-ready**: no live vault, no independent providers, no keeper;
  a mainnet launch needs an audit of the vault and of the proof binding.
