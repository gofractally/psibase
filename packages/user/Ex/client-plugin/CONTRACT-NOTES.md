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
| 13 | `Receipt`: `NEEDS_USER`, `ask` | plugin.schema has the plugin ANSWER `NEEDS_USER` with the wallet's page in `ask`. The real hosts do not work so (8, point 3): the plugin's own call must END in the wallet's `needs-user` failure for a host to take the person to the wallet. So the plugin passes that failure up as the wallet said it (`lib.rs::wallet_said`), and `NEEDS_USER` and `ask` are GONE from the plugin's receipt (`state` is APPLIED or REFUSED; since 24, COLLECTED too). The page's hooks keep a `NEEDS_USER` of their own, made from the library's `needsUser` (the wallet's sentence, and the hop its ONE button hands to `plugin.proceed`); the terminal view says the wallet's sentence. No address is built and no id is read on the page. |
| 14 | Margin (part 2) | Section 18: `marginMarket`, `positions`, `marginMove`; `Order.mode`, `cancelRepays`, `claimRepays`; `Quote.surcharge`, `refusal`, `margin`; `take` has a `mode` (14's remark that it has none is of before); `Receipt.kind`; `Entry.mode`, `borrowed`, `repaid`, `interest`, `to` and the lines BORROW and MOVE; the margin level, `Owes.level` and the two quotes' `levelAfter`. `rateHistory` and `RatePoint` are GONE. The forced-cover price is null until a read of the service says it. |
| 15 | A market's short names | Section 19: `create_market` has two more arguments, last and optional (`base_name`, `quote_name`); `Market.baseName`, `quoteName` ("" where none); the refusal kind BAD_NAME. |
| 16 | Forced covers on the tape | Section 22.6: `Trade.cover` (Boolean, the last field): true, the row of `trades` is a forced cover's. |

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

- THE PERSON'S SWITCH DECIDES, FOR EVERY RECORD OF THE DEVICE, AT THE
  MOMENT EACH IS REACHED (2026-12-26). It is the host's "Background
  transactions" for this app, for who is signed in, on this device: the
  HOST'S record, which the plugin asks for (`host::background()`) and never
  writes. The plugin keeps the last answer (`World::background`) and
  `autoPermission` says it. It asks where the device's records are read, in
  a view's call (`tick`, `allow_auto`), where the person places what is
  told by it (the entry "THE SWITCH CHANGED WHILE THE APP IS OPEN" below),
  and AT THE MOMENT SOMETHING WOULD BE
  SENT BY ITSELF: an armed stop's price reached, at a change of the pool or
  where its market's picture becomes live (`auto::reached_armed`, then
  `auto::fire` with the answer), an order's time come (`lib.rs::due`).
  Never on a timer: the person changes the switch in the host's settings,
  of which no plugin is told, so the plugin learns it where it needs it.
  - ON: as below. What a record permits is sent by itself.
  - OFF (or never asked, or the call failed: a failure is not a yes):
    NOTHING is sent by itself, IN A VIEW'S CALL EITHER. A host signs
    `submit_under` in a view's call on the plugin's word, so the plugin is
    the one that keeps to the switch there. A stop of this device whose
    record is `ARMED` is said as `ASK` (`auto::said_state`), and the
    person's press sends it (`auto::press` takes what the view was told
    asks). An order with a time says `ASK` before it and `DUE` at it, and
    its row asks.
  - THE RECORD IS NOT CHANGED BY THE SWITCH: on again, an armed stop is
    armed again and a permitted cancel is sent at the next look. A stop of
    ANOTHER device is said as recorded: that device's switch is its own.
  - A stop the person PRESSED while the switch was off, whose take did not
    do it (refused, a collection only, not sent), WAITS AGAIN AS ITS RECORD
    WAS: `ARMED` (`auto::By::Press { armed }`, `auto::heard`). It is a
    waiting stop like any other: with the switch on it goes by itself when
    reached again. WHAT BOUNDS IT IS WHAT BOUNDS EVERY STOP: the sends in
    all (`StopRec::sends`, `AUTO_SENDS_MOST`), THE PERSON'S PRESSES COUNTED
    AMONG THEM (a press is counted before it leaves, as every send; one of
    which nothing left the device is not). When that many were sent it
    `ASK`s. A press is never held back by the count. A stop whose record
    asked when it was pressed asks again, as before.
  - THE ONE QUESTION is the intent `allow_auto() -> bool`:
    `host::background_ask(auto::REASON)` inside the view's call, which the
    person's press makes; never at a view's opening, never by the plugin.
    The question is the host's own, with the exchange's purposes set apart
    (`auto::REASON`, the one place those words stand). True: on now. False:
    not on, whatever the reason (said no now or earlier, closed, the host
    could not ask): the plugin cannot tell these apart and says none.
    ALLOWED, WHAT IS ALREADY DUE GOES IN THAT SAME PRESS: an order past its
    time is cancelled, and an armed stop whose price the pool has reached,
    as the LIVE picture holds the pool (its last change heard), is sent. It
    is not left for the pool's next change. A market that is not held, or
    held and not live, is not acted on, as everywhere. ONE WINDOW IS
    ACCEPTED: until the host library notices a connection gone quiet, the
    picture says live and its pool is older than a block; a stop past its
    price by that pool is sent in the press, within its worst price. (A
    view draws "Stop reached" from the same held pool: the press acts on
    what the person sees.)
  - AN ARMED STOP IS LOOKED AT AT THE MOMENT THIS DEVICE BEGINS TO WATCH IT
    WITH A LIVE PICTURE (2026-12-26), exactly as at a change of the pool.
    ONE FUNCTION finds a stop past its price (`lib.rs::look`: noted; then
    `send_reached`: the host asked at that moment, `auto::fire`), and it is
    called at each such moment:
    - a `poolChanged` of the market arrived;
    - THE MARKET'S PICTURE BECAME LIVE (the app's opening, a market opened
      later, a connection that came back);
    - THE PERSON PLACED THE STOP in a market that is live already (the
      usual case: the form is on the market's page): switch on, its take
      leaves IN THE PLACING CALL, within its worst price; off, the row asks
      at once. A stop that is already past its price is NOT refused;
    - THE DEVICE'S RECORDS WERE READ while the market is live already
      (another person signed in on the app as it runs, and a view shows
      their market, so no new answer comes for it). Followed up on its own,
      as after a change of the pool: whoever asked for the records does not
      wait for a take;
    - the person allowed sending by itself (`allow_auto`, above).
    So a stop past its price is never left for the pool's next change. A
    market that is not held, or held and not live, is not acted on, and the
    host is not asked.
    LIVE IS: THE NODE FOLLOWS THE MARKET AND A BLOCK HAS FOLLOWED THE ANSWER
    THAT MADE THE PICTURE (`picture::Open::live`, `awaits_block`). At the
    answer itself nothing is looked at: until a block follows, `followed`
    is the host library's word alone, and a node that answers and does not
    follow ends the stream right after its answer (what is held then is a
    snapshot, and no stop goes by it). So becoming live costs one block at
    the most, and the look there goes by the pool AS OF THE BLOCK JUST
    HEARD, as a change of the pool does. Every answer makes the market anew
    (the one subscription is opened anew whenever a part is added), so that
    look is made again after each; a stop that is `SENT` is not armed and
    is not sent again by it. THE WINDOW ACCEPTED FOR THE PRESS (above) holds
    for the placing call and for the records read as well: they go by the
    pool as the live picture holds it, which is older than a block where a
    connection has gone quiet and the host library has not yet noticed.
  - There is no branch for a host without the call: the plugin imports it.
- THE DEVICE'S RECORDS ARE READ AT THE `login` WORD, VIEW OR NO VIEW
  (2026-12-26). What the plugin promised for later (an order's cancel at
  its time, an armed stop's take at its price) it does from what it holds
  in memory, read from the device's records (`lib.rs::restore`). The
  `login` handler empties that memory where the word names another account
  than the one held, and any caller reaches it: the host's own word of who
  is signed in, and a `login` request of another app's plugin. THE FAULT:
  the records were read back only by the next evaluation of a live query.
  With a view's query open one came soon enough; with none open nothing
  read them, and an order's time or an armed stop's price passed with
  nothing sent. NOW the handler reads them itself, after it emptied the
  memory and before its announce.
  - FOR WHO IS SIGNED IN AS THE RUNTIME HAS IT (`names::me()`, which the
    host's own word alone sets), not for whom the word names: a word of
    another app that names somebody else, or nobody, while the person is
    signed in has THEIR records read back. With nobody signed in nothing
    is read: there is nothing to watch.
  - A READ THAT FAILS DOES NOT FAIL THE WORD: it is answered, the records
    stay unread, and the next query or intent reads them, as before.
  - WHAT CHANGES FOR A PERSON: the switch is first asked at the sign-in
    word instead of at the first query (both are the app's opening). And an
    overdue cancel that the host did not send at the opening leaves at the
    page's first call instead of its second: the picture of the person's
    orders is asked for at the word, so the first call already finds the
    row due (where that picture is late, the first call finds nothing yet
    and the next one sends it, as before).
  - WHAT A VIEW'S OPEN QUERIES ARE TOLD at another app's word that names
    another account: the orders' view nothing; the stops' view twice, the
    stop armed and for that moment not watched (its market's picture was
    let go with the memory), then watched again.
  - NOT CHANGED: any caller still reaches the handler, and a word of
    another app still empties the memory for a moment. Nothing is lost by
    it now. Whether another app's plugin should reach `login` at all is the
    host library's to say.
  - THE SWITCH CHANGED WHILE THE APP IS OPEN: the next entry.
  TESTS (`client-plugin/tests/auto.rs`): the section "a `login` word, and
  what was promised for later" (fourteen: with a view's query open and with
  none; a word of another app naming another account, then the person
  again, nobody; the host's own word there and back; a read that fails;
  what the open queries are told). The tests that say "while the
  switch is off" set the host's switch BEFORE the app opens
  (`opens_with`): set after, it is a switch changed while the app is open.
  The played host can fail a read of the device (`Host::fail_tables`).
  AND IN `client-plugin/tests/live.rs`: a query that comes while the
  opening's reading is out waits for it and says the order's time
  (`a_query_opened_while_the_opening_reads_the_devices_records_waits_for_them`);
  and the older test of a query let go of while IT reads the records now
  has the opening's reading fail first, so that a query is the one that
  reads (its lines are unchanged).
  PLANTS, each shown red at the test's own line and put back:
  - the handler without its read: the six tests with no view open, the
    one of a word naming nobody, and the overdue-cancel test's line that
    the picture of the person's orders is asked for at the opening;
  - the handler SAYING THE RECORDS ARE READ WITHOUT READING THEM (at a
    change of account): the four tests with a view's query open, the test
    of what the open queries are told, and the second half of the test of
    a read that fails. These five are NOT turned red by the handler
    without its read alone (any later evaluation of the open query reads
    the records back), nor by the handler without its announce;
  - reading for whom the word names: the test of a word naming nobody;
    failing the word with the read: the test of a read that fails;
  - no market kept in watch for an armed stop: the test with no word and
    no view (the plugin keeps its own watch);
  - a query going ahead while the records are being read: the new test of
    `live.rs`; a reading that failed said as done: the older one, at its
    first line.
  THE HANDLER'S OWN ANNOUNCE is held by a test of `tests/purse.rs`, not by
  a test of `auto.rs` nor of `live.rs`:
  `another_person_or_nobody_is_not_shown_what_was_in_the_wallet_of_the_person_before`.
- THE SWITCH CHANGED WHILE THE APP IS OPEN (2026-12-26). The person
  changes "Background transactions" in the host's settings, and no plugin
  is told of that: the plugin holds what the host last said
  (`World::background`), and every row is told by it. NOTHING IS EVER SENT
  AGAINST THE SWITCH: at a stop's price and at an order's time the host is
  asked at that moment, whatever the plugin holds. What can be wrong is
  the word on a row ("Armed" over a switch that is off, or the reverse),
  and the word is the promise. So the host is asked (`lib.rs::switch`):
  - where the device's records are read (the app's opening, the `login`
    word);
  - WHERE THE PERSON PLACES WHAT IS TOLD BY IT: `place_stop`, `place_limit`
    with a time, `set_expiry` with a time. Once in the call. The stop and
    the order's time are told from their first moment by the switch as it
    is then, and every other row with them. A stop placed past its price
    goes, or asks, by that same answer: one ask, not two. (An order placed
    with no time, and a time taken off, ask nothing.)
  - in a view's call (`tick`, `allow_auto`);
  - at the moment something would be sent by itself.
  Never on a timer.
  THE LIMIT THAT IS LEFT, for a row that is there already: it goes on
  saying what the host last said until one of those moments. In a view
  that makes no call of its own while it is open (the terminal's), a row
  may say it goes by itself after the switch was turned off elsewhere.
  Nothing is sent against the switch: at its price or its time the row
  asks. A word from the host to a plugin when the switch changes would
  close this; there is none today.
  IN THE PAGE THE LIMIT IS SHORT: the page makes its one call (`tick`)
  when the person comes back to it (`ui/src/lib/back.ts`): the host says
  the page is shown again (another app was in front, or the host's
  settings stood over it, where the switch is changed), the window is
  focused, or the page is shown from the browser's cache. Only while the
  page is shown, and on no timer. Whether the page is shown is the host's
  word (`PageHooks.shown`; the dock's, by the shared library). So a person
  who turns the switch and comes back finds every row true.
  The mock-up plays the limit: `Dummy.switched_unseen` turns the switch at
  the host with the played plugin not told, and the played plugin learns
  it where the real one asks and nowhere else (`ui/src/hooks-dummy.ts`,
  `askHost`: the person's records read, the page's call, a stop placed,
  an order placed with a time, a time set, a stop's price reached at a
  change of its pool; a press that moves no pool asks nothing). Tests:
  `ui/src/lib/back.test.ts`, the two tests of `ui/src/app.test.tsx` that
  begin "the switch turned off while Home's settings stood over the page"
  and "the same at the two other ways back", seven of
  `ui/src/hooks-dummy.test.ts` (those that say "with the plugin not
  told") and one of `ui/src/hooks-live.test.ts` (the dock's word handed
  on).
  TESTS (`client-plugin/tests/auto.rs`), each of the first three with two
  lines (told as asking AT ONCE, with one ask of the host; and at its
  price or its time nothing sent):
  `a_stop_placed_after_the_switch_was_turned_off_asks_at_once_and_is_not_sent_at_its_price`,
  `an_order_placed_with_a_time_after_the_switch_was_turned_off_asks_at_once_and_is_not_cancelled_at_its_time`,
  `a_time_set_after_the_switch_was_turned_off_asks_at_once_and_the_order_is_not_cancelled_at_that_time`,
  `turned_on_after_the_app_opened_what_is_placed_then_is_told_as_going_by_itself_at_once`,
  `switched_off_after_a_stop_and_a_timed_order_were_placed_they_are_said_as_asking_from_the_next_views_call_on`.
  PLANTS, each shown red at the test's own line and put back:
  - a placing that does not ask the host ("placed after off, and said
    Armed"): the first line of each of the three, the test of the reverse,
    and the count of asks in the two older tests of a stop placed past its
    price (while the switch is off; in a market that is held and not live);
  - what is reached, or due, sent whatever the host says ("placed after
    off, and sent anyway"): the second line of each of the three, and the
    first line of the older test of a stop placed past its price while the
    switch is off;
  - the page's call not asking the host: the test of rows placed BEFORE
    the switch was turned off;
  - the placing asking twice: the count in the older test of a stop placed
    past its price while the switch is off;
  - a reached stop sent, and a due order cancelled, by the switch as the
    plugin holds it (the host not asked at the moment): the two older
    tests `the_host_is_asked_for_the_switch_...`.
- NO ORDER AND NO STOP HAS A CHOICE OF ITS OWN IN A VIEW (ruled
  2026-12-26). The record's `auto` stays in the tables (no shape changed),
  and a view writes it TRUE at every placing and every time set: whether
  the thing is then sent by itself is the switch's to say, for all. A
  choice a row at a time, beside a switch that says ARMED or ASK for all,
  flipped unseen with the switch. The words wherever a thing that is sent
  by itself is described: "while Exchange is open on this device" (the
  limit a trader must know: a stop on a familiar exchange fires with the
  app closed, this one does not), and with the switch off "asks at ..." /
  "asks when the price reaches ...".
- THE TERMINAL'S STOPS (`cli-view`, 2026-12-26; the page's words, screen
  for screen):
  - THE FORM. Key `t` goes round a limit order, a market order, a stop. A
    stop has an amount, a trigger price and a worst price, each typed
    (`parsePrice` reads both prices; a stop has no `quote`: its take goes
    at the market as it is when reached). Under them the form says what
    it will do, the line its row says afterwards. Enter: `place_stop` with
    `auto: true`, `at_least` 0. A WORST PRICE ON THE WRONG SIDE OF THE
    TRIGGER (a sell stop's above it, a buy stop's under it) could never
    trade when the stop is reached: said in the form, and Enter places
    nothing. (The page works a stop's worst price out and cannot have the
    case.)
  - ALREADY PAST ITS PRICE AS IT IS TYPED, in a market whose picture is
    live: the form says what the placing does (above: the stop is looked at
    in the placing call). Switch on: "Already reached: sells at once, at
    <worst price> or better". Switch off: "Already reached: sells when you
    press Enter on "Stop reached: sell?"", the row's own words. Where the
    market is not live the form does not say "at once": nothing is looked
    at there.
  - THE ORDERS SCREEN lists the stops under the orders (not the cancelled
    and the dismissed, as the page): market, side, price, amount, state in
    the page's words, and under each row what it does or what became of
    its take (`Stop.collected`, `tx`, `unread`, `unknown`, `here`). The
    cursor goes on from the orders. "Stop reached: sell?" is drawn as the
    page draws it: state `ASK`, this device, the pool at the trigger; THE
    POOL IS THE LIST'S (`markets { pool }`, open on every screen), not the
    open market's own answer, which is as of when its screen was left.
    Keys of a stop's row: Enter (`send_stop`) where it asks and is reached,
    `c` (`cancel_stop`) while it waits ON THIS DEVICE, `d` (`dismiss_stop`)
    where its result is not known. A stop that waits on another device has
    no key, and the last line under its row is "Cancel it on the device
    that placed it".
  - THE ONE QUESTION: key `b`, "Send without asking" (`allow_auto`), in the
    stop form while the switch is off, and on the Orders screen where a row
    asks because it is off (a waiting stop of this device, an order with a
    time). After an ask answered no the key stays and under it stands
    "Change with clpsi background": the plugin cannot tell "Not now", after
    which the host answers with no question, from a question closed.
  - The key that gave or withdrew one order's permission (`a`) is gone,
    and with it the view's use of `set_expiry`.
  TESTS (`cli-view/tests/screen.rs`, the section "the person's switch, and
  stops"; on a chain, `tests/src/join/walk.rs`: an order's time with the
  switch on, and turned off in the host's settings).
- THE PAGE'S STOPS AND THE SWITCH (`ui`, 2026-12-26; the same words, by the
  same rules):
  - ITS OWN FLAG. The Stop order type of the Spot form, and the person's
    stops among the open orders, are behind `Features.stops` and no longer
    behind `stage2` (the mock-up's `stage2` turns it on with the rest).
    The margin form's stop loss and take profit stay behind `margin_stops`;
    only the words of their limit changed.
  - THE SWITCH ON THE PAGE is the live answer `autoPermission`
    (`Page.sends`; not said yet, or nobody signed in: taken as off, and no
    question is offered). By it the page says, before a press:
    - the Spot form's stop: "sells|buys when the price reaches <trigger>
      while Exchange is open on this device", or "asks when the price
      reaches <trigger>";
    - an order's time, in the Spot form, in the Margin form and in the
      sheet of an open order's time: "cancels at <time> while Exchange is
      open on this device", or "asks at <time>".
    The rows say what the plugin says (`Order.auto`, `Stop.state`), which
    goes by the same switch.
  - THE SHEET OF AN ORDER'S TIME has the time and nothing else to choose:
    "At that time: Cancel the order / Ask me" is gone. Every `set_expiry`
    of the page, and every placing, carries `auto: true`.
  - THE ONE QUESTION: the button "Send without asking" (`allow_auto`, at
    its press and nowhere else: not as the page is drawn, not by an
    effect). It stands only while the switch is off: in the stop form,
    beside what the stop will do; BESIDE AN ORDER'S TIME in the Spot form
    and the Margin form, where the form says "asks at <time>" (`#exp-allow`:
    who sets a time expects the order cancelled at it, and the one press
    that makes it so stands where they read that it is not; not before a
    time is chosen); and over the open orders where a row asks BECAUSE of
    the switch (an order with a time, a waiting stop of this device). NOT
    in the sheet of an open order's time: the list under the sheet has the
    button once the time is set. Not with the switch on, where an order of an older
    record without permission asks: the question would change nothing for
    it. Allowed: the plugin says the switch on and the button is drawn no
    more (what was due went in that call, by the plugin; the page sends
    nothing of it). Not allowed (a no, a question closed, a call that
    failed: one answer): the button stays, and from then on "Change in
    Settings › Apps" stands under it wherever it is drawn, as plain words
    (the page has no address of the host's to open). That is remembered
    while the page stands and for that person only: a page opened anew
    shows the button alone until it is pressed again.
  - A STOP'S WORST PRICE ON THE PAGE is its trigger moved by the person's
    tolerance to the side its order trades on. Nothing of it is typed, so
    a worst price on the wrong side of the trigger cannot arise here, and
    the page has nothing to refuse (the terminal, where it is typed, does).
  - ALREADY PAST ITS PRICE AS IT IS TYPED, where the page's picture is live
    (`Stamp.live`): switch on, "Already reached: sells at once, at <worst
    price> or better" (a buy: "buys at once"); switch off, "Already
    reached: sells when you press "Stop reached: sell?"", the words of the
    row's own button. Not live: the plain line, as on the terminal.
  - THE STATE IN ONE WORD, on the page and the terminal alike
    (`ui/src/view.ts::stopStateWord`, the same arm in
    `cli-view/src/model.rs`): "Armed" ONLY where the stop's order goes by
    itself (this device, watched, the switch on); "Waiting" where it will
    ask (the plugin says `ASK`: the switch is off, or the record carries no
    permission), and the line beside it says "asks when the price reaches
    ..."; "Not watching" where this device does not watch it now; "On
    another device"; "Sent", "Done" and "Failed" as before.
  - BEHIND DETAILS the page says of an order's time, and of a stop where
    stops are on, that the app does it "while Exchange is open on this
    device and "Background transactions" is on for it in Settings › Apps
    (off, its row asks then)".
  - ONE NAME FOR THE PLACE where the person changes the switch, wherever
    the page speaks of it: "Settings › Apps"
    (`ui/src/lib/failure.ts::SETTINGS_APPS`). The line under the button
    ("Change in Settings › Apps"), the lines behind Details, and the
    message of a press the host blocked ("Blocked. Allow it in Settings ›
    Apps") are made from that one constant.
  - THE MOCK (`ui/src/hooks-dummy.ts`, `hooks-mock.ts`): `?stops=on` (the
    flag alone; with `?flags=network`, a network's flags and this one);
    `?background=off` (the switch is off as the page is drawn, and at the
    one question the played person allows) or `=no` (they say no, every
    time); `Dummy.switched(on)` plays a change made in the host's settings;
    `?elsewhere=on` (with stops on: one stop more, that waits on another
    device of the person's; as the plugin has it, it is told as that
    device's and as not watched here whatever this device's switch says,
    nothing of it is sent here past its price, and it is not cancelled
    here).
  TESTS (`ui/src/app.test.tsx`: the describe "the Spot stop by its own
  flag, and the person's switch for what is sent without asking", in it the
  two tests of the button beside an order's time, one for each form, and
  the test of its press allowed and answered no; and the three tests of an
  order's time and its sheet; `ui/src/hooks-dummy.test.ts`, in it "a stop
  that waits on another device ..."; `ui/src/lib/failure.test.ts`;
  `ui/src/hooks-live.test.ts`, "the one question ..."; the terminal's
  `a_stop_that_will_ask_says_waiting_and_not_armed`). Each assertion was
  shown red at its own line by a planted fault, and the fault put back.
  WHAT IS NOT BUILT:
  - THE LIVE HOOKS DO NOT SAY `stops` YET (`ui/src/hooks-live.ts`): on a
    network the page has no Stop type until they do.
  - A STOP'S ROW, AND WHETHER IT IS REACHED, ARE READ FROM THE LIST OF
    MARKETS (`markets`, the first hundred), in both views. A stop in a
    market past the first hundred is not listed, and nothing draws it as
    reached: with the switch off no row asks for it. The cure is the
    plugin's: each stop of this device says `reached` itself (the plugin
    watches that market and holds the rule), both views read it, and a
    view's own rule stays only for the form's "already reached as typed".
    Not started.
  - THE WORDS BOTH VIEWS SAY ARE WRITTEN TWICE, once in each view, and are
    held together by a test that reads the page's source text
    (`cli-view/tests/screen.rs::the_words_are_the_pages`). One file both
    views build from, and that test deleted with it: not started.
  - THE WALK ON A NETWORK (`ui/e2e/ex-walk.mjs`, its step of an order's
    time) still expects the cancel to go by itself. With the host's switch
    off, as a new person has it, the row asks: the walk has to press "Send
    without asking" and answer the host's question first. Not changed and
    not run. The mock's walk (`ui/e2e/ex-mock.mjs`) reads the new words
    behind Details and was not run either: no browser was started for this.
- The test-only door (`auto::grant_for_tests`, the `permission` argument of
  the pure rules) is gone.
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
  leaves, the same way. (ONE, but where the exchange accepted it as a
  collection only: WHAT THE ACTION ANSWERED DECIDES, below.)
- USED BY WHAT LEFT THE DEVICE, not by what the host did not send. The
  answer is read by its kind: applied, or refused by the chain, out of fuel,
  outcome unknown, key replaced: USED (the transaction left). Any other
  failure (no view's call to send it in, a locked key, no connection):
  NOTHING LEFT, so the record is put back as it was and the order is marked
  in memory (`World::unsent`); the plugin does not ask the host again of its
  own accord, and the next view's call (`tick`) sends the ONE cancel. A stop
  the host did not send becomes `ASK` (reached, the row asks): the plugin
  never sends a stop's take a second time by itself, but after a
  collection only (next).
- WHAT THE ACTION ANSWERED DECIDES (2026-12-26; 24). A cancel and a take
  are actions of two shapes: in a block is not done. The plugin reads the
  answer of what it sent by itself (`lib.rs::heard`, `auto::Heard`) and of
  a reached stop sent by a press, and goes by ONE rule (`auto::heard` for
  a stop, `auto::cancel_heard` for an order's timed cancel):
  - DONE: as before. The stop is `DONE` with its transaction; the cancel
    is done, and its record goes when the picture shows the order gone.
  - A COLLECTION ONLY (`COLLECTED(n)`): NOT done, and never shown as
    done. The SAME action is sent again by itself, at once, in the same
    flow (no timer, no wake-up), AT THE MOST `auto::AUTO_SENDS_MOST` = 3
    SENDS IN ALL for one stop or one timed cancel: one named setting in
    one place; 1 is "sent once". THE COUNT IS ON THE RECORD
    (`StopRec.sends`, `Expiry.sends`) AND IS WRITTEN BEFORE EACH SEND
    LEAVES, as `sent` is: a restart, a wake-up or a `tick` never buys
    more sends. After the last send, still a collection only: the stop is
    REACHED AND ASKS (`ASK`, the count of borrowers on the record and in
    the view's `Stop.collected`; the view makes the sentence, "Collected
    from N covered borrowers. Your order was not placed: send it
    again."); the order with the end time stays open, its permission
    used, and its row is `DUE`: the view asks for the cancel as for any
    overdue one.
  - NO ANSWER HANDED, or one that cannot be read: nothing is said of
    done. The stop stays `SENT` with its transaction (`Stop.tx`; and
    `Stop.unread` where an answer was handed that could not be read),
    which a view words as submitted, or as a result that could not be
    read; it is not sent again by itself and never shown as done. A timed
    cancel is not sent again either: the row is due while the order is
    there.
  - REFUSED by the chain: as before (the stop `FAILED` with the refusal;
    the cancel's permission used).
  - NOTHING LEFT THE DEVICE: as above, and that send is not counted.

  BUILT ON THE FIRST OPTION OF A QUESTION THAT IS STILL OPEN (the ask of
  2026-12-25, "stop sent again when collected"): sent again by itself, at
  the most three sends in all. The other answer is the one setting:
  `AUTO_SENDS_MOST` = 1.
- A REACHED STOP SENT BY A PRESS IS AN INTENT OF THE PLUGIN'S,
  `send_stop(id) -> Receipt`, on one code path with the plugin's own send.
  Only a stop that asks (`ASK`; anything else is refused `no stop`),
  whichever device armed it: a stop that asks is sent by nothing but a
  press, and the press is the person's own order. The plugin does not
  ask whether the price is at the stop's: the view offers the press only
  then, as before. A press is ONE send (`submit`), COUNTED in `sends`
  since 2026-12-26 as every send is (the person's switch, above): the
  count bounds what the stop sends by itself, never a press.
  `DONE`: the stop is done. A collection only: the stop still
  asks, with the count, and the same press sends it again. No answer
  handed, or one that cannot be read: `SENT` with its transaction, never
  ended on "applied" alone. Refused by the chain: the stop STILL ASKS and
  the person has the refusal as the receipt (only a send of the plugin's
  own ends a stop `FAILED`). Before, the page called `take` and then
  `cancel_stop` itself, which ended the stop on "applied" alone: that
  bookkeeping is out of the page, and the played hooks have the intent.
  The terminal view has the same press: Enter on the stop's row (below,
  THE TERMINAL'S STOPS).
- A SENT STOP WHOSE RESULT IS NOT KNOWN, AND HOW IT LEAVES (2026-12-26).
  Before, such a stop stayed `SENT` for ever: nothing cancelled it, no
  row had a button for it, and the thirty-day clean-up goes by `ended`.
  ONE RULE (`auto::unknown`): a stop that is `SENT` and whose take is NOT
  OUT NOW is one whose result is not known, and of which nothing more
  will be heard by itself. "Out now" is in memory only
  (`lib.rs::take_out`: from the moment the stop is `SENT` in memory until
  its record says what became of the take). Three ways lead there:
  - its take is in a block and no answer said what it did (above:
    `Stop.tx`, `unread`);
  - NO REPLY CAME to its take (the host's `unknown-outcome` kind: it left
    this device and may be in a block all the same), whether the person
    pressed or the plugin sent it by itself: `Heard::NoReply`. The stop
    stays `SENT`, with no transaction. BEFORE: a press that got no reply
    left the stop asking, and the next press sent the take a second
    time; a take of the plugin's own ended the stop `FAILED`, which is
    not true of an order that may have gone through. A refusal BY THE
    CHAIN, out of fuel and a replaced key are still refusals (nothing was
    applied): the plugin's own send ends `FAILED`, a press leaves the
    stop asking;
  - the app closed while the take was out: the record says `SENT`, as it
    was written before the take left, and no answer comes to the module
    that opens next.
  The view is told `Stop.unknown` (false while the take is out, and of
  every stop that is not `SENT`). NOTHING SENDS SUCH A STOP AGAIN: no
  press (`send_stop` takes only a stop that asks), no timer, no wake-up.
  THE PERSON PUTS IT AWAY: the intent `dismiss_stop(id) -> Receipt`, no
  transaction; any other stop, and one whose take is out now, is refused
  `no stop`. It ends as what it is, state `DISMISSED`: sent, result not
  known; never `DONE`, and never `CANCELLED`, which is of a stop that was
  not sent. Its transaction, where it has one, stays on the record, and
  the record leaves the device thirty days after, as every ended stop's
  does (`auto::past`, where a stop is next placed). The page says of such
  a row what is known ("Order submitted"; "Sent. The result could not be
  read: ..."; with no transaction, "Sent. No answer came: check your
  orders and balances."), shows ONE button on it, "Dismiss", and lists no
  dismissed stop, as it lists no cancelled one. An order's timed cancel
  that got no reply is as before: its permission is used and its row is
  due while the order is there (a cancel is harmless twice). The
  terminal view says the same of such a row and puts it away with a key
  of its own, `d` (below, THE TERMINAL'S STOPS).
  TESTS (`tests/auto.rs`):
  `a_press_no_reply_came_to_leaves_the_stop_sent_with_its_result_not_known_and_no_press_sends_it_again`,
  `a_take_the_plugin_sent_by_itself_that_no_reply_came_to_is_not_failed_it_is_sent_with_its_result_not_known`,
  `a_take_the_plugin_sent_by_itself_that_no_reply_came_to_is_never_sent_again`,
  `a_sent_stop_whose_result_is_not_known_is_put_away_by_the_person_and_ends_as_neither_done_nor_cancelled`,
  `a_stop_whose_take_is_out_now_is_not_yet_one_whose_result_is_not_known_and_is_not_put_away`,
  `a_stop_whose_take_was_out_when_the_app_closed_is_one_whose_result_is_not_known_and_is_put_away`,
  `only_a_sent_stop_is_put_away`. The played host gives no reply to a
  transaction on `Host::no_reply` (applied by the chain all the same, or
  never arrived). The page (`ui/src/app.test.tsx`): "a reached stop whose
  press got no answer ...", "while a reached stop's order is out ...",
  and the two tests of a row's words above, which now hold the button
  and the third sentence; the played hooks keep a pressed stop as the
  plugin does (`SENT` before its order leaves).
  PLANTED, each run and put back, each red at an assertion of its own.
  In the plugin: no reply to a press read as a refusal (the stop asks
  again); no reply to the plugin's own take ending the stop `FAILED`
  again; no reply sent again by itself; a stop put away as `CANCELLED`;
  one put away with no end time (its record stays); a stop of any state
  put away; a stop with a transaction not told as unknown; "out now" not
  looked at by the view; nor by the intent; a refused press taking the
  mark of the take that is out; a stop with no transaction not told as
  unknown. On the page: the third sentence not said; said while the
  order is out; "Dismiss" on every sent row; only where there is no
  transaction; calling `cancel_stop`; a dismissed row still listed.
- ONLY THE STOP'S OWN DEVICE SENDS ITS TAKE AND SAYS WHAT BECAME OF IT
  (2026-12-26). A stop's record carries the device that placed it
  (`device`; the view's `here`). Today no record is read on another
  device: the shared bucket is not built, the table is this device's,
  and the device's name is a row of the same store. These rules are
  written ahead of the bucket, beside the plugin's own firing, which was
  the placing device's alone already (`auto::fire`):
  - THE PRESS (`send_stop`) is taken on the stop's own device only;
    another device's stop is refused `no stop` (`auto::press`). BEFORE,
    a stop placed on one device and pressed on another would have been
    sent by a device its record does not name. Now the record's device
    is always the one that sent its take.
  - `Stop.unknown` is said, and `dismiss_stop` taken, on that device
    only (`auto::unknown`, `auto::dismiss`). "Its take is not out now"
    is this module's memory: on another device it says nothing, for the
    take may be out on the device that sent it. BEFORE, the other device
    would have said "Sent. No answer came" and offered "Dismiss" while
    the take was on its way, and a Dismiss there would have written
    `DISMISSED` over a record its own device was about to end `DONE`.
  - THE PAGE: on another device a stop that asks has no "Stop reached:
    ...?" button, and a sent stop's row says "Sent" and "On another
    device" (the words a waiting stop of another device has as its
    state) and has no button, whatever the record says of its result.
  - THE CANCEL (`cancel_stop`) of a waiting stop is taken on the stop's
    own device only; another device's stop is refused `no stop`
    (`auto::cancel`), and stays as it was. BEFORE, a Cancel pressed on
    another device would have written `CANCELLED` to the record while the
    placing device, which reads its stops once when the app opens, still
    held the stop `ARMED` in memory and would have sent its order: a stop
    said cancelled, and sold all the same. THE PAGE draws that row's
    "Cancel" off, with "Cancel it on the device that placed it" under it;
    THE TERMINAL has no `c` among that row's keys and says the same
    sentence as the last line under the row.
  WHAT IS NOT BUILT, AND WHAT IT COSTS (for whoever designs the shared
  bucket; nothing of it is built here):
  - (i) A STOP WHOSE DEVICE IS GONE (lost, erased, the app's data cleared
    on it) STAYS LISTED as "On another device", and no device can put it
    away: not cancelled, not dismissed, not "removed from this list". It
    does nothing, and it does not leave. Today no device reads another's
    records, so this begins with the bucket.
  - (ii) THE WORSE ONE: A DEVICE THAT LOST ITS OWN NAME WHILE ITS STOPS
    STAYED (the name is one row, `Device`, beside the stops; where it is
    missing a new name is made) shows its own stops as "On another
    device", WHILE NOTHING WATCHES THEM: the device they name is this one
    under its old name, and no device answers to that name any more. The
    person reads "On another device" and may count on a stop that no
    device will ever send. Nothing on the row tells the two cases apart.
    WHAT WOULD TELL THEM APART: (a) on this device alone, while the stops
    are this device's own table: a name made anew while stops are already
    in the store is this case and no other, and could be said as such
    ("Not watched: place it again") and put away here; once stops come
    from a shared bucket that no longer holds, for a new device finds the
    others' stops too. (b) With the bucket: one shared row per device,
    written by the device itself whenever Exchange opens on it (its name,
    and when), so that a stop's row can say where and when its device was
    last open, and a stop whose device is on no such row, or has not
    opened since a time the design sets, is said as not watched and can
    be put away from any device. A cancel from another device needs more
    than that: the placing device must fold in a record that changed under
    an open app before it sends, which is the bucket's own work.
  TESTS (`tests/auto.rs`):
  `on_another_device_a_sent_stop_is_not_one_whose_result_is_not_known_and_is_not_put_away_there`,
  `a_stop_that_asks_is_not_sent_by_a_press_on_another_device`,
  `a_cancel_ends_a_waiting_stop_on_its_own_device_and_no_other_stop`
  (the rule alone), `a_waiting_stop_is_not_cancelled_from_another_device`
  (through the plugin, a stop that sends by itself and one that asks);
  another device is played as in
  `a_stop_fires_only_on_the_device_that_armed_it_and_is_watched_whatever_page_is_open`:
  the same records under another device's name. The page
  (`ui/src/app.test.tsx`): "on another device a reached stop that asks
  ...", "on its own device a stop that waits has its Cancel ...", "a stop
  sent from another device ...", and the test of a row's words. The
  terminal (`cli-view/tests/screen.rs`):
  `a_stop_of_another_device_is_said_as_one_and_that_it_is_cancelled_on_the_device_that_placed_it`,
  `this_device_offers_no_key_for_a_stop_that_waits_on_another_device`,
  `c_pressed_on_a_stop_that_waits_on_another_device_cancels_nothing_and_says_nothing`.
  PLANTED, each run and put back, each red at an assertion of its own.
  In the plugin: `unknown` said for another device's stop; `dismiss_stop`
  taken there; the press taken there; the cancel taken there. On the
  page: the button that sends drawn there; "Dismiss" drawn there; the
  result's words said there; "Cancel" not drawn off there; drawn off on
  the stop's own device; the sentence under it missing there; said on
  the stop's own device. On the terminal: the sentence not said; `c`
  listed among that row's keys; `c` taken there.
- RECORDS OF BEFORE STILL READ: `sends`, `collected` and `unread` are
  trailing optionals of `StopRec`, `sends` of `Expiry`.
- TESTS of the three bullets above (`tests/auto.rs`): a stop sent by the
  plugin,
  `a_stops_take_that_was_only_a_collection_is_not_done_and_is_sent_again_at_once_until_it_is`,
  `a_stop_sends_its_take_three_times_in_all_at_the_most_and_then_asks_saying_what_was_collected`,
  `a_stops_send_is_counted_on_the_device_before_it_leaves`,
  `a_stops_take_whose_answer_was_not_handed_is_sent_and_is_neither_done_nor_sent_again`,
  `a_stops_take_whose_answer_cannot_be_read_is_sent_and_the_view_is_told_so`;
  a press,
  `a_press_on_a_stop_that_asks_sends_its_take_once_and_the_stop_is_done_by_the_takes_own_answer`,
  `a_pressed_stop_that_only_collected_still_asks_with_the_count_and_the_same_press_sends_it_again`,
  `a_pressed_stop_whose_takes_answer_was_not_handed_is_sent_and_never_ended_on_applied_alone`,
  `a_pressed_stop_the_chain_refuses_still_asks_and_the_person_has_the_refusal`;
  an order's timed cancel,
  `an_orders_timed_cancel_that_only_collected_is_sent_three_times_in_all_and_then_its_row_asks`,
  `an_orders_timed_cancel_is_counted_on_the_device_before_it_leaves`,
  `a_timed_cancel_that_only_collected_and_then_went_cancels_the_order`,
  `a_timed_cancel_whose_answer_was_not_handed_is_not_sent_again`; the
  records of before,
  `an_expiration_written_before_the_count_was_kept_still_reads`,
  `a_stop_written_before_the_counts_were_kept_still_reads`. The page
  (`ui/src/app.test.tsx`): three tests named "a reached stop ..." and
  "a stop's row says of an order sent for it only what is known ...".
  PLANTED, each run and put back, each red at an assertion of its own.
  In the plugin, a stop: a collection only taken for done (the plugin's
  own send; a press; after the last send); a fourth send; the count
  written after the send; the last result not written to the device; no
  answer taken for done (the plugin's own send; a press); no answer sent
  again; an unreadable answer not marked; a press that is not folded
  into the stop, that sends a stop in any state, that refuses a stop
  that collected, that ends the stop `FAILED` on a refusal. A timed
  cancel: a fourth send; the count written after the send; a collection
  only left at one send; no answer sent again; the last collection only
  putting the permission back. The records: `sends` not at the tail, of
  each. On the page: the press that takes and then cancels the stop on
  "applied" alone; the row not saying the words; and each part of the
  words (a collection only; submitted; the result not read; nothing
  without a transaction; nothing of another state; a collection only
  said while the button does not show).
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
  snapshot (a read, an answer no block has followed). It is checked by ONE
  function (`lib.rs::look`; the bullet of 2026-12-26 above): when a
  `poolChanged` event arrives, and at every moment this device begins to
  watch it with a live picture (the first block that follows the answer
  that made the market's picture, the placing call, the records read, the
  press that allows).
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
not answer with 200 fails the plugin's call ("refused: the node refused
the query (<status>): <words>", the status as a number: the browser
host's words, and clpsi's too since its read was brought to them; a 401
or a 403 is "not-signed-in: the network no longer takes this sign-in"
on both); the two real
hosts' rule for a transaction is `Gate` (3, last point); their longest
sleep is a minute. THE WALLET'S PLUGIN IS PLAYED AS THE REAL ONE ANSWERS
ANOTHER APP (`wallet_answer`, from `Tokens/client-plugin/src/plugin.rs`):
`request_payment` with its refusals in the wallet's words, the request on
record (`needs-user: tokens <id>: Wallet needs your OK: ...`), the same
request allowed covers it once, declined says so once, a standing
permission by (token, destination) from the person's own balance only, at
most 8 waiting, 15 minutes; `my_permission` (the `pay` permission only);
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
  the wallet's transfer (`request_payment`), base then quote, before
  `createMarket`: nothing is paid in that the market does not take, and
  a market the exchange balance covers asks the wallet nothing.
- WHAT THE WALLET LACKS: ONE APPROVAL FOR SEVERAL PAYMENTS. It approves
  one payment a call, so a first market is the read grant and TWO of the
  wallet's pages. In a host that does not hold the call (no view shown
  over ours) the first approval is used up by the call that ends at the
  second payment, and is asked again (`tests/intents.rs`, the declined
  market). The service lacks nothing: `open` takes any token.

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
two payments (the wallet's to offer) would leave no second request.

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

SINCE 2026-12-26 `more` IS THE ACTION'S OWN ANSWER WHERE ONE WAS HANDED
(the host hands a plugin its actions' answers: `Applied.answers`; 24). A
done answer: `Some(more)` as the service said it, and NO read is made. A
collection only, or an answer that cannot be read: nothing was cancelled
that the plugin knows of, so `more` is not said (`None`), and no read is
made either. The plugin's own reading, below, is left ONLY for a receipt
whose answer was not handed at all. Tests (`tests/intents.rs`):
`after_a_cancel_all_what_is_left_open_is_said_by_the_actions_own_answer_where_one_was_handed`
(every read fails there, and `more` is said all the same),
`a_cancel_all_whose_answer_cannot_be_read_says_nothing_of_what_is_left`;
the tests of the reading itself run on a host that hands no answers.
Planted, each red and put back: `more` taken from the plugin's read
though an answer was handed; the read made where the answer cannot be
read.

WHERE NO ANSWER IS HANDED (every host before that day): a transaction that
was applied answers its id and its block
(`psibase_client_plugin::host::Applied`) and nothing an action returned.
So the plugin does not have the service's `more`. What it says instead is
its own reading:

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
holds the same two answers on the tester twice: with the REAL service's
answers handed to the plugin (and nothing read), and with none handed
(the rig's `unanswered`), where the REAL query service answers the
read. (Planted in the rig, each red and put back: no answers ever
handed, red where nothing is to be read; `unanswered` ignored, red at
the count of reads.) The page: `ui/src/app.test.tsx` (two tests named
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

## 18. Margin, part 2: what is owed, the quote before a press (2026-12-20)

Ordered by the coordinator (20 Dec). The plugin and the mock learn the
margin account of a market: what the person owes, the collateral, the
interest now, the margin order that BORROWS AT ITS POSTING, and what an
order or a move would do before it is pressed. No figure is worked out
here: each is a call of the model crate (`ex-model`), on the picture.
A position is spoken of as what is owed, the collateral, the interest
now and the forced-cover price. How the service files a loan is in
`Owes.details` alone, for behind "Details". Nothing words a loss.

### 18.1 The seam, as built (what a page is given)

- QUERIES (`api/schema.graphql` has each field's words):
  `marginMarket(market)`: whether margin is open, the collateral a loan
  must have (`openMarginPpm`), and of each token what is borrowed, the
  rate now and the least loan. `positions(market)`: the person's margin
  account, one a market: `held` (the WALLET's figure, live), `inOrders`
  and `claimable` (of their margin orders of the market), `owes` (null:
  nothing is owed). `marginMove(market, token, amount, from, to)`: what
  a move between two of the person's places would do now, one of them
  the margin account (`from` and `to`, each WALLET, SPOT or MARGIN), and
  the most that can be moved. From the WALLET the amount is taken to
  arrive: what the wallet holds is the wallet's to say at its own
  question, so the move is judged with funds apart and `most` is null;
  a page that was let read the wallet judges the wallet's figure itself.
  Two places that are no move of a margin account: refused, `bad
  target`. `orders` says of each order its `mode` and, of a margin order
  where the person owes, `cancelRepays` and `claimRepays`. `quote` says
  the `surcharge` (the pool's protection, in `atMost`), a `refusal` (a
  kind and its figures) and, of a MARGIN order that would be accepted,
  `margin` (what it uses, borrows and pays back, and the account after
  it). `history`: 18.6.
- INTENTS, each only as the intent of a press: `place` with
  `OrderInput.mode` MARGIN; `take` with a sixth argument `mode` (absent:
  SPOT; the five-argument body still unpacks); `deposit` with the target
  MARGIN and a market (the deposit and `toMargin` in one transaction;
  no market: refused `no market`); `to_margin`, `to_spot`,
  `withdraw_margin`. A refused receipt says `kind` where the service's
  text is one of `Refusal`'s.
- OUT OF MARGIN TO THE PERSON'S OWN BALANCE (`withdraw_margin`) IS ONE
  TRANSACTION OF TWO MOVEMENTS: `ex.toSpot` (the margin rule is judged
  there), then the person's own transfer out of the exchange balance,
  which the wallet's plugin adds after its ONE question, the one a
  withdrawal asks. It is in their balance when it is applied. A No to
  the wallet's question drops the transaction: nothing is sent, and
  the amount is still in the margin account. `ex` has no single action
  for it (25 Dec: `withdrawMargin`, which the plugin did not send, left
  the service; what `ex` itself paid into a person's own balance
  waited in the wallet until they accepted it, met on a node,
  `ui/e2e/ex-walk-margin.mjs`). The quote of that move (`marginMove`
  MARGIN to WALLET) is `toSpot`'s. The history has the two movements'
  lines: a MOVE to SPOT and a WITHDRAW.
- A REFUSAL IS A KIND AND FIGURES, worded by the page (`api::refusal`,
  `Refusal`). The kind is found from the service's own text
  (`preview::kind_of`: the model's `margin::text`, the grid's and the
  ledger's `insufficient funds`); `refused` keeps the text itself.
  BEFORE the press the kind is the FIRST test that fails, in the
  service's order, because the action itself is run on the model as the
  person (`preview::quote`, `preview::margin_move`). The figures:
  `most` and `mostBorrow` (the largest amount that is not refused for
  being too large, by `math::largest` over the same run, and what that
  one borrows), `more` (UNDER_OPENING: the least collateral more with
  which this same order passes), `least` (BORROW_TOO_SMALL: the
  market's `minBorrow`), `token`, and `below` / `above` (OFF_GRID: the
  nearest prices either side that are on the grid at their own distance
  from the average: `clock::grid_bits`, `clock::on_grid`).
  `leastOrder` (none passes, for the smallest order is too large:
  section 21).
- OPEN WITH THE OWNER, and so decided by nothing here: every risk group
  in use is passed on as its own kind (RISK_GROUPS_IN_USE, the service's
  `too many steps`); a market fee above the surcharge cap is not
  looked at.
- NAMES CHANGED OR DROPPED. Dropped: the query `rateHistory` and its
  type `RatePoint` (the page's `rate-history.graphql` is its builder's
  to take out; `tests/page.rs` leaves that one file aside until then);
  the order kind word LEND (a row's kind is the kind as placed, and its
  mode beside it). Added, all at the end of their shapes: `Order.mode`,
  `cancelRepays`, `claimRepays`; `Quote.surcharge`, `refusal`, `margin`;
  `Receipt.kind`; `Entry.mode`, `borrowed`, `repaid`, `interest`, `to`,
  `loanToken` (optional: `HistoryRow` is a table on the device, and an
  older row must still read); `Entry.what` BORROW and MOVE; and THE
  MARGIN LEVEL as a figure beside each `holds` (18.2): `Owes.level`,
  `MarginQuote.levelAfter`, `MoveQuote.levelAfter`; and
  `Refusal.leastOrder` (section 21). Kept:
  `MARGIN_NOT_OPEN`, the service's text. `Balance.inOrders` and
  `claimable` are of SPOT orders (a margin order's are its position's).

### 18.2 Where each figure comes from

- THE DRY RUN (`preview::model`): the pictured market as a model, with
  stage 2 in it when the market's clock AND parameters are known (else
  it runs as stage 1 does and margin is said closed there): the debt
  rows; the person's loan on a group of its own (who else is filed with
  it is not pictured); the pool's row as reserve + fees + surcharge pot
  less what is lent (`Book::lent`); the margin account's two balances
  as the wallet said them.
- WHAT IS OWED: `margin::owed` of the position's units on the token's
  debt row, so the interest charged up to the row's time is in it.
  `interestDay`: `margin::interest` of that for 86,400 seconds at the
  row's rate. `ratePpm`: the largest rate a year the model's `per_year`
  does not put above the stored rate. `holds`: the service's opening
  test (`margin::opening_ok`) on the pool as it stands.
  `cancelRepays`, `claimRepays`: `margin::payment` with what the cancel
  or the claim brings of the token owed.
- THE MARGIN LEVEL (`Owes.level`, `MarginQuote.levelAfter`,
  `MoveQuote.levelAfter`; millionths, 1,600,000 is 1.60 times; null
  where nothing is owed, and on a quote where nothing is owed after
  it). The service's opening test is ONE COMPARISON (the model's
  `margin::opening_ok`, its `bound`):
  `shares * ratio * z * z >= k * factor * sd * figure` (each side with
  its scale), where `ratio` is the collateral the position's group
  counts a unit, `sd` over `shares` what a unit owes, `z` what the
  pool would keep of the token owed were all that is owed of it in the
  market bought out, `k` the pool's product, `factor` 1 and the
  market's fee, the penalty and the maintenance margin
  (`margin::factor`), and `figure` THE MARKET'S FIGURE
  (`openMarginPpm`, the 1.25), which is in the test nowhere else. The
  level is the left side over the right side without the figure, in
  millionths, rounded down: the largest figure in the 1.25's place
  with which the test still holds. So `holds` is the level being at or
  over the market's figure, and the level is of `holds`'s own test,
  position and pool: of a position the pool as it stands; of an
  order's quote the position the
  action leaves against the pool BEFORE the action's own trade (what
  the service tests at the press; a moment later the position's own
  level is on the pool the trade left, and differs: 1.268800 quoted,
  1.279452 after the press, in the test's play); of a move's quote the
  position the move leaves, and of a refused move the position as it
  stands.
  HOW IT IS HAD: the model hands out the test, not its two sides (they
  are inside it, in numbers wider than any it gives out). So the plugin
  divides nothing: it asks the model's own test for the largest figure
  that holds (`math::largest`, as `ratePpm` asks `per_year`), which is
  that quotient rounded down, to the millionth. COST: the test run at
  most 34 times a figure said (a position, a quote, a move's quote),
  no read and no scan. The figure is a u32 in the model's test:
  4,294,967,295 (4,294.967295 times) stands for that and anything
  over. The pool's reserve of the token owed not above all that is
  owed of it: the test holds with no figure, and the level is 0. IT IS
  NOT the collateral's worth over the loan's at the pool's price: the
  test has `margin::factor` in it and what buying the loan out would
  move the price (in the test's play that plain quotient is about 1.35
  where the level is 1.27). THE TERMINAL draws it on its margin screen
  (section 20).
- ONE SOURCE FOR EVERY BALANCE SHOWN: `positions.held` is the wallet's
  live `heldBy` answer (kind 17, the tag the market: `seam_held`), at
  load and after. The exchange's event 10 carries the same two balances
  and they are not shown from it: they decide only WHEN an answer is
  said (next).
- THE RECEIPT NAMES THE BLOCK (`api::Receipt.block`, a trailing
  optional). The plugin says every open answer again, as it stands,
  when a press goes out and at every block: a view could not tell
  which answer is its press's. An APPLIED intent's receipt says the
  block its action was applied in, as the host said it of the plugin's
  own transaction (`host::Applied.block`), which is the number the
  answers are stamped with: the first answer stamped with it or later
  is the press's (and, of a margin account, whole: next), none stamped
  before it is. The receipt is given when the host answers, so its
  block is known or it is not: a host that names none, a refusal, and
  an intent that makes no transaction of the plugin's own say `null`.
  What the plugin reckons for its own reading of the history where the
  host named none (a block after the last heard of) is not said.
- ONE BLOCK, OR NOT SAID (`query::World::one_block`,
  `tests/one_block.rs`). What is owed is the picture's, what is held the
  wallet's, and they reach the plugin apart: right after a margin trade
  the picture has the loan a moment before the wallet has the rows.
  MET on the demo, 2026-12-21: "Long 0.0000002 BTC" beside the whole
  loan, stamped with the picture's block, for about 200 ms. An answer
  worked out of BOTH is said only when the two are of one block; until
  then nothing new is said of it (the view keeps the whole answer it
  has; a view that opens the query then is answered when they are).
  Nothing is asked and nothing is timed: the query is run again when
  either source says something.
  - WHICH ANSWERS: `positions` (the whole row: `held`, `inOrders`,
    `claimable`, `owes` with its collateral, level and prices; and, of
    the list of every market, "no row" of a market the exchange's event
    says holds something), `orders` where an order is a margin order
    (`cancelRepays`, `claimRepays`), `marginMove`, and `quote` in mode
    MARGIN. Nothing else waits: a spot `quote`, `poolEntry`, `balances`,
    the market, the book.
  - HOW IT IS KNOWN. The wallet answers only when its answer is another
    (and keeps the earlier block for one that is the same), so its
    silence says nothing of how far it has read. The exchange's event
    10 does: it comes, to the account alone, with every action of the
    exchange's that moved a row of the margin account or changed its
    loan, and carries the two rows after it. The wallet's rows are held
    against that figure BY VALUE: equal, one block (a quiet block,
    somebody else's trade, interest, an action that moved no amount:
    nothing is waited for). Not equal: one block only if the wallet's
    answer is stamped with a LATER block than the exchange's last
    action there and the picture has heard that block (a deposit from
    outside, which anybody may make with a plain transfer and of which
    the exchange says nothing; and, the wallet ahead, its rows wait for
    the picture to hear their block). No figure yet (the part was read
    and no event 10 of the market came since): once the picture has
    heard the wallet's block. A source that is followed no more is not
    waited for; the answer says it is not live.
  - WHERE IT IS NOT EXACT (nothing in this plugin can know more).
    (i) The wallet's stamp is the block its tables were at when it had
    DONE reading, token after token, not the block each row was read
    at: an answer whose reads began before an action of the exchange's
    and ended a block or more after it is taken as later and said,
    until the wallet's next answer. (ii) A deposit from outside that the
    wallet reads together with an action of the exchange's, under that
    action's block, is held until the wallet next says anything.
    (iii) The part is read anew each time the one subscription is
    opened (a market opened here for the first time, a refresh, a
    sign-in) and the read says the loan and not the rows: a read that
    falls between an action's block and the wallet's reading of it
    joins the two once. What would close them is the wallet saying how
    far it has read, and the service's read saying the rows as event 10
    does.
  - NOT COVERED: THE EXCHANGE BALANCE. A spot `quote`, `poolEntry` and
    `balances` (`spot` beside `inOrders` and `claimable`, and beside
    `wallet`) join the wallet's exchange-balance row with the picture
    in the same way, and no event of the exchange says that row (a
    take's event and a pool's name no account): they can be of two
    blocks for a moment, as before. It takes an event of the account's
    own with its rows, or the wallet's word of how far it has read.
- `asOf`: every figure is as of the chain's time of the newest event
  heard of the market (the clock's own time is one). NOTHING READS A
  CLOCK: in a silent market the figures stand still. A PRESS LANDS IN A
  LATER BLOCK, and the chain charges the interest of the seconds
  between first, so a figure can differ by an atom from what the press
  then does. MET while the tests were written: `cancelRepays` said
  2,000,000; a second later the chain's cancel paid back 1,999,999.
  The tests compare with the chain at the picture's own time, where
  the figures are equal to the atom.
- THE FORCED-COVER PRICE (`Owes.at`, `inADay`, `dueAt`;
  `MarginQuote.atAfter`, `inADayAfter`): the model's ONE function
  (`cover::forced_cover`) asked of the dry run, with no arithmetic of
  the plugin's and no read of the service. Section 22 says what it is
  a price of, what the picture holds for it, and its limits.
- WHO ELSE IS FILED WITH THE PERSON IS NOT PICTURED, so the dry run
  files the loan on a risk group of its own. Two refusals are therefore
  not foreseen rightly, and the same read of the service is what can
  say them: RISK_GROUP_FULL made by other people's loans is never met
  before the press (the service says it at the press); and once every
  group of a token is in use (the debt row's `steps` at `stepsMax`) the
  dry run says RISK_GROUPS_IN_USE for any new loan, also for one the
  chain would file on a group that exists. The second is inside the
  case that is open with the owner. Neither is tested.

### 18.3 How it is kept live

- FOLDED (`wire::event`, `picture`): events 7 (a no-chase row, part 3:
  section 22), 13 (a forced cover: a row of the tape and nothing else,
  22.6), 8 (the clock), 9 (the
  surcharge pots), 10 (the person's position: only where the account is
  the person signed in), 11 (a token's debt row), 16 (a market's
  parameters), 17 (the parts that are open). The picture folded event
  by event is the picture a reload reads (tested). A reload re-reads;
  nothing repairs.
- HEARD, NOTHING OF IT KEPT: 15 (a forced cover of the person's loan,
  to its account alone). It changes no row of the picture (event 10 of
  the same action says what is owed and held after it); it makes the
  person's history lines due as of its block, with how the index
  stands in its market asked beside them (22.4).
- NOT FOLDED: 12 and 14, the exit queue (another job; the mock sends
  neither). HOW FAR A QUOTE IS OFF WHILE AN EXIT IS QUEUED, measured
  on the mock (a market of 100,000,000 / 200,000,000, fee 1,000 ppm,
  the default parameters; half the pool's shares asked out; a market
  sale of 1,000,000): quoted 1,980,198; the chain pays 1,980,197 a
  second later and 1,980,191 after ten minutes or after a day (7 in
  1.98 million). One action takes at most ONE slice of at most
  `exitGapCap` (600) seconds' worth, and the picture follows every
  slice already taken by the pool row's own event: after 20 actions ten
  minutes apart the quote (1,980,852) is what the chain pays a second
  later, to the atom, and the chain pays 7 less ten minutes later. So
  only the NEXT slice is missing. With no exit queued the amount is
  exact at any distance in time; the surcharge alone moves with time
  when the price stands away from its average (12,901 said; 12,930
  charged ten minutes later, 12,949 a day later): that is `asOf`, not
  the queue. These plays were run once and are not kept as tests.
- WHAT "OPENING A MARKET" SUBSCRIBES TO (`marginMarket`, `positions`,
  `marginMove`; `orders` opens nothing, and says its two figures only
  of a market that is open): the same part as the trade page's
  (`Part::Open`): one read of the market's row with its
  stage 2 figures, the best levels of both sides (`picture::book_kept`),
  the last 100 trades; then every event of the market. `positions` of
  all markets opens each market in which the person owes or holds, at
  most 100. A LIGHTER OPENING (the pool, clock, parameters and debt
  rows alone) is possible and is NOT SMALL here: a fourth kind of part
  with its own picture, fold, re-read and place in the one
  subscription. Not built.
- NO LINEAR SCAN. `orders(market)`: a range of the person's orders by
  (market, id) (`Mine::by_market`, kept at every put and drop).
  `positions(market)`: a lookup of the loan by market, of the wallet's
  two rows by (market, token), the orders' range, and one dry run.
  `positions` of all: the keys of what is owed and a pass over the
  person's OWN margin rows as the wallet said them (two a market).
  `marginMove`: about 66 dry runs (the most that can be moved is found
  by halving). `quote` of a margin order: 2 dry runs; refused for being
  too large, up to about 130. A dry run builds the pictured market
  (the levels held), as every quote does. A page that asks at each
  keystroke pays this at each.

### 18.4 THE ONE LIST for the service's builder

Written to be read alone. The client plugin was built against a mock
that plays the model crate; everything below is what the plugin asks
of the real service and query service, and each line can be tested.

READS (GraphQL, as today's):

1. `public { config { open } }`: an Int, the parts that are open on the
   network as the model's bits (`params::bit`: 1 margin, 2 the price
   band, 32 the exit queue). Asked with every open market; without it
   the market's read fails.
2. `public { market(id) { surchargePot { base quote } } }`: the
   market's two surcharge pots, in atoms, each as DECIMAL TEXT, as the
   model's vector asks and answers them (`vector2::finals`). Null is
   read as 0 and 0. NAME CHANGED (20 Dec): this read was asked as
   `surcharge { base quote }` here; the vector's name rules, and the
   old one is asked and answered nowhere. (`Quote.surcharge`, what a
   trade pays to the pot, is another figure and keeps its name.)
3. `market.clock { slow time variance sample sum }`: the market's clock
   row. `time` an Int: the chain's time of its last step. `slow`,
   `sample` (signed 64 bits), `variance` (unsigned 128), `sum` (signed
   128): each as DECIMAL TEXT. Null: the market has no stage 2 row.
4. `market.params { ... }`: every name of the model's
   `MarginParams::fields`, each an Int, all 25 or the read fails:
   `speedPpm slowWindow exitRatePpm exitDay exitGapCap
   exitGenerationsMax surchargeCapPpm deviationFloorPpm openMarginPpm
   maintMarginPpm penaltyPpm debtLimitPpm stepCapPpm stepsMax minBorrow
   ratePeriod rateGainPpm rateMaxStepPpm rateTargetPpm rateFloorPpm
   rateCeilingPpm rateInitialPpm rateCatchupMax coverMin chaseWindow`
   (the last two are part 3's, section 22). Null: none.
5. `market.debts { token sd shares rate rateTime time earned residual
   steps }`: a list, one row for each token of the market that has a
   debt row. `sd`, `shares`, `rate`, `earned`, `residual` (unsigned
   128) as decimal text; `rateTime`, `time`, `steps` Ints.
6. `me(user) { margin(first: 100) { edges { node { market token units
   step principal cost ratio } } pageInfo { hasNextPage endCursor } }
   }`: ONE ROW FOR EACH MARKET IN WHICH THE PERSON OWES, and no row for
   a margin account that only holds funds (balances are the wallet's to
   say). `units` (unsigned 128) as decimal text; `step` a signed Int;
   `principal`, `cost` in atoms; `ratio` (part 3; unsigned 256) as
   DECIMAL TEXT: the collateral a unit that a forced cover in part
   wrote on the group the loan is filed with, `"0"` where none wrote
   one (the model's `MarginBook::steps[..].ratio`). Answered to the
   person alone. The plugin holds the first 100 and asks for no
   further page.
7. An order's `mode` (`me { orders { ... node { mode } } }`): SPOT or
   MARGIN; any other word fails the read. Its `kind` stays the kind as
   placed, whatever number the row keeps for a margin order.
7a. `market.chase { token top low since }` (part 3, as the model
   declares it): the market's no-chase rows, none, one or two, the
   base token's first. `top`, `low` (signed 64 bits, the clock's logs)
   as DECIMAL TEXT; `token`, `since` Ints. A ROW WHOSE WINDOW HAS ENDED
   IS ANSWERED TOO (the model's `cover::chase_rows`): event 7 tells
   only writes, so a read that left ended rows out would differ from
   the picture kept by events. Null or absent: no row.
7b. `public { trades(market, last, before) { seq side base quote
   px { m x } time cover } }` (as the model declares it,
   `ex_model::tape`): the market's tape, newest first, at most 100 a
   read; `before`: a seq, the rows under it. `cover` IS NEW (21 Dec),
   a Boolean and the LAST field, REQUIRED on every row (a row without
   it is no answer the plugin takes): true, the row is a forced
   cover's, made from event 13 by the model's
   `tape::Row::of_cover`; false, a trade's (event 3). A cover one of
   whose amounts is 0 has its number and NO ROW. Asked with every open
   market (the newest 100) and for an older page (`before`: the oldest
   number the device holds). 22.6.

EVENTS (pssz, by number; in the fixed order of one action, part 3's:
0, 16, 8, 7, 12, 1, 9, 11, 13, 2, 4, 3, 15, 10, 14, 5, 6, 17). Each
carries its row WHOLE,
and is sent in the block of EVERY change to that row, a change made by
the clock's step (interest charged) too: the plugin never re-reads to
catch up, so a row changed without its event is shown stale.

7. `{ market: u32, token: u32, top: i64, low: i64, since: u32 }`: a
   no-chase row, whole, whenever a forced cover wrote it. To everybody.
8. `{ market: u32, slow: i64, time: u32, variance: u128, sample: i64,
   sum: i128 }`: the clock after its step. To everybody. Its `time` is
   the time every figure of the market is said "as of".
9. `{ market: u32, base: u64, quote: u64 }`: the two surcharge pots.
10. `{ account, market: u32, held: [u64; 2], token: u32, units: u128,
    step: i32, principal: u64, cost: u64, ratio: 256 bits }`: TO ITS
    ACCOUNT ALONE, after every action that changed the margin account
    or the loan: ANOTHER PERSON'S action too, where it made a forced
    cover of this account (part 3 sends it to every covered account,
    then to the sender). `held`: the account's two balances, base then
    quote. `units` 0: nothing is owed any more. `ratio` (part 3, the
    last field): what read 6's `ratio` says, 0 where no cover wrote
    one; PACKED AS psio's `Uint256` (four u64 limbs, the least first),
    as the stage-2 service packs its exit queue's 256-bit figures. The
    model declares the figure and not its packed form: this is the
    form the plugin reads, accepted by the coordinator (20 Dec).
11. `{ market: u32, token: u32, sd: u128, shares: u128, rate: u128,
    rate_time: u32, time: u32, earned: u128, residual: u128,
    steps: u32 }`: a token's debt row. To everybody.
13. `{ market: u32, token: u32, cause: u8, time: u32, bought: u64,
    sold: u64, fee: u64, charge: u64, from_pool: u64, crossed: u64,
    part_ppm: u32, accounts: u32, seq: u64 }` (the model's
    `coverMade`, whole; `seq` is new, 21 Dec, the last field): to
    everybody, one for each purchase a forced cover made. `seq`: the
    cover's number in the ONE sequence trades and covers share (event
    3's `seq`): block << 32 | the row's number in the block, so the
    trade made after a cover in its block carries the number after.
    The plugin reads `market`, `token`, `time`, `bought`, `sold` and
    `seq`, and makes the tape's row from them by the model's function
    (22.6).
15. `{ account, market: u32, token: u32, sold: u64, repaid: u64,
    charge: u64 }` (part 3, as the model declares it): TO ITS ACCOUNT
    ALONE, one for each forced cover that touched that account's loan,
    in the block of the action that made the cover (anybody's). The
    plugin reads `account` and `market` and nothing else of it: the
    figures a person is shown are the history line's (COVERED, below).
    WHAT IT ASKS OF THE INDEX: the action that made the cover hands its
    record of `market` in that same block, so `indexed(market) { handed
    done }` counts it from that block on; else the history cannot say
    that a cover's line is still to come.
16. `{ market: u32, params: { the 25 of read 4, each u32, in that
    order } }`.
17. `{ open: u32, built: u32 }`.

12 and 14 (the exit queue) are not folded yet.

ACTIONS the plugin sends, each only when a person pressed:

- `take(market, mode, side, amount, worst price, at least)` and
  `placeLimit(order)`: as today, with `mode` 1 for a margin order.
- `toMargin`, `toSpot`: each with the three arguments
  `(market: u32, token: u32, amount: u64)`. A deposit to a margin
  account is the deposit's steps and `toMargin` in one transaction;
  out of a margin account to the person's own balance is `toSpot` and
  the person's own transfer home in one transaction (18.1). (`ex` has
  no `withdrawMargin`: it left the service on 25 Dec.)

REFUSALS. The page is given a kind where the refusal's text ENDS with
one of the model's texts, so the service must refuse in these words:
`margin not open`; `not this market's token`; `insufficient funds`;
`owes the other token`; `borrow too small`; `too many steps`; `under
the opening margin`; `collateral in use`; `over the debt limit`; `step
full`; `under the maintenance margin`; `pool is lent out`; `not on the
grid at this distance from the average`. (Part 2's `a cover is due
and part 3 is not built` is gone from the model with part 3, and its
kind COVER_DUE from the plugin: section 22.) Before a press the plugin
says the FIRST
test that fails by running the model's own action, so the service's
tests must come in the model's order.

HISTORY (`me(user) { history(last, before) { n kind time market
baseToken quoteToken side base quote fee order mode borrowed repaid
interest loanToken to } }`). Six fields are new on EVERY line: `mode`
(SPOT or MARGIN, never null), `borrowed`, `repaid`, `interest`
(numbers, 0 when none), `loanToken` (a token's number, or null), `to`
(null but on a MOVED line). Two kinds are new. Where the mock gets
each figure is said so the service can get it the same way:

- `loanToken` (ADDED AFTER THIS LIST WAS FIRST SENT, 20 Dec): the token
  of the loan the action borrowed or paid back, which is the token
  `borrowed`, `repaid` and `interest` are atoms of (one loan a market,
  of one token). The mock takes it from the action's own transfers: the
  token of the first one marked as a loan or as a payment (`BORROW`,
  `REPAY`); null when the action has neither. WHY IT IS ASKED: a line
  is said to a person as an amount WITH ITS TOKEN, and a payment's line
  (a cancel, a claim, a move) has no side to work the token out from; a
  view would have to look the position up, which by then may be gone.
  The plugin REQUIRES it on a BORROWED line (the line's own amount is
  of it: an answer without it there is no answer it takes) and passes
  it on as it is on every other line.
- `borrowed`: the sum of the action's own transfers marked as a loan
  (the model's `margin::transfer::BORROW`); a take's and a placing's
  answer says the same figure. Atoms of the token the action handed
  over (a purchase's quote, a sale's base).
- `repaid`: the sum of the action's transfers marked as a payment
  (`margin::transfer::REPAY`). Atoms of the token owed.
- `interest`: the part of `repaid` that was interest: `repaid` less
  what the position's `principal` fell by, where the fall is the
  principal BEFORE the action, plus `borrowed`, less the principal
  AFTER it (never under 0).
- TOOK, of a take or a placing that traded: as today, with `mode` the
  order's and the three figures. (A margin order that traded AND left
  a rest is this one line: the loan for the rest is in its `borrowed`.)
- BORROWED (new): a margin placing that traded nothing and borrowed.
  `side`, `order` (the resting order), `mode` MARGIN, `borrowed`;
  `base`, `quote`, `fee` 0.
- PAID, of a cancel, a claim or a cancelAll: as today. `mode` MARGIN
  when the proceeds went to the margin account or a loan was paid
  back. The line is written ALSO when the action paid no proceeds out
  and only paid a loan back.
- MOVED (new): `toMargin`, `toSpot`. `base` or
  `quote`: the atoms moved, under the token moved, the other 0; `to`:
  MARGIN or SPOT; `mode` MARGIN. A move in of the token owed
  pays the loan: its `repaid` and `interest` say so. (25 Dec: NO LINE
  SAYS "TO THE WALLET". The index's number 3 said it while one action
  moved funds there; nothing writes it, the readers know two
  destinations, and a line given that number or that name is read as
  one that names a place nobody knows.)
- ENTERED, EXITED: as today; `mode` SPOT, the figures 0.
- COVERED (new, part 3; section 22.4): ONE LINE FOR EACH EVENT 15, OF
  THE ACCOUNT THE EVENT IS SENT TO, which is the covered one and not
  the action's sender: the only line the index writes for anybody but
  the sender. Written before the sender's own line of the same action
  (a cover is made before the action's own effect); an action that
  leaves its sender no line (a poke) hands the record all the same.
  The event's own three figures and nothing worked out: where the
  QUOTE was owed, `side` SELL, `base` the event's `sold`, `quote` its
  `repaid`; where the BASE was owed, `side` BUY, `base` its `repaid`,
  `quote` its `sold`. `fee`: its `charge` (atoms of the token SOLD);
  `repaid`: its `repaid`; `loanToken`: its `token`, REQUIRED (a line
  without it is no answer the plugin takes); `mode` MARGIN; `borrowed`,
  `interest` 0; `order` null; `time` the block's. The plugin is told
  to read its lines again by event 15 itself (which names the market,
  so the read asks how the index stands in it: 22.4).

THE ONE-ATOM FACT. A figure the plugin shows is as of the newest event
it heard. A press lands in a later block; the service charges the
interest of the seconds between FIRST and then acts. So what an action
pays back, or the most that passes a test, can differ by an atom from
what was shown a moment before (seen: 2,000,000 shown, 1,999,999 paid
a second later). Nothing is wrong on either side; a test of the join
must compare at the same time, or allow that atom.

### 18.5 The mock (`mock-backends/src/ex.rs`)

- It plays the model with the margin part open: the reads of 18.4, the
  events 8, 9, 10, 11, 16, 17 packed from the model's own (`more.events`)
  in the fixed order, event 10 to its account alone; the history lines
  as 18.4 says. It also answers `config.marginOpen` and `built`, which
  the plugin does not ask. The surcharge pots it answers under the
  vector's name and in the vector's form (`surchargePot`, decimal
  text; it answered `surcharge`, numbers, before).
- PART 3 (section 22): it plays forced covers as the model makes them,
  packs events 7, 13 and 15 from the model's own, says `ratio` on
  event 10 and on `me.margin`'s rows, and answers `market.chase`.
- THE TAPE (22.6): the index's ring holds the model's rows
  (`ex_model::tape::Row`, by the model's `tape::rows_of` of each
  action: a row for each event 3 and for each event 13 that has one),
  taken a block late as before; `trades` answers them with `cover`.
  The type `TradeRow` is GONE (the ring's row is the model's). TEST
  ONLY: `MockEx::cover_made(market, token, bought, sold)` says a forced
  cover no play of the model makes (one of whose amounts is nothing):
  event 13 with the block's next number TAKEN, its row (none where an
  amount is 0) handed to the index; nothing else of the chain changes.
- NOT REPRODUCED: events 12 and 14; the reads `coverLine` and
  `coverLineAfter` (the plugin asks neither).

### 18.6 History

- A line says `mode` (SPOT or MARGIN; null on a deposit or a
  withdrawal, which the exchange has no line of) and, on a margin line,
  `borrowed`, `repaid`, `interest` (0 where none; null on a spot line)
  and `loanToken`: the token those three are atoms of, as the exchange
  says it; null where the action neither borrowed nor paid back.
- BORROW: a margin order that waits borrowed at its posting. `side`,
  `order`; `token` and `amount`: what was borrowed, `token` being the
  line's `loanToken` (nothing is worked out from the side here);
  `incoming` true (the loan came into the margin account).
- MOVE: `token`, `amount`; `to` MARGIN or SPOT; `incoming` only
  to MARGIN.
- A payment's interest is said where it was paid, on the line of the
  action that paid (a FILL, a PAYOUT, a MOVE), by the service's figure.
- FORCED_COVER (part 3, section 22.4): the exchange sold collateral
  and paid the loan down; a line though the person did nothing.
- THE TERMINAL VIEW (`cli-view/src/model.rs`, `Screen::History`) words
  them. THE PAGE'S HISTORY HAS NO WORDS FOR THESE LINES YET, so these
  are the terminal's own choice, kept near the words the page has on
  its margin panel ("Borrowed", "Repaid"; its mock-up then had
  "Borrowed for this order" too, which has left the page since),
  and the page's builder may take them or the coordinator change them:
  - `Moved to margin`, `Moved to spot`: a MOVE, by its `to`; the amount
    with `+` into the margin account and `−` out. (Out to the wallet is
    two lines: `Moved to spot`, then `Withdraw`.)
  - `Borrowed for order #7`: a BORROW; its amount is what was borrowed.
  - Under a margin line that borrowed or paid back, each on a line of
    its own with its amount in the loan's token: `Borrowed` (not under
    a BORROW line, whose own amount it is), `Repaid`, `of which
    interest`. A figure of 0 has no line.
  - AN ORDER THAT PAID THE PERSON NOTHING, all it gave back going to
    the loan (a margin order cancelled before it earned anything), IS
    NO PAYOUT AND IS NOT WORDED AS ONE: `Repaid from order #7`, its
    amount what was paid back, in the loan's token, with `−`; under it
    only `of which interest`. Of the orders one "cancel all" cancelled:
    `Repaid from cancelled orders`. The terminal knows such a line as a
    PAYOUT whose `amount` is 0 (nothing was paid of either token) that
    says `repaid` and `loanToken`; the plugin's entry is unchanged, and
    a page can tell it the same way. It is not worded "Order cancelled":
    the line does not say whether a cancel or a claim made it (today
    only a cancel can, a claim that would pay nothing being refused,
    but that is the model's rule and not on the line).
  - An order that paid the person something AND paid the loan back
    stays `Order paid out #7` with what it paid, and `Repaid` and `of
    which interest` under it.
  No word of how a position is kept is on that screen.

### 18.7 Tests

Each was seen red under the planted faults named, one at a time, the
file compared back after each.

- `mock-backends/tests/margin.rs` (the mock against the model): the
  events of a margin action in the fixed order; a position to its
  account alone and a debt to everybody; the packed events unpack to
  the model's rows; the reads; what is owed read by its person alone;
  an order's kind and mode; interest at the clock's step; the lines.
  Red under 21 faults in the mock: the order of the events left as
  made; the position sent to everybody; principal and cost changed
  places; a debt's read saying the units; what is owed answered to
  anybody; an order's kind from the row's number; a margin order said
  spot; the model not told the block's time; a line with no interest,
  with nothing borrowed, said spot; a loan at posting leaving no line;
  a cancel that only pays back leaving none; a block of these events
  alone counted as no block; `marginOpen` false; the clock's read with
  no time; a move in said to spot; the surcharge pot read as the fee
  pot; event 17 with built for open; event 8 with the sample for the
  average; event 11 with the rate's time for the time.
  `the_surcharge_pots_are_read_by_the_models_own_vector_query` (the
  mock is asked the model's own vector query of the pots, word for
  word, and answers the vector's own answer): red with the pots
  answered under the old name, as numbers, or changed about. THE
  PLUGIN'S READ is answered by this mock in every test of the plugin,
  and the mock refuses a name it does not answer: with the old name
  back in the plugin's query every test that opens a market is red
  (`no field surcharge`), and with the answer taken from the old name
  the pots read as none
  (`the_picture_folded_event_by_event_is_the_picture_a_reload_reads`).
- `client-plugin/tests/margin.rs`, each test with faults it was red
  under (a fault that breaks much is named once, where it is most at
  home):
  `the_picture_folded_event_by_event_is_the_picture_a_reload_reads`
  (the clock, the debt row, the parameters or the open parts not
  folded; the pots swapped at the fold and at the load; a payment
  leaving a stale position; the order index not kept at a drop; event
  10 with nothing owed kept as a loan; event 11's rate and debt
  swapped; the load's principal and cost swapped, an order's mode
  lost, the debts or the open parts not read; margin said open
  whatever the bit);
  `another_persons_position_is_not_folded_into_mine` (another person's
  event folded);
  `what_is_owed_has_the_interest_in_it_as_of_the_chains_time` (the
  interest left out; the rate one under; the market's borrowed without
  interest; `asOf` not the chain's; what is owed looked up in another
  market's row);
  `a_margin_order_borrows_at_its_posting_and_the_quote_says_so_before_the_press`
  (the quote not borrowing at the posting; `uses` saying all that is
  handed over; margin orders in the spot balance and spot orders in
  the margin account; an order's mode said wrong; a cancel paying back
  only what a claim would; the clock's time not taken as the chain's);
  `one_and_a_quarter_is_held_after_the_movement_and_the_figures_are_the_chains`
  (a move's most not tested after it; an order's most tested before
  it; `holds` not tested; the collateral missing one atom short; a
  move's repayment not said; the margin account not the wallet's
  figure);
  `the_refusal_is_the_first_test_that_fails_in_the_services_order`
  (the refusal of another test first; stage 2 not in the dry run; the
  least loan not said; the grid's neighbours not at their own
  distance; a refusal's kind not said in the receipt; the load's clock
  time not the chain's);
  `a_margin_market_order_is_quoted_as_the_chain_makes_it` (`repays`
  not said; the collateral after taken from before; a take's mode not
  sent);
  `a_spot_quote_pays_the_surcharge_the_chain_charges` (the surcharge
  not said);
  `the_intents_move_funds_and_a_take_without_a_mode_is_spot` (a margin
  deposit moving the wrong way; `to_spot` and `withdraw_margin`
  sending each other's action; the wallet's margin rows not kept);
  `margin_to_the_persons_own_balance_is_one_transaction_and_a_no_moves_nothing`
  (the exchange's own payment sent instead of the move; the move sent
  on its own before the wallet is asked; the withdrawal put before the
  move; either one unit short of the other; a transaction sent with
  what it holds after a No, or while the question waits; a waiting
  question answered as a No; a No answered as applied);
  `a_margin_trade_a_loan_at_a_posting_a_payment_and_a_move_each_leave_their_line`
  (borrowed and repaid swapped at the read; a loan's or a move's line
  read as a payout; every line read as a margin line; the interest
  said as all that was paid; the mode wrong; a move out said incoming;
  where a move went not said; loan figures on a spot line; what was
  repaid not said; and for `loanToken`: the query not asking for it; a
  loan's line taken without it; the token read not kept; every line
  made to say one; the entry not saying it; a loan's line given the
  market's other token. In the mock, each red here and in the mock's
  own tests of the lines: a payment's line saying no token; a loan's
  line saying none; the token said being another; the answer not
  saying it; the line not keeping it);
  `the_margin_level_is_how_far_the_chains_own_test_holds` (THE LEVEL,
  18.2. The test asks the CHAIN's own `opening_ok` of her position: it
  holds with the level said in the 1.25's place and not with a
  millionth more, and `holds` is the level being at or over the
  market's figure; nothing owed: no level, and it holds. Its play:
  nothing owed, a move and a purchase she pays for; the largest short
  sale quoted, against the chain after it and the pool before it; the
  press; a purchase that pays part back, quoted; the price moved
  against her, the level under the figure; collateral in, quoted; a
  move refused; the price back; a payment, quoted; all paid, quoted;
  nearly all paid, the level at the largest figure. Red under each of
  33 faults in `preview.rs`. The level from another pair of
  quantities: the collateral over what is owed atom for atom, and as
  counted; the test asked with the market's fee left out, with the
  pool's two reserves changed about, with the maintenance margin left
  out, of the level alone or of `holds` too; only the market's figure
  or nothing; the test not taking the figure it is asked with. Rounded
  up; a millionth short; to the thousandth; the search stopped at the
  market's figure, at 1.30, at half the largest figure, one under it,
  or gone over it. `holds` asked a little over and a little under the
  market's figure. Said where nothing is owed after, in an order's
  quote and a move's; `holds` false there, in each; no level said, in
  each. The after-figure taken before the action: an order's quote
  with the position before it, with the level she has now where she
  owes already, on the pool after the action's own trade (the level
  alone, and `holds` with it); a move's with the position before it. A
  refused move saying no level, or half of it. What is owed saying
  none, or the market's figure. Two lines of the test are of the play
  and ask the chain, not the plugin: that the price moved far enough
  (red under a fault in the mock: another person's purchase made for a
  tenth), and that the collateral left is over 4,294 times what the
  loan needs (seen red under no fault));
  `the_margin_level_of_a_purchase_on_loan_is_the_chains_too` (the same
  of a loan of the QUOTE token, the largest purchase quoted and then
  pressed: a loan of the quote tested on the pool's reserve of the
  base; and five of the faults above planted again, each red here).
- `client-plugin/tests/seam.rs`: the wallet's rows read as the
  exchange balance and the margin account
  (`the_wallets_answer_is_read_by_the_query_prepared_against_the_wallets_own_schema`:
  margin rows not read; a margin row read as the exchange balance).
- NOT TESTED: the refusals POOL_LENT_OUT, RISK_GROUPS_IN_USE and
  RISK_GROUP_FULL (no play reaches them; their kinds are
  found from the text like the others); a figure against a press that
  lands a block later (the one-atom fact is met, not held); `positions`
  of more than one market; the 101st market in which a person owes;
  the page fixture's margin queries (the page selects none yet); the
  level 0 of a pool whose reserve of the token owed is not above all
  that is owed of it (no play reaches it).
- `cli-view/tests/screen.rs`,
  `the_history_says_funds_moved_a_loan_and_a_payment_with_its_interest_in_the_tokens_owed`
  (the whole table of a margin play, line for line, the figures the
  chain's: a move in, a short sale, two orders that borrow at their
  posting, one cancelled having earned nothing, one cancelled partly
  filled, two more ended by one "cancel all", two moves out): red
  under each of 36 faults in the terminal's model: a loan's line not
  worded, or not naming its order; each of the three moves said as
  another; where a move went not read; a loan's line saying its amount
  a second time under it; what was paid back and the interest said as
  each other; the interest not said; what a trade borrowed not said;
  the figures in the line's token and not the loan's; a figure of 0
  said; the loan's token, what was borrowed, what was paid back or the
  interest not read from the answer; each of the seven words changed;
  and, for a payment alone: not told from a payout; a payout that paid
  her said as one; one order's and the cancelled orders' still worded
  a payout; its order not named; its amount said as coming in, as the
  interest, in the line's token, or left empty; what was paid back
  said a second time under it; each of its two words changed.
- NOT RUN: the join against the real service (`tests/`: its reads of
  the new fields fail until the service's part 2 answers them); a
  node; a browser; the terminal in a real terminal host (its model and
  its prepared queries are tested over the plugin, `module.rs` is not).

## 19. The market's short names (2026-12-20)

Ordered by the coordinator (20 Dec), on the model's point (e): the
market's creator gives its two tokens short names, 0 to 8 characters,
each a capital letter or a digit.

- DECIDED (the coordinator, 20 Dec, after the measurement below):
  WHEREVER A NAME IS PACKED IT IS `Option<BoundedString<8>>`
  (`psio::pssz`): `createMarket`'s two last arguments, event 0's two
  names, the market's row, the query's answer. Here that is
  `api::ShortName`: what the plugin packs into the action and what it
  reads event 0 with. The mock declares the same.
- NO NAME IS NONE IN EVENT 0 (21 Dec). The service keeps none for no
  name and for the empty text alike (its `name_of`), and its event
  carries what it keeps. The packing leaves out a last field that is
  none, so the record of a market without names ends at
  `quotePrecision`, as the record of before the names did (27 bytes,
  the first saying a fixed part of 26; with AURUM and ARGENT, 42). THE
  MOCK SAID IT OTHERWISE UNTIL NOW: the same declared type, and for a
  name not given `Some` of an empty text, which is two places and two
  empty texts more. Found by the join with the real service ("the
  chain's events are not the model's", at the first market made
  without names). Nothing a view was told differed, since the plugin
  reads none and an empty text alike as no name; the mock's bytes did,
  and its events are held byte for byte to the service's. NOW the mock
  says none (`mock-backends/src/ex.rs`, `short`): with both names, with
  one, with neither, its record is what the library packs of the
  declared record. The model's event holds the two names as plain
  texts, "" for none, and packs nothing: unchanged. Test:
  `client-plugin/tests/intents.rs`,
  `a_name_a_market_was_not_given_is_none_in_its_event_and_the_list_says_the_market`
  (four markets: no names, both, the base's alone, the quote's alone;
  each record byte for byte the declared record's packing with none
  where no name was given; the list a view watches says each market
  by that event; under a readable and a hashed signed-in name), red
  under each of six faults: the mock carrying a name not given as an
  empty text; carrying no name; carrying each name as the other's;
  carrying a quote name not given as an empty text beside a base
  name, and the base's so beside a quote name; the plugin not taking
  an event 0 that carries no name.
- WHY THE BOUND IS PART OF THE SHAPE, MEASURED. The five older
  arguments alone pack with a one-byte header (29 bytes). With two
  optional strings of NO bound after them the header is four bytes (32
  bytes, both absent), and a reader built so REFUSES the five-argument
  body ("record fixed region truncated": met here first, at the
  plugin's own intent). With names bounded to 8 the header stays one
  byte and the five arguments are read as (none, none). Writer and
  reader must declare the same bound: a body packed with unbounded
  names is refused by a bounded reader ("invalid record payload
  offset"), and so is one packed with a bound of another width.
- THE INTENT `create_market` has two more arguments, last and optional:
  `base_name`, `quote_name` (none and "" are the same: no name). THE
  FIVE OLDER ARGUMENTS ALONE ARE READ AS BEFORE, and sent on as they
  are (the action with both names absent is the same bytes).
- WHAT A CALLER GETS WHO SENDS A NINTH CHARACTER: REFUSED `bad name`,
  kind BAD_NAME (`api::refusal`), from the plugin, before anybody is
  asked to pay and with nothing sent: the action cannot pack it. To
  say so the intent takes a name as `api::NameText`, a text of up to 32
  bytes (eight characters of any script; still a bound, so the five
  older arguments are read), and holds it to `ShortName` by the
  packing's own test (`BoundedString::try_from_string`); no rule of a
  name is written here. A text over 32 bytes does not fit the intent's
  declared argument and is refused as any argument of the wrong type
  is, by the host, in the packing's words.
- A TEXT OF 8 BYTES OR FEWER THAT IS NO NAME (a small letter) is the
  service's refusal `bad name`; the receipt says the same kind. Where
  the exchange balance lacks the first liquidity the wallet has asked
  for the payment first.
- FOR THE PAGE'S BUILDER, IN ONE LINE (confirmed by the coordinator,
  20 Dec): send `create_market` its two names as plain texts (or leave
  them out); the intent's own two arguments are texts of up to 32
  bytes so that a ninth character REACHES the plugin and is answered
  REFUSED `bad name`, kind BAD_NAME, nothing sent and nobody asked to
  pay, while the action's names are 8; and a market's answer says
  `baseName` and `quoteName` as PLAIN STRINGS, "" where none was given.
- A MARKET SAYS `baseName` and `quoteName` ("" where none was given),
  plain texts in the plugin's answer: read with the market's row (the
  list's pages and an open market; null is read as none, and a text
  over the bound fails the read) and folded from event 0 (an absent
  name is none). No action changes them.
- THE TERMINAL VIEW (`cli-view/src/model.rs`, `label_in`) says a token
  of a market by that market's short name wherever it names a token OF
  THAT MARKET: the list's pair and volume, the market's heading, price,
  volume and book, the order form and what it refuses ("Minimum 1
  BTC"), the pool, an open order's figures, a history line of that
  market. A token the market gave no name is said as it is outside any
  market (below). A balance, a deposit and a withdrawal are of no
  market. A name is a market's: the same token may be BTC in one
  market and XBT in another, and each market's lines say its own. Test:
  `cli-view/tests/screen.rs`,
  `a_market_says_its_tokens_by_the_short_names_it_was_given_and_a_token_given_none_as_before`,
  red under each of 19 faults: the names not used; base and quote
  called by each other's; a token given no name called nothing; the
  pair, an open order's figures, the list's volume or a history line
  left on the token's own name; the market's screen, the order form
  and the pool each with its base and then its quote left on its own
  name; each of the three "Minimum" refusals so; the list's answer
  keeping no base name and the open market's no quote name; a balance
  said by a market's name.
- A POOL'S SHARES ARE CALLED BY THEIR POOL (ordered 20 Dec; the
  owner's rule for every view: a token is never shown by the token
  service's word for it, an issuer and a number, "ex.#4"). Outside any
  market the terminal calls a token (`label_of`): shares of a pool,
  `BTC/USD Pool`, the pool's two tokens as THAT market names them (the
  page's rule, `tokenShown` in `ui/src/view.ts`); any other token, its
  name; one that has none, "Token 7". So in the balances, in the form
  that deposits or withdraws them, in a deposit's or a withdrawal's
  line of the history, and in a market made of them
  (`BTC/USD Pool/issuer.#3`; where that market's maker named the
  shares, that name). Shares of a pool of shares of a pool are named
  through four pools; past them the innermost is cut short, `… Pool`,
  and two such tokens can then read alike (the terminal has no second
  line for a handle, as the page has).
  - WHAT THE VIEW KNOWS IT FROM: its list of markets, each with its
    `shareToken`. That list is `markets` with no `after`: the FIRST
    HUNDRED by id.
  - THE READ THAT IS MISSING, AND NOT ADDED: of a token of a market
    PAST THOSE HUNDRED nothing the view reads says whose shares it is
    (`TokenInfo` is `id name precision listable`; `sidePoolsOf` goes
    the other way), so such a token would still be said by the name as
    read. Either the terminal pages its list (it shows and reads one
    page today), or the plugin says it of the token: a field on
    `TokenInfo` naming the market whose shares it is, answered from
    the markets the plugin holds by an index from share token to
    market (one entry a market). Neither is built.
  - NOT THE TERMINAL'S WORDS: where the wallet must ask the person
    first, the terminal says the wallet's own sentence, which names the
    token the wallet's way.
  - Tests (`cli-view/tests/screen.rs`):
    `a_pools_shares_are_called_by_their_pool_and_never_by_the_token_services_word_for_them`
    and
    `shares_of_pools_of_pools_are_named_through_four_pools_and_cut_short_past_them`,
    red under each of 13 faults: the shares said by the name as read;
    no pool found for a token; the pool's two tokens by their own names
    and not the market's; the word "Pool" changed; the cut one pool
    sooner, one later, and saying the name as read; shares a market
    named still called by their pool there; a balance, the form, a
    history line of no market, the order form and a market's heading
    each by the name as read.
  - NOT TESTED: a share token of a market past the first hundred.
- THE MOCK passes the model's two names on in event 0, packed as the
  service declares them, and answers them in the market's read.
- THE TEST (`tests/intents.rs`,
  `a_markets_short_names_are_sent_kept_and_said_and_one_that_is_no_name_is_refused_by_kind`),
  red under each of: the names not sent on; sent the wrong way round;
  the action's names packed with no bound (the older tests of a market
  made with five arguments are red under it too); a ninth character
  cut off and the rest sent; a name that cannot be packed refused with
  no kind; a name of eight refused; the wallet asked before that
  refusal; event 0's names the wrong way round; event 0 read with
  another bound than it is packed with; the read's names the wrong way
  round; a row's name not held to its bound; a name answered as null
  failing the read; a market heard of by its
  event keeping no name; the answer saying them the wrong way round;
  `bad name` given another kind; the mock's event 0 passing no base
  name on, or packing with another bound; the mock's read saying them
  the wrong way round.
- NOT TESTED: a text over 32 bytes at the intent; an event 0 that
  carries no name (the service always carries both); the page's call
  (it sends named arguments through its own library).

## 20. The terminal's margin screen (2026-12-20)

Ordered by the coordinator (20 Dec): every app has its terminal view,
so the terminal gets the margin account of a market, with a trader's
figures alone, in the page's words (`ui`'s `components/margin.tsx`).

- THE SCREEN (`cli-view/src/model.rs`, `Screen::Margin`,
  `margin_lines`): from a market's screen the key `m` (named there:
  `m   Margin`), `Esc` back to the market. Under the head
  `BTC/USD   Margin`:
  `Borrowed` what is owed, the interest so far in it, in the token
  owed by its name in THIS market; `Interest` what a day of it costs
  now, in that token, `a day`; `Collateral` what the margin account
  holds, of each token it holds some of (`0.0001 BTC + 7,584.84 USD`;
  none: a dash); `Margin level` the level in times, two places, cut
  and never rounded up (`1.27x`), and beside it, where the level is
  under what a loan must have, `Under 1.25x` (the market's figure).
  The plugin's largest figure is said `over 4,294x`. `Liq. price`
  (the page's word for the forced-cover price, since part 3): the
  price as the plugin says it (`Owes.at`), in the market's own places
  with `≈` before it, and behind it the same a day on (`inADay`):
  `≈ 143.15   ≈ 143.17 in a day`. Where the plugin says no price, no
  such line. Nothing owed:
  `Nothing borrowed` and the collateral. Nobody signed in: `Sign in`.
  No answer yet, or no row in it (the wallet has not said the
  account's balances): `…`, never an empty account.
- NOT SHOWN, AND WHY. The time interest alone brings a cover
  (`Owes.dueAt`): the page draws none, so the terminal has no words
  for it. How the
  exchange files a loan (`Owes.details`): never. The rate a year, the
  entry price, what the account's orders hold: not asked for by the
  order, the page has them.
- THE HISTORY SCREEN SAYS A FORCED COVER (part 3, 22.4):
  the line `Forced cover`, its market, the amount what the exchange
  sold of the collateral with `−` (base where it sold base, quote
  where it bought base back), the price the cover's own; under it
  `Repaid` with what of the loan was paid back (the loan's token) and
  `Charge` (the token sold, as the line names it). Tested for a short and for a
  purchase on loan
  (`the_history_says_a_forced_cover_what_it_sold_what_it_paid_back_and_its_charge`),
  against the plugin's own line; red under each of 11 faults in the
  terminal's model (the words; the amount of the other token, always
  the quote, with `+`, or what was paid back; the charge not drawn,
  in the loan's token, its token or its figure not read).
- THE MARKET'S TRADES SAY A FORCED COVER (22.6): a cover's row is a
  row of `Trades` like a trade's (the cover's own time, `Sell` or
  `Buy`, its own price, the base it was of) with `Forced cover`, the
  history's words, behind it; a trade's row is as it was. The market's
  query asks `cover` with the rows. Tested for a short and for a
  purchase on loan
  (`the_tape_says_a_forced_cover_in_the_historys_words_and_a_trade_as_before`):
  the side, the amount and the time against the exchange's own event,
  the price the plugin's of that row; red under each of 3 faults in
  the terminal's model (a cover's row saying nothing behind it; a
  trade's row saying the words too; the mark not taken from the
  answer) and of 2 in the mock's read (a cover's side turned; its
  quote said as its base). The screen is opened after the cover, so
  the rows are the node's read; the fold is the plugin's own tests'.
- NO ACTION IS ON THIS SCREEN: funds are not moved in or out of the
  margin account from the terminal, and the terminal's order form
  places spot orders only. Neither was ordered.
- THE QUERY (`queries::position`, prepared against the published
  schema): `positions(market) { market held owes { token amount
  interestDay level holds at { base quote } inADay { base quote } } }`
  and `marginMarket(market) {
  openMarginPpm }`, open while the screen is shown and withdrawn when
  it is left; with nobody signed in it is not opened. COST: the
  plugin answers it from the open market's picture and the wallet's
  live balances, as the page's; no scan, no read of its own.
- WHOSE ACCOUNT: the answer says its market, and an account is drawn
  under its own market alone (while the next market's answer is out,
  the one before is not shown). Another person signed in: nothing of
  the one before is kept.
- NOT LIVE is marked by the answers the screen already stands on (the
  market's, the person's own lists), with the same key; the account's
  own answer adds no mark of its own.
- Tests (`cli-view/tests/screen.rs`). The figures on the screen are
  compared with what the plugin says of the same account at the same
  moment (the plugin's are held to the chain in its own tests, 18.7).
  `a_markets_margin_screen_says_what_is_borrowed_its_cost_a_day_the_collateral_and_the_level`
  (nothing in it; funds moved in; the largest short sale; the price
  moved against her; nearly all paid back; the way in and out and the
  queries open),
  `a_loan_of_the_quote_is_said_in_the_quote_and_its_collateral_in_the_base`,
  `the_margin_screen_shows_the_open_markets_account_of_who_is_signed_in_and_no_other`,
  `a_margin_account_the_wallet_has_not_said_is_not_shown_as_an_empty_one`,
  `a_margin_level_is_said_in_times_cut_to_two_places`.
  Red under each of 52 faults in the terminal's model, one at a time.
  READ FROM THE ANSWER: what is borrowed from the interest and the
  interest from what is borrowed; the level from another figure;
  `holds`, the token owed, the account's market, what a loan must
  have, each not read; the two balances changed about. DRAWN: the loan
  in the market's other token, or always in the base; a token by its
  own name; the two lines saying each other's figure; the interest not
  said to be of a day; a token the account holds none of said as
  collateral; the quote alone; the two tokens' names changed about;
  nothing held said as 0; two holdings not said as a sum; an amount
  cut to two places; "Under" said where it holds, saying the level, or
  the level's line saying what a loan must have; the level's line left
  out; an account not answered yet said to have nothing borrowed;
  nothing borrowed not said; another market's account shown; nobody
  signed in not told to sign in; the head not naming the market; the
  not-live mark not drawn there. THE LEVEL'S WORDS: rounded up; one
  place; the largest figure not said as over, or said as any other;
  the figure under it said as over too; thousands not grouped. KEYS
  AND QUERIES: `m` not opening it; `Esc` leaving to the list; the
  account asked for with nobody signed in, or on every screen of the
  market; the market's own query not open there; the market's screen
  and its hint not naming the key; the account's hint not saying the
  way back; another person keeping the account of the one before. And
  each of the seven words changed.
  THE FORCED-COVER PRICE'S LINE (part 3) is held in the first two of
  those tests (a loan of the base and one of the quote, and the loan
  nearly paid back, whose price is in the millions), against what the
  plugin says at the same moment. Red under each of 8 faults in the
  terminal's model: the price read upside down; the price and the
  price a day on each shown as the other; no `≈`; the day on not
  said; the price said in the base's places; no line at all; no line
  where the level is over the largest figure.
- NOT TESTED: a loan of which the plugin says NO price (no play
  reaches one: section 22), so the screen without the line beside a
  loan is not seen; an account whose `positions` field fails outright (it is
  read as no row); a level between 1,000x and the largest figure on
  the screen itself (the words alone are tested there). NOT RUN: the
  screen in a real terminal host (`module.rs` draws what the model
  says and is not built here).

## 21. No amount is offered that the order's own minimum refuses (2026-12-20)

Ordered by the coordinator (20 Dec). The most a refusal offers must
never be under the smallest order at that price, where the order of
that amount would be refused again; and where none passes for that
reason the refusal says the smallest order. The comparison is the
plugin's, which holds the book and the rules; a page makes none.

- WHAT WAS SO ALREADY: `most` is said only where the order of that
  amount runs through on the model as the person (18.1), so an amount
  under the smallest order was never offered: `most` and `mostBorrow`
  were null there, with nothing saying why.
- THE NAME ADDED: `Refusal.leastOrder`, last in its shape. Nothing is
  renamed or dropped. It is NOT `least`, the least LOAN of
  BORROW_TOO_SMALL.
- WHAT IT SAYS: none passes, for the smallest order of this kind at
  this price is too large. Under it the service refuses the order as
  too small; from it on, as too large. UNIT: atoms of the BASE token,
  the unit the order's `amount` and `most` are in, whichever side.
- WHERE IT COMES FROM: the service tests an order's size before any
  test that says too much (the model's `place` and `take`: `order too
  small` comes first). So in the search for `most` every amount under
  the smallest order counts as not too large, and where the largest
  such amount is itself refused as too small, one atom more is the
  smallest order: the size test let it through (it is refused as too
  large). No figure of the plugin's own: the two refusals are the
  model's, of this same order. A LIMIT ORDER: the model's `too_small`
  (the minimum at its price, `Quote.minimum`). A MARKET ORDER: the
  model's `least_take`, measured on what the order HANDS OVER, the fee
  in it (`Quote.leastTake`: of a sale base atoms, of a purchase QUOTE
  atoms): said here as the amount of base whose order hands over as
  much on the book as pictured (a sale's least of 10,000 with a 0.1%
  fee: 9,990; a purchase's least of 100 quote atoms at a price near 2:
  49 base atoms). COST: none. The run of the largest amount was made
  already; its refusal is read.
- WHEN IT IS SAID: of an order's quote refused with a kind that says a
  `most` (UNDER_OPENING, COLLATERAL_IN_USE, DEBT_LIMIT,
  UNDER_MAINTENANCE, RISK_GROUP_FULL, POOL_LENT_OUT), where no amount
  from the smallest order up passes. That is also so where no amount
  at all is not too large: the smallest order is then one atom, and 1
  is said (met only where the least loan and the least a market order
  hands over are one atom each). A `most` EQUAL to the smallest order
  is offered, and nothing more is said.
- WHEN IT IS NULL THOUGH NONE PASSES: the smallest order is not too
  large, and the order of the largest amount that is not too large is
  refused for something else. MET: its loan would be under the least
  loan (`marginMarket`'s `minBorrow`). With the model's default least
  loan of 10,000 atoms, which is over most smallest orders, this is
  the usual case of a small collateral: `most`, `mostBorrow` and
  `leastOrder` are then all null and the refusal's kind and `more`
  are what a page has. NOT MET: a limit order that would neither
  trade nor make a share at its level (the model says `nothing done`,
  not too small).
- NO CASE WITHOUT A SINGLE SMALLEST ORDER was found: for each kind of
  order the model refuses too small an order by one test, which a
  larger amount passes.
- THE MOCK answers no refusal's figures (`most`, `more`, `leastOrder`
  are the plugin's, made on the picture): nothing in it changed. THE
  TERMINAL words no refusal of a margin order: its order form places
  spot orders only and its quote asks for `refused` alone; nothing in
  it changed.
- Tests (`client-plugin/tests/margin.rs`), each figure held to what
  the CHAIN does with this same order from the margin account: one
  atom under `leastOrder` it says `order too small`, at `leastOrder`
  it refuses for the collateral; a `most` it makes, and one atom more
  it refuses for the collateral.
  `a_limit_sale_on_loan_is_offered_from_the_smallest_order_at_its_price_on`
  (none passes; then collateral an atom at a time: the first amount
  offered IS the smallest order; then the least loan set one atom
  over the smallest order: none passes and no smallest order is
  said, and the order of that size says BORROW_TOO_SMALL with no
  smallest order),
  `a_limit_purchase_on_loan_under_the_smallest_order_at_its_price_is_not_offered`,
  `a_market_sale_on_loan_under_the_least_it_may_hand_over_is_not_offered`
  (and the least raised to all that the sale of the most hands over:
  still offered; one atom more: none passes),
  `a_market_purchase_on_loan_under_the_least_it_may_hand_over_is_not_offered`
  (the least in quote atoms, the figure in base atoms),
  `where_no_amount_at_all_passes_the_smallest_order_is_said_all_the_same`,
  `a_refusal_that_offers_no_most_says_no_smallest_order` (NOT_OPEN,
  OFF_GRID, OWES_OTHER), and one line in
  `one_and_a_quarter_is_held_after_the_movement_and_the_figures_are_the_chains`
  (a refused move says none).
  Red under each of 20 faults in `preview.rs`, one at a time: the
  smallest order never said; said one atom under; one atom over; said
  as the quote's own figures have it (a market order's as what it
  hands over, a purchase's in the quote token); the most, or a loan
  of it, said beside the smallest order; the refusal named as another
  kind; a smallest order said where an amount passes; the most one
  atom over; one atom under; a most equal to the smallest order not
  offered; a smallest order said where it is the least loan that
  refuses; another refusal taken for too small an order; nothing said
  where no amount at all is not too large; an amount under the
  smallest order counted as too large in the search for the most; and
  a smallest order said by a loan under the least, by a loan of the
  other token, by a price off the grid, by every refusal, by a
  refused move.
- NOT TESTED: `leastOrder` beside the other kinds that say a `most`
  (COLLATERAL_IN_USE of an order, DEBT_LIMIT, UNDER_MAINTENANCE,
  RISK_GROUP_FULL, POOL_LENT_OUT: no play reaches them with a small
  amount; the code is the same for all six); a post-only order; a
  limit order that crosses the book; the `nothing done` case above.

## 22. Margin part 3 under the plugin, and the forced-cover price (2026-12-20)

Ordered by the coordinator (20 Dec). The plugin's branch took the
model's part 3 (forced covers) by a merge of the covers tip, and says
the forced-cover price from the model's one function.

### 22.1 What standing on part 3 needed

The merge met no conflict. To build and pass on the model of part 3:

- THE PARAMETERS are 25: `coverMin` and `chaseWindow` are read (read
  4) and unpacked (event 16) after the 23, into `MarginParams.cover`.
- EVENT 10 has a trailing `ratio` and read 6 a `ratio` (18.4, 6 and
  10). The picture keeps it by market (`Mine.ratio`; no row: none
  written), drops it with the loan, and the dry run files the person's
  loan with it. `agrees` (the fold against a reload) compares it.
- DROPPED, with no second way left: the refusal text `a cover is due
  and part 3 is not built` is gone from the model, so `refusal::COVER_DUE`
  (the api's constant and the kind a page was given) is gone from the
  plugin. A page that named the kind names nothing now; no refusal of
  part 3 is a person's to meet for a cover (the model's `cover::text`).
- THE ORDER OF ONE ACTION'S EVENTS is part 3's (18.4). The plugin
  folds by number and never by place, so nothing changed for it.
- THE MOCK packs what the model sends: events 7 (`{ market, token,
  top: i64, low: i64, since }`, to everybody), 13 (`{ market, token,
  cause: u8, time, bought, sold, fee, charge, from_pool, crossed,
  part_ppm: u32, accounts: u32 }`, to everybody) and 15 (`{ account,
  market, token, sold, repaid, charge }`, to its account alone); and
  answers `market.chase` from the model's `cover::chase_rows`. The
  plugin reads 7 (22.4), and of 15 only that a cover of the person's
  loan was made and in which market (22.4): the history's line of a
  cover is the index's, as every line is. 13 (with its trailing `seq`,
  21 Dec) it reads for the tape's row (22.6).

### 22.2 The forced-cover price: what it is, in a trader's words

`Owes.at` is the price at which the exchange would sell a first part
of the collateral to pay the loan down, said as the two reserves of a
pool standing at that price (a page divides quote by base).
`Owes.inADay` is the same a day on, should nothing else change.
`Owes.dueAt` is the chain time at which interest alone brings it, the
price standing still: the time of the picture where a cover is due
already; null where interest never brings it. `MarginQuote.atAfter`
and `inADayAfter` are the same two figures of the market as the order
would leave it. Null: nothing is owed (after the order), or no price
brings a cover.

IT IS AN APPROXIMATE FIGURE, and a page draws it with "≈":

- it is a price of the market's SLOW AVERAGE (ten minutes by default,
  `slowWindow`), not of the last trade: a trade through that price
  brings no cover until the average follows;
- it MOVES WHEN OTHERS BORROW OR PAY BACK the same token in the same
  market, with nothing of the person's own changing: the rule tests
  the pool as it would stand had ALL that is owed of the token been
  bought back from it;
- a forced cover in part of the group the loan is filed with writes it
  anew;
- the day on and the due time hold today's stored interest rate still,
  and the rate moves: the day-on figure holds only if nobody touches
  the market in the day, no cover falls due, nobody else borrows or
  pays back the token and no trade moves the pool;
- it is as of `asOf` (18.2): nothing reads a clock.

### 22.3 Where it comes from, and what the picture holds for it

`preview::cover_line`: `Model::line_of("me", market)` of the dry run's
model, then `cover::forced_cover(of, time, no faults)`. For a position
the dry run is the picture as it stands and `time` is `asOf`; for an
order's quote the order is run on the dry run first (as its other
figures are) and the same is asked of what it leaves, at the same
time. The plugin adds, divides and compares nothing.

What the function reads, and where the picture has each from:

| The function's | The picture's | Kept live by |
|---|---|---|
| the token owed, the group's number | read 6 | event 10 |
| the group's written figure, else the ladder's of its number | read 6's `ratio`, else `margin::rung` | event 10's `ratio` |
| the token's debt row (all that is owed, all units, the rate, its time) | read 5 | event 11 |
| the market's kept product and fee | the market's row | the pool's event |
| the position parameters | read 4 | event 16 |
| the reserve at the slow average (for the due time) | read 3's `slow` | event 8 |

Only `ratio` was missing before part 3. Nothing else was added to the
reads; no event is folded that was not.

- COST: one dry-run model built from the picture (as every figure of
  the position is), and the function's own searches: 64 halvings for
  each of the two prices and at most 32 for the due time, each one
  run of the rule's test. No read, no scan, nothing kept.
- `dueAt` IS THE FUNCTION'S OWN ANSWER. The service's read `coverLine`
  cuts a time more than a year off to 0; the plugin does not ask that
  read and cuts nothing: a time decades off is said as it is.
- LIMITS. Who else is filed with the person is not pictured (18.2):
  the price needs only the group's figure, which event 10 gives, so it
  is right all the same. A cover of the person's group made by another
  person's action reaches the picture by event 10 sent to the covered
  account (tested on the mock, 22.5).

### 22.4 The forced cover itself in the picture

- WHAT THE PERSON OWES AND HOLDS after a forced cover is as the chain
  has it, and the price anew (event 10 with its `ratio`, event 11, the
  wallet's balances): tested.
- A TRADE BACK AFTER A COVER PAYS MORE THAN THE FEE, AND A QUOTE SAYS
  SO. In a trader's words: when the exchange has sold collateral into
  the pool, whoever trades the other way in the next ten minutes
  (`chaseWindow`) does not get the price the forced sale left; he is
  held to the price before it, on a line that falls to the pool's own
  price over the window, and the pool keeps the difference. The
  picture keeps the market's no-chase rows by token (`Two.chases`:
  read 7a at the load, event 7 after; a row is written over and never
  removed) and gives them to the dry run, where the model's own take
  charges what the service charges. What is paid over the fee is in
  the quote's `surcharge`, as the price surcharge is; no new field.
  (`Quote.fee` is the take's whole fee as the model's answer says it,
  THE SURCHARGE IN IT; `Quote.surcharge` is that part of it, read as
  what the dry run added to the market's surcharge pot of the token
  handed over. A page that draws both does not add them.)
  COST: a row a token (two a market at the most) kept by key; nothing
  read again, nothing scanned. The line is read at `asOf`: in a silent
  market the quote stands still, as every figure does.

- THE HISTORY SAYS THE FORCED COVER. `Entry.what` gains
  `FORCED_COVER`, a line of the person's history made by an action of
  ANYBODY's (the exchange's doing). `side`: SELL, base was sold (quote
  was owed); BUY, base was bought back with quote (base was owed).
  `base`, `quote`: the two amounts, the one sold and the one paid
  back, the charge in what was sold; `avg`: the cover's own price;
  `token`, `amount`: the token owed and what of the loan was paid back
  (`incoming` false); `repaid`, `loanToken`: the same, as on every
  margin line; `interest` null (the exchange says none of a cover's
  payment); `fee`: THE CHARGE, and `feeToken` (NEW FIELD of `Entry`,
  last; null on every other line) the token it is atoms of, which is
  the token SOLD. NOTHING IS CONVERTED: the page's own shape had the
  charge "in the quote token"; a long's cover sells base and its
  charge is base. The coordinator's ruling (20 Dec): passed on as the
  exchange says it, the token named in a field.
  WHERE THE LINE COMES FROM: the exchange's index (`me.history`, a new
  kind COVERED: 18.4), like every line, so a reload reads it too.
  The mock's index writes it from the model's event 15. HOW THE PLUGIN
  KNOWS TO READ AGAIN (21 Dec): the exchange's own event 15, sent to
  the covered account, of which the plugin takes the account and the
  market (`wire::Covered`, `Ev::Covered`). It makes the lines due as of
  that block AND names the market (`Lines::note(block, market)`, as an
  action of the person's own does), so the read asks how the index
  stands in that market beside the lines: where it has not taken every
  record handed over, `historyState.behind` is true, as for any other
  line. Nothing asks again by itself (no clock, no later block); the
  person's next action or Refresh reads. (The wallet's live answer
  says the margin account's balance moved and makes the lines due too,
  as before; it names no market and so could not say "behind".) COST:
  nothing kept and nothing scanned; one read of the newest lines for
  the block, the same read every other note makes.
- THE TERMINAL (`cli-view`): `Forced cover`, the market, what was sold
  with `−`, the cover's price; under it `Repaid` what of the loan, and
  `Charge` in the token it was taken in.

### 22.5 Tests

`client-plugin/tests/margin.rs`, on the mock playing the model:

- `the_forced_cover_price_of_play_a_is_the_models_to_the_atom`: the
  model's own play (a) (`scenarios2::play_streams`, its world: a pool
  of 1,000 BTC and 54,000,000 USD, 8 and 4 decimals) through the
  plugin's presses. Right after the loan `Owes.at` is, to the atom,
  what the model's test has: the purchase on loan 1,126.22973418 BTC
  and 47,947,588.6322 USD (a price of 42,573.54); the short sale
  892.21002106 BTC and 60,523,866.2706 USD (67,835.89). All three
  figures equal the function on the chain's rows; the quote's
  `atAfter` and `inADayAfter`, asked before the press, are `at` and
  `inADay` read after it.
- `the_forced_cover_price_moves_when_another_borrows_the_same_token`:
  an order that leaves nothing owed says no price after it; another
  person's loan of the same token moves her price (it is no longer
  the function on her rows of before, and is the function on the new
  rows).
- `a_forced_cover_in_part_changes_what_is_owed_and_writes_the_price_anew`:
  play (a) on, hour by hour, until another person's sale covers her
  in part: the fold is the reload's; a figure is written on her group;
  what she owes and holds are the chain's; the price is the function
  on the chain's rows.
- `a_trade_back_after_a_forced_cover_is_quoted_as_the_chain_charges_it`:
  play (a) to her first cover; the picture kept by events is the
  picture a reload reads (the no-chase row among it); a purchase right
  after is quoted, to the atom, as the chain would charge it at the
  picture's time (amount, cost, fee, and what is paid over the fee,
  which is not nothing); then, once the covers have ended and ten
  minutes more have passed, the row still stands in the picture and
  on a reload, and the same purchase pays the fee alone, in the quote
  as on the chain. Red under each of 14 faults: the rows not given to
  the dry run, given under the other token, or given as written at
  the picture's time; event 7 not folded, folded for another market,
  taken for another number, its two prices swapped, its time not
  read; the load reading no row, swapping the prices, or not asking;
  the mock sending no event 7, swapping its prices, or leaving out a
  row whose window has ended.
- `a_forced_cover_is_a_line_of_the_covered_persons_history`: play
  (a), long and short, to her first cover by another's trade, and
  five minutes on a second by another's poke. Her history, she having
  done nothing, is exactly the chain's events to her (sold, paid back,
  charge; the side, the token owed and the token of the charge by the
  loan's side), newest first and not said to be behind; what the lines
  say was sold is what left her margin account; a cover's line without
  its loan's token is refused. Red under each of 19 faults: in the
  plugin, the side not said; the base named as the token owed; the
  amount what was sold; said to have come in; the charge not said,
  named in the token owed, or naming no token; the price upside down;
  interest said as 0; the line said as a trade; the two amounts
  swapped; the line read as a payout; a line without its loan's token
  taken. In the mock: no line for a covered account; the line written
  for the sender; sold and paid back swapped; no charge; always a
  sale; the charge said as what was paid back.
  NOT RED, and so not claimed: an action that covers and hands the
  index no record of its own otherwise (the mock makes one for it; a
  poke that covers from the pool hands one anyway, and no play of
  mine covers through resting orders alone).
- `a_forced_cover_whose_record_the_index_has_not_taken_leaves_the_history_behind`
  (21 Dec): play (a), long. Her first cover (another's trade) the
  index took: its lines, nothing behind. Then the index stands still
  and another's poke covers her again: the lines are those of before
  and `behind` is true. The index runs again in a block the device
  hears nothing of, and she asks: both covers' lines, nothing behind.
  Red under each of 9 faults, one at a time, each file put back. In
  the plugin: event 15 not noted, noted without its market, or noted
  for another market (`lib.rs`); looked for under another number, its
  token read as its market, its account read wrongly (`wire.rs`);
  asking again reading nothing, an index that has taken every record
  still said behind (`history.rs`). In the mock: event 15 sent under
  another number. NOT TESTED: that event 15 of ANOTHER account is left
  alone (the mock sends it to its account only, so none reaches the
  plugin; the arm compares the account as the order's does).
- Two older assertions now hold the figures instead of their being
  null (`what_is_owed_has_the_interest_in_it_as_of_the_chains_time`,
  `a_margin_order_borrows_at_its_posting…`).
- Red under each of 26 faults, one at a time, each file put back. In
  the plugin (`preview.rs`): the price and the price a day on each
  said as the other; the due time never said; a due time said where
  none is; the price asked at another time than the picture's; the
  price after an order asked of the market before it, or at another
  time; the two after-figures each said as the other; a price said
  after an order that leaves nothing owed (each of the two); the
  figure a cover wrote not given to the dry run. (`wire.rs`): the
  figure not read from event 10; not from the load; its limbs read in
  the high half; its decimal text misread; the two new parameters
  swapped, or either not read. (`picture.rs`): a debt row another
  group joined not folded; the written figure kept after the loan is
  gone or forgotten while it stands. In the mock: the read saying no
  written figure; event 10 packing none; one packed where none is;
  the two new parameters packed swapped; the model not told the
  block's time.
- NOT TESTED: a loan with no forced-cover price (the function says
  none only where the group holds with nothing left in the pool; no
  play reaches it); `dueAt` null beside a price in the model's own
  world (it is null in the older test's world and a time in play
  (a)'s; both are held to the function); a cover of the person's loan
  WHOLE (the play covers in part); the figures against a press that
  lands a block later (18.2's one-atom fact holds here too); a trade
  back that hands the pool BASE (after a short's cover); two no-chase
  rows at once; a cover made in the person's OWN action (the line
  would come before her own line of it).

### 22.6 Forced covers among the market's recent trades (21 Dec)

Ordered by the coordinator: a cover's sale is a row of the market's
tape, marked as a cover. First stopped (part 3 as merged then gave a
cover no number among the trades and no read that held past covers);
built on the model's tape step (`ex_model::tape`), merged here: event
13 with a trailing `seq`, the ring keeping a row for each cover, the
read's `cover`.

- IN A TRADER'S WORDS. When the exchange sells collateral (or buys
  back what was sold short) to pay a loan down, that sale is among the
  market's recent trades like any other, and is said to be a forced
  cover. Its price is what that sale itself got on average, its fee
  in it: not a price the market's trades reached. Its time is the
  second the cover was made, which can be earlier than its block's.
  IT FEEDS NOTHING ELSE: not the last price, not the day's high, low
  or volume, not a candle, not a pool point, not a row of the market
  list. Unchanged on purpose for now (the coordinator's order).
- THE SHAPE: ONE NEW FIELD, `Trade.cover`, a `Boolean!` and the last
  field of `Trade`, named as the exchange's read names it: true, a
  forced cover's row; false, a trade's. No other field changed its
  meaning for a trade. The query is as it was with the field added:
  `trades(market, last, before) { seq side base quote px { m x text }
  time cover }`. On a cover's row: `side` SELL where the quote was
  owed (base was sold for it), BUY where the base was owed (it was
  bought back); `base`, `quote`: the two amounts, in the base and in
  the quote (the fee is in what was sold, the charge is not); `px`:
  the cover's own average, the quote over the base, printed as every
  price is; `time`: the cover's own; `seq`: its own number.
- THE NUMBERS. `seq` is ONE sequence for trades and covers: the trade
  made after a cover in its block carries the number after. A COVER
  ONE OF WHOSE AMOUNTS IS 0 HAS ITS NUMBER AND NO ROW (a price of 0 is
  never on the tape), so the numbers of a block can have gaps.
  `before` takes any number: a trade's, a cover's, or one with no
  row.
- WHERE IT COMES FROM. Event 13 (18.4; `wire::CoverMade`,
  `Ev::CoverMade`) and `picture::Trade::of_cover`, which calls the
  model's `tape::Row::of_cover(the market's base token, token, time,
  bought, sold, seq, no faults)` and copies its answer: the plugin
  works out no side, amount or price itself. The row goes into the
  open market's tape under its number (`Open::apply`) and into nothing
  else. A reload reads the same row from `trades` (18.4, 7b), where
  `cover` is required. The picture's row has the mark, so the fold
  against a reload (`agrees`) compares it.
- COST. One row by key in the tape's map (by number), as a trade's; a
  page is a range of that map. Nothing scanned, nothing read again.
  The device keeps the newest 500 rows, covers among them.
- LIMITS, AND WHAT WAS FOUND.
  1. A PAGE OF OLDER ROWS KEPT ON THE DEVICE BEFORE THIS STEP
     (`ClosedPage`, key `t/<market>/<before>`: kept as the node gave
     it and never read again) has rows without `cover`, which is no
     answer the plugin takes: that older page failed on that device
     until its cache was erased (`forget`). MENDED, 22.8: such a page
     is dropped and asked of the node again, once. (Still no second
     way of reading: the earlier form is not read, it is replaced.)
  2. NOT OF THIS STEP, found by its tests: "the node has none older"
     (`Reached.trades`) was set where a market is opened with fewer
     than 100 rows and was not cleared when a later reload put the
     newest 100 in the tape's place; rows the node still had under
     them were then not asked for. MENDED, 22.9.
  3. THE JOIN WITH THE REAL SERVICES (`tests/`, not run): the read's
     text now asks `cover`, event 13's bytes end with `seq`, and a
     trade's `seq` after a cover in its block is one more: it is red
     against a service without the model's tape step.
- THE TERMINAL: section 20.
- TESTS (`client-plugin/tests/margin.rs`, on the mock playing the
  model; what a view is told is held to THE EXCHANGE'S OWN EVENTS,
  every event 3 and 13 the chain sent, read by the test's own hand: a
  cover's side and amounts by the token owed, its price the quote over
  the base, its own time, marked; no row where an amount is 0):
  - `a_forced_cover_is_a_marked_row_of_the_tape_and_feeds_nothing_else`:
    play (a), long. Another's trade covers her: the tape a view is
    told has the cover's row and, under the number after, that
    action's own trade, not marked; the picture kept by events is the
    picture a reload reads. Another's poke covers her in a block with
    no trade: the last price, the close before today, the day's
    figures and the hour's candles are what they were. Two covers of
    nothing (the mock is told them: 18.5) and a trade in one block:
    each took a number, what was made next carries the number after,
    neither has a row in what a view is told, and the fold is the
    reload's.
  - `a_shorts_forced_cover_is_a_purchase_on_the_tape`: play (a),
    short: the cover's row is BUY, the base what was bought, the quote
    what was sold for it, its own price and time, marked; the fold is
    the reload's.
  - `the_pages_of_the_tape_cross_a_forced_cover_and_a_number_without_a_row`:
    more rows than a page on the chain before the device opens the
    market, arranged so that the oldest of the newest 100 is a trade,
    the number under it has no row and the row under that is a cover.
    The first page is the newest 100. The page under it is the older
    rows, the covers marked, read from the node in ONE read whose text
    is the read of 18.4 (7b) with the oldest number held. From the
    picture then, a page asked with the number that has no row begins
    with the row under it, and a page asked with a cover's own number
    begins with the row under the cover. A row of the read without
    `cover` is refused.
  - The older tests that compare the fold with a reload after a cover
    (`a_forced_cover_in_part…`, `a_trade_back_after_a_forced_cover…`)
    now compare the cover's row too.
  - Red under each of 30 faults, one at a time, each file put back.
    In the plugin (`picture.rs`): event 13 not folded; the cover's row
    not marked; a trade's row marked; the row made with the quote
    token as the market's base; bought and sold the wrong way round; a
    cover feeding the last price and the day; a cover feeding the
    candles; the row carrying the time of the newest event heard; the
    row kept under the number after; a cover of nothing given a row.
    (`wire.rs`): event 13 looked for under another number; its two
    amounts read each as the other; the read's rows taken unmarked;
    the read not asking the mark; a row without the mark taken as a
    trade; a market opened with one row fewer than a page.
    (`query.rs`): a view told every row unmarked; a page beginning
    with the row of the number asked; the older page asked with the
    number after the oldest held; a page asked with a number that has
    no row, or with a cover's number, beginning at the top.
    (`lib.rs`): an older page's rows not kept; a short older page not
    saying the node has none older; only an empty older page saying
    so. In the mock: event 13 packed without its number; the ring
    keeping no row for a cover; the read marking no row; the cover of
    nothing not taking its number; the ring keeping a row for a cover
    of nothing; event 13 sent under another number.
  - NOT TESTED: a cover of ANOTHER market than the open one being
    left out of its tape (the tests have one market with covers); the
    tape's 500 on the device and the ring's 240 with covers among the
    rows that leave (the model's own test holds the ring's); a cover
    of nothing as a play of the model (none makes one); the tape a
    view is told after a real reload of the subscription (the fold is
    held to a fresh read of the node by the plugin's own reader
    instead).

### 22.7 The model's margin sums a caller uses (21 Dec)

The covers model's `4c6b29f07b` (merged here) writes each rule a
service calls as ONE function of `ex_model::margin`: `loan_units`,
`paid_part`, `fetched`, `fetched_at`, `rate_periods`, `lent`,
`placed_kind`. Ordered by the coordinator: where the plugin had its
own copy of one of these sums it calls the model's function.

- FOUND, ONE: an order's kind read back from its row's number (a
  margin order's row says its kind two up). It was written three
  times here (`query.rs` the kind's word, `picture.rs` whether the
  order is of the margin account, the mock's read) and once the other
  way (`wire.rs`: the read's two words made into the row's number).
  NOW: `placed_kind` is called where the row's number arrives, the
  order's event (`picture.rs`, `Mine::apply`), and in the mock's read
  (`mock-backends/src/ex.rs`, `order`). The picture's order keeps the
  two APART (`MyOrder.kind`: as placed; `MyOrder.margin`), as the read
  says them, so nothing here makes a row's number any more and
  `KIND_MARGIN` is named nowhere in the plugin or the mock.
- NO COPY OF THE OTHER SIX. A quote before a press plays the model's
  own run on the picture's rows (18.2), so a loan's units, what a loan
  fetched or will fetch at an order's price, a payment's part of what
  a position cost and the rate's periods are the model's lines by
  construction; what the pool has lent is `Book::lent` (the preview's
  pool row), which the model says keeps its form. The history's lines
  are the exchange's transfers and events as they are (18.6): no sum.
- NOTHING A VIEW IS TOLD CHANGED: `Order.kind` and `Order.mode` are
  as they were.
- GUARDED BY THE TESTS THAT WERE THERE
  (`the_picture_folded_event_by_event_is_the_picture_a_reload_reads`,
  `a_margin_order_borrows_at_its_posting_and_the_quote_says_so_before_the_press`),
  red under each of five faults, one at a time: an order heard of by
  its event taken for a spot order; such an order keeping its row's
  number for its kind; the read's margin order taken for a spot order;
  the mock saying every order's mode SPOT; the mock saying the kind by
  the row's number.

### 22.8 A kept page that is no answer any more (21 Dec)

Ordered by the coordinator, on limit 1 of 22.6.

- WHAT. A page of closed records is kept on the device as the node
  gave it and is never read again (`ClosedPage`). One kept under an
  earlier form of the read can not be read by this plugin: such a page
  is now DROPPED AND ASKED OF THE NODE AGAIN, ONCE. What the node then
  says is the answer: a page that can be read is kept in the other's
  place; one that cannot is that query's failure, in the reader's
  words, and nothing is kept of it. Nothing is asked a second time by
  itself: the failure stands, like every failed read, until the person
  refreshes or a view opens a query (10).
- WHERE. `lib.rs`, `closed_page`, which now takes the page's reader and
  answers its rows: kept page readable, its rows; else erase, one
  read, read it, keep it. A PAGE THE NODE GIVES IS NOW KEPT ONLY IF IT
  CAN BE READ (before: kept first, read after, so a page that could
  not be read stayed and failed for good).
- THE SAME FUNCTION SERVES THE TWO SERIES (older candles, older pool
  points: keys `c/…`, `p/…`), so they go the same way. There is one
  way of keeping a closed page, not one for the tape and another
  beside it.
- COST. One row by its key, as before; where the kept page cannot be
  read, one erase by key and one read of the node. Nothing scanned,
  nothing on a clock.
- THE TEST HOST can now answer a read in another form than it is
  asked in (`Host::reform`, tests/common/mod.rs): a node whose
  services are of another version.
- TEST (`client-plugin/tests/margin.rs`,
  `a_kept_page_of_the_tape_that_is_no_answer_any_more_is_dropped_and_asked_again_once`;
  for a person signed in under a name the coding holds and under one
  it does not). More rows than a page on the chain; the device reads
  the page under the newest 100 and keeps it. The kept page is put
  back as the earlier form kept it (its rows without `cover`), by the
  library, and the module starts anew over the same device: the page
  asked again is the older rows as the exchange's events say them, and
  the device keeps what the node said. Then the same where the node
  itself answers in the earlier form: the page is that query's
  failure, the node was asked once (the one read's text), and the
  device keeps neither page.
- Red under each of seven faults, one at a time (`lib.rs`): a kept
  page that cannot be read being the query's failure with nothing
  asked again; the page asked again after a drop not kept; the kept
  page that cannot be read left on the device; what the node says kept
  before it is read; a node's page that cannot be read asked for once
  more; the tape's page that failed shown as no rows; (and no page
  kept at all, red where the test first looks for the kept page).
- NOT TESTED: the two series' older pages going this way (the
  function is the tape's; no test puts back an earlier form of a
  candle's or a point's page); a kept ROW the library cannot unpack
  (it fails the read, as before).

### 22.9 "None older" is said anew when a reload replaces the tape (21 Dec)

Ordered by the coordinator, on limit 2 of 22.6.

- WHAT. A market opened with fewer rows than a page has none older at
  the node, and the node is not asked for a page under them. That was
  said of the tape that answer made. WHEN A RELOAD PUTS ANOTHER TAPE IN
  ITS PLACE, IT IS SAID ANEW by that answer: fewer than 100 rows, none
  older; a whole page, the node may have older rows, and a page under
  the oldest held is asked of it again.
- WHERE. `lib.rs`, `take`, at the open market's answer: the market is
  put into or taken out of `Reached.trades` by that answer's own
  tape. Cost: one key of a set.
- TEST (`client-plugin/tests/margin.rs`,
  `none_older_is_said_anew_when_a_reload_replaces_the_tape`; for a
  person signed in under a name the coding holds and under one it does
  not): the device opens the market with five rows on its tape, hears
  nothing while more rows than a page are made (its subscription is
  lost), and the person refreshes; the page under the oldest of the
  newest 100 is the older rows as the exchange's events say them. Red
  under each of two faults: none older, once said of a market,
  standing after the reload; the reload saying anew of another market.
- FOUND, NOT CHANGED, the same in the two series: `Reached.candles` and
  `Reached.points` are set where a series is read with fewer than 500
  rows and are not taken out when a later read of the same series (a
  reload makes one) gives a whole page. Said to the coordinator.

### 22.10 A margin order's quote wants the person's part (21 Dec)

Ordered by the coordinator, on issue 2995 (found by the join).

- WHAT. `quote(mode: MARGIN)` is run on the person's margin account and
  their loan. It took both from the picture as it happened to be: a
  view that asked the quote and nothing else of the person was answered
  AS NOBODY'S, the figures of the trade with no loan and no refusal
  (the page has the person's positions open beside the form, so it was
  not seen there). NOW THE QUOTE WANTS THE PERSON'S PART ITSELF, with
  the market, as `marginMove` does: the one subscription holds it for
  as long as a margin quote is asked, whatever is asked beside it, and
  the quote is not answered before the part and the wallet's rows are
  held. Where the part cannot be read the quote fails with the read's
  words, as `positions` does.
- NOBODY SIGNED IN: as before, and as `Quote.margin` says it. The trade
  itself is said (what the chain would make of the order for somebody
  with the funds), no loan, no refusal of a person's.
- WHERE. `query.rs`, `quote`: one want (`Root::mine`), after the
  market's. Nothing more is subscribed to for a view that asks no
  margin quote, and nothing more for the page, whose other queries hold
  the part already.
- TESTS (`client-plugin/tests/margin.rs`, the five whose names begin
  `a_margin_quote_asked_alone` and `nobody_signed_in_a_margin_quote`;
  the join's loan world on the mock; a person under a name the coding
  holds and under one it does not): the quote asked alone, asked with
  only the market on show, and asked beside the person's positions are
  one answer; what it says is borrowed, paid back, held after, owed
  after and the collateral are the chain's own (the same order on a
  copy of the chain at the time the picture is of); a purchase the
  person's collateral does not carry is refused in the chain's words.
- FOUND, NOT CHANGED. (i) A SPOT quote asked alone is answered funds
  apart, for the reason the margin one was: a sale of more than the
  person has says no refusal alone and "insufficient funds" beside
  their balances (run once as a probe; no test is kept of it). (ii) AS
  READ IN THE CODE, NOT RUN: where the wallet could not say the
  person's rows at all (`Root::funds` takes a failed answer as none), a
  margin quote is still answered as nobody's, asked alone or not;
  `Quote.margin` names the case ("the wallet has not said it"). Both
  said to the coordinator.

### 22.11 A spot order's quote and a pool entry want the person's own too (21 Dec)

Ordered by the coordinator: the sibling found under 22.10, (i).

- WHAT. `quote(mode: SPOT)` of somebody signed in was answered with
  the person left out where nothing else of theirs was asked: a sale
  of more than they have said no refusal alone and "insufficient
  funds" beside their balances. NOW A QUOTE OF SOMEBODY SIGNED IN
  WANTS THE PERSON'S PART WHATEVER ITS MODE, and with it the wallet's
  rows of the market's two tokens; it is not answered before they are
  held. `poolEntry` read the same funds behind the same condition (the
  person's part being pictured) and was not refused alone either: it
  now wants the funds, whatever else is pictured (`Root::funds`), and
  no part of the person, of which it reads nothing.
- WHY THE PART, FOR AN ORDER FROM THE EXCHANGE BALANCE. Where the part
  is pictured the spot run is made with the person's loan in the book
  (`preview::model`), and the model makes the cover an action's own
  effect makes due BEFORE the action, a spot order's too
  (`Run::act`): the refusal said is that run's. So the part is what
  the run reads, and what is answered where it is held already (the
  page, the join) is the answer it was. READ IN THE CODE: no scene was
  built in which the loan changes a spot order's refusal. The other
  way (the funds alone, and the spot run made without the loan
  everywhere) was put to the coordinator.
- NOBODY SIGNED IN: as before. The trade itself and no refusal of
  anybody's funds; a pool entry is the entry itself; and nothing is
  asked for either but the market (no list, no wallet).
- WHAT IS HELD THAT WAS NOT. A view that asks no quote and no pool
  entry: nothing (tested). A view that asks ONLY a spot quote holds,
  for as long as it asks it: the person's part of the exchange's
  subscription (their orders and what they owe), the list part (the
  configuration and the first page of markets) and the wallet's one
  live query of the person's rows (`heldBy`, of the tokens of the
  markets known: here the market's two and its share token). A view
  that asks only a pool entry: the list part and the wallet's query.
  The exchange's parts say again by the exchange's events, the
  wallet's query when the wallet's plugin says so; nothing here asks
  by the block or on a clock. The page holds all three already: for
  it nothing changes. COST: nothing kept, no index, nothing scanned.
- WHERE. `query.rs`: `quote` (its want no longer asks the mode) and
  `funds` (somebody signed in; no longer "their part pictured").
- TESTS (`client-plugin/tests/margin.rs`, the seven whose names begin
  `a_spot_quote_`, `a_pool_entry_asked_alone`, `nobody_signed_in_a_spot`
  and `nobody_signed_in_an_entry`; the join's loan world on the mock;
  a person under a name the coding holds and under one it does not):
  asked alone, asked with only the market on show, and asked beside
  the person's balances are one answer; a sale of more than the person
  has is refused in the chain's words for that order, and one they can
  make says the chain's trade and no refusal; a pool entry of more
  than they have says "insufficient funds"; what the wallet is asked
  and how many parts of the person the subscription holds, for a view
  with no dry run, with a spot quote and with a pool entry; nobody
  signed in, both, and what is asked for the entry.
- NOT CHANGED. Where the wallet could not say the person's rows a
  quote of either mode is still answered with the person left out
  (22.10, (ii)): the coordinator decides.

### 22.12 `poolEntry` has no refusal of the plugin's own wording (21 Dec)

Ordered by the coordinator.

- `preview::pool_entry` said "nothing done", in the plugin's own
  words, where the model accepted the entry and its answer was not an
  entry. THAT CANNOT BE REACHED, and the branch is gone (it is marked
  as what cannot happen). HOW IT IS KNOWN, read in the model: `step`
  hands the action to `Run::act` and the answer on unchanged
  (`step_by`); `act` answers with `act_plain`'s answer, through the
  covers or not; `act_plain` asks `before2`, which for `EnterPool`
  says a refusal of the clock's step or nothing, and then `act1`,
  whose arm for `EnterPool` is `enter(..).map(Answer::Enter)`. An
  accepted `EnterPool` is answered `Answer::Enter` and nothing else.
- Every refusal `poolEntry` says is now the model's own text, or
  "insufficient funds" for what the person lacks, or "no market".
- No test: no fault planted in the plugin reaches a line that cannot be
  reached.

### 22.13 Rows the wallet could not say are not "nothing there" (21 Dec)

Ordered by the coordinator, on issue 3015 (22.10, (ii), then run).

- THE STATE. The wallet's live answer of the person's rows at the
  exchange (`heldBy`: the exchange balance and the margin accounts)
  never said a token and says it could not: its field failed, its
  query ended, its answer could not be read. (Rows it HAS said stand
  when a later answer fails, marked not followed: that is "not live",
  not this.)
- THE RULE: "could not be read" is never answered as "nothing there",
  and never as nobody's.
- WHAT FAILED TO KEEP IT, each met by a run:
  `positions(market:)` answered an EMPTY list; `quote` of either mode
  was answered with the person left out (the trade, no refusal of
  theirs, `margin` null); `poolEntry` with the funds left out;
  `marginMove` null, "not held yet", without end. EACH NOW FAILS IN
  THE WALLET'S WORDS, as `balances` does: the field is null and the
  answer's `errors` has one entry of that field (`path`) whose
  `message` is the text the wallet gave. Nobody signed in: unchanged
  (nobody's rows are not asked for).
- WHAT KEPT IT ALREADY (run): `balances` (both forms), `walletTokens`,
  and `positions` of all markets where the wallet never said anything.
- WHAT DOES NOT REST ON THOSE ROWS, AND IS SAID AS BEFORE (run):
  `orders` (the exchange's rows; of a margin order `cancelRepays` and
  `claimRepays`, which are worked out of the margin account, are NULL
  there, not said, as before the wallet has said the account: never a
  nought), `stops` (this device's records), `history` and
  `historyState` (the exchange's lines), `hasPermission` and a
  balance's `wallet` (the wallet's other query, of what is in the
  wallet). The public fields ask nothing of the person.
- NOT A QUERY: `create_market` took an exchange balance the wallet
  cannot say as nothing and paid the whole first liquidity from the
  wallet (its own comment said so). Said to the coordinator; mended
  since: 22.14.
- ONCE THE WALLET SAYS THE ROWS (its own next answer of the query that
  stands; or, where the query ended, the next navigation, Refresh or
  action of the person's own, which ask again) the same open query
  says the true answer: nothing is started again. Nothing asks on a
  clock or by the block.
- EVERY ANSWER IN THAT STATE SAYS `followed: false` (as before): the
  page's "not live".
- WHERE. `query.rs`: `funds` and `me_in` fail where `spot` does
  (they took a failed answer as none); `position_of`, `quote`,
  `pool_entry`, `margin_move` hand the failure on; `orders` does not.
- TESTS (`client-plugin/tests/margin.rs`, the twelve whose names have
  `whose_rows_the_wallet_could_not_say` and
  `an_order_is_said_where_the_wallet_could_not_say`; the join's loan
  world on the mock, the mock wallet failing for the person; each
  under a name the coding holds and one it does not): each of the five
  fails in the wallet's words and says nothing; the wallet recovers
  and says so with the next block, and the SAME query then says what a
  module started anew reads; the orders are said throughout, the two
  figures null and then said.
- FOR THE PAGE (its half is its builder's). A failed field reaches a
  view as `data.<field>: null` and `errors[].message`. The page's
  `watch` hands that on only to a hook that takes failures: of the
  hooks concerned `quote` does (`unreadQuote`); `positions` and
  `balances` hand on an empty list, `marginMove` and `walletTokens`
  null, and `poolEntry` NOTHING AT ALL, so a press of "Enter" that
  waits for its first answer would wait without end in this state.

### 22.14 A market is not made on a balance the wallet could not say (21 Dec)

Ordered by the coordinator, on issue 3015 (22.13's "not a query").

- BEFORE (run): `create_market` took an exchange balance the wallet
  could not say as nothing, asked the WHOLE first liquidity of the
  wallet, and the market was made.
- NOW: the press is refused IN THE WORDS OF WHAT FAILED THE READ,
  before a transaction is opened and before the wallet is asked how a
  token writes an amount, or for a payment. All the wallet was asked
  is the rows (its live query). A balance that was READ and is nought
  is nought, as before: the whole amount is paid in from the wallet.
- WHAT THE NEW MARKET SHEET RECEIVES: the intent's receipt, not a
  failed call: `state` REFUSED, `refused` the text as the wallet gave
  it, `kind` none (the text is none of the service's refusals), no
  `id`, no `block`. The page words a receipt's `refused` as it does
  any (`ui/src/view.ts`): a text that begins with none of the
  library's kinds is written as it came, capital first.
- THE NEXT PRESS, once the wallet has said the rows (its own next
  answer; nothing asks on a clock), makes the market, paying in only
  what the exchange balance lacks.
- TESTS (`client-plugin/tests/intents.rs`, the two
  `a_market_is_not_made_on_a_balance_the_wallet_could_not_say_...`,
  a name the coding holds and one it does not; the played host now
  counts every transaction opened, `transactions_opened`).

### 22.15 The terminal's half: the account says so, and no press goes without its reading (21 Dec)

Ordered by the coordinator, on issue 3015. `cli-view/src/model.rs`,
`cli-view/src/module.rs`; tests in `cli-view/tests/screen.rs`.

- WHAT THE TERMINAL DID IN THAT STATE (22.13), each met by a run: the
  Margin screen said `…` and no more; the order form `Available 0`;
  the pool `Your shares 0`; the Balances tab printed what the wallet
  failed with, as it came, as a line like any other; ENTER ON THE
  ORDER FORM SENT THE ORDER, with no reading of it held, and it was
  applied; leaving the pool said "More than your shares". Enter on
  the pool's entry did nothing and said nothing (met where the
  reading had not come; one that failed was held as none, the same).
- NOW, WHEREVER A BALANCE OF THE PERSON'S WOULD BE SHOWN (the Margin
  screen, `Available`, `Your shares`, the Balances tab): the figure
  is `—`, and the screen says `NO_BALANCES`, "Balances not
  available", once. THE WORDS ARE THE PAGE'S (`ui/src/view.ts`,
  `NO_BALANCES`, as its builder has them; one constant here). Under
  them stands what failed the read, as it came: the screen's ONE DIM
  LINE (`model::detail` names it; `module.rs` draws it dark grey, as
  the other apps' terminal views draw what is secondary). The
  terminal has no fold for details.
- ONE SOURCE for that: the `balances` of the query that is open on
  every screen (`Slot::Mine`).
- A READING THAT FAILED (`quote`, `poolEntry`) IS HELD AS ONE THAT
  COULD NOT BE HAD (`Quoted.unread`, `Entered.unread`; the page's
  `Quote.unread`), not as none: no figure of it is drawn, and Enter
  sends nothing and says the same words. They are the same words
  whatever failed the reading (no scene of the played host fails a
  reading where the balances were read).
- NO PRESS GOES WITHOUT THE READING. Before, `send_order` sent
  whenever no reading was held: where it had failed, and where it had
  NOT COME YET (a key and Enter in a row; a market just opened).
  THE PAGE in that moment (`components/form.tsx` and `margin.tsx`,
  `place`; `dialogs.tsx`, the pool's sheet): its button can be pressed
  before the first reading, and THE PRESS WAITS for it (`first(...)`),
  then sends, or says why not. The terminal now does the same: Enter
  with no reading held sets `Model.waiting`, the screen's last line is
  `…`, and with the answer that brings the reading `Model::due` does
  what Enter does (the order goes, or is refused in the reading's
  words). `module.rs` asks `due` after every answer. ANY KEY WITHDRAWS
  the press. The pool's entry the same: never silence.
  NOT DONE: Enter while the PRICE's own reading is out says "Enter a
  price" and sends nothing (the page waits there too).
- WHEN THE ROWS COME (the wallet's own next answer) every place is
  what a view that never met the failure shows, with no key pressed,
  and the words a press was refused with do not stand on. One thing
  more gave way for that: the "Not live" mark of the MARKET's query
  stood on after its screens were left (its last answer there was not
  followed), on every tab, and nothing took it away; `go` drops it
  with the screens.
- NOT TOUCHED: the Orders tab prints what failed ITS list as it came
  (the exchange's rows, not the wallet's). The Fund form is reached
  from a balance's row, and there is none in that state.
- WHAT NO TEST HERE RUNS: `module.rs` (the dark grey; `due` after an
  answer). It is built, natively and for the module; the tests' own
  harness does what it does, by hand.
- TESTS (`cli-view/tests/screen.rs`, the view's model over the real
  plugin and the played host, the wallet failing for the person and
  then saying the rows; each under a name the coding holds and one it
  does not): `where_the_rows_could_not_be_read_the_account_says_so`
  (the four places, the dim line, then all of them as a view that
  never met the failure); `an_order_whose_reading_failed_is_not_sent`;
  `a_pool_form_whose_reading_failed_says_why_on_enter`;
  `an_order_entered_before_its_reading_waits_for_it` (refused in the
  reading's words; sent; withdrawn by a key);
  `a_pool_entry_entered_before_its_reading_waits_for_it`. The older
  `a_margin_account_the_wallet_has_not_said_...` now reads the words
  where it read `…`.

## 23. On the service with forced covers by the group's record (2026-12-23)

The page stack was joined to the service that has forced covers (the
model of 22 and 23 Dec). THIS SECTION SAYS HOW THINGS STAND NOW; where
22.1, 22.3 (its last LIMIT), 22.4 (the history's line) and 22.5 (the two
history tests) say otherwise, this is the newer word.

### 23.1 The service's new shapes, as taken up

- THE PARAMETERS are 29: `sweep`, `roundingAtoms`, `roundingDebt` and
  `collectMost` after `chaseWindow`, in the read (read 4) and in event
  16, into `MarginParams.cover`. The dry run files a loan with the
  rounding allowance as the service does (`preview::model`): the tests
  of "enough collateral" count `roundingAtoms` atoms fewer than the
  account holds and `roundingDebt` atoms more than is owed.
- EVENT 15 has nine members: after `charge`, `covers` (how many covers
  it is for), `time` and `seq` (the newest of them: the cover's own
  second and number, not the action's). It is sent AT THE HAND-OVER
  (23.2), not at the cover.
- EVENT 18, to its account alone: `{ account, order, market, unpaid }`,
  what a claim left unpaid on an order (the absolute figure), after the
  order's event 4. An order's row has `unpaid` in the read too. What an
  order can collect is what its shares earned AND what a claim left
  unpaid (`MyOrder::follow`; a lone order's is its generation's `due`,
  which has it).
- THE READ OF WHAT IS OWED (`me.margin`) says the loan AS IT TRULY IS
  NOW, forced covers in it, and of the covers its margin account has
  yet to hand over for: `keeps`, `owes`, `covers`, `seq`, `time`,
  `repaid`, `charge`. `units` "0": the loan's group was covered whole.
  (`answers` is not asked.)
- THE REFUSAL `needs more collateral: N` took the place of the one that
  said every group was in use. Its kind stays `RISK_GROUPS_IN_USE`,
  with `more` = N where the text has it (`preview::needs_more`). NO
  DRY RUN SAYS IT: it depends on the other people's loans, which no
  device is told, so the picture has one group, the person's own. A
  person meets it at the press, in the receipt. The page says it in the
  form's own sentence, `… more collateral needed`, with the amount in
  the collateral's token where the screen knows the loan (the margin
  form, the Transfer and Close sheets), and `More collateral needed`
  where nothing says which token the atoms are of (the terminal too).

### 23.2 Between a forced cover and its hand-over

A FORCED COVER WRITES ITS GROUP'S RECORD AND NO LOAN'S ROW. The covered
account's row, its margin account's rows at the wallet and the events
to it stand as they were until THE HAND-OVER: the account's own next
action in the market, or anybody's that collects it (one account an
action by default, `sweep`). Only then come its event 15 and its event
10. Event 13 (to everybody) says a cover was made of a TOKEN in a
MARKET and names no account and no group.

So the plugin cannot keep the loan by events alone. WHAT IT DOES: on an
event 13 of the token the person owes in that market the market is
marked (`Mine::stale`, with the cover's number), and when the block's
events are folded `me.margin` is read ONCE, as of that block
(`wire::owed_query`), and what it says is held: what is owed
(`Mine::owes`), what a cover wrote on the group (`Mine::ratio`), and
the covers not handed over for (`Mine::behind`: what was sold and is
still in the account, what that paid back, the charge, and what the
account keeps). While the read is out nothing is said of the loan
(`World::one_block`). The person's own events 15 and 10 end `behind`.

- AN ACTION'S EVENTS COME BY THEIR KIND, NOT IN THE ORDER THEY WERE
  MADE. One action can hand over for the account and THEN cover it
  again (its clock step covers and collects; its own effect makes a
  further cover due, and it collects no more). Its events are then both
  covers' 13, then 15 and 10 of the hand-over, whose row has not the
  second cover in it. So event 10 ends the mark only where event 15
  said the hand-over reached the newest cover heard of
  (`Mine::reached`, by the covers' numbers); else the read is made.
- COST: one small read (the person's own rows of `me.margin`, at most
  100) for a block that brought a forced cover of a token THEY owe in
  that market and no hand-over of theirs that reached it. Nothing for a
  block without one, nothing for a person who owes nothing there,
  nothing by any clock. A read that fails leaves the mark, and the
  next block that is heard reads again.
- WHAT A VIEW IS TOLD MEANWHILE is the loan as it will stand after the
  hand-over: `owes` as the read says; `held` THE WALLET'S FIGURE LESS
  WHAT THE COVERS SOLD (it is in the account still and is not the
  person's); the forced-cover price of the loan as it is; every quote
  made on a loan filed with what the account keeps (`Me::keeps`).
- NOT KNOWN TO THE DEVICE: whether the next block's clock step covers
  ANOTHER person's loan first, or this one again. A quote is of the
  picture's time.

### 23.3 The history's line of a forced cover

THE EXCHANGE KEEPS NO LINE OF A FORCED COVER (its index has six kinds
and none for a cover; a cover with a row on the tape hands the index a
record that makes no line). So the line is NOT one of the exchange's
lines any more, and the mock's index writes none.

- WHILE THE ACCOUNT HAS YET TO HAND OVER: one line from `Mine::behind`,
  for ALL the covers since the loan was last written, together (what
  was sold, what it paid back, the charge; `time`: the newest of
  them). The exchange does not say them one by one.
- AT THE HAND-OVER: the person's event 15 says the same figures, once.
  It is kept IN MEMORY (`World::handed`, the newest 100) and is the
  line from then on.
- A PLUGIN THAT STARTS AGAIN AFTER THE HAND-OVER HAS NO LINE OF THAT
  COVER, and a fork that takes the event back takes the line with it.
  Nothing invents one. What still says it then: the wallet's record of
  the transfer out of the margin account (not shown as a line: it
  names no market's trade), and the cover's row among the market's
  recent trades, which names nobody.
  (THE HISTORY OF SECTION 4 READS NO LIST OF THE WALLET'S: of the
  person's transfers with `ex` a deposit and a withdrawal alone are a
  line, and this transfer is walked past as every other leg is. So
  nothing the history reads says the cover then.)
- THE HISTORY WANTS THE PERSON'S PART for this (`Root::history`): a
  view that shows the history alone still has the loans' rows read and
  followed. Where that part cannot be held the other lines are said
  all the same.
- `Entry.time` of the line is THE COVER'S OWN SECOND as the exchange
  says it. A cover that became due while nobody acted in the market is
  dated by the exchange inside that quiet time (at its start where the
  price alone made it due), so the line can read earlier than the
  action that carried it out.

### 23.4 A part the node refused is asked again at a navigation

A part of the one subscription whose answer the node refused (the
person's part, for a session it no longer knew) was never asked again
while that subscription stood: a navigation cleared the failure and
then waited for an answer nothing would send. `again()` now opens the
one subscription anew where a part it names could not be read. (Met
because the history wants the person's part: 23.3.)

### 23.5 Tests

`client-plugin/tests/margin.rs`, on the mock playing the model:

- `a_forced_cover_is_a_line_of_the_covered_persons_history`: the lines
  are the exchange's events 15 to her, with the cover's own time, and
  (where one waits) the read's; what the lines of the hand-overs say
  was sold is what left her margin account.
- `a_forced_cover_is_said_before_the_margin_account_has_handed_over_for_it`:
  no action collects for another (`sweep` 0). Another's trade covers
  her, then another's poke again: nothing of hers is written; what she
  owes, her account less what was sold, the forced-cover price and ONE
  line are the model's own read each time. Then her own deposit hands
  over: the event's figures are the model's read at that second, the
  line is the event's, the account is its rows, and what is held is
  what a reload reads.
- `a_cover_made_after_the_hand_over_in_the_same_action_is_not_missed`:
  one action hands over for her and then covers her again; a view is
  told the read.
- `agrees` (the fold against a reload) compares `behind` and requires
  no read to be owed.
- Each red under a fault planted in the plugin, one at a time, each
  file put back: event 13 not marked; the account not less what was
  sold; the waiting covers no line; event 15 not kept for its line;
  event 10 not ending what waits; event 10 always ending the mark; a
  navigation not opening the subscription anew.
- `a_market_purchase_on_loan_under_the_least_it_may_hand_over_is_not_offered`
  adds collateral an atom at a time until the model makes an order
  (the rounding allowance moved the count from 15 atoms to 17).
- `ui/src/queries/answers.fixture.json` was written again. EVERY FIGURE
  THAT MOVED IN IT IS THE ROUNDING ALLOWANCE'S, but the forced cover's
  line, whose time is the cover's own second: with both allowances set
  to nought by the model's own `setParams` the fixture is the one of
  before again in every figure but that line's `time` (and its `seq`
  and `final`, which follow from it).

### 23.6 The join's play of a forced cover, and what parts from the service's reads

`tests/src/join/loan.rs` plays a forced cover on the real services
(`a_forced_cover_is_told_as_the_services_own_reads_say_it`): covers that
wait, the person's own hand-over, another's action that covers and
hands over, the whole cover. After every block the views are held to
`me.margin`, `me.coverLine`, `public.trades` and the events. The rig
now holds EVERY event a block sends, byte for byte, against the played
exchange.

TWO THINGS PART THE FORCED-COVER PRICE A VIEW IS TOLD FROM THE READ
`me.coverLine`, and the join says each where it meets it:

- THE TIME. The read answers as of the open block; the plugin says the
  line as of the time its picture of the market is of (the last block
  that said something of the market). A second or two apart in the
  play: one atom in one reserve of `at` or `inADay`, in 4 of its 35
  blocks (11552171/17312762 against 11552171/17312763). On a market
  nobody touched for an hour the picture is an hour old. (The preview's
  clock, issue 3008: mended by its own change, not here.)
- THE DUE TIME'S REACH. `dueAt` here is the time at which interest
  alone brings the cover however far it is; the read says none where
  that is over a year on. In the play the plugin says times six years
  on where the read says none. No page draws a due time.

WHAT NO TEST TELLS APART:

- A dry run files the loan with what the read said the account keeps
  (`Me::keeps`) rather than with what that filing would count. In every
  play here the two are the same figure: with the first replaced by the
  second no test and no line of the join turns red.
- EVENT 18 (what a claim left unpaid on an order) is folded into the
  order's row and into what it can collect. NO PLAY REACHES IT, in the
  plugin's tests or in the join: it needs an order a cover bought from,
  the pool's row unable to pay its owner, and covered borrowers behind
  at the most an action may collect (the model's own play of it has
  twenty-eight people). That fold is unproven.
- A cover made after a hand-over in the same action is held in the
  plugin's own tests (23.5), not in the join.

## 24. Applied is not done: a collection only (2026-12-25)

THE SERVICE'S RULE. At the most one action may collect from covered
borrowers (`collectMost`), its payment still short, an action that is
not a claim nor a move is accepted AS A COLLECTION ONLY: it keeps its
market's clock step and the hand-overs it made, does nothing else of
what was asked, and ANSWERS so. Every such action answers `Outcome<T>`:
`Done(T)` with the answer it had before, or `Collected(n)`, n at least
1. With nobody to hand over for it is refused whole, as before. The
transaction is in a block either way. So the service's actions are of
two sorts for the plugin:

- TWO SHAPES (of those the plugin sends: `placeLimit`, `take`,
  `cancel`, `cancelAll`, `enterPool`, `exitPool`): only the action's
  own answer says whether what was asked was done. The plugin sends
  each as the first action of a transaction of its own (`submit::<T>`).
- ONE SHAPE (`claim`, `createMarket`, `open`, and the moves `toMargin`
  and `toSpot`): done, or the whole transaction is refused. The service
  never accepts a move as a collection only (its notes, the section of
  25 Dec), so a transaction that holds a move beside the person's own
  transfer (`through_wallet`: a deposit and then `toMargin`; `toSpot`
  and then the transfer out) is all or nothing.

WHAT THE PLUGIN SAYS OF IT (`api::Receipt`):

- `state` gains `COLLECTED`, with `collected` (for how many it handed
  over). No reader of `state` takes it for applied.
- `outcome`, of an APPLIED receipt: `DONE`: IT IS KNOWN that what was
  asked was done. For an action of two shapes that is its own answer;
  for an action of one shape, that its transaction is in a block
  (`submit_plain`, `through_wallet`); for an intent that sends nothing
  (an expiry, a stop, the leave to read the wallet), that the plugin
  did it itself. `UNREAD`: an answer was handed that is not what the
  action answers, and nothing is said of what became of it. ABSENT: an
  action of two shapes whose ANSWER WAS NOT HANDED; "applied" is all
  that is known.
- ONE function makes the receipt of a two-shape action,
  `wire::receipt(applied, answer)`, from what the host library's
  `Applied::answer::<wire::Outcome<T>>(k)` gives: `Ok(Some(..))`,
  `Ok(None)`, `Err`.

THE HOST HANDS A PLUGIN ITS ACTIONS' ANSWERS (since 2026-12-26: the
runtime's `host::Applied.answers`, one entry for each action the plugin
itself added, and `Applied::answer::<T>(k)`). `lib.rs::handed` is
`done.answer::<wire::Outcome<T>>(k)` and nothing else reads them. WHERE
NONE IS HANDED (`answers` is none: a node whose reply does not carry
them, a host that does not hand them on) the applied receipt of a
two-shape action says "applied" and no more, and a view cannot tell a
collection only from an action that was done: its lists show that
nothing of what was asked changed.

WHAT THE VIEWS SAY, the page and the terminal in the same words. THE
RULE: a word shown to a trader says only what the view knows.

- `APPLIED` with `DONE`: the word of what was done, as before ("Order
  placed", "Cancelled", ...).
- `APPLIED` with NO OUTCOME: that it was sent, and nothing of its
  effect, by what was asked: "Order submitted", "Cancel submitted",
  "Transfer submitted", "Pool entry submitted", "Pool exit submitted",
  and "Submitted" for anything else. Never "placed", "cancelled",
  "done", nor a figure of an outcome; a cancel of every order does not
  say that more are left. The form is cleared as after any applied
  send; what became of it is what the live rows show (the order among
  the open orders, the line in History).
- `COLLECTED`: "Collected from N covered borrowers. Your order was not
  placed: send it again." (an order), "... Your request did not go
  through: send it again." (anything else); said as a thing that did
  not happen, and the form keeps what was typed.
- `UNREAD`: "Sent. The result could not be read: check your orders and
  balances."

The exchange's plugin opens every transaction of its own, those through
the wallet too (the wallet's plugin only adds the person's transfer),
so a trader meets "submitted" only where the node's reply carried no
answers.

WHAT IS NOT BUILT:

- BEFORE THE SEND NOTHING WARNS. The picture does not learn how many
  covered borrowers are behind and what they owe the pool's row, so the
  plugin's preview cannot say that an order would collect only. (The
  service's read `coverLineAfter` says it; the plugin asks no read for
  a preview.)

(Taken out of this list on 2026-12-26, built: the stops and the timed
cancels the plugin sends by itself, and a reached stop sent by a press,
read the action's answer (3); `cancel_all`'s `more` is the action's own
answer where one was handed (12); the terminal view places, lists and
sends stops (3, THE TERMINAL'S STOPS).)

TESTS. `tests/intents.rs`:
`a_receipt_says_what_became_of_its_action_only_from_the_actions_own_answer`
and `a_collection_only_is_a_receipt_of_its_own` (the model's own play
`cover-collect-for-payment` on the played exchange, `Host::played`; the
terminal view's test of the same play sends the sale again, and it is
placed). THE PLAYED HOST HANDS WHAT A HOST HANDS: the answers of the
plugin's own actions, as the played exchange packed them
(`tests/common/mod.rs`: `packed_answer`), in the runtime's own
`Applied.answers`. Its one knob is `Host::hands` (`Hands::Answers`, the
default; `Hands::Nothing`, none handed; `Hands::Unreadable`, entries that
are not what the actions answer). ON THE REAL SERVICE the bytes every
served action answers are read by the plugin's wire types and passed
through `wire::receipt`, at every such action of every chain test
(`tests/src/bench.rs`, `plugin_reads`); and in the join
(`tests/src/join/rig.rs`) the plugin under test is handed the REAL
service's answers, out of the transaction's trace, so the terminal walk
there says "Order placed", "Order cancelled", "Entered" and "Exited" by
the service's own word (planted: the rig hands no answers, and the
walk's first such word is "Order submitted", red; a chain run stops at
its first red line, so the six after it were not each shown).

DONE WITH NO ANSWER READ, each in a test named `..._with_no_answer_read`:
a claim and the leave to read the wallet (`tests/intents.rs`); a move
alone, and the four transactions made with the wallet (a deposit, a
deposit into a margin account, a withdrawal from one, a withdrawal;
`tests/margin.rs`); an expiry, a stop placed, a stop cancelled
(`tests/auto.rs`). THE WORDS OF "NO ANSWER HANDED": the terminal view's
five tests named `..._with_no_answer_handed_...`
(`cli-view/tests/screen.rs`, on a host that hands none:
`Hands::Nothing`); the page's ten tests
named "... does not say what became ..." (`ui/src/app.test.tsx`: both
order forms, an order's Cancel, Cancel all, a transfer into margin, a
pool entry, a pool exit, a sale of pool shares, a position's close, an
order's Collect), on the played hooks' `unanswered` control
(`ui/src/hooks-dummy.test.ts`). (From THIS plugin a transfer and a
collect always say `DONE`: "Transfer submitted" and "Submitted" are the
views' rule kept whole, for a receipt that says no outcome, and are met
with this plugin by no action.)

PLANTED, each run and put back, each red at an assertion of its own:

- in `wire::receipt`: no answer handed is said as `DONE`; a done answer
  says nothing; a collected answer is said as done; an answer that
  cannot be read is said as `DONE` (`tests/intents.rs`, the two tests
  above); and in `lib.rs::handed`, the answers the host handed not
  looked at (the receipt of a done action then says no outcome);
- `wire::Outcome`'s two shapes in the other order (`plugin_reads`, on
  the real service: the plugin cannot read where the service said done);
- in the terminal view (`cli-view/tests/screen.rs`, the two tests of a
  collection only): the `COLLECTED` receipt is not told apart (today's
  view would say an empty refusal); it clears the form; it leaves the
  form locked, so Enter sends nothing; every ask is worded as an order;
  the `UNREAD` receipt is said as placed;
- on the page (`ui/src/app.test.tsx`, `ui/src/hooks-live.test.ts`): a
  `COLLECTED` receipt is taken for applied (the spot form, the margin
  form and an order's Cancel each say done); a form that clears; one
  borrower worded as many; the `UNREAD` words not said; the receipt's
  count, `DONE`, or `UNREAD` not handed on by the mapping; a count that
  was not said handed on;
- done with no answer read, in the plugin: `submit_plain` says applied
  and no more (the claim, the moves); `through_wallet` says applied and
  no more (the four transactions with the wallet); each of the four
  intents that send nothing says applied and no more;
- the words of "no answer handed", in the terminal view: a receipt with
  no outcome is worded as done (an order "Order placed", a cancel "Order
  cancelled", a cancel of all "Orders cancelled"); the note that more
  orders are open is said of a cancel of all not known to be done; every
  ask is worded as an order;
- and on the page: the caller's done word is said without `DONE` (nine
  of the ten tests; the Collect then says "Collected"); the word does
  not go by what was asked (every one "Submitted"); the played hooks
  never say `DONE`, never stop being unanswered, or ignore the control.

## 25. A failure of the sending keeps its kind (2026-12-26)

WHAT WAS WRONG. A transaction the HOST failed (no reply came, the paying
account is out of fuel, the account's key was replaced, the person said
no to the host's own question, it could not be sent, ...) reached the
view as the host's text alone: `lib.rs::refusal` made the receipt of
`Error::text()`, which is the failure WITHOUT its kind. The page has a
few fixed words for each kind and keeps the text, which is written for a
log, behind "Details" (`ui/src/lib/failure.ts`); handed no kind, it took
the text for a person's sentence and said it as it came, as an error. So
on every form the same failure read differently from one the page was
handed with its kind (a failed call, the played hooks).

WHAT IS HANDED NOW (`api::Receipt`, `refused`). ONE OF TWO THINGS:

- a SENTENCE WRITTEN FOR A PERSON, alone, as before: what the chain
  refused, in the service's words (the library's kind `chain`; `kind`
  beside it where it is one of `api::refusal`'s), and what a plugin said
  in its own (a failure that names no kind: this plugin's refusals, the
  wallet's);
- ANY OTHER FAILURE AS IT CAME, its kind before its text (`kind: text`,
  `Error::message()`; no reply in time is the library's two bare words,
  `timed out`, which both views read as its kind `unknown-outcome`).

It is one function, so it holds on every way a press sends a
transaction: `submit` (an order, a take, a cancel, the pool's two),
`submit_plain` (a claim, the moves, a market paid from the exchange
balance), `cancel_all`, `through_wallet` (a deposit, a withdrawal, a
market paid from the wallet) and `send_stop` (a reached stop's press;
where no reply came the stop is SENT with its result not known, section
3, and the receipt says the kind). What the wallet's plugin failed a
call with goes the same way (`wallet_said`). Nothing else changes: what
the plugin does with a failure (a stop that asks again, a stop that is
SENT, a record that is not left) goes by `Error::kind()` as before, and
the text a stop keeps of what the plugin sent by itself (`Stop.refused`)
is the sentence, which no view shows today.

THE VIEWS. The page changes nothing: its `kindOf` reads `kind: text`
already, and every press's receipt is worded in one place
(`ui/src/app.tsx`, `said`). The terminal says THE SENTENCE of such a
failure, as it says a failed call's, and never the kind
(`cli-view/src/model.rs`, `refusal_said`): what it says is what it said
before.

Tests: `tests/intents.rs`
(`a_transaction_the_host_failed_is_refused_with_the_kind_and_the_text_as_they_came`:
every kind of the library but `chain`, and the bare `timed out`;
`every_way_a_press_sends_a_transaction_hands_the_hosts_failure_on_with_its_kind`;
`what_the_chain_refused_and_what_names_no_kind_are_the_sentence_alone`),
`tests/auto.rs`
(`a_pressed_stop_the_host_failed_still_asks_and_the_person_has_the_failure_with_its_kind`;
the receipt of a press no reply came to),
`cli-view/tests/screen.rs`
(`a_press_the_host_failed_is_said_by_its_sentence_and_never_by_its_kind`).

PLANTED, each run and taken out, each red at an assertion of its own:
the kind stripped again (every kind; then each way by itself: `submit`,
`submit_plain`, `cancel_all`, `through_wallet`, a stop's press, a stop's
press no reply came to); the chain's refusal handed with its kind; the
kind written anew before every text (the bare `timed out`, and a text
that names no kind); a failed press leaves the stop SENT; the terminal
says the receipt's text as it came.

## 26. What a loan has won or lost, and near a forced cover (2026-12-26)

`Owes` says two things more, both worked out in the plugin from what it
already holds (`preview::profit`, `preview::near`); a view works neither
out.

`profit` (`Profit { amount, loss, ppm, interest }`): WHAT THE LOAN HAS
WON OR LOST AT THE POOL'S PRICE NOW (the pool's quote reserve over its
base reserve, the same two figures `Market.pool` says), in atoms of the
market's quote token.

- IT IS OF WHAT WAS BORROWED, by the exchange's own record of the loan:
  `principal` (what was borrowed and is not paid back) and `cost` (what
  that was traded for), which the service cuts in proportion at every
  payment and brings to date after a forced cover. One who owes the
  quote: what the borrowed funds bought, at the price now, less what is
  owed. One who owes the base: what the borrowed was sold for, less what
  buying back what is owed costs at the price now. Rounded against the
  person (what is had is rounded down, what is needed up).
- THE INTEREST SO FAR IS COUNTED IN: the figure is against what is OWED,
  which has it. `interest` says it by itself (what is owed over what was
  borrowed, atoms of the token owed).
- THE FEE OF CLOSING IS NOT COUNTED, nor what the closing trade would
  move the price: the figure is at the pool's price, not a quote of the
  closing order. (What OPENING cost is in it: the fee and any surcharge
  the trade paid, against how far its own trade moved the pool's price.
  So a loan just traded at the market starts a little off nought, either
  way.)
- WHAT OF THE LOAN STILL WAITS IN AN ORDER HAS WON OR LOST NOTHING AND IS
  LEFT OUT. The service's `cost` counts a loan that rests at the price it
  will trade at, so without this a sale on loan waiting above the market
  would show a gain nobody has made. The service keeps no loan by order,
  so the plugin takes what the person's waiting margin orders hold of
  the token owed to be the loan's FIRST (`picture::Mine::margin_waits`:
  what they hold, and what that will fetch at EACH ORDER'S OWN PRICE,
  rounded down as the service counted it into `cost`). Both are taken
  off: what traded is `principal` less what waits, it was traded for
  `cost` less what the waiting part will fetch, and what is owed less
  what waits is set against it. (Not at the loan's average entry: a bid
  waiting far under the market would make what did trade look cheaper
  than it was.) Where the orders hold as much as was borrowed, or more
  (the person's own funds wait beside the loan), nothing of the loan is
  taken to have traded and nothing is said.
- NOT IN IT: what the person's own funds bought in the same orders (the
  service records what a LOAN was traded for, nothing else), and what
  earlier, closed trades won or lost (that is in the collateral). A
  short sale is on loan whole; of a purchase made with own funds and a
  loan together the figure is the loan's part.
- `ppm`: `amount` in millionths of the quote side of what traded (what
  was borrowed, or what the borrowed was sold for), cut.
- NULL: nothing of the loan has traded (all of it waits), or the pool
  lacks a token (no price).

`near`: THE LEVEL IS NEAR WHERE A COVER IS FORCED. The cover's own test
is the level's with 1.00 in the 1.25's place, so the way from a forced
cover up to what a loan must have runs from 1,000,000 to the market's
`openMarginPpm`; `near` is the level standing in the lowest
`preview::NEAR_PART`-th of it (a third: with 1.25, under 1.0833). The
mock-up's rule, on the service's two figures. It is of the pool as it
stands, as the level is; the cover itself is due by the slow average.

Tests: `tests/margin.rs`
(`a_loans_profit_is_what_it_was_traded_for_at_the_price_now_less_what_is_owed`,
the arithmetic on figures worked by hand;
`a_position_says_what_its_loan_has_won_or_lost_by_the_chains_rows_and_the_pool`;
`near_a_forced_cover_is_the_lowest_third_of_the_way_from_one_to_the_markets_figure`;
`what_of_a_sale_on_loan_still_waits_in_an_order_is_left_out_of_what_it_has_won_or_lost`;
`what_of_a_purchase_on_loan_still_waits_in_an_order_is_left_out_too`),
`cli-view/tests/screen.rs`
(`a_markets_margin_screen_says_what_the_loan_has_won_or_lost`,
`a_loan_near_its_forced_cover_is_said_so_behind_the_level`).

PLANTED, each run and taken out, each red at an assertion of its own.
The arithmetic: the interest left out; the buy-back rounded down; what
waits counted as traded; what waits valued at the loan's average entry;
a loan that waits whole said as traded; an empty pool said as nought.
The plugin's answer: the pool's two reserves swapped; what was borrowed
in place of what is owed; a loss not said as one; near said wherever
the level is under the market's figure; the waiting orders of the other
side read (a sale, and a purchase). The terminal: a loss written as a
gain; no line where the plugin says none; near not written.
