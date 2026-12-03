THE EXCHANGE, TO PLAY WITH: a BTC/USD market with a market maker pegged to the real price
=========================================================================================

A chain of its own runs for this on this Mac: port 8767, everything in ~/exchange-demo.
On it: the Exchange (from the branch demo/exchange-btcusd: NOT on bytemaster/head, see the
end), the wallet (Tokens2 with its /deposit and /withdraw pages), the Supervisor, Profiles.
One market, BTC/USD (#1). A market maker reads the real BTC/USD price every few seconds and
keeps five bids and five asks around it; a small taker trades at random so the tape moves.
BTC and USD here are TEST TOKENS of this chain: not Bitcoin, not dollars, worth nothing.

  The exchange    https://exchange.psibase.localhost:8767/?market=1
  The wallet      https://tokens2.psibase.localhost:8767/
  The front page  https://psibase.localhost:8767/

STEP 1  Is it running?
  ~/exchange-demo/status.sh          says: node, maker, taker, and the maker's last lines
  ~/exchange-demo/start.sh           starts whatever is not running (AFTER A REBOOT: this)

STEP 2  Make your account, in your browser
  Open   https://exchange.psibase.localhost:8767/?market=1
  You land on "Welcome" (the network's sign-in page). Type a username of 8 to 10
  characters (lowercase letters and digits, starting with a letter), press "Sign up or log
  in", let your device make the passkey, then press "Development sign-in (no identity
  check)". You are on the exchange's page, signed in (top right: @you), with the book,
  the chart and the ticket. You have 100 PSI (the network's token, for fuel) and nothing
  to trade with yet.
  If the browser warns about the certificate: it is the developer CA's, the same one your
  other local chains use (~/.psibase-dev-ca/ca.pem). Passkeys do not work on a page with a
  certificate error; trust the CA in the keychain first:
     security add-trusted-cert -r trustRoot -k ~/Library/Keychains/login.keychain-db ~/.psibase-dev-ca/ca.pem

STEP 3  Get test BTC and USD
  ~/exchange-demo/fund.sh <your account>              2 BTC and 200,000 USD, and fuel
  ~/exchange-demo/fund.sh <your account> 5 500000     other amounts (BTC, USD)
  It prints what to do next. The same, here:
  What was sent to you WAITS in the wallet until you accept it, and what you trade with is
  not your wallet's balance but your TRADING BALANCE (what the exchange holds for you). So:
   a. On the exchange's page, in "Place an order", press the tab "Deposit". Choose BTC,
      type an amount (say 1), press the link to your wallet.
      (The first time, the sign-in page asks once more: the wallet is another app.)
   b. The wallet's Deposit page says who will hold it (exchange) and on what terms, and,
      in red, "You have no BTC": "2.00000000 BTC was sent to you and waits for you to
      accept it". Follow its link "accept it on the token's screen", press "Agree and
      accept" there, then go BACK in the browser.
   c. Press the wallet's button "Deposit 1.00000000 BTC with exchange", then "Back to
      exchange". The exchange's page says "Back from your wallet" and reads your trading
      balance again.
   d. The same for USD (Deposit, choose USD, say 100000).
  Your trading balances: the account button (top right) on the exchange's page, or
  "Available to trade" in the ticket. Withdraw is the same road back: the tab "Withdraw",
  the link, the wallet's button "Withdraw ... from exchange", "Back to exchange".

STEP 4  Trade, in the browser
  Spot      Buy / Sell; Market (amount to spend, slippage limit), Limit (price, size),
            Stop market (trigger, size). The estimate under the form is what it would do;
            the button sends it; the toast says "applied in block N". Rows, balances and
            the book then change by themselves (nothing is shown as done from the reply).
  The book  click a level to open a limit ticket at its price. "Recent trades" beside it.
  Open orders / Margin positions (under the chart): Cancel, Receive proceeds, Repay, Claim.
            "Collect proceeds" claims everything that is owed to you.
  Margin    the tab "Margin": a loan against collateral at a liquidation price. The
            lending vaults hold 3 BTC and 200,000 USD (the issuer's), so small loans work.
  Earn & liquidity (top): lend to a vault, add liquidity to the relay.
  Sizes are multiples of 0.001 BTC; prices are in steps of 0.01 USD (see "THE MARKET").

STEP 5  The terminal (clpsi), WITHOUT disturbing your other clpsi demo
  Your ~/.clpsi is a link to the other demo's home, so this demo uses a home of its own,
  named by the variable CLPSI_HOME. One command does it:
     ~/exchange-demo/clpsi                (= CLPSI_HOME=~/exchange-demo/clpsi-home ~/exchange-demo/bin/clpsi "$@";
                                             the first run names this chain to the new home)
  Sign in with your browser:
     On the landing page press Enter on "Sign in", Enter on "Sign in with your browser".
     It asks for a passphrase for this terminal's vault (any; e.g. demo), shows a link and
     a code, opens the link in your default browser and waits. In the browser, "Sign a
     terminal in": type your account's name, press "Approve with passkey". A tab says
     "Signed in. The terminal is signed in as <you> on psibase.localhost". (The account
     must have been made in THAT browser; if the tab cannot reach the terminal, the page
     asks for the code and gives a text to paste with p: as in ~/clpsi-demo/SIGNIN.txt.)
  Then the landing page shows your apps as cards:  1 Wallet  2 Profiles  3 Symbols
  4 Exchange. Press 4 (or go to it and press Enter).  ~/exchange-demo/clpsi exchange  opens it directly.
  In the Exchange:
     1 Markets   Enter opens BTC/USD; n new market
     2 Book      the book and the tape, live. b buy, s sell, x margin loan; a level's row
                 (click it) opens a limit ticket at its price; m more depth
                 In a ticket: t changes the kind (market / limit / stop), <- -> the side,
                 Tab the fields, Enter sends, Esc leaves. The estimate is shown before.
     3 Chart     [ ] bar length (5s 15s 1m 1h 1d), - + zoom, < older, > latest; b, s
     4 Mine      <- -> Orders / Stops / Loans / Lending / Liquidity, up/down a row;
                 on a row: c cancel, s settle (collect its proceeds), p repay, u take back
     5 Funds     your trading balances; d deposit, w withdraw (clpsi asks you first: it
                 crosses into the wallet; in the terminal a deposit is ONE step, no visit
                 to the wallet's page), l lend, a add liquidity, x margin loan,
                 L process liquidations, P process stops, R renew the lending term
     e           collect everything (Mine or Funds)
     F1 or Ctrl-G home; Esc back one level; q quits at home.
  The same from the command line (each prints "applied in block N"):
     ~/exchange-demo/clpsi call exchange open '{"market":1}'
     ~/exchange-demo/clpsi call exchange place '{"draft":{"kind":"market","market":1,"side":true,"price":"","ticks":0,"amount":"200","second":"1.00","owned":0,"token":0,"other":0,"lot":""}}'
     ~/exchange-demo/clpsi call exchange place '{"draft":{"kind":"limit","market":1,"side":true,"price":"57000","ticks":0,"amount":"0.01","second":"","owned":0,"token":0,"other":0,"lot":""}}'
     ~/exchange-demo/clpsi call exchange orders '{"market":1,"page":{"first":10}}'
     ~/exchange-demo/clpsi call exchange funds '{"tokens":[2,3]}'
     (side true = buy; a market buy's amount is USD to spend, a sell's and a limit's is BTC)
  WHAT YOU WILL SEE THAT IS NEW: the terminal's host is now a background process. A
  signed-in clpsi attaches to `clpsi broker serve`, which it starts by itself and which
  stays 3 seconds after the last terminal leaves (so the next one opens warm, with the same
  plugins). A SECOND terminal open at the same time is a separate private view and says so
  on its title. For a fresh session:   ~/exchange-demo/clpsi broker stop
  (status: ~/exchange-demo/clpsi broker status; its log: ~/exchange-demo/clpsi-home/broker/*.log;
  --private or CLPSI_PRIVATE=1 gives the old single-process behaviour.)

THE MARKET, and why these numbers
  BTC   token #2, 8 decimals.   USD   token #3, 5 decimals.   Both UNRECALLABLE, and the
  NFT that carries each token's control is burned: nobody, the issuer included, can
  recall, mint or change them (a market on a recallable token can be frozen by its
  issuer; and margin is only enabled on such tokens: the page says "Margin enabled").
  The Exchange's rules: a size is a whole number of LOTS of the base token; a price is a
  whole number of TICKS, one tick being `quote_tick` smallest units of the quote for one
  lot; a price is at most 2^32-1 ticks; and every amount the exchange stores (a reserve,
  a vault, an order) is at most 2^40-1 smallest units of its token.
  Lot = 100,000 sats = 0.001 BTC; tick = 1 = 0.00001 USD for a lot = 0.01 USD per BTC.
  So a price like 97,123.45 is exact (9,712,345 ticks) and 0.001 BTC is the smallest
  size. USD needs 5 decimals for that: with 2, a cent-per-BTC step would need a lot of a
  whole BTC. The cost of 5 decimals is the 2^40 limit: 10,995,116 USD is the most any one
  stored amount of this market can be (10,995 BTC on the other side). With 6 decimals
  (0.0001 BTC lots at the same price step) it would be 1,099,511 USD: too little.
  Relay: 10 BTC and 10 x the real price in USD (the issuer's liquidity). Vaults: 3 BTC,
  200,000 USD lent by the issuer. Accounts of the demo: issuer, maker, taker (keys in
  ~/exchange-demo/keys); the chain's own are prod (the treasury of PSI) and the services.

THE MARKET MAKER  (~/exchange-demo/maker/maker.py, Python 3, standard library only)
  Every tick (4 s apart, about 8 s with the work itself): the real price (Coinbase's public ticker, mid of bid and ask; Kraken, then
  Bitstamp if it does not answer; no key, no account, nothing sent but the request), the
  market's relay and its own orders (the exchange's GraphQL, as the account `maker`), then
  ONE transaction with whatever changed:
   - a ladder of 5 bids and 5 asks on a fixed grid of 10 USD (chosen at start: about
     2.5 bps of the price, rounded down to 1/2/5 x 10^n), the best bid and ask at least
     2 bps (about 12 USD) from the real price: the spread you see is 30 or 40 USD.
     Sizes from the best level out: 0.05, 0.10, 0.15, 0.25, 0.40 BTC.
   - only levels that fell off the ladder are cancelled and only missing ones placed; the
     ladder is centred again when the real price left its centre by more than 1 bps; a
     level filled below 60% of its size is cancelled and placed again; proceeds collected.
   - THE RELAY: a taker meets the relay (a constant-product pool) before the book, and the
     page's "Market price" is the relay's. Left alone it stays where the last taker left
     it. So the maker moves it: when the relay's price is more than 1 bps from the real
     one (or outside the ladder), it makes one trade of exactly the size that takes the
     relay to the real price. Those trades are on the tape (small, odd sizes).
  It never crosses itself (bids below asks by construction; its own levels in the way of
  the relay's move are cancelled first, in the same transaction). A refused transaction is
  logged and its actions are tried one by one; a network error is logged and the next
  tick starts from what the chain says. It uses 10 of the market's 128 book prices.
  When stopped it cancels its orders.
  PARAMETERS: ~/exchange-demo/maker/config.json, then  ~/exchange-demo/maker-stop.sh maker && ~/exchange-demo/maker-start.sh maker
     interval (s)   levels   half_spread_bps   grid_usd (0 = chosen from step_bps)   step_bps
     sizes_btc      recenter_bps (keep below half_spread_bps)   peg_bps   refill_below
     sources        ["coinbase","kraken","bitstamp"] in the order tried
     min_btc/min_usd, deposit_btc/deposit_usd   its trading balance is refilled from its own
                    wallet balance (1,000 BTC and 60,000,000 USD at the start) below these
  THE TAKER (maker/taker.py, maker/taker.json): every 6 to 20 s a market order of 0.001 to
  0.012 BTC, buy or sell, leaning against its own inventory. Stop it alone:
     ~/exchange-demo/maker-stop.sh taker

START, STOP, LOGS
  ~/exchange-demo/start.sh            the node, then maker and taker (each only if not running)
  ~/exchange-demo/stop.sh             maker and taker, then the node (nothing is deleted)
  ~/exchange-demo/maker-start.sh [maker|taker]      ~/exchange-demo/maker-stop.sh [maker|taker]
  ~/exchange-demo/status.sh
  AFTER A REBOOT nothing runs:  ~/exchange-demo/start.sh   (the chain carries on where it was)
  Logs: ~/exchange-demo/logs/psinode.log, maker.log, taker.log (they grow: about 4 MB a day
  for the maker; move one away while its program is stopped if it bothers).
  Pids: chain/psinode.pid, maker/maker.pid, maker/taker.pid.
  FUEL: every transaction costs fuel (PSI). The maker uses about 16,000 PSI a day (measured
  over its first quarter of an hour) and has
  2,000,000 (about four months); the taker has 500,000.
     ~/exchange-demo/scripts/fuel.sh maker          what is left (ten-thousandths of a PSI)
     ~/exchange-demo/refuel.sh <account> [PSI]      more, from the chain's treasury (also for you)

WHAT A MACHINE CHECKED, on this chain, with throwaway accounts (~/exchange-demo/proof:
proof.mjs, proof-run4.log = the last run, 13 of 13; snapshots.txt, shots/, terminal-screens.txt,
clpsi-calls.txt, wallet-page-text.txt)
  Chromium with a virtual passkey: the signed-out visit goes to the sign-in page, an
  account is made, the exchange's page loads signed in; the book shows five asks and five
  bids around the real price; fund.sh; the Deposit ticket's link, the wallet's /deposit
  page saying what waits, "Agree and accept" on the token's screen, back, the wallet's
  button, "Back to exchange", for BTC and USD; a market buy (500 USD), a limit bid placed
  and cancelled, a market sell, each with "applied in block N"; a withdrawal of 1,000 USD
  through the wallet's /withdraw page. Then the real interactive clpsi in a pty with an
  empty home: signed in through that browser, the landing page with the Exchange's card,
  the Exchange's five screens; and `clpsi call`: a market buy, a limit placed and cancelled.
  The book moving with the real price, two snapshots three minutes apart:
     real 58,980.60  page 58,980.60   best bid 58,960  best ask 59,000
     real 59,002.82  page 59,002.82   best bid 58,990  best ask 59,020
  Also: the node stopped and started again under the running maker and taker (they logged
  one failed tick and carried on).

KNOWN LIMITS OF THIS DEMO
  - The Exchange is NOT on bytemaster/head. It is the review branch
    claude/exchange-tokens2-v5 (open decisions: what to do about a recallable token, the
    first lender's rounding, shared per-market limits that one account can fill, finished
    rows that are kept) rebased onto head 934bbb98c as the branch demo/exchange-btcusd.
    The rebase was clean (no conflict). Nothing was pushed to head.
  - Head-level, but not all rebuilt: psinode and the packages are a copy of another
    session's head-level build (head as of 05e1be6ef); rebuilt from the demo branch are the
    Supervisor, common-lib, the wallet (Tokens2), Profiles' client plugin, the Exchange and
    clpsi. Head's latest psizam and HttpServer commits (934bbb98c, adfee1ea1) are NOT in
    this node.
  - In the browser, back-to-back actions wait about a block (a command clicked right after
    a receipt takes up to a second; the page shows "sending..." meanwhile). A balance or a
    row changes by its event a moment AFTER the receipt, not with it.
  - In the browser a deposit or withdrawal is a visit to the wallet's page (a transaction
    of two apps cannot be approved in a browser yet). In the terminal it is one step.
  - What is sent to you waits until accepted in the wallet; fund.sh cannot accept for you.
  - The terminal's landing page and the terminal views of the wallet, Symbols and
    Profiles are NOT in head's packages: they were built from the branch and uploaded to
    their apps' sites on this chain (scripts/terminal-views.sh), as the earlier clpsi demo
    did. The Exchange's own page, client plugin and terminal view ARE served from its package.
  - Sessions in the browser are cookies of *.psibase.localhost, and cookies do not tell
    ports apart: signing in here may sign you out of another local chain's pages in the
    same browser profile (and the reverse). NOT tested. A separate browser profile avoids it.
  - Tested in Chromium only, with a virtual passkey. Safari, Firefox and a real passkey
    are untried here.
  - The maker is a script, not a strategy: it loses a little to whoever trades against a
    moving price (it pays to move the relay), its size is the same at any volatility, and
    when the price moves several grid steps in one tick it replaces most of its ladder.
    If the three price sources all fail it keeps its last ladder and logs "tick failed".
    Every level it places anew is a new row the Exchange keeps for good (a known finding:
    finished rows are not deleted): over days that is some thousands of rows a day.
  - The grid (10 USD) is chosen when the maker starts; set grid_usd to fix it.
  - The lending term of the market ends 30 days after it was made (2027-01-01 UTC);
    "R Renew lending term" (terminal, Funds) renews it.
  - The exchange is not made public: every page here needs a sign-in (the node's identity
    gate is on, as on the browser tests' chains).
  - A leftover: the proof's four throwaway accounts (try.....) hold test funds, and one of
    them a small loan and a lending position; harmless.

CHANGES SINCE THE DEMO WAS MADE
  - 2026-12-02 21:13  A figure typed with no zero before its point is read: .1 is 0.1,
    .001 is 0.001, and 1. is 1; spaces around a figure do not matter. (Before, the page,
    the terminal and `clpsi call` all said "Size must be a positive decimal number.": one
    reader, in the exchange's client plugin, wanted digits on both sides of a point.)
    Still refused, in words, never rounded: nothing, a lone point, a sign (-1), an
    exponent (1e3) or any other character ("... must be a positive decimal number."); a
    comma that is not a thousands separator, so 1,5 is NOT read as 15 ("... has a comma
    that is not a thousands separator: write 1,000.5 or 1000.5."; 1,000 is still 1000);
    more decimals than the token has ("... supports at most 8 decimal places." for BTC,
    5 for USD); zero or more than the token can count ("... is outside the allowed range.").
    Put on this chain without stopping anything: the exchange's /client-plugin.wasm,
    /src/app.js and /src/amounts.js were uploaded to its site (branch demo/exchange-btcusd
    7f9d325ca; the app `exchange` was given 10,000 PSI of fuel for the upload).
    TO SEE IT: in the browser, reload the exchange's page (an ordinary reload: the files
    are served "no-cache" and checked against the chain every time). In the terminal, a
    clpsi that was already open keeps the old plugin in its background process: quit it
    (q at home) and run  ~/exchange-demo/clpsi broker stop  , then start it again.
    Checked on this chain with a throwaway account (tryuefuj): proof/point/point-run1.log.

2 December, 22:11: YOUR ACCOUNT PAGE, YOUR HISTORY, ACCOUNT NAMES, A LIVENESS LINE
  The Exchange package was REINSTALLED on the running chain (service, query service, page, plugin, terminal view; one
  transaction, 6 seconds; the node, the maker and the taker were not stopped and missed no tick; nothing of the
  exchange's state changed: orders, loans, balances are as they were).
  To see it:  reload the page.  In the terminal:  ~/exchange-demo/clpsi broker stop  , then start clpsi again.
  - "Your account" (top bar), or  https://exchange.psibase.localhost:8767/account  : what the exchange holds for you
    (trading balance per token, what is reserved, "this account in your wallet", Deposit / Withdraw) and YOUR EXCHANGE
    HISTORY: your trades (as taker; as maker when you collect a resting order's proceeds), orders placed and cancelled,
    stops, lending, loans, liquidity. A new row appears as it happens. "Load older" for more.
    HISTORY STARTS AT THIS UPGRADE (about block 15,230, 22:11 local time): what you did before it was not recorded per account and
    cannot be shown. Deposits and withdrawals are not in it: they are your own transfers in the wallet, of which the
    exchange is not told; they are in the wallet's history.
  - The terminal: Exchange, 5 Funds, h = the same history (o older, u newer, h back).
  - Account names are written @name in one colour; an app's name (@exchange, @tokens2) is a link to its site.
  - The footer (page and terminal) says the head block it heard of, how long ago, and the block the data is as of;
    it turns to BEHIND or STALLED ("no news from the node for 12 s") by itself and back. The time shown is when this
    device heard of the block, not the block's own timestamp (the host does not pass that on yet).
  The check made on the chain: proof/account/account.mjs (throwaway account tryqedgs), account-run1.log: 9 of 9.
