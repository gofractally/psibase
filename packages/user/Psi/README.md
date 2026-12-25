# Psi

The network's token as its issuer runs it: bond pools at each full moon, a
daily pool for btc, and a budget. Everything psi pays comes out of its
reserves first and is newly issued after.

A first build of the service, its query service, its client plugin and
its two views: the page and the terminal view.

| Part | Crate | Where it runs |
|---|---|---|
| `service/` | `psi` | account `psi` |
| `query-service/` | `r-psi` | account `psi+1`; also serves the terms pages of psi's tokens and the app's site |
| `core/` | `psi-core` | the calendar, the shares and the UI events, shared by the three |
| `client-plugin/` | `psi-client-plugin`, interface `client-plugin/api` | `psi`'s `/client/client-plugin.wasm` |
| `cli-view/` | `psi-cli-view` | `psi`'s `/cli/cli.wasm`: the terminal view (`clpsi open psi`) |
| `ui/` | `@psibase/psi-ui` | `psi`'s site: the page, shown in Home |
| `site-settings/` | `_csp` | the site's content policy |
| `listing/` | `profile.json` and `appstore/` | `psi`'s site: what the store shows |
| `terms/` | `psi.md`, `bond.md` | the issuer's own text, in Markdown: psi's terms and a bond's. The page's Terms section draws them; the query service says them plainly on the terms page of psi and of each bond (`/token/<name>/terms`) |
| `mock/` | the design mock, on sample figures | in no package. The reference for the parts of the design not built yet: see "Not here yet" |

The package carries its site (kept in Files, served by the query service):
the built page (`ui/dist`), the built plugin and terminal view from
`client-plugin/dist`, and the listing. It lists itself in the store when it is installed.

## What the service does

**Custody.** An account pays in and is paid out through one row of the
token service: what it holds at psi, `{psi, account, kind 16}`. The account
puts funds there and takes them out with its own transfers; nobody else can
pay into it. psi moves only what is there.

**What psi pays an account goes home.** A redeemed bond's psi and a day's
psi are paid into the account's own balance, `{account, account}`, where
that payment lands there, and into what it holds at psi where it does not
(the owner, 2026-12-20: "It should redeem directly to your balance, asking
you to accept from this sender as part of the same transaction ... psi ->
user:user or psi -> psi:user. All one transaction, but confirmation before
withdraw"; and of a day: "that should go straight to your psi").

- THE SERVICE asks the token service where its payment would come to rest
  (`canReceive`): it lands where the account set its wallet to let psi sent
  by others in (`tokens.setState`, accept), and psi pays the balance
  directly. Where it would wait (ask, which is how an account starts, and
  an account that never accepted psi) or be refused (reject), psi holds it
  for the account at psi. So nothing psi pays waits, and no redemption is
  refused for how a wallet is set.
- THE PLUGIN makes it one transaction. Where the payment would not land
  (psi's query `lands(account)`, asked then and kept by nobody), it opens a
  transaction, adds the service's action, and asks the wallet's plugin to
  add the person's own transfer of that amount out of what psi holds for
  them into their balance (`request_payment`). The wallet asks the person
  in its own view before anything is sent. Yes: both actions are applied
  together and the psi is in their balance. No: the service's action is
  sent alone and the psi stays held at psi, to be taken out later.
- A wallet that rejects psi can still pay into a pool and still takes its
  own psi home: rejecting binds what others send it, not its own transfers.

Not as the owner drew it yet: on "yes" the chain shows two movements in the
one transaction (psi to what it holds for the account, then the account's
own transfer home), not one from psi to the balance, and the wallet asks
each time. One movement, asked once, needs the token service to keep an
acceptance per sender, which it does not have (it keeps one per token), and
the wallet's plugin to ask for it (gofractally/psibase#2744). Bonds taken as
tokens (`claim`) are still held at psi.

| Action | Who | What |
|---|---|---|
| `start(token, anchor, period, day, forSale, btcRate)` | psi, once | The token, the calendar (closing 0 at `anchor`, one every `period` seconds; a day is `day` seconds), the bonds each closing puts up for sale in each term, the psi each day puts up for sale for btc |
| `setBtc(token)` | psi, once | Which token is btc |
| `count()` | anybody | What was paid into psi's own balance is added to the reserves |
| `bid(term, amount)` | anybody | Pays psi into the pool of `term` (1, 3, 6, 12, 24, 60 or 120 moons) at the coming closing. Not taken back. A pool takes one psi a bond at most |
| `claim(closing, term)` | the payer, once the pool closed | Its share of the pool's bonds as tokens of the bond `bYYMMDD` (the day it matures), made the first time |
| `redeem(closing, term)` | the payer, from maturity | Bonds never taken as tokens: one psi each, into the payer's own balance where it lands, else held at psi |
| `redeemBonds(maturity, amount)` | a holder, from maturity | Bond tokens held at psi retired: one psi each, into the holder's own balance where it lands, else held at psi |
| `bidBtc(amount)` | anybody | Pays btc into today's pool |
| `claimDay(day)` | the payer, once the day is over | Its share of the psi that day sold, into its own balance where it lands, else held at psi |
| `setLine(id, to, rate)` | psi | A budget line: `to` is due `rate` psi a day. Moves nothing: what the line was due stays due |
| `payLine(id)` | anybody | Pays a line what it is due for the time passed |
| `register(bonds)` | anybody | For when a later version of the code changes a picture or a word: the pictures this code holds are stored in psi's files, and they and its words are registered: psi's coin and description for psi's token, psi's mark, the name of the account psi keeps for a person, and the bonds' face and a bond's words for each bond named (the closings they mature at, at most 16). Sent again it changes nothing |

A calendar shorter than a day (a test chain's) names bonds `bYYMMDDHHMM`.

**The pictures of psi's tokens are data** (gofractally/psibase#2848; the owner, 2026-12-21: a
token's names and pictures are registered with the token contract and drawn by the wallet,
and no issuer's plugin is asked to show a token). They are three small SVG drawings kept with
this code (`coins/psi.svg`: the full moon in psi's night with Psi cut into it;
`coins/bond.svg`: a smaller moon under seven stars at dusk, the same for every bond;
`coins/mark.svg`: Psi under seven stars, psi's mark, which a wallet shows as the back of the
coin of every token psi issues). The
service holds them and their content ids as constants (`psi_core::coins`), stores them in
its own account's files (at the top, beside the folder `site`, each under a name of its own
content, in the tier every node serves) and tells the token service (`setIcon`, `setMark`):
psi's token and psi's mark at `start`, a bond when it is made. `start` runs once and the
pictures are constants of the code, so a later version that changes one needs `register`:
it stores the pictures the code then holds and registers them for psi's token, for psi's
mark and for the bonds named; a bond that is not named
keeps the face it was made with, which stays in the store under its own name.
Nothing of psi's draws a coin in anybody's browser: the wallet's own plugin
reads the file by its content id, holds it to its allow list for a drawing, and shows it as
an image. Two tests of `psi-core` hold the constants to the files and the files to that
allow list (a drawing outside it would be registered and shown nowhere).

**So are psi's words** (gofractally/psibase#2987: the token service keeps, for a token, a
display name, a description and the words on its coin's rim, and for an account the names
of the kinds of account it keeps). They are constants of the code too (`psi_core::words`)
and registered at the same moments, by the same code:

| Of | Registered | With | When |
|---|---|---|---|
| psi's token | description "The network's token"; no display name (`psi`, its unique name, is its name) and no rim | `describe` | `start` |
| a bond | description "1 psi on or after 13 Dec 2027"; rim "13 DEC 2027", written by the wallet in the ring the bonds' face leaves free; no display name (`psi.b271213` is its name) | `describe` | when the bond is made |
| the account psi keeps for a person (the kind 16) | "Auction account" | `nameKind` | `start` |

A bond's two dated texts are made from the time it matures (`psi_core::bond_description`,
`bond_rim`). On a calendar shorter than a day (a test chain's) they say the hour and minute
too, so that two bonds of one day are told apart: "1 psi on or after 19 Dec 2026, 15:30 UTC"
and, on the rim, "19 DEC 26 15:30". A test of `psi-core` holds every one of these texts to
the token service's bounds over ten years of closings of either calendar, since a text the
token service refuses would stop a bond from being made. The action `register` puts in place
the words the code then holds as it does the pictures: psi's own always, a bond's for each
bond named.

**What nobody bought rolls over** (the owner, 2026-12-19: "in the pools, if
there are no bids, the amount forsale rolls over into the next pool
period"). A pool nobody paid into sells nothing, and what it had for sale
is for sale in the next pool of the same term, with that closing's own. So
a pool sells `forSale` times the closings since its term last sold. One row
a term says since which closing that is (`CarryTable`; term 0 is the day's
btc pool, by day); a pool's first payment settles what it sells (`Pool.bonds`)
and moves the row to the closing after. The row is written by `start`,
`setBtc` and that first payment, each with the event `Carry`. Two things
here are this package's reading and not the owner's words: the day's btc
pool rolls over the same way (`btcRate` times the days since a day last
took btc), and neither has a limit, so a term nobody buys for a year sells
a year's bonds at once. On a chain started before the table was there a
term has no row and carries nothing until its next payment.

**What falls due.** Beside each pool the service keeps one row for each
closing at which bonds mature: how many were sold that mature then (of
every pool whose term ends there, counted at the pool's first payment, as
`Totals.sold` is) and how many of them were redeemed. `bid`, `redeem` and
`redeemBonds` keep it. Bonds sold before the table was there are not in
it: on a chain that already had pools they are owed (`Totals`) and at no
closing, so a view says them as matured.

**UI events** (`core/src/lib.rs`, `PsiUi`): `Config`, `Totals`, `Pool`,
`Day`, `Line`, `Bond`, `Maturing`, `Carry` are public; `Bid` and `BtcBid` go to the
payer alone. Each says whole values, so one heard twice changes nothing.

**Queries** (`psi+1`): `config`, `totals`, `pools(from, to)` (at most 12
closings), `days(from, to)` (31), `lines`, `bonds(maturities)` (64),
`allBonds(after)` (every bond that has a token, 64 a page),
`maturing(from, to)` (what falls due at each of at most 128 closings),
`carry` (since when each term, and the day's pool, has not sold),
`lands(account)` (whether what psi pays the account would land in its own
balance now: the token service's `canReceive`, not psi's state, so no event
of psi says it),
and, for the account itself, signed in, `bids(account, …)` and
`btcBids(account, …)` (64 rows a page).

## The client plugin

Its schema is `client-plugin/api/schema.graphql` (written by the schema
test). Beside what the service says it derives: when a pool closes and
matures, a bond's name, what is owed, a payer's bonds in a pool, the psi of
a day's payment. `me` is the person's own: their payments, and what they
hold at psi, which it asks of the wallet's plugin, live. `me.bonds` is the
bond tokens they hold there, each with its maturity and name: the plugin
lists the bonds psi has made tokens for and asks the wallet about each, so
no view has to know a maturity to show a bond.

The plugin reads no clock for a query and reads nothing because time
passed. Where an answer is of a time, the asker says the time it means:
`open(at)` is the closing a payment made at `at` is for, with its seven
pools (a pool nobody paid into among them), and that day's btc pool;
`Line.due(at)` is what a budget line is due then. A view asks again with a
later time when its own clock has passed the `closesAt` or `endsAt` it was
told, so no view does the calendar's arithmetic.

Intents, each one transaction: `bid`, `bid_btc` (the person's own transfer
into what they hold at psi, asked of the wallet, then the service's action),
`redeem`, `redeem_bonds`, `claim_day` (the service's action, then the
person's own transfer of what it paid home, asked of the wallet, where the
payment would not land in their balance by itself), `claim`, `pay_line`,
`take_out`, `accept`.

`accept` is the person accepting psi: their own `tokens.accept`, which the
wallet's plugin is asked to add (`accept_into`) and asks the person about
once for a token, in its own page. Where the wallet says the person had
accepted psi before, nothing is sent. `me.accepted` is true from then on,
while the plugin runs. False is "not known", not "has not": the wallet says
which tokens a person accepted only to an app the person gave that read,
and psi asks for none.

What a pool has for sale is `Pool.bonds`, and `Pool.carried` of it rolled
over from closings at which its term sold none (`Day.psi` and `Day.carried`
for the day's btc pool). The plugin holds the service's `carry` rows with
what psi runs by and follows the event `Carry`, so a pool nobody has paid
into yet says what it will sell with no read.

Every method is for psi's own view.

A pool and a day say their price as they stand (`Pool.price`, psi a bond;
`Day.price`, btc a psi), so no view divides. The price is rounded down to
the token's smallest unit. One that is something and rounds to nothing (10
psi alone in a pool of 260,000 bonds) is 0 with `priceTiny`, and a view
says it as less than the smallest unit, "<0.0001", the way a share under a
tenth of a percent is said "<0.1%"; 0 without `priceTiny` is no price at
all (nothing was paid in). A pool also says what a bond earns a year
(`Pool.yearly`, in hundredths of a percent): bought at the closing and paid
one psi at its maturity, compounded over a year of 365.2425 days. It is
worked out from what was paid and the bonds for sale, not from the rounded
price, so the cheapest pool has a yield too; nothing where nothing was
paid in, and at most a million percent. Where it is that most,
`yearlyAtLeast` says so, and a view says "≥1,000,000.00%" in a table and
"at least 1,000,000.00% a year" in a sentence. A quote, a past pool and a
day say the same of theirs. The views keep no figure of their own for any
of this.

`quote(at, term, amount)` says what a payment into a pool would come to as
the pool stands, before anything is sent: the price a bond would then
cost, what that earns a year, the bonds the payment would buy (its share
alone, whatever the person already has in the pool), the room the pool
has, and whether the payment fits in it. `quoteBtc(at, amount)` says the
same of btc into the day's pool: the price of a psi and the psi bought.
Both count the person's own unconfirmed payment and are answered again as
the pool is paid into. A pool stays open to others until it closes, so a
price said can only rise from there. (New fields are added at the end of
`Query`: a prepared query names a field by its place, so one prepared
before a field was added still asks what it meant.)

`supply` says where every psi is: how much was ever issued and how much
retired, the reserves, and three parts that make a whole, every psi issued
or promised: `liquid` (what exists and is not in psi's reserves), `bonds`
(what the bonds not yet redeemed will pay) and `retired`. The reserves are
in no part: they are held to pay the bonds, and the bonds are counted. How
much was issued and retired are the token's own totals, which the token
service tells its own plugin: psi's plugin asks the wallet's plugin, live
(`tokens(ids)`, from the first query that selects `supply` until no query
of psi's is open, as `heldBy` is), and follows no events but psi's. The wallet says a token's details to a signed-in person,
so `supply` fails `not-signed-in` for nobody; where the wallet fails later,
what it said stands and the answer says it is not followed. Psi paid in as
fuel is counted as liquid: nothing public says how much that is.

`maturing(at)` says what falls due and when, as of the time the asker
means: `matured`, the bonds that had matured then and are not redeemed
(what is owed less what is still to come), `coming`, and `closings`, the
closings after that time at which bonds mature, each with its time, its
bond's name and how many. It is held in spans of 128 closings (one read of
the query service's `maturing` each, then kept by the event `Maturing`): a
question of the time it is needs the span the open closing is in and the
one 120 closings on, the longest term. A person's own unconfirmed payment
is not counted into it, as it is not into `totals`.

## The terminal view

`clpsi open psi`: one screen. The bond pools of the closing that is open
and the day's btc pool, each with what it has for sale (a line says so when
some of it rolled over), what was paid in, its price (a bond
pool's yield a year beside it) and the person's own part; what is the person's own (psi and btc held at psi, bond
tokens, payments not yet taken); the budget's lines with what each is due;
psi's totals, what falls due on the bonds (what has matured and waits, the
next closing's, and all that is to come), and where every psi is (liquid,
in bonds, retired, each with its share). Keys act on the line pointed at: an amount typed and Enter
pays into a pool (said back first: it is not taken back), `c` takes bonds
or a day's psi, `r` redeems (the wallet's view asks whether the psi goes to
the person's own balance; no leaves it held at psi), `t` takes out to the
person's own balance, `p` pays a budget line.

It opens three prepared queries on the plugin (`cli-view/src/queries.rs`:
what everybody sees, the person's own, the supply) and keeps no figure of
its own. It has the clock: it counts down to the times
the plugin told it, and asks `open(at)` again when one has passed. What the
lines are due is asked about again every 15 seconds, and only while the
plugin is sent the chain's events (asking then reads nothing of the node).
While an amount stands typed for a pool one more query is open, `quote` (or
`quoteBtc`): the line under the amount says what the plugin answers ("As
the pool stands: ≈ 76.9230 bonds at 0.3250 psi a bond, …"), again when the
pool is paid into; where the pool has no room for the amount the line says
so and Enter sends nothing.
Where the wallet has to ask the person first, the wallet's own view comes
to the front, and the payment is sent when it is approved.

## The page

`ui/`: plain TypeScript, no framework. It is shown in Home's frame (opened
at its own address it hands the tab to Home). Six sections and a write-up:

- **Auctions.** The closing that is open, counted down; its seven pools
  with what each has for sale (and how much of that rolled over), what was
  paid in, the price, the yield a year, the person's part and
  "Pay in"; today's btc pool; the btc taken in on each of the last 30 days.
  The moon beside the countdown is the moon as it is in the sky, of the
  page's clock alone (`moonPhase`: full on 2026-12-24 01:28 UTC and every
  2,551,443 seconds after). On a network that keeps the real calendar a
  closing is at the full moon. Where a "moon" is another length (a test
  network's ten minutes) the hero begins with an amber badge "Test
  calendar" and "a closing every 10 minutes, not at the full moon"
  (`#test-calendar`, `testCalendar` of the model), whose "i" says that a
  real network closes at each full moon and how long a day is here; the
  terminal view says "Test calendar: a closing every 10 minutes" on the
  line of the closing. The moon is still the sky's. (Before, it was drawn
  from the network's own period, so on a test network it ran through every
  phase in ten minutes and looked different at every opening.)
- **Yours.** Bond tokens, payments not yet taken and what is held at psi,
  each with the press the clock allows.
- **History.** What a bond of one term cost at each of the last 12
  closings, as a line (the term is picked by a press; the other terms are
  thin and gray behind it; a line is broken at a closing where its pool
  took no payment), and every term's price and yield as a table (eight
  columns: a yield goes under its price in two lines where every term
  sold, and where there is still no room the table is moved along inside
  its own box, so the page is never wider than its window); the btc pool
  day by day. A pick draws the chart again in its box and nothing else.
- **Supply.** Where every psi is: a ring of three parts (liquid, in bonds,
  retired) with the same three as a table, as the plugin's `supply` says
  them, asked only while the section is shown. Then the reserves, what is
  owed on bonds, how far the reserves cover it, what was newly issued;
  when the bonds fall due (what has matured and is not redeemed, what is
  still to mature, a column for each closing from the next to the last at
  which bonds mature, and those closings listed with their bond: the
  plugin's `maturing`, asked of the time the page's pools are of, while the
  section is shown); what was paid out, from reserves and newly issued.
- **Budget.** The lines, what each is due now, "Pay it".
- **Terms.** The issuer's two documents, drawn from `terms/psi.md` and
  `terms/bond.md` (`ui/src/markdown.ts`: headings, paragraphs, points and
  bold, every word set as text), there whatever psi has answered. At their
  foot, "Accept psi as @account": the plugin's `accept`. The Wallet asks
  the person once, in its own page; "✓ Accepted" is shown when the
  plugin's `me.accepted` says so. A payment's caution ("Paying in accepts
  the terms") and the foot's link lead here.
- **How psi works** (the foot's link, and the "i" beside a heading). The
  write-up, with this network's own figures. Its text is proposed: the
  issuer has not read it yet.

It opens five prepared queries on the plugin (`ui/src/queries/*.graphql`,
prepared by the build into `ui/src/generated`): `public`, `due`, `mine`,
`days` and `pools`. `due` is a query of its own, so that asking it again
every 15 seconds changes those cells and nothing else. Like the terminal
view it keeps no figure of its own and has the clock: it counts down to the
times the plugin told it and asks `open(at)` again when one has passed.
A sixth, `quote` (`btcQuote` for the btc pool), is open only while an
amount stands typed in a pool's panel: the line under the amount is the
plugin's answer about that very amount, drawn in place when it comes and
again when the pool is paid into, and "Pay" is off where the plugin says
the pool has no room for it. An answer about another amount, or about a
closing or a day that is over, is not shown. Two more, `supply` and
`maturing`, are open only while the Supply section is shown; `maturing` is
asked of the time `public` is open for, and again of a later time once a
closing is over (what was said stands until that is answered).

A section is gone to WITHOUT THE FRAME MOVING: a press on a link to a
place of the page (`#history`) rewrites the address in place
(`history.replaceState`) and draws the section, and the place the dock
names is gone to the same way (`Page.go`). A fragment link that the
browser follows is a move of the frame in WebKit's eyes (it reports the
frame loaded again, as it does for a step back to an entry the frame made),
and Home covers a frame that loads without it. So the page makes no entry
in the tab's history: Back leaves psi for where the person was before.

A press is one method of the plugin. What it changed is drawn when the
plugin answers, marked "Sent. Not yet confirmed by the chain." until the
chain has said it. A payment is sent by a button that says the amount, and
there is no key for it: it is not taken back. Where the Wallet has to ask
the person first, Home puts the Wallet's own page on top and the call
waits for the answer.

`ui/e2e/live.mjs` walks the page on a running chain beside the terminal
view: a new account, the store's "Add app", every section at two widths, a
payment made on the page seen in the open terminal view and one made in
the terminal seen on the open page with nothing pressed there, then Home's
Appearance set to Dark and back to Light. Chromium by default;
`WALK_BROWSER=webkit` for Playwright's WebKit, which is not Safari.
With `WALK_LATER=1` it goes on to the page's other presses, which wait
for closings and maturities (about forty minutes where a moon is ten
minutes; not for a network of real moons): the bonds taken as a token
once the pool has closed, a budget line paid, the bond redeemed once it
has matured with the terminal view open beside it (the new account's
Wallet asks first: its own page comes up in Home, and approved there the
psi is in the account's own balance in the one press, with nothing waiting
and nothing left at psi), a second pool's bonds redeemed straight from the
pool with the Wallet's question declined (redeemed all the same, the psi
held at psi, and taken out from there), then the Wallet set to accept psi
and a third pool's bonds redeemed (no question, the psi in the account's
own balance at once). Those steps want the Wallet's `heldBy` current (PR
2658 at `f096df3ee5` or later under this package).

## Not here yet

- On the page, of the mock's design: the yield by term as a curve (each
  pool's yield a year is said as a figure; History's chart is of prices,
  which mean something on a network of any calendar). A part of a holding
  cannot be taken out on the page (the whole of it is; the terminal view
  takes an amount).
- Of accepting psi: the page does not know that a person accepted psi
  before until they press Accept (the wallet then says so and nobody is
  asked), and forgets it when the plugin starts again. The pools are not
  closed to somebody who has not accepted. The terminal view has no Terms
  and no key for it. The Wallet asks its own question on top of psi's
  page; psi's terms page being the only place psi can be accepted is the
  owner's word and not built (it is the token's settings and the Tokens
  package's, not this one's). The token's own terms page
  (`/token/psi/terms`) still has its own Accept, and shows this text as
  plain paragraphs: that page takes no markup.
- Asked for by the owner on 2026-12-19 and 2026-12-20 and waiting on the
  Tokens package (gofractally/psibase#2744): the Wallet asking "accept from
  psi?" ONCE, kept on chain as an acceptance of that one sender, after
  which what psi pays a person is one movement into their balance with no
  question. Until then the Wallet asks at each redemption, and "yes" is the
  person's own transfer home in the same transaction (see "What psi pays an
  account goes home"); a wallet set to accept psi from anybody is paid
  directly, unasked. Whether psi's payment would land is asked of the node
  at each redemption (`lands`), because the Wallet tells another app
  nothing of how it is set: that read goes when the Wallet answers it.
  Bonds taken as tokens are still held at psi. And the person's own psi on
  psi's page (balance, history, a dashboard), which the Tokens plugin is to
  say to the token's issuer.
- Of the supply's ring: psi locked in fuel as a part of its own (no public
  figure says how much the billing service holds: it is in "liquid"), and
  psi's part of a psi/btc market (there is none yet). And the ring for
  somebody who is not signed in: the wallet's plugin says a token's public
  details to a signed-in person only.
- The sentence a view says after a press ("Paid in.") is each view's own,
  the same six in both: the plugin should say it.
- Back does not step between the page's sections (see "The page": no
  entry of the frame's own is made). It can when Home no longer covers a
  frame that WebKit reports loaded on a step back.
- The page was walked in Chromium and in Playwright's WebKit, not in
  Safari itself, and with a passkey made by the walk, not the browser's.
- The day's btc going into a psi/btc market on Ex with matching psi (waits
  for Ex's `inProportion`).
- The miners' contracts (`minebtc`, `minewasm`) and the producers' own.
- A live query for another app's plugin; the `Mutation` and `Subscription`
  roots (intents are methods); prepared reads of the node (the plugin asks
  the query service in GraphQL text).
- `bid` always moves the whole amount in from the person's balance: psi
  already held there is not used first.
- `me.bonds` looks at the first 64 bonds by maturity that have a token
  (`me.moreBonds` says when psi has made more); the wallet is asked about
  at most 100 tokens at once.
- In no default set of packages: a chain has psi when somebody installs
  `Psi`.
- A scenario for the client-state audit's dynamic checks (D1 to D10). The
  harness asks a plugin through a method that takes a compiled query and
  returns the answer's bytes; this plugin answers by `live` only, as the
  other live-query plugins do, and none of them has a scenario. The static
  checks pass (S1, S3, S4, S5; the largest UI event is 72 bytes).

## Known

- `me.held` goes stale in the terminal host (seen 2026-12-19 on the tree
  of PR 2669): after a change of what is held, the wallet's plugin reads
  the node again and is answered as of before the change, so its live
  `heldBy` says the old amount until the next change. The fault is on the
  wallet's or the host's side of the read, not here; nothing here works
  around it. On the wallet's later tree (`f096df3ee5`, the same day) the
  same steps read right each time, with this plugin unchanged: it goes
  when this branch's base has that work.

## Build, test, install

```sh
# Chain tests of the service, with the real token service (the Tokens
# package is taken from the installed packages, PSIBASE_DATADIR):
cargo psibase test --manifest-path packages/user/Psi/service/Cargo.toml

# The plugin's tests with a played host. From the TOP of the tree: under
# packages/ cargo builds for wasm.
cargo test -r --manifest-path packages/user/Cargo.toml \
    -p psi-client-plugin -p psi-client-api -p psi-core -p psi-cli-view
# (PSIO_WRITE_FIXTURES=1 with `--test schema` writes api/schema.bin and schema.graphql again;
#  with `--test live the_pages_queries` it writes the page's recorded bytes, ui/src/fixtures.)

# The page: its queries prepared and the page built (`ninja Psi_js` does both), then its
# tests on the bytes the plugin's test recorded. Node 22.
ninja -C <build> Psi_js
(cd packages/user/Psi/ui && yarn vitest run)

# The package: the two services and the site (page, plugin, listing),
# installed in place. The cmake build does every step (`ninja Psi`); by
# hand, the page is built as above (the package takes `ui/dist`), and the
# plugin and the terminal view are built and put where the package takes
# them from:
(cd packages/user && cargo build -r --target wasm32-wasip1 -p psi-client-plugin)
(cd packages/user && cargo build -r --target wasm32-unknown-unknown -p psi-cli-view)
mkdir -p packages/user/Psi/client-plugin/dist/client packages/user/Psi/client-plugin/dist/cli
cp <target>/wasm32-wasip1/release/psi_client_plugin.wasm packages/user/Psi/client-plugin/dist/client/client-plugin.wasm
cp <target>/wasm32-unknown-unknown/release/psi_cli_view.wasm packages/user/Psi/client-plugin/dist/cli/cli.wasm
cargo psibase package --manifest-path packages/user/Psi/Cargo.toml
psibase install --reinstall <target>/wasm32-wasip1/release/packages/Psi.psi
```

The chain tests pack the package too, so they need `ui/dist` and
`client-plugin/dist` as well. In the cmake build they are `rs-test-Psi`,
the plugin's and the terminal view's are `Psi-client-tests`, and the
page's are `Psi-ui-tests`.

The walk of the page beside the terminal view, on a running chain (its
head says what it needs: the chain's host and CA, and a `clpsi`). It signs
up an account of its own and pays in with the psi the network gives a new
account:

```sh
node packages/user/Psi/ui/e2e/live.mjs <https-port>
```

Once installed, psi itself starts it (`start`, then `setBtc`); nothing runs
before. Where the token's whole supply is issued already (Genesis does so
today), psi can issue none: what it pays then comes out of the reserves or
fails, so the reserves are given psi first (a transfer to `psi`, then
`count`).

**Installing where Genesis made psi.** On a chain that the Genesis package
booted, the account `psi` has one file in `sites`, `/token/terms.txt`: the
issuer's text Genesis stored for the terms page, which says psi has no
contract. `psibase install Psi` refuses while it is there (a site in Files
is not installed over rows of `sites`), so psi removes it first:

```sh
echo '[{"sender":"psi","service":"sites","method":"remove","data":{"path":"/token/terms.txt"}}]' | psibase push -
```

**On a test chain, one script.** `tools/landing/psi-setup.sh <build-dir>
<chain-dir>` does all of it on a chain that `tools/page-load/boot-chain.sh`
made: fuel for psi, that file removed, the package installed, psi started
on a test calendar (a closing every 10 minutes, a day of 60), the reserves
given and counted, the producers' budget line. The walk (`ui/e2e/live.mjs`)
needs nothing else of the chain. It can be run again; what is done is left
as it is. Its values are a test's: it is not how a network's psi is started.

The terms pages do not need it: the query service gives the page psi's own
text from `terms/` (`query-service/src/terms.rs`, said plainly: a heading
is a paragraph of its own, a point a line with a bullet). The two files
keep to four forms of Markdown, which is all either reader knows: `#`,
`##` and `###` headings, a paragraph on one line, `- ` points and
`**bold**`. Of that text, section 1 of `psi.md`, About PSI, is the
issuer's own summary (its four paragraphs, each under a heading added
here); the rest of `psi.md` and all of `bond.md` were written with this
package from what the service does, and the issuer has not read them yet.

A stored table takes a new field only at its end, and only optional
(`LineTable.carried`): the chain refuses any other change of a row.

**A walk in the terminal host.** `clpsi call psi live` takes a query as its
prepared bytes; `client-plugin/examples/pql.rs` makes them and reads an
answer:

```sh
pql request '{ totals { reserves } }'              # hex, for: clpsi call psi live '{"query":"<hex>"}'
pql read    '{ totals { reserves } }' <answer hex>  # JSON
```

`clpsi session psi --yes` keeps one plugin open across calls. A payment the
wallet has no permission for is answered `needs-user` with the request's
id; the person allows it in the wallet (`clpsi call tokens decide`), and the
intent is sent again.
