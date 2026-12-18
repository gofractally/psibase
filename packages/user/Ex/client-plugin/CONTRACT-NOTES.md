# The exchange's client plugin: contract notes

Where `mocks/trade/build` (plugin.schema, live.md, service.schema, actions.md,
tokens-contract.md) was ambiguous, or this tree's platform cannot do what
plugin.schema assumes, the simplest thing was chosen. Each choice is here.
Contract as of actions.md list (16), parts (i) and (ii) (history) and (iii)
(the tape is the index's ring); list (15) LIMIT (ii) (the permission in
advance).

## 1. What differs from plugin.schema, and why

| # | Point | What was built |
|---|---|---|
| 1 | `followed` on every live item | This tree's `psibase_client_plugin::live::Live` is `{ block, pending, answer }`: it has no `followed`. The schema's `stamp { block live }` carries it: `live` is true only while every part the query reads is followed by events. It maps 1:1 onto `followed` when the library has it (then `stamp.live` stays, and the item says the same). |
| 2 | Names | The published schema (`api/schema.graphql`, `api/schema.bin`) is camelCase, as psio writes it; enums are their words as `String` (`BUY`, `SELL`, `STANDARD`, `POST_ONLY`, `SPOT`, `NONE`/`ARMED`/`ASK`/`DUE`, …); an order's input in `quote(...)` is flat arguments (`limitQuote`, `limitBase`). The page gets plugin.schema's snake_case names and bigint amounts from `ui/src/plugin-live.ts` (`shape`). |
| 3 | Printed prices (lists 13, 14) | `Market.last`, `prevClose`, a candle's `open/high/low/close` and `Trade.px` are `Px { m x text }`. `text` is the decimal price in quote units per base unit, made in ONE function (`preview::px_text`): ROUNDED to 9 significant digits, never cut. A view rounds that text to the places it shows (`cli-view` `places`; the page gets the exact fraction `m * 2^x` as its `Ratio` of bigints and rounds when drawing). |
| 4 | Extra queries | `depth(market)`, `poolCurve(market, points)`, `parsePrice(market, side, text)`: derived fields the views need, worked out from the picture. |
| 5 | Extra intents | `refresh()`: the Refresh button of a view that is not live (the person's own action; it reads the parts that are not followed, once). `tick()`: see 3 below. |
| 6 | `book(first)` | Clamped to 100 a side at load (paged from the index); events remove and add levels; when levels held run under `maxLevels` and the load said there were more, ONE deeper page is read. |
| 7 | `markets` | The first page (100, by id) is the list's subscription; further pages are read when a view asks (`after`). The handover read (live.md 2.4) is of the first page only. A market created later arrives whole by event 0 where the pages held reach the end of the list. |
| 8 | `balances(tokens: null)` | "The tokens of the open markets and any held": there is no query of "any held" for an account, so it is the tokens of the markets held (at most 100, named in the person's subscription). A token named explicitly and not held is read once (`spot`). |
| 9 | `PoolEntry.whole` | Derived (the amounts given were taken whole: nothing returned). |
| 10 | Shared bucket | Not built (the task says so). Expirations and stops are in the device bucket only; `Order.expires` is null for an order whose record another device made. |
| 11 | `withdraw` when `ex` is frozen | The "transfer alone" path is not built: a withdrawal is the wallet's transfer plus `ex.report`, in one transaction. |
| 12 | `Entry` (list 16) | One line an ACTION, with `avg` and `legs` as the list says; what was read where the list is short is in 4. |

## 2. How each part is kept live

One read per subscription (the load), then only the service's events, folded
in the contract's order (live.md 1). The node is read again only: once per
part for the handover (live.md 2.4: `tradesAfter` for the open market,
`markets` for the list rows' `last/prevClose/day`), both when the first block
AFTER the load is heard; a page a view navigates to (older trades, candles,
pool points, history, a deeper book page); and, for a part whose
subscription ended, on the person's Refresh, their own applied action or a
view opening a query (next point).

- **NO TIMER ASKS AGAIN (the owner's rule, 2026-12-18).** A subscription
  that ends, for whatever reason (`no-place`, `reset`, `lost`, `too-slow`,
  `refused`, an end without a reason), leaves its part as it is, NOT
  followed: `stamp.live` is false and the views say "Not live" with
  Refresh; a part that ended before it said anything fails in the words it
  ended with. NOTHING leaves the plugin for it: no pause, no retry, no
  second subscription (`lib.rs::follow` ends; the 2 s `host::sleep` retry
  that was here is gone, and it had repeated every 2 s for as long as the
  node refused, not once as this file said). It is subscribed to again,
  once a part, ONLY by `lib.rs::again`: the person's press (`refresh`),
  their next applied action, or a view opening a query. On the press and
  the action each part not followed is also read once (`read_again`, live.md
  R-F): a host may hold the new subscription until the node has a place.
  THIS DEPARTS from live.md 2.2 ("the plugin subscribes again" after a gap
  or a reset) and from the platform runtime's own words
  (`rust/psibase_client_plugin/src/host.rs`, `Update`: "subscribes again AT
  ONCE ... the host holds the subscription"): after a fork or a dropped
  socket the views are not live until the person does something. To
  subscribe again at once after a subscription that HAD been followed, one
  line in `follow` does it (`if heard { start(&part); }` after `freed`);
  the test `after_a_subscription_ended_nothing_is_asked_until_the_person_presses`
  is the one that then changes.

- The channel carries no block time on this tree (`host::subscribe` gives
  `{ block, answer, events }`). So: `poolChanged` and `traded` carry `time`
  (list 11), and a pool point or candle is filed under the event's own time.
  The device's clock is used for nothing but the client-side expiry and stop.
- The turn of the day (`prevClose`, `day`) is worked out from the chain time
  of the events heard, and when a view is answered (the newest chain time
  heard). A list row can therefore stay on yesterday's `day` until the first
  event after midnight reaches this plugin; nothing is re-read for it.
- `orderChanged` with `open = false` means the order is gone; the model and
  the service send its last `s` with it (the text of live.md says `s = 0`).
- A maker's `remaining` and `claimable` come from `levelChanged` of its
  generation (live.md 3), also for a market that is not open. A swept
  generation (R 0, S 0, open false) removes that generation only: the event
  of an old generation never touches the level's new one (list 13).
- A subscription that the host holds (the node has no place) is assumed not
  to time out (the harness answers `HELD`). The plugin asks the host for ONE
  pause at a time only: the wake-up of 3, which reads nothing.
- ONE SUBSCRIPTION A SERVICE ON THE REAL HOSTS (read in their code, NOT
  met by this plugin, and not played by the tests' hosts): both keep one
  subscription per service on a socket, and a new one ends the old with
  `host: replaced by a newer subscription`
  (`Supervisor/ui/src/host/events.ts` `subscribe`, `rust/clpsi/src/events.rs`
  `Command::Subscribe`). This plugin opens up to three on `ex+1` (the list,
  the open market, the person). On a real host only the newest would stay
  followed and the others would say "Not live". Before a walk on a node:
  one subscription whose text is all the parts held, asked again whole when
  a part is added or dropped (a reload of the parts kept), or the hosts
  carry several. Neither was done.

## 3. Expiration and stops (client side)

THE PERMISSION IN ADVANCE IS BUILT (plugin.schema change (15), LIMIT (ii);
confirmed by the owner 2026-12-18). What changed here on that day:

- `autoPermission` answers true (`auto::PERMISSION`). The test-only door
  (`auto::grant_for_tests`, the `permission` argument of the pure rules) is
  gone: there is no switch left, in or out of an interface.
- THE PERMISSION IS PER RECORD and the person's own: the `auto` of the
  `Expiry` (through `Unbound`) or `StopRec` they made when placing, or when
  setting a time on a resting order. It is `Expiry::permitted()` = `auto`
  and not yet used (`sent == 0`); a stop's is its state `ARMED`.
- USED ONCE. At the time, with the order in the picture, the plugin sends
  ONE `ex.cancel(order)` as a transaction of its own, UNDER THE PERMISSION
  (`host::transaction().submit_under(words)`: "a transaction the user
  approved beforehand with this plugin", which the plugin is the one to
  check; the words are "cancel order <id> at the time you set" and "your
  stop: sell|buy when the price is reached"). `sent` is written to the
  device BEFORE the transaction leaves, so no restart, wake-up, `tick` or
  refusal sends a second. A stop is `SENT` on the device before its ONE take
  leaves, the same way.
- USED BY WHAT LEFT THE DEVICE, not by what the host did not send. The
  answer is read by its kind: applied, or refused by the chain, out of fuel,
  outcome unknown, key replaced: USED (the transaction left). Any other
  failure (no view's call to send it in, a locked key, no connection):
  NOTHING LEFT, so the record is put back as it was and the order is marked
  in memory (`World::unsent`); the plugin does not ask the host again of its
  own accord, and the next view's call (`tick`) sends the ONE cancel. A stop
  the host did not send becomes `ASK` (reached, the row asks): the plugin
  never sends a stop's take a second time by itself.
- GONE when used; when the order is gone (the record is dropped as soon as
  the picture shows it, before or after the time); when the person
  withdraws it: `set_expiry(order, expires, auto = false)` (the record
  stays, state `ASK`, and the row asks at the time, B26), `set_expiry(order,
  null)`, `cancel_stop`. A new `set_expiry(.., auto = true)` is a new
  permission, by the person's own press.
- NOTHING IS SENT for a record without the permission, for an order already
  gone, or WITHOUT THE PICTURE OF THE PERSON'S ORDERS (a subscription that
  was never answered): then nothing is decided, and the record is kept.
- A cancel refused `no order` (another device's came first) is harmless:
  nothing else is sent; the record goes when the picture says the order is
  gone.
- THE PLUGIN'S OWN WATCH (`keep_watch`; a builder's reading of LIMIT (i),
  "while this app is open on one of your devices" / "on this device"):
  while it holds an expiration with the permission it keeps the picture of
  the person's orders subscribed, and while it holds an ARMED stop of this
  device it keeps that market open, WHATEVER PAGE THE VIEWS SHOW. So an
  overdue cancel is sent when the app next opens (on any page), and a stop
  is watched on any page. It is started where a record is read (the app's
  opening), made, used or ended; it is no timer. Placing an order with a
  time also pictures the person's orders first (the record is bound by the
  order's own event).
- The record is the plugin's own saved state on the device (tables
  `Expiry`, `Unbound`, `StopRec`); nothing of it is in the supervisor. The
  SHARED bucket of plugin.schema is not built on the platform: until it is,
  another device of the person shows the order without a time, and a stop
  only on its arming device. (`Stop.device` is kept and checked, and tested
  with a second device that holds the first one's records.)
- A cancel the plugin sent this way is followed by what follows any applied
  action of the person: nothing if the picture is live (its event says it);
  ONE read of the parts that are not followed otherwise (2, R-F).
- ONE wake-up is asked of the host (`host::sleep`) for the earliest time
  ahead; when it comes the plugin runs what `tick()` runs. `tick()` exists
  as the receiver of that one wake-up for a view that was told the time (the
  page calls it at its one wake-up, and once more when it sees an order
  due; no page may call it on an interval). It reads nothing from the node.
- THE HOSTS' LONGEST SLEEP IS A MINUTE (found 2026-12-18 in both hosts'
  code: `Math.min(60_000, ms)` in `Supervisor/ui/src/host/host.ts`,
  `a.ms.min(60_000)` in `rust/clpsi/src/driver.rs`; `host::sleep` is "for
  the pause before trying again what just failed"). The platform has no
  wake-up at a time. So for a time further than a minute the plugin's
  wake-up is NOT one sleep: it is the host's minutes one after another, ONE
  pending at a time (`wake`), each of which looks at the clock and at
  nothing else: nothing is read, and what is due is looked at only when the
  time has come. An hour ahead is about sixty sleeps. Tests: one sleep for a
  time within the minute; for an hour, one pending at any time, none after
  the time, zero reads (the played hosts keep the same cap). A wake-up at a
  time would be a platform change; none was made.
- An expiration is bound to its order by the plugin's own `orderChanged`
  (market, side, rank) of the transaction it sent, because a submit returns
  no result. The record is written BEFORE the transaction is sent.
- A stop fires at most once and only on the device that armed it, and only
  while that device has a live picture of the market; it compares
  `poolChanged`'s X and Y exactly, never `px`. It is NOT checked against a
  snapshot (a read, a first answer): only a `poolChanged` event fires it.
- WHAT THE TWO HOSTS DO WITH IT ON THIS TREE (read in their code, and
  played by the tests' hosts as `Gate`; plugin.schema LIMIT (ii) leaves the
  signing "open in that write-up"):
  - a call of the app's OWN PAGE is at its root (the page's one wake-up at
    the time calls `tick`; so does its seeing a row due): the broker says it
    needs no question (own view, own service's actions; `under` is not even
    passed on) and both hosts sign it. This is how the cancel leaves in the
    browser.
  - NO view's call is at its root (the plugin's own wake-up, an event of the
    picture, the app's opening): the TERMINAL signs it under the permission,
    with no prompt, if the key is unlocked (`rust/clpsi/src/driver.rs`); the
    BROWSER's host refuses it whatever it is under (`pageThatAsked`,
    `Supervisor/ui/src/host/host.ts`: "no page asked for this transaction").
    So in the browser a stop's take cannot leave without a press on this
    tree (the row asks), and the cancel waits for the page's call.
  - No host draws a question about it, counts it against a budget of the
    app, or asks for the passkey again: none of that exists on this tree
    (a transaction is refused `out-of-fuel` by the chain when the person's
    own fuel is gone). Nothing here was changed in the platform.

## 4. History

ONE LINE AN ACTION (plugin.schema change (16), parts (i) and (ii)). The
person's own history is an `Entry` a MATCH: the transfers ONE action of
theirs made, with the deal's `base`, `quote`, `fee`, the average `avg` and
the count `legs`.

- THE DEVICE KEEPS TRANSFERS, keyed by Tokens' `seq`, as before; a line is
  made of them when a view asks (`history::select`). The kept row is
  `{ seq, entry, step }`: `step` (where rule 9 puts the transfer in its
  action) is new, and `entry` has the two new fields. No second shape is
  read; the app was never installed, so no device holds the old one.
- A transfer is final (kept, never read again) when it was seen again
  unchanged or is older than 1 h by the device's clock
  (`history::FINAL_AGE_S`); A LINE IS FINAL WHEN ALL ITS TRANSFERS ARE. The
  walk back resumes from `resume` after an interruption and loops on `more`,
  never on a page's length.
- The decoding of memo text and transfer data is ONE module (`memo.rs`:
  memo-format.md is a proposal); it also says each transfer's `step`.
- GROUPING is one function (`history::continues`). Two of the person's
  transfers NEXT TO EACH OTHER in `seq` are one action's when they are of
  one family (a trade: fill, pay, place; a claim; a cancel; a pool entry; a
  pool exit), of the same second, market, side and order, carry the same
  deal (`b`, `q`) where both carry one, and the second comes LATER in rule
  9's fixed order. A transfer the order puts first, or no later than the
  one before it, STARTS A NEW LINE: two equal takes in one block are two
  lines. What may repeat: a level's fill (one a level), and the pool's
  transfer of an entry or an exit (one a token).
  "Next to each other" is among the person's OWN transfers: those between
  other accounts (the levels' deliveries of a pool entry) are not in their
  list, so `seq + 1` is not asked for.
- A LINE (`history::matched`): `seq` and `time` are its FIRST transfer's
  (the lowest), so a page asked `before` a line never cuts one. `what` is
  FILL when something traded: a placing that traded is the TRADE's line,
  `order` the order that rests and `price` where it rests. `token`,
  `amount`, `incoming` are what the person GOT (a trade: the sum that came
  in of the token received; a pool entry: the shares); else the first
  transfer's.
- `avg` IS `quote / base` OF THE DEAL, exactly (the two integers), and only
  for a TRADE of the person's (a take, a placing that traded) with `base`
  not 0. READING TAKEN: the list says "null when base is 0 or the entry is
  no deal"; a claim's and a pool entry's or exit's `b`, `q` are two amounts
  of one action and not the two sides of a trade at a price, so `avg` is
  null for them, as for a cancel, a placing that did not trade, a deposit
  and a withdrawal. No interface changes with the other reading.
- `price` IS A DETAIL: given only from a transfer that names ONE level
  (the rest placed, a claim, a cancel), never a level a take went through.
  The views show the average through their one text function (the page's
  `px.text`, the terminal's `Px::text`); the page says an order's own price
  as the cell's title. The tape and the market keep `px`.
- NEVER A PART OF A LINE: the oldest line held is withheld while older
  transfers may be its own (the walk back is unfinished below it, or an
  interrupted walk left a gap). A line of one transfer is never withheld.
- THE TEXT DID NOT DECIDE (a known hole): transfers carry no number of
  their action. In a market with NO fee, a take wholly from the levels
  followed at once, in the same second, by a take wholly from the pool,
  with the same market, side, base and quote, reads as ONE action. With a
  fee every take has its own fee transfer and rule 9's order tells them
  apart. An action's number in the transfers' data would close it (a
  change of rule 9: not made).
- The live tail comes from the events of the person's own actions and of
  the person's subscription. A history opened while the person's part is
  not subscribed does not learn of another device's actions until the next
  event or action of their own (as before list 16).
- TESTED ON THE MOCK'S TOKEN LOG ONLY: this tree's token service has no
  range read of transfers, so over a real chain `history` fails in the
  service's words ("not built: ...") and no line was ever made of a real
  chain's transfers.

## 5. The balance seam (stage 1), and its switch

Wired today: `seam_balance.rs` (`ex`'s event 5 `balanceChanged`, and
`ex.report(token)` appended to a deposit and a withdrawal).

Ready, not wired: `seam_held.rs`, the wallet plugin's live
`heldBy(tokens)` (Tokens' branch claude/tokens-wallet-live, draft PR 2658).
It gives the
same internal thing, `Ev::BalanceChanged`, and `tests/seam.rs` holds both
to the same balances block for block.

AT THE SWITCH these are deleted: `seam_balance.rs`; the two `report` calls
(deposit, withdrawal); event 5 in `wire::event` and the service's
`balanceChanged`/`report`; `spot { token amount }` in the person's
subscription. Added: one `live::watch` on the wallet's plugin with a query
prepared against ITS schema.bin (not on this tree yet, which is why it is
not wired), `heldBy` of the tokens of the markets held; each answer goes to
`seam_held::events`. `changed` null means the wallet's plugin does not know
the row's last transfer: the history walk then starts from the pair chain's
head, as on a cold cache (`seam_held::walk_from`).

## 6. Test-only entry points

`held()` (the picture, for comparing with a fresh read),
`start_again_for_tests()` (a new session in one process).
All `#[doc(hidden)]`; none is in the
interface (`api`), which has no method that reads.

## 7. The mocks, and what they do NOT reproduce

`mock-backends`: `MockEx` (the service `ex` and its queries, DRIVEN BY THE
MODEL `ex-model`; an index `ex+2` one block late; events packed as the
service packs them) and `MockTokens` (exactly tokens-contract.md's calls:
`transfers_in` with page <= 100, descending walk, `last`, `more`, a walk cap,
the refusal for a party that did not turn its counterparty index on,
precision <= 8; and the wallet plugin's `heldBy`, `userBalances`, `tokens`).
`client-plugin/tests/common`: the played host (device tables, subscriptions,
reads counted, the wallet's plugin with rules W1/W3/W6 only: W1 and W6 as
the contract says them; of W3 the refusal of a standing permission is not
played). It plays the two real hosts' rule for a transaction as `Gate`
(3, last point) and their longest sleep of a minute.

HELD TO THE REAL SERVICES by the join (`tests/src/join`, on a tester
chain; what it changed in the mock): the mock types a query's arguments as
the real query service does (a u64 is a plain number; in quotes it is
refused); an event's type carries the kind bits the node writes
(`1 << 56`); `indexBlock` is the block of the last record indexed; another
person's `me` is refused in the service's words; the tape is the index's
ring (`TAPE_KEPT` = 194, held to `ex_index::tape::TAPE` by a test). Every
query text of `wire.rs` and every event's bytes are equal on both along a
seeded stream, but for `me.transfers` (4, last point).

Not reproduced: signatures, authorisation and the transaction envelope;
forks and reorganisations (a `reset` is played, a real fork is not);
resource limits, billing and timeouts of the node; the real GraphQL engine
(the mock's reader has no variables, fragments or directives, and refuses a
field it does not know); the queries `quote`, `entry`, `audit`, `marketsOf`,
`sidePoolsOf` of the real query service (the plugin does not use them); the
real action encoding (the harness unpacks the plugin's actions with its own
structs and hands them to the model); the wallet's approval sheets; several
devices of one person; `heldBy`'s liveness itself (a test asks the mock
again after each block).

## 8. Before this runs on a node, in a browser or in clpsi

Settled by the join (`tests/src/join`, README.md): the real `ex+1` answers
every text of `wire.rs` as the mock does, but `me.transfers`; the plugin's
picture over the real chain's events equals a fresh read; every intent's
bytes are accepted by the real service and do what the intent means; the
service's `quote` equals the plugin's own (a sell's `atMost` was short by
the fee in the service: changed there); the package installs and `ex+1`
serves the page, the plugin and the terminal view from Files; a person
trades through the terminal view's keys on a tester chain.

Open, in the order they would be met:

1. ONE SUBSCRIPTION A SERVICE on the real hosts (2, last point): with
   three, only the newest stays followed. THE blocker for any walk on a
   node.
2. `me.transfers`: Tokens' range read (step 3, now
   `transfersIn(party, token_id?, counterparty?, before, limit)`, without
   `kind` and `tag_prefix`; `counterparty: Some(..)` is refused today and
   `setCounterpartyIndex` is not built). Until then the history says the
   service's refusal.
3. `Live.followed` in the library, and the host's word on a held
   subscription (2).
4. The browser's host signs nothing a plugin starts by itself (3, last
   point): the cancel at an order's time leaves in the page's own call; a
   stop's take cannot leave without a press. The signing of a permission
   in advance is open in the contract (LIMIT (ii)).
5. A wake-up at a time: the hosts' longest sleep is a minute (3).
6. How a page's JSON arguments carry a u64: `ui/src/hooks-live.ts` sends
   decimal text; the supervisor's argument check against the plugin's
   published interface was not run.
7. The wallet's `request_payment` and `heldBy`: the wallet's plugin is
   played everywhere (the transfer itself is the real token service's in
   the join); its live `heldBy` is draft PR 2658 (5).
8. Nothing ran in a browser, in clpsi, on a node, or with a key: the
   tester signs nothing. The page's content policy is in the package and
   was not checked by a browser. `cli-view/src/module.rs` and the plugin's
   exports build to wasm and are served; the tests run the same code built
   natively, not those two files.
