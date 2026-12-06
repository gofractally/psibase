# Exchange on tokens2: decisions for the owner to look at

Each: the question, what was chosen, why, the other choice. The design is
`DESIGN-TOKENS2.md`; the tests that hold each choice are named in brackets
(`service/src/token_safety_tests.rs` unless said).

1. **How a deposit is made.** Chosen: the exchange's STANDING OFFER for kind 16 (the
   trustee and the beneficiary withdraw, kept when empty, NO third-party bit); a deposit
   is the user's one transfer into `{exchange, user, 16}`, a withdrawal the user's one
   transfer back. Why: a trading balance is one long-lived row per user and token, not a
   row per deal; one transfer instead of two and an action; it is the transfer the
   wallet's own surfaces already build for a custodian (`deposit_into`, `withdraw_from`,
   the `/deposit` and `/withdraw` pages), so nothing of the wallet's changes and the user
   is asked there; and a withdrawal must be the user's own transfer in any case, so a pull
   on the way in would not make the exchange a party to both directions. The other
   choice: the Escrow demo's pattern (the user sets aside at `{user, exchange, 16}`, an
   action `deposit` of the exchange pulls it): the exchange would be told of every
   deposit (history rows and a live balance without a read, a check at each deposit) and
   would need no offer; it costs a second transfer, an action, and in the client-plugin
   world a `request_payment` decision in the wallet per deposit or a standing permission.
   [`a_deposit_and_a_withdrawal_end_to_end`]

2. **Tokens the exchange does not hold at all.** Chosen: a cancelled token, and a token
   that routes or MAY COME TO route its transfers, its set-up or its reads to its issuer's
   service; `offer` and `create` refuse them. A token that keeps only the issuer's say
   over who holds it (ACCEPT) is held. Why: finding 2 of the design: a refusal inside a
   proxied transfer cannot be seen beforehand nor caught, so one token could lock the
   other in every exit. The other choice: hold them as spot-only tokens and accept that
   their issuer's service can lock the other token of their markets. This goes against
   the stated purpose of proxies (custom tokens on the standard exchange): it needs a
   tokens2 answer, not an exchange one.
   [`tokens_the_exchange_does_not_hold_are_refused_by_offer_and_create`,
   `a_token_whose_issuer_chooses_its_holders_is_held_once_the_exchange_is_approved`]

3. **What margin requires of a token.** Chosen: FIRM: the issuer gave up taking,
   freezing AND cancelling, and the token may proxy nothing. This restates v5's
   "unrecallable and the control NFT burned". NOT required: that the token is fully
   issued. Why not: the issuer minting more is a price move, not a reach into funds the
   exchange holds, and the network's own token (not fully issued) would otherwise never
   be a margin token. The other choice: also require `issued == max_issued` (v5's "no
   future control" did exclude minting, since nobody held the NFT).
   [`margin_needs_both_tokens_firm`, `a_firm_tokens_issuer_can_do_nothing_to_a_book`]

4. **Spot markets of tokens that are not firm, and v5 review item 1.** Chosen: they are
   allowed (as in v5), and the fault of item 1 is ended by construction: an exit that
   pays both tokens pays the one it can and writes the other down as owed
   (`OwedTable`, `collect`); a taken-from or frozen book row, a frozen trading balance
   and a cancelled token are all detected before the transfer. This is the reviewer's
   option (b) in a general form; the reviewer had said the owner decides between (a),
   (b), (c). The other choices: (a) `create` refuses every token that is not firm (one
   `assert`; the owed machinery then never runs; no custom or regulated token trades);
   (c) a write-down that spreads a taken amount over the book's claimants (not built: a
   taken amount stays the token's holders' loss, first come first served, until the
   issuer pays it back).
   [`review1_item1_...` in `review1_tests.rs`, `a_frozen_book_row_...`,
   `a_frozen_trading_balance_...`, `a_cancelled_token_...`]

5. **A user who has not accepted a token can hold it at the exchange.** Chosen: said in
   the ticket before the first order that would pay it ("New token"), asked in the
   wallet, enforced by tokens2 at the withdrawal; NOT enforced by the exchange. Why: it
   cannot be (finding 1): a trustee is not told whether an account accepted, and the
   wallet's plugin gives other apps no way to add `accept` to a transaction. The other
   choice, possible today: the exchange credits a token only to a trading balance its
   owner opened by depositing that token; a first-time buyer of a token could then not
   buy it. [the end-to-end test: Carol buys a token she never accepted, cannot withdraw
   it, accepts, withdraws]

6. **Anybody may make the exchange hold a token** (`offer(token)`, as in v5). Now it also
   ACCEPTS the token as the exchange: the exchange agrees to the terms of any issuer
   whose token passes rule 2, on anybody's call. The other choice: only `create` lists a
   token (a deposit before a market exists is then impossible), or an allow-list.
   [`offer_opens_a_token_to_deposits_once_and_writes_nothing_else` in `tests.rs`]

7. **The two read actions of the service are removed** (`heldFor`, `bookFunds`): the
   query service calls `tokens2.getEscrow` itself, as the trustee's sub-account. One
   level of nesting less in every query; it rests on tokens2's rule that a trustee's
   sub-account reads as the trustee.

8. **Still open from v5's first review, untouched here** (each pinned by a test in
   `review1_tests.rs` as it is): item 2 (per-market caps on price levels, stop prices and
   loan prices are shared and cheap to fill), item 3 (a lending vault's first depositor),
   item 6 (a taker remainder below one lot), item 8 (no cost limit on aliased GraphQL
   fields). Deposits and withdrawals are still not in the exchange's history (finding 5
   says how they now could be).
