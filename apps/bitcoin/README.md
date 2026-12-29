# Bitcoin

One app, the account `btc`, with two holdings that are never shown as one
(gofractally/psibase#2335), and what this network knows of Bitcoin:

- **Wallet**: a person's own bitcoin. Its keys are the vault's
  (gofractally/psibase#2334): the page asks the vault for public keys and
  signatures and never holds a private key. It has no part on the chain.
- **Bridge**: bitcoin held in a 2-of-3 wallet, a token here, every deposit
  and payment proven through the Bitcoin relay.
- **Relay**: the Bitcoin block headers this network has, as they arrive,
  and which of them a proof may name. A person brings their own proof
  from the page, at a press: for the account's own deposits, and for a
  payment out, whose signed transaction the page also sends to Bitcoin.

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
    src/tables.rs       its rows; each says whether it is history (cleaned up) or is never removed
    src/tests.rs        tests on a simulated chain, with Bitcoin (regtest) made in them
    src/tests/history.rs  history as rows: what is kept, what is cleaned up, the three reads of it
  query/              btc+1                                                -> server/query.wasm
    src/graphql.rs      what the page shows, asked by the client plugin as the signed-in account;
                        one schema, served as pql only (`/pql`, `/pql-schema`)
    src/lib.rs, explorer.rs   REST reads (`/header`, `/outpoint`, `/addresses`) and the explorer's lookups, all read from the service's tables
  client-plugin/      the bridge half of the app, and the way to the wallet's keys  -> client/client-plugin.wasm.br
    api/                its interface, and the schema of its live queries (schema.bin, schema.graphql)
    src/live.rs         what it keeps of the bridge, how the service's events change it, and its answers
    tests/              the node and the wallet's plugin played: live.rs, schema.rs, page_queries.rs
  site/               the page (React, TypeScript; BDK in WebAssembly follows the wallet's coins)
    src/main.tsx          all a browser loads first: at the app's own address it hands the tab to Home
                          (common-lib `onlyInHome`) and loads nothing more; else it loads and starts start.tsx
    src/queries/          what the page shows of the bridge, as queries; prepared by the build into src/generated
    src/lib/live.ts       the page's open live queries; hooks/use-live-query.ts for a component
    src/fixtures/         the plugin's own answers (written by its tests), which the page's tests read
    src/lib/bitcoin/      addresses, coins, fees, transactions, the Esplora client; unit tests beside each
    src/lib/keys-vault.ts the only way to a key: the vault, through the client plugin (keys-plugin.ts)
    src/lib/bridge.ts     what the page makes of the bridge's answers; bridge-plugin.ts reaches the plugin
    src/lib/relay.ts      what the Relay screen makes of the relay's answer
    src/lib/proofs.ts     a person's own proof: the headers the relay lacks and a payment's place in its block,
                          from the wallet's Bitcoin server; hooks/use-own-proofs.tsx acts on it
    src/pages/about.tsx   the write-up the screens' "i" notes link to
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
`build.sh` asks for Node.js 22 and stops on any other.

The psibase crates come from this repository, not from crates.io:
`./build.sh` writes `.cargo/config.toml` (`tools/configure.mjs`), which
points each at the checkout. Run it once before any `cargo` command of your
own. Without that file cargo takes `psibase 0.29.0` from crates.io, which is
older than the tree (it knows nothing of long account names) and must not
be used.

## The page

The app is used in Home, never at its own address
(gofractally/psibase#2892): opened at `btc.<network>/<place>` as a tab of
its own, the page sends the tab to `home.<network>/@btc/<place>` and draws
nothing. `site/src/main.test.ts` plays that, and the walk's last step does
it in a browser.

Three screens for three things, and Settings:

```
 [ Wallet ]  [ Bridge ]  [ Relay ]  [ Settings ]      ( Regtest v )

 WALLET  bitcoin on Regtest, spent only by your keys  (i)
   Balance   0.0150 rBTC              [ Send ]  [ Receive ]
   Activity

 BRIDGE  a token on this network, backed by bitcoin three signers hold  (i)
   0.0050 btc  [token]  held for you
   Backed by bitcoin on Regtest, paid out by 2 of 3 signers.
   [ Move bitcoin in ]            [ Move bitcoin out ]
   In progress  (look at Bitcoin again)
     Deposit   0.0020   2 of 2 confirmations, bringing its proof…
     Withdraw  0.0010   batch 12, signed 2 of 3
   Relay: Bitcoin block 91,204, 4 minutes ago   Headers

 RELAY  the Bitcoin block headers this network has  (i)
   Bitcoin block  91,204   4 minutes ago on Regtest   ( Live )
   A proof may name               Blocks 90,000 to 91,203
   Confirmations a proof needs    2
   Headers kept                   1,205, from block 90,000
   Your part  (i)
     Send my proofs without asking          ( off )
       Off: each waits for your press.
     Bitcoin, as your server says           block 91,206
     The relay                              2 blocks behind
     [ Bring 2 headers ]
   Headers  the newest 100
     91,204   000000…a1b2c3d4e5   4 minutes ago    1 more block
     91,203   000000…0f9e8d7c6b   12 minutes ago   Proof may name it
```

It was first built as ONE page with the Wallet and Bridge parts under
each other (approved on 2026-12-13, "build it as shown"). On 2026-12-19
the owner asked why the Bridge tab looked the same as the Wallet's, how a
person tells bitcoin under their own keys from the bridge's token, and
where the relay's headers and a person's part in it were. Since then:

- **Two holdings, two screens, two units.** The Wallet screen shows a
  person's own bitcoin and nothing of the bridge's. The Bridge screen
  shows the token: its figure is written `btc` (the wallet's is `BTC`,
  `tBTC`, `sBTC`, `rBTC`), marked "token", with the Bitcoin network whose
  coins back it and who pays it out. Each heading has an **i**: a few
  lines on what the thing is, and a link to the write-up.
- **The write-up** (`/about`, "What you hold here"): the two holdings side
  by side (what it is, who can move it, where it is written, how it is
  lost), then the wallet, the bridge, the relay and proofs. The screens say
  figures; the write-up says what the figures are.
- **The Relay screen** (`/relay`): the relay's newest block, the blocks a
  proof may name, how many headers it keeps, and the newest 100 headers,
  each with whether a proof may name it yet. It is ONE live query's answer
  (`src/queries/relay.graphql`): the relay's own app says each block as the
  relay takes it, this app's plugin hands it on, and the screen reads
  nothing. The relay keeps every header from its trusted block on; the
  screen lists the newest 100 and says so.
- **Nothing is sent with nobody pressing, unless the person switched that
  on.** A proof is a transaction signed as the person, on their fuel.
  The network's rule for a transaction nobody pressed for is "off by
  default, the person is asked, and told each time"
  (`packages/user/Supervisor/BACKGROUND-SEND.md`), and the host cannot
  hold a page to it: a call a page makes of its own plugin is signed as
  the person's own, press or no press. So the page holds itself to it.
  By default it only LOOKS (it reads the wallet's Bitcoin server) and the
  line says what waits: "waiting for you to prove it (uses your fuel)"
  with "Prove it now"; for a payment out "waiting for you to send it to
  Bitcoin" with "Send it now", then "confirmed on Bitcoin, waiting for
  you to prove it (uses your fuel)". "Send my proofs without asking"
  ("Your part" on the Relay screen; OFF unless switched on, kept in the
  browser's storage) has the page send each as soon as it can be made,
  for as long as it is open; the words under the switch say so. NOT YET
  THE HOST'S SWITCH: with the proper shape the plugin would send of its
  own accord under the person's "Background transactions" switch, which
  the host asks for and tells of; see "What does not fit the shape yet".
  One place sends (`lib/proofs.ts`: `tryDeposit`, `tryPayout`, which take
  `send`), and its tests have a person who never chose send nothing.
- **Each person brings their own proof.** When a deposit of the account's
  is deep enough on Bitcoin, the page reads from the wallet's own Bitcoin
  server the headers the relay lacks and the payment's place in its
  block, and at the person's press the plugin sends them as ONE
  transaction signed as the account (`prove_deposit`: the bridge's
  `relayHeaders`, then `deposit`). Nobody's relayer or publisher is
  waited for. Nothing the server says is believed: the relay
  checks each header's proof of work and the bridge the payment's place in
  its block, so a server that lies can only make the transaction fail.
  The deposit's line says how far its proof is, and has "Prove it now",
  "Bring headers" or "Try again" where the page is not sending it by
  itself. Nothing runs on a clock: a proof is looked at when the wallet
  found the payment deep enough or the relay said another block, once
  for each such state. "Bring N
  headers" brings the relay the blocks it lacks, for whoever wants it
  current (`bring_headers`). Not on Signet, where a header needs its
  block's signature.
- **A payment out, once signed, is the person's own too.** With two of
  the three signatures a batch's Bitcoin transaction is whole and public
  on this network. The bridge says the transaction's id with each count
  of signatures (`Signed`, to the accounts the batch pays); the page then
  reads the whole transaction (its `payout` query: one read, at that
  word). At a press it is SENT TO BITCOIN through the wallet's own server
  where Bitcoin does not have it, and when Bitcoin has confirmed it, at
  another press, the headers the relay lacks and the payment's proof are
  brought as ONE transaction (`prove_payout`: `relayHeaders`, then
  `complete`), which settles every withdrawal of the batch. (Switched
  on, the page does both without asking.) The withdrawal's line says
  each step ("Sent to Bitcoin, waiting for a block") and has "Send it
  now", "Look again", "Prove it now" or "Try again" where the page is not
  sending by itself; "Look again" only looks. It is looked
  for again when the wallet saw another Bitcoin block, the relay said
  one, or the bridge said the payment was signed: no clock. The page
  works on the account's oldest signed batch first.
- **A payment out is started by the person whose it is, and nobody
  gathers anything.** (The owner's ruling on the proposal of pull
  request 2706: accepted, with a press or Home's "Background
  transactions" switch, and no timer in the page.) A withdrawal that
  waits for its batch says THE TIME FROM WHICH ITS BATCH IS NOT REFUSED
  AS TOO EARLY (`Request.due`, kept on the request's row: where a batch
  takes one request, the time it was asked for; otherwise
  `batch_seconds` after that). A batch is made of the OLDEST requests,
  which need not hold the one whose owner started it: so a batch made
  without a request whose time has passed NAMES IT A NEW TIME (that
  moment, and a second later for each further one, up to 32 a batch),
  and its owner's app starts again then. The same where a start makes
  no batch and sets the oldest request aside (the bridge's free coins
  cannot pay it: "waiting until the bridge can pay it"): those behind
  it are named new times. A REQUEST SET ASIDE IS TOLD NO TIME, and
  nothing is started for it, UNTIL A COIN THAT CAN PAY IT IS THE
  BRIDGE'S AGAIN: when a deposit is proven, or a payment is and its
  change is free, the bridge puts back in the queue each request set
  aside that the free coins can pay and names it that moment (a second
  apart; `deposit` and `complete` do this, for up to 32 of them; a
  deposit does not while 16 batches are open, when every start is
  refused: the proof that frees a place does). And
  when a payment is proven while 16 batches were open (the most:
  every start was refused meanwhile), whoever waits past their time is
  named a new one. The plugin asks its client
  for ONE wake at that time, three seconds late (`host::wake_at`; the
  page sets no timer and reads no clock for it, and nothing is read
  when it comes). From then the line says "waiting for you to start it
  (uses your fuel)" with "Start it now", and the press sends
  `make_batch`. WHERE THE PERSON ALLOWED THIS APP "BACKGROUND
  TRANSACTIONS" ("Allow" under "Your part" on the Relay screen has Home
  ask them, once; the setting is Home's, for the account on that
  device), THE PLUGIN starts the batch at that time of its own accord
  (`submit_under`, told to the person as "Start the Bitcoin payment
  that pays your withdrawal"), while the app is open in Home, once for
  each such time (for as long as the app stays open: opened again, or
  signed in again, it starts once more for a time that has passed and
  still stands). Home tells the person of each one. The press is
  offered only when the plugin's own start is over, so the two are
  never sent side by side; what Home or the bridge refused is said on
  the line ("it was not started for you: ...") until a start is applied
  or the person presses. "Send my proofs without asking" starts no
  batch: no page sends `make_batch` without a press.
  `makeBatch` fixes the payment and asks its
  signers in that same transaction: up to 16 signatures, coin by coin,
  the three signers of each in turn (a payment that spends up to 5 coins
  is asked for whole). Each provider's daemon signs once its request is
  final, publishes the signature at the signing app and tells the bridge
  in that same transaction (`sigPublished`); the bridge then asks for up
  to 4 more, and when a signer has published one for every input it
  checks them and keeps them, and with two signers the payment is
  whole. The line says "waiting for the next batch, from 14:05" (and
  ", started for you then" where the app will), then "waiting for you
  to start it (uses your fuel)" with "Start it now", then "batch 12,
  signed 0 of 3", and from "signed 2 of 3" the page's own part above.
  WHAT IS STILL SOMEBODY ELSE'S, and must be: the signing. Two of the
  three providers' daemons have to be running.

What else was chosen (each is small to change):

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
  the relay's. Where the wallet is looking at another, the Bridge screen
  still shows what is held and says so, with one button that switches the
  wallet; the two Move buttons, and bringing headers and proofs, are
  offered only on the bridge's network.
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
  each step: asked for, in a batch, paid, cancelled) and `Signed` (its
  batch's Bitcoin transaction, by id, and how many of the three have
  signed it; said when the batch is made, too). An event is folded into
  what is kept with no read. (The one thing an event is too small for is
  a batch's whole signed transaction: a view that selects `payout` has it
  read once, and again when `Signed` says two have signed or the fee was
  raised.) Two things on the page are ANOTHER APP'S TO SAY,
  and the plugin watches that app's plugin for each (a live query of its
  own, kept open; it follows no events but its own service's): what the
  bridge HOLDS for the account is the wallet's (`tokens`, `heldBy`), and
  the relay's newest block and the confirmations needed are the relay's
  (`btcrelay`, `relay`). Their word is the figure shown.

  WHAT THE PAGE DOES is one of six intents: `deposit_address`,
  `withdraw`, `cancel`, and the three that bring a proof (`prove_deposit`,
  `prove_payout`, `bring_headers`; above). The plugin sends the service's
  own actions (`newAddress`, `withdraw`, `cancel`, `relayHeaders`,
  `deposit`, `complete`) and the host signs; what changed comes back as
  the service's events, here and on every other device of the account.
  The page fetches nothing of the chain and builds no transaction.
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
- **A Bitcoin server each person chooses** (the wallet's own, in
  Settings), from which the page brings the headers and the proofs of the
  account's own deposits and payments out, and to which it sends a signed
  payment out. A payment out needs nobody else but the signers: the page
  has the batch made, and the bridge asks them and hears of each
  signature itself.

## Custody and signing

The bridge asks the signing app for three keys it owns, one from each
provider, and is set up on a policy that names exactly those keys for the
Bitcoin network the relay follows. Deposit address `i` is
`wsh(sortedmulti(2, A/0/i, B/0/i, C/0/i))`; change uses branch 1 and the
batch's number. An address is bound to the account that asked for it, for
good; whoever proves a deposit never chooses who is credited.

The bridge determines the whole unsigned transaction: inputs by
(confirmation height, txid, output), payments by request number, version,
lock time, sequences, fee rate and change. `makeBatch` computes each
input's BIP143 digest and asks for it under each provider's key; the
daemons sign finalized digests only; the bridge checks a signer's
signatures against the transaction and, with two signers, assembles it. A
fee replacement (`bump`) keeps every input and payment and reduces change,
and asks the signers again.

### The signers are asked and heard by the bridge itself

The owner accepted this (the proposal of pull request 2706). Before it,
three open actions had to be sent by somebody for every payment out (`makeBatch`,
`requestSigs` for each signer, `gather` for each signer), and `gather`
failed until the signer had signed every input: whoever sent it could
only ask again and again. Now:

- **`makeBatch` and `bump` ask the signers** in their own transaction: up
  to 16 signatures (`ASK_AT_ONCE`), INPUT BY INPUT, the three signers of
  each in turn (a payment that spends 5 coins needs 15 and is asked for
  whole). Of any four requests in a row at most two are one signer's, so
  ANY TWO SIGNERS FINISH A PAYMENT WITHOUT THE THIRD, however many coins
  it spends. `requestSigs(batch, rev, signer, max)` is still there, for
  whoever wants the rest of a larger payment asked for at once; it asks
  for nothing twice.
- **A provider's daemon tells the bridge of each signature.** The signing
  app is as it was and calls nobody. A provider whose configuration names
  the bridge (`"tell": ["btc"]`) sends `signhash.publishSig(request,
  signature)` and the bridge's `sigPublished(request)` as ONE
  transaction; where that is refused it sends the publication alone
  (`../signing/README.md`, "An owner that is told", which also says why
  the signing app itself does not make the call).
- **`sigPublished(request)` is anybody's**, as `requestSigs` and `gather`
  are. The bridge takes nothing on the sender's word: it finds the
  request among those it asked for, reads the signature from the signing
  app, and whoever sent the action pays for what the bridge does. Told
  of one signature twice, it changes nothing the second time.
- **`sigPublished` aborts on nothing the bridge keeps**, so that a
  daemon's transaction of two is taken. What it cannot use it leaves: the
  bridge or its relay is stopped (neither runs again, and a stopped
  bridge makes no payment whole), the batch is settled or its fee was
  raised, the batch's rows were cleaned up, the signer has not signed
  every input yet. It asks for up to 4 more signatures of the batch that
  are not asked for yet (`ASK_WHEN_TOLD`: how a payment of more than 5
  coins gets the rest asked for, a few at each telling), and when the
  signer has one for every input it checks them and keeps them as
  `gather` does: the same signatures verified against the same
  transaction, final, one signer once. TWO THINGS `gather` REFUSES FOR
  ARE NOT ASKED THERE. A relay that is only STALE (no Bitcoin header
  for six hours) holds nothing back: the payment was fixed while the
  relay was live, and nobody would come back for the signatures. And
  the bridge's books are not gone through (`audit`, which every other
  action runs and aborts on): the payment was fixed and its signatures
  asked for under that check, what is kept moves no coin and no token
  (the signatures are public at the signing app whatever the bridge
  keeps), and `complete`, which settles the books, runs it.
  (`service/src/tests/signers.rs`.)
- **`gather(batch, rev, signer)` is the rescue by hand.** A signature
  can be published with the bridge not told: a provider set up without
  `tell`, or a telling the chain refused both with the publication and
  alone after it. Then anybody's `gather`, or `sigPublished` of any
  request of that signer's for the batch, has the bridge take that
  signer's signatures. Nothing in the tree sends either by itself.
- **What a provider pays for:** its transaction carries the bridge's part
  each time it tells: the request found among those the bridge asked
  for, the payment's plan read and checked, up to 4 further requests
  asked for, and one request read at the signing app (the signer's last
  input's: while that is not published nothing more is read). At a
  signer's last signature: every one of its signatures read there (one
  for each coin the payment spends), their check and, with two signers,
  the assembly. It pays that for the owners its operator listed and for
  nobody else. NOT MEASURED: what a signer's last telling costs for a
  payment of 64 coins against the chain's limit for one transaction.
  Where the chain refuses it, the daemon publishes alone and tells
  alone, which is refused the same, and the payment waits for a
  `gather`; that does the same work in one transaction and has not
  been measured at 64 coins either.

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

## History, and how it is cleaned up

The bridge stores no event. What happened is a row in its own state, and
the query service's reads (`/explorer/deposit`, `/explorer/deposits`,
`/explorer/retired`, and the rest) answer from those rows.

**History** is three kinds of row, each with the time of the block that
finished it and an index by that time:

- a credited deposit's receipt (`DepositTable`, `credited_at`);
- a FINISHED request (`RequestTable`, `finished`): paid, or cancelled. A
  cancelled request stays a row, with status 3 and the state it was
  cancelled from (`cancelled_from`);
- a SETTLED batch (`BatchTable`, `settled`), with its revisions,
  signatures and signing links.

**Who pays for a cancelled request's row: the account that asked.** Where
billing is on, what `withdraw` writes (the request's row with its index
entries, and what the token service writes for the transfer that locks the
funds) is billed to the account that sends it, from its reserved disk or
at the market's price, and `cancel` gives none of it back: the row is
rewritten in place and stays 548 days, and the cancel is billed a little
more itself (the transfer back). Where billing is off, nobody pays for any
row of any service, this one included.

**What the bridge owes an account is read by key**, and is never behind
what the account finished. `RequestTable` has an index by owner, then the
time the request finished, then its number (`by_owner_open`). That time is
0 while a request is OPEN (status 0 queued, 1 in a batch, 4 set aside for
its fee allowance, 5 waiting for the reserve) and is written where it
becomes FINISHED (2 paid, in `complete`; 3 cancelled, in `cancel`) and
nowhere else, so an account's open requests are one range of the index
and its finished ones the rest. Two reads of the query service are each
one of those ranges, read from its end, a page and one row more (which
says whether there is a next page), and neither looks at a row it does not
answer:

- `mine(owner, after)` reads THE OPEN RANGE: the account's open requests,
  newest first, 50 a page. With no `after`, the newest 50. Where the
  account has more, the answer's `withdrawalsNext` is the number of the
  last one answered; asked again with that number as `after`, the page is
  the open requests below it. So every open request can be reached,
  however many there are, and none is answered twice or missed. It looks
  at no finished request and answers none: a paid or cancelled request
  leaves the list the page shows as in progress.
- `/explorer/retired?owner=<account>` reads THE FINISHED RANGE: the
  account's finished requests, paid as well as cancelled, the one that
  finished last first (of one second, the newest number first). Each row
  is the request's row with three members said for a reader: `reason`
  (`paid` or `cancelled`), `retired` (when: the row's `finished`) and
  `status` as the state it finished from (a cancelled one's
  `cancelled_from`; a paid one's 1, in a batch). `next` is the cursor of
  the next page, `<finished>-<number>` of the last row answered, to be
  given as `cursor`. No open request is in it.

`/explorer/retired` WITH NO OWNER is the same list of everybody's: every
finished request, paid as well as cancelled, in the same order, with the
same rows and the same cursor. It is the finished range of the index the
clean-up goes by (`by_finished`: the time finished, then the number), read
from its end; everybody's open requests are at time 0, below it.

A history row is kept 548 days (`HISTORY_SECONDS`, the figure of the
token ledger's transfer log) and then goes, passively, as that log does:

- each new record removes up to 2 expired records OF ITS KIND, oldest
  first, in the action that makes it: a credited deposit two receipts, a
  cancelled or paid request two requests, a settled batch the rows of up
  to two batches and at most 32 rows (`PRUNE_BATCH_ROWS`: its signing
  links, signatures and revisions first, the batch's own row last, so a
  large batch goes over several steps and is never half-listed without
  its own row);
- `clean(n)`, for anyone, removes up to 64 more rows of any kind
  (deposits, then requests, then batches' rows) and answers how many. It
  moves no funds, emits nothing and is never refused; with nothing
  expired it answers 0.

So the most rows one action removes is 96 (`complete` of a batch of 32
payments: two requests for each, and 32 rows of settled batches), and no
loop walks a table. A row that was cleaned up is simply not there: a read
answers `null` for it or does not list it.

**A settled batch that is being cleaned up is answered as that.** A batch
is several rows and goes over several steps, and nothing records that its
clean-up began: from the second it expires (548 days after it was
settled) any action may remove its signing links, its signatures and its
revisions, and what is left of them says nothing true of how it was
signed. So from that second, whether or not a row of it has gone, the
reads answer it as its own row and a mark, `{"batch": <its row>,
"cleaning": true}`, with no transaction, revision, signer or input:
`/explorer/batch?id=` in place of the detail, `/explorer/batches` as its
row of the list, and `/explorer/withdrawals` as the `batch` of a request
it paid. It stays listed until its own row goes, the last; from then on
`/explorer/batch?id=` answers "Unknown batch" and a request it paid has
`batch: null`. A batch that is not expired is answered whole, without the
mark.

**Never cleaned up**, whatever their age:

- an OPEN request (queued, set aside for its fee allowance, waiting for
  the reserve, or in a batch) and an OUTSTANDING batch with its rows: they
  are obligations, not history;
- the `UtxoTable` row of a credited output. THIS IS THE GUARD against a
  second credit of the same Bitcoin output: a deposit whose receipt has
  gone is still refused ("Bitcoin output already processed");
- the `TxTable` row of a transaction the bridge made (how a payment's
  proof finds its batch, and how the bridge's own change is told from a
  deposit);
- addresses and their scripts, the custody keys, the configuration, the
  deposit fees held and the reporting window.

A credited deposit therefore costs a receipt for 548 days and a guard row
for good.

There is NO UPGRADE IN PLACE: the shape of `RequestTable` and `BatchTable`
changed (`RequestTable` has two members and two indexes more, by the time
finished and by owner and that time), `DepositTable` has another index and
one member less (`legacy`, which was written false and read by nothing),
and there is no migration action. A chain takes this service by a fresh
boot.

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
- (Later: `sigPublished`, "Custody and signing" above.)
- Two read actions added: `getState` (the bridge's state) and
  `findRevision(batch, rev)` (a batch's plan and, once signed, its
  complete transaction): what whoever broadcasts and proves a batch needs,
  without a session at the query service.
- New: tests on a simulated chain (there were none).

## What does not fit the shape yet, and why "needs work"

- **"Send my proofs without asking" is the app's own switch**, kept in
  the browser's storage, and what the page sends under it is signed as
  the person's own: the host asks nothing and tells nothing, and a refill
  may be bought with it. It should be the host's "Background
  transactions" switch, with the plugin sending of its own accord
  (gofractally/psibase#2772). That the host cannot tell a page's call
  with no press from a press is the platform's (gofractally/psibase#2771).
- **A step on the vault's own page** (the recovery phrase, bringing a
  wallet in, unlocking) takes the tab to the app's own address and back
  (`site/src/slots.tsx`, gofractally/psibase#2514).
- **An answer never says it is pending** (`pending` is always false): a
  withdrawal asked for appears when its transaction is in a block.
- **The plugin still sends the query service text** (`host::read`), which
  its host compiles against the schema `btc+1` publishes (`/pql-schema`;
  the service parses no text and links no async-graphql).
- **The explorer's reads still answer text members for bytes** (a
  transaction's id, a script, a block's hash are hex `String`s in the
  rows, as they were), and nothing of the page reads the history rows:
  the page shows no list of past deposits or cancelled withdrawals from
  the bridge.
- **The plugin's lists are the newest 50 rows, not connections** (an
  account's 50 newest addresses, and its 50 newest open withdrawals), and
  it has no terminal view and no card. The query service's `mine` goes on
  by a cursor to the older open withdrawals; THE PLUGIN DOES NOT ASK FOR
  THE NEXT PAGE YET, so an account with more than 50 open withdrawals is
  shown the newest 50 by the page, and has no Cancel there for the older
  ones (the `cancel` action takes any of its requests by number). Its
  deposit addresses beyond the newest 50 are answered by
  `/explorer/addresses?owner=`, not by `mine`. A cursor in the plugin's
  schema and a "show older" control on the page for both lists is
  gofractally/psibase#3042.
- **Three reads of the query service are bounded but heavy**
  (`/explorer/withdrawals`, `/explorer/batch` and `/explorer/batches` call
  the signing service once for each signing link they pass):
  gofractally/psibase#3043. A fourth, `/snapshot`, was removed: at a state
  the bridge's own actions reach it could not answer at all (the same
  issue), and nothing read it.
- **Moving out takes only from what the bridge holds for the account.**
  Putting more in from the account's own token balance is the wallet's
  (`tokens`) transfer and its question; the plugin does not ask it yet.
- **Taking what is held into the account's own balance is done in the
  wallet's app, and this page only says so** (the Bridge's "i" and the
  write-up). A new account has not accepted the token: the wallet's
  `withdraw` is refused ("the account has not accepted this token") until
  its `accept_token`. Seen on a dev chain. The page has no link to the
  wallet's page for the holding (`/withdraw?custodian=btc&kind=16&token=`)
  and does not say whether the token is accepted.
- **The page fetches Bitcoin's servers itself**; the per-app list of
  outside hosts a person sets (gofractally/psibase#2456) is not used.
- **The explorer's reads answer everybody** the addresses, deposits and
  requests of any account (`/explorer/addresses?owner=` and the like), as
  they did; the page does not use them. The pql door answers an account
  its own rows only.
- **The relay's `protect` is called by this account by name.**
- **Whoever starts a batch pays for one that also pays others, and
  nobody is paid for it.** The batch is started at the person's press,
  or by the app's plugin where they allowed it background transactions;
  the bridge asks its signers and is told of each signature by the
  provider's daemon that published it ("Custody and signing"). If nobody
  whose withdrawal waits presses, or has the app open with that allowed,
  when a batch is due, it waits until somebody does (or anyone sends
  `makeBatch`). Where the bridge or its relay was stopped at that time,
  nothing is started by itself when it runs again (every open app would
  send at once): the press is offered.
- **A start the chain refuses is not sent again for that time.** The
  refusal is said on the line and the press is offered. So with the
  switch on a withdrawal still waits for a press where the bridge or
  its relay was stopped, or the relay stale, when its time came; where
  the account had no fuel; and, where a batch takes more than one
  request, on a device whose clock is more than three seconds ahead of
  the chain's ("Withdrawal batch is not due": the plugin's wake is by
  the device's clock, three seconds late). THE APP ACTS ON AN ACCOUNT'S
  EARLIEST NAMED TIME ONLY: while the request of a refused start waits
  with its time unchanged, the later time of the same account's other
  withdrawal starts nothing either.
- **A request set aside has nothing to press.** It rejoins when somebody
  proves a deposit or a payment whose coin can pay it, or when anyone's
  `makeBatch` finds that the free coins can; its owner's app sends
  neither for it. (An owner proving a confirmed payment herself is not
  built.)
- **Where one place is freed among 16 open batches, up to 32 who wait
  are named a time and one batch is made.** Where a batch takes one
  request, the starts of the others are refused ("Open batch limit")
  and the press is offered; they are named again when the next payment
  is proven.
- **Two requests can be named the same second**: one put back by a
  deposit in the second in which a start named another. Both apps send
  in that block; one start makes the batch of the oldest, and the
  other's makes the next one or is refused.
- **Where the bridge's coins cannot pay all who wait, a start can pay
  nothing.** An app starts the batch at its withdrawal's time without
  knowing the bridge's coins: where they cannot pay it, the start sets
  it aside and makes no batch, and the account paid for a transaction
  that paid nothing. It is put back with a new time when a coin that
  can pay it is free, and if another request takes that coin first the
  same happens once more: at most one such transaction for each
  deposit or payment proven meanwhile.
- **Of the requests set aside, the 32 oldest are looked at** when a coin
  is free again (and when a batch is made, as before): whoever proves
  the deposit or the payment pays for the look, so it is bounded. One
  behind 32 that the coins cannot pay is looked at when one of those
  has rejoined, been paid or been cancelled and a coin is free again.
  The same number are named new times at once: who waits behind 32
  others past their time is named theirs when the queue moves again.
- **A full queue is given no earlier time where a batch takes more than
  one request.** `makeBatch` takes a full queue at once, but whether it
  is full changes with what others ask for and cancel, with nobody
  told: such a batch is started by a press, by anyone's `makeBatch`, or
  when its oldest request's own time has come.
- **A provider set up without `tell` is not noticed by the bridge.** Its
  signatures are published and the bridge is not told of them: with two
  other providers that tell, nothing is missed; otherwise the payment
  waits for somebody's `gather`.
- **A fee that was raised is not sent by the page.** `bump` is still
  somebody's to send by hand; the page then sends and proves the new
  transaction as it does the first.
- **An upgrade of the plugin does not reach a browser that has the
  network open.** The host of client plugins is one SharedWorker for a
  person, shared by every tab of the network, and it starts an app's
  plugin ONCE and keeps it while any of those tabs is open
  (`packages/user/Supervisor/ui/src/host`). After this app is deployed
  again with another schema, a page opened anew is the new page and the
  plugin that answers it is the old one: a query that selects a new field
  is refused, and the Bridge screen says "The bridge could not be read".
  Reloading the page does not help; closing every tab of the network
  does, and that is what the page says now. Seen on the dev chain on
  2026-12-19, after two deploys in an hour. The host's to mend
  (gofractally/psibase#2705: the chain already says a site's change as a
  UI event, and the host is to follow it); nothing an app can do.
- **The Move-in screen does not say the proof's share.** Who proves a
  deposit is paid the proof's share of the deposit fee; a person whose
  page proves their own deposit is charged less than the fee the screen
  names. The share is not among the bridge's figures the page is told.
- **What an account took into its own balance is not shown.** The Bridge
  screen shows what the bridge holds for the account; the same token in
  the account's own balance is the wallet app's (`tokens`) to show.
- **Not launch-ready**: three providers on one machine are not three
  custodians; no key rotation; no audit.
