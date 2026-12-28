# Billing as prepaid credit: what needs your answer

gofractally/psibase#2408. Each item: the question, what is built, why, and the other
choice. What the issue already settles is not repeated. Tests named are in
`service/src/tests/credit.rs` unless another file is given.

## Changed since by gofractally/psibase#2445

The items below stand as written except where this says otherwise (the
interface as built is `INTERFACE.md`):

- **Item 2 (the floor) is gone.** A payer's escrow is read at the start of its
  transaction when its fuel affords less CPU than a block holds, as the design
  book's "Fuel" says; there is no setting. `set_billing_params` has two
  arguments (`history_price`, `quiet_discount_ppm`).
- **Item 3: the escrow is no longer taken at the bandwidth and CPU charges.**
  It is read at the start (above), at settlement when the fuel does not cover
  the transaction, on `refresh_res` and when a reserve is closed, and at no
  other time. The charge for the transaction's size is still refused before
  the actions run when the start already took the escrow and the fuel does not
  cover it (no read).
- **Items 5 to 8: an account's fuel is in its account row**, the row that holds
  its disk (`DiskAccountRow`: 206 billed bytes, the system's own), with its
  choice of billing events. A transaction reads that row once and writes it
  once. Only a named reserve has a row of fuel of its own.
- **Item 11: the record says what the transaction did to the payer's disk** as
  well (201 bytes; `INTERFACE.md`, Events). No event is emitted for a disk
  movement.
- **Item 16: `get_resources` answers two figures**, the fuel and what waits in
  the escrow; `Genesis.welcome` adds them.

## What a payer can owe

1. **Can a credit go below zero?** Built: never. A transaction that its payer's credit and
   escrow together cannot pay is refused whole, as before (`a_transaction_nothing_can_pay_for_is_refused`).
   Why: disk has no bound per transaction, so "one transaction's overrun" has none either;
   an account could write a megabyte on a credit of one transfer and walk away. The other
   choice (the issue's): the floor is the most a transaction may cost, a transaction always
   settles, and the credit is carried slightly negative. That needs a cap on what one
   transaction may write.
2. **What is the floor, and is it a setting?** Built: a network setting
   (`set_billing_params`), set at `init_billing` to what a large transaction costs at the
   prices of then (ten simple actions: the constant the buffer sizes already use). It is
   the credit under which the escrow is LOOKED AT before a transaction runs, not a minimum
   to transact: an account with less than the floor and an empty escrow still transacts
   while its credit covers the cost. Other choices: the floor computed from the prices of
   now (two more reads of pricing rows per transaction); the floor as the least credit an
   account may transact with (strands what is under it, since fuel is not refundable).
3. **When else is the escrow taken?** Built: also when a charge is not covered by the
   credit, before anything is refused: at the bandwidth charge, at the CPU charge, and
   inside settlement for disk (`the_escrow_is_taken_exactly_when_the_credit_runs_out`).
   So a purchase made inside a transaction pays for the rest of it, and nothing is refused
   while funds wait. Other choice: only before the run; a transaction that outruns its
   credit fails though its payer has fuel waiting.
4. **The CPU limit follows the credit alone.** It is set before the work from the credit
   (after the look under the floor). A transaction that needs more CPU time than its
   credit affords, while more waits in the escrow, has to start with `refresh_res` (the
   plugins' refill already adds it). Other choice: look at the escrow before every run
   whose credit affords less than a full block of CPU: the read per transaction comes back
   for most accounts.

## Who pays for the row

5. **A credit row is written on the system account**, with a budget of exactly its size
   (`Transact::systemWrite`; since the two calls of the billing interface that action is
   gone and the service measures the write itself and takes it off the action's figure,
   `service/src/tx_cache/started.rs`), and only where an escrow somebody paid for is being taken;
   a named reserve's credit row and its escrow row are freed on the system account too.
   Measured: 46 bytes for an account's main row, 110 for a reserve's (printed by
   `many_transactions_enter_the_token_service_once` and
   `a_named_reserve_leaves_no_row_when_it_is_used_up`, tests/chain.rs). Why: taking an
   escrow then never changes what a transaction costs its payer, settlement writes
   nothing a user could be billed for (so nothing can arrive after the accounts are
   closed), and the invite's estimate of what creating an account costs stays right. The
   unpaid bytes cannot be farmed: a row is made only by taking an escrow, whose own row
   (80 bytes of key and value, billed 117) its funder paid for, and a row made on the system account is never refunded
   to a user. Other choice: the payer pays for its credit row like any write; the first
   transaction of every account and of every credential then costs one row more, and
   `Invite`'s constant for `createAccount` has to grow.
6. **The row `set_billing_events` makes for an account that has none is the account's own
   write**, billed like any other (it is not made by taking an escrow).

## Named reserves

7. **A reserve's credit is a row of its own, keyed by the reserve's tag**; its escrow is
   taken whole by the first transaction billed to it; the row goes when the credit reaches
   exactly zero at settlement. `del_res_sub` moves what is left, credit and escrow, into
   the account's main CREDIT (it used to move the escrow into the main escrow). A
   credential that is used once and has a remainder keeps a credit row until it is
   closed, where it kept an escrow row.

## The events

8. **One setting per account, three values** (`set_billing_events`): 0, a UI event for
   every transaction and nothing kept (the default); 1, a history event as well; 2, no
   event at all. Kept in the account's main credit row, so no row is read for it.
9. **The price of the history record is a setting, 0 until set** (`history_price` of
   `set_billing_params`; the issue leaves the price open). It is charged with the
   transaction, is part of the cost the record reports, and goes to the fee receiver.
   How long a node keeps the record is not built: it is the node's retention of history
   events.
10. **The discount for an account that is sent no event is a setting, none until set**
    (`quiet_discount_ppm`). It comes off the bandwidth and CPU charges only: a disk charge
    is the relay's collateral and has to be whole. Other choice: off everything.
11. **What the event says.** For each payer of a transaction: the account, whether it was a
    named reserve, bytes, CPU time and net disk bytes, what each of the three cost, the
    total, and the credit that remains: 73 bytes, the same in the UI event and the history
    event. A transaction billed partly to a reserve emits two. The issue asks for "the cost
    and the credit that remains"; the three costs are there so that a client can say what
    was paid for (the Explorer's page shows exactly that).
12. **The old `consumed` history events are gone** (three per transaction for every
    account, and the system account's): nothing is kept per transaction unless the account
    asked. The query `consumedHistory` is replaced by `billedHistory`. Nothing is emitted
    while billing is off. The Explorer's "What you've been paying for" reads the kept
    record and says so when there is none.

## What was not changed, and what it would take

13. **`Transact` is untouched** (consensus code outside this service). So: (a) it still
    calls `prestartTx`, which now does nothing (the credit is read when the billable
    account is named, from where on writes are accounted to the transaction); (b) it still
    saves the merkle root after `finishTx` as a system write with a 4,096-byte budget, so a
    merkle event still costs its sender no disk. The issue's order (merkle root saved
    before the billing row is written, its growth taken from the credit) needs `Transact`
    to call `saveEventMerkleRoot` before `finishTx` and to drop the budget; nothing in
    this service has to change for it.
14. **The fee receiver's row is still written every transaction** (`FeesOwed`), as are the
    pricing rows. The issue's "the billing service's own row written once" holds for the
    payer's side: one write of its credit row. Folding what is owed to the fee receiver
    into fewer writes is a change of the fee accounting, not made here.
15. **The privileged read of the escrow's row remains**, but only for a payer whose credit
    is under the floor or does not cover a charge; the read before every run is gone
    (tokens DECISIONS-FOR-REVIEW item 3).

## Others that read fuel

16. **`Genesis.welcome` asks the billing service for the sponsor's fuel** (`get_resources`:
    credit and escrow) where it read the escrow. Reading the escrow alone, it would have
    topped the sponsor up at every sign-up once the escrow had been taken.
17. **The wallet reads the credit through the billing service's plugin** (`billing.fuel`,
    callable by the wallet, the home page, the explorer and config). It is read when a
    page opens, when the window is looked at again, and when the live wallet moves; it is
    NOT live, because the billing service's UI events reach only subscribers of the
    billing service. The escrow part is live as before.
18. **In the wallet's activity, the transfer out of a fuel escrow now reads "vserver took
    your fuel into your credit with it"** (it read "Paid from your fuel"): it is the only
    movement left, and it spends nothing.

## The client's statement

19. **The statement is kept by the billing service's client plugin** (`client-plugin`,
    table `Charge`, kept by the host for the device), from the UI events of its own
    subscription as the user: every billing event of the account while a client is
    listening, not only those of transactions that client sent. It is not pruned.
20. **A legacy plugin (the browser's `virtual-server:plugin`) cannot keep one**: see
    "What the plugin part needs" in `client-plugin/README.md`.

## Measured (not a question)

One plain transfer between two funded accounts on a chain that bills, in the Rust tester
(`tests/trace_size.rs`, which prints it), before (624cfc226) and after:

| | before | after |
|---|---|---|
| billing's calls into the token service | 1 (the settlement transfer) | 0 |
| rows written, as the node notifies them (`kvNotify`) | 12 | 11 |
| the token service opening its tables (`db::open`) | 4 | 2 |
| entries in the transaction's trace | 49 | 45 |
| the trace, packed | 5,164 bytes | 4,720 bytes |

Counted from the code, not measured (the tester does not count reads): billing's own reads
for that transfer were one privileged get of the payer's escrow row before the run, and the
settlement transfer's three gets and two puts in the token service; they are now one get
and one put of the payer's credit row. The transaction that takes an escrow (the first of
an account, and then one in very many) makes the transfer once: 1 call, and the credit row
written twice.
