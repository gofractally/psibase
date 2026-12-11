# Favor

A FAVOR is a non-binding accounting of good will or favors done. Two people
keep a record of what they have done for each other, in a unit they name
themselves, and favors should balance out. Nothing in this app is a claim on
anybody, and no token moves.

The app lives at `favor.<chain-domain>`: its services, its client plugin, its
terminal view and its page are all on chain.

| Part | Where | What it is |
| --- | --- | --- |
| `favor` | `service/` | The record and its actions. |
| `favor+1` | `query-service/` | The queries (pql only) and the site. |
| `/client/client-plugin.wasm` | `client-plugin/` (interface in `client-plugin/api/`) | The app's API for its own views. |
| `/cli/cli.wasm` | `cli-view/` | The terminal view (`clpsi`, and the web terminal). |
| the page | `ui/` | The web view, over the client plugin (see "The page"). |

## The model

A TIE is you and one other person in one SYMBOL (2 to 12 upper-case letters,
such as `PSI`, `HOURS` or `USD`: a word the two agree on, tied to no token).
Each side says how much good will it extends: how much favor it is willing to
show the other before any comes back. Each sets only its own.

One number is kept for a tie: whose favors stand on record, and how many. A
favor shown the other way first takes away from what stands, then goes on in
the other direction. Lowering the good will you extend never changes what
stands on record; it only leaves less room for more.

A favor can be recorded between two people who have no tie with each other,
by way of people who do: Alice records a favor Carol showed her, and it goes
by way of Bob, who has a tie with each. Somebody who passes a favor on may
keep a part of it (`fee_ppm`, millionths). With Bob keeping 1%, a favor of 20
from Carol to Alice puts 20.2 on Alice's side of her tie with Bob and 20 on
Bob's side of his tie with Carol. The first person keeps nothing of their own
favor.

Amounts are exact, with eight decimal places, written as decimal text
(`"200"`, `"0.5"`); at most 90,000,000 units each. Symbols are independent of
each other.

### An invite's favor

When somebody accepts an invite, the invite service records a favor between
the newcomer and the inviter in `PSI` (`invite_favor`): the fuel and the
welcome gift the new account began with. The newcomer's history tells it as
"Favor @inviter showed you", the inviter's as a favor they showed the
newcomer, and the tie has room for the newcomer to return the favor. The note
such a record carries is reserved: `pay` refuses it.

## The service (`favor`)

| Action | Who | What |
| --- | --- | --- |
| `set_line(peer, symbol, limit, fee_ppm, forwarding)` | you | The good will you extend `peer`, what you keep of a favor you pass on to them, and whether favors between others may go by way of you. |
| `pay(payee, symbol, amount, max_total, encoded_route, reference, memo)` | you | Records a favor `payee` showed you, along the way a quote sealed. |
| `settle(peer, symbol, amount, nonce)` | you | Records that `peer` returned some of the favors you have shown them. |
| `set_receiving(request_only)` | you | Whether a favor you showed somebody is recorded only against a request of yours. |
| `create_request(hash, symbol, amount, expires_at, payer)` | you | A request: whoever holds its secret may record a favor you showed them, once. |
| `revoke_request(hash)` | you | Ends a request. |
| `invite_favor(newcomer, inviter, amount)` | the invite service | An invite's favor. |
| `rotate_key(secret)` | the account `favor` | Provisions the key quotes are sealed with. |

Action, table and field names are the stored ones and are unchanged; the
vocabulary people see is the client plugin's.

## The queries (`favor+1`)

`favor+1` answers pql at `/pql` (schema at `/pql-schema`) and serves the site
from the folder `site` of `favor`'s files. There is no GraphQL server in it;
GraphQL text reaches it through the network's one proxy (`/graphql`).

Only the signed-in account is answered, and only about itself: without a
signed-in user every field refuses with "Sign in to Favor to see the favors
you have given and been shown". A request that reaches the service by way of
another service's proxy is answered as nobody.

| Field | Answers |
| --- | --- |
| `people(first, last, before, after)` | Your ties, by symbol and then account. |
| `tie(peer, symbol)` | One tie, or null. |
| `settings` | `requestOnly`, `routingReady`, `serverTime`. |
| `history(first, last, before, after)` | What was recorded for you, oldest first. |
| `requests(first, last, before, after)` | The requests you made, by hash. |
| `quote(payee, symbol, amount, reference, requestSecret)` | A sealed way to record a favor. |

Every list is a connection: 25 rows where no size is given, at most 50, with
opaque cursors both ways. A page reads only its own rows.

## The client plugin: the contract

The interface is `client-plugin/api/src/lib.rs` (crate `favor-client-api`,
interface name `favor`). It is for this app's own views only, as the
signed-in account; a call from another app's page or plugin is refused, and
so is a call while nobody is signed in.

How names are spelled for a page: a record's members and a call's parameters
in snake case, a connection's own members in camel case (`pageInfo`,
`hasNextPage`), an absent optional as `null`. Arguments are an object by
parameter name. Amounts are decimal text, times are seconds since 1970,
account names are plain (`alice`). A refused call fails with one plain
sentence to show.

`Page` is `{"first": 25, "after": null, "last": null, "before": null}`: give
`first` (with `after` to go on) or `last` (with `before` to go back). Cursors
are only ever ones an earlier answer handed out. A connection:

```json
{
  "edges": [{"node": { ... }, "cursor": "0a1b"}],
  "pageInfo": {"hasNextPage": true, "hasPreviousPage": false, "startCursor": "0a1b", "endCursor": "0a1b"},
  "block": 0
}
```

### Reading

`people({"page": Page})` → a connection of `Tie`:

```json
{
  "peer": "bob", "symbol": "PSI",
  "shown_to_you": "20.2", "shown_by_you": "0",
  "you_extend": "100", "they_extend": "100",
  "can_flow_to_you": "79.8", "can_flow_to_them": "120.2",
  "your_fee_ppm": 0, "their_fee_ppm": 10000,
  "your_forwarding": true, "their_forwarding": true
}
```

Of `shown_to_you` and `shown_by_you` at most one is not zero.
`can_flow_to_them` is what "Can flow back to @bob" shows.

`tie({"peer": "bob", "symbol": "PSI"})` → a `Tie`, or `null`.

`settings({})` →

```json
{"request_only": false, "routing_ready": true, "server_time": 1796860800}
```

While `routing_ready` is false no favor can be recorded (`quote` refuses);
ties, returns and requests work.

`profiles({"accounts": ["bob", "carol"]})` → what Profiles says of each
account, in the order asked (at most 50 in one call):

```json
[{"account": "bob", "display_name": "Bob B.", "avatar": "/avatar/bob"}, {"account": "carol", "display_name": "", "avatar": ""}]
```

`avatar` is a path of the profiles app's site, which a page asks for through
its own host (`/proxy/profiles/avatar/bob`); empty where there is no picture
(the view draws the account's identicon). The plugin asks PROFILES' OWN
PLUGIN (`profiles(accounts)`), which decides whether Favor may read and asks
the person the first time. Until they have decided, the call does not
answer; where Profiles says no, it fails with Profiles' words. So a view
draws its people first and never waits for this call.

`history({"page": Page})` → a connection of `Entry`, THE NEWEST FIRST
(`first` are the newest; `after` goes on to older ones):

```json
{
  "id": "42", "kind": "SHOWN_TO_YOU", "symbol": "PSI",
  "peer": "carol", "amount": "20.2",
  "from": "", "to": "bob",
  "received": "0", "sent": "20.2", "earned": "0",
  "memo": "Helped me move", "time": 1796860800
}
```

| `kind` | Meaning | `peer` |
| --- | --- | --- |
| `SHOWN_TO_YOU` | You recorded a favor `peer` showed you. | who showed it |
| `SHOWN_BY_YOU` | `peer` recorded a favor you showed them. | who recorded it |
| `PASSED_ON` | A favor between two others went by way of you (`from`, `to`; `earned` is what you kept). | empty |
| `RETURN_RECORDED` | You recorded that `peer` returned a favor. | who returned it |
| `RETURNED` | `peer` recorded that you returned a favor. | who recorded it |
| `INVITE_SHOWN_TO_YOU` | Your inviter's favor. | your inviter |
| `INVITE_SHOWN_BY_YOU` | The favor you showed an account you invited. | the newcomer |
| `OTHER` | A kind this plugin does not name. | as recorded |

`from` and `to` are empty where there is none. For `SHOWN_TO_YOU`, `amount`
is what was put on your side, including what those who passed it on kept.

`requests({"page": Page})` → a connection of `Request`:

```json
{
  "hash": "9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08",
  "symbol": "PSI", "amount": "5", "expires_at": 1796864400,
  "from": "", "used": false, "revoked": false,
  "secret": "5b1f...64 hex digits"
}
```

`amount` `"0"` is any amount; `from` empty is whoever holds the secret.
`secret` is set only where this device made the request and it can still be
used; the chain never has it.

### Recording a favor somebody showed you

`quote({"payee": "carol", "symbol": "PSI", "amount": "20", "reference": "", "request_secret": ""})` →

```json
{
  "payee": "carol", "symbol": "PSI", "amount": "20", "fee": "0.2", "total": "20.2",
  "expires_at": 1796860860, "reference": "7c1e...", "encoded_route": "{...opaque...}"
}
```

`reference` is 8 to 64 letters, digits and `-`, or empty for the plugin to
make one. `request_secret` is the secret of a request of the payee's, or
empty. Show `amount`, `fee` and `total`, then hand the quote back as it was
given:

`record_favor({"quote": Quote, "memo": "Helped me move"})` → `Done`:

```json
{"text": "Recorded: a favor of 20 PSI that @carol showed you.", "block": 0, "transaction": "a3f1...", "reference": "7c1e..."}
```

A quote is good for about a minute. `memo` is at most 256 bytes.

### The other commands

Each is one transaction and answers `Done` (as above; `reference` is empty
except for `record_return`).

- `extend({"peer": "bob", "symbol": "PSI", "amount": "100", "fee_ppm": 0, "forwarding": true})`:
  sets the good will you extend `bob`. `"0"` ends it; what stands on record
  stays. `fee_ppm` is at most 1000000.
- `record_return({"peer": "bob", "symbol": "PSI", "amount": "5", "reference": ""})`:
  records that `bob` returned `amount` of the favors you have shown them (at
  most the tie's `shown_by_you`). The same reference records once.
- `set_receiving({"request_only": true})`.
- `revoke_request({"hash": "9f86..."})`.
- `create_request({"symbol": "PSI", "amount": "5", "valid_seconds": 3600, "from": ""})`
  → `Made`. `valid_seconds` is at most 30 days. The plugin makes the secret,
  keeps it on this device and puts only its hash on chain:

```json
{
  "done": {"text": "Request made.", "block": 0, "transaction": "a3f1...", "reference": ""},
  "hash": "9f86...", "secret": "5b1f...", "expires_at": 1796864400
}
```

The `text` of a `Done` is a sentence to show; the examples above show its
kind, not its exact words.

### Signing in and events

`login({"user": ..., "service": ..., "chain": ...})` is the host's.
`favor.events` has one event, `changed()`: something of the signed-in
account's changed by a command made here, so read again what is shown.

## The terminal view

`clpsi` opens the app's `/cli/cli.wasm`; the web terminal runs the same
file. It is a view of the client plugin and nothing else.

| Screen | Keys |
| --- | --- |
| People (opens here) | Up, Down; Enter: one tie; `e` extend good will; `f` record a favor; `t` a favor returned; `h` history; `q` requests; `s` settings; `m` more; `r` read again; Esc leave |
| One tie | `e` change good will; `x` end it (asks `y`); `f` record a favor they showed you; `t` record a favor returned; Esc back |
| History | Up, Down; `m` older; `r` read again; Esc back |
| Requests | Up, Down; `n` new request; `v` revoke (asks `y`); `m` more; `r` read again; Esc back |
| Settings | `o` request only on or off; `r` read again; Esc back |
| A form | type; Tab next; Enter go on; Esc back |
| A quote | `y` record it; Esc back |

Lists are read 25 rows at a time.

## The page

`ui/` is the web view: a React page that is a view of the client plugin and
nothing else (`clientPlugin()` of the host's library). It asks no service,
no other app's host and no GraphQL; names and pictures come through
`profiles` above, and a picture's file through the page's own host.

It is people-centred. It opens on everyone you have a tie with, in every
denomination at once (a symbol is a label on a figure, never a choice that
could hide somebody), so an invite's favor shows to both people the moment
it is accepted.

| Place | Path | What it has |
| --- | --- | --- |
| People | `/` | Each person (picture or identicon, name, account, "Invited you" / "You invited") with, for each denomination: favors they have shown you, favors you have shown them, good will you extend, good will they extend, can flow to you, can flow (back) to them. "Extend good will" to anyone by account name; "Record a favor" from anyone. |
| A person | `/person/<account>` | The same figures larger, how favors pass through, the history with them, and: extend, change or end good will; record a favor they showed you (a quote is shown first); record a favor they returned (only where you have shown them favors); good will in another denomination. |
| History | `/history` | Everything recorded for you, the newest first, a page at a time; an invite's entry is marked. |
| Requests | `/requests` | Ask someone to record a favor: make a request, share its link (also as a code to scan) or its secret, revoke it. |
| Settings | `/settings` | "Only favors I asked to be recorded"; and, while `routing_ready` is false, the line that favors cannot be recorded on this network yet. |

A person's history is filtered in the page from the history pages read so
far ("Load more" reads the next page of everything): the plugin has no
index of history by person.

In the dock (`home.<network>`) the page draws no header and takes the
dock's colour scheme; the places are a side list in a wide window and a
49 pt tab bar on a phone (17 pt text, controls at least 44 x 44 pt, the safe
areas clear). At Favor's own address it has a small header with the way to
sign in. After every command, and whenever the plugin says `changed`, what
is shown is read again from the chain.

`ui/welcome.html` is one step of a new account's welcome, shown by the dock
(Home's README, decision 21): the favor the inviter showed (`tie(inviter,
"PSI")`), and "Extend 200 PSI" (`extend`) or "Not now".

A request's link is `https://favor.<network>/#record?from=<account>&symbol=<SYMBOL>&amount=<amount>&request=<secret>`:
the secret is in the fragment, which is sent to no server. It opens "Record
a favor @account showed you", filled in.

The page is built by itself with npm from `ui/` (its own `node_modules`:
React, Vite, TypeScript, `qrcode`; it is not one of the yarn workspace's
packages and uses none of the shared UI):

```sh
cd packages/user/Favor/ui
npm run build     # tsc --noEmit && vite build  ->  ui/dist (index.html, welcome.html, assets/)
npm test          # node --test: test/*.test.mjs, and src/**/*.test.ts(x) bundled by esbuild
```

`npm test` covers the amounts, the figures and their words, the wording of
every kind of history entry, ties as people, a request's link, the model
against a fake plugin (`src/test/fake-plugin.ts`: what is read and when,
Profiles held and refused), and each screen's first draw. What a press does
is walked in a browser on a chain: `demo/e2e/favor-walk.mjs <port>`.

## Finding a way, and what stays private

A way is looked for only in a signed-in query. The search goes backwards from
the payee and finds the cheapest simple path of at most seven ties that has
room, with the parts kept along it rounded exactly. It does not split a favor.
Neighbours are read lazily from the account-and-symbol indexes; a search
looks at no more than 20,000 directed ties and 50,000 work labels and
otherwise answers that no way was found.

A quote holds the whole way in a sealed envelope: seven fixed-size encrypted
slots (unused ones are random padding), a fresh 192-bit nonce and an outer
HMAC over all of it. Each used slot names a tie, an amount and the tie's
revision, under XChaCha20-Poly1305 with a key derived from the service's
secret, the record's context, the account and the position.

`pay` carries the envelope and the summary the person approved. It
authenticates the envelope, walks at most seven rows, checks room, parts
kept, revisions, the receiving setting and the request, and changes every tie
in one transaction. It never searches. A used `(payer, reference)` records
once. Changing a tie's settings ends the quotes that used it.

The key is 32 random bytes in the service's protected state, provisioned by
the account `favor`; it is in no wasm, page, query answer or log. Rotating it
ends outstanding quotes. Validators and node operators who can read that
state are inside the trust boundary: this is not privacy from validators.

Queries answer only about the caller's own ties and history. Somebody who
passed a favor on sees the two people next to them, the amounts and what they
kept, and never the note. There is no public graph.

A quote to somebody who takes favors openly does tell the signed-in asker
that a way exists and what it takes. With `request_only`, a quote needs a
request's secret before any search. Refusals do not say which tie failed.

## Building, testing, packaging

All commands use a `cargo-psibase` and `psitest` built from this checkout;
`cargo` runs from `packages/user` (the workspace).

The client plugin and the terminal view (the CMake target `ClientPlugins`
does the same and copies both into `client-plugin/dist/`):

```sh
cargo build -r --target wasm32-wasip1 -p favor-client-plugin
cargo build -r --target wasm32-unknown-unknown -p favor-cli-view
mkdir -p Favor/client-plugin/dist/client Favor/client-plugin/dist/cli
cp $CARGO_TARGET_DIR/wasm32-wasip1/release/favor_client_plugin.wasm Favor/client-plugin/dist/client/client-plugin.wasm
cp $CARGO_TARGET_DIR/wasm32-unknown-unknown/release/favor_cli_view.wasm Favor/client-plugin/dist/cli/cli.wasm
```

The package (builds `favor.wasm` and `r-favor.wasm`, and takes the page from
`ui/dist`, the two files above from `client-plugin/dist` and `_csp`/`_spa`
from `site-settings`):

```sh
cd packages/user/Favor && cargo psibase package --psitest /path/to/psitest
# -> $CARGO_TARGET_DIR/wasm32-wasip1/release/packages/Favor.psi
```

The site is kept in Files (`site-store = "files"`); the package depends on
Accounts, Host, HttpServer, Ipfs, Profiles and Transact. The site's policy
(`site-settings/_csp`) lets the page ask its own host only, and be framed by
the dock. Install `Favor.psi`
with the normal package installer.

After the first install the account `favor` provisions the key once, with 32
random bytes as hex:

```sh
psibase push -a <chain-url> --sign <favor's key> - <<EOF
[{"sender":"favor","service":"favor","method":"rotate_key","data":{"secret":"<64 hex digits>"}}]
EOF
```

Until then `settings` answers `routing_ready: false` and `quote` refuses.

Tests:

```sh
# the services on a chain (psitest): actions, queries, paging, invites, the plugin's queries
PSIBASE_DATADIR=/path/to/share/psibase CARGO_PSIBASE_PSITEST=/path/to/psitest \
  bash packages/user/Favor/test/contract.sh
# the same, also reading rows written by an earlier build's services:
#   FAVOR_TEST_OLD_DIR=/dir/with/old/favor.wasm+r-favor.wasm  (skipped, and says so, without it)

# native
cargo test -p favor --lib
cargo test -p r-favor -p favor-client-plugin -p favor-client-api
cargo test -p favor-cli-view
```

(On a Mac, where the workspace's default target is wasm, add
`--target aarch64-apple-darwin` to the native ones.)

`test/live.py` and `test/seed_demo.py` are from before the queries moved to
pql: they ask for fields that are gone and have not been brought over.

## What changed from the earlier Favor

Before, and still: ties with good will each way, favors recorded directly or
by way of others, parts kept for passing on, returns, one-use requests,
request-only receiving, sealed quotes.

- The query service held a GraphQL server; it answers pql only now.
- The plugin was a component with WIT bindings (and a second build for older
  chains); it is one client plugin on the current model, and both old ones
  are gone.
- New: a terminal view.
- New: an invite's favor is told to both people in favor words, and its note
  is reserved.
- New: lists page both ways with cursors, each page reading only its rows.
- The site moved from `sites` to Files.
- Request secrets are made and kept by the plugin (per device), not the page.
- The package no longer depends on Sites, Permissions or WebCrypto.

The page, before and after:

| Before | Now |
| --- | --- |
| Opened on one denomination (`USD`) and showed only that one's people: an invite's favor (in `PSI`) showed to neither person. | Opens on everybody, every denomination at once. |
| A tie was set, changed and ended on a "circle" screen. | "Extend good will" (to anyone, from People), "Change good will" and "End good will" (a person's page; `0` in the form ends it too). |
| Recording went by a preview and a confirmation. | "Record a favor @x showed you": the quote (the favor, what those who pass it on keep, what goes on record on your side), then one press. From a person's page, or for anyone by account name. |
| Passing favors on, on or off, and the part kept, were fields of the tie. | The same two, in the good will form: "Let favors pass through" and "What you keep of a favor you pass on (%)"; a person's page says both sides' in a sentence. |
| A note and a reference could be given. | Note in the form; reference (and a request's secret) under "More options". |
| Returns were recorded from the tie. | "Record a favor @x returned", offered where you have shown them favors. |
| Requests: made, listed, shared as a link and a code to scan, revoked. The page made and kept the secret. | The same four; the plugin makes and keeps the secret. The link's form changed (see "The page"). |
| "Request only" was a setting. | Settings: "Only favors I asked to be recorded". |
| The page kept its own names for people. | Names and pictures are Profiles', asked through the plugin; none are kept here. |
| A demonstration mode with made-up people (`?demo=1`). | Gone. |
| Its own header, layout, fonts and palette; reached the chain by the older supervisor. | No header in the dock, the dock's scheme, the system's fonts; a view of the client plugin. |
