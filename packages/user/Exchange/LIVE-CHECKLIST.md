# Exchange on tokens2: what the pass on a live chain must walk

Nothing here was run on a node: the port was tested in the tester and natively only.
`rust/clpsi/tests/exchange_test.py`, `e2e/page.mjs`, `e2e/upload.sh` and `packages/deprecated/ExchangeDemo/seed.py`
were PORTED to the new actions (accept, `transfer` with `flags` and `terms`, the three
rights given up by `setTokenConf` 0, 1, 2; no NFT) and NOT RUN; expect small faults in
them first. The wallet's side of the grant (`request_read`, `balances_of_user`,
`acceptances`, `acceptance` of the tokens2 client plugin, Tokens2/APP-READ-GRANT.md) and
the issuers' terms pages came with claude/token-terms-page-2404 and are in the same tree
on claude/demo-integration-1205; `client-plugin/src/grant.rs` is written against them,
tested against a stand-in that answers as the wallet does, and NOT RUN against the
wallet's plugin itself. If in a browser the wallet's plugin is not loaded for the
exchange's page, the exchange asks, is not answered, and holds nothing back (steps 7 to
12 then show nothing): say so.

## Before anything
1. The package installs: `psibase install Exchange` on a chain with Tokens2 at
   624cfc226 or later. Its dependencies no longer name `Nft`.
2. `exchange_test.py` on a fresh chain (174 checks on v5). Its seed makes the tokens
   firm and has every account `accept` them. Its checks of a market's `mode` and of
   "spot only" wording will differ: every market has margin now.

## Deposit and withdrawal (terminal, then browser)
3. A token the exchange does not hold yet: the Deposit ticket's transaction carries the
   exchange's `offer` first, then the wallet's transfer; the trading balance shows it at
   the applied block.
4. The wallet lists the trading balance under what `exchange` holds for the user, and
   its `/deposit` and `/withdraw` pages take the exchange's link
   (`custodian=exchange&kind=16&token=&amount=&return=`) as before.
5. Withdraw part, then all.
6. A token the user was paid at the exchange and never accepted (with a client of
   their own, or before the gate was there): Withdraw is refused by the ledger; the
   terminal says "<TOKEN> goes to your wallet once you have accepted its terms:
   <address>"; in the browser SEE WHAT THE WALLET'S `/withdraw` PAGE SAYS (not known).

## The grant and the acceptance gate
7. Signed in, no grant: ONE line under the open market's name, "Let the exchange read
   your balances to show your markets", with its button; nothing else is in the way; every
   ticket works; a ticket of a token says "The exchange cannot see whether you accepted
   <TOKEN>'s terms." with the terms' link and a button.
8. Press it. In the terminal the wallet's own view asks. In a browser the wallet's
   approval page (`https://tokens2.<network>/approve.html?request=<id>&user=<account>`)
   opens in another tab, names the exchange and what it would read, and the exchange's
   page says to decide there and press the button again. Decline, come back, press the
   button: the line goes for the visit and everything still works. (Reload: the line is
   back; pressed, the wallet answers "refused" without asking again, until the wallet's
   Settings, "Apps that can read your balances", forgets the answer.)
9. Grant: the market list leads with "Your market" rows (tokens the user holds or
   accepted, or has a trading balance of); a market of a token the user rejected is
   marked. The Deposit ticket has percent buttons, says "Your wallet has ...", and
   refuses more than it.
10. A market of a token the user has NOT accepted: Buy, Limit, Stop, Borrow, Lend, Add
    liquidity and Deposit show "Accept <TOKEN>'s terms to trade it." and the link
    `https://<issuer>.<network>/token/<symbol|number>/terms` and nothing to fill in;
    Cancel, Repay, Withdraw still work. Accept on the issuer's page, come back: the ticket
    is there. Reject there: "You rejected <TOKEN>'s terms...".
11. **WATCH THE NETWORK with the grant given** (the browser's network panel, all
    requests of the exchange's page and of the supervisor's frame, through steps 9 and
    10, an order and a deposit): no request to `exchange.<network>` (GraphQL, the
    transaction) and no address carries a wallet balance, a list of the user's tokens, or
    "accepted" / "rejected". The market list's query is the same with and without the
    grant (`markets(first:100)`). Nothing of it is in localStorage, sessionStorage or
    IndexedDB of the exchange's origin.
12. In the terminal the terms' link is the site and the path (`btc-issuer
    /token/btc/terms`): the terminal's host gives the plugin no network address.

## What a market says of its tokens
13. Each market's header says, per token, what its issuer has a say over ("can take it
    from any address, freeze addresses and cancel the token", "its contract answers for
    transfers", or "has given up ...") with a Terms link; the Create market ticket's
    estimate says the same of the two tokens. Every market reads "Margin enabled".

## The recourse rule, on a market whose tokens' issuer kept its rights
14. With a partly filled order open: as the issuer, FREEZE the book's row (the wallet's
    issuer page, address `exchange / exchange / 17 / <market as 32 hex digits>`). The
    market says it takes nothing new; a trade is refused in words; cancelling the order
    pays the other token; the history has "Payout kept"; Funds says "... kept for you by a
    market". Unfreeze: "Collect proceeds" pays it ("Kept payout collected").
15. TAKE half of the book's row: two users exit; each is paid the same part; the history
    has "Payout written down", Funds says "... taken from a market by the token's issuer:
    owed to you if it is paid back". The issuer pays it back: Collect proceeds pays the
    rest; the market trades again.
16. CANCEL a token of a market: the first exit is refused by the ledger, the client sends
    `assess` and the exit again by itself; the other token is paid.
17. A PROXIED token (T2Issuers has issuers' services): buy it: the receipt reads "...
    applied in block N · <TOKEN> paid in a transaction of its own (block M)"; with the
    issuer's service refusing: "... · <TOKEN> is kept for you: its payment was refused
    (...). Collect proceeds tries again."; the trade itself stands.
18. Margin on such a token through a taking: borrow, the issuer takes from the book,
    Liquidate is refused, Repay works and returns the collateral's part.

## The rest of v5's walk
19. `e2e/page.mjs` (25 steps on v5) and the page-load figure (#2315): the page makes two
    calls more of its plugin at the start (`at`, `access`), and the plugin one of the
    wallet's; no request more to the node.
20. Both views say the same words (`client-plugin/tests/view-cases.json` was
    regenerated): look at a held-back ticket, the line that asks, the market list with
    marks, in the page and in the terminal at 110 columns (the terminal draws long lines
    on one line and cuts them at the window's edge, as before).
