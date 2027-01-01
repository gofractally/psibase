# The resource service's client plugin

`vserver`'s `/client/client-plugin.wasm`: the client side of the network's resource
service for a client that runs client plugins (`psicl` today). See
`doc/src/specifications/app-architecture/client-plugins.md`, "Fuel".

| Method | For | What it does |
|---|---|---|
| `fuel() -> Fuel` | the app's own view, the landing page | the signed-in user's fuel: whether the network bills, the billing token, the balance, the level it is topped up to on this device (`capacity`: the user's own choice, or the account's initial amount), the auto-fill threshold (percent; 0: off), the initial amount itself and the least a level may be; and of the balance, the credit with the service and what waits in the fuel escrow (gofractally/psibase#2408) |
| `statement(count) -> Vec<Charge>` | the app's own view, the landing page | what each of the user's last transactions cost, newest first: the service's billing UI events, which this plugin is sent while it runs (it subscribes to its own service as the user) and writes into a table the host keeps for this device. Not a complete record: what happened while no client was listening is missing (an account that needs one has the service keep it, `set_billing_events(1)`) |
| `disk_cost(bytes) -> String` | any plugin or view | what taking `bytes` billed bytes of objective storage from the market costs now (the curve's price and the network's surge; `diskCost`): the amount with the billing token's decimals and its label (`0.0153 psi`). A plugin can query only its own service, so this is how another one (the `ipfs` plugin, for one) shows a price. A row's billed bytes are what the node counts it as (`psibase::storage_cost`, the service's `rowCost`), and a transaction is charged once, for the net of the rows it adds and removes (gofractally/psibase#2437); bytes stored are taken from the account's reservation first, and freeing pays no tokens (gofractally/psibase#2445). Empty: the network does not bill |
| `overview() -> Overview` | anybody, signed in or not | what each resource costs now (CPU per ms, network per kB, disk per MB with the surge fee apart) and what the network's disk is allocated to: in use, reserved, the system's unpaid share, left. `billing` false: the network does not bill and the rest is empty |
| `bars(days) -> Vec<Bar>` | anybody | the bars every chart draws over a range of 7, 30, 90 or 365 days (84 of 2 hours, 90 of 8 hours, 90 of a day, 92 of 4 days: the service's `candles`, one query), oldest first, the last one still open: each price (disk per MB, CPU per ms, network per kB) as open, high, low and close, and the disk's allocation at the bar's end |
| `params() -> Vec<Param>` | anybody | the network's settings, each with its value in plain words. To read; nothing here changes one |
| `holding() -> Holding` | the app's own view, the landing page | the signed-in account's disk: reserved and in use, the average cost, and the reservation's value, which is what giving it back pays now, never its bytes at the market's price |
| `quote(bytes) -> Quote` | any plugin or view | reserving `bytes`: the curve's price, the network's surge, the account's own surge, the total; giving `bytes` back: what it pays and what the network keeps. For the signed-in account when its own view asks; for anybody else the market's price alone. An estimate, and `estimate` says so |
| `history(count, before) -> History`, `own_bars(days) -> Vec<OwnBar>` | the app's own view, the landing page | what each of the account's transactions did to its disk, newest first, one row a transaction ("Reserve", "+2.0 MB", "from the curve; curve ... + surge ..."), and its disk at each bar's end. Both from the billing records the network keeps ONLY for an account that asked (`holding().history_on`): empty for any other |
| `keep_history(on) -> String` | the app's own view | the service's `set_billing_events(1)` or `(0)`: has the network keep the account's history, or stop. A kept record costs `holding().history_price_text` |
| `reserve(bytes) -> String`, `give_back(bytes) -> String` | the app's own view | the service's `buy_disk` and `sell_disk`. A reservation is paid from the fuel; where the fuel does not cover the estimate (with a fiftieth more), the wallet's plugin adds a transfer of what is missing into the fuel in the same transaction, which the client shows the user before it is signed. Emits `disk_changed` to the views when applied. Answers the transaction's id |
| events to the views: `network(overview)`, `billed(live)` | | from the plugin's one subscription to its service as the user: the service's `Summary` UI event (once a block, to everybody) said as the overview, and its `Billed` UI event (201 bytes, to the payer) said as the account's disk and fuel after the transaction with the row for a history. A view that is open follows both with no query |
| `live(query) -> Live` (contract 6) | the app's own view | A LIVE QUERY: `query` is a request prepared against the schema the plugin publishes (`schema.bin`, as text `schema.graphql`; the resolvers are `src/live.rs`). Fields: `user`, `fuel`, `autoFill`, `overview`, `bars(days)`, `params`, `holding`, `ownBars(days)`, `history(count, before)`, `seen`, `quote(bytes)`. Answered at once and again when the answer changes: the service's billing event (the fuel and the disk after it, with no read), its block event (the network's figures, with no read; not emitted yet: gofractally/psibase#2451), the plugin's own commands, `set_auto_fill`, and the wallet's word that the fuel escrow changed (a live query of the wallet's `heldBy`, kept open while somebody is signed in). Nothing is read because time passed. A read that failed fails its field in words and is made again when the query is opened anew. The Resources page reads everything it shows this way (`ui/src/queries`); the calls above stay for the terminal view, the landing page's card and the dock's fuel bar until it switches. |
| `auto_fill() -> Setting` | the app's own view | the auto-fill setting this device keeps for the account: on or off, the percent, the user's own top-up level (empty: the initial amount), when it was changed (0: nothing is kept, these are the defaults) |
| `set_auto_fill(on, threshold_percent, top_up, at)` | the app's own view | keeps that setting on this device. NO transaction: one row of a table the host keeps. Refused in words: a percent outside 1 to 100, a level of nothing or below the network's `newAccountFuel` |
| `top_up() -> String` | the client's broker only, before a transaction is signed | if billing is on, auto-fill is on ON THIS DEVICE and the fuel is below `level * threshold / 100` (the device's setting; see below): has the wallet's plugin add a transfer of what is missing (no more than the user has) into the user's fuel (`tokens.refuel`), and adds this service's `refresh_res`. Answers what was added in words; empty: nothing |

The billing configuration is read once in five
minutes and the user's resources at most once in ten seconds (and again
after a refill), so a transaction does not cost two queries.

It is a plain wasm module for `wasm32-unknown-unknown` (imports only
`psi.*`), and a cargo workspace of its own: `packages/system`'s workspace is
what CMake builds the system packages from.

```sh
cargo build --release --target wasm32-unknown-unknown     # here; or rust/psicl/dev-build.sh
cargo test --target "$(rustc -vV | sed -n 's/host: //p')"   # native (packages/ builds for wasm by default): the refill rule, reading an amount
psicl --dev vserver=<dir with client/client-plugin.wasm> call vserver fuel
```

## Auto-fill is the device's setting (2026-12-11)

Whether a transaction is topped up, below what, and up to what, is the user's
choice about what THEIR CLIENT does before it signs. It is kept on the device
and changed with no transaction.

**Where it is.** One row (`AutoFill`, key 0: `on`, `threshold_percent`,
`top_up`, `at`) of this plugin's persistent table, which the host keeps per
network, user and app: in the browser the Supervisor's IndexedDB
(`psibase-client-plugin-tables`), in `psicl` a file per user and service. One
copy: this plugin reads it in `top_up`, the page and the terminal view read
and write it through `auto_fill`/`set_auto_fill`, and the host reads the same
row from its own table when it bounds a fill before signing
(`Supervisor/ui/src/host/consent.ts`, `readAutoFill`). The page goes through
the shared settings helper (`openSettings`) with a store that is this row, a
seal that seals nothing and a cache that is the page's memory
(`ui/src/lib/auto-fill.ts`): the helper itself has no device-only store.

**With nothing kept:** on, below 20%, up to the INITIAL AMOUNT.

**The initial amount** is the fuel the account was created with: the oldest
movement into the account's fuel address (`vserver/<account>`, kind 31) in the
token service's stored history. An invite's fuel, the sign-up's buffer and the
boot's welcome all arrive as that transfer, so one read covers every way an
account is made, and accounts that exist already. It is free to read and the
same on every device. This plugin asks the wallet's plugin for it
(`tokens.first_fuel`, answered to `vserver` alone); the host reads it itself.
If the history is gone (a node that prunes events) there is no initial amount:
the page says so and asks for a level; nothing is filled until one is chosen.

**The bounds of a level:** more than nothing, and at least the network's
`newAccountFuel` (below it an account cannot act). There is no upper bound on
the chain; a fill takes only what the balance has.

**What "100%" of fuel means** (Home's bar, the page, the terminal): the fuel
over the level it is topped up to on this device (its own level, else the
initial amount).

Alternatives not taken:

- *Keep it on the chain (as before: `conf_buffer`, the `UserSettings` row).*
  Changing how you get fuel then costs fuel: an account that ran dry could not
  turn auto-fill on without first being filled by hand. And the chain never
  used the row: no action reads it, nothing is billed or enforced by it. It
  was a client preference stored where every change is a paid, signed write.
- *The account's settings file on the network (`files`, sealed in the vault).*
  It follows the user between devices, which is what one would want; but
  writing it is a transaction too (the same circle), and the host would have
  to open the vault and read a file before it could sign anything.
  The cost of the choice made: a new device starts from the defaults.
- *The page's `localStorage`.* The plugin signs in the Supervisor's origin and
  in `psicl`; neither can read a page's storage, so there would be two copies.
- *The initial amount as a row the resource service writes when an account is
  first given fuel.* Exact and independent of history, but it is a change to
  the billing service's state and code (a live migration), and gives nothing
  for accounts that exist. The token history is used instead; if nodes prune
  it, this is the fix.
- *The initial amount from Invite's gift row.* Covers invited accounts only,
  and has no index by account.

**On the chain, to be REMOVED (not read by this plugin, the page, the terminal
view or the host any more):** the service's `UserSettings` table
(`auto_fill_threshold_percent`, `buffer_capacity`), its action `conf_buffer`,
and the query fields `bufferCapacity`, `bufferCapacityUnits`,
`autoFillThresholdPercent` of `userResources`. Removing them changes the
service's schema and code, so it goes with the next service upgrade, not
with this change (the demo chain's billing service was not replaced). Still
reading or writing them until then, each to be converted or deleted with
them: the legacy plugin's `fill_gas_tank`/`resize_and_fill_gas_tank`
(`../plugin`, which the Config app's bootstrap and the deprecated Homepage
called; both have left the tree), and the
deprecated Homepage's page (Explorer's view of them has left). The legacy plugin's
`auto_fill_gas_tank` adds nothing now and stays only because the legacy
Transact plugin's `finish_tx` calls it: remove both together.

Not built: serving this file from the `VirtualServer` package.

## What the plugin part needs (gofractally/psibase#2408)

The issue asks that the billing service's client-side plugin keep each billing delta on
the device. What exists today, and what does not:

**This client plugin (the new host: `psicl`, and the Supervisor's client-plugin host) can
and does.** The host gives a plugin a subscription to its OWN service as the signed-in
user (`host::subscribe`), on which the node streams that service's UI events to the
accounts they are for, and tables the host keeps for the device (`table!(.., persistent,
..)`). So `listen` writes every billing event it is sent into `Charge`, and `statement()`
reads them back. Nothing of the node had to change. It is NOT verified end to end: no
chain was booted for this work (tester and unit tests only); the decoding of the event is
unit-tested here against the bytes the service's own test packs.

**What it cannot do, and what would be needed:**

1. *It hears only while it runs.* A billing event emitted while no client of the account
   is subscribed is gone (a UI event is stored nowhere). The issue's answer is the trial
   run: "the thread that runs a transaction's trial captures the UI events of that run and
   holds them with the transaction's success or failure", handed to the pusher with the
   outcome. That is the node's (another session owns it). On the client side it needs:
   `Applied` (rust/psibase_client_plugin/src/host.rs), which today is `{ id, block }`, to
   carry the UI event bodies of the applied transaction that are for the user, or the host
   to deliver them on the plugin's subscription. Either way this plugin's `billed()`
   reads them unchanged.
2. *It cannot tell which transaction an event is of.* The event has no transaction id (it
   is 97 bytes of figures), and `submit` answers only an id and a block. Two transactions
   of one account in one block are two events in order, not matched to ids. If a statement
   line must name its transaction, the event needs the id (32 bytes more on every event),
   or the trial run's hand-off (1) gives the pairing for free.
3. *Only this service's plugin is told.* The node sends a service's events to subscribers
   of that service: the wallet (a `tokens` page) is not sent `vserver`'s. So the wallet's
   fuel figure is read from this service when the wallet looks, and is not live
   (`Tokens/ui/src/hooks/use-fuel.ts`).

**The legacy plugin (`../plugin`, the browser's wasm component) cannot keep a statement at
all, and nothing was invented for it.** A legacy plugin has no way to see a UI event: no
host import subscribes to events (a page can, with `Supervisor.queryOwnService`, and hand
the bodies to a plugin function, which is what the wallet does for its own service; no
`vserver` page does). And it is not told the result of a transaction it added actions to:
`transact:plugin/admin.finish-tx` returns `result<_, error>`, there is no post-publish hook
(`Transact/plugin/admin/src/lib.rs`: "TODO (idea): on_hook_post_publish(trace)"), and the
trace it would pass carries no events (and a node need not keep traces,
gofractally/psibase#2311). What it would need: a post-publish hook that is given the UI
events of the applied transaction (from the trial run, as in 1), and a `vserver` page or
the Supervisor subscribing on its behalf for what other clients send.
