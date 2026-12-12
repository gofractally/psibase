# The resource service's client plugin

`vserver`'s `/client/client-plugin.wasm`: the client side of the network's resource
service for a client that runs client plugins (`clpsi` today). See
`doc/src/specifications/app-architecture/client-plugins.md`, "Fuel".

| Method | For | What it does |
|---|---|---|
| `fuel() -> Fuel` | the app's own view, the landing page | the signed-in user's fuel: whether the network bills, the billing token, the balance, the capacity, the auto-fill threshold (percent; 0: off); and of the balance, the credit with the service and what waits in the fuel escrow (gofractally/psibase#2408) |
| `statement(count) -> Vec<Charge>` | the app's own view, the landing page | what each of the user's last transactions cost, newest first: the service's billing UI events, which this plugin is sent while it runs (it subscribes to its own service as the user) and writes into a table the host keeps for this device. Not a complete record: what happened while no client was listening is missing (an account that needs one has the service keep it, `set_billing_events(1)`) |
| `disk_cost(bytes) -> String` | any plugin or view | what taking `bytes` billed bytes of objective storage from the market costs now (the curve's price and the network's surge; `diskCost`): the amount with the billing token's decimals and its symbol (`0.0153 PSI`). A plugin can query only its own service, so this is how another one (the `ipfs` plugin, for one) shows a price. A row's billed bytes are what the node counts it as (`psibase::storage_cost`, the service's `rowCost`), and a transaction is charged once, for the net of the rows it adds and removes (gofractally/psibase#2437); bytes stored are taken from the account's reservation first, and freeing pays no tokens (gofractally/psibase#2445). Empty: the network does not bill |
| `overview() -> Overview` | anybody, signed in or not | what each resource costs now (CPU per ms, network per kB, disk per MB with the surge fee apart) and what the network's disk is allocated to: in use, reserved, the system's unpaid share, left. `billing` false: the network does not bill and the rest is empty |
| `bars(days) -> Vec<Bar>` | anybody | the bars every chart draws over a range of 7, 30, 90 or 365 days (84 of 2 hours, 90 of 8 hours, 90 of a day, 92 of 4 days: the service's `candles`, one query), oldest first, the last one still open: each price (disk per MB, CPU per ms, network per kB) as open, high, low and close, and the disk's allocation at the bar's end |
| `params() -> Vec<Param>` | anybody | the network's settings, each with its value in plain words. To read; nothing here changes one |
| `holding() -> Holding` | the app's own view, the landing page | the signed-in account's disk: reserved and in use, the average cost, and the reservation's value, which is what giving it back pays now, never its bytes at the market's price |
| `quote(bytes) -> Quote` | any plugin or view | reserving `bytes`: the curve's price, the network's surge, the account's own surge, the total; giving `bytes` back: what it pays and what the network keeps. For the signed-in account when its own view asks; for anybody else the market's price alone. An estimate, and `estimate` says so |
| `history(count, before) -> History`, `own_bars(days) -> Vec<OwnBar>` | the app's own view, the landing page | what each of the account's transactions did to its disk, newest first, one row a transaction ("Reserve", "+2.0 MB", "from the curve; curve ... + surge ..."), and its disk at each bar's end. Both from the billing records the network keeps ONLY for an account that asked (`holding().history_on`): empty for any other |
| `keep_history(on) -> String` | the app's own view | the service's `set_billing_events(1)` or `(0)`: has the network keep the account's history, or stop. A kept record costs `holding().history_price_text` |
| `reserve(bytes) -> String`, `give_back(bytes) -> String` | the app's own view | the service's `buy_disk` and `sell_disk`. A reservation is paid from the fuel; where the fuel does not cover the estimate (with a fiftieth more), the wallet's plugin adds a transfer of what is missing into the fuel in the same transaction, which the client shows the user before it is signed. Emits `disk_changed` to the views when applied. Answers the transaction's id |
| events to the views: `network(overview)`, `billed(live)` | | from the plugin's one subscription to its service as the user: the service's `Summary` UI event (once a block, to everybody) said as the overview, and its `Billed` UI event (201 bytes, to the payer) said as the account's disk and fuel after the transaction with the row for a history. A view that is open follows both with no query |
| `top_up(tx: u64) -> String` | the client's broker only, before a transaction is signed | if billing is on, auto-fill is on and the fuel is below `capacity * threshold / 100`: has the wallet's plugin add a transfer of what is missing (no more than the user has) into the user's fuel (`tokens.refuel`), and adds this service's `refresh_res`. Answers what was added in words; empty: nothing |

The rules are the legacy plugin's (`../plugin`: `auto_fill_gas_tank`,
`refill_to_capacity`). The billing configuration is read once in five
minutes and the user's resources at most once in ten seconds (and again
after a refill), so a transaction does not cost two queries.

It is a plain wasm module for `wasm32-unknown-unknown` (imports only
`psi.*`), and a cargo workspace of its own: `packages/system`'s workspace is
what CMake builds the system packages from.

```sh
cargo build --release --target wasm32-unknown-unknown     # here; or rust/clpsi/dev-build.sh
cargo test --target "$(rustc -vV | sed -n 's/host: //p')"   # native (packages/ builds for wasm by default): the refill rule, reading an amount
clpsi --dev vserver=<dir with client/client-plugin.wasm> call vserver fuel
```

Not built: buying fuel or changing the buffer from here (the web
app's pages do that); serving this file from the `VirtualServer` package.

## What the plugin part needs (gofractally/psibase#2408)

The issue asks that the billing service's client-side plugin keep each billing delta on
the device. What exists today, and what does not:

**This client plugin (the new host: `clpsi`, and the Supervisor's client-plugin host) can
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
