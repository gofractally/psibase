# Tally

Tally is a **mutual-credit** ledger. There is no cash balance and no token you “have.” Value is always a directed claim: **A owes B** some amount of a registered asset.

A payment does not move coins. It **creates or shrinks obligations** along a path of credit lines (and, when the books already run the other way, it **unwinds** those claims).

Credit is **interest-free**. Nothing accrues on a claim: what is owed today is what was booked, less what has been paid back or written off. There is no APR, grace period, or compounding anywhere.

## Mental model

- **Credit line** — B is willing to be owed by A, up to a limit. A can *draw* on B: A becomes debtor, B creditor.
- **Pair** — one row per two accounts and one asset. It holds a single signed **balance** (who owes whom, and how much) plus each side’s optional credit line. Only one direction is ever owed.
- **Path-forward offer** — B’s standing terms for *sitting in the middle* of a `path_pay`. Specific next hop, or **global** (any next hop).
- **Claim offer** — standing **buy** (`sell_claim` hits it) or **sell** (`buy_claim` hits it) **spread** for transferring a claim on a debtor. Specific debtor, or **global**. Who and how much come from the buyer’s credit line to that debtor.
- **FX offer** — a posted from→to FX offer. Others rebook a claim or fill the order with `take_fx`. Path pay uses it to size a hop when the poster is in the middle.

Alice uses **Send** to pay Carol $1. Suppose everyone starts even and Tally finds a fee-free path through Bob:

1. Alice draws on Bob’s line → Alice owes Bob $1.
2. Bob’s live path-forward offer allows forwarding to Carol. He draws on Carol’s line → Bob owes Carol $1.

Carol is paid in the sense that she holds a claim. Bob is the middle book.

If Bob also allows fee-free forwarding to Alice, Carol can send Alice $1 back through Bob. Those two claims **auto-net** to zero. Carol does **not** need Bob to have lined her, and Alice does not need to have lined Bob, as long as the reverse obligations are still there.

## Credit lines

Posted by the **creditor** (`st_crd_lne` / `setCreditLine`). The debtor must already exist as a chain account.

| Term | Meaning |
|------|---------|
| Limit | Cap on what the debtor may owe, revolving unless deplete is on |
| Remaining | Unused depleting-line budget. Ignored on revolving lines |
| Deplete | If on, each `new_draw` spends `remaining`; repayment does not restore it |

`limit` is not a deposited balance. Drawing uses **headroom**: `limit − owed` (and `remaining` if depleting).

A path hop is a **connection**: that directed pair in one asset — the creditor’s line (if any) plus both claims. **Capacity** is reverse claim + headroom. A draw unwinds the reverse claim, then books **new_draw** on the line (1000 against a 400 reverse claim → unwind 400 + new_draw 600). The reverse claim does not need a line.

The first switch to depleting sets the budget to the chosen limit. After that, lowering the limit can reduce the budget, but raising it or switching to revolving and back cannot refill it. A **0-limit line** is still a line: consent to be a known counterparty. `rm_crd_lne` removes the line and its budget history, leaving any balance untouched.

Lines cost nothing to use. Intermediaries and market makers earn only from what they post: **forward fees**, **claim-sale spreads**, **FX / cash fees**, and **pool prices and swap fees**.

## Balance and netting

Each `Pair` is keyed by `(low, high, asset)`, where `low` is the account with the smaller account number. Its `balance` is signed: `> 0` means `high` owes `low`; `< 0` means `low` owes `high`. `low_line` and `high_line` are each side’s credit line (`limit`, `deplete`, `remaining`). A row with no balance and no line is deleted.

Balances are `i64` internally, so a single claim balance cannot exceed `i64::MAX` base units; booking past that fails.

Every write that books a claim **auto-nets**: a claim that meets a reverse claim cancels it first, so only one direction is ever owed. Equal value both ways cancels to zero; otherwise the leftover points one way.

A direct **Send** first reduces what the recipient owes you. Any excess increases what **you owe them**. Sending directly to your creditor does **not** repay your debt.

For a payment **outside Tally**, the recipient uses **Record**. This is a **deposit**: the receiver books a liability to the depositor, then nets. For a cash repayment, the creditor records the cash received from the debtor. Alternatively, the payer can choose **Request → I already paid** and ask the recipient to confirm it.

There is no separate `net` action for two people. Circular settlement is a separate opt-in action, never a side effect of a payment.

`forgive` is a one-sided write-off: the **creditor** reduces what the debtor owes them (capped at the amount owed; a zero balance does nothing). The debtor does not sign.

### Circular settlement

These network permissions apply to general ledger settlement. Direct credit created by paying a group invoice has a separate, automatic rule limited to that group (see **Group expenses**).

If John owes Brandon $12, Brandon owes Mike $5, and Mike owes John $8, settling the circle subtracts $5 from all three debts. That leaves $7, $0 and $3. Everyone owes $5 less and is owed $5 less. No money moves, no fee is charged, and no credit line is required or spent.

- **Consent is off by default.** In **Settings**, choose a currency to set its circular settlement default or review exceptions. On a person’s page, **Credit & permissions → Circular settlement** lets you use the default, always allow or never allow. Circles can have 3–256 participants. Both parties to every debt must allow settlement with each other in that currency.
- **Discovery is automatic; clearing is not.** When **Accounts** shows a match for the selected currency, choose **Review**, then **Clear [amount]** to sign. The signed-in caller’s `nettingSettings` lists their explicit choices. `settlementOpportunities(assetId)` returns `[]` or the largest eligible reduction as a human decimal `amount` with `assetId`, an opaque `settlement` and `expiresAt` (Unix seconds). Discovery expands at most 256 accounts and checks at most 8,192 pair rows across currencies. If the search exceeds either budget, it reports an error rather than claiming there is no match. Any participant can submit their own 60-second proposal. `settle` rechecks the signer, currency, exact amount, every balance and both permissions on every debt before changing any balance.
- **Privacy has limits.** Neither discovery nor review names the other people. Each `cycle_net` history entry names only that pair. Even so, a match or the two changes in your history can let you infer relationships in the circle. The padded proposal size can reveal a range of circle lengths. Refresh outstanding proposals after upgrading to the v2 seal. As with payment routes, the seal does not hide chain state or history from those who can read it.

## Requests

Two kinds (`st_req` / `createRequest`). Counterparty, amount, memo (80 bytes), optional expiry. Invoice `counterparty` may be omitted (anyone). Please-book requires a named party.

| Kind | Poster | Fulfiller | Effect |
|------|--------|-----------|--------|
| **Invoice** | Payee | Anyone with a path to the poster, via `pay_inv` (`counterparty` is who was billed; omit for open) | Walks hops backward from remaining; `max_spend` is the send budget. Does **not** shrink an existing loan to that payee. |
| **Please-book** | Debtor (or whoever sent value off-graph) | **Only** the named recipient (the creditor for a repayment), via `deposit` with `request_id` | Opposite claim + auto-net. The poster cannot book this themselves. |

The protocol allows partial fulfillment (`remaining` declines). Poster can `rm_req` while still open. Activity records `request_id` and memo on create / cancel / fulfill (and on the deposit that books a please-book).

Choose **Request** on Accounts or **Requests → New request**. On a person’s page, **Request** fills in their account for you. Creating a request changes no balances.

- **Ask for a payment** creates an invoice. Share it from **Outgoing → Link & QR**. The link and QR code point to `/pay/:id` and contain no amount or payment instructions. Sign in to see the live invoice. **Review payment** refreshes the balance before you confirm. Print the receipt after payment; fully paid invoices are removed and the link cannot recover the receipt.
- **I already paid** asks the named person to confirm a payment or expense outside Tally (please-book). Choose **Incoming → Review → Confirm** only if you received the payment or had the expense covered. Confirmation updates the balance; it sends no money.

### Service invoices

The service action `st_req` accepts three optional arguments after expiry:

- `settle_via` (invoice only): require the account immediately before the poster on **every** leg. On a direct payment this is the payer. It selects the relationship, not the direction of the balance after netting. Use the invoice's `settleVia` as `lastHop` in `quotePath` or `quotePayment`.
- `notify` (invoice only): call the poster's `on_inv_paid(request_id, asset_id, total_paid, total_invoiced, payer, ref_id)` synchronously after each payment. **Authenticate Tally as the sender**. `payer` funded this installment and may differ from the beneficiary recorded by the poster. `ref_id` is `None` if omitted at creation. Totals are cumulative, in raw asset units. Tally stores the updated balance through the callback and removes a fully paid row only after the callback succeeds. Use the arguments rather than calling back into Tally. Rejecting a callback rolls back the payment; require equal totals to reject installments.
- `ref_id`: a nonzero u64 scoped to the poster. Query with `requestByRef(poster, refId)` using a decimal string. Expired requests return `null` even before cleanup. A live duplicate fails. Fulfillment or cancellation releases the reference; reusing an expired reference removes the old row. Use a fresh reference for each attempt, not as a permanent payment identifier.

`pay_inv` requires an `InvoiceId`; `path_pay` and `pay_split` take an optional one. Use `InvoiceId::Id(id)` for an existing invoice. For one transaction, choose a fresh reference, have the poster call `st_req` and store its returned ID, then pay with `InvoiceId::Ref(InvoiceRef { poster, ref_id })`. Quote the route before creation. No request ID prediction is needed. The legacy plugin still takes numeric IDs and creates requests with the optional fields unset.

## Group expenses

Choose **Groups → New group** and add 2–16 people including yourself. For each person choose **Account** for an existing username or **Personal invite** for a named pending seat. The owner can also add people later. New seats start with zero shares for earlier expenses. Groups stay open after settlement. Any member can add expenses in up to four currencies, including currencies with recorded payments. Only the owner can cancel an empty group with no payment history.

**Personal invitations.** Use **Link & QR** to share each single-use link privately. The first eligible account to claim it gets the seat and can see all group history. The label is not an identity check. The invitation preview includes the group name and owner, but not expenses, labels or other members. Links support existing accounts and new account creation. The creation form shows the network resource estimate; joining does not extend credit, book a deposit or authorize payment.

You can assign shares to pending people, but they cannot be payers or invoice parties until they join. Revoking a link leaves the seat and shares intact. Renew it to invalidate the previous link and create another if it expires or you lose the local copy. After a claim the owner can reclaim unused invite resources without removing the member.

1. **Add expense** records who paid, a description, and the shares. Split equally among selected people, enter exact amounts, assign percentages with a running total, or use relative shares. **Adjustment** splits the total minus all adjustments equally, then adds each person’s signed adjustment back. A blank means zero. For example, on a $20 bill, entering `-2` for yourself and leaving Isabelle blank gives you $9 and Isabelle $11. Fractional units go to the largest remainders, breaking ties by member order. The author or group owner can edit or remove an expense.
2. **Outstanding balances** shows each person's paid amount, share and difference. Within each currency, Tally matches net debtors to net creditors in member order. It does not convert currencies or change pre-existing debts. For example, if John paid $600, Mike $180 and Brandon $120 and all expenses were shared equally, Mike owes John $120 and Brandon owes John $180.
3. **Create invoice** is available to either party for a current balance. No vote or automatic payment occurs. Pay from **Groups** or **Requests**. Only amounts delivered against that invoice count toward group settlement, including partial payments. Paying on someone’s behalf reduces the billed member’s balance. Cancelling an invoice does not settle its unpaid amount.
4. **Corrections** recalculate balances and cancel open group invoices, not past payments. If Isabelle paid John $20 and her corrected share is $15, John owes her $5 in a two-person group. He can pay it back or let later expenses offset it. Larger groups net the credit against other balances in that currency. Legacy finalized sheets remain read-only because closed invoices did not distinguish payment from cancellation.

**Automatic group simplification.** Paying your own group invoice authorizes automatic circular settlement of the new direct credit that payment creates. No separate setting, signature or fee is needed. This includes partial payments and the direct leg of a split payment. Reverse balances offset first; personal loans, earlier untracked payments, third-party payments and intermediary hops do not qualify. Only debts tagged to the same group and currency can be cleared together. The service reduces all sides equally, records `cycle_net` activity and leaves invoice history, overall net positions and depleting budgets unchanged. A general repayment, write-off or other reduction consumes tagged debt first, in ascending group ID order. Adding new personal credit cannot restore an old tag.

The authenticated queries `expenseGroups(before)` (20 newest memberships per page) and `expenseGroup(id)` are member-only. All members see cumulative settlements by billed member, recipient and currency. Only invoice parties receive their invoice id and live remaining amount. Shares and payment amounts are raw integer strings. As with requests, group contents are on-chain; avoid sensitive descriptions. Group IDs use the same monotonic sequence as request IDs.

## Path pay

`path_pay(route, amount, min_return, invoice)` is atomic. `route` is a sealed blob from the query service, not a hop list. The query service searches, then seals the hops; execution opens the blob and never searches. It checks the sender is the quoted payer, the blob is not expired (60 seconds) and was sealed with the current key, and `amount` matches. Everything below describes what each hop then does.

**Every hop is quoted to an exact amount.** Each sealed slot carries what that hop draws, in the hop's asset and after fees. Execution prices every hop live and aborts with `path price changed since the quote` if any draw differs. Changing a forward fee, FX quote, pool fee or reserve after the quote therefore fails the payment if it changes a draw. It does not fill at a worse price just because that price is still above `min_return`. `min_return` stays as your own floor on top. A fee that moves and moves back before inclusion does not matter, and settings that do not change any draw (a looser limit, a later expiry) do not invalidate a quote. There is no separate revision counter on lines or offers.

- **Hop 0** — sender draws on the first account (line and/or reverse claim). No hop fee.
- **Later hops** — the current path debtor must have a **live** path-forward offer. Specific next hop if live; otherwise a live global. Expired specific does **not** block the global. Buy-claim offers are not used here.
- **Asset change** — the previous hop’s **creditor** (middle man) sizes the next hop: with their relay curve for the pair if they posted one, otherwise their creditor-side FX offer. The payer’s claim stays in the from-asset; the middle man takes the to-asset liability. The sender’s offer is ignored.
- **min_return** — final **amount_out** in the last hop’s asset must be at least this.
- **Invoice** — `pay_inv(route, max_spend, invoice)` pays exactly the outstanding amount. `max_spend` is the send budget. An exact-out `quotePath` skips routes where FX or relay rounding would overpay, and returns no path if none can deliver exactly. `path_pay` with an invoice ID allows partial payments but rejects overpayments.

`quotePayment` uses the signed-in payer. Pass `amount` as a raw integer string (unlike `quotePath`, which accepts a decimal). Set `exactOut` to target what the recipient gets rather than what you spend. Review shows the quoted totals, the amounts per path and the projected changes to your claims, debt and available credit in the spending currency. This is not a reservation.

Tally prefers one path. If none can fill the payment, it tries 2–4 distinct paths. Paths with the same ordered accounts and currencies count as duplicates even if the amounts or seals differ. Search is bounded and paths cannot share a relay pool, so it may miss a feasible or cheaper split. `pay_split` checks the exact combined input and output and, for invoices, the full live balance. All paths succeed together or none do.

`quotePath` on the query service needs a signed-in caller who is the payer or the payee. It searches a scoped subgraph (lines + reverse claims + clearing + FX), not the full network, and returns the sealed route with amounts in raw units, an expiry, and a hop count. It does not return the hops.

In **Send**, enter **You spend** (exact-in) or **They receive** (exact-out; Tally finds the required spend). **Review payment** shows both amounts and how fees are included, not the route. For a direct, same-currency payment, it also shows the balance **Now** and **After**.

### Repeating payments the payee runs

The payer picks the route of any payment she signs. A repeating payment is different: the payee can run it, so the payee picks the route. A line to the payer is no protection, because anyone can extend one unasked. A payee could open a line to the payer from a second account, charge a high forwarding fee on it, and route the payment through it, collecting up to `max_spend` minus `amount` every period and leaving the payer owing that account.

So when the payee runs a series, the first hop must be one of:
- the payee, whom the payer named when creating the series,
- an account the payer **knows**: she has a line to them in any asset (even at limit 0), or
- an account that owes the payer at least the draw, so it only cancels their debt.

This is the same test a forwarder with `allow_unknown` off applies to its next hop. The payer's own run is her own choice of route and has no such limit. The payee's quote only offers starts the chain will accept, so a payer who wants her payee able to collect through a hub should line that hub (limit 0 is enough). A hub that forwards to anyone (`allow_unknown` on) still lets a later hop be chosen by the payee, and `max_spend` remains the ceiling.

### What the seal does and does not hide

The route is sealed with a 12-slot envelope, padded so the blob does not show how many hops were used. The UI and plugin never handle hops. The key is **objective state** and is passed as an action argument, so it is readable by any service and by anyone reading history. The seal is not secrecy from validators.

The query service answers private data only to a signed-in caller, and only with rows the caller is a party to: `creditLines`, `obligations`, `bookAuths`, `exposure`, `requests`/`request`, `payAuths`, `forwardOffers` (your own routing fees), `invites` and `activity` (your own history). Asking about another account returns just what is between you and them. There is no network-wide line, forwarding or path-graph query, so Tally has no network map: other people's lines are not shown. Token pools are listed only to their owners and immediate neighbours; other users can discover asset/token pairs without a list of owners. Public marketplace data stays public: assets, claim offers, Tally relays, vaults, FX offers and cash quotes (you ask about one account at a time: there is no list of everyone's), and a single invite by id (its link is how it is claimed).

This is a limit of the query service, not of the chain. The `Pair`, `RoutingPolicy` and other rows are ordinary service tables that any service can read, and executed hops still emit `path_draw` activity events naming each pair. Caller-scoped queries stop Tally's own API from handing out the graph. They do not make the ledger private.

### Routing key

Until a key is set, every route action fails with `routing key is not set`. `deploy.sh` sets one when `routingReady` is false and leaves an existing key alone, so a redeploy does not invalidate open quotes. `ROTATE_KEY=1 ./packages/user/Tally/deploy.sh` replaces it, which does. The GraphQL `routingReady` field says whether a key exists.

## Path-forward offers

Forwarding lets others pay through you and can change who owes you and whom you owe. Offering credit, allowing circular settlement or posting a rate or pool does not enable it. Set the currency default in **Settings → Payment forwarding**. Individual terms for forwarding **to** a person, set under **Credit & permissions**, still apply when the default is off.

`RoutingPolicy` is keyed by `(account, counterparty, asset_id)`. Its optional forwarding terms and optional settlement permission are independent. Counterparty `0` is the currency default. A settlement-only row neither enables nor overrides forwarding; removing or expiring a forward leaves settlement preferences intact. The layout replaces the old `ForwardOffer` table at index 1; old rows are not compatible.

Posted by the **poster** (`set_forward`): poster is an intermediate; `next_hop` is the next creditor or global. Fees are Stripe-style: `out = in × (1 − percent) − fixed`. The fee is the only price of sitting in the middle: lines carry no interest. A specific offer can be posted before that hop knows the poster; the hop still needs a line or live claim at `path_pay` time. The named next hop must exist. `allow_unknown` (checked at pay time): if off, the poster must already know the next hop (a line to them in any asset, even at 0); a hop that only unwinds a reverse claim is allowed without that. If on, anyone who lined the poster can become their creditor. Replace the full offer to change `allow_unknown`.

## Claim offers

One table, `side` in the primary key (`1` buy, `2` sell). Spread ppm is signed (`10_000` = 1%). **Buy:** positive haircuts the seller, negative is a premium the buyer pays. **Sell:** positive is the seller’s profit (`+10_000` = 1% over face), negative is a discount. The debtor must know the buyer (a line to them in any asset) when the take creates new exposure. New exposure requires the buyer’s credit line to the debtor and is capped like a path hop (reverse claim + headroom). That line’s depleting budget is spent only on **new_draw**; a take that only unwinds a reverse claim needs no buyer line. The offer itself has a separate face budget, spent on every take and left at 0 so it can be topped up. The line is who and how much new exposure.

- **Buy** (`set_claim`, side `Buy`): poster’s bid. Taker calls `sell_claim`.
- **Sell** (`set_claim`, side `Sell`): poster’s ask. Taker calls `buy_claim`.

## Transferring a claim

Claims are fungible: a claim on a debtor is just part of the debtor’s `Pair` balance with the holder. A transfer moves that balance from the seller to the buyer on the debtor. The proceeds (face after the spread) are an ordinary claim between buyer and seller, so the spread is the only price.

`sell_claim(buyer, debtor, asset, amount, min_proceeds)`: you hold a claim on `debtor` and hit the buyer’s **buy** offer. A positive `min_proceeds` is the floor you sign.

`buy_claim(seller, debtor, asset, amount, max_cost)`: you buy the seller’s claim on `debtor` under their **sell** offer. `max_cost` is the cap you sign; zero is refused. The cost you owe the seller is a draw on the **seller’s credit line to you** (reverse claim + headroom). Their ask alone does not take your IOU. Unwinding a debt they already owe you needs no line.

`sell_claim` pays the seller with a deposit, because the seller is signing and accepts the buyer’s IOU. Either way the face moves to the buyer. Not a path payment.

## Currency (FX)

Anyone posts `st_fx_ofr`: from-asset → to-asset, `side` (`Buy` for the creditor, `Sell` for the debtor), fixed fee in from-asset, rate (human “to per 1 from” in the plugin), `remaining` (from-asset still accepted), expiry. That is an **offer**.

`take_fx(poster, from_asset, to_asset, execution, amount_from, bound)` uses the poster’s live quote. The taker cannot use their own rate.

- `RebookOnly` (plugin `rebookFx`, Medium trust) follows the existing claim and caps the fill at what is owed. It changes the denomination, nets against the reverse claim in the destination asset and never opens a trade.
- `TakeOrder(Buy)` (plugin `takeFx`, High trust) rebooks what the taker owes, then opens both legs for the rest. Each new leg needs line capacity or a reverse claim to unwind. A poster’s `rebook_only` buy rejects an order larger than the existing debt.
- `TakeOrder(Sell)` only rebooks what the poster owes the taker.

The bound is an unsigned destination-asset quantity, applied to this fill before netting against existing balances. `MinReceive(40)` requires a net receipt of at least 40; `MaxDebt(40)` allows at most 40 of net debt and requires a debt slice. Zero never permits net debt. A mixed buy charges the fixed fee on each slice and checks the bound once against their net. For example, a receipt of 60 and debt of 100 meet `MaxDebt(40)` but not `MaxDebt(39)`.

Plugin callers pass a tagged decimal, e.g. `{ tag: "min-receive", val: "1.25" }` or `{ tag: "max-debt", val: "1.25" }`. This replaces the old `convert` call and signed `takeFx` limit. History still labels rebooked amounts `convert` and newly opened trades `take`.

Path pay does **not** rebook. It only uses the middle man’s quote to size the next hop.

A **relay** (`st_relay`) is a constant-product curve between two Tally assets. Both reserves are virtual reserves, not a debt, and one row prices both directions. If the previous hop’s creditor posted a relay for the pair, a path that changes asset there uses the curve. An account cannot post a relay and a creditor-side FX offer for the same pair: the second post is refused until the first is removed. The outgoing IOU still needs forwarding permission and pays any applicable forwarding fee.

**Swapping IOUs.** `quoteSwap(amount, fromAsset, toAsset, maxHops)` prices an exact decimal input for the signed-in user. It compares the best ordinary return path (including FX orders and longer paths) with splits across 2–4 distinct relays for that pair. A split uses one neighbour for both the entire input and the combined return. The pools can belong to that neighbour or their immediate counterparties. Each leg converts once and accounts for its pool fee and any forwarding fees. A split must improve the net return or fill an amount no single path can handle. Payments to others use `quotePayment`; single-route quotes remain available through `quotePath`.

The result gives raw `amountIn`, `amountOut`, `minReturn`, `expiresAt` and `legs` (one sealed route quote per leg). The UI shows the total and, for a split, the number of pools, not the owners. `iouSwap` checks the totals and submits one `path_pay` per leg in **one transaction**. If any draw no longer fits or its price has changed, none settle.

A **token pool** (`st_tok_relay`) pairs a virtual Tally reserve with real tokens funded by the owner. Each owner can post one pool per asset/token pair. Other accounts can trade with it or post their own pools for the same pair. To resize a pool, close it (`rm_tok_relay`) and post it again. Closing credits the entire remaining token reserve to the owner without changing outstanding claims.

**Swap fees.** In **Provide liquidity → Pools**, set a percentage for each IOU or token pool. The form defaults to **0%**. The rate applies in both directions. For example, you can forward payments for free and charge 0.3% on AUD/USD and 2% on TOK/Tally. Both posting actions require `fee_ppm` (`0` for no fee, `3_000` for 0.3%). Editing just the fee (`st_relay_fee` or `st_tok_fee`) keeps both live reserves and leaves forwarding settings alone. GraphQL lists the rate as `feePpm`.

The fee comes out of the input before pricing. On an IOU input the owner keeps the fee as part of the incoming claim. On a token input Tally credits the fee directly to the owner, who can **Claim to wallet** without closing the pool if auto-debit is off. Only the rest enters the reserve. A live currency-wide forwarding fee still increases the IOU cost of a direct token purchase or reduces the IOU payout on a sale. A longer route ending in token delivery pays no extra forward at that final pool.

**Selling tokens for Tally.** The swap page asks `tokenSwapPlan` for up to four pools. It uses a split only if the combined return after fees beats both the best single direct sale and the routed alternatives found. Only neighbouring pools for the same asset/token pair can be combined. Each leg cancels debt to its owner first; any new claim must fit the seller’s available credit line to that owner. A single direct sale remains a signed deposit, with no line required.

`maxPools` defaults to `1` for clients that only execute single-pool plans. For a split, `owner` and `route` are null and `legs` gives each `owner`, `tokens` and `owed` in raw units. The UI shows the number of pools and the combined minimum, not names. The client credits Tally once for the total and signs `tokenSellSplit` with the allocations and one minimum return. Buys and routed sales still use one pool.

## Amounts and units

On chain, quantities are raw integers. The plugin and GraphQL use **human decimals** for the asset’s precision (`"1.45"`). Pool and forwarding percentages and claim spreads are **ppm** (`10_000` = 1%). FX `fx_rate` is `RATE_SCALE` fixed-point (`1_000_000` = 1:1). Pair balances are `i64`, so a single claim balance cannot exceed `i64::MAX` base units.

## Architecture

| Layer | Role |
|-------|------|
| **service** | Tables and actions |
| **r-tally** | GraphQL: caller-scoped lines, obligations, requests and history; public offers, FX and Tally relays; token pools listed to owners and their immediate neighbours; `quotePayment`, `quotePath` and `quoteSwap` return sealed routes |
| **plugin** | WIT `api` for the Supervisor (`setCreditLine`, `pathPay`, `iouSwap`, …) |
| **ui** | React app on the `tally` subdomain |

### Actions (service)

Omit `next_hop` or `debtor` for global offers. Omit `expires_at` for no expiry, `request_id` for an unlinked deposit, and `invoice` for an unlinked payment. Explicit zero values are not substitutes for omitted arguments. Fees use `fee_ppm` (`feePpm` in GraphQL); 10,000 ppm = 1%. Claim spreads are signed.

The plugin uses `setForwardOffer` / `removeForwardOffer` and `setClaimOffer` / `removeClaimOffer`. Claim and FX sides are `buy` or `sell`, cash directions `in` or `out`, and request kinds `invoice` or `please-book`. The new action ABI and required `Line.budget_started` field require a coordinated deployment and fresh or migrated ledger data.

| Action | Purpose |
|--------|---------|
| `st_crd_lne` | Set credit line (limit, deplete) |
| `rm_crd_lne` | Remove a credit line (0-limit is not a remove) |
| `cr_invite` / `rm_invite` | Create / delete a Tally invite. The first accept extends a credit line (limit, deplete) to the claimee and/or books a `deposit` the inviter owes them (limit or deposit must be positive). Nothing is booked until the claim, so revoking an unclaimed invite leaves nothing to undo. The deposit nets like any other |
| `st_bk_ath` / `rm_bk_ath` | Debtor lets a creditor `book` onto them up to `remaining` (optional expiry) |
| `book` | Creditor books onto a debtor under their book-auth; same ledger as `deposit`, auto-nets |
| `set_forward` | Specific / global path-forward offer (fee, expiry, `allow_unknown`) |
| `rm_forward` | Remove path-forward offer |
| `st_netting` | Set or clear a settlement preference (`setNetting` in the plugin; omit account for currency default, `undefined` to inherit) |
| `settle` | Submit a sealed proposal for a circle of three or more people with its currency and exact reduction |
| `set_claim` / `rm_claim` | Post / remove a buy or sell claim offer; omit debtor for global |
| `path_pay` | Multi-hop draw (`min_return`; optional `invoice` ticks an invoice) |
| `pay_checked` | Exact single-route payout with independently checked payee, currencies, optional first hop and optional unwind-only first draw |
| `pay_inv` | Pay invoice: exact remaining, `max_spend` budget |
| `cr_group` / `cr_grp_inv` / `cncl_group` | Start with accounts or a mix of accounts and personal invitations / cancel an empty group as owner |
| `add_member` / `add_grp_inv` | Append a username or pending seat as owner at the current revision |
| `new_grp_inv` / `rm_grp_inv` | Replace or revoke a seat’s native link by index; neither reassigns a claimed seat |
| `add_expense` / `edit_expense` / `rm_expense` | Record shares in member order or edit/remove by zero-based index at the current revision |
| `stl_group` | Issue one invoice by current revision and zero-based outstanding balance index |
| `pay_split` | Execute 2–4 sealed paths atomically with exact totals and an optional invoice ID |
| `st_pay_ath` / `run_pay_ath` / `rm_pay_ath` | Repeating payment: create (`max_spend` per period) / run the oldest due period / delete. The route starts and ends in the series asset; hops between may convert. A payee-run must start at the payee, an account the payer knows, or an account that owes the payer |
| `sell_claim` | Sell a claim into a buyer’s offer |
| `buy_claim` | Buy a claim from a seller’s offer |
| `deposit` | Book a deposit and auto-net (optional `request_id` for please-book) |
| `st_req` / `rm_req` | Create / cancel invoice or please-book |
| `forgive` | Creditor write-off of what a debtor owes them (one-sided) |
| `disown` | Debtor reduces what they owe one account, to zero and no further, with an optional memo (one-sided, irreversible) |
| `st_fx_ofr` / `rm_fx_ofr` | Post / remove a from→to FX offer |
| `take_fx` | Rebook a claim or take a posted order with an explicit receipt floor or debt cap |
| `st_relay` / `rm_relay` | Post / remove a Tally↔Tally relay curve |
| `st_tok_relay` / `rm_tok_relay` | Fund a Tally↔token pool / close it and recover its token reserve |
| `tok_relay_out` / `tok_relay_in` | Draw Tally on the owner for tokens / sell tokens (from the sender's credit to Tally, not the vault) for Tally owed by the owner |
| `tok_split_in` | Sell one token credit across 2–4 direct pools, atomically, with one minimum net Tally return |
| `tok_sell_path` | Sell tokens into one pool and route the proceeds back to the seller |
| `path_cash` | Path-pay that ends by selling the last hop’s Tally for tokens from their relay |
| `st_csh_qte` / `rm_csh_qte` | Post / remove a Tally↔Tokens cash quote (`direction`: `In` or `Out`). `st_csh_qte` takes `fund_tokens` for an out quote |
| `csh_wd` | Withdraw from the cash vault, Tokens sub-account `{owner}/{token_id}` on Tally. Tokens go in only through `st_csh_qte` (`fund_tokens`) and `cash_in`; there is no standalone deposit |
| `cash_out` | Draw Tally on the cashier; tokens from their vault |
| `cash_in` | Take tokens from the sender’s credit to Tally (`tokens.credit` first); book Tally onto the cashier; tokens go into the cashier’s vault |
| `get_exposure` | What a debtor owes a creditor in an asset |
| `add_asset` | Register an asset (anyone) |

## UI

**Main navigation**

- **Accounts** (`/accounts`) — choose a currency to see **Owed to you** and **You owe**. Neither total includes credit limits. Use **Send**, **Request** or **Record**.
  - **People**: **Balances** shows open balances, **All people** includes contacts, and **Credit** shows credit lines and expense permissions.
  - **Add**: **Record an expense**, **Offer credit** or **Invite someone**. To register a currency, use **New asset** (+) in the currency picker.
- **Requests** (`/requests`) — **Incoming**, **Outgoing** and **Repeating payments**. Use **Pay** or **Collect** for a due payment.
- **Swap** (`/swap`) — exchange two IOUs, or an IOU and tokens.
- **Activity** (`/history`) — filter your account-wide history.

**Person** (`/accounts/:account`) — open a name under **People** for your history together and **Send**, **Request** or **Record** in the selected currency. When you owe them, **I already paid** is a shortcut to request confirmation of an outside payment.

- **Credit & permissions** — set individual circular settlement and forwarding terms. **Offer credit** limits how much they can owe you. Expense permission lets them record expenses you owe them up to a separate limit without asking each time.
- **Advanced** — one menu for conversions, claim trades, scheduling repeating payments, **Write off** (they owe you) and **Disown debt** (you owe them, irreversible).

**Other tools**

- **Provide liquidity** (`/trade`) — **Post a pool** or **Post a fixed offer** (IOU rates, debt conversions, token trades or bids for claims). Fill cash quotes from the poster’s account page.
- **Trading vault** (`/tokens`, from **Provide liquidity**) — tokens for fixed offers, separate from your wallet and pool reserves. Add tokens when posting an offer that pays them out. Tokens paid into your offers also land here. **Withdraw all** works per token and does not cancel offers.
- **Settings** (`/settings`) — set the preferred currency for Accounts and new requests on this device, review **Credit and expenses**, and manage circular settlement and payment forwarding by currency.

`/` opens Accounts. `/payees` redirects to `/accounts?view=all`.

## Build

```bash
# UI
cd packages/user/Tally/ui && yarn && yarn build

# Package (from Tally root)
cargo-psibase package
```

Install with `cargo-psibase install` against a local psinode. Open `https://tally.<root>/`. GraphiQL: `/graphiql`.

## Pinkduck ledger layout

**Do not use the default package or `deploy.sh` for `pinkduck.lol`.** Its original `PairTable` had an optional `budget_started`. Psibase retains table schemas across upgrades. Pinkduck therefore uses the permanent mapping in `pinkduck.py` and the inactive definitions in `pinkduck-archive.rs`. New ledger tables use slots 17–27, groups use 15–16 and 28–32. Never reuse the archived slots or move these allocations. The asset registry, ID counters, token-backed pools and vault index remain in slots 4, 0, 12 and 14 respectively. Historical events remain on chain; they do not represent current balances.

After building `ui/dist`, run `python3 pinkduck.py` from the Tally directory with the Psibase build tools and SDK available. It builds in isolation, runs the group tests and packages the release; it does **not** deploy. Use the `Tally.psi` in `packages/user/target/pinkduck/packages/user/target/wasm32-wasip1/release/packages/` and its adjacent release schemas for **both** services. Submit through the chain's producer approval process, verify the schemas and `routingReady`, then upload the matching `data/tally` plugin and UI. Rebuilding this layout does not reset the ledger a second time.

## Test

```bash
cargo-psibase test   # from packages/user/Tally/service
node --test group*.test.mjs   # from packages/user/Tally/ui, Node 24+
```

`psitest` boots `TestDefault` with the SDK’s `Tokens` package before installing Tally. Use an SDK with the read-only `Tokens.getSharedBal` in this checkout. Older builds can return `database cannot be written in subjective context` when the UI queries pending token fees.
