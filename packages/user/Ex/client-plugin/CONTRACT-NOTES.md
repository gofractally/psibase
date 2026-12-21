# The exchange's client plugin: contract notes

Where `mocks/trade/build` (plugin.schema, live.md, service.schema, actions.md,
tokens-contract.md) was ambiguous, or this tree's platform cannot do what
plugin.schema assumes, the simplest thing was chosen. Each choice is here.
Contract as of actions.md list (17): (i) a trade named in every transfer of
it, (ii) one subscription a service; list (16) (iii) (the tape is the
index's ring); list (15) LIMIT (ii) (the permission in advance). On the
real tokens of step 3 and the wallet's live queries (H2, 2026-12-18).

## 1. What differs from plugin.schema, and why

| # | Point | What was built |
|---|---|---|
| 1 | `followed` on every live item | The library has it (`psibase_client_plugin::live::Live { block, pending, followed, answer }`) and every answer carries it: true while every part held is followed by the one subscription's events AND, where a view selected balances, the wallet's query stands and is followed. `Stamp.live` is GONE from the schema (`stamp { block }`): the views say "not live" from `followed` (the terminal's model per answer; the page's `stamp` hook builds its `live` from it). |
| 2 | Names | The published schema (`api/schema.graphql`, `api/schema.bin`) is camelCase, as psio writes it; enums are their words as `String` (`BUY`, `SELL`, `STANDARD`, `POST_ONLY`, `SPOT`, `NONE`/`ARMED`/`ASK`/`DUE`, …); an order's input in `quote(...)` is flat arguments (`limitQuote`, `limitBase`). The page gets plugin.schema's snake_case names and bigint amounts from `ui/src/plugin-live.ts` (`shape`). |
| 3 | Printed prices (lists 13, 14) | `Market.last`, `prevClose`, a candle's `open/high/low/close` and `Trade.px` are `Px { m x text }`. `text` is the decimal price in quote units per base unit, made in ONE function (`preview::px_text`): ROUNDED to 9 significant digits, never cut. A view rounds that text to the places it shows (`cli-view` `places`; the page gets the exact fraction `m * 2^x` as its `Ratio` of bigints and rounds when drawing). |
| 4 | Extra queries | `depth(market)`, `poolCurve(market, points)`, `parsePrice(market, side, text)`: derived fields the views need, worked out from the picture. |
| 5 | Extra intents | `refresh()`: the Refresh button of a view that is not live (the person's own action; it reads the parts that are not followed, once). `tick()`: see 3 below. |
| 6 | `book(first)` | Clamped to 100 a side at load (paged from the index); events remove and add levels; when levels held run under `maxLevels` and the load said there were more, ONE deeper page is read. |
| 7 | `markets` | The first page (100, by id) is the list's subscription; further pages are read when a view asks (`after`). A market created later arrives whole by event 0 where the pages held reach the end of the list. |
| 8 | `balances(tokens: null)` | "The tokens of the open markets and any held": nobody lists "the tokens an app holds for a person", so the wallet is asked about the tokens of the markets held (base, quote, share token; the open ones first; at most 100, the wallet's limit a query) and any token a view named. ONE live query on the wallet for all of them (5). |
| 9 | `PoolEntry.whole` | Derived (the amounts given were taken whole: nothing returned). |
| 10 | Shared bucket | Not built (the task says so). Expirations and stops are in the device bucket only; `Order.expires` is null for an order whose record another device made. |
| 11 | `withdraw` | The wallet's transfer alone (the wallet's `request_payment` out of the spot row into the person's own balance, asked each time), in a transaction of one action: it needs nothing of `ex`, also when `ex` is frozen. A deposit is `ex.open` and the wallet's transfer, in one transaction. |
| 12 | `Entry`; `historyState` | A line is the exchange's own line of the person (`me.history`: a trade as the taker, a payout) or, of their transfers, a deposit or a withdrawal: nothing is put together from the legs of an action (lists 16, 17 are replaced: 4). `price` and `legs` are gone from `Entry`. NEW: `historyState { behind failed }`. |
| 13 | `Receipt`: `NEEDS_USER`, `ask` | plugin.schema has the plugin ANSWER `NEEDS_USER` with the wallet's page in `ask`. The real hosts do not work so (8, point 3): the plugin's own call must END in the wallet's `needs-user` failure for a host to take the person to the wallet. So the plugin passes that failure up as the wallet said it (`lib.rs::wallet_said`), and `NEEDS_USER` and `ask` are GONE from the plugin's receipt (`state` is APPLIED or REFUSED). The page's hooks keep a `NEEDS_USER` of their own, made from the library's `needsUser` (the wallet's sentence, and the hop its ONE button hands to `plugin.proceed`); the terminal view says the wallet's sentence. No address is built and no id is read on the page. |

## 2. How each part is kept live

One read per opening of the subscription (the load), then only the service's events, folded
in the contract's order (live.md 1). The node is read again only for: a
page a view navigates to (older trades, candles, pool points, history, a
deeper book page); and, for a part whose subscription ended, on the
person's Refresh, their own applied action or a view opening a query (next
point).

- **NO READ FOLLOWS THE LOAD (2026-12-19; live.md 2.4 as it was is not
  done).** A subscription's answer is read as of a block that is finished:
  the exchange's rows and its index of one and the same block. The events
  that follow are of the next block on, each block whole. So every trade
  is either in the answer (the tape, a row's `last/prevClose/day`) or in an
  event after it, never both and never neither, and the plugin folds each
  trade it hears, once (`picture.rs`, `Open::apply`, `MarketP::trade`).
  The plugin as it was asked once more per part when the first block after
  the load was heard (`tradesAfter` for the open market, `markets` for the
  list's rows), against an index a block behind its query: a state a node
  is never in for a query. Those two reads, `tradesAfter`, `indexBlock`,
  the thresholds of the two series reads and the dedup of a trade by its
  seq are gone, from the plugin, the query service and the mock.
  Tests: `tests/stream.rs`
  (`the_picture_kept_by_events_equals_a_fresh_read_after_every_step_and_nothing_is_read_again`:
  700 blocks, no read; `the_trades_of_the_block_the_views_opened_in_are_each_in_the_picture_once_and_nothing_is_read`),
  and the join's fold over a tester chain.
  INFERRED, NOT SEEN: the terminal host asks a subscription AGAIN UNDER
  THE SAME NUMBER (`rust/clpsi/src/driver.rs`, `ASK_AGAIN`). If a frame of
  the old asking reached the plugin after the new answer, its trades would
  be folded twice: the plugin does not guard against that, and no dedup by
  `seq` comes back for it. Read in the driver's code, not met on a node:
  events of a subscription are dropped until its answer is in, and the
  socket is one ordered stream, so an old frame would have to come after
  the new answer. Recorded on issue 2776 (its `ASK_AGAIN` item); it is the
  host's to keep.

- **A SERIES A VIEW ASKS FOR IS JOINED AT ITS ANSWER'S OWN BLOCK
  (2026-12-19).** The candles and the pool points of an open market are
  read when a view asks (a navigation), over HTTP, beside the socket the
  events come by; the answer and the events of the blocks around it cross
  on the way. The rule (`picture.rs`, `Open::candles_read`,
  `Open::points_read`, `Open::apply`): the answer REPLACES the series
  held and the series remembers the block the answer is of
  (`candles_at`, `points_at`, by interval; the stamp of the read). An
  event of a LATER block is folded onto it once; an event of that block
  or an earlier one is not folded onto it, whenever it is heard. The
  three ways they cross:
  (a) the answer is of an earlier block than what was heard while it was
  on its way: WHILE A SERIES READ IS OUT the market keeps the trades and
  pool changes it hears, each with its block (`heard`), and the answer
  takes those of a later block than its own, in the order heard;
  (b) the answer holds a block whose events arrive after it: they are not
  folded onto the series (they still move the market's pool, tape and
  last price, which are the subscription's);
  (c) what was kept is of a block the answer holds: not folded.
  The fee sums of a point go the same two ways as the candles. The open
  point's close is the pool as the last pool change of a later block left
  it, which is the pool the picture holds whenever the picture is ahead
  of the answer; where the answer is ahead, it is the answer's.
  WHAT IS KEPT IS KEPT ONLY WHILE A READ IS OUT (`lib.rs`, `SeriesRead`,
  a guard): from the asking until the read is answered, fails, or is
  dropped where it waits by a view that let go of its query. With the
  last read out, the list is emptied; no list grows with time.
  AN ANSWER THAT SAYS NO BLOCK (a node without the headers) is taken as
  older than everything kept, as everywhere (`psibase_client_plugin::stamp`).
  A MARKET ANSWERED AGAIN while a series read is out (its subscription
  asked for again, the part read again) is another market to that read
  (`Open.made`, counted by `lib.rs::opened`): it holds none of the series
  and heard nothing for the read, so the late answer is dropped and the
  view, whose series is still not held, has it read again.
  NOT MENDED: an answer of an EARLIER block than the events folded BEFORE
  the read went out (a node behind the socket's by more than the host's
  floor forgives, `stamp::against_floor` "far"): those trades are in
  neither. The host's floor is what keeps a read at or after the last
  event delivered.
  Tests: `tests/series.rs`, seven, against the mock's own index after
  every step; the played host got the three crossings (`hold`: the answer
  is late; `hold_events`, `send_held_block`: a block's events are late;
  `slow_reads`, `reads_arrive`: the read is late in reaching the node)
  and stamps a read of the index alone as of the block finished last (it
  stamped the open block, whose trades such an answer does not hold).

- **NO TIMER ASKS AGAIN (the owner's rule, 2026-12-18).** A subscription
  that ends, for whatever reason (`no-place`, `reset`, `lost`, `too-slow`,
  `refused`, an end without a reason), leaves its part as it is, NOT
  followed: the answers' `followed` is false and the views say "Not live"
  with Refresh; a part that ended before it said anything fails in the words it
  ended with. NOTHING leaves the plugin for it: no pause, no retry, no
  second subscription (`lib.rs::follow` ends; the 2 s `host::sleep` retry
  that was here is gone, and it had repeated every 2 s for as long as the
  node refused, not once as this file said). It is subscribed to again,
  once, ONLY by `lib.rs::again`: the person's press (`refresh`),
  their next applied action, or a view opening a query. On the press and
  the action each part not followed is also read once (`read_again`, live.md
  R-F): a host may hold the new subscription until the node has a place.
  THIS DEPARTS from live.md 2.2 ("the plugin subscribes again" after a gap
  or a reset) and from the platform runtime's own words
  (`rust/psibase_client_plugin/src/host.rs`, `Update`: "subscribes again AT
  ONCE ... the host holds the subscription"): after a fork or a dropped
  socket the views are not live until the person does something. To
  subscribe again at once after a subscription that HAD been followed, one
  line in `follow` does it (`if heard { start(&parts); }` after `freed`);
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
- RULE 8's LAST LINE (2026-12-19; `service/CONTRACT-NOTES.md` has the rule and the
  play): an order that is paid stands at its level's `acc` from then on, and
  `orderChanged` has no `taken`. The picture keeps `acc0` and what the order
  earned since (`floor(s * (acc - acc0) / 2^64)`), and THAT is `claimable`:
  nothing is subtracted. A claim of an open generation sends the person's
  `orderChanged` with `acc0` moved (and, as of section 15, its generation's
  `levelChanged`): the plugin takes it as the SAME order (same shares, same
  generation), with nothing left to collect and what rests as it held it,
  and reads nothing. The answer to a view is
  `remaining`, `claimable`, `open` as before; nothing says "paid so far" or
  "sold so far" (the service's row holds neither). Held by
  `tests/intents.rs`
  `a_paid_order_keeps_what_rests_and_can_claim_only_what_it_earns_after`
  (planted: the earned figure kept -> 62,016 claimable after the claim where
  it is 0; the paid order taken as a new one -> 0 resting where it is 378,575).
- A maker's `remaining` and `claimable` come from `levelChanged` of its
  generation (live.md 3), also for a market that is not open. `claimable`
  is what a claim pays: section 15. A swept
  generation (R 0, S 0, open false) removes that generation only: the event
  of an old generation never touches the level's new one (list 13).
- A subscription that the host holds (the node has no place) is assumed not
  to time out (the harness answers `HELD`). The plugin asks the host for ONE
  pause at a time only: the wake-up of 3, which reads nothing.
- ONE SUBSCRIPTION A SERVICE (list (17)(ii); built, H2 2026-12-18). Both
  real hosts keep one subscription per service on a socket, and a new one
  ends the old with `host: replaced by a newer subscription`
  (`Supervisor/ui/src/host/events.ts` `subscribe`, `rust/clpsi/src/events.rs`
  `Command::Subscribe`). The played hosts of the tests do the same now;
  under them the plugin as it was (a subscription a part) kept only its
  newest part live. The plugin holds ONE (`lib.rs`: `Subs`, `start`,
  `follow`): its text is one query with every part in use under a name of
  its own (`wire::union_query`: `base: public { .. } m<id>: public { .. }
  mine: me(user: "..") { .. }`), each part's text being that part's own
  query, and the answer is split by those names (`wire::parts`).
  READINGS TAKEN, each recorded here because the list's sentence is short:
  - OPENED ANEW WHEN A PART COMES INTO USE that the standing subscription
    does not name. The answer has every part and EACH IS REPLACED by it
    (nothing is read beside it). The parts ONE query wants
    come into use together: one opening. A page that opens its views one
    after another still opens the subscription once a view that brings a
    new part (three at the load of the list, a market and the person).
  - A PART LET GO OF OPENS NOTHING: no read is spent to forget a part. Its
    events are no longer folded, and the next opening does not name it.
    (The literal reading, anew on every change of the set, costs a read of
    every part to drop one; it is one line in `let_go` if wanted.)
  - A refusal of the whole query (the person's part asked with a session
    that is not theirs) fails every part of that opening: the service
    answers one query. Before, only the person's part failed.
  - When it ends, every part is not followed; `again` opens ONE.
  - The history's reads after the person's events are started beside the
    subscription's task (not awaited in it), and only while a view shows
    the history (4), so the other parts' events do not wait for them.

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

REBUILT 2026-12-19 (`src/history.rs`, `src/memo.rs`). A line is no longer
put together from the legs of an action (the transfers that named a trade
by `t`): the wallet's list of a pair cannot give a maker their fills under
any answer to the open question of `Terms::LINKS`, and over a real chain
it reads empty today. A LINE IS READ FROM ONE OF TWO PLACES AND FROM NO
OTHER:

| Line (`Entry.what`) | Read from | The index behind it |
|---|---|---|
| FILL: a trade the person made as the TAKER (a take; a placing that traded: `order` is then the order it left resting) | `me.history` of `ex+1`, kind `TOOK` | `ex+2`'s rows of the person: the head by its key (the account), then the lines of the page by a range of their keys (account, slot). Never a scan; never more rows than are answered. The newest 148 of a person are kept |
| PAYOUT: proceeds of the person's orders paid to them (a claim, or a cancel that paid proceeds: `order` names the one order; a `cancelAll` that paid: ONE line with the sums of both tokens, `order` null) | `me.history`, kind `PAID` | the same |
| ENTER, EXIT: the person entered or left a market's pool (2026-12-20, section 16): `base`, `quote` what was paid into the pool for the shares, or out of it for them | `me.history`, kinds `ENTERED`, `EXITED` | the same |
| DEPOSIT, WITHDRAW: the person's own transfer into and out of their exchange balance | `me.transfers` of `ex+1`: the token service's range read of the pair (person, `ex`) | Tokens' list of the pair (only where the rows are linked: see "over a real chain" below) |

- NOT A LINE, and nothing pretends otherwise: a placing that only rests;
  a cancel that pays no proceeds; A MAKER'S SINGLE FILLS (nobody keeps
  them: what an order still has resting and what it has ready to collect
  are the order's own row, `orders { remaining claimable }`, and what it
  was paid before are its PAYOUT lines, which name it). (The pool's
  entries and exits were no line until 2026-12-20: section 16.)
- OF THE TRANSFERS ONLY A DEPOSIT AND A WITHDRAWAL (`memo::decode`): a
  transfer without data into the person's spot row from elsewhere, or out
  of it to the person's own. Every other transfer of the pair (the legs
  of a placing, a trade, a claim, a cancel, the pool) is walked past and
  kept nowhere. The walk itself is as it was: newest first, `before =
  upTo` while `more`, never judged by a page's length; an interrupted walk
  goes on from `Saved::resume`; a record is final (kept on the device,
  never read again) when a later read gave it again unchanged or it is
  older than an hour by the device's clock (`FINAL_AGE_S`).
- THE DEVICE'S TABLE CHANGED SHAPE: `HistoryRow { seq, entry }` (`step`
  and `t` are gone), and it holds deposits and withdrawals only. No second
  shape is read: the app was never installed, so no device holds the old
  one. THE PERSON'S OWN LINES ARE HELD IN MEMORY ONLY (`history::Lines`):
  the exchange keeps them, and a device that starts again reads them
  again (one read of 100; a second for the rest of the 148).
- THE LINE AS A VIEW IS GIVEN IT (`history::entry`). FILL: `side`;
  `base`, `quote`, `fee` of the deal; `avg` = `quote / base`, the two
  integers; `token`, `amount` what the person got (a buy: the base; a
  sell: the quote). PAYOUT: `base`, `quote` what was paid of each token
  (null where nothing); `token`, `amount` the base where some was paid,
  else the quote. (`price` and `legs` are no fields of a line: neither
  was ever said, and they left the shape with the views, 2026-12-19.)
  `final`: older than an hour, or (a deposit, a withdrawal) kept on the
  device.
- ONE LIST, NEWEST FIRST (`history::select`), whatever a line was read
  from: by time; within a second the person's own lines (by their number)
  above a deposit or a withdrawal (by its transfer's seq). `Entry.seq` is
  that place (`history::order_key`: time, then which of the two, then the
  number), and `before` takes it. While transfers older than those walked
  are unread, none of the person's own lines older than the oldest
  transfer walked is shown (an unread page may hold a deposit that belongs
  above it): the view asks for the older page first. Below the gap of an
  interrupted walk no transfer is shown until the gap is closed.

WHERE A READ OF THE HISTORY BEGINS, AND NOWHERE ELSE (`src/lib.rs`):

1. A VIEW ASKS: a query that selects `history` while something is due,
   under way or was never read (`Want::History`); and a view that pages
   past what was walked, one older page of the transfers
   (`Want::HistoryOlder`).
2. THE PERSON'S OWN APPLIED ACTION (`applied`): the transfers are due,
   and their lines as of the action's block (`Lines::note`).
3. AN EVENT OF AN ORDER OF THE PERSON'S (`take`, `OrderChanged`): the
   same as of the event's block (`Lines::note`).
4. THE WALLET'S WORD THAT A BALANCE OF THEIRS MOVED (`held_said`), on
   whatever device it was moved: the same as of the block the wallet
   speaks of.
5. A LATER BLOCK IS HEARD OF WHILE THE LINES ARE BEHIND (`Lines::heard`;
   next point).
6. THE PERSON'S REFRESH (`refresh`).
7. A FORK (the subscription ends with `reset`): only the final transfers
   stand; of the lines nothing does (a line's number may be another
   line's on the new fork), and both are read again.

2 to 5 and 7 read only while a view shows the history
(`walk_if_shown`: a query that selects `history` is open), beside what
began them (the receipt of an action does not wait for it); else what is
due is read when a view next opens it. A read that is out is not asked
for a second time: what was noted meanwhile is read when it came. NO
CLOCK BEGINS A READ AND NONE REPEATS ONE: the plugin asks for no wake-up
for the history (the test of the index behind holds that none was asked
for; that no timer exists anywhere else cannot be shown by a test).

AS OF WHICH BLOCK (FOUND 2026-12-19, held by the join: `tests/src/join/
fold.rs`, `her_own_trade_is_in_her_history_as_of_its_own_block...`). A
query is answered as of the last block the node has finished, the
exchange's rows and its index alike: as of the block of her trade the
chain has her line, and every record handed over is taken (`indexed {
handed done }` equal); asked while that block is being made, it says
nothing of the trade at all. It is a TRANSACTION that reads the index a
block late, not a query (the node's own notes say the same: the index of a
block is part of that block's state, `rust/node/psinode-native/
INDEX-THREADS.md`, "The block before, case by case"). So:

- THE READ OF HER LINES ASKS TO BE AS OF HER ACTION'S OWN BLOCK
  (`host::read_at`), no earlier (an earlier answer lacks the line) and no
  later (a later block is not needed, and would be waited for). The first
  build asked for the block after; the join showed that block is not
  needed.
- With the newest lines the plugin asks how the index stands in the
  market of her last action (`public { indexed(market) { handed done }
  }`, two row reads).
- BEHIND (`historyState.behind`): the node answered as of an earlier
  block than was asked for (the client stopped asking: the stamp says so),
  or the index has not taken her action's record (`handed` not equal to
  `done`, the ONE condition: on a node that is a record the index LOST or
  has not got to, since the index of a block is in that block's state).
  The lines are shown as read and the views say they are not live.
  AN ANSWER THAT WAS TOO EARLY is asked for once more, as of the block
  that was asked for and not given, when a later block is heard of.
  A RECORD THE INDEX HAS NOT TAKEN IS NOT ASKED AFTER: no later block
  brings it by itself, and a read a block spent on it would be paid for
  with nothing to bring. The lines stay "not live" until something that
  reads them anyway does (her next action, an event of an order of hers,
  the wallet's word that a balance moved, a view opening, her Refresh),
  and `behind` ends with the first such read that finds `handed` equal to
  `done`. A LOST RECORD'S LINE NEVER COMES, and while the market's counts
  stay apart every read that follows an action of hers in that market says
  `behind`. Not mended here: the service's check that shows a loss is per
  market (`indexed`), not per line.
  NOT MENDED EITHER, BOTH FAULTS AT ONCE: an answer that was too early
  AND a record the index then did not take. The early answer is of a
  block before her action, so its `handed` equals its `done` and her
  action is no longer asked after (`Lines::page` clears it); the once-more
  read at the right block then asks no stand, and says nothing is behind
  though the line is missing: THE VIEWS SAY LIVE. A Refresh asks no stand
  either. Her next action in that market shows it: the counts are apart
  from then on, and the views say "Not live". The mock cannot play it (its
  `handed` counts the open block), so no test holds it.
- THE MOCK'S INDEX holds the blocks that are finished
  (`MockEx::next_block`), and a read of the plugin's tests is of a
  finished block: one asked as of a block is held until the mock has
  finished it (`tests/common/mod.rs`, `late_reads`), and a subscription
  answered while a block is open is sent that block whole
  (`block_after`), which is what a node does (it answers as of the block
  before and sends the next block from its first event).

THE TWO VIEWS OF IT (the page, `ui/src/components/account.tsx`,
`History`; the terminal, `cli-view/src/model.rs`, `Screen::History`):

- FIRST the person's resting orders (`orders`, every market): of each,
  what still rests and what is ready to collect, and no other figure (no
  size, nothing of "filled so far"). An order's earlier payouts are its
  "Order paid out" lines below, which name it by the number its row has
  (`#12`). A maker's single fills are kept by nobody, and neither view
  says anything about them or about how many lines are kept.
- BELOW, the lines, newest first: "Bought", "Sold" (the person's price is
  the trade's average, never the tape's), "Order paid out #n",
  "Cancelled orders paid out" (the sums of one cancel-all; no order),
  "Deposit", "Withdraw".
- "No history yet" is said of an answer that had no line, with no order
  resting, that is current; of nothing else. "Not available" with
  Refresh: nothing of the history could be read. "Not live" with Refresh:
  what is shown was read before and may lack the newest
  (`historyState.behind`, or `failed` while lines are held). The words of
  whoever failed a read are behind the page's Details; the terminal has
  no place for them.
- WAITING IS NOT "NONE": while the first answer is still out neither view
  says a word of the history: no "No history yet", no mark, no press.
- THE TERMINAL SAYS THE PAGE'S FIGURES. What rests of an order is said in
  the base whichever side (a bid's row holds quote: what that buys at its
  price, rounded down, the page's `baseFloor`): on the Orders screen, in
  the history's first group, and for a bid level of the order book.
- THE TERMINAL'S LISTS FIT THE TERMINAL (`table`, `Model::cols`): every
  column is as wide as its widest cell, and where the rows are still
  wider than the terminal WHOLE columns give way, the least needed first,
  in the page's own order where it is narrow. Orders: Expires (its words
  then stand under the order's row), then Side. The first group: Side,
  Price. The lines: Price, Market, Time. Balances: In wallet, In orders.
  Markets: Volume, Today. No cell is cut; what an order still has and
  what it paid never give way.

`historyState { behind failed }` is answered from what the last read
said: it asks for nothing and does not count as a view of the history.
`failed`: the last read did not come, in the node's words; where lines
are held they are shown still (a failed read of the transfers does not
keep the person's own lines from being read and shown, and the other way
round), and a history that holds nothing fails in those words instead of
saying "none".

- OVER A REAL CHAIN THE TRANSFERS READ EMPTY TODAY (OPEN, with the owner;
  2026-12-19). `ex+1` answers `me.transfers` with the token service's own
  range read of the pair, which walks the pair's chain: only the
  transfers of rows opened with `Terms::LINKS` are on one, and `ex` opens
  its rows without the bit. So over a real chain the history has the
  person's trades and payouts and NO deposit and no withdrawal (the join
  holds this to the chain: `tests/src/join`, `fold` and `walk`; it is red
  the day the rows are linked). The walk over pages and the deposit and
  withdrawal lines are tested on the mock's token log with the exchange's
  rows linked (`MockTokens::links`), whose records the join holds to the
  real token service's (the party's own read, without a counterparty).
- A HISTORY READ THAT FAILS is the history's failure whatever failed it
  (`lib.rs`, `history_page`, `lines_page`): the connection lost (the
  tests' `fail_after`); the query service's own refusal of a reader who
  is not the person, in a 200 body (`Host::no_session`; held to the chain
  by the join's `wire`); a run of the query the node could not finish,
  500 (`MockTokens::ends`: no service of today ends this read, the tests'
  own words). Nothing reads the words.
- A VIEW THAT OPENS THE HISTORY WHILE A READ IS OUT waits for it: the
  rows held are not said meanwhile as if they were the answer (of a
  history that was never read they are none).

## 5. The balances: the wallet's live `heldBy` (switched, H2 2026-12-18)

WHICH PATH GIVES EACH FIGURE:

| Figure | From |
|---|---|
| Exchange balance (`Balance.spot`, the forms' "Available") | The wallet plugin's live `heldBy(tokens)`: the row whose trustee is `ex`, kind 16, tag 0 (`seam_held.rs`: a query prepared against the wallet's own `Tokens/client-plugin/api/schema.bin`). ONE live query on the wallet's plugin (`lib.rs::held_watch`), opened anew when the tokens to ask about change. |
| In orders, to collect (`inOrders`, `claimable`) | The person's orders on `ex+1` (the person's part of the one subscription) and the levels' events. |
| Wallet balance (`Balance.wallet`, "In wallet") | The wallet plugin's live `userBalances(tokens)` under the read grant (`seam_purse.rs`: a query prepared against the wallet's own `Tokens/client-plugin/api/schema.bin`). ONE live query on the wallet's plugin beside `heldBy` (`lib.rs::purse_watch`), kept in the picture (`World.purse`). No call reads a figure (section 11). |
| A token's name and places | The wallet's `token(id)`. |

The old path is deleted with no second one left: `seam_balance.rs`, `ex`'s
action `report`, event 5 (`balanceChanged`), step E8, `ex+1`'s `me.spot`
and `me.opened`, the `report` appended to a deposit and a withdrawal.

- NOT SAID IS NOT 0. Until the wallet has read the rows (`heldBy` null) a
  query that wants a balance waits. If the wallet cannot say (a field
  error, a query that ended before it said anything), `balances` FAILS in
  the wallet's words; the forms' `funds` are null.
- A wallet query that ENDED leaves what was said standing, not followed
  (the answers' `followed` is false: "Not live"), and is opened again only
  by `again`/`refresh` (the person's press, their applied action, a
  navigation). A field error on a query that stands also says not live;
  the wallet's next rows mend it by themselves.
- Balances and orders come by two streams (the wallet's plugin, `ex+1`'s
  events): a view can show the order of a block and the balance of the
  block before until the other arrives. Nothing is read to align them.
- COST ON THE WALLET'S SIDE (its code, not ours): one node query a token
  for each opening of the query (`Tokens/client-plugin/src/plugin.rs`
  `held_by`), so a new market re-reads every token asked.
- `hasPermission.deposit` is always false: the wallet tells an app only of
  its `pay` permission (to the app's own balance, `my_permission`); a
  standing permission for a destination is the wallet's own view's to
  list. Both views ask each deposit (`standing: false`).

## 6. Test-only entry points

`held()` (the picture, for comparing with a fresh read),
`start_again_for_tests()` (a new session in one process).
All `#[doc(hidden)]`; none is in the
interface (`api`), which has no method that reads.

## 7. The mocks, and what they do NOT reproduce

`mock-backends`: `MockEx` (the service `ex` and its queries, DRIVEN BY THE
MODEL `ex-model`; an index `ex+2` one block late; events packed as the
service packs them) and `MockTokens` (`transfers_in` as the real `transfersIn`: a `limit` above
100 is 100, descending walk, `last`, `more`, a walk cap, the refusal of a
read that names a counterparty for a party without the index, which on the
real service is every party; precision <= 8; and the wallet plugin's
`heldBy`, `userBalances`, `tokens`). A refusal of a service the query
called is answered as a node answers it: status 500 and the refusal's JSON
(`MockEx::answered`).
`client-plugin/tests/common`: the played host. It keeps ONE subscription a
service and ends the older in the real hosts' words; a query the node did
not answer with 200 fails the plugin's call ("the node refused the query
(<status>): <words>", the browser host's words; clpsi's read says
"<service>: query refused (<status> <reason>): <words>"); the two real
hosts' rule for a transaction is `Gate` (3, last point); their longest
sleep is a minute. THE WALLET'S PLUGIN IS PLAYED AS THE REAL ONE ANSWERS
ANOTHER APP (`wallet_answer`, from `Tokens/client-plugin/src/plugin.rs`):
`request_payment` with its refusals in the wallet's words, the request on
record (`needs-user: tokens <id>: Wallet needs your OK: ...`), the same
request allowed covers it once, declined says so once, a standing
permission by (token, destination) from the person's own balance only, at
most 8 waiting, 15 minutes; `request_payments` the same for a list (18);
`my_permission` (the `pay` permission only);
and its live query's `heldBy` behind a stand-in root that holds the
wallet's own field signature (a wallet that moves or changes `heldBy` is
answered "other definitions" and the tests are red).

HELD TO THE REAL SERVICES by the join (`tests/src/join`, on a tester
chain; what it changed in the mock): the mock types a query's arguments as
the real query service does (a u64 is a plain number; in quotes it is
refused); an event's type carries the kind bits the node writes
(`1 << 56`); another
person's `me` is refused in the service's words; the tape is the index's
ring (`TAPE_KEPT` = 240, held to `ex_index::tape::TAPE` by a test). Every
query text of `wire.rs` and every event's bytes are equal on both along a
seeded stream, `me.transfers` included (both refuse it in the token
service's words) and the one subscription's text too. In the join the
played wallet's `heldBy` rows are read from the REAL token service by the
query the wallet's plugin sends (`rig.rs::held_of`).

Not reproduced: signatures, authorisation and the transaction envelope;
forks and reorganisations (a `reset` is played, a real fork is not);
resource limits, billing and timeouts of the node; the real GraphQL engine
(the mock's reader has no variables, fragments or directives, and refuses a
field it does not know); the queries `quote`, `entry`, `audit`, `marketsOf`,
`sidePoolsOf` of the real query service (the plugin does not use them); the
real action encoding (the harness unpacks the plugin's actions with its own
structs and hands them to the model); the wallet's own page and approval
sheets; several devices of one person; the wallet plugin itself (its
callers' rule that a payment's chain of calls begins in the app's own page,
its reads of the node, its `changed`); `heldBy`'s liveness itself (the
played wallet answers again after each block).

## 8. Before this runs on a node, in a browser or in clpsi

(Written before the walk of 2026-12-18. What was then met, point by
point, and what this section says that no longer holds: section 9.)

Settled on tester chains and mocks (H and H2; `tests/src/join`, README.md):
the real `ex+1` answers every text of `wire.rs` as the mock does, the one
subscription's text included; the plugin's picture over the real chain's
events equals a fresh read, and the balances a view is shown are the real
token service's rows (read by the wallet's own query) at every step;
every intent's bytes are accepted by the real service and do what the
intent means; the service's `quote` equals the plugin's own; the package
installs and `ex+1` serves the page, the plugin and the terminal view from
Files; a person trades through the terminal view's keys on a tester chain.
ONE subscription a service, `Live.followed`, the real `transfersIn`, the
wallet's `heldBy` and `request_payment` as its code has them: done in the
plugin and played in the tests as the real ones answer.

WHAT STANDS BEFORE A BROWSER WALK WITH A PASSKEY ON A REAL NODE, in the
order it would be met:

1. THE WALLET'S PLUGIN, REAL, FOR THE FIRST TIME. Everything of it here is
   played from its code. Not met yet: its callers' rule (`live` may be
   asked by another app's plugin with any chain of calls; `request_payment`,
   `sources_of_user`, `request_read` only where the chain of calls began in
   the app's OWN page: `Tokens/client-plugin/src/callers.rs`); its field
   signature against our prepared `heldBy` request (held by a stand-in
   here); its reads of the node.
2. THE READ GRANT. `Balance.wallet` and the deposit form's "In wallet" need
   `request_read` allowed once in the wallet's page. Until then they are
   null ("—"); nothing else waits on it.
3. A PAYMENT THE PERSON HAS NOT ALLOWED YET (every deposit and withdrawal
   until a standing permission exists). The wallet records the request and
   fails its call `needs-user: tokens <id>: <its sentence>`. What a person
   meets then is the HOST's doing (`Supervisor/DOCK-APPS.md` 5), read in
   its code and walked in neither place:
   - IN HOME'S FRAME, and in a terminal that shows views, the wallet's own
     view is shown over ours, the broker holds our plugin's call to the
     wallet and delivers it again after the decision: ONE press of Deposit,
     the wallet's sheet, and the intent's answer (applied, or `declined`).
     The tests play this as the wallet answering `true` or `false`.
   - WHERE NO VIEW CAN BE SHOWN OVER OURS (a host that does not hold the
     call) the intent's call ENDS IN THE WALLET'S FAILURE, as the wallet
     said it (table, 13). The terminal view says the wallet's sentence.
     THE PAGE IS NEVER THERE: it is used in Home only (10), and what it
     had for this at its own address ("Open wallet", the draft kept
     across the visit, the read asked again after it) is taken out.
4. A PLUGIN-STARTED TRANSACTION IS NOT SIGNED by the browser's host (3
   above): the cancel at an order's time leaves in the page's own call; a
   stop's take cannot leave without a press. And after a transaction the
   plugin started, its refresh of the wallet's figures (`sources_of_user`)
   has no page call behind it: the wallet would refuse it and
   `Balance.wallet` would go null until the next press (seen in the
   wallet's rule, not met, not fixed).
5. THE HISTORY FAILS, in the token service's words (4, last point): Tokens
   answers no read of a pair. THE PAGE SHOWS THAT AS "No history". Tokens'
   to build (the links per pair, or a way to turn them on), then nothing
   here changes but the mock's switch. (SINCE 2026-12-19, section 4: the
   read is answered, empty, and the person's trades and payouts are the
   exchange's own lines.)
6. `ex` OPENS ROWS WITHOUT A COUNTERPARTY TERMS BIT: there is none on the
   branch (service/CONTRACT-NOTES.md). If one is added and must be set
   when a row is opened, rows opened before it cannot get it.
7. A wake-up at a time: the hosts' longest sleep is a minute (3).
8. How a page's JSON arguments carry a u64: `ui/src/hooks-live.ts` sends
   decimal text; the supervisor's argument check against the plugin's
   published interface was not run.
9. Nothing ran in a browser, in clpsi, on a node, or with a key: the
   tester signs nothing. The page's content policy is in the package and
   was not checked by a browser. `cli-view/src/module.rs` and the plugin's
   exports build to wasm and are served; the tests run the same code built
   natively, not those two files.

## 9. Met on a node, in a browser (H3, 2026-12-18)

One scratch chain on psinode-rs, the node's identity gate on (no test
flag), two people with passkeys, the page under Home's dock and at the
app's own address, headless Chromium and Playwright's WebKit
(`ui/e2e/ex-walk.mjs`; what was and was not walked: README.md). What 8
said would be met, as it was met:

- 8.1, THE WALLET'S PLUGIN, REAL. Its callers' rule lets our plugin's
  `request_read`, `sources_of_user` and `request_payment` through where
  the chain of calls begins in our own page, in Home's frame and at our
  own address. The prepared `heldBy` request is answered by the real
  wallet (the balances a page shows are its rows).
- 8.2 and 8.3, IN HOME'S FRAME: ONE press (Show; Deposit), the wallet's
  page over ours under Home's line `@ex ("Exchange") wants to act through
  @tokens ("Wallet")`, the wallet's button, and the intent's answer. No
  passkey prompt; a deposit is one transaction.
- 8.3, AT OUR OWN ADDRESS: the wallet's sentence and "Open wallet". After
  the read grant the wallet says what was allowed and offers "Back to
  @ex"; after a payment's Approve it goes back by itself. Back, THE PAGE
  IS LOADED ANEW. After the read it asks the wallet again by itself,
  once, as the dock's rule is for an app at its own address
  (Supervisor/DOCK-APPS.md 5; `ui/src/view.ts`, `keepRead`: marked for the
  tab when "Open wallet" is pressed for the read, taken once), and the
  figures show with no second press. After a payment the sheet is opened
  again as it stood (`keepDraft`) and the person presses Deposit again: a
  page load sends no payment. So it is in Chromium.
- 8.3, IN PLAYWRIGHT'S WEBKIT THE HOP ENDS AT A WALLET THAT DOES NOT KNOW
  THE REQUEST (the supervisor's and the wallet's; not patched). On the way
  the vault asks, on a page of its own, whether the wallet's address may
  use the account ("Let tokens.<network> use <name>?", one more press);
  then the wallet's page says "This request is not known here" and has no
  way back. The wallet's plugin keeps a request in a table of its own
  (`Tokens/client-plugin/src/plugin.rs`, `found`), the supervisor keeps
  plugins' tables in IndexedDB (`Supervisor/ui/src/host/tables.ts`, whose
  note says Safari keeps it for each top-level address), and the walk
  measured that with a mark of its own on names of ONE registrable domain:
  what the supervisor's frame stored under Home's page was there in
  localStorage and NOT in IndexedDB under ours. So at our own address in
  that browser no read can be allowed and no deposit made; under Home's
  dock both work as in Chromium, and the walk's second person deposits
  and goes on there.
- 8.5, THE HISTORY: the page and the terminal view now say "Not available"
  with Refresh where the read failed, whatever failed it, and "No history
  yet" only for a list that was read and is empty (`ui/src/hooks.ts`, `Unread`;
  `cli-view/src/model.rs`, `NOT_AVAILABLE`). The node's words are behind
  Details.
- 8.8, A u64 AS DECIMAL TEXT: taken by the supervisor's argument check; a
  deposit of 10^16 + 1 atoms arrived to the atom. The page itself lost
  atoms past 2^53 when it printed an amount (`ui/src/lib/num.ts`): fixed.
- 8.9, THE CONTENT POLICY: the header the node serves names
  `home.<root>` for `frame-ancestors` (`{{root}}` replaced) and the page
  loads in Home's frame.

MET, AND NOT IN 8:

- A VIEW LETS GO OF A LIVE QUERY WHILE ITS READ IS OUT. A page opens its
  queries anew when the session is said, a moment after it opened them
  (`ui/src/plugin-live.ts`, `onSession`), and the library drops a query's
  task where it waits. Three things were held across such a wait and never
  given back: the name of what was being read (every later query that
  wanted the same waited for ever: the balances stayed empty, the wallet's
  figures were never asked for, and the page at its own address stayed
  blank), the history's page under way (no walk ever again), and the mark
  that the device's records were read (set before they were). Each is
  given back now however the task ends (`Reading`, `PageOut`, `Restoring`
  in `src/lib.rs`; `tests/live.rs`). On the loaded machine of the walk the
  balances stayed empty in about one run in three before this, and the
  page at its own address stayed blank in most; neither was met in a run
  since.
- AN ORDER'S TIME, IN THE BROWSER (8.4): the plugin's own wake-up and
  the page's call (`tick`) arrive together. The host refuses what the
  plugin starts by itself; the page's call looked while that attempt was
  out, found the cancel "sent" and did nothing, and nothing called again:
  the order stayed, its row saying "Expired: cancel?". A view's call now
  waits for a cancel that is out and then looks (`Sending`, `due` in
  `src/lib.rs`; `tests/auto.rs`).
- THE HISTORY SAID "NONE" FOR A MOMENT after every movement of a
  balance: while the walk begun beside the views had its page out, the
  query answered with the rows held (none). A walk under way is waited
  for now (`query.rs`, `history`; `hold` in `src/lib.rs`;
  `tests/history.rs`). A planted fault that takes the wait out makes the
  plugin evaluate without end: the test then does not finish.
- THE PACKAGE MADE `ex` A PUBLIC HOST (`http.setPublic`): on a node whose
  gate is on, the page was then served to a visitor without a session and
  stayed blank (no supervisor answers nobody). Taken out: `ex` is entered
  like the wallet.
- NARROW (700 px and less), DETAILS WAS UNDER THE CHART TAB ONLY: a
  person at "Not available" in Account had no Details in sight. It is
  under Account too (`ui/src/ex.css`; the walk at 390 presses it there).
- SIGNED OUT IN HOME, `ex.<network>` STAYS ENTERED AS THE PERSON WHO LEFT
  (the supervisor's, not patched: its sign-out acts for the dock's own
  host, `Supervisor/ui/src/host/sign-out.ts`, `signOutOf`). The page at
  the app's own address, left open or loaded again, still shows their
  figures; and with ANOTHER PERSON signed in at Home in the same browser
  it opens with no question and shows the figures of the one who left.
  Under Home's dock the other person was shown nothing of theirs (no
  balance, no order; the history was not looked at). The page shows whom
  the supervisor says: nothing here decides who is signed in.
- ALONE IN THE BROWSER, AVAILABLE STANDS STILL (OPEN: whose it is was not
  settled; nothing is changed for it). With no page of Home's open, the
  page at our own address is the only page of the person's host, and the
  wallet's plugin in it was started by ours. After the person's own
  deposit, order or take the page says it was done and Available does not
  move (60 s seen). The wallet's own page, opened beside it, says "Live"
  and has the figure, and ours still does not move; loading our page
  again shows it, and so did choosing another market (seen once, in
  Chromium; why that reads again was not looked into). Beside a page of
  Home's (in Chromium one host serves all
  the person's tabs, and the wallet's own view has asked in it) the same
  presses move it at once: every other step of the walk. In Playwright's
  WebKit each address has a host of its own, so there it is always so at
  our own address. One of two: the wallet's plugin does not follow the
  rows for another app's plugin in a host where no view of its own has
  asked and says it does (`Tokens/client-plugin/src/live.rs`, `evaluate`,
  `followed`); or our reading again after an applied action
  (`src/lib.rs`, `read_again`, `held_watch(true)`) gets no fresh answer
  from the real host, which `tests/live.rs` holds on the mock only. The
  walk's last step for its second person shows it, red.
- "ENTER A PRICE" WITH THE PRICE TYPED (ours, the page's; not mended).
  The form has its price from the plugin's answer to what is typed
  (`ui/src/components/form.tsx`, `parsed`, `limit`). On a page just
  loaded alone in the browser the button, pressed before that answer
  (before the form's "Rests at" line shows), said "Enter a price" and
  sent nothing (read in Playwright's WebKit). In Chromium the first
  order after such a load placed nothing twice, and the same press a
  moment later placed one; the form's word was not read then. The walk
  reads the "Rests at" line before it presses.
- NO MARKET YET: the page was blank. It says "No markets" and offers "New
  market" now. A FIRST MARKET CANNOT BE MADE FROM THE PAGE, though: the
  sheet takes what is deposited, and a token no market lists cannot be
  deposited from the page (the Balances tab offers the first market's
  quote token only). Not built: a choice among the wallet's tokens.

## 10. Used in Home only; the first market; places; an answer's bound (H4, 2026-12-18)

USED IN HOME ONLY (the owner's rule: every app is used in Home, none at
its own address). The page's first act is the shared library's
`onlyInHome()` (`ui/src/main.tsx`): at the top of a tab it replaces the
tab's address with Home's for this app at this place
(`https://home.<network>/@ex<path>?<query>#<hash>`) and does nothing
else: no plugin is made, no supervisor framed, nothing drawn, nobody
asked. What 9 met AT OUR OWN ADDRESS is therefore gone, not mended: the
wallet's sentence with "Open wallet", the page loaded anew after the
visit, the wallet at its own address not knowing the request in
Playwright's WebKit, the figures of the person who left shown there after
Home's sign-out, and Available standing still with no page of Home's
open. The mock is on no network and has an entry of its own
(`ui/src/main-mock.tsx`).

"ENTER A PRICE" WITH THE PRICE TYPED (9) IS MENDED. A press of Buy or
Sell made before the plugin has answered what is typed waits for that
answer and sends the order typed, or the form says why not; it never
does nothing (`ui/src/components/form.tsx`, `submit`; `ui/src/app.test.tsx`).
The walk types a price and an amount and presses at once.

"NO MARKET YET" (9) IS BUILT: THE FIRST MARKET IS MADE FROM THE PAGE.

- THE TOKENS. `walletTokens` (`src/query.rs`; `Want::WalletList`) is the
  wallet's own list for the person, `balances_of_user`, its first hundred
  lines, in ONE call, under the read grant; null while the wallet has not
  let this app read (never an empty list). It is read once for each view
  that opens it, when the wallet's live answer says a figure moved while
  such a view is open, and when the read grant is given (11); never at
  a block. No list of tokens is kept by the exchange and nothing is
  scanned. The sheet's tokens are what the exchange holds for the person,
  then what the wallet lists; what there is of one is both together.
- ONE TRANSACTION. `create_market` asks first what the exchange holds of
  each token (`Want::Held`), and for what that lacks adds `ex.open` and
  the wallet's transfer, base then quote, before `createMarket`: nothing
  is paid in that the market does not take, and a market the exchange
  balance covers asks the wallet nothing.
- ONE QUESTION FOR THE TWO PAYMENTS (since 2026-12-21; section 18). When
  this was built the wallet approved one payment a call, so a first
  market was the read grant and TWO of the wallet's pages, and in a host
  that does not hold the call the first approval was used up by the call
  that ended at the second payment. The wallet now takes a list
  (`request_payments`), and a market that lacks both tokens asks it once.
  The service lacks nothing: `open` takes any token.

TWO TOKENS OF DIFFERENT PLACES AND WORTH (a token of 4 places priced in
one of 8 that is worth 100,000 of it: prices near 0.00001). The plugin and
the model were right on it; the two views were not. Every price under 1
was written with five places (0.00001 for every price near it), and
amounts of the quote token with two or four (what was paid, held or came
back read 0, or lost its end). Now: an amount has its own token's places;
a price, and a worked-out figure, as many as leave four digits that say
something; a price is typed with those places whatever the quote token's
own (`ui/src/lib/num.ts`, `ui/src/view.ts`; `cli-view/src/model.rs`).

AN ANSWER CANNOT SPIN ON WHAT IT CANNOT HOLD. `evaluate` (`src/lib.rs`)
goes round while the resolvers want something: each round holds what is
wanted and resolves again. Every `hold` either sets what its resolver
looks at or records a failure (the history waits for the page that is
out and then walks until nothing is due; the wallet's list, its figures,
a token and a held row set theirs), so on the mock and the real host the
rounds end. A fault that broke that (9: the history's wait taken out)
made the plugin go round without end and a test hang. Now a want that
was held in EVERY one of the rounds allowed (12) and is still wanted is
failed with "could not be read", and the answer is given: a fault of
that kind ends red. A long chain of different wants (page after page of
a list) is not that and is not failed (`tests/live.rs`, 1,350 markets).

### 10.1 Met on a node (H4, 2026-12-18; `ui/e2e/ex-walk.mjs`, Chromium and Playwright's WebKit, which is not Safari)

THE EXCHANGE'S OWN ADDRESS, signed in at Home. The node does not serve an
app's page to a tab that has no session of that host: the load is sent to
the node's entering page at the same host (`/common/enter?path=...`, which
frames the vault's `enter.html`), from there to the network's sign-in page
(`supervisor/sign-in.html`, one button "Continue as <name>": ONE press; in
WebKit, where each address keeps its own storage, also the vault's pages
and ONE passkey), back through the entering page, and only then is the
exchange's page served. It draws nothing, frames nothing and asks nothing,
and hands the tab to Home, which opens the exchange at the same market and
tab. With a session of that host already there (the same browser later):
`ex/` then `home/@ex/`, no press. What stands at the app's address before
the app's page is the node's and the network's, not this package's.

AFTER HOME'S SIGN-OUT the node still serves the exchange's page at its own
address (that host's session outlives the sign-out); the page hands the tab
to Home, which knows nobody, and Home shows the exchange for nobody. The
supervisor in that tab STILL NAMES THE ACCOUNT THAT SIGNED OUT to the
exchange's plugin, so the page is drawn for the person who left (their
Available, their rows). The page knows who is signed in from the supervisor
alone. Red in both engines, outside this package. Another person who then
signs up in that browser is shown their own (nothing), never the first
person's, under the dock and from the exchange's own address.

UNDER THE DOCK IN WEBKIT the wallet knows every request (the read grant, a
deposit at 390 wide and dark, a market's payment, a withdrawal): "This
request is not known here" was a state of the app's own address and is not
met.

THE FIRST MARKET, on a chain with none: New market, Show wallet, the
wallet's Let @ex read these, the two tokens chosen (the sheet first names
the first two the wallet lists), the two amounts, Create, the wallet's
Approve twice. One transaction, no passkey. THE TWO APPROVALS FOLLOW EACH
OTHER AT ONCE, and Home's rule for an app that asks again within two
seconds puts up its bar, "Block @ex ("Exchange") from making requests?",
over the top of the page: Not now is one press more. One approval for the
two payments (the wallet's to offer) would leave no second request. (THE
EXCHANGE ASKS ONCE SINCE 2026-12-21: section 18. What is said here is the
walk of 2026-12-18; there has been none on a node since.)

WHAT IS LEFT IN THE WALLET was the figure of before in some runs after a
NEW MARKET paid in from the wallet (two of five, then two of eight). The
figures were one-shot reads of the wallet's tables. Cause and mend: 11.

THE DEVICE'S ZONE. Chromium under Playwright does not give the app's frame
under the dock the zone the walk asks for (the frame has the machine's);
WebKit does. The walk types an order's time as the PAGE's zone has it, read
from the page: America/Chicago in Chromium, Pacific/Kiritimati in WebKit.
Neither is UTC.

## 11. "In wallet" is the wallet's live answer (H5, 2026-12-18)

THE CAUSE OF THE FIGURE OF BEFORE (10.1), PROVEN on the played host, not
only reasoned. After a new market the plugin opens `heldBy` anew for the
market's share token; the wallet answers a newly opened `heldBy` by reading
the NODE, so that answer can come before the WALLET's own tables have the
block. The plugin then read the person's own figures by a call
(`sources_of_user`), which the wallet answers from those tables: the
figures of before. When the tables then had the block, the rows of
`heldBy` did not change, the wallet said nothing, and nothing read again.
The test that orders the two that way
(`tests/purse.rs`, `a_market_paid_in_from_the_wallet_is_seen_in_the_wallets_figure_though_the_wallet_hears_the_block_last`)
was red on the plugin as it was (500 and 500 shown where 490 and 498 were
left) and is green now.

THE MEND: NO CALL READS A FIGURE. The plugin keeps ONE more live query on
the wallet's plugin, `userBalances(tokens) { units }` (`seam_purse.rs`,
prepared against the wallet's schema; `lib.rs::purse_watch`,
`purse_said`), and `Balance.wallet` and `hasPermission.read` are drawn
from what it last said (`query.rs`, `Purse`). The calls `sources_of_user`,
and every re-read after an action or at the wallet's word of `heldBy`, are
taken out; no second path is left. The plugin has no timer for it and the
page none: the wallet says a figure when its tables move.

- THE READ GRANT IS THE SAME ONE. The wallet answers `userBalances` to
  another app's plugin under the grant the page already asks for ("Let
  @ex read these"); a live query asks the person nothing. Without the
  grant the field fails in the wallet's words (`not-granted: ...`): the
  figure is null ("—") and `hasPermission.read` false, and the query
  STANDS, so the grant given in the wallet's page brings the figures by
  itself, and a grant taken back takes them away.
- A LIVE QUERY NEEDS NO PAGE CALL BEHIND IT (the wallet's callers' rule,
  8.1): what 8.4 said of the figure after a transaction the plugin started
  no longer holds.
- NOT SAID IS NOT 0 AND NOT "MAY NOT READ". Until the wallet's first
  answer a query that wants the figure waits. A figure of nothing is a
  figure (0, drawn as 0). A token that is no token of the wallet's is null.
- THE ORDER OF THE TWO ANSWERS DOES NOT MATTER: the wallet's answer that
  comes after the action's own answer, before it, or with no action of the
  exchange at all (a payment from another device) ends on the wallet's
  figure, with no press.
- ANOTHER PERSON, OR NOBODY. At a sign-in of another account, and at
  sign-out, the query is withdrawn and the picture's figures dropped
  before anything is answered; an answer for the person before that
  arrives late is not taken.
- A QUERY THAT ENDED, or a field failure that is not the grant's, leaves
  the answers not followed ("Not live") and is opened again only by the
  person's action or a navigation (`again`, `refresh`), as `heldBy` is.
- ONE QUERY FOR EVERY TOKEN IN VIEW, at most 100 (the wallet's bound);
  a view of more fails in words. The query is withdrawn and opened anew
  when a token comes into view (a new market's shares the person holds),
  and only then: each opening names more tokens than the one before
  (the join: four openings for five tokens over its whole stream). Cost
  on the wallet's side: one read of its own table a token for each
  opening and each change it hears.
- WHICH TOKENS THE WALLET LISTS (`walletTokens`) IS STILL A CALL
  (`balances_of_user`, membership only: no figure is taken from it). The
  wallet has no live list. It is read when a view opens it, when the
  live answer says a figure moved while such a view is open, and when the
  grant is given. A token that comes into a wallet row the plugin never
  asked about, with no figure in view moving, is listed at the next of
  those.

TESTS (`tests/purse.rs`, `tests/intents.rs`, `tests/seam.rs`; the join's
`fold.rs` holds the figure to the real token service's row at every step
of a seeded stream). Twenty-one faults were planted in the implementation
alone, one at a time, and each went red: `build/runs/h5-purse-faults.log`.

MET ON A NODE (H5, 2026-12-18; `ui/e2e/ex-walk.mjs`, one scratch chain on
psinode-rs with the package of this change; Playwright's WebKit is not
Safari).

- THE WALLET ANSWERS THE LIVE READ UNDER THE GRANT GIVEN ONCE ("Let @ex
  read these"): no other page of the wallet's is shown for it, no passkey,
  and nothing is asked again after a market, a deposit or a withdrawal.
- THE NETWORK'S FIRST MARKET, made on the page in Chromium: both wallet
  figures on the page are the wallet's own after it. Eleven presses (New
  market, Show wallet, the wallet's Let @ex read these, the two tokens
  chosen in four, Create, the wallet's Approve twice, Not now to Home's
  bar), no passkey, one transaction.
- A NEW MARKET PAID IN FROM THE WALLET, the step that showed the figure of
  before: the page's figure was the wallet's own, with nothing pressed
  after the wallet's Approve, in 8 of 8 runs in Chromium and 3 of 3 in
  Playwright's WebKit (it was there at the walk's first look in most, and
  0.4 s later at the latest). Four presses (the market's name, New market,
  Create, the wallet's Approve once), no passkey, one transaction.
- The walk looks at the Balances rows as they are drawn (`walletFigure`)
  and presses nothing between the market and the look; at the first
  market the Balances tab is pressed once to have the rows drawn, which
  asks the plugin nothing. `STOP=figure` ends a run there.

## 12. `cancel_all`: the receipt says whether orders are still open (2026-12-19)

THE SERVICE'S ACTION CHANGED ITS ANSWER (the coordinator's decision of
19 Dec; `service/CONTRACT-NOTES.md` 13): `cancelAll` cancels 32 orders at
the most and answers `{ cancelled, more }`. A person with more than 32
orders in a market must be told that some are still open and that the
same press takes the next ones.

THE HOST HANDS A PLUGIN NO ACTION'S ANSWER: a transaction that was applied
answers its id and its block (`psibase_client_plugin::host::Applied`) and
nothing an action returned. So the plugin does not have the service's
`more`. What it says instead is its own reading:

- `Receipt.more: Option<bool>`, a trailing optional of the receipt. After
  an APPLIED `cancel_all` the plugin makes ONE read, of ONE row:
  `me { orders(market: M, first: 1) { edges { node { id } } } }`, which
  the query service answers from the index (owner, market, order id).
  `Some(true)`: an order of the person's is open in that market.
  `Some(false)`: none is.
- WHERE THE TWO SAY THE SAME, AND WHERE NOT. In stage 1 every order may
  leave, so "an order of the person's is left there" and the service's
  `more` are one statement. Where an order may be judged and left (stage
  2: a lend order that may not leave now), the service's `more` is false
  for it ("calling again would only meet it again") and this reading is
  true. The stage 2 plugin must not offer the press again on this reading
  alone; that is for whoever builds it, and it is the reason the field is
  worded "orders are still open" and not "call again".
- THE READ IS CAUSED BY THE PERSON'S OWN ACTION AND BY NOTHING ELSE: no
  timer, and no other intent makes it. The client asks every read for the
  block of the user's last transaction or later (`host::read`), so the
  answer is as of the cancel or later.
- NOT SAID IS NOT "NONE". `None`: any other intent; a refusal (the
  service's `nothing done` when the person has no order there); or the
  read could not be had. The orders are cancelled all the same: a failed
  read never turns an applied receipt into a refusal.
- THE PICTURE IS NOT TOUCHED by the read: the person's orders in view
  change by the service's events as before.

THE PAGE (`ui/src/components/account.tsx`, `Orders`): where the receipt
says `more`, the word at the foot is "Orders cancelled, more are still
open", and beside the button stands "More orders are still open. Press
Cancel all again.", with the button there even when one order is left
(it is otherwise offered from two). The note is said of that market only,
goes with the next answer that says none is left (before the list has
moved: the receipt is ahead of the event), goes when the orders it was
said of are gone, and an order placed after does not bring it back.

THE TERMINAL VIEW (`cli-view/src/model.rs`; added after this note, in its
own commit): key `C` on the Orders screen, beside `c`, for the market of
the order chosen; offered from two orders of the person's there, or while
the note stands. THE KEY ASKS, because one letter's case beside `c` must
not cancel a market's orders by a slip: "Cancel all your orders in
<pair>?", Enter sends, any other key keeps them and does nothing else
(Esc does not leave the view, `c` does not cancel the order chosen). The
second press asks as the first did. The words when it is applied are the
page's; the note is "More orders are still open. Press C again.", under
the page's rule (that market only; it goes with a receipt that says none
is left, before the list has moved, and when the orders it was said of
are gone; an order placed after does not bring it back; another action's
receipt does not take it away).

TESTS. `tests/intents.rs`: 33 orders, then one, then none (with an order
of the person's in another market and another person's in this one, which
are not "more"); exactly 32; no other intent's receipt says it; a failed
read. The join (`tests/src/join/fold.rs`,
`every_intents_bytes_are_accepted_by_the_service_and_do_what_the_intent_means`)
holds the same two answers on the tester, where the REAL query service
answers the read. The page: `ui/src/app.test.tsx` (two tests named
"Cancel all ..."), `hooks-live.test.ts`, `hooks-dummy.test.ts`. The
terminal: `cli-view/tests/screen.rs`,
`cancel_all_is_asked_first_and_only_enter_sends_it` and
`a_cancel_all_that_leaves_orders_open_says_so_and_the_same_key_takes_the_rest`
(eighteen planted in the view's model alone, each red and put back). Planted
in the implementation alone, one at a time, each red and put back: nine
in the plugin, thirteen in the page, and two on the tester (a query that
names a field the service has not, which the mock refuses as well, and
`more` always false).

## 13. The product a pool keeps (point 6, 2026-12-20)

Since point 6 the service prices every pool leg from a product the pool
KEEPS (`PoolRow.k`: `base * quote` as they stood when the market was made
or its shares last changed; a trade does not change it). The previews
(`quote`, `entry`, the reach) are the model's arithmetic on the picture,
so the picture has to hold that product too, and NO EVENT CARRIES IT.

- AT THE LOAD it is read: the market query asks
  `pool { base quote feeBase feeQuote shares product }` (`wire.rs`,
  `MARKET`; `product` is a number of up to 128 bits, as text), for the
  list's rows and for the open market alike.
- BY THE EVENTS it is kept by the service's own rule: a `poolChanged`
  whose `shares` differ from the picture's sets it to that event's
  `base * quote`; any other `poolChanged` leaves it (`picture.rs`,
  `MarketP::pool`). An entry always mints a share or is refused, an exit
  of no shares is refused, and one action sends one `poolChanged` for a
  market, so "the shares changed" is exactly "the service set it again".
  A market made while the picture stands begins at shares 0, so its first
  `poolChanged` sets it.
- THE PLUGIN'S OWN ANSWERS DO NOT CARRY IT (plugin.schema's `Pool` is as
  it was). The page needs it for nothing it shows: the previews are the
  plugin's. The depth chart's pool curve is drawn from `base * quote` of
  the reserves, which is the kept product or a few atoms over it (what
  the legs since rounded): an estimate, as that curve always was.
- THE FEE in the previews is the service's new one
  (`ceil(a * ppm / (10^6 - ppm))`) with no change here: it is the
  model's function.

TESTS. `tests/stream.rs`: the comparison of the picture with a fresh read
(`tests/common/mod.rs`, `agrees`) now compares the product too, for every
row of the list and for the open market, after each of 700 blocks of
takes, orders, entries and exits; the join's fold holds the same against
the real query service on the tester. `tests/page.rs`: the previews in
the page's fixture are the new figures. Planted in the implementation
alone, each red and put back: the product never set by an event (step
12, after the first entry: `the kept product of market 2: 50000000000000
!= 50118197699059`); set by every event (step 0, after the first trade);
taken from the reserves at the load, in the plugin and in the mock's
answer (the page's fixture: the previews move).

## 14. The least take is said; a market order is held by it alone (2026-12-20)

The coordinator's two answers to the report of the least take (service
`05290ce545`; `service/CONTRACT-NOTES.md`, "(b) The least take"). Both are
of the plugin's answer, the page and the terminal: no rule of the service
changed, and nothing of `service/` but one sentence of its notes. The
QUERY service (`ex+1`) says the same figure in its own `quote`, so that the
two quotes still say the same of every field (point 3 below).

1. THE FIGURE IS SAID. `Quote` has one more field, at its end:
   `least_take` (`leastTake` in the published schema): the least a MARKET
   order on that side must hand over, its fee with it, in atoms of the
   token it pays with (a buy: the quote token; a sell: the base token).
   It is the service's `min(max(1, minTake), 10^precision)`, worked out by
   the model's own function (`ex_model::math::least_take`) from the two
   figures the open market's picture keeps (`Open.min_take`, kept by
   `configChanged`; `Open.qp`). It is of the market and the side, so every
   quote with a side says it, a limit order's too (which is not held by
   it). A quote refused for another reason says it as well; `bad side` and
   `no market` say 0.
2. A MARKET ORDER IS HELD BY THE LEAST TAKE ALONE. `Quote.minimum` (N5, one
   grid position at the price) is the LIMIT order's. The form held a
   market order to it as well, at its worst price, which the service never
   did: on a base token of 8 places that minimum is some 0.001 to 0.002 of
   a token where the service takes 0.0001. Now:
   - the page (`ui/src/components/form.tsx`): a take (`type === "market"`
     on the Spot account) is refused by the form exactly where the quote
     says `order too small`, in the words "Minimum 0.0001 BTC" (a sell;
     the base token) or "Minimum 1 USD" (a buy; the quote token), while
     the amount is typed and on a press, which sends nothing. A limit
     order keeps "Minimum 0.001224 BTC at this price". (A market order on
     the Margin account goes as a limit order, plugin.schema's `take` has
     no mode, and stays held as one. Stage 2 is not open.)
   - the terminal (`cli-view/src/model.rs`, `refused_words`): the same
     words, in the form's line and on Enter. Before this the terminal said
     "Amount too small" for either kind and never said the limit order's
     minimum, which it had read all along; it says that one now too
     ("Minimum 0.002 issuer.#1 at this price").
   - the dummy hooks say the same figure (`hooks-dummy.ts`; the option
     `minTake`), and refuse by the figure they say.

3. THE SERVICE'S OWN READ SAYS IT TOO. `ex+1`'s `quote` has the same field
   at its end (`leastTake`, a number; `query-service/src/lib.rs`: the
   service's `math::least_take` of the configuration's figure and the
   precision of the token the side pays with). The join compares the
   plugin's quote with the service's, field by field, by the page's own
   query text (`tests/src/join/fold.rs`,
   `the_services_quote_and_the_plugins_own_say_the_same`): with the field
   in the page's query and not in the service's answer that test was red
   (the first run of the suites for this commit). Now the figure the
   plugin says is held against the service's on the tester's chain, for
   twelve orders.

WHAT THE FIGURE IS NOT: the least AMOUNT to type. It is of what is handed
over, and the fee is on top of the amount: a sale of 0.0000997 BTC at a fee
of 0.3 % hands over 0.0001 and is taken. And it is measured by the FILL: an
amount over the figure that fills only in part (its worst price, the level
limit) can still be under it, and is then said the same words.

FILES WRITTEN AGAIN by their own tests (`PSIO_WRITE_FIXTURES=1`):
`api/schema.bin`, `api/schema.graphql` (the field and its description),
`ui/src/queries/answers.fixture.json` (the quote's request and answer).
The schema test first, then the page's: the page's queries are prepared
against the file the first one writes.

TESTS. `tests/intents.rs`,
`a_take_under_the_chains_least_is_refused_as_it_is_typed_and_the_figure_follows_its_event`:
the figure at the chain's own (1), then 10,000 by the event for a sale
(base, four places) and 100 for a purchase (quote, two places: one whole
token). `cli-view/tests/screen.rs`,
`an_amount_too_small_is_said_with_what_is_enough_and_is_not_sent`: a
market sale, a market purchase and a limit order, each said with its
figure and none asked of the plugin; then the limit order of an amount the
market would not take is placed, and a market sale of one whole token is
taken. The page: `app.test.tsx` (0.0005 BTC: a limit order says its
minimum, the market order is sold; 0.00005 BTC: "Minimum 0.0001 BTC", a
press sends nothing; a purchase under a dollar: "Minimum 1 USD"; the
two-token test: "Minimum 0.0001 BTC" for 3 PSI), `hooks-dummy.test.ts`
(the figure by side, by the option, held to one whole token, and at no
figure one atom), `hooks-live.test.ts` (the page reads both figures of the
plugin's answer as whole numbers of atoms). The service's side, on the
tester: `direct::the_least_take_is_the_configurations_held_to_one_whole_token`
(the read's `leastTake`: 10,000 for a sell and 100 for a buy on tokens of 8
and 2 places; 50 and 50 once `ex` sets 50) and the join's comparison.

RED FIRST: the page's new test, before the form changed, at the market
sale of 0.0005 BTC: `expected 'Minimum 0.001227 BTC at this price' to be
''`.

PLANTED in the implementation alone, each run by itself, each put back
byte for byte, each red (26):
- the query service (2): the other token's precision (the direct test: a
  sell says 100 and a buy 10,000; and the join: the two quotes part); the
  default where the configuration says otherwise (10,000 and 100 where 50
  and 50 are set).
- the plugin's preview (3): the other token's precision (a sale says 100,
  not 10,000); the default where the chain says otherwise (10,000, not 1);
  the figure not held to one whole token (a purchase says 10,000, not 100).
- the terminal (8): a sale read with the quote's places; a purchase read
  with the base's; the two tokens' names crossed; a purchase said with no
  figure; a market order said the limit order's minimum; the figure not
  kept from the answer; the limit order's minimum not said; a too-small
  order sent all the same.
- the form (8): a market order held by the limit order's minimum (the
  form as it was); held by it only while typed; only on the press; the
  figure read with the other token's places ("Minimum 1 BTC"); the other
  side's token named; the press saying no figure; the typed line saying no
  figure; a limit order said the least take.
- the dummy (3): the other token's precision; the default where the option
  says otherwise; not held to one whole token.
- the page's reading of the plugin (2): the figure read as a small number
  (not a whole number of atoms of any size); the page's query not asking
  it.

NOT RUN for this: any walk, in a browser or on a chain (the walks come at
the end of point 6; the mock walk has no market order under either
minimum). The page shown to people (`ui/mock-dist`) is not built again.

## 15. Shown = paid: "to collect" is what a claim pays (2026-12-20)

The coordinator's ruling: a person is not shown 316.12 where 316.13
arrives. The rule and the event: `service/CONTRACT-NOTES.md`, "Shown =
paid". What the plugin has of it:

- NO SHAPE OF THE PLUGIN CHANGED (`api/schema.bin` is as it was). An
  order's `claimable`, a balance's `claimable` and the terminal's "to
  collect" say another figure where an order is alone in its generation:
  what its claim or cancel pays.
- THE EVENT. `wire::LevelChanged` reads the two fields at its end, `due`
  and `n`; `picture::Ev::LevelChanged` carries them.
- THE RULE (`MyOrder::follow`, live.md section 3): `earned` is `due` when
  `n` is 1, else `floor(s * (acc - acc0) / 2^64)`. Nothing is guessed: every
  action that moves `due` or `n` sends the generation's `levelChanged`, a
  claim in an open generation too. The book (`Open`) does not use them.
- THE LOAD. The person's orders are read with `claimable` as the query
  service says it, which is the same figure (`rules::order_pays`).
- A CLAIM THAT CHANGES NOTHING OF THE ORDER. An order alone in an open
  generation that stands at its level's `acc` (paid by its shares while
  it shared the level) can collect what the others' rounding left of
  `due`. Its claim sends ONE event, the generation's `levelChanged` with
  `due` 0, and no `orderChanged`. So what tells her view that the claim
  went through is (1) that event: `follow` gives 0 to collect, and (2)
  her balance: the wallet's live row of what the exchange holds for her
  is higher by what was paid. (And the receipt of her own press, as for
  any action.) `tests/stream.rs`
  `a_lone_order_paid_up_is_shown_the_atom_left_and_its_claim_is_heard_from_the_level_alone`:
  alice 4,000,001 and bob 6,000,000 at 2.5; carol buys 9,999,900 for
  24,999,750; by shares bob 14,999,848 and alice 9,999,901, an atom under;
  both claim, bob cancels; her order and her quote balance say 1 to
  collect; her claim sends the level's event alone; then 0 and 0, her
  exchange balance one higher, the order otherwise as it was, a second
  claim `nothing done`, nothing read.
- TESTS THAT MOVED. `tests/stream.rs`, the stream of 700 blocks, was RED
  FIRST with only the mock answering what a claim pays (step 102: `earned:
  4207` held, 4208 read). `tests/intents.rs`: the two maker tests compare
  what is shown with `order_pays`. The terminal view's `tests/screen.rs`:
  the row's figure IS the payout's (316.13 and 316.13; they were held apart
  as 316.12 and 316.13). `ui/src/queries/answers.fixture.json`: one figure,
  92,286 where 92,285.
- THE MOCK (`mock-backends`): `orders.claimable` is `Model::order_pays`;
  its `levelChanged` record has the two fields.
- THE PAGE'S DUMMY already paid what it showed (it keeps one figure an
  order and pays that): not changed.
- PLANTED, each run alone and put back, each red unless said:
  - the picture going by shares always: the stream (4207 where 4208), the
    new test (0 shown where 1), the terminal's row against the claim
    (31,612 where 31,613);
  - "alone" taken for "with one other" (`n <= 2`), and the wire saying one
    order always: an order that shares its level shows all the level is
    due (99,227 where 62,016; 88,286 where 31,921);
  - the wire dropping `due`: 0 shown where 1, where 4,208;
  - a paid order keeping the figure it held: 62,016 after the claim where 0;
  - the mock answering the figure by shares; the mock's event saying
    nothing due: the stream and the new test.
  - NOT RED, and why it is left: the figures kept for an order PLACED in
    the block being heard (`Mine.recent`) with `due` and `n` set to 0. An
    order just placed has nothing to collect whichever way it is worked
    out (alone in a new generation: `due` is 0; joining one: it stands at
    `acc`), so no answer can differ. The figures are kept as the event
    says them.

NOT RUN for this: any walk in a browser (the walks come at the end of
point 6). The page shown to people (`ui/mock-dist`) is not built again.

## 16. A pool entered or left is a line (2026-12-20)

Ordered by the coordinator (20 Dec): the plugin produces `Entry.what`
ENTER and EXIT (the dummy has always logged them; the shape already named
them). Nothing of the published shape changed but two descriptions
(`Entry`, `history`: `api/schema.graphql`; `api/schema.bin` is byte for
byte what it was).

- READ FROM `me.history` like a trade and a payout: `ex+1` answers the
  kinds `ENTERED` and `EXITED` (`wire::lines` takes the four kinds and
  refuses any other, as before; `history::Kind`).
- THE LINE AS A VIEW IS GIVEN IT (`history::entry`): `what` ENTER or EXIT;
  `market`; `base`, `quote`: what was paid into the pool for the shares
  (an entry) or out of it for them (an exit), null where nothing; `token`,
  `amount`: the base where there is some, else the quote (as a payout);
  `incoming`: FALSE for an entry (it came out of the exchange balance),
  true for an exit; `side`, `order`, `fee`, `avg` null.
- AN ENTRY THAT CONVERTS IS ONE LINE, the entry's, with what went into the
  pool after the conversion: no FILL beside it, no fee, no price. The
  conversion is a trade of the market (on the tape and in the candles);
  what it cost the person is in the entry's own answer and preview
  (`sold`, `bought`, `fee`), not in the history. So the line of an entry
  with one token says about half of what was given, and the other token
  beside it: the service's choice, flagged to the coordinator
  (service/CONTRACT-NOTES.md, "A pool entered or left is a line").
- THE CREATION OF A MARKET is its pool's first entry: an ENTER line of the
  maker with the two amounts put in (the service's second flagged choice).
- THE VIEWS. The page had the row already (`components/account.tsx`:
  "Enter pool", "Exit pool", both amounts joined by "+"); the dummy now
  logs the line in the plugin's form (`base`, `quote`, `incoming` false
  for an entry). The terminal draws both tokens, the second on a line of
  its own under the first, signed − for an entry and + for an exit.
- TESTS, each red under the planted faults named:
  `tests/history.rs::a_pool_entered_or_left_is_a_line_of_what_was_pooled`
  (an entry in proportion, an entry with base alone that converts, an
  exit: the mock's entry line saying what was given; its exit's tokens
  swapped; an entry answered as a payout; the mock leaving the trade's
  line for an entry that converted; the wire taking an exit for an entry;
  an entry said to come in; an entry called a payout; an exit said to go
  out); the terminal's
  `the_pool_is_entered_with_the_shares_the_preview_says_and_left_by_shares`
  (one token shown of a pool line; an entry signed +); the dummy's three
  pool tests and the page's "a pool entered or left is a line of the
  history" (the dummy's entry said to come in; its line saying one token;
  its creation leaving no line; the page showing one token). Over the
  chain: `tests/src/join/walk.rs` (her creation, entry and exit are lines
  of the service's and of the mock's alike, and the terminal shows two
  "Enter pool" and one "Exit pool").
- THE MOCK'S WALK (`ui/e2e/ex-mock.mjs`, Chromium and Playwright's
  WebKit, wide and narrow, light and dark): after its entry and its exit
  the History tab has an "Enter pool" and an "Exit pool" line, each with
  "<amount> BTC + <amount> USD"; and a sale at the market under the
  exchange's least is told "Minimum 0.0001 BTC" while it is typed, and a
  press sends nothing. Each step is red on a planted build (the page
  showing one token of a pool line; the form saying the other token's
  least), built to another folder than the one shown to people.
- NOT TESTED: an entry or an exit made on another device is read like a
  trade made there (by the wallet's word that a balance moved, or her
  orders' event): the same path as a FILL's, held for FILL by section 4's
  tests, not played again for a pool line.

## 17. An answer is its own query's (the page, 2026-12-20)

- MET BY THE WALK ON A NODE (head 9a13cbc66c, the first run of
  `ui/e2e/ex-walk.mjs` there): the New market sheet, opened a second time,
  said for a moment what the wallet and the exchange held when it was
  first opened (1,000,001,000,600 aurum and 5,000 argent, where the first
  market and a deposit had since left 1,000,000,000,600 and 4,990). A
  picture taken a moment later shows the right figures: the plugin's
  answer was never wrong.
- THE CAUSE was the page's own (`ui/src/lib/use.ts`, `useLive`): the hook
  kept the last answer of a query it had stopped, and showed it again
  when the same query was opened again, until the new answer came. The
  wallet's list of tokens (`walletTokens`) is the one query the page
  opens and stops by itself (it is asked while the New market sheet is
  up, and not otherwise); every query of a person is stopped and opened
  again when they sign out and in.
- THE MEND: a stopped query has no answer. The hook forgets the answer
  when it stops the query, and drops what a stopped query hands over
  late. Until its own answer comes the sheet draws from the Balances
  rows, which are live. No query, no plugin code and no shape changed.
- WHY NO TEST SAW IT: the dummy hooks answer at the moment they are
  asked, so there is no moment between. The new test's source answers
  when it is told to, as a node does.
- THE TEST (`ui/src/lib/use.test.tsx`, two cases), red under each of:
  the hook keeping a stopped query's answer; a stopped query's late
  answer taken; the answer of a query of another name shown (for one
  render: the test keeps every render).
- NOT TESTED in a browser by itself: the node walk's step that met it
  reads the sheet at once after it opens, and is the check there.

## 18. One question to the wallet for the two payments of a market (2026-12-21)

- WHY. A market whose first liquidity came from the wallet in both
  tokens asked the wallet twice, one payment after the other; the second
  question, coming at once after the first, is where Home offers to
  block the app (10.1). The wallet now takes a list
  (`tokens_client_api`, `request_payments(tx, payments, back)`: one
  question to the person for all its lines, one answer, every line's
  transfer added to the transaction in the order given, or none).
- THE RULE (`src/lib.rs`, `through_wallet`). A transaction of this
  plugin's asks the wallet ONCE, whatever it pays: its ONE payment by
  `request_payment` (which alone can ask for a standing permission
  beside it: a deposit's), MORE THAN ONE by `request_payments`, every
  payment in the steps' own order. There is no third way: a list is
  never asked a payment at a time, and nothing falls back from the list
  to single questions.
- A STANDING PERMISSION IS ASKED BESIDE ONE PAYMENT ALONE
  (`standing_asked`). The wallet's list cannot ask for one, and one that
  was asked for is not dropped unsaid: a transaction of more than one
  payment in which a payment asks for a standing permission is refused
  whole, before the wallet is asked anything and before a transaction is
  opened, in words that name that payment's token ("the payment of token
  2 cannot ask for a standing permission: it is one of 2 payments asked
  of the wallet together, and a standing permission is asked beside one
  payment alone"). Refused, not made impossible by type: the word is the
  payment step's own (`Step::Pay`), which stays as it is. `through_wallet`
  takes its one answer from that function and reads no step's word
  again. No intent makes such a transaction today: a deposit is one
  payment, and a market's payments ask for none.
- THE TRANSACTION'S ORDER. The plugin's actions that stand before a
  transfer (each token's `ex.open`: the row the transfer pays into; the
  chain refuses a transfer into a row that is not open, `NotOpen`) are
  added before the one call; then the wallet adds the transfers; then
  the plugin's actions after the last transfer (`createMarket`). For a
  market that lacks both: `open(base)`, `open(quote)`, the base's
  transfer, the quote's, `createMarket`. (Before: open, transfer, open,
  transfer, `createMarket`.)
- WHICH PRESSES ASKED TWICE: `create_market` alone, where both tokens
  lack. Read, not guessed: the wallet's plugin is asked for a payment in
  `through_wallet` and nowhere else, and its callers are `deposit` and
  `withdraw` (one payment each) and `create_market`. `request_read` is
  the read grant, no payment. Every other intent that sends
  (`place_limit`, `take`, `cancel`, `cancel_all`, `claim`, `enter_pool`,
  `exit_pool`, and what the plugin sends by itself) sends the exchange's
  own actions (`submit`) and asks the wallet nothing. The margin intents
  are not built in this tree: whoever builds them looks again.
- THE SAME LIST WHEN ASKED AGAIN. The wallet keeps one request for a
  list and finds it by equal lines in equal order. The list is the
  press's arguments and what the exchange balance holds of each token,
  base first, and nothing else (no clock, no counter), so the same press
  with the same figures held is the same list byte for byte.
- THE TWO BOUNDS OF A LINE ARE THE EXCHANGE'S TO KEEP BEFORE THE CALL
  (`payment_line`, `MEMO_BYTES` = 80, `AMOUNT_BYTES` = 40: the bounds of
  the wallet's declared `Payment`). The wallet unpacks a list before any
  of its code runs, so a memo or an amount text over its bound fails
  there in the packing's words, which name no line. Refused here, before
  a transaction is opened and before the wallet is asked, the words say
  which token's payment and what of it is too long. Every line is built
  by that one function, a single payment's too. THE LONGEST AMOUNT THERE
  IS has 21 bytes (the most units, 18446744073709551615, at the 8 places
  that are the most the token service gives a token:
  `Tokens/core/src/lib.rs`, `MAX_PRECISION`, held at `create`), so no
  payment of a real token meets the amount's bound; the exchange does
  not lean on that, the places being what the wallet says. This plugin's
  memos are "deposit" and "withdraw".
- WHAT THE PAGE SHOWS is what it showed for one payment: declined is the
  receipt "declined"; the wallet's `needs-user` ends the intent's call in
  that failure as the wallet said it, with the wallet's id of its ONE
  request for the list; any other refusal of the wallet's is the
  receipt's words. In each the transaction is dropped. The page's dummy
  hooks play no wallet (what is asked is taken as allowed) and no text of
  the page speaks of two questions: nothing of `ui/` changed.
- THE PLAYED WALLET (`tests/common/mod.rs`, `wallet_answer`) answers
  `request_payments` as the real one does
  (`Tokens/client-plugin/src/plugin.rs`, `request_payments` and
  `payments_asked`): refused whole when it does not unpack
  (`request_payments: bad arguments: ...`), names no line or more than
  8, a line one payment's rules refuse ("payment <k>: ..."), or one
  movement twice; ONE record and one id for the list, found again by
  equal lines in equal order; allowed, every line's transfer in order;
  standing permissions answer only when they cover every line. A list
  cannot ask for a standing permission.
- THE TESTS (`tests/intents.rs`; each for a person signed in by a name
  that reads as written and by one whose number does not give it back,
  the wallet's addresses compared by their accounts' numbers), each red
  under a planted fault of the plugin's with the interface as it is:
  - `a_market_that_lacks_both_tokens_asks_the_wallet_once_for_the_two_and_is_one_transaction`
    and `the_first_market_is_one_transaction_...`: red when the list is
    asked a payment at a time; its lines quote first; the two `open`s
    not in their order; a row opened after its transfer; the market made
    before the transfers; no place to return to; the person named by the
    `#` text of their number (red for the hashed name alone).
  - `a_first_market_whose_payments_are_declined_moves_nothing_...`: red
    when the wallet's `needs-user` is made a refusal or loses the
    wallet's id; when its failure leaves the transaction open; when the
    person's no is taken as a yes; when a declined transaction is left
    open.
  - `a_market_asked_again_asks_the_same_list_byte_for_byte_...`: red
    when every second asking is another list.
  - `a_market_that_lacks_one_token_asks_for_that_payment_alone_and_one_that_lacks_none_asks_nobody`:
    red when one payment is asked as a list of one; when what the
    exchange balance holds is not counted; when a market that lacks
    nothing still goes to the wallet.
  - `the_wallets_refusal_of_a_list_is_the_receipts_words_...`: red when
    the wallet's refusal ends the call in a failure, or leaves the
    transaction open.
  - `a_payments_memo_over_the_wallets_bound_...`: red when a memo at the
    bound is refused; the bound is 81; it counts letters, not bytes; it
    is not kept. `a_payments_amount_text_over_the_wallets_bound_...`: red
    when the bound is 20 or 41, refuses an amount at it, or is not kept.
    (The wallet's own bound is read from its declared `Payment` through
    the library in both: a line of that many bytes unpacks, one more
    does not.)
  - `a_standing_permission_asked_among_several_payments_is_refused_naming_its_token`
    (on `standing_asked`; no person is in it): red when the check is
    taken out; when a list is refused whether or not a payment of it
    asks; when one payment's standing permission is not asked; when the
    refusal names another payment's token. That `through_wallet` uses
    the answer: `a_deposit_is_one_transaction_...`, red when it does not.
- NOT TESTED, NOT RUN: a node and a browser. The wallet's own page for a
  list, and whether Home still offers to block after one question, are
  not seen here. `ui/e2e/ex-walk.mjs` still expects the two pages of
  before at its first market (`asked.length === 2`, one "Move ..."
  sentence a page) and fails there until it is walked again and follows.
  The chain tests under psitest (`tests/src/join`), which play the same
  wallet, were not run with this. The memo's bound is held on
  `payment_line` alone: no intent of this plugin can give a memo of its
  own. The standing rule's refusal is held on `standing_asked` alone: no
  intent can make a transaction that meets it, so no test sees
  `through_wallet` give that refusal as a receipt. What the played wallet does not reproduce of a line: the real
  one's refusals, in its words, of an amount that is not one of the
  token's (`units_of`) and of a memo (`memo`). The played one takes any
  memo that unpacks, and stops the test at an amount that is not written
  with the token's places.
