# How Tally works

Tally is a **mutual-credit ledger**. There is no cash balance and no token you “have.” Value is always a directed claim: **A owes B** some amount of a registered asset.

A payment does not move coins. It **creates or shrinks obligations** along a path of credit lines. When two people already owe each other, Tally **nets** and keeps only the leftover.

This document is the system: first the idea and stories, then how the book is actually kept.

---

## Mental model

You never have “$10 in an account.” You only have:

- **Claim:** they owe you.
- **Debt:** you owe them.

Credit is **interest-free mutual credit**. A claim never grows or shrinks on its own: what is owed is what was booked, less what has been paid back, netted away, or written off.

The rest of Tally is machinery around that:

| Piece | Meaning |
|-------|---------|
| **Credit line** | “I am willing to be owed by you, up to this much.” A ceiling, not a pile of money. Interest-free. Posted by the **creditor**. |
| **Pair** | The actual debt. One row per two accounts and one asset: a single signed **balance** plus each side’s optional credit line. Only one direction is ever owed. |
| **Connection** | One directed pair in one asset: the line (if any) plus both claims, read from the `Pair`. A path hop *is* a connection. Capacity = reverse claim + unused line headroom. |
| **Path-forward offer** | “I will sit in the middle of a path.” Specific next hop, or **global**. |
| **Claim offer** | Standing bid or ask to **transfer** a claim on a debtor (not a path payment). |
| **FX offer** | Posted from→to FX quote. Path pay uses it only to **size** the next hop. `take_fx` can rebook an existing claim. |
| **Request** | Invoice or please-book. Consent around who may write or pull. |

Alice uses **Send** to pay Carol $1. Suppose everyone starts even and Tally finds a fee-free path through Bob:

1. Alice draws on Bob’s line → Alice owes Bob $1.
2. Bob’s live path-forward offer allows forwarding to Carol. He draws on Carol’s line → Bob owes Carol $1.

Carol is paid because she holds a claim. Bob is the middle book.

If Bob also allows fee-free forwarding to Alice, Carol can send Alice $1 back through Bob. Those two claims **auto-net** to zero. Carol does **not** need Bob to have lined her, and Alice does not need to have lined Bob, as long as the reverse obligations are still there.

---

## Stories

The routes below assume enough capacity and that each intermediary has explicitly agreed to forward for free. Offering credit alone never enables forwarding.

### 1. Alice and Bob (direct friends)

They split dinners, petrol, concert tickets. No one else is involved.

**Bob pays the whole dinner, $60.** Alice opens Bob’s page and chooses **Record** for her $30 share. That’s a **deposit**: Alice owes Bob $30. No credit line needed.

**Next week Alice pays $40 for both of them.** Bob uses **Record** for his $20 share. Tally **nets** that $20 against the $30. Now Alice owes Bob $10.

**Alice hands Bob $10 in cash.** Bob received the cash, so **Bob** uses **Record** on Alice’s page. Alternatively, Alice chooses **I already paid** on Bob’s page and Bob chooses **Requests → Incoming → Review → Confirm**. The request alone doesn’t change their balance. Either way, one $10 deposit leaves them even.

**Send** would do the opposite here. A direct send first reduces what the recipient owes you. Any extra increases what you owe them. If Alice owes Bob $10 and has enough credit to send him another $10 directly in Tally, she’ll owe him $20, not $0.

### 2. Pippa, Oli, and Jo (a little triangle)

- Pippa pays Oli **$800 rent** each month.
- Pippa and **Jo** shop together.
- **Oli and Jo** are engaged. They have a **deep credit line** between them.

They each fill their own trolley. At the till, **Pippa pays for both baskets**. Jo’s share was $70. Pippa chooses **Request → I already paid** and names Jo (a **please-book**):

> I just paid $70 for your groceries. Please confirm.

In **Requests → Incoming**, Jo chooses **Review**, checks the amount and selects **Confirm**. That is Jo’s **deposit**. Tally writes:

> Jo owes Pippa $70.

Pippa now holds a **claim on Jo**. To cover the full rent without borrowing, Pippa gives Jo another $730 in cash. **Jo** uses **Record** for the $730. Jo now owes Pippa $800.

When rent is due, Oli chooses **Request → Ask for a payment** to invoice Pippa $800. Pippa opens it with **Requests → Incoming → Pay**, reviews the quote and chooses **Pay invoice**. Suppose Tally routes the payment **through Jo**:

1. **Pippa to Jo.** This hop cancels the $800 Jo owes Pippa. No new line needed.
2. **Jo to Oli.** Jo has a **path-forward offer** and draws on Oli’s line. Tally books Jo’s debt to Oli and nets whatever they already owe each other.

The invoice is paid because the last hop is Oli. Oli never “sees” money from Pippa. What he notices is that **Jo owes him more** (or he owes Jo less).

### 3. John needs a tradie, and nobody has cash

John asks **Oli** to do a $150 job. No cash in the house. They both trust **Pippa**.

John **path-pays Oli through Pippa**:

1. **John to Pippa.** John owes Pippa $150.
2. **Pippa to Oli.** Pippa owes Oli $150 extra.

John’s books with Oli are done. **Collecting is Pippa’s problem now, not John’s.**

### 4. Sleepover weekend

**Sam** sleeps over at **Riley’s**. Riley’s parent buys Sam a Happy Meal on a Visa.

Sam **path-pays Riley’s parent** through Sam’s parent:

1. Sam draws on the family line. Sam now owes their own parent.
2. Sam’s parent draws on Riley’s parent. The households trust each other for a weekend of this.

Riley’s parent never needs Sam’s bank details. The Visa bill is theirs; the book says **Sam’s parent owes them**. Next weekend the debts run the other way and **net**.

### 5. Mitchell’s bucks (clearing through the groom)

**Mitchell** is getting married. **John** is organising the bucks among the men: **Zac**, **Daniel**, **Josh**, and himself. There will be other guests, but these four are the ones putting cards down.

The weekend needs money **now**, before anyone is in the same room: a house, tickets, a deposit for the entertainment. The usual way is ugly. Whoever books the Airbnb is $1,000 out. Then they chase the others for cash on a loud night, or swap BSB and account numbers in a group chat. Someone always ducks. The bloke who paid is stuck.

Mitchell does not want his friends in that position. Before anything is booked he **extends a decent credit line to each invitee** — he is willing to be owed by them, enough to cover a share of the weekend. He also says he will **sit in the middle** (a path-forward offer). The men who might front a bill line him the other way, so they can hold a claim **on Mitchell** instead of on each other.

Now the expenses:

**John books the house, $1,000 on his card.** Five shares of $200. He keeps his own and **invoices** Mitchell, Zac, Daniel, and Josh $200 each.

They do not PayID John. They **path-pay him through Mitchell**:

1. **Zac to Mitchell.** Zac draws on Mitchell’s line. Zac owes Mitchell $200.
2. **Mitchell to John.** Mitchell forwards. John now holds a claim on Mitchell (or Mitchell owes him less).

Same for Daniel and Josh. John is **paid**. He is not chasing Zac’s bank details. He is owed by **Mitchell**.

**Zac buys the tickets, $400.** He invoices the other four $80. They pay through Mitchell again. Zac is not floating four mates until Monday.

**Daniel puts down the entertainment deposit.** Same invoices, same path. He is not the group’s unofficial lender.

By the next day the pairwise IOUs between the bucks have been **exchanged for Mitchell’s debt**. Look at the books:

- Each invitee owes **Mitchell** their share of what they did not front themselves.
- Whoever paid a real card holds a claim **on Mitchell** for the rest of that bill.

Nobody has to settle with four hungover people. **Only Mitchell chases or settles.** He can collect cash, net against a claim he already has, or wait. The man who put the house on his Visa already has his settlement path. No awkward cash requests on or after the night.

---

## The ledger

Everything lives on **Tally**, a psibase service. Quantities on chain are **raw integers** at the asset’s precision (USD 4 dp → `1.0000` is `10000`). GraphQL and the plugin show human decimals.

### Assets

Registered currencies (`usd`, `aud`, …). Compact `u16` id everywhere else; `symbol` is the name. Precision is fixed at registration (max 8). Anyone can `add_asset`.

### Pair

One table, `Pair`, keyed by `(low, high, asset_id)`, where `low` is the account with the smaller account number. So two accounts have exactly one row per asset.

| Field | Meaning |
|-------|---------|
| `balance` | Signed `i64`. `> 0`: `high` owes `low`. `< 0`: `low` owes `high`. |
| `low_line` | `low`’s credit line to `high` (`low` is the creditor), if any |
| `high_line` | `high`’s credit line to `low` (`high` is the creditor), if any |

- **Exposure** (what `debtor` owes `creditor`, as in `get_exposure`) is the balance read from the creditor’s side: the `|balance|` when it points that way, otherwise 0.
- A row with no balance and no line is deleted.
- Balances are `i64`, so a single claim balance cannot exceed `i64::MAX` base units.

There is no interest, APR, grace period, or compounding. Lenders are paid only by forward fees, claim-sale spreads, FX / cash fees, and pool prices and swap fees.

### Netting

Only one direction is ever owed, so every write that books a claim **nets** on the spot: a claim that meets a reverse claim cancels it first, and only the leftover (if any) is booked the new way. Draws, deposits, claim transfers, `convert`, and cash in/out all go through this one path.

There is no separate `net` action for a pair.

### Circular settlement (`settle`)

John owes Brandon $5, Brandon owes Mike $5, and Mike owes John $5. No two people owe each other, so the ordinary netting rule does nothing. But if **each person allows settlement with both of the others** in that currency, any of them can clear $5 to leave all three even.

For unequal debts, Tally subtracts the smallest balance from each one:

| Debt | Before | After clearing $5 |
|------|-------:|------------------:|
| John owes Brandon | $12 | $7 |
| Brandon owes Mike | $5 | $0 |
| Mike owes John | $8 | $3 |

Each person gives up exactly as much of a claim as they lose in debt. There are no new IOUs, conversions, token transfers or fees. Credit lines are not required. Lower exposure frees up revolving headroom as usual; a depleting budget is neither spent nor refilled.

1. **Choose who can participate.** In **Settings**, choose a currency and set its circular settlement default (initially off). On a person’s page, open **Credit & permissions → Circular settlement** to use the default, always allow or never allow. Exceptions override the default even if you change it later. `st_netting` stores this choice separately from forwarding terms on the same `RoutingPolicy` row. A line or a forwarding offer is not consent.
2. **Find a match.** For the selected currency, **Accounts** checks `settlementOpportunities` for the signed-in person. Tally follows debts from you back to you through at least two other people. If finding the largest match would require expanding more than 256 accounts or checking more than 8,192 pair rows, Tally reports an incomplete search instead of saying there is no match. Both parties to each debt must consent. The smallest debt in each circle determines how much can clear; Tally offers the circle with the largest such amount. Choose **Review** to see the amount, not the other people’s names or balances. Neither the lookup nor a regular payment clears the circle.
3. **Clear it.** Choose **Clear [amount]** to sign. Anyone in the circle can sign their own proposal. It expires after 60 seconds and is bound to that account, the currency, every exact balance and the current routing key epoch. If any balance differs, anyone has opted out, or the signed reduction is not the minimum, nothing changes. Otherwise every debt falls by the same amount in one transaction. Refresh old proposals after upgrading to the v2 settlement seal.

**Privacy:** Your history shows the two debts that changed for you. Each `cycle_net` entry names just one counterparty; the actor is that pair’s debtor, not necessarily the signer. A match or the pattern of changes can still tell you something about relationships in the circle. Power-of-two padding obscures the exact length, but proposal size still reveals a range. The seal keeps details out of the app and plugin, not out of chain state and history.

### Write-off (`forgive`)

The creditor drops some or all of what a debtor owes them. One-sided: the debtor does not sign. Capped at what is owed; an already-zero balance succeeds and does nothing.

On the debtor’s page, select the currency and choose **Advanced → Write off**.

### Disowning a debt (`disown`)

The debtor reduces what **they** owe one account, for the rare case where something went wrong, such as a deposit booked by mistake. One-sided: the creditor does not sign, and it cannot be undone. It only touches the direct pair between the signer and the named creditor, in one asset. It can take the debt to zero and no further: it never books a claim the other way, and an amount above the debt is capped at the debt. Owing nothing is an error, so a mistyped account does not pass quietly. An optional memo (up to 80 bytes, like `book`) says why. It is stored on the `disown` row, so both parties see it in their history. Wallets treat it as a high-trust action.

On the creditor’s page, select the currency and choose **Advanced → Disown debt**, then confirm. This is not how to record a repayment.

### Credit lines

Posted by the creditor (`st_crd_lne`). The debtor must already exist as a chain account.

| Term | Meaning |
|------|---------|
| Limit | Cap on what the debtor may owe |
| Remaining | Unused depleting-line budget. Ignored on revolving lines |
| Deplete | If on, each `new_draw` spends `remaining`; repayment does not restore it |

`limit` is not a deposited balance. Drawing uses **headroom**: `limit − owed` (and `remaining` if depleting). The budget starts at the limit when depletion is first enabled. Later limit cuts can reduce it, but neither raising the limit nor toggling depletion refills it.

A **0-limit line** is still a line: consent to be a known counterparty. Removing the line is `rm_crd_lne`. The balance is untouched.

### Connection (a path hop)

Not a table: a snapshot of one `Pair` row. For creditor C, debtor D, asset X:

- **Forward:** D already owes C.
- **Reverse:** C already owes D (unwind — **no line required**).
- **Line:** C’s facility to D, if any.

**Headroom** = unused line (`limit − owed`, also capped by `remaining` if depleting).
**Capacity** = reverse claim + headroom.
**new_draw** = amount − reverse (the part that hits the line).

**Draw** of 1000 against a 400 reverse claim: unwind 400 + new_draw 600. After net, D owes C 600. `remaining` (depleting lines) is consumed only for **new_draw**.

`knows(who, them, asset)`: `who` lined `them` in **any** asset (0-limit is enough). A line says who `who` trusts and only `who` can post it, so it counts in every asset; the hop still needs `them`’s own line to `who` in the hop’s asset for capacity. A debt is not consent in either direction. `them` can make themselves owe `who` by signing `deposit`, and can make `who` owe them by taking one of `who`’s standing offers: selling into a token pool, a cash-in quote, or a buy-claim offer. A hop that only unwinds such a reverse claim (`new_draw == 0`) is still allowed.

---

## Path pay

`path_pay(route, amount, min_return, invoice)` is atomic. `route` is a sealed list of hops from the query service; each hop is `(account, asset_id)` plus the exact amount it must draw, and execution fails if the live price of any hop differs.

### Hop 0

The **sender** draws `amount` on the first hop. No hop fee. Needs a connection (line and/or reverse claim).

### Later hops

Forwarding is optional. Set the currency default in **Settings → Payment forwarding** or set terms for forwarding **to** a person under **Credit & permissions** on their page. Posting a rate or pool does not enable forwarding.

The current path debtor (the previous hop’s account) must have a **live path-forward offer**:

- Live **specific** next hop if present; else live **global**.
- Expired specific does **not** block the global.
- Fees are Stripe-style: `out = in × (1 − percent) − fixed`. Hop 0 has no fee.

- `allow_unknown`: if off, the poster must already know the next hop (lined them in any asset, even at 0). A hop that only unwinds a reverse claim does not need that. If on, anyone who lined the poster can become their creditor. Checked at **pay** time, not when posting. A specific offer may be posted before that hop knows the poster; at pay time the hop still needs a line or unwind capacity.

### Currency change

If hop *i*’s asset differs from hop *i−1*, the previous hop’s **creditor** (the middle man) **sizes** the next hop: with their relay curve for that asset pair if they posted one, otherwise by applying their creditor-side FX offer. That does **not** rebook the previous claim: the payer still owes the middle man in the from-asset; the middle man takes the to-asset liability onward. The sender’s FX offer is ignored.

`min_return` is the final **amount_out** in the **last** hop’s asset.

### Paying an invoice

Share the link or QR code from **Outgoing → Link & QR**. `/pay/:id` identifies the invoice, not a fixed amount. The signed-in checkout refreshes the outstanding balance before review. Print the receipt on success; the ledger removes a fully paid invoice.

`pay_inv(route, max_spend, invoice)`:

- Remaining on the invoice is the exact **out**.
- Walk hops **backward** (undo hop fees, then FX) to compute the required send.
- Require send ≤ `max_spend`, then execute that send.
- Last hop must be the invoice poster in that asset.

If rounding skips the amount due, `quotePath` with `exactOut: true` looks for another route rather than overpaying. `path_pay` can also pass an `InvoiceId` for a partial payment. Both actions reject a payment above the live remaining amount.

An invoice fulfill **does not** shrink an existing debt to the payee. The books that change are the hop draws. Fulfillment updates the remaining amount and history, then calls the poster if notifications are enabled.

For example, on Pippa → Jo → Oli, an invoice from Oli with `settle_via = Jo` accepts the payment whether it increases Jo's debt to Oli or reduces Oli's debt to Jo. A route through a different final account fails, even if only one leg of a split takes that route. The billed account is not a restriction on who can pay.

### Checked payouts

Use `quotePath(firstHop: ...)` to find a suitable route. A quote filter is not a spending rule. Supply `pay_checked(route, amount_in, amount_out, requirements)` with expectations from the payer's own records, not from the supplied quote. Tally checks the signer, exact input and output, payee, source and destination assets and optional first hop against the sealed route, then reprices the draws as usual.

Set `PaymentRequirements.unwind_only` to require the entire first draw to reduce a claim the payer already holds against that first account. Even one unit of new borrowing fails, regardless of available credit. Later intermediaries still use their normal forwarding terms. This action pays one route without an invoice.

### Reviewing and splitting a payment

`quotePayment` takes a raw integer string: the amount to spend for exact-in, or the amount to deliver for exact-out. It first tries one path, then searches for a combination of 2–4 paths. For example, paths with capacity 40, 35 and 25 can deliver 100 together. Shared credit, reverse claims and FX orders count only once. Paths cannot reuse the same relay pool. The search has a work limit, so it does not guarantee the cheapest split or find every possible combination.

The simulation projects the signed-in payer’s total claims, debt and available credit in the spending currency. It groups draws against the same first counterparty before calculating claims used and new debt. The response uses raw integer strings and does not name intermediaries. It reserves nothing: a balance or offer can change before confirmation.

`pay_split` checks the sealed paths and both totals, executes all draws atomically and records one aggregate payment. A linked invoice must be paid in full at its live remaining amount. If any path fails, no draw or invoice change survives.

### Finding a path (off-chain)

`quotePath` (query service, signed-in payer or payee only) searches a **scoped subgraph** (lines + reverse claims + forward offers + FX), not the whole network, and returns a sealed route, not the hops. Same fee/FX formulas as chain. Exact-in: amount is what you send. Exact-out: amount is what the payee should receive; the quote finds the send.

The chain executes only sealed routes and re-prices every hop live. It never searches.

---

## Deposits and requests

### Deposit

For cash, dinner or groceries outside Tally, the person who received the payment or had an expense covered uses **Record**. The **receiver** (signer) books a liability to the **depositor**, then auto-nets. For a repayment, the creditor records what the debtor paid (opposite claim + net).

Alternatively, the payer can choose **Request → I already paid**. Only the named recipient can confirm. Confirmation records the same `deposit` with the optional `request_id` to fulfill the please-book; it doesn’t send money.

**Deposit for someone not on Tally yet.** Use **Accounts → Add → Invite someone**. Include an expense they covered, starting credit or both. At least one amount must be positive. Nothing is booked until someone claims the link. The first claimant gets the offered credit line, if any. Only the expense creates a `deposit`: you owe them that amount, net of anything they already owed you. Revoke an unclaimed invite and nothing needs undoing. The link is a bearer token, so hand it over like cash.

### Two request kinds (`st_req`)

Counterparty, amount, memo (80 bytes), optional expiry. The protocol allows partial fulfillment (`remaining` declines). Poster can `rm_req` while still open. Canceling or fully paying a request erases its row.

| Kind | Poster | Who fulfills | Effect |
|------|--------|----------------|--------|
| **Invoice** | Payee | Anyone with a path to the poster (`pay_inv`). `counterparty` is who was billed; omit for anyone | Last hop must be the poster. Does not shrink a prior loan to that payee. |
| **Please-book** | Person who sent value off-graph | **Only** the named recipient (the creditor for a repayment), via `deposit` | Opposite claim + auto-net. The poster cannot book this themselves. |

Invoice `counterparty` may be omitted. Please-book requires a named, existing account.

---

## Claim offers (buy / sell a claim)

Not a path payment. You transfer a claim on a **debtor** to a **buyer**. Claims are **fungible**: the transfer moves balance on the debtor’s `Pair` from the seller to the buyer. The seller receives face after the **maker’s** spread as an ordinary claim on the buyer. There is no rate to carry over, so the spread is the only price.

On `sell_claim` that claim is a deposit: the seller is signing and accepts the buyer’s IOU. On `buy_claim` it is a draw on the **seller’s credit line to the buyer** (reverse claim + headroom). A pure unwind of a debt the seller already owes the buyer needs no line. The ask alone does not take an unbacked IOU, even when the transfer itself only unwinds the debtor.

One table, `side` in the primary key (`1` buy, `2` sell). `debtor = 0` is global. Spread ppm is signed (`10_000` = 1%):

- **Buy** (poster’s bid, taker calls `sell_claim`): positive haircuts the seller; negative is a premium the buyer pays.
- **Sell** (poster’s ask, taker calls `buy_claim`): positive is the seller’s profit; negative is a discount.

`out = in × (1 − spread) − fee_fixed` after flipping sell so positive is the poster’s profit.

The taker signs a bound. `sell_claim` rejects proceeds below `min_proceeds`, and zero accepts any price. `buy_claim` rejects cost above `max_cost`. The buyer owes that cost as new debt, so a zero `max_cost` is refused.

The offer’s face budget is separate from a credit line. Each take spends that face amount and leaves the row at 0 so the poster can top up by posting again. A zero post is rejected. A spent specific offer still blocks the global one until it is removed or topped up.

When the take creates new exposure, the **debtor must know the buyer** (a line to them in any asset). New exposure requires the **buyer’s credit line** to the debtor and is **capped** with the same capacity as a path hop (reverse claim + headroom). A depleting line’s own budget is spent only on **new_draw**. A take that only unwinds a reverse claim needs no buyer line. The offer is the spread and the face budget; the line is who and how much new exposure. Checks run at **take**, not at post.

---

## Currency (FX)

Anyone posts `st_fx_ofr`: from-asset → to-asset, `side` (`Buy` for the creditor, `Sell` for the debtor), fixed fee in from-asset, `fx_rate` (`RATE_SCALE` fixed-point, `1_000_000` = 1:1), `remaining` (from-asset still accepted), expiry.

`to = (from − fee_fixed) × fx_rate / RATE_SCALE`. On a rebook the fee is added to the from-asset instead when the poster is the creditor (they are owed that asset); path pay always subtracts it. The poster keeps the rounding: a rebooked debt the taker owes rounds up, and an amount the poster owes rounds down, so splitting a rebook into small pieces saves nothing.

`take_fx(poster, from_asset, to_asset, execution, amount_from, bound)` uses the poster’s live quote. The taker cannot use their own rate.

- `RebookOnly` (plugin `rebookFx`, Medium trust) follows the existing claim and caps the fill at what is owed. It changes the denomination, nets against the reverse claim in the destination asset and never opens a trade.
- `TakeOrder(Buy)` (plugin `takeFx`, High trust) rebooks what the taker owes, then opens both legs for the rest. Each new leg needs line capacity or a reverse claim to unwind. A poster’s `rebook_only` buy rejects an order larger than the existing debt.
- `TakeOrder(Sell)` only rebooks what the poster owes the taker.

The bound is an unsigned destination-asset quantity, applied to this fill before netting against existing balances. `MinReceive(40)` requires a net receipt of at least 40; `MaxDebt(40)` allows at most 40 of net debt and requires a debt slice. Zero never permits net debt. A mixed buy charges the fixed fee on each slice and checks the bound once against their net. For example, a receipt of 60 and debt of 100 meet `MaxDebt(40)` but not `MaxDebt(39)`.

**`rebook_only`** (creditor side) narrows an order to settling debt the taker already owes the poster. A `TakeOrder(Buy)` larger than that debt is refused, a taker who owes nothing is refused, and path pay does not see the row, so it prices no payments and does not conflict with a pool for the pair. Use it for a quick deal such as turning a friend’s 12 weetbix debt into AUD. A debtor-side row only ever rebooks, so the flag changes nothing there. There is still one row per pair and side, so posting one replaces any creditor-side order for that pair, including half of a two-way rate.

**Path pay** does not call `take_fx`. It only uses the middle man’s quote to size the next hop.

### Relays

`st_relay` posts a constant-product curve between two Tally assets. Both reserves are virtual reserves, not a debt, and one row prices both directions; posting again replaces them. If the previous hop’s creditor has a relay for the pair, a path that changes asset there uses the curve instead of an FX offer. The outgoing IOU still needs forwarding permission and pays any forwarding fee.

`st_tok_relay` posts a Tally↔token pool. Only the owner funds it. `reserve_tally` is virtual, while `reserve_tokens` comes from the owner’s credit to Tally and goes into the Tokens sub-account `{owner}/{asset_id}/{token_id}`. Each owner can have one pool per pair. Different owners can offer the same pair at different prices.

**Each pool has its own swap fee.** Both posting actions require `fee_ppm` from 0 to 999,999 (0 to 99.9999%). The form starts at 0%. One rate applies to both directions. Change just the fee with `st_relay_fee` (IOUs) or `st_tok_fee` (tokens). Neither action changes a live reserve, moves funds or enables forwarding.

The owner keeps part of what comes **in**. For 100 TOK into a 0.3% pool, 99.7 TOK enters the reserve and Tally credits 0.3 TOK to the owner. With auto-debit off, **Claim to wallet** under **Token pools** takes that credit without closing the pool. For an IOU input, the owner receives the full draw (or cancels debt); only the amount after the fee increases the virtual reserve. In raw units, `priced = floor(input × (1,000,000 − fee_ppm) / 1,000,000)`. The difference is the fee. A swap that rounds to zero input or output cannot fill.

`tok_relay_out` draws Tally on the owner for tokens. `tok_relay_in` sells tokens from the sender’s credit to Tally, not the cash vault, for Tally the owner owes. A live global forward on the asset is separate: it increases a direct buyer’s IOU cost or reduces the IOU proceeds of a sale. `path_cash` ends a path by selling the last hop’s Tally for tokens from that account’s relay. A longer path pays the pool fee but no additional forward for token delivery.

Only the owner can close the pool (`rm_tok_relay`). Tally credits the owner with the tokens the pool holds **after trades**, not the amount originally posted. Closing does not change what anyone owes. To set new reserves, close the pool and post it again. If auto-debit is off, select the token in the posting form and choose **Claim to wallet** for the pending credit first.

### One credit relationship, several IOU pools

Zac has AUD and Tally lines with John, but none with James or Mike. John has lines with both of them. All three post AUD/Tally relays with 900 units on each side and no swap or forwarding fees. Swapping 300 AUD through just one pool returns 225 Tally. Sending 100 AUD to each pool returns **270 Tally**. Zac still deals only with John.

- For John’s pool, Zac draws on John in AUD and John draws on Zac in Tally.
- For James’s pool, John forwards AUD to James. James converts once and forwards Tally back to John, who forwards it to Zac. Mike’s leg works the same way.
- The shared lines must carry **300 AUD in total and 270 Tally back**, not just one leg. Existing debts cancel first. Only new exposure uses line headroom or a one-time budget. Each remote leg must also fit both lines between John and that owner.

John’s own pool takes its swap fee from the AUD input, then applies his Tally forwarding fee once. Each remote leg pays John’s AUD forward, the remote pool’s swap fee, the owner’s Tally forward and John’s Tally forward, in that order. Each forward charges its fixed fee separately. A live specific forward takes precedence over a global one. All the usual consent rules apply.

`quoteSwap` compares the best single path, including longer paths and fixed-rate FX, with groups of 2–4 distinct pools. It considers at most eight candidates per intermediary and checks rounded allocations against the shared return limit. If Zac also connects to Sarah, her group competes with John’s; the two are never combined. A tie stays on the single path. This is a bounded search, not a guarantee of the best possible split over the whole network.

The swap page shows the combined return and the number of pools, not the route participants. The plugin submits all sealed legs as `path_pay` actions in one transaction. If any leg fails, all changes to balances, budgets and reserves roll back.

### One token sale, several pools

Suppose three friends each have 900 TOK in a pool. Their virtual AUD reserves are 909, 900 and 900. With no fees, selling 300 TOK into just the first pool returns 227.25 AUD. Selling 100 into each returns 270.90 AUD. Shifting a little more to the first pool (about 103.32, 98.34 and 98.34 TOK) returns about **270.91 AUD**. The owners still fund and close their pools independently.

For a sale into reserves `T` and `F`, the curve pays `floor(F × priced / (T + priced))` using the token input after the pool fee. The owner’s live global forward takes its percentage and fixed fee from that face amount. The swap planner compares sets of 2–4 neighbouring pools in the requested pair, aiming to equalise the return on the **next** token after both pool and forwarding percentages. A higher-fee pool can still be worth using when it reduces slippage. It caps each leg at what the seller can accept, redistributes the rest, and checks nearby whole-unit allocations with the actual curve and fee rounding. A fixed fee is paid once per pool used. This is a bounded search: when more than eight pools qualify, it shortlists candidates at full and smaller trade sizes. It keeps a single or routed sale if the split does not beat its net return.

With `tok_split_in` you credit Tally once, then sign the total token input, each owner’s exact share of it, and **one minimum** for the combined Tally return. Each leg cancels what you owe that owner before using credit you’ve extended to them in that asset. Only new exposure spends a depleting line’s remaining budget. In contrast, `tok_relay_in` is a signed deposit and needs no line. The chain checks live prices, fees and capacity. If any leg fails or the total after fees falls short, none of the pools, claims or budgets change.

---

## Cash window (Tally ↔ Tokens)

Tally claims stay claims. Tokens stay Tokens. A **cash quote** is the edge: the poster (cashier) says a Tokens `TID` trades for a Tally asset at `fx_rate`, not necessarily 1:1.

`to = (from − fee_fixed) × fx_rate / RATE_SCALE`.

| `direction` | From | To | Take |
|----------|------|-----|------|
| Out | Tally | tokens | `cash_out`: draw on the poster’s line, receive tokens from their vault |
| In | tokens | Tally | `cash_in`: send tokens into the poster’s vault, book a deposit onto the poster |

Inventory is Tally’s Tokens sub-account `{account}/{token_id}`, the cash vault. There is no standalone deposit: tokens only enter a vault inside an action that needs them, from a `tokens.credit` to Tally made first. `st_csh_qte` on an out quote takes `fund_tokens` into the poster’s vault (zero adds none, and posting again tops it up). `cash_in` takes the taker’s tokens from their credit and `toSub`s them into the cashier’s vault, the same bucket `cash_out` spends. `csh_wd` is `fromSub` back to you. Tally keeps a small index of which tokens each vault holds (`VaultTokenTab`), because the Tokens tables are not Tally’s to read.

Out uses the same capacity / remaining as a path draw. In is the same book as deposit (repay if you owe them; otherwise you hold a claim on them). The quote’s own `remaining` is the taker’s input still available: Tally units on the way out, token units on the way in. A take spends it and leaves the row at 0 so the cashier can top up. The poster’s quote is consent. Tokens history records the coin move; Tally activity is `cash_out` / `cash_in`.

Multiple tokens per Tally asset: one quote row per `(poster, asset, token, is_out)`.

---

## History

Each writer emits a bilateral `history.tally.activity` event: one row per party as `account`, the other as `counterparty`. Amounts are **human decimals** at emit (asset precision; convert’s `netted` uses the destination asset).

Kinds include `path_draw`, `path_pay`, `deposit`, `book`, `cycle_net`, `forgive`, `disown`, `convert`, `take`, `relay`, `cash_out`, `cash_in`, `credit_line`, `rm_credit_line`, `book_auth`, `rm_book_auth`, `sell_claim` / `buy_claim`, `invoice`, `please_book`, `fulfill`, `req_cancel`.

Hop draws write the adjacent pairs (Alice↔Bob, Bob↔Carol). A **multi-hop** `path_pay` / `pay_inv` also writes **sender↔payee** (`kind: path_pay`): `amount` is what was sent (`asset_id` = first hop), `netted` is what was delivered (`other_asset_id` = last hop). Direct (1-hop) pays are only `path_draw` on that pair — same two people.

GraphQL `activity(account, counterparty?, assetId?)` is the pair view when both filters are set (matches `asset_id` **or** `other_asset_id`, so a USD delivery still shows on an AUD pair view). Omit them for the account-wide feed on **Activity** (`/history`). `asset_id` is interpolated as an integer in SQL (`?` would bind as text and miss). Claim-transfer `memo` is the **debtor**.

---

## Layers

| Layer | Role |
|-------|------|
| **service** (`tally`) | Tables and actions. Source of truth. |
| **r-tally** | GraphQL: public assets, offers, FX and relays; your own lines, obligations, requests and `activity` (rows you are a party to); `quotePayment`, `quotePath` and `quoteSwap`. |
| **plugin** | WIT `api` for the Supervisor (`setCreditLine`, `pathPay`, `iouSwap`, …). Human decimals in, raw out. |
| **ui** | React app on the `tally` subdomain. |

The query service runs off-chain path search (`path_find`) and looks for eligible settlement circles. It seals the results; the plugin submits the chosen proposal and the service rechecks it against live state.

### UI surfaces

- **Accounts** (`/accounts`) — the selected currency’s **Owed to you** and **You owe** totals exclude credit limits. Use **Send**, **Request** or **Record**.
  - Under **People**, choose **Balances**, **All people** (including contacts) or **Credit** (lines and expense permissions).
  - **Add** offers **Record an expense**, **Offer credit** and **Invite someone**. Register currencies with **New asset** in the currency picker.
- **Requests** (`/requests`) — **New request** offers **Ask for a payment** (invoice) and **I already paid** (please-book). Review **Incoming** and **Outgoing** requests and manage **Repeating payments** here.
- **Swap** (`/swap`) — exchange two IOUs or trade an IOU for tokens in either direction.
- **Activity** (`/history`) — your account-wide activity feed.

Open a name in **People** (`/accounts/:account`) to **Send**, **Request** or **Record** in the selected currency. If you owe them, **I already paid** asks them to confirm an outside payment. **Credit & permissions** covers credit offers, expense permission, circular settlement and forwarding to that person. The **Advanced** menu groups conversions, claim trades, scheduling repeating payments, write-off and disowning debt.

**Provide liquidity** (`/trade`) is for pools and fixed offers. Its **Trading vault** (`/tokens`) holds tokens for fixed offers, not wallet balances or pool reserves. **Settings** (`/settings`) has the preferred currency and per-currency defaults for circular settlement and payment forwarding.

---

## Units cheat sheet

| Thing | Unit |
|-------|------|
| Amounts on chain | Raw `u64` at asset precision (a pair balance is `i64`, so one claim is capped at `i64::MAX`) |
| Amounts in GraphQL / plugin / UI | Decimal strings (`"1.4500"`) |
| Hop %, claim spread | ppm (`10_000` = 1%) |
| FX `fx_rate` | `RATE_SCALE` (`1_000_000` = 1:1) |
| Expiry | Seconds (`0` expiry = never) |
| Asset precision | 0–8 decimal places |

---

## The pieces the stories used

**Deposit** — use **Record** for value received outside Tally. Jo choosing **Confirm** also records a deposit. Tally nets automatically.

**Please-book** — **I already paid** asks for confirmation. Pippa’s request alone cannot put Jo in debt.

**Invoice** — “Please pay me this.” Paid with a claim or a path. Last hop is the payee.

**Net** — two people owe each other; keep only the leftover. Every write does it automatically.

**Write-off / forgive** — you hold a claim and drop some or all of it. They do not sign.

**Credit line** — “I’ll let you owe me up to X.” Needed when someone draws *new* debt on you. Not needed to unwind an IOU that already exists.

**Path pay** — pay someone by walking through a friend, all or nothing.

**Path-forward** — “I’ll be that friend in the middle.” Mitchell on the bucks weekend.

**Buy-claim / sell-claim** — someone *buys your IOU*. Different tool from path pay. Not in these stories.
