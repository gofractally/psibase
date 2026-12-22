// WHERE EACH CLAIM OF THE LANDING PAGE AND OF THE DOCS COMES FROM. A claim is a sentence marked `<C k="…">` (kit.tsx);
// its key is listed here ONCE with its source, one of three kinds:
//   BUILT   what the built exchange does: a file of this package and its function, or a test vector (vectors/)
//   RULE    a rule of the exchange's rules (revision 4) that its owner marked his own or approved, or his word on a date
//   USUAL   common knowledge of other venues: no claim about this exchange
// A sentence with no source is not said. The mock's `?review=1` lists the claims of the place shown beside these, and
// the tests hold that every claim has a source and every source is used. Not in a page on a network (sources-none.ts).
export const SOURCES: Record<string, string> = {
    // ---- where the money is
    "spot-own": "BUILT service/src/rules.rs `spot()`: one account per person, keeper the exchange, in the person's name (`TERMS_SPOT`). RULE r4 addition 4 [owner].",
    "spot-withdraw": "BUILT README \"How the parts meet\": a withdrawal is the wallet's transfer alone, not the exchange's to sign for; service/src/rules.rs `TERMS_SPOT` lets the person take out.",
    "wallet": "BUILT README \"How the parts meet\": a deposit is `ex.open` and the wallet's transfer; neither is the exchange's to sign for.",
    "spot-pays": "BUILT service/src/rules.rs `debit_spot` (the one function that takes from a spot account, rule S1), `pay_person`; vectors/spot-every-action.",
    "spot-not-collateral": "RULE r4 [owner]: spot and margin are not mixed, nothing in spot is collateral. BUILT model/src/margin.rs: a forced sale and interest move the margin account only (vectors/stage2/play-long).",
    "order-backing": "BUILT service/src/rules.rs `level_row`, `place`, `cancel_or_claim`; vectors/claim-partial (\"Order placed\": spot account to the price's account), vectors/cancel-plain.",
    "proceeds": "BUILT service/src/rules.rs `paid_row`, `cancel_or_claim`; vectors/claim-partial (the taker pays the market's account; \"Proceeds of an order\" pays the maker at Collect). Page: account.tsx \"Collect\".",
    "pool-pooled": "BUILT service/src/rules.rs `pool_row`, `enter_pool`, `exit_pool`; vectors/claim-partial step 0 (\"Pool entry\").",
    "shares-token": "BUILT service/src/rules.rs `create_market` (`new_share_token`, paid to the maker's spot account), `exit_pool`; service/src/chain.rs (share tokens are made listable); vectors/shares-market-on-share-token.",
    "margin-own": "BUILT model/src/margin.rs (the margin account: one per person and market, in the person's name, paid out by the exchange only); vectors/stage2/play-long. RULE owner 20 Dec: withdrawable funds in the person's own accounts, the margin account one way.",
    "margin-out": "BUILT model/src/margin.rs `margin_move` (`toSpot`, `withdrawMargin`) and `margin_end` (taking out is held to the opening test, \"collateral in use\"; with nothing owed there is no test); vectors/stage2/margin-sell-borrows. Page: margin.tsx \"Take out\", \"1.25x needed\". RULE owner 20 Dec: 1.25x after any movement.",
    "margin-not-pooled": "RULE owner 20 Dec: collateral behind a loan stays in the person's margin account of that market, never pooled. BUILT vectors/stage2/play-long (the account's balances at each step).",
    "who-spot": "BUILT service/src/rules.rs `TERMS_SPOT`, `debit_spot` (rule S1); vectors/spot-every-action, vectors/adv-spot-not-beneficiary.",
    "stop-spot": "BUILT README \"How the parts meet\": a withdrawal is the wallet's transfer alone; service/src/rules.rs `TERMS_SPOT`.",
    "stop-held": "BUILT service/src/rules.rs `TERMS_LEVEL`, `TERMS_PAID`, `TERMS_POOL`: only the exchange moves what these accounts hold; the margin account likewise (model/src/margin.rs).",
    "fp-keeper": "BUILT service/src/rules.rs `TERMS_SPOT` (the keeper may take) and `debit_spot` (the one place the code does, rule S1). The exchange's design notes, \"The exception, exactly\".",
    "fp-three": "BUILT service/src/rules.rs `level_row`, `paid_row`, `pool_row` (accounts in the exchange's own name); model/src/margin.rs (the margin account pays out through the exchange only).",
    "fp-issuer": "BUILT service/src/chain.rs `listable`: no recall, no freeze, no cancel, transfers and acceptance not routed; service/src/rules.rs `create_market` refuses \"token not listable\"; vectors/rejected-listing.",
    "fp-margin-per-market": "BUILT model/src/margin.rs: the margin account and what it owes are kept per person and market. RULE r4 [owner]: one position per person in a market.",

    // ---- how money moves
    "moves-transfers": "BUILT service/src/rules.rs `send`, `debit_spot`, `pay_person` (every movement is a transfer of the token service between two accounts); each step of every file in vectors/ lists the transfers it made, with what each is for.",
    "to-margin": "BUILT model/src/margin.rs `margin_move` (`toMargin`: the spot account to the margin account); page hooks `to_margin`, and `deposit(…, \"MARGIN\", market)` from the wallet. RULE owner 21 Dec: one transfer dialog, from Wallet or Spot.",
    "take-pool": "BUILT service/src/rules.rs `take`, `settle_legs`: the payment and what was bought move in the one action; vectors/stage2/play-long step 3 (\"Payment for a trade\", \"Order filled\").",
    "pool-price-moves": "BUILT service/src/rules.rs `legs` (the pool's part of a trade keeps the product of its two reserves); vectors/take-pool-bound. lib/example.test.ts holds the example's purchase to vectors/stage2/play-long.",
    "fee-beside": "BUILT service/src/rules.rs `pot` (the fee is kept apart from the two reserves), `exit_pool`; vectors/exit-with-pot (a leaving share is paid its part of the reserves and of the fees), vectors/enter-worked-example.",
    "margin-borrow": "BUILT model/src/margin.rs `margin_fund` (what the margin account lacks of what the order hands over is lent by the pool); vectors/stage2/margin-buy-borrows, vectors/stage2/margin-sell-borrows.",
    "bought-stays": "BUILT vectors/stage2/margin-buy-borrows (what is bought stays in the margin account beside what was put in), vectors/stage2/margin-sell-borrows (what a sale brings stays there). RULE owner 20 Dec: collateral behind a loan stays in the person's margin account.",
    "no-bare-borrow": "RULE owner 20 Dec: nobody ever just borrows. BUILT model/src/margin.rs `margin_fund`: a loan is made only inside a margin order (`take`, `placeLimit`); there is no action that borrows.",
    "borrow-at-posting": "RULE owner 20 Dec: a margin order borrows when it is posted. BUILT vectors/stage2/margin-order (the loan is taken at once, and interest runs from that second); model/src/margin.rs `margin_rest`.",
    "repay-by-trade": "BUILT model/src/margin.rs `margin_end` (1: the token owed that the margin account holds pays the loan), `payment`; vectors/stage2/margin-buy-borrows, vectors/stage2/margin-sell-borrows (the opposite trade pays back first; a move of the token owed pays back too).",
    "rounding": "BUILT vectors/rounding-one-atom (a purchase pays rounded up, a sale receives rounded down), vectors/adv-rounding-small-trades (every rounding is against the one who trades), vectors/paid-dust (an order's part rounded down; the last to collect is paid what is left).",
    "surcharge": "RULE r4 section 6: a surcharge on the pool's part of trades away from the average, capped; trades toward it pay the fee alone; no surcharge on limit-order fills [owner]; after a forced sale the pool's price for a trade back stays where it was for a time. BUILT model/src/cover.rs `bands`; vectors/stage2/chase-back-after; page hooks `Quote.surcharge`, components/form.tsx `FeeLines` (\"of which surcharge\").",

    // ---- trading
    "pool-book": "BUILT service/src/rules.rs `legs` (rule 9): the pool is taken while its price is better than the next resting orders', then those orders; vectors/take-level-three, vectors/take-pool-bound.",
    "one-market": "BUILT service/src/rules.rs `legs`, `take`: one order, pool and book in turn; the same for an order that rests after trading (`place`).",
    "pro-rata": "BUILT vectors/claim-partial: two orders of 13 and 14 at one price, a fill of 10 pays the first floor(1002 x 13 / 27) = 482. RULE r4 [owner]: pro rata at a price, no race.",
    "maker-free": "RULE r4 [owner]: the taker pays, the maker does not, all fees to the pool. BUILT vectors/claim-partial (the taker's fee of 2 goes to the pool's account).",
    "fee-to-pool": "BUILT vectors/claim-partial: a fill made by resting orders pays its fee to the pool's account. RULE r4 [owner]: all fees to the pool.",
    "worst-price": "BUILT service/src/rules.rs `take(side, amount, limit, at_least)`: fills what is within `limit`, takes only its cost; vectors/take-pool-bound (the limit met exactly: no more is taken), vectors/take-worst-before-ask. Page: form.tsx \"worst price\".",
    "all-or-nothing": "BUILT service/src/rules.rs `take`: \"filled too little\" where the fill is under `at_least`; vectors/take-limit-stops, vectors/take-refusals. Page: form.tsx \"All or nothing\".",
    "steps-limit": "BUILT service/src/rules.rs `legs` (`max_levels`), `set_max_levels`; service/src/math.rs `DEFAULT_MAX_LEVELS`; vectors/take-limit-stops (a buy stops after the third price and the rest is not taken), vectors/take-limit-set. Page: lib/price.ts `reach`, components/form.tsx \"One order reaches to\".",
    "cancel-free": "BUILT service/src/rules.rs `cancel_or_claim`; vectors/cancel-plain (what backs the order comes back whole). RULE r4: a cancel is never charged.",
    "expiry-page": "BUILT ui/src/view.ts `expiryWords`, `WHILE_ANY_DEVICE`; hooks `set_expiry`; the service's order has no time (service/src/rules.rs `OrderIn`); vectors/timeless-long-rest.",
    "price-steps": "BUILT service/src/math.rs `GRID_BITS` 10, `M_MIN` 512, `M_MAX` 1,023, `back`: a resting price is such a number times a power of two, in the tokens' smallest units; vectors/back-between (100 and 100.125 are neighbours). RULE r4 \"N for the price grid\" [owner]: ten binary digits, a step between 0.1% and 0.2% of the price. lib/example.test.ts holds the example's prices to the vector's rule.",
    "rests-back": "BUILT service/src/math.rs `back`; vectors/back-between (a buy typed at 100.1 rests at 100, a sell at 100.125), vectors/rest-back. Page: lib/price.ts `restsAt`, components/form.tsx \"Rests at\".",
    "smallest-rest": "BUILT service/src/math.rs `minb`, `too_small` (one whole token over the price's ten digits, rounded up); vectors/rest-under-minimum (12 refused, 13 rests), vectors/place-refusals. RULE r4 [owner]: a minimum order. lib/example.test.ts holds the example's figure to the vector's rule.",
    "rests-until": "BUILT service/src/lib.rs: an order is cancelled by its owner alone (`cancel`, `cancelAll`: \"Owner only\") and no action moves one; service/src/rules.rs `place_checks` (no rule reads the time for an order); vectors/timeless-long-rest.",
    "rest-not-after": "BUILT vectors/rest-not-after-limit (an order that the limit on prices stopped rests nothing: what is left is not taken from the spot account), vectors/rest-limit-by-count.",
    "take-transfers": "BUILT vectors/take-level-three: one purchase through three prices of resting orders is six transfers: one delivery from each price's account, one payment to the market's account for all three, one to the pool (its parts and every fee), one delivery from the pool. lib/example.test.ts holds the example's rule to them.",
    "prices-far": "BUILT model/src/clock.rs `grid_bits`, `on_grid` (`GRID_NEAR_PPM` 1%, one binary digit fewer for each doubling of the distance, never under four); service/src/rules.rs \"not on the grid at this distance from the average\"; vectors/stage2/grid-far, vectors/stage2/grid-from-the-average. RULE r4 \"the price grid\" [owner's rule].",
    "no-operator": "BUILT service/src/rules.rs: every rule of the exchange is a function of the service, the same for every market; vectors/ replay them.",

    // ---- the pool, markets
    "enter-one": "BUILT service/src/rules.rs `enter` (rule 4: the conversion); vectors/enter-quote-only, vectors/enter-worked-example.",
    "create": "BUILT service/src/rules.rs `create_market` (no permission asked; both reserves needed: \"pool too small\"); vectors/create-first-shares, vectors/create-refusals.",
    "fee-set": "BUILT service/src/rules.rs `create_market(…, fee_ppm)`; service/src/math.rs `MAX_FEE_PPM`. RULE owner: the fee is set when the market is made.",
    "names": "BUILT hooks `create_market(…, names)`; vectors/names-given. RULE owner 20 Dec: the market's maker gives the short names.",
    "first-shares": "BUILT service/src/rules.rs `create_market` (`pay_person(share_token, …, sender, shares)`); vectors/create-first-shares.",

    // ---- margin and lending
    "interest-to-pool": "BUILT model/src/margin.rs: interest is added to what is owed to the pool; vectors/stage2/margin-interest-share, vectors/stage2/play-interest.",
    "lend-order": "RULE r4 [approved]: lending is by choice, order by order. Not built: the status box says so from `features.lending`.",
    "no-picker": "RULE owner 19 Dec: no leverage picker, the ratio follows from the order. BUILT model/src/margin.rs (an order of the margin account borrows what it lacks); vectors/stage2/margin-buy-borrows.",
    "sale-part": "BUILT model/src/cover.rs (a forced sale in part: the least that brings the account back); vectors/stage2/play-long (six sales, the position stands after them). RULE r4 [owner's intent].",
    "sale-average": "RULE r4 [approved]: a forced sale is brought about by the average price, not the last trade. BUILT vectors/stage2/play-long (the first sale comes in the hour in which the average price passes the account's point), vectors/stage2/clock-average.",
    "sale-market": "RULE r4 section 5 [owner]: bought from the market including limit orders. BUILT model/src/cover.rs `buy_exact` (the pool while its price is the better, then the resting orders at theirs); vectors/stage2/cover-stream-orders (a forced sale that a resting order fills), vectors/stage2/play-long (the pool alone, where no order rests).",
    "loss-stops": "RULE r4 [owner]: nothing in spot is collateral. BUILT service/src/rules.rs `debit_spot` (rule S1): only the person's own order takes from spot.",
    "interest-rate": "BUILT model/src/margin.rs `rate_step`, `interest` (per second on what is owed, one stored rate for a market's token); vectors/stage2/margin-rate. RULE owner 21 Dec: a loan's cost is said as an APR. Page: components/margin.tsx `Rate`.",

    "watch": "RULE owner 20 Dec: what a margin trader knows is what he owes, his collateral, the interest he pays now, and the price at which some of the collateral is sold. Page: components/margin.tsx (Borrowed, Collateral, the rate, Liq. price).",
    "open-125": "RULE owner 20 Dec: every new position opens above 1.25x. BUILT model/src/margin.rs `opening_ok`, `margin_end` (4: against the pool before the action's own trade); vectors/stage2/margin-pool-before-trade, vectors/stage2/margin-loan-refusals.",
    "least-own": "BUILT vectors/stage2/play-fast: the least of her own, to the dollar, with which the purchase of 0.1 BTC opens, and what is borrowed then. lib/example.test.ts holds both figures to it.",
    "level-means": "BUILT model/src/margin.rs `bound`, `factor` (the fee, the charge and the maintenance margin are counted in), against the pool's reserve less what is owed; page hooks `Owes.level` (the service's own test).",
    "level-page": "BUILT ui/src/hooks.ts `Owes.level`: the plugin's figure, in millionths; the page never works a level out. Page: components/margin.tsx \"Margin level\".",
    "lock-125": "RULE owner 20 Dec: under 1.25x no access to the collateral but by market sells. BUILT model/src/margin.rs `margin_end` (an action that neither borrows nor takes out is not held to the opening test); ui/src/hooks.ts `Owes.holds`.",
    "no-call": "BUILT model/src/cover.rs (its head): a forced sale is made inside an action somebody sends anyway, before that action's own effect; nobody signs unasked, there is no keeper and no timer; vectors/stage2/cover-stream-loan.",
    "sale-when": "RULE r4 section 5 [approved]: by the average price, never the last trade alone. BUILT model/src/margin.rs `line_ok` (the level's own test at 1.00, with the pool at its average price), model/src/cover.rs `covers`; vectors/stage2/play-long.",
    "sale-example": "BUILT vectors/stage2/play-long: the six forced sales, hour by hour. lib/example.test.ts holds each hour, average, amount sold and amount paid back to it.",
    "liq-price": "BUILT ui/src/hooks.ts `Owes.at`, `Owes.in_a_day` (the plugin's figures: the forced-sale price now and a day on); page components/margin.tsx \"Liq. price\".",
    "sale-charge": "RULE r4 section 5 [approved]: a small charge on the one sold from, to the pool, so that being sold from is never better than closing; its size is not set. BUILT model/src/cover.rs `charge`, `cover_books` (the fee and the charge go to the pool's fees).",
    "sale-whole": "RULE r4 section 5 [owner's intent]: only what brings it back; the whole where that cannot be done. BUILT model/src/cover.rs `covers_first` (in part where that can be done, else whole), `cover_min`, `cover_whole`.",
    "sale-together": "RULE r4 section 5 [owner's intent]: pro rata over the members of a level. BUILT model/src/cover.rs `cover_part` (the same part of every position filed together); vectors/stage2/play-three (two with the same safety margin are sold from together, each by what he owes).",
    "before-sale": "BUILT model/src/margin.rs `margin_move` (`toMargin` raises what the account holds), `margin_end` (a sale that pays the loan down passes under 1.25x); page components/margin.tsx \"Add collateral\", \"Close position\".",
    "fp-settings": "BUILT model/src/params.rs `MarginParams`, model/src/margin.rs `PositionParams`: every number of margin is a setting kept per market; vectors/stage2/play-long (its market's settings, as its first step says them).",
    "settings-change": "BUILT vectors/stage2/params-set (only the exchange's own account sets a market's settings), vectors/stage2/chase-again (a raised margin of safety brings a forced sale of loans that stood).",
    "loan-refused": "BUILT ui/src/view.ts `REFUSALS` (the page's sentences); model/src/margin.rs `text`; vectors/stage2/margin-loan-refusals, vectors/stage2/margin-sell-borrows (\"owes the other token\").",
    "interest-alone": "BUILT model/src/cover.rs `gap` (interest brings an account to its point with nothing else moving); vectors/stage2/cover-stream-interest, vectors/stage2/play-interest. lib/example.test.ts holds the example's figures to the latter.",
    "interest-formula": "BUILT model/src/margin.rs `interest` (what is owed times the rate times the seconds, rounded down), model/src/cover.rs `accrue` (added to what is owed); vectors/stage2/margin-rate (one second's interest, then the rest of the hour's).",
    "interest-now": "BUILT ui/src/hooks.ts `Owes.rate_ppm`: the plugin's figure, written by components/margin.tsx `Rate`. RULE owner 21 Dec: a loan's cost is said as an APR, not as money a day.",
    "rate-steers": "RULE r4 section 4 [owner]: a stored rate adjusted in steps, up while borrowing is high, down while low. BUILT model/src/margin.rs `utilisation` (what is owed over the pool's reserve of that token), `rate_step`, `rate_periods`; vectors/stage2/margin-rate.",
    "rate-step-size": "RULE r4 section 4 [owner]: between a floor and a ceiling. BUILT model/src/margin.rs `rate_step` (`rate_max_step_ppm`, `rate_floor_ppm`, `rate_ceiling_ppm`); vectors/stage2/margin-rate (three steps of 5% of the rate down).",
    "rate-limit-up": "RULE r4 section 3 [owner]: at the debt limit a loan is refused and the rate climbs every period. BUILT model/src/margin.rs `catch_up` (`at_limit`); vectors/stage2/margin-rate.",
    "rate-fast": "BUILT vectors/stage2/play-interest (the rate climbs to its ceiling while far more than the target is lent). lib/example.test.ts holds the example's steps to the plays' rates.",
    "interest-quarter": "RULE r4 section 2 [owner]: 25% of interest goes to the pool, the rest to the lending orders that count. Not built: the status box says so from `features.lending`.",

    // ---- what can be refused
    "ref-small": "BUILT service/src/rules.rs \"order too small\" (`take`, `place_checks`); vectors/take-least-default, vectors/place-refusals.",
    "ref-cross": "BUILT service/src/rules.rs `plan`: \"would cross\"; vectors/place-refusals (post only). Page: \"Post only\".",
    "ref-funds": "BUILT service/src/rules.rs \"insufficient funds\" (`need_sum`, `create_market`); vectors/take-refusals, vectors/place-refusals.",
    "ref-margin": "BUILT model/src/margin.rs `open_margin_ppm` 1,250,000; vectors/stage2/margin-loan-refusals. RULE owner 20 Dec: every position stands above 1.25x after any movement.",
    "ref-token": "BUILT service/src/rules.rs `create_market`: \"token not listable\"; service/src/chain.rs `listable`; vectors/rejected-listing.",
    "ref-lent": "BUILT model/src/model.rs `send`: \"pool is lent out\", a payment the pool's account cannot make because of what it has lent; ui/src/view.ts `REFUSALS.POOL_LENT_OUT` (\"The pool cannot pay this out now\").",
    "band": "RULE r4 section 6: the speed limit, always on: the pool's price moves at most a set distance from the averages, beyond it the pool does not trade, resting orders it passes are filled. BUILT vectors/stage2/band-edge, vectors/stage2/band-follows-average, vectors/stage2/band-level-beyond.",
    "ref-nothing": "BUILT service/src/rules.rs (its head): a refusal aborts the whole action, so what the rule had already written is undone; vectors/*-refusals.",

    // ---- other venues
    "usual": "USUAL how an order-book exchange, a pool exchange and a margin venue commonly work (the exchange's design notes). No claim about this exchange.",
};
