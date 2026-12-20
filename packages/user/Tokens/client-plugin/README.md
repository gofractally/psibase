# tokens client plugin (`/client/client-plugin.wasm`)

The token wallet's client side: the user's holdings as tables kept current
by the service's events, the reads a view shows, the commands a user gives.
The same bytes under any client; today `clpsi` hosts it. A view (see
`../cli-view`) draws and asks, and holds no logic.

It is a plain wasm module on `psibase_client_plugin` (`rust/`), written the
way a service is: tables, `async` methods, events.

| Where | What |
|---|---|
| `api/` (`tokens-client-api`) | the interface: methods, events, their records. What a view links; no dependency on the chain's crates |
| `src/state.rs` | the tables (`Token`, `Balance`, `Waiting`, `Held`, `Sync`, `Request` transient; `Watched` persistent) and the task that keeps them current |
| `src/plugin.rs` | the methods: reads from the tables (or the node, for what is not kept), commands (one transaction each) |
| `src/pages.rs` | the cursor of a list past the tables: the tables hold each list as far as the plugin's view does (the subscription's first page, kept current by events); what is after it is read with `host.query` from the service's same connections, a page at a time at a block (`logic::list_page_query` / `list_page_from_json`), starting after the last key the view holds (`logic::held_through`: no query to learn where), ONE query a call, and is not kept or folded with events. Such a cursor is `n:<list>:<the service's cursor>`; such a list is read forward only. `summary()` says `more_*` where the counts are of a first page |
| `../plugin/src/logic.rs`, `errors.rs` | **reused by path, unedited**: the query text, parsing the answers, folding events into a `View`, the wallet's lines, history |
| `error-enum-shim/` | lets `errors.rs` compile here: it derives `psibase_plugin::ErrorEnum` on wasm, which belongs to the component model. This crate is named `psibase_plugin` in `Cargo.toml` and its derive adds nothing |

## How it stays current

`login` (the broker's first message) starts one task. It sends the wallet
query with `host::subscribe`: the node answers at a block and follows with
the service's events from the next block. `logic::view_from_snapshot` and
`logic::apply_bodies` fold them into a `View`; after each step the view is
written out as rows, compared with what the tables hold, and what changed
is written in one batch and told to the views (`balance_changed`,
`escrow_changed`, `token_changed`, then `synced(block)`). When the
subscription ends (the connection dropped, a fork, the node could not keep
up) it says `stale(reason)` and subscribes again; the host answers when the
node is reachable. Nothing polls.

Every list is a connection (`Page` in, `Connection<T>` out, at most 100
rows): `balances`, `waiting`, `held_for_me`, `issued_tokens`, `history`,
`requests`, `permissions`. `summary()` is the small rest: who, as of which
block, live or not, how many of what.

`history` asks the node (it is not kept). Its answer names the block it was
read at (`headBlock`); the page is asked again while that is older than the
block the tables have reached, so a view never shows a balance that has
moved beside a history that has not.

A command (`send`, `accept`, `decline`, `cancel`, `withdraw`, `deposit`,
`burn`, `set_token_state`) records a `Request`, submits one transaction of
one action of this service (`host::transaction()`), and replies when it was
applied or failed; `request_changed` says each step. Only the wallet's own
views may give them.

## Live queries: what the wallet's own page reads

The wallet's page reads through LIVE QUERIES (gofractally/psibase#2583), not
by calling the reads below one by one and again after each event. The plugin
is of contract 2 and has one method for it, `live(query)`: `query` is the
bytes of a query prepared against the schema the plugin publishes
(`api/schema.bin`; the same as text, with each field's description, is
`api/schema.graphql`), and it is answered at once and again whenever its
answer changed, for as long as the view keeps it open. `src/live.rs` says how:
each field of the schema's root is one of the plugin's own reads, made when a
query first selects it and again only when what it says may have changed:

- something of the chain or of the user's settings was said to have changed
  (an event of the service, a decision made on this device, the user's own
  command once it is APPLIED): every read of an open query is made again;
- the wallet took a movement that names the user: the newest page of a
  history is read again (and only then); a page after an entry, never;
- a block went by, or only the liveness changed: nothing is read; an answer
  that is the same as the last is not sent again.

A field of the user's lists is null until the wallet's own first answer has
come (`liveness.state` then says `starting`). A field that could not be read
fails by itself, in the plugin's words, and is tried again; the query stays
open. A history entry's cursor is its number (the transfer's sequence
number), typed.

A live query is opened by the wallet's own view or by another app's plugin
(`live` is of the class `Live`); what each field answers, and whom, is the
field's own rule, which is the rule of the call it is made of
(`tests/live_apps.rs`). For another app's plugin: `heldBy(tokens)` (the rows
whose trustee is the app that asks, by the broker's stamp; no grant, as
`held_by_app`), `userBalances(tokens)` and `acceptances` (the person's own:
its own page and the read grant, as `balance_of_user` and `acceptances`),
`tokens(ids)` (public). Every other field is the wallet's own view's and
fails for anybody else.
The page's queries are `ui/src/queries/*.graphql`, prepared by its build
(`psibase_page_queries` in `web-apps.cmake`); `tests/live.rs` holds the
behaviour, `tests/schema.rs` the two schema files, and
`tests/page_queries.rs` the request and answer bytes the page's own tests
read (`ui/src/fixtures`; `PSIO_WRITE_FIXTURES=1` writes all of them again).

Still read by a call, on the Issue page, when the issuer presses for it:
`holders`, `holder`, `token_history`. The terminal view (`cli-view`) and the
approval page (`ui/src/approve`) are as they were: calls and the plugin's
events.

### The person's own list of their tokens (`tokenList`, `ownNames`)

gofractally/psibase#2848, stage A. The list of the user's tokens is the
person's to arrange, and what they made of it is the plugin's to keep and
to answer (`src/own_list.rs`); the page draws the answer and has no order,
no name and no rule of its own.

- `tokenList(search)`: the tokens of `figures`, IN THE PERSON'S ORDER (a
  token they gave no place comes after those they did, by its number), each
  under THE NAME THEY GAVE IT (`own_name`; the unique name, `token_name`, is
  always there beside it: a name a person typed never stands for the token),
  with A FIGURE ONLY FOR WHAT IS NOT ZERO, in one group or, where they asked
  for that, IN A GROUP FOR EACH ISSUER (in the person's order of the issuers;
  `folded`: the person folded the group away, and a view draws none of its
  tokens). There is no count of the tokens. `searchable`: the list has more
  than 8 tokens, and only then does `search` narrow it: to the tokens whose
  own name, or unique name AS IT IS SHOWN, holds what was typed, and to the
  tokens of the issuer whose name is exactly what was typed, compared BY THE
  ACCOUNT'S NUMBER (so a hashed issuer the host gave no spelling for is found
  by its name). While a search is answered no group is folded and the answer
  says that it is what a search found (`searched`): A VIEW OFFERS NO FOLD ON
  IT, since a fold pressed there would be kept unseen and found when the
  search is cleared. Where nothing is found `no_match` says so. A token
  whose issuer does not read as an account fails the list, naming the
  token: it is never put in a group under a guess.
- `ownNames(tokens)`: the person's own name for each token asked about (at
  most 100), in the order asked; empty where they gave none.
- `name_token(token, name)`, `move_token(token, beside, after)`,
  `move_issuer(issuer, down)`, `group_by_issuer(on)`,
  `fold_issuer(issuer, folded)`: what the person does to their list. A token
  is moved among the tokens listed, an issuer among the issuers of those.

A NAME is one line of at most 24 characters, with no character that is not
shown and none that turns the text around it (a zero-width space, a mark of
direction: refused; a joiner inside an emoji or a script that needs one
passes). It is given only to a token there is (a token the wallet holds
needs no read; for another number the node is asked for the token once),
and an empty name takes one away from any number, with no read.

NAMES ARE NOT TAKEN AWAY WHEN A TOKEN LEAVES THE LIST: a token that comes
back is under its name again. A person may keep 500. The 501st takes the
place of the OLDEST name of a token that is not in their list now, so the
names of tokens long gone never stand in the way and nobody has to find
them; only where all 500 are of tokens in the list is the person told to
take one away, and each of those is in the list to be found.

THE ORDER keeps a place for at most 1000 tokens and 1000 issuers. A token
that leaves the list keeps its place between the two it stood between, and
comes back there. Past 1000 the places of tokens that are not listed now are
given up, the last first; a listed token's never. Each answer looks the
places up in one map made of the kept order once (100 rows at most, 1000
places at most).

All of it is the wallet's own view's (`OwnView`) and a signed-in person's;
another app's plugin is told nothing of it and changes nothing of it. NONE
OF IT IS A TRANSACTION AND NONE OF IT IS ON THE CHAIN: it is one row an
account (`OwnList`, keyed by the account's NUMBER) in the plugin's kept
tables, which the host stores on this device; never in the page's own
storage. A change is told to the open queries at once (`announce_own_list`):
they read the kept row again and nothing else, and a block or an event of
the chain never reads the kept row. The row is written only if it is still
what was read (two pages changing it at one moment: the later change is made
again on top of the earlier, four times at most, then the person is told).

ONE INSTANCE, ONE ACCOUNT. An instance of the plugin has one user for its
whole life: a browser's host is one shared worker for each network and
user (`Supervisor/ui/src/host/frame.ts:404`, `acting.ts:147`), a broker is
for one user (`rust/psibase_broker/src/broker.rs:608`), and the sign-in is
an instance's first message (`rust/psibase_client_plugin/src/rt.rs:694`);
gofractally/psibase#2849 found the same for Chat. The list does not lean on
it: what a query read of the kept row is held under the NUMBER of the
account it was read for (`live::Need::OwnList`), so a row read for one
account is never what another's query is answered from. Two instances for
ONE account exist only where a browser has no shared worker (each tab then
hosts its own, `frame.ts:362`) and beside a terminal session, whose kept
tables are a file of its own (`rust/clpsi/src/driver.rs:3793`), apart from
the browser's: a change made in one is shown by the other when it next
reads the row (a list opened, or its own next change), not at once.

`tests/own_list.rs` holds all of the above, with a hashed issuer the host
spells, one it does not, and a readable one.

## A token's coin, and an app's names for its accounts (gofractally/psibase#2848)

A token is shown as a coin with two sides, which its ISSUER'S client plugin
draws, and what an app calls an account it keeps for a person ("Auction
account") is the app's to say. Both are forms of the shared crate
(`psibase_client_plugin::coin`, `::account_kinds`: each module's head is its
rule); `src/coins.rs` is the wallet's side, and its head is the rule here.

WHO IS ASKED. A plugin that is called runs as the person who is signed in,
so asking tells the asked app, on this device, that this person's wallet
showed its token. Only an issuer the person has ACCEPTED A TOKEN OF is asked
anything: for a coin of its tokens that are in the person's list, and for
its kinds where it keeps a row of the token for the person. Nobody else:
not an app that holds a row for the person (anybody can open one), not the
issuer of a token a link names, nobody for a visitor. What follows from it:
somebody who sends a person a token of an issuer they ALREADY accepted has
that issuer asked for one more of its own tokens; nobody can have a NEW
issuer asked. What is passed is the token's number and its name (a coin),
or nothing (kinds).

ONCE, AND KEPT ON THE DEVICE. A coin is one row a side and size
(`KeptCoin`, by the account's NUMBER and the issuer's), an app's kinds one
row (`KeptKinds`); at most 200 coins an account (`CoinShelf` lists them,
the oldest first, and the oldest is given up). What is kept is not asked
again; what failed is not asked again while the plugin runs; `redraw_coin`
forgets one token's coins. No clock anywhere. A list never waits for a
coin: the live field `coins(tokens, side, detail)` is answered at once from
what is had and again when a coin comes.

WHAT COMES BACK IS UNTRUSTED. A drawing is one SVG document held to the
form's allow list, refused whole where it does not pass, checked again
when it is read from the device, and shown by a view ONLY as an image, in
a box whose size is the view's, beside the token's name in the wallet's
own words. A coin may also be "half of each of two other tokens' coins"
(a share of a pool): each half is had under the same rule as any coin, a
half whose own coin is halves is not followed, and the cut and the rim are
the wallet's.

A ROW'S NAME. An escrow an app keeps is "Holding" (with its tag's number
where it has one), or what the token's issuer calls that kind of account;
the type's number is the row's last mark and no longer in its name.

THE PAGE (`ui/src/components/coin.tsx`, the rules between `coin:begin` and
`coin:end` of `ui/src/wallet.css`). A coin is in every row of the list, at
the head of a token's screen, and at the head of an issuer's group (the
issuer's mark: the back of its token of the lowest number). A press on a
row's coin turns it where it is to its issuer's side; the back is asked
for when a coin is first turned, never before. The coin at the head of a
token's screen opens it large, where it turns, says who issued it, links
to the issuer's own page for the token (its terms address), and has "Draw
again" (`redraw_coin`). A turned coin shows its front again after 7
seconds (`BACK_MS`): a matter of what is on screen, and nothing is read,
asked or kept because that time passed; for a person who asked for less
motion it changes side with no turn. Where the issuer's plugin drew
nothing the front is the token's uploaded icon or its lettered disc, and
the back the wallet's own disc of the issuer. The page's tests:
`ui/src/components/coin.test.tsx` (a drawing is the `src` of an image and
never markup), `ui/e2e/coin-guard.mjs` (in Chromium and in Playwright's
WebKit: such an image runs nothing, asks for nothing, and moves nothing
around the wallet's box; with the two cases that show the walk would see
it), `ui/e2e/coins.mjs` (the page on a chain with psi).

`tests/coins.rs` holds all of the above; `tests/groups.rs` and
`tests/words.rs` the row's name and mark.

## Who may call what

Every method answers one class of caller (`src/callers.rs`: the table
`CALLERS`, one line a method), by the broker's two stamps on the message:
`host::sender()` (who sent it) and `host::origin()` (the app whose view
began the chain of messages). The dispatcher holds each message to its
method's class before the arguments are read; everybody else gets the
failure `not-the-caller`, and nothing is read, written or asked.

| class | the stamps | methods |
|---|---|---|
| `OwnView` | sender `tokens/view` AND origin `tokens` | every command, every setting, every read of what the account holds, did or decided; what the person makes of their own list (`name_token`, `move_token`, `move_issuer`, `group_by_issuer`, `fold_issuer`) |
| `OtherApp` | sender another app's plugin AND origin that same app | the read grant and its reads, `pay`, `my_permission`, `give_up`, `request_permission`, `request_payment`, `accept_into`, `cancel_request`; `card` (the landing page); `refuel` (the resource app). Each then goes by its own rule: the grant, a question to the person, the named app |
| `OwnData` | sender another app's plugin; the origin is not asked | `held_by_app` (what the asking app holds for the signed-in account in a token), `first_fuel` (the resource app: the first movement into the fuel it holds). Only addresses the SENDER's own account is a party of, read with the sender as the key; no grant, no question |
| `Anyone` | any | `token`, `token_stats`, `find_token`, `to_units`, `to_decimal` |
| `Host` | sender `host` | `login` |

A plugin the wallet calls while it serves its own view (the Files app's,
profiles') runs on a chain that began in tokens: what it sends the wallet
is sent by it, so it is not the wallet's own view, and since the chain did
not begin in its own app it is not `OtherApp` either. It is answered what
is public, and what is its own (below). A method added to the interface
without a line in `CALLERS` is not answered, and `tests/callers.rs` fails.

### What an app reads without asking, and what needs the person's grant

- **Its own addresses: without asking.** An address has a trustee and a
  beneficiary. Where the asking app's own account is one of the two (what
  an exchange, a bridge or the resource app holds for the person), the
  app's service holds that row already, so the wallet tells it to the
  app's plugin with no grant and no question, whichever page began the
  chain of calls (the app's own, the landing page asking for a card,
  another app's). Which app asks is the broker's stamp, `host::sender()`,
  never an argument: `held_by_app(token, page)` takes no account, and the
  node is asked for the sender's rows alone. `first_fuel` is the same
  rule for one address (the fuel the resource app holds).
- **Anybody else's addresses: the person's grant.** The person's own
  balances, which tokens they accepted, what they created, what ANOTHER
  app holds for them: `request_read` and the reads under it
  (`../APP-READ-GRANT.md`), for the asking app's own page only.
- **Anything that moves funds or asks the person** (`refuel`,
  `request_payment`, `pay`, `accept_into`, `request_permission`): the
  asking app's own page only, as before.

A method of the class `OwnData` must read by the sender
(`callers::own_data_app()`), and must not take the account in an argument.

## Build

```sh
cd packages/user
cargo build --release -p tokens-client-plugin --target wasm32-wasip1
# -> <target>/wasm32-wasip1/release/tokens_client_plugin.wasm, served as /client/client-plugin.wasm
```

`wasm32-wasip1`, not `wasm32-unknown-unknown`: the `psibase` crate (for the
service's action packers, `tokens::Wrapper`) pulls `wasm-bindgen` imports
on the latter. The price is five imports of Rust's standard library
(`fd_write`, `environ_get`, `environ_sizes_get`, `clock_time_get`,
`proc_exit`), which a host satisfies with inert stand-ins. `rust/clpsi/dev-build.sh`
builds this, the view and `clpsi` together.

## Test

```sh
cd packages/user && cargo test -p tokens-client-plugin --target "$(rustc -vV | sed -n 's/host: //p')"   # native (the workspace builds for wasm by default): the plugin against a scripted host
rust/clpsi/tests/wallet_test.py                              # against a real node, through clpsi
clpsi --dev tokens=<dir> describe tokens
clpsi --dev tokens=<dir> call tokens balances '{"page":{"first":10}}'
```

## The whole of it

Reads: `summary`, `balances`, `waiting`, `held_for_me`, `token`,
`token_stats`, `find_token` (a token by what a person types: what it is
called, "psi", "mybank.usd-savings", "alice.#3", or its number, "3", "#3";
letters in either case, read as small), `issued_tokens` (the tokens the user created and so issues,
for good; there is no NFT of a token and no ownership to accept),
`acceptance_state` (whether the user has accepted a token, and what its issuer
recorded for them; for the wallet's own views), `history`,
`permissions`, `requests`, `custody` (what a
custodian would do with the user's deposit under one of its types, and what
it holds for them there: one stamped read; the legacy plugin's
`queries.custody`, with the same query and the same reading of the answer,
`logic::custody_query` / `custody_from_json`; for the wallet's own view).
Commands: `send`,
`accept`, `decline`, `cancel`, `withdraw`, `deposit`, `deposit_for`, `burn`,
`set_token_state`, `accept_token`; the issuer's `create`, `create_with`,
`create_named`, `set_issuer_name`, `create_proxied`, `allow_holder`,
`deny_holder`, `forget_holder`, `mint`, `take`, `freeze`, `set_proxies`,
`give_up_proxy`, `cancel_token`, `sweep`, `set_flag`, `set_history`,
`set_icon`,
`remove_icon`; on this device `watch`, `allow`, `revoke`. For other apps'
plugins: `balances_of_user` and `request_permission` (each decided by the user
IN THE WALLET'S OWN VIEW: the request is a row of the persistent table `Asked`,
the caller is answered `needs-user`, the client brings the wallet's view
forward and the broker delivers the call again when `decide` was given; the
view's `decisions`, `request`, `decide`, `readers`, `forget_reader`), `request_payment`
(below), `pay`,
`my_permission`, `give_up`,
`to_units`, `to_decimal`, `accept_into`, `balance_of_user`, `issued_by_user`,
`acceptance` (whether the signed-in user has accepted the one token the app
names: "none", "accepted" or "rejected"; the user is not asked; `../TERMS-PAGE.md`).

`balance_of_user` and `issued_by_user` have NATIVE TESTS ONLY so far (`tests/wallet.rs`,
and the compile of `issued_by_user`: no second app calls it end to end yet).

### A payment another app asks for (`request_payment`)

The flow of `.claude/skills/psibase-app/SKILL.md`, "Asking another app for something", for a
movement of the user's tokens. The plugin does not know which host it runs under: what
differs between a terminal and a browser is in the views and the hosts.

`request_payment(tx, token, amount, from, to, memo, standing, back) -> bool`, for another
app's PLUGIN acting for that app's own page. The asker is the broker's stamps (`sender` =
the plugin's app, `asker` = the app whose view started it; the two are the same app, or the
call is refused `not-the-caller`), never an argument. `from` is the user's (all empty: their
balance; else an address whose beneficiary is the user); `to` any address; `standing`: "may
I do the like in future" with proposed limits (only when asker = sender); `back`: a PATH on
the asker's own origin (begins with one `/`, at most 512 characters; empty in a terminal),
so it cannot name another origin whatever the network's domain is. In this order:

1. This very request, decided since: approved → the approval is used up (a conditional
   erase) and the wallet adds ITS `transfer` to `tx`, answers `true`; declined → `false`,
   heard once. "This very request" = same sender, asker, user, token, units, from, to, memo
   and standing asked; `back` is not part of it.
2. A standing permission for (sender, token, `to`) covers it (asker = sender, from the
   user's balance, within the limits): counted as `pay` counts, the action added, `true`.
   `to` = the app's own balance is today's permission (`Standing`, shared with `pay`); any
   other destination has its own row (`StandingTo`).
3. Otherwise a row of `Asked` (`what: payment`, 15 minutes: `PAYMENT_WITHIN`, which also
   bounds an approval nobody came back for), `host::present("request", id)`, and the failure
   `needs-user: tokens <id>: ...` (the form the broker holds the caller's request for).
   At most 8 waiting per app and user (`MAX_WAITING`): the ninth is refused in words; rows
   that ran out leave when the app next asks. The same request asked again is the same row.

`request(id)` → `Requested { id, asker, sender, user, what, token, amount, units (digits in a
string), from, to (each {trustee, beneficiary, kind, tag, name}), memo, standing, made,
expires, state (pending | approved | declined), first_time, first_approved, back }`. `back`
is given only once decided. `standing` is what the asker PROPOSED while the request is
pending and what the USER GAVE once it is decided (the user's own limits, as the Permissions
list shows them; nothing if one payment was approved or the request declined: the row keeps
them as `given`, and what was asked stays as asked for the retry's match). `first_time` / `first_approved` come from the table `Approved`,
keyed (user, asker, sender, destination) and written ONLY by an approval, in the same write
as the decision. A decided request answers until its asker used it or it expired.

What the asking app's VIEW needs to send a browser to the wallet's page: the id (from the
`needs-user` failure: `Error::needed()`) and the user (`host::user()` of the asking plugin:
the same account the wallet's plugin recorded, since both serve the same page). The address
is the views' and the hosts' affair; the plugin gives no address.

### Requests another app made that the user decides

One persistent table (`Asked`), and what a view may show of it and nothing else:

| Method | Who | What |
|---|---|---|
| `decisions(page)` | the wallet's own view | the requests asked of the account the wallet is entered as |
| `request(id)` | the wallet's own view (stamped sender a view AND stamped origin tokens) | the record, of any kind (`Requested`, below). Everybody else: one refusal, the same words whatever the id |
| `decide(id, allow)` → `{back}` | the same | allow as asked, or decline; answers where to go back |
| `decide_standing(id, each, total, days)` → `{back}` | the same | the limits are the USER's, whatever was asked (what the app named is a proposal). A `permission` request: a permission for (asking app, token). A `payment` request: this payment as asked AND a permission for (asking app, token, that destination) |
| `payment_permissions(page)`, `revoke_payment(app, token, to)` | the wallet's own view | the permissions given on payment requests (each has `to`), and taking one back |
| `cancel_request(id)` | the plugin of the app that asked | withdraws its own waiting request (`overtaken`) |

An `Asking` says: `app` and `origin` (as the broker gave them when it was asked), `what`
(`permission`, `balances`, `payment`; `deposit` is a reserved name that nothing
records), `token_id` and `token` (its label), `each` / `total` / `days` as asked while it
waits (a proposal) and as the USER set them once a permission is allowed, `amount` (for a payment), `asked_of`, `asked_at`, `decide_by` (asked +
`DECIDE_WITHIN`, one day) and `status`: `waiting`, `allowed`, `declined`, `expired`,
`overtaken`. Nothing a view passes but the id is believed. A request is decided at most
once; the failures have kinds of their own (`decide_failure`): `decided`, `expired`,
`not-the-asker`. An id nothing can be shown or decided under here (never
asked, used, expired, withdrawn, asked of ANOTHER account, nobody signed in) is ONE failure,
the same sentence for all: `no-request: there is no such request to decide here`
(`api::NO_REQUEST`, `api::is_no_request`; a page tests the beginning `no-request: `). Nothing
says whose a request was. Every id is 128 random bits (32 hex digits) from the host's
randomness (`random_get` of WASI, which both hosts give a wasm32-wasip1 module); it says
nothing of who asked or when. The event `decisions_changed`
comes when a request appears or changes state (also when it is found expired), so a
screen left open says "decided elsewhere". A decided `balances` request is taken off the
record at once (the answer is in `readers`); a decided `permission` request stays until
its asker has heard it. Each rule has a native test in `tests/wallet.rs`.

What is another service's is done by that service's plugin. The one such
command is `set_icon`: the image goes into the content store through the
Files app's plugin (`ipfs.apps`: `app_usage`; `app_request` where the user
has not yet let the wallet keep files for them, which ends the call
`needs-user` until they answer in the Files app's own page; `app_write` of
`icons/<token>`, which is `apps/tokens/icons/<token>` among the user's
files, in place of the image stored there before), and then this plugin
sends its own one action, `setIcon(token, the 36 bytes of the stored file's
content id)`. Two transactions: the Files app's, then this one. The Files
app's plugin has no way to add its write to another plugin's transaction,
so the wallet refuses first what it can know (the user is not the token's
issuer; the token is cancelled; the image is no PNG, JPEG or WebP, is empty
or over 32 KiB), and where `setIcon` is then not applied it puts the user's
files back as they were: the image taken out again, or the image that was
there before written back (an outcome that is not known leaves the image).
The token service holds the size too, by what the store says of the file;
it does not know the type. `remove_icon` is `removeIcon(token)`, and once
that is applied the image is taken out of the user's files as well, where
the file there is still that image. If the user deletes the file of an icon
that is set, the token shows no icon. A page asks for an icon through its own host, at
`/proxy/ipfs/ipfs/<content id text>` (anything outside a page reads it
from the Files app's host, `https://ipfs.<network>/ipfs/<content id
text>`); `TokenInfo.icon` is the handle's bytes, empty for none.

### How a token is called and named

`TokenInfo` has `name` (the name the issuer gave it, as text; empty for
none) and `label` (what the token is called: its name alone where that is
its issuer's account name, `psi`; else `issuer.name`,
`mybank.usd-savings`; and `issuer.#number`, `alice.#3`, while its issuer
has not named it). Every sentence, row and form names a token by its
label; `UserBalance.label` is the same for another app. `find_token` and
every token field of a form take a label or a number. There is no symbol.

The issuer names a token with `create_named(name, precision, max_issued,
issuer_sees_all, may_proxy)` (`createNamed`) or, for a token created
without a name, `set_issuer_name(token, name)` (`setName`): once, never
changed. `name` is what a person typed; the plugin puts it in small
letters and makes the 64-bit code the service takes. Its two refusals:
`A token's name is 1 to 18 letters, digits and hyphens, starting with a
letter, with no two hyphens together.` and `That name is too long to
store: a name is kept in 64 bits, and this one needs more. Try a shorter
one.` (The service itself refuses only the number 0.)

A standing permission (`standing.rs` of the legacy plugin, reused unedited)
is a row of the persistent table `Standing`, on this device and nowhere
else. `pay` counts a payment before it is sent (conditionally on what it
read, so two at once cannot both count from the same total) and submits it
with `submit_under`: nobody is asked, the permission is the check.

THE ROW IS THE PERMISSION, ALL OF IT. The plugin writes it on a request the
wallet's OWN view started (`allow`, or `decide` / `decide_standing` of a
request an app made), removes it when it is taken back or given up
(`revoke`, `revoke_payment`, `give_up`), and decides from it each time an app
asks to be paid. No host is told of a permission and no host keeps a record
of one: a host signs a payment under one on this plugin's word (`submit_under`,
or `add_allowed(.., Standing)` in a shared transaction), with the wallet
entered as the same user. A permission is never removed for running out: what
was taken stops counting when its days have passed. A host keeps the wallet's
persistent tables for itself, so a permission is given on each device and
client where it is to be used. Tests: `tests/standing_rows.rs`,
`tests/payment.rs`.

`sync` is `starting`, `live`, `answered` (read at a block; the node sends
no events now; still shown) or `stale`. A failed `Request` has its kind.

## Display-ready answers: the same words in every view

A view (the page, the terminal) draws and sends commands; what the wallet
SAYS is answered here, so that no view computes a word. Pure functions in
`src/show.rs` (amounts, sentences, rows, liveness, receipts, links) and
`src/ticket.rs` (forms); `src/plugin.rs` gathers what they are said from.

| Method | Answers |
|---|---|
| `home()` | the head of the first screen: "3 tokens", what waits, the newest transfer to decide, the liveness line |
| `groups(token, fuel, rows)` | ONE TOKEN'S BALANCES IN THREE GROUPS (gofractally/psibase#2404): YOURS (the balance; the user's own sub-accounts as rows, the total on its line), HELD FOR YOU (the user is the beneficiary: each row's trustee), HELD BY YOU FOR OTHERS (the user is the trustee: each row's beneficiary). A row: the other account, its name, its figure, what its terms let THIS user do (`actions`, as drafts) or the words for who may move it (`note`), its sentences (`detail`), its terms as marks, and a step away (`more`) the user's standing order and the issuer's freeze and take. See "A token's three groups" below |
| `figures(fuel, page)` | the list of the user's tokens, each with the same three figures (yours, held for you, held by you) under their labels, and what waits to be claimed of a token not accepted |
| `accounts(token, page)` | the user's accounts in groups (their own: each balance, then its sub-accounts; then keeper by keeper), each with `shown` (texts, actions) and its fixed route `/token/<id>/<trustee>/<type>[/<tag>]` |
| `waiting_rows(page, from_now_on)` | the transfers that wait, with their words and actions |
| `activity(token, address, page)` | movements as sentences, of every token or one, of everything or one account; nothing else is left out (a movement of the user's fuel is a row as any other) |
| `form(draft)` | what a command asks: fields (label, unit, value, placeholder, problem, choices, `fixed`), note, caution, problem, the button's words, `ready`; for a draft a link fixed, what is asked (`asks`) and the word of the button that does not do it (`decline`) |
| `place(draft)` | does it: the form's refusal, or the existing command of that kind; a `Receipt` with `text` |
| `amount_typed(text, token)` | an amount as typed: ".1" is "0.1", a comma only groups thousands; THE one refusal |
| `link(route, query, root)`, `link_to(draft)`, `link_back(back, status)` | the wallet's addresses, which are the page's routes: `/`, `/send`, `/receive`, `/request`, `/invoice`, `/deposit`, `/withdraw`, `/permission-request`, `/history`, `/token/<id>` (by number; by what the token is called it is `/token?token=<label>`, never in the path), `/settings`, `/issuer`; and the return-address rule |
| `liveness()`, event `liveness_changed` | head block, when heard, live / silent / ended / snapshot, in words |

- An account inside a sentence is written `@name`, and the record lists
  those names (`names`): a view marks exactly those. A memo is a member of
  its own, shown as written, never searched for names.
- Every command's `Receipt` has `text`: "Sent 5.0000 psi to @bob: applied
  in block 12".
- Nothing new is remembered. `Draft.from_now_on` (off unless a view sets
  it) is the one way a form or row offers "Always accept <token>"; the
  standing-permission methods are as they were, and no form offers one
  unasked.
- A LINK THAT ASKS FOR A PAYMENT IS NOT AN ORDINARY FORM. `link` answers
  an invoice, a permission request, a deposit and a withdrawal with a
  draft whose `fixed` names the members the user does not edit (an
  invoice: who is paid, how much, which token, the memo; a permission
  request: the app, the token, the three limits; a keeper's link: the
  keeper, the type, the token, and that there is no memo or tag: the
  AMOUNT stays the user's there, as on the page). `form(draft)` marks
  those fields `fixed`, and says the request's words: `asks` ("@storeapp
  asks you to pay. Nothing is sent until you press Pay."), `action` ("Pay
  12.5000 psi"), `decline` ("Decline"). A view shows what is asked and
  the two buttons. `place` does not enforce `fixed`: the views are the
  wallet's own, and what is placed is what the user saw.
- NOTHING OF A RETURN ADDRESS THAT IS REFUSED IS ANSWERED. `Linked` says
  that one was named and is not followed (`back_refused`) and what to say
  of it (`back_note`, which names the account the link is of and nothing
  the link's author wrote); the address itself is in no record.
- A `send` that names no token is of NONE, unless the user holds exactly
  one (`ticket::token_chosen`). No other form has a token of its own.
- **A token's three groups** (`show::groups`, a function of the rows
  read; `plugin.rs` reads both of the service's lists within the token at
  a block, the user's standing with the token where its own balance has
  no row, what the senders of its waiting payments wrote, and for a token
  whose issuer keeps its balances the issuer's answer). A row's NAME is
  what the address is for: `Fuel`; a payment that waits is
  `<what its sender wrote, cut to 18 characters> · waiting`, or
  `Payment · waiting`; any other escrow is `Holding`, with its tag's
  number where it has a tag (`Holding 3`); a sub-account is its name.
  The type an app gave an escrow is not in the name: it is the last of
  the row's marks (`Account type 16`). Where the escrow's keeper is the
  token's ISSUER, the user accepted the token, and the issuer's client
  plugin says what it calls that kind of account (the form
  `account_kinds`: `Auction account`), the row is called that in place
  of `Holding` (`coins.rs`: who is asked, once, and what is kept). A row's
  ACTIONS are drafts, done as any (`form`, `place`): `Claim`, `Accept
  <token>'s terms to claim` (the acceptance and the claim, one
  transaction: its form says whose terms), `Send back`, `Take back`,
  `Withdraw` (all of it, at once), `Withdraw part`, `Deposit more`, `Add
  fuel`, a sub-account's `Put in` / `Take out`. Where the user may not
  move it the row says who may (`only @vserver moves it`); a frozen row
  and a cancelled token offer nothing and say so. FUEL: where a view
  passes on what the billing service's plugin told it (`FuelSaid`: the
  credit, which the token service knows nothing of, and what waits in the
  escrow) the row's figure is both and its sentence says each; where no
  view was told, the figure is the escrow's and the sentence says that
  the credit is not in it. The wallet's plugin asks the billing service
  nothing itself (that plugin answers its own view only).
- `tests/view-cases.json` is MADE by `tests/view_cases.rs` from these
  functions (`TOKENS_WRITE_VIEW_CASES=1` writes it; every run holds it
  byte for byte). Every view's tests draw every case and must show every
  text of its `says`. Two more lists a case may have: `says_among_tokens`
  (the token's name: required only where rows of several tokens are
  listed together; a screen of one token shows the figure alone:
  `Shown.figure`, `ActivityRow.figure`) and `not_held_yet` (texts the
  plugin answers whose words are still to be chosen: a balance's second
  line, what stands under "Kept by @x"; no view's test requires them).
  The liveness is held by its LABEL ("Live"); the long line (`text`) is a
  view's choice. `groups` and `figures` are the cases of a token's three
  groups and of its row in the list, from the same states as the unit
  tests (`tests/group_cases`, `tests/groups.rs`); a case of `groups` also
  has `says_when_open`, by a row's key: what a view shows of that row once
  it is opened (the page) or selected (the terminal).

## Not built yet

- Paging toward the node for balances and escrows (the service's root
  connections are landing separately): the plugin pages over what the
  subscription's answer holds. `history` is paged by the service.
- The terminal view has no screens for what the token's issuer's contract
  runs (`set_proxies`, `give_up_proxy`, `create_proxied`), for cancelling
  (`cancel_token`) or for removing a cancelled token (`sweep`): the
  commands are in this plugin and the wallet's pages use them. `sweep`
  here names rows and holder records; offers are swept through the
  service's own action.
- The native tests (`tests/wallet.rs`) cover what was there before; the
  rest is covered against a node by `rust/clpsi/tests/wallet_test.py`.
- The person's own list (`tokenList`): the terminal view does not draw it
  yet; it lists the tokens with their three figures (`figures`), in the
  order of their numbers, under their unique names, and `home()` still
  counts them for it.

## Every action of the service, and where it is

The service's write actions are `create`, `createWith`, `createNamed`, `mint`,
`burn`, `transfer`, `freeze`, `setOrder`, `setState`, `setOffer`, `accept`,
`allowHolder`, `denyHolder`, `forgetHolder`, `setTokenConf`, `setProxies`,
`giveUpProxy`, `cancel`, `sweep`, `setIcon`, `removeIcon`, `setName`
(`init` is the service's own; the base actions and `issuerEvent` are an
issuer's service's). Everything a user does with tokens is one of
them; most are `transfer` between two addresses.

| Service action | Client plugin method | Terminal screen / key | Tested in `wallet_test.py` |
|---|---|---|---|
| `transfer` balance to balance | `send` | Balances `s`, `:send` | M3, C5 |
| `transfer` out of a waiting transfer, to oneself (receiver) | `accept` | Waiting `a` | M3, C5 |
| `transfer` of a waiting transfer back to its sender (receiver) | `decline` | Waiting `d` | M3, C5 |
| `transfer` of a waiting transfer back to oneself (sender): CANCEL | `cancel` | Waiting `c` | M3, C5 |
| `transfer` into what a custodian holds for one | `deposit`, `deposit_for`; for apps `request_payment` into their holding; for fuel `refuel` | token details `d`, `:deposit` | C4, C11 |
| `transfer` out of what a custodian holds for one | `withdraw` | token details `w` | C4 |
| `transfer` under a standing permission | `pay` (another app's plugin) | (the app's) | C4 permissions |
| `transfer` to / from / between one's own sub-accounts | `create_sub_account`, `sub_deposit`, `sub_withdraw`, `sub_move` | Sub-accounts `n` `d` `w` `m` | C13 |
| (read) one's sub-accounts: of all tokens, from what is held for one; of ONE token, the service's `mine(user, tokenId, trustee: user)` | `sub_accounts`; `sub_accounts_of(token, page)` | Sub-accounts (all tokens) | C13 |
| `setOffer` | `set_offer`; `create_sub_account` (with the first deposit) | `:offer`; Sub-accounts `n` | C13 |
| `burn` | `burn` | token details `b` | C4 |
| `setState` | `set_token_state` | token details `a` `k` `r` | M3 |
| `create` | `create` | Issuer `n` | C4 |
| `mint` | `mint` | Issuer `m` | C4 |
| `transfer` out of any address of one's own token, by the issuer's right (what was `recall`): destroyed, or into the issuer's balance | `take` | Issuer `r`, `t`; `:take`, `:takeback` | (not yet in `wallet_test.py`) |
| `freeze` | `freeze` | Issuer `z`, `v`; `:freeze`, `:unfreeze` | (not yet in `wallet_test.py`) |
| `setOrder` | `set_order` (place or withdraw one's standing order: a row's draft `order`); `set_up_escrow` (a trustee opens an escrow before it is funded) | a token's screen, on a row, by the key the screen says (the order); setting an escrow up: the page only | (not yet in `wallet_test.py`) |
| `transfer` between any two addresses, as the rule allows | `transfer` (a row's draft `between`: withdraw, take back, deposit, add fuel) | a token's screen, on a row, by the key the screen says | (not yet in `wallet_test.py`) |
| `setTokenConf` | `set_flag` (`unrecallable`, `unfreezable`, `uncancellable`: `setTokenConf(token, the setting's bit: 1, 2 or 4)`; none is ever turned off) | Issuer `f`; `:flag` | C4 |
| `setHistory` | `set_history` (the record of every transfer of a token whose issuer sees all, on or off); `create_with` and `create_named` turn it on in the creating action (settings 24) | (the page's Issue screen: "Keep a record from now on") | C4 (written, not yet run) |
| `setIcon`, `removeIcon` | `set_icon` (with the Files app's plugin), `remove_icon` | Issuer `i`, `x` | C4, C5 |
| `createNamed`, `setName` | `create_named`, `set_issuer_name` | `:create <name> <places> <most>`; (the page's Issue screen) | (not checked for this file) |
| `accept` | `accept_token`; `accept` of a first payment sends it first, in the same transaction | token details | (not yet in `wallet_test.py`) |
| `createWith` | `create_with` (the issuer sees all); `create_proxied` (the groups the issuer's contract may come to run) | Issuer `n`; (the page's Issue screen) | (not yet in `wallet_test.py`) |
| `setProxies`, `giveUpProxy` | `set_proxies`, `give_up_proxy`; `set_flag` with `approves-holders` / `open-to-all` (the accept group) | (the page's Issue screen); `:flag` | (not yet in `wallet_test.py`) |
| `cancel`, `sweep` | `cancel_token`, `sweep` | (the page's Issue and token screens) | (not yet in `wallet_test.py`) |
| `allowHolder`, `denyHolder`, `forgetHolder` | `allow_holder`, `deny_holder`, `forget_holder` | (the page's Issue screen) | (not yet in `wallet_test.py`) |

Reads: `summary`, `groups`, `figures`, `balances`, `waiting`, `held_for_me`, `sub_accounts`, `token`,
`token_stats`, `find_token`, `issued_tokens`, `acceptance`, `history`, `permissions`,
`requests`, `decisions`, `readers`; events `synced`, `stale`,
`answered`, `balance_changed`, `escrow_changed`, `token_changed`,
`request_changed`, `issued_changed`, `history_changed`, `permission_changed`,
`decisions_changed`, `notice`. All of these but the sub-account methods and
`set_offer` were in `tokens-client-api` before this table was written.

**Sub-accounts are our reading of the owner's request**, confirmed by the
tokens session against the service ("named sub-accounts became escrows"):
an amount the user sets apart under a name is an escrow `user.user.<type>.<tag>`.
The wallet uses two types of its own: 16, kept at 0 when emptied (offer:
partial + keep at zero), and 17, gone with its last unit (offer: partial);
neither is offered with auto-deposit, so nobody else can open one in the
user's name. THE NAME IS THE TAG (`api::tag_of_name` / `name_of_tag`): a name is
what a token's name is, 1 to 18 of `a`-`z`, `0`-`9` and `-`, a letter first, no two
hyphens together, and the tag is the name's 64-bit code
(`psio::compress_name::name_to_number`). What a person types is trimmed and
lower-cased first (`typed_name`: "Savings" is the account "savings"). Anything
else is refused in words: `a name here is 1 to 18 lower-case letters, digits and
hyphens, starting with a letter, with no two hyphens together (no capitals, spaces
or other characters)`, and for a name of that shape whose code needs more than 64
bits `that name is too long to store: a name is kept in 64 bits, and this one
needs more; try a shorter one`. No hash and nothing kept: the name is read back
from the tag on any device. A TAG IS SHOWN by one rule everywhere
(`tag_name(tag, kind, own_pocket)`, `tag_text(..)`, `Address::named_for(user)`):
nothing for 0; a name ONLY at the user's own sub-account (trustee and beneficiary
the user, type 16 or 17, the tag a name's code); every other tag (an exchange's
market, an escrow's ticket, a waiting transfer) as its number in decimal digits. A
sub-account whose tag is no name's code is listed by those digits (`named` false),
with the same row buttons. `tag_of_text` reads the same back (nothing, digits, or
a name). A tag TYPED in a form is read by `typed_tag(typed, kind, own_pocket)`: a
number anywhere, a word only at the user's own sub-account; anywhere else a word
is refused ("A tag here is a number. A word is only the name of one of your own
sub-accounts."), never turned into its number. The persistent table `SubName`
keeps, by tag, the type of a sub-account this device made, so that an emptied one
that is gone from the chain can be filled again. (It replaced a tag made of the
name's bytes, up to 16 of any text, and before that a hash of the name; neither is
looked for any more.) A kept sub-account that is empty stays: no action of the
service removes it. The service has no list of a user's own escrows alone:
`sub_accounts(page)` is what is held for the user, a page at a time, with the
others left out (pages can be sparse), and one sub-account is found by its
address with a one-row read (`sub_kind`, the service's `address(...)`); of
ONE token they are the service's `mine(user, tokenId, trustee: user)`
(`sub_accounts_of`).

**What a form's refusal on a balance rests on, and its limit.** A form refuses
on a balance only when the plugin has a BASIS (`state::basis`): its
subscription is live and was heard recently, its tables hold all that the
subscription brought, and that block is at or past the block of the user's own
last applied command; the sentence then names the block ("You have 1,204.5000
as of block 120."). With no basis there is no refusal and no sentence: the
command goes to the chain, whose refusal is the truth. The limit: that floor
knows only the commands that went through THIS instance of the plugin. What
the same user spent through another host (a terminal, another app's page where
each page has a host of its own) is covered only by its events arriving, which
"live and heard recently" makes likely and not certain. A form can therefore
let through a send the chain refuses; it cannot make the chain accept one.

## Proxied and cancelled tokens

A `TokenInfo` says what a token's issuer may route to its own contract
(`proxies` now, `may_proxy` ever; bits 1 transfers, 2 who may hold it, 4
set-up, 8 balances), whether it can be cancelled (`uncancellable`) and
whether it has been (`cancelled`: the time from which anyone may remove
what is left). Of any token with `may_proxy` not 0 a view says
`RUN_BY_ISSUER`: "this token is run by its issuer's contract; the network
guarantees only its interface". A deposit (`deposit`) states the terms of
the escrow as read just before (the transfer's `terms`), so that the
service refuses it if the custodian changed them in between; a history
entry of kind `reported` is the issuer's own account of a movement in
books it keeps (the transfer event's flag 128), and is worded "reported by
the issuer's contract".

