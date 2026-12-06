# Exchange on tokens2: decisions for the owner to look at

Each: the question, what was chosen, why, the other choice. The design is
`DESIGN-TOKENS2.md`; the tests that hold each choice are named in brackets
(`service/src/token_safety_tests.rs` unless said). Settled by the owner and so not here
any more: the exchange holds any token that is not cancelled, proxied ones too; margin is
not restricted to firm tokens; a user's acceptance is not the service's to check, and the
exchange's views ask for it on the client; what the user lets the exchange read stays on
the device.

1. **PROPOSED, not yet seen by the owner: the recourse rule.** What everybody in a market
   gets when a token's issuer takes from, freezes or cancels what the exchange holds, or
   its service refuses a payment. The exchange assumes the issuer's good faith and
   guarantees one thing: what happens to one token of a market never takes or locks the
   other. `DESIGN-TOKENS2.md` 5 has it whole; in short:
   - **Taken** (a book's row holds less than the book owes in that token): nothing new
     enters the market (orders, trades, loans, lending, liquidity, liquidations are
     refused); every claim in that token is paid the same part of itself (what the row
     holds over what is still to be paid; the part does not depend on the order of the
     claims), the rest is written down for its owner as a claim against the issuer and is
     paid in full if the issuer pays the row back; every claim in the other token is paid
     whole.
   - **Frozen** (the book's row, or a user's trading balance): nothing is written down;
     payouts in that token are kept and collected when it is unfrozen; the market takes
     nothing new while its book row is frozen; the other token's payouts proceed.
   - **Cancelled**: as taken with nothing left, once anybody has the market note it
     (`assess`).
   - **A proxied token**: its payout is never made in an action that moves anything else;
     it is kept and paid by `collect`, a transaction of its own that the client sends
     right after, so a refusal by the issuer's service fails that payment alone.
   - **Margin, differing from the coordinator's first proposal.** Proposed there:
     positions whose collateral or debt is in the taken token are CLOSED at the last price
     before the shortfall. Built instead: they are FROZEN at it and the borrower may still
     repay: nothing is liquidated while the market is impaired (so nobody is sold out at
     a price the taking made), and a repayment is the one commitment still taken (the
     debt in full to the vault, the collateral back as its token is: whole, or its part
     with the rest written down). Why: closing a position converts collateral into the
     debt token through the relay, which is itself short; no price for that conversion is
     anybody's but the last one, and applying it moves the taken token's loss onto
     whoever is handed that token in settlement. Freezing moves nothing. The other
     choice: a forced close at the last relay price, in one action anybody may send.
   - **What it does not do:** it does not make a lender whole who lent the other token
     against collateral in the taken one and is not repaid: that lender chose the
     collateral. It does not pay a written-down claim in part when the issuer pays back
     only part (the part stays in the row until it is whole).
   - **Cost:** nothing on a healthy market beyond the one `getEscrow` and one `transfer`
     per token that an action cost before; one `getEscrow` more for an action that commits
     nothing and pays a token that is not firm. A cancellation is not seen by an action;
     `assess` notes it.
   [`taken_in_part_...`, `taken_whole_...`, `a_frozen_book_row_...`,
   `a_frozen_trading_balance_...`, `a_cancelled_token_...`,
   `a_proxied_tokens_refusal_...`, `margin_on_a_token_its_issuer_can_take_through_a_taking`;
   the arithmetic in `core/src/claims.rs`]

2. **How a deposit is made.** Chosen: the exchange's STANDING OFFER for kind 16 (the
   trustee and the beneficiary withdraw, kept when empty, NO third-party bit); a deposit
   is the user's one transfer into `{exchange, user, 16}`, a withdrawal the user's one
   transfer back. Why: a trading balance is one long-lived row per user and token, not a
   row per deal; one transfer instead of two and an action; it is the transfer the
   wallet's own surfaces already build for a custodian; and a withdrawal must be the
   user's own transfer in any case. The other choice: the Escrow demo's pattern (set
   aside at `{user, exchange, 16}`, an action of the exchange pulls it): the exchange
   would be told of every deposit; it costs a second transfer, an action, and a decision
   in the wallet per deposit or a standing permission.
   [`a_deposit_and_a_withdrawal_end_to_end`]

3. **`offer(token)` stays open to anybody** and makes the exchange accept the token's
   terms. It cannot cost the exchange anything: three rows written once in the caller's
   transaction, an empty balance that gives an issuer nothing to act on, no recurring
   cost, nothing read later for a token nobody trades (`DESIGN-TOKENS2.md` 7). NOT
   VERIFIED: who the chain bills for those rows' storage (billing is being changed on
   another branch). The other choice: only `create` takes a token up.
   [`offer_opens_a_token_to_deposits_once_and_writes_nothing_else` in `tests.rs`]

4. **Where the wallet does not answer, the views hold nothing back.** The acceptance gate
   reads through the user's grant; with no grant the ticket says what the exchange cannot
   see and goes on (the owner's "everything still works without it"). Chosen also for a
   wallet that does not know the questions at all (until the other branch lands): nothing
   asked, nothing held back. The other choice: hold every ticket back until the wallet
   says "accepted".

5. **Still open from v5's first review, untouched here** (each pinned by a test in
   `review1_tests.rs`): item 2 (per-market caps on price levels, stop prices and loan
   prices are shared and cheap to fill), item 3 (a lending vault's first depositor), item
   6 (a taker remainder below one lot), item 8 (no cost limit on aliased GraphQL fields).
   Deposits and withdrawals are still not in the exchange's history.
