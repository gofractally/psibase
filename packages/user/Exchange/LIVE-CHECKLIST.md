# Exchange on tokens2: what the pass on a live chain must walk

Nothing here was run on a node: the port was tested in the tester and natively only.
`rust/clpsi/tests/exchange_test.py`, `e2e/page.mjs`, `e2e/upload.sh` and `demo/seed.py`
were PORTED to the new actions (accept, `transfer` with `flags` and `terms`, the three
rights given up by `setTokenConf` 0, 1, 2; no NFT) and NOT RUN; expect small faults in
them first.

## Before anything
1. The package installs: `psibase install Exchange` on a chain with Tokens2 at
   624cfc226 or later. Its dependencies no longer name `Nft`.
2. `exchange_test.py` on a fresh chain (it was 174 checks on v5). Its seed now makes
   the tokens firm and has every account `accept` them.

## Deposit and withdrawal (terminal, then browser)
3. A token the exchange does not hold yet: the Deposit ticket's transaction carries the
   exchange's `offer` first (it accepts the token and publishes the offer), then the
   wallet's transfer; the trading balance shows it at the applied block.
4. The wallet lists the trading balance under what `exchange` holds for the user, with
   its terms as the wallet words them (the user and the exchange withdraw; kept when
   empty), and the wallet's `/deposit` and `/withdraw` pages take the exchange's link
   (`custodian=exchange&kind=16&token=&amount=&return=`) as before.
5. Withdraw part, then all: the row stays at zero in the wallet's list (or is hidden: the
   wallet's choice).
6. **A token the user never accepted**: sign in as an account that holds only the quote
   token; open the Buy ticket: the estimate has the line "New token" naming the base
   token and its issuer. Buy. The trading balance shows the base token. Withdraw it:
   in the terminal the refusal reads "Accept this token in your wallet first..."; in the
   browser the wallet's `/withdraw` page is where it is refused or asked: SEE WHAT THE
   WALLET SAYS THERE (not known). Accept on the wallet's token screen; withdraw again.

## Tokens
7. Create a market of a token whose issuer kept a right (a plain `create` token): the
   ticket's estimate says "Margin and lending: not available: the issuer of ... can
   still take, freeze or cancel it"; the market reads "spot only"; the Borrow and Lend
   tickets say why.
8. A token run by its issuer's contract (T2Issuers has examples): `offer` and Create
   market are refused in the exchange's words, and the Deposit ticket refuses before the
   wallet is asked.
9. A token whose issuer chooses its holders (ACCEPT proxied): `offer` fails with the
   issuer's refusal until the issuer approves `exchange`; then it lists.

## What an issuer does to a market that is not firm
10. With a partly filled order open: as the issuer, freeze the book's row (the wallet's
    issuer page, address `exchange / exchange / 17 / <market as 32 hex digits>`). The
    market's line says funding is paused; a trade is refused in words; cancelling the
    order pays the other token, and the history has "Payout held back". Unfreeze:
    "Collect proceeds" pays it ("Held payout collected").
11. The same with one unit TAKEN from the book's row and then paid back by the issuer.
12. Freeze one user's trading balance: the page shows "frozen by the token's issuer"
    beside the figure; the other user trades on.

## The rest of v5's walk, unchanged by the port
13. `e2e/page.mjs` (25 steps on v5) and the page-load figure (#2315): the ticket's first
    estimate now reads the trading balances of BOTH tokens of the market in one query
    where it read one; no request more.
14. Both views say the same words: the shared cases were regenerated
    (`client-plugin/tests/view-cases.json`); look at the Deposit, Withdraw and Create
    market tickets in the page and in the terminal at 110 columns (the terminal draws a
    ticket's note on one line and cuts it at the window's edge, as before).
