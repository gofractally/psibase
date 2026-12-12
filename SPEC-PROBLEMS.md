# Problems in `trade-spec-stage1.md`, found while building the shared page and client plugin

Written by the builder of `packages/user/Trade/client-plugin` and `packages/user/Trade/ui`
(branch `claude/trade-ui`). Each entry: what the text says, why two builders can differ or why
it cannot work, and THE READING THE SHARED PLUGIN IS BUILT TO. Newest entries at the end.
A service that differs from a "built to" line will not work with the shared page.

STATE after Amendment 3 (03:10). RESOLVED: P1 (E1 to E3), P2 (A4, E4), P3 (W4), P4 names (W2),
P5 (W1), P6 (T1 to T4). OPEN: P7, P9, P11, P12, P13. Notes only: P8, P10.

## P1. (RESOLVED by Amendment 3, E1 to E4) The events' bytes

The plugin decodes exactly E1's numbers and E2's records, with E3's `Audience` as the first
member of `traded` and `activity`. The records are in
`packages/user/Trade/client-plugin/src/wire.rs` (Rust structs with `PsszPack`, `PsszUnpack`); a
builder may copy them. One thing E3 leaves to the platform and the plugin ASSUMES: the streamed
body of a history event is the same PSSZ record the service emitted, `Audience` first (`readers`
a list of account numbers, then `everyone`), not the stored row without that column. If the node
strips the audience from what it streams, `traded` and `activity` will not decode and the trades
tape and the history's live rows stay empty (the queries still fill them): say so and the
plugin drops the member.

## P2. (RESOLVED by Amendment 1, A4) The types of `S`, `s`

`s` and `S` are below `2^127`. The plugin computes `floor(s * R / S)` and
`floor(s * (acc - acc0) / 2^64)` in 256-bit integers.

## P3. How query results write 64-bit integers is not stated

Section 4 says only "acc as a decimal string". A GraphQL `Int` is 32 bits; this platform's query
services differ (some write a `u64` as a JSON number, some as a string). Above `2^53` a JSON
number is not exact in a browser.

BUILT TO: the plugin accepts either a JSON number or a decimal string for every integer field
(`X`, `Y`, `T`, `R`, `S`, `s`, `taken`, `remaining`, `claimable`, `amount`, `shares`, `base`,
`quote`, `fee`, `id`) and `acc`, `acc0` as decimal strings. Both builders should write every
`u64` as a decimal string so answers compare byte for byte.

## P4. (names SETTLED by Amendment 2, W2) The query texts the shared plugin sends

These are the ONLY texts the plugin sends (numbers and names vary). No alias, no variable, no
fragment. Still not said by the text, so BUILT TO: a list is the GraphQL connection
(`edges { node }`, `pageInfo { hasNextPage endCursor }`); `after` is a string, the `endCursor`
of the page before; `first` is a number; `side` and `market` and `id` are numbers; `user` is the
account's name in quotes; `market(id)` of a market that does not exist answers `null`.

```graphql
query { public { markets(first: 50) { edges { node { id base quote poolBase poolQuote shares feeBase feeQuote } } pageInfo { hasNextPage endCursor } } } }
query { public { market(id: 1) { id base quote poolBase poolQuote shares feeBase feeQuote } levels(market: 1, side: 0, first: 50) { edges { node { m x generation remaining shares acc } } pageInfo { hasNextPage endCursor } } trades(market: 1, first: 30) { edges { node { market side base quote fee poolBase legs } } pageInfo { hasNextPage endCursor } } } }
query { public { levels(market: 1, side: 1, first: 50) { edges { node { m x generation remaining shares acc } } pageInfo { hasNextPage endCursor } } } }
query { public { levels(market: 1, side: 0, first: 50, after: "CURSOR") { edges { node { m x generation remaining shares acc } } pageInfo { hasNextPage endCursor } } } }
query { me(user: "alice") { balances(first: 100) { edges { node { token amount } } pageInfo { hasNextPage endCursor } } poolShares(first: 100) { edges { node { market shares } } pageInfo { hasNextPage endCursor } } } }
query { me(user: "alice") { orders(market: 1, first: 100) { edges { node { id market side m x generation shares acc0 taken remaining claimable } } pageInfo { hasNextPage endCursor } } } }
query { me(user: "alice") { orders(market: 1, first: 100, after: "CURSOR") { edges { node { id market side m x generation shares acc0 taken remaining claimable } } pageInfo { hasNextPage endCursor } } } }
query { me(user: "alice") { history(market: 1, first: 20) { edges { node { market kind token amount base quote fee order } } pageInfo { hasNextPage endCursor } } } }
query { me(user: "alice") { history(market: 1, first: 20, after: "CURSOR") { edges { node { market kind token amount base quote fee order } } pageInfo { hasNextPage endCursor } } } }
```

- The history entry has no `account` field asked (it is the user's own).
- Every integer in an answer is read as a number or a decimal string (W4).
- The block of an answer is the node's reply header (`Psibase-Block`), which the host gives the
  plugin with the answer; no field is asked for it.
- The first text is also the plugin's SUBSCRIPTION (sent over the event socket, answered, then
  followed by events).

## P5. (SETTLED by Amendment 2, W1) The actions' arguments

The plugin packs each action's arguments as the PSSZ record W1 names: `take`'s `limit` as an
optional `Price { m: u16, x: i8 }`.

## P6. (RESOLVED by Amendment 3, T1 to T4) Deposits and withdrawals in the token ledger

BUILT TO: a deposit is one transaction of two plugins. The trade plugin opens it and asks the
wallet's plugin `request_payment(tx, token, amount, from: the user's own balance,
to: {trustee: user, beneficiary: trade, kind 16, tag ""}, memo "", no standing permission)`;
the wallet's plugin adds its own `transfer` once the user allowed it; then the trade plugin adds
`trade.deposit(token, amount)` and submits. A withdrawal is `trade.withdraw` alone.

## P7. `orders` does not say whether an order's generation is closed, and A6 needs it

A6: a claim that pays nothing and removes nothing is refused; one on a CLOSED generation with
nothing left succeeds (it removes the order). The page must not offer Claim where it would be
refused. An order's answer has `generation` but not whether that generation is closed, and
`levels` lists only open generations with `R > 0`, of the pages read. So for an order with
`claimable = 0` the page cannot tell "open, nothing earned yet" from "closed, press Claim to
clear it" until a `levelChanged` for that generation arrives (and none ever does for a closed
one, A10).

BUILT TO: Claim is offered when `claimable > 0`, or when the plugin KNOWS the generation is
closed (a `levelChanged` said `open = false` for it in this session, or the book holds the
same level under a higher generation). Cancel is always offered and always clears the order.
PROPOSED: `orders` returns `open: Boolean` (its generation is open). The plugin asks for it once
both services have it (W2's Order has no such field).

## P8. No ticket for `create`

The order to the page builder lists take, place, cancel, claim, deposit, withdraw, join, leave.
`create` is an action of the text too. BUILT TO: the plugin has `create`; the page shows a small
"New market" ticket only when the list of markets is empty or on the "Pool" tab under "More".

## P9. Events are not keyed by market on the socket, and the book's later pages

A subscription selects a service and event types, not a market (app guide). Every page receives
every market's `levelChanged`. The plugin drops those of other markets after reading 5 bytes.
With many busy markets that is traffic the page pays for; the platform has no remedy today.
The plugin holds the first 50 levels of each side (more on request, by `after`); a
`levelChanged` for a level worse than the last one held, while the side has more pages, is
dropped (it is on a page not read).

## P10. A2's pinned sentence and "the page should not offer" need the pool's price on the page

Not a fault, a note for both builders: the page estimates a take and whether an order would
cross from `poolBase`, `poolQuote` and the held levels only. It says "about" for every such
figure and takes the service's refusal as the answer. Nothing in the text has to change.

## P11. W5: the page cannot be told a query service's account, and does not need one

The platform gives a client plugin no way to name an account to query: `host.query` posts to
the plugin's OWN app's host (`https://trade.<root>/graphql`, or its pql door), and the node
routes that to whichever account `trade` registered as its HTTP server. So there is no constant
in the plugin or page to set. What each build MUST do instead, or the page gets no answers:

- the package registers the query service as the server of the account `trade`
  (`HttpServer::registerServer`, as the app guide's pattern has it), under whatever account
  name the build chose for it;
- that server answers `POST /graphql` (GraphQL text) on `trade`'s host; if it publishes a pql
  schema the host uses it by itself;
- it serves the page's files and `/client/client-plugin.wasm` from `trade`'s site
  (`packages/user/Trade/UI-WIRING.md`).

## P12. The wallet figures the page is asked to show need the user's grant in the wallet

Amendment 3 asks the page to show the account's token-service balance beside its balance in
trade, and a withdrawal that waits at `{trade, a, 1, tag}`. Both are read through the wallet's
plugin (`balance_of_user`, `sources_of_user`), which answers another app only after the user
allowed that app to read their wallet, in the wallet's own view (`request_read`; until then the
answer is `not-granted`). BUILT TO: the Funds tab shows "Wallet: —" with a button "Show my
wallet balance" that asks for the grant (a visit to the wallet's approval page); after it the
balance and any waiting withdrawal are shown, and "Collect" asks the wallet's plugin for the
transfer from `{trade, user, 1, tag}` to the user's balance (`request_payment`, the wallet's own
action, one transaction with no action of trade's). Not confirmed against a node: whether
`sources_of_user` lists a type-1 waiting row held by `trade`, and whether the host submits a
shared transaction that holds only the wallet's action. If either fails the page says the
withdrawal waits and links to the wallet, where the user collects it.

## P13. A u128 in a GraphQL answer written as a JSON NUMBER cannot be read exactly

E4: "in GraphQL JSON they are written as your SDK writes a u128; the page accepts a number or a
string". A JSON number above 2^64 is not exact in the plugin's JSON reader (nor in any
browser's). The plugin reads `shares`, `acc`, `acc0` exactly when they are STRINGS of digits,
and as a number only up to 2^64 - 1. Both builds should write a u128 as a string in JSON (pql
answers carry the integer and are not affected). An order's `remaining` and `claimable` in the
answer are u64 and are used as given, so a wrong `shares` from a number would only show after
the level's next `levelChanged`.
