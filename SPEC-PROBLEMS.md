# trade (Rust build): where the standard cannot be built as written, or does not decide

Written by the Rust builder while working. Each item: the problem, the smallest
correction proposed, and what the Rust build does meanwhile. Items marked INTEROP must be
the same in both builds or the one driver / the one client plugin cannot serve both.

Base of the Rust build: `c6b235727` (the standard's section 6 names `47addc6847`; the
builder's order named `c6b235727` or later).

## A. Cannot be built as written

A1. RESOLVED by Amendment 3, T1-T9 (the Rust build's calls are exactly T2-T4; it remembers accepted tokens). **"The sender has first credited `amount` to the service in the token service;
this action debits it"** (3.1). The token service on head has no credit/debit: it has one
`transfer` between addresses `{trustee, beneficiary, kind, tag}`.
- Correction: deposit = the sender first transfers `amount` from its own balance to the
  address `{trustee: sender, beneficiary: trade, kind: 16, tag: ""}` (the form Escrow's
  funding uses); `deposit(token, amount)` then has `trade` transfer exactly `amount` from
  that address to `trade`'s own balance `{trade, trade, 0}`. A shortfall there is the token
  service's refusal (its text), not one of the standard's.
- withdraw = `trade` transfers `amount` from `{trade, trade, 0}` to the sender's own
  balance `{sender, sender, 0}` with flags 0 (it lands if the sender accepts the token,
  otherwise it waits under `{trade, sender, 1, tag}` as every first payment does).
- `trade` calls the token service's `accept(token)` itself the first time a token is
  deposited (it must have accepted a token to hold it).
- Memo of both transfers: empty. Data: empty.

A2. RESOLVED by Amendment 3, E1, E2, E4 (the numbers are these; `shares`, `acc`, `acc0` of a level or an order are now `u128` in the records below, not strings). **UI events have no wire form on the platform.**
`emitEvent(kind 0, packed)` takes an event NUMBER (a bit, 0..55) and opaque DATA "whatever
the service and its readers agree on"; names and fields exist only for history events
(the service macro's `#[event(history)]`). W3 gives names and field order, W4 says shares /
acc / acc0 are decimal strings in packed data; neither gives the event numbers nor the
field widths of the packed record, and one page must decode both builds.
- What the Rust build emits: data = the PSSZ packing of these records (field order of W3):
  - number 2 `MarketCreated { market u32, base u32, quote u32 }`
  - number 3 `PoolChanged { market u32, poolBase u64, poolQuote u64, shares u64, feeBase u64, feeQuote u64 }`
  - number 4 `LevelChanged { market u32, side u8, m u16, x i8, generation u32, remaining u64, shares string, acc string, open bool }`
  - number 5 `BalanceChanged { account u64 (account number), token u32, amount u64 }`
  - number 6 `OrderChanged { account u64, order u64, market u32, side u8, m u16, x i8, generation u32, shares string, acc0 string, taken u64, open bool }`
  - number 7 `PoolShareChanged { account u64, market u32, shares u64 }`
  - numbers 0 and 1 are the two history events `traded`, `activity` (the macro numbers
    history events in declaration order; the node's limit of 56 types is across kinds).
  - audience: Public for the first three; the one account for the three personal.
- Cost of the strings (against the app guide's "typed fields, not text"): two
  integer-to-decimal conversions on the chain thread per level and per order event.
  `u128` in the record would be smaller and faster; the Rust build follows W4 until told.

A3. RESOLVED by Amendment 3, E3. **A history event that is also streamed needs an audience argument.** Rule 12
makes `trades` and `history` results that later events must keep current, so `traded` must
be streamed to everybody and `activity` to its account. On head a history event is streamed
only when its FIRST argument is `psibase::Audience { readers: Vec<AccountNumber>,
everyone: bool }`, which is then stored with the event as a column.
- Correction: `traded(audience, market, side, base, quote, fee, poolBase, legs)` with
  `audience = everyone`; `activity(audience, account, market, kind, token, amount,
  base, quote, fee, order)` with `audience = [account]`. The fields the standard lists follow unchanged.
  Names as W3 (`poolBase`). Types: `market u32`, `side u8`, `base quote fee poolBase amount u64`, `legs u32`, `kind u8`, `token u32`, `order u64`, `account` AccountNumber.

A4. **`public { }` and `me(user) { }`** are buildable on psio's GraphQL engine (a root
field returning an object type whose methods are fields). `me(user)` is an ERROR of the
field `me` (null data) with the text `permission denied` unless the request's user is
`user`. "Every result knows its block": both roots have a field `block: u32` (the head
block the answer was read at). The roots' type names are `Public` and `Me`.

A5. OPEN, INTEROP (found by running; the C++ build must get the same answer). **The history
event `activity` cannot have an argument named `order`.** The platform's events service
(`packages/user/Events/src/REvents.cpp`, `getColumns`) declares the SQL table of a stored
event with the argument names UNQUOTED (`CREATE TABLE e(audience,account,...,fee,order,...)`),
and `order` is a reserved word of SQL: the declaration fails, the failure is ignored, and
every query of the stored event answers `no such table: history.trade.activity`. (`traded`
has no such name and reads fine.)
- Nearest form, in the Rust build: the history event is declared
  `activity(audience, account, market, kind, token, amount, base, quote, fee, orderId)`.
  ONLY the argument's name in the service's schema (and the SQL column) changes: the packed
  data is positional and unchanged (E2), the UI event `orderChanged` keeps `order` (no SQL
  there), and the query's History entry still has the field `order` (W2).
- The other correction would be in the platform (quote the column names in `getColumns`),
  which is not this package's to change.

## B. Still open after Amendment 3 (the Rust build's choice; INTEROP where marked)

(Amendments 1, 2 and 3 are read and built to.
What it leaves open:)

(B1..B3 of an earlier state of this file were settled by Amendment 2: W1, W3, and A2 above.)

B4. A8/B9. Bid levels that cannot buy one atom, met from the top by a sell, are closed
without being legs: no bound is given, so one `take` can do unbounded work. The Rust build
follows the text. Correction: count each pass-over as a leg.

B5. A4: "`s` and `S` below 2^127". With the 65536 rule, `S <= 65536 * R < 2^80` always
holds after any join, so the bound is never met; the Rust build refuses `overflow` at
2^127 all the same.

B6. `history(user, market)`: A11 puts deposits and withdrawals under market 0, so a page
of one market's history does not show them; the Rust build answers exactly the events
whose `market` column equals the argument.

B7. `orderChanged` after `take` rests an order: sent (the account's action created its
order). `orderChanged` on `claim` that pays and keeps the order: sent with the new `taken`.

## TOOLS

(nothing missing so far)
