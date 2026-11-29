# How Favor works

Favor is a **mutual-credit ledger**. There is no cash balance and no token you “have.” Value is always a directed claim: **A owes B** some amount of a registered asset.

A payment does not move coins. It **creates or shrinks obligations** along a path of credit lines. When two people already owe each other, Favor **nets** and keeps only the leftover.

This document is the system: first the idea and stories, then how the book is actually kept.

---

## Mental model

You never have “$10 in an account.” You only have:

- **Claim:** they owe you.
- **Debt:** you owe them.

Credit is **interest-free mutual credit**. A claim never grows or shrinks on its own: what is owed is what was booked, less what has been paid back, netted away, or written off.

The rest of Favor is machinery around that:

| Piece | Meaning |
|-------|---------|
| **Credit line** | “I am willing to be owed by you, up to this much.” A ceiling, not a pile of money. Interest-free. Posted by the **creditor**. |
| **Pair** | The actual debt. One row per two accounts and one asset: a single signed **balance** plus each side’s optional credit line. Only one direction is ever owed. |
| **Connection** | One directed pair in one asset: the line (if any) plus both claims, read from the `Pair`. A path hop *is* a connection. Capacity = reverse claim + unused line headroom. |
| **Path-forward offer** | “I will sit in the middle of a path.” Specific next hop, or **global**. |
| **Claim offer** | Standing bid or ask to **transfer** a claim on a debtor (not a path payment). |
| **FX offer** | Posted from→to FX quote. Path pay uses it only to **size** the next hop. `convert` actually rebooks. |
| **Request** | Invoice or please-book. Consent around who may write or pull. |

Alice paying Carol $1 via Bob:

1. Alice draws on Bob → Alice owes Bob $1.
2. Bob forwards to Carol (Bob has a live path-forward offer; Carol lined Bob, **or** Bob already owes Carol) → Bob owes Carol $1.

Carol is paid because she holds a claim. Bob is the middle book.

If Carol later pays Alice $1 the same way, those two claims **auto-net** to zero. Carol does **not** need Bob to have lined her, and Alice does not need to have lined Bob, as long as the reverse obligations are still there.

---

## Stories

### 1. Alice and Bob (direct friends)

They split dinners, petrol, concert tickets. No one else is involved.

**Bob pays the whole dinner, $60.** Alice’s share is $30.

Alice records it. Favor writes:

> Alice owes Bob $30.

That’s a **deposit**: real life happened (Bob paid the restaurant), and the book remembers.

**Next week Alice pays for both of them, $40.** Bob’s share is $20.

Bob records it:

> Bob owes Alice $20.

Favor sees both claims and **nets**. Now Alice only owes Bob $10.

That’s Splitwise. Deposit when someone covers you. The book shrinks by itself.

To “pay it off” in cash, Alice hands Bob $10 and records that she received $10 of value from him — the last claim nets away. They’re even.

No paths. No middle people. Just two friends and the notebook.

### 2. Pippa, Oli, and Jo (a little triangle)

- Pippa pays Oli **$800 rent** each month.
- Pippa and **Jo** shop together.
- **Oli and Jo** are engaged. They have a **deep credit line** between them.

They each fill their own trolley. At the till, **Pippa pays for both baskets**. Jo’s share was $70. Pippa sends Jo a **please-book**:

> I just paid $70 for your groceries. Please accept.

Jo hits **accept**. That is Jo’s **deposit**. Favor writes:

> Jo owes Pippa $70.

Pippa now holds a **claim on Jo**.

When rent is due, **Oli invoices Pippa $800**. Pippa pays **through Jo**:

1. **Pippa to Jo.** She already has a claim on Jo, so this hop **shrinks** it. No new line needed.
2. **Jo to Oli.** Jo draws on Oli’s line. Jo has a **path-forward offer**. Favor books Jo’s debt to Oli and nets whatever they already owe each other.

The invoice is paid because the last hop is Oli. Oli never “sees” money from Pippa. What he notices is that **Jo owes him more** (or he owes Jo less).

If Pippa’s claim on Jo is short of $800, she can hand Jo cash and Jo records a deposit. That tops up Jo’s debt to Pippa so the path will go through.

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

Everything lives on **Favor**, a psibase service. Quantities on chain are **raw integers** at the asset’s precision (USD 4 dp → `1.0000` is `10000`). GraphQL and the plugin show human decimals.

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

There is no interest, APR, grace period, or compounding. Lenders are paid only by forward fees, claim-sale spreads, FX / cash fees, and relay curves.

### Netting

Only one direction is ever owed, so every write that books a claim **nets** on the spot: a claim that meets a reverse claim cancels it first, and only the leftover (if any) is booked the new way. Draws, deposits, claim transfers, `convert`, and cash in/out all go through this one path.

There is no separate `net` action.

### Write-off (`forgive`)

The creditor drops some or all of what a debtor owes them. One-sided: the debtor does not sign. Capped at what is owed; an already-zero balance succeeds and does nothing.

UI: write-off on a savings/deposit row.

### Disowning a debt (`disown`)

The debtor reduces what **they** owe one account, for the rare case where something went wrong, such as a deposit booked by mistake. One-sided: the creditor does not sign, and it cannot be undone. It only touches the direct pair between the signer and the named creditor, in one asset. It can take the debt to zero and no further: it never books a claim the other way, and an amount above the debt is capped at the debt. Owing nothing is an error, so a mistyped account does not pass quietly. An optional memo (up to 80 bytes, like `book`) says why. It is stored on the `disown` row, so both parties see it in their history. Wallets treat it as a high-trust action.

UI: "Disown debt" under the red "Danger zone" in a currency card's More menu, behind a confirmation.

### Credit lines

Posted by the creditor (`st_crd_lne`). The debtor must already exist as a chain account.

| Term | Meaning |
|------|---------|
| Limit | Cap on what the debtor may owe |
| Remaining | Unused depleting-line budget. Ignored on revolving lines |
| Deplete | If on, each `new_draw` spends `remaining`; repayment does not restore it |

`limit` is not a deposited balance. Drawing uses **headroom**: `limit − owed` (and `remaining` if depleting).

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

`knows(who, them, asset)`: `who` lined `them` in **any** asset (0-limit is enough), or `who` already owes `them` in **this** asset. A line says who `who` trusts and only `who` can post it, so it counts in every asset; the hop still needs `them`’s own line to `who` in the hop’s asset for capacity. A debt says nothing about other assets, so it stays per-asset. A claim only the other way (`them` owes `who`) is not enough: `them` can create that alone by signing `deposit`. A hop that only unwinds such a reverse claim (`new_draw == 0`) is still allowed.

---

## Path pay

`path_pay(route, amount, min_return, request_id)` is atomic. `route` is a sealed list of hops from `quotePath`; each hop is `(account, asset_id)` plus the exact amount it must draw, and execution fails if the live price of any hop differs.

### Hop 0

The **sender** draws `amount` on the first hop. No hop fee. Needs a connection (line and/or reverse claim).

### Later hops

The current path debtor (the previous hop’s account) must have a **live path-forward offer**:

- Live **specific** next hop if present; else live **global**.
- Expired specific does **not** block the global.
- Fees are Stripe-style: `out = in × (1 − percent) − fixed`. Hop 0 has no fee.

- `allow_unknown`: if off, the poster must already know the next hop (lined them in any asset, or already owes them in this one). A hop that only unwinds a reverse claim does not need that. If on, anyone who lined the poster can become their creditor. Checked at **pay** time, not when posting. A specific offer may be posted before that hop knows the poster; at pay time the hop still needs a line, existing debt, or unwind capacity.

### Currency change

If hop *i*’s asset differs from hop *i−1*, the previous hop’s **creditor** (the middle man) **sizes** the next hop: with their relay curve for that asset pair if they posted one, otherwise by applying their creditor-side FX offer. That does **not** rebook the previous claim: the payer still owes the middle man in the from-asset; the middle man takes the to-asset liability onward. The sender’s FX offer is ignored.

`min_return` is the final **amount_out** in the **last** hop’s asset.

### Paying an invoice

`pay_inv(hops, max_spend, request_id)`:

- Remaining on the invoice is the exact **out**.
- Walk hops **backward** (undo hop fees, then FX) to compute the required send.
- Require send ≤ `max_spend`, then execute that send.
- Last hop must be the invoice poster in that asset.

`path_pay` can also pass a `request_id`; it ticks remaining after a successful walk. Prefer `pay_inv` when paying a bill.

An invoice fulfill **does not** shrink an existing debt to the payee. The books that change are the hop draws. Fulfill only decreases `remaining` and writes history.

### Finding a path (off-chain)

`quotePath` (query service, signed-in payer or payee only) searches a **scoped subgraph** (lines + reverse claims + forward offers + FX), not the whole network, and returns a sealed route, not the hops. Same fee/FX formulas as chain. Exact-in: amount is what you send. Exact-out: amount is what the payee should receive; the quote finds the send.

The chain executes only a route that `quotePath` sealed, and re-prices every hop live. It never searches.

---

## Deposits and requests

### Deposit

Off-graph value enters here: cash, dinner, groceries. The **receiver** (signer) books a liability to the **depositor**, then auto-nets. That is also how you **repay**: the creditor deposits the debtor (opposite claim + net).

Optional `request_id` to fulfill a please-book.

**Deposit for someone not on Favor yet.** An invite can carry a deposit (and a credit line, or both). Nothing is booked when you create it. Whoever claims it first becomes your creditor for that amount, booked the same way as a `deposit` and netted against anything they already owed you. Revoke an unclaimed invite and nothing needs undoing. The link is a bearer token, so hand it over like cash.

### Two request kinds (`st_req`)

Counterparty, amount, memo (80 bytes), optional expiry. Fulfillment is partial (`remaining` declines). Poster can `rm_req` while still open. Cancel erases the row; a fully paid request stays with `remaining = 0`.

| Kind | Poster | Who fulfills | Effect |
|------|--------|----------------|--------|
| **Invoice** (`1`) | Payee | Anyone with a path to the poster (`pay_inv`). `counterparty` is who was billed; `0` = anyone | Last hop must be the poster. Does not shrink a prior loan to that payee. |
| **Please-book** (`2`) | Person who sent value off-graph | **Only** the named creditor, via `deposit` | Opposite claim + auto-net. The poster cannot book this themselves. |

Invoice `counterparty` may be 0. Please-book requires a named, existing account.

---

## Claim offers (buy / sell a claim)

Not a path payment. You transfer a claim on a **debtor** to a **buyer**. Claims are **fungible**: the transfer moves balance on the debtor’s `Pair` from the seller to the buyer. The seller receives face after the **maker’s** spread as an ordinary claim on the buyer. There is no rate to carry over, so the spread is the only price.

On `sell_claim` that claim is a deposit: the seller is signing and accepts the buyer’s IOU. On `buy_claim` it is a draw on the **seller’s credit line to the buyer** (reverse claim + headroom). A pure unwind of a debt the seller already owes the buyer needs no line. The ask alone does not take an unbacked IOU, even when the transfer itself only unwinds the debtor.

One table, `side` in the primary key (`1` buy, `2` sell). `debtor = 0` is global. Spread ppm is signed (`10_000` = 1%):

- **Buy** (poster’s bid, taker calls `sell_claim`): positive haircuts the seller; negative is a premium the buyer pays.
- **Sell** (poster’s ask, taker calls `buy_claim`): positive is the seller’s profit; negative is a discount.

`out = in × (1 − spread) − fee_fixed` after flipping sell so positive is the poster’s profit.

The taker signs a bound. `sell_claim` rejects proceeds below `min_proceeds`. `buy_claim` rejects cost above `max_cost`. Zero does not bound.

The offer’s face budget is separate from a credit line. Each take spends that face amount and leaves the row at 0 so the poster can top up by posting again. A zero post is rejected. A spent specific offer still blocks the global one until it is removed or topped up.

When the take creates new exposure, the **debtor must know the buyer** (a line to them in any asset, or a live claim in this one). New exposure requires the **buyer’s credit line** to the debtor and is **capped** with the same capacity as a path hop (reverse claim + headroom). A depleting line’s own budget is spent only on **new_draw**. A take that only unwinds a reverse claim needs no buyer line. The offer is the spread and the face budget; the line is who and how much new exposure. Checks run at **take**, not at post.

---

## Currency (FX)

Anyone posts `st_fx_ofr`: from-asset → to-asset, `poster_is_creditor` (which debt direction the offer applies to), fixed fee in from-asset, `fx_rate` (`RATE_SCALE` fixed-point, `1_000_000` = 1:1), `remaining` (from-asset still accepted), expiry.

`to = (from − fee_fixed) × fx_rate / RATE_SCALE`. On `convert` the fee is added to the from-asset instead when the poster is the creditor (they are owed that asset); path pay always subtracts it.

**`convert`** reduces the leftover from-asset claim and rebooks it in the to-asset at the counterparty’s live quote, then nets against any to-asset claim the other way. You cannot re-denominate a claim at a rate you set yourself.

**`take_fx`** is the order take. A buy rebooks any from-asset the taker still owes the poster (same as `convert`), then opens both legs for the rest: the taker owes the poster the from-asset, and the poster owes the taker the priced to-asset. Each leg needs that party’s line as capacity (or a reverse claim to unwind). A sell only rebooks from-asset the poster owes the taker. No path and no hop fee.

**`rebook_only`** (creditor side) narrows an order to settling debt the taker already owes the poster. A `take_fx` larger than that debt is refused, a taker who owes nothing is refused, and path pay does not see the row, so it prices no payments and does not conflict with a pool for the pair. Use it for a quick deal such as turning a friend’s 12 weetbix debt into AUD. A debtor-side row only ever rebooks, so the flag changes nothing there. There is still one row per pair and side, so posting one replaces any creditor-side order for that pair, including half of a two-way rate.

**Path pay** does not call `convert` or `take_fx`. It only uses the middle man’s quote to size the next hop.

### Relays

`st_relay` posts a constant-product curve between two Favor assets. Both reserves are virtual reserves, not a debt, and one row prices both directions; posting again replaces them. If the previous hop’s creditor has a relay for the pair, a path that changes asset there uses the curve instead of an FX offer. The curve has no fee: a path that continues pays the forward fee.

`st_tok_relay` is the Favor↔token version: `reserve_favor` is a virtual reserve, and `reserve_tokens` is pulled into a Tokens sub-account `{owner}/{asset_id}/{token_id}`. `tok_relay_out` draws Favor on the owner for tokens; `tok_relay_in` sells tokens into the pool for Favor the owner owes, taking them from the sender’s credit to Favor, as when a pool is funded, not from the vault. A live global forward on the asset is applied to direct swaps. `path_cash` ends a path by selling the last hop’s Favor for tokens from that account’s relay.

---

## Cash window (Favor ↔ Tokens)

Favor claims stay claims. Tokens stay Tokens. A **cash quote** is the edge: the poster (cashier) says a Tokens `TID` trades for a Favor asset at `fx_rate`, not necessarily 1:1.

`to = (from − fee_fixed) × fx_rate / RATE_SCALE`.

| `is_out` | From | To | Take |
|----------|------|-----|------|
| true | Favor | tokens | `cash_out`: draw on the poster’s line, receive tokens from their vault |
| false | tokens | Favor | `cash_in`: send tokens into the poster’s vault, book a deposit onto the poster |

Inventory is Favor’s Tokens sub-account `{account}/{token_id}`, the cash vault. There is no standalone deposit: tokens only enter a vault inside an action that needs them, from a `tokens.credit` to Favor made first. `st_csh_qte` on an out quote takes `fund_tokens` into the poster’s vault (zero adds none, and posting again tops it up). `cash_in` takes the taker’s tokens from their credit and `toSub`s them into the cashier’s vault, the same bucket `cash_out` spends. `csh_wd` is `fromSub` back to you. Favor keeps a small index of which tokens each vault holds (`VaultTokenTab`), because the Tokens tables are not Favor’s to read.

Out uses the same capacity / remaining as a path draw. In is the same book as deposit (repay if you owe them; otherwise you hold a claim on them). The quote’s own `remaining` is the taker’s input still available: Favor units on the way out, token units on the way in. A take spends it and leaves the row at 0 so the cashier can top up. The poster’s quote is consent. Tokens history records the coin move; Favor activity is `cash_out` / `cash_in`.

Multiple tokens per Favor asset: one quote row per `(poster, asset, token, is_out)`.

---

## History

Each writer emits a bilateral `history.favor.activity` event: one row per party as `account`, the other as `counterparty`. Amounts are **human decimals** at emit (asset precision; convert’s `netted` uses the destination asset).

Kinds include `path_draw`, `path_pay`, `deposit`, `book`, `forgive`, `disown`, `convert`, `take`, `relay`, `cash_out`, `cash_in`, `credit_line`, `rm_credit_line`, `book_auth`, `rm_book_auth`, `sell_claim` / `buy_claim`, `invoice`, `please_book`, `fulfill`, `req_cancel`.

Hop draws write the adjacent pairs (Alice↔Bob, Bob↔Carol). A **multi-hop** `path_pay` / `pay_inv` also writes **sender↔payee** (`kind: path_pay`): `amount` is what was sent (`asset_id` = first hop), `netted` is what was delivered (`other_asset_id` = last hop). Direct (1-hop) pays are only `path_draw` on that pair — same two people.

GraphQL `activity(account, counterparty?, assetId?)` is the pair view when both filters are set (matches `asset_id` **or** `other_asset_id`, so a USD delivery still shows on an AUD pair view). Omit them for the account feed (Accounts page). `asset_id` is interpolated as an integer in SQL (`?` would bind as text and miss). Claim-transfer `memo` is the **debtor**.

---

## Layers

| Layer | Role |
|-------|------|
| **service** (`favor`) | Tables and actions. Source of truth. |
| **r-favor** | GraphQL: public assets, offers, FX and relays; your own lines, obligations, requests and `activity` (rows you are a party to); `quotePath`. |
| **plugin** | WIT `api` for the Supervisor (`setCreditLine`, `pathPay`, `quotePath`, …). Human decimals in, raw out. |
| **ui** | React app on the `favor` subdomain. |

Off-chain path search lives in the service crate (`path_find`) and is called from the plugin. The query service only serves the subgraph.

### UI surfaces

- `/accounts` — claims you hold and liabilities you owe; offer/edit lines; transfer dialog; activity feed below. Old `/path-pay` links redirect here.
- `/requests` — invoices, deposit requests
- `/policies` — path-forward, claim offers, currency

New assets are registered from the currency picker on Accounts. `/assets` redirects there.

`/obligations` redirects to `/accounts`.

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

**Deposit** — “Something real happened. Write it down.” Then net. Jo hitting accept *is* a deposit.

**Please-book** — “Please write down that I covered you.” Pippa cannot put Jo in debt by herself.

**Invoice** — “Please pay me this.” Paid with a claim or a path. Last hop is the payee.

**Net** — two people owe each other; keep only the leftover. Every write does it automatically.

**Write-off / forgive** — you hold a claim and drop some or all of it. They do not sign.

**Credit line** — “I’ll let you owe me up to X.” Needed when someone draws *new* debt on you. Not needed to unwind an IOU that already exists.

**Path pay** — pay someone by walking through a friend, all or nothing.

**Path-forward** — “I’ll be that friend in the middle.” Mitchell on the bucks weekend.

**Buy-claim / sell-claim** — someone *buys your IOU*. Different tool from path pay. Not in these stories.
