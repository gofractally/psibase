# Favor

A FAVOR is a non-binding accounting of good will or favors done. Two people
keep a record of what they have done for each other, in a unit they choose
from the built-in ones, and favors should balance out. Nothing in this app
is a claim on anybody, and no token moves.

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

A TIE is you and one other person in one UNIT. A unit is one of the built-in
ones: the ISO 4217 currencies in circulation, gold, silver, BTC, ETH, PSI
and the hour. It is what the two count in and is tied to no token: a tie in
`USD` moves no dollar, and a tie in `PSI` no PSI.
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

Whether somebody passes favors on toward a person is part of THEIR OWN side
of their tie with that person, as their good will and what they keep are,
and each side is its own account's alone to set. Whoever makes a tie sets
only their own side; the other side is NOT YET SET: it extends nothing, keeps
nothing and passes nothing on, until that account sets it (`set_line`).
So NOBODY PASSES A FAVOR ON OVER A TIE THEY HAVE NOT SET THEIR OWN SIDE OF:
if Carol extends Bob good will and Bob has said nothing toward Carol, no
favor of Alice's goes to Carol by way of Bob, however much Carol extends.
Bob's own acts over that tie are his to make (he can record a favor Carol
showed him); once he sets his side toward Carol, passing on (a limit of 0 is
enough), favors of others can go that way. An invite is the inviter's act:
the inviter's side of the tie it makes passes favors on, the newcomer's does
not until the newcomer sets it.

Units are independent of each other: a favor is in one unit from end to
end, and moves no tie of another.

### Units and amounts

A unit is a NUMBER, its code, wherever it is stored or sent: a table's key,
an action's argument, a query's argument and answer, a sealed quote, a
plugin's call and record. An amount is a WHOLE NUMBER of the unit's smallest
steps (cents of `USD`, yen of `JPY`, satoshis of `BTC`, hundredths of an
hour). Neither is ever text: no service and no plugin reads a unit or an
amount from words. The one place where a person's typing becomes the two is
the view they type in (see "The terminal view").

| Code | Letters | Name | Places |
| --- | --- | --- | --- |
| 840 | `USD` | US Dollar | 2 |
| 978 | `EUR` | Euro | 2 |
| 392 | `JPY` | Yen | 0 |
| 414 | `KWD` | Kuwaiti Dinar | 3 |
| ... | | the other currencies in circulation | |
| 959 | `XAU` | Gold (one troy ounce) | 4 |
| 961 | `XAG` | Silver (one troy ounce) | 4 |
| 1000 | `BTC` | Bitcoin | 8 |
| 1001 | `ETH` | Ether | 9 |
| 1002 | `PSI` | PSI | 4 |
| 1003 | `HOUR` | hour | 2 |

161 units in all. A currency's code is its ISO 4217 numeric code, and so are
gold's and silver's; our own begin at 1000. A unit's PLACES say how an amount
is written for a person (150 of `USD` is `1.50`, 150 of `JPY` is `150`) and
nothing else: the ledger counts steps.

An amount is a `u64` and at most 9,000,000,000,000,000 steps
(`routing::MAX_AMOUNT`), in every unit. That is below 2^53, so a page's
number holds every amount that can be given or recorded exactly. (Only what
CAN FLOW across a tie both of whose sides extend very much can be more, at
most twice that; psio writes such a number for a page as its digits.)

### The crate of the units (`favor-core`, `core/`)

The unit's type, the table and the rule for an amount a person typed are in
ONE crate, `favor-core`, which has no dependency on the chain and whose
tests need none. Every other crate of the package depends on it:

| Crate | What it takes from `favor-core` |
| --- | --- |
| the service (`favor`) | `Unit`, and whether a number is a unit's code (`known`): it is built with the codes and carries no name |
| the query service (`r-favor`) | all of the table, for `units` |
| the client plugin | all of the table, for `units()`, and a unit's row for its sentences |
| the plugin's interface (`favor-client-api`) | how an amount is written (`shown`), the most places a unit has, `PSI`'s code |
| the terminal view | what a person typed as an amount, made a whole number (`typed`); the units themselves it is given by the plugin |

The table is ONE file, `core/src/units_table.rs`. It is GENERATED from the
list ISO's maintenance agency publishes, kept beside the generator as it was
fetched:

```sh
python3 -I core/units/generate.py core/units/iso4217/list-one.xml core/src/units_table.rs
node core/units/intl-check.mjs core/src/units_table.rs   # against a JavaScript engine's Intl
```

Of that list the funds codes (`BOV`, `CHE`, `CHW`, `CLF`, `COU`, `MXV`,
`USN`, `UYI`, `UYW`, `XAD`) and every code that has no minor unit other than
gold and silver (the bond units, the other metals, `XDR`, `XSU`, `XUA`, the
test code and "no currency") are left out; the generator prints which, and
why.

ISO's places are the table's. A JavaScript engine's own (`Intl`, from CLDR)
disagree in 19 of the 157 ISO units, and ISO IS KEPT IN EACH: 0 places where
ISO has 2 (`AFN`, `ALL`, `COP`, `HUF`, `IDR`, `IRR`, `KPW`, `LAK`, `LBP`,
`MGA`, `MMK`, `PKR`, `SOS`, `SYP`, `YER`), 0 where ISO has 3 (`IQD`), and
three it does not know (`VED`, `XAU`, `XAG`). A refresh of the table must not
"fix" them: the engine's figure is a habit of display that changes from one
release of the engine to the next, and a unit's places are what every amount already recorded in it
means (the reasons are written out in `core/units/generate.py`). So a page
writes an amount with the table's places, never with the engine's default
for the currency.

`PSI` has 4 places, the token's own: 200 PSI is 2,000,000. Favor scales
nothing to suit whoever passes it another number (see "An invite's favor").

### An invite's favor

When somebody accepts an invite, the invite service records a favor between
the newcomer and the inviter in `PSI` (`invite_favor`): the fuel and the
welcome gift the new account began with. The newcomer's history tells it as
"Favor @inviter showed you", the inviter's as a favor they showed the
newcomer, and the tie has room for the newcomer to return the favor. Its two
receipts are of kinds of their own (6 for the newcomer, 7 for the inviter:
see "A receipt's kind") and carry no note. No note is reserved: an invite's
favor is told by its kind, and by nothing a person could write.

`invite_favor` records the number it is given, in `PSI`'s smallest steps,
which are the token's (4 places): 200 PSI is 2,000,000. Favor scales nothing.
The scaling is the invite service's: its `favorDecimals` is the places of
`PSI` in Favor's table of units, so it passes a token of 4 places as it is,
scales one of fewer places up to them exactly, and makes no gift invite in a
token of more (nothing is rounded). The chain tests that read an amount the
real invite service passed need an `InviteService` package built with that
("Building, testing, packaging" names them).

## The service (`favor`)

| Action | Who | What |
| --- | --- | --- |
| `set_line(peer, unit, limit, fee_ppm, forwarding)` | you | Your side of your tie with `peer`: the good will you extend, what you keep of a favor you pass on to them, and whether favors between others may go by way of you. The first one between two accounts makes the tie; the other side is not yet set (limit 0, fee 0, passes nothing on). |
| `pay(payee, unit, amount, max_total, encoded_route, reference, memo)` | you | Records a favor `payee` showed you, along the way a quote sealed. |
| `settle(peer, unit, amount, nonce)` | you | Records that `peer` returned some of the favors you have shown them. |
| `set_receiving(request_only)` | you | Whether a favor you showed somebody is recorded only against a request of yours. |
| `create_request(hash, unit, amount, expires_at, payer)` | you | A request of yours: whoever holds its secret may record a favor you showed them, once (and so may whoever can read the route key or saw the secret on its way: see "What the key and a request's secret protect"). Refused only where YOU have a request of that name already. |
| `revoke_request(hash)` | you | Withdraws your request of that name: its row is deleted. |
| `invite_favor(newcomer, inviter, amount)` | the invite service | An invite's favor, in `PSI`. |
| `rotate_key(secret)` | the account `favor` | Provisions the key quotes are sealed with. |

`unit` is a unit's code (`Unit`, a `u16`) and every amount a `u64` of its
smallest steps. A code that is no built-in unit's is refused with "That unit
is not one of Favor's built-in units", and an amount above
`routing::MAX_AMOUNT` with "Amount too large".

Every string and list an action takes has a bound in its type, and a longer
one is refused where the arguments are read, before the action runs: a note
(`memo`) 256 bytes, a sealed way (`encoded_route`) 491, the key 32. A
request's name and a reference are not strings at all: each is its bytes, of
one length by its type. What the service's own tables hold is trusted as it
stands.

`encoded_route` is BYTES: the envelope a quote gave, 491 of them whatever the
way is (see "Finding a way").

#### A request's name

A request is named by the SHA-256 of its secret: `hash`, 32 BYTES, in
`create_request` and `revoke_request` and in the sealed envelope. Its secret
is 32 bytes of the host's randomness, which the maker's client plugin makes
and keeps on the device; the chain never has it. Neither is text anywhere:
the service reads no hex, and only a view writes a name or a secret as hex
digits, for a person to read or to hand to somebody.

#### Whose a request is, and how long its row lasts

`Requests` is keyed by (owner, name). A request is its owner's: `pay` and a
quote look a name up under the PAYEE, `revoke_request` under the sender, and
`create_request` refuses a name only where the sender has it already. A name
is public from the moment its `create_request` is on its way, so anybody can
make a request of their own under it first; that is their row, under their
account, and it takes nothing from the owner's: the owner's `create_request`
still succeeds, its secret opens a quote on the owner's terms, and the other
row opens nothing for a favor the owner showed.

A request's row is DELETED when it is used (by the `pay` that records a favor
against it) and when its owner withdraws it (`revoke_request`). No row says
"used" or "withdrawn": what is left of a used request is the favor's entry in
both histories. A request that RAN OUT opens nothing, and its row STAYS until
its owner withdraws it: nothing but an action deletes a row, and no action is
sent for somebody. Once a row is gone its owner may make a request of the
same name again (with the same secret, which whoever was given it still
holds); the client plugin never does, it makes a new secret each time.

#### A receipt's kind

`Receipts.kind` is a NUMBER: what the record is to the receipt's owner. One
enum, `favor_core::entry::Kind`; the same number is what the query service
and the client plugin give as an entry's `kind`.

| `kind` | Meaning | Written by |
| --- | --- | --- |
| 1 | You recorded a favor somebody showed you. | `pay`, for the sender |
| 2 | Somebody recorded a favor you showed them. | `pay`, for the payee |
| 3 | A favor between two others went by way of you. | `pay`, for each in between |
| 4 | You recorded that somebody returned a favor. | `settle`, for the sender |
| 5 | Somebody recorded that you returned a favor. | `settle`, for the peer |
| 6 | Your inviter's favor: what your account began with. | `invite_favor`, for the newcomer |
| 7 | The favor you showed an account you invited. | `invite_favor`, for the inviter |

A number is never given to another kind and never changed. There are these
seven and no other: a number that is none of them is an ERROR wherever one is
read, in words ("A record of Favor has a kind that is none of Favor's"). The
query service fails the field, the client plugin refuses the answer; nothing
is told as an entry of some other kind.

#### The reference, and what a repeated one does

`pay`'s `reference` and `settle`'s `nonce` are 16 BYTES: what makes a record
one record. The sender's client plugin makes them from its host's randomness
(never a counter, never the clock); a view makes none. The service keeps each
one a sender has used (`Payments`, keyed by the sender and the 16 bytes), and
`pay` and `settle` share them.

A REPEATED REFERENCE IS REFUSED: a second `pay` or `settle` by the same
sender under a reference it has used fails with "This payment reference has
already been used", and nothing is recorded twice (no tie moves, no receipt
is written). So a client that does not know whether its transaction went
through sends the same record again under the same reference: it is recorded
once. A reference is its sender's own: another sender's use of the same bytes
is that sender's first.

A row of `Payments` is the sender and the 16 bytes, and nothing else: that
the reference was used. It is read again by `check_nonce`, on EVERY `pay`
and `settle` of that sender (one lookup, the sender's row for the reference
it is given). IT IS NEVER DELETED: a forgotten reference could be used a
second time. The table therefore grows by one row for every favor recorded
and every return, for as long as the chain lives. That is a known cost,
kept as it is here; bounding it (references that run out, as quotes do)
would be a change to what a reference promises. The network's own replay
protection is to change (issue 2512: a sequence of the account's, or a
hash kept for a short window, as the signer chooses); when it has, this
table is looked at again in its light.

#### A receipt's number, and what reads `Receipts`

A receipt (`Receipts`, an entry of its owner's history) is numbered among
its OWNER's own: 1, 2, 3 in the order they were recorded for that account,
with no gap, whatever was recorded for others in between. The number comes
from a row of the account's own (`Sequences`: the account and its next
number), which the action that writes the receipt reads and writes. The
receipts of one favor (the two it is between, and whoever passed it on) have
each its owner's number: nothing pairs them by a number, and nothing needs
to. `pay` and `settle` give back the number of the sender's own.

NO ACTION READS `Receipts`: an action only ever writes a new row of it. Its
one reader is the query service (`history`). That is what lets the table
move to an indexer later with no action changing.

The tables are keyed by the unit (`Line`: by unit and the two accounts, and
by each account and unit). A chain that has the earlier Favor takes this one
by a FRESH BOOT only: the tables changed in place and nothing is migrated.

Action, table and field names are otherwise the stored ones; the vocabulary
people see is the client plugin's.

### The UI events (`FavorUi`)

The service says every change of what an account's queries answer in a UI
event, as it happens, to exactly the accounts whose answers changed. They
are declared in `core/src/ui.rs` (`favor_core::ui::FavorUi`): the service
emits a value of that type and the client plugin decodes the same value.
The chain keeps none of them (no history event, nothing for SQL).

| No. | Event | Emitted by | Sent to | What it says |
| --- | --- | --- | --- | --- |
| 0 | `Extended` | `set_line`, `invite_favor` | the two of the tie | The tie WHOLE as the action left it: the good will each extends, what each keeps, whether each passes favors on, and how it stands. |
| 1 | `Recorded` | `pay`, once for each account on the way | that account alone | That account's own part: its own number of the entry and the time, the neighbour the favor reached it from and how much, the neighbour it went on to and how much. The one who recorded it is also told the favor's size (as what reached them, with no neighbour: the amount they typed themselves, so nobody is told anything new; what was put on their side is what went on), whom they named and their note; the one it was for, who recorded it, the note and the request of theirs it used up. |
| 2 | `Returned` | `settle`, once for each of the two of the tie | that account alone | The entry of that account's history: its own number of it and the time, who recorded it, who returned the favor, how much. |
| 3 | `Invited` | `invite_favor`, after its `Extended`: once for the newcomer and once for the inviter | that account alone | The entry of that account's history, under its own number. It moves nothing: the `Extended` before it carries the tie. |
| 4 | `Receiving` | `set_receiving` | the sender | The setting. |
| 5 | `Asked` | `create_request` | the sender | The request: its name, unit, amount, when it runs out, whom it is for. |
| 6 | `Withdrawn` | `revoke_request` | the sender | The request's name. |
| 7 | `Ready` | the first `rotate_key`, and no later one | everybody | Nothing more: favors can be recorded on this network from now on. |

WHO IS TOLD WHAT. An account is told only what its own next read of the
query service would have shown it. A favor by way of others stays as private
as its history is: one who passes it on is told the neighbour before, the
neighbour after and the two amounts, and not who began it, who it was for,
its note or the rest of the way. That is why `pay` emits one event for each
account, to that account alone, and not one for each tie to its two ends.

AN ENTRY'S NUMBER IS ITS ACCOUNT'S OWN ("A receipt's number", above), so an
event that is an entry of a history (`Recorded`, `Returned`, `Invited`) is
emitted once FOR EACH ACCOUNT it is an entry for, to that account alone,
with that account's own number. Nobody is told another account's number (it
would say how many entries that account has), and a reader folds such an
event only if it names the reader's own account. Every action that writes a
receipt says each receipt's number in such an event:

| Action | Receipts it writes | The event that carries each one's number |
| --- | --- | --- |
| `pay` | one for each account on the way: the one who records (kind 1), the one it is for (kind 2), each one in between (kind 3) | that account's `Recorded` |
| `settle` | the sender's (kind 4) and the other's (kind 5) | that account's `Returned` |
| `invite_favor` | the newcomer's (kind 6) and the inviter's (kind 7) | that account's `Invited` |

No other action writes a receipt.

HOW MANY, HOW LARGE. One event an action; `settle` two; `invite_favor` three
(the tie, and the entry of each of the two); `pay` one for each account on
the way, at most 8. A refused action emits none. An account
is its number, a unit its code, an amount a whole number, a request's name
its 32 bytes; the one text is a favor's note. The largest event is a
`Recorded` with everything in it: 386 bytes of data (the node's limit is
2048), a number a test holds against the declared type.

`service/src/ui_tests.rs` holds each line of the table on a chain (the
exact accounts each event is sent to, and that no data names anybody else),
and holds the client plugin's own fold of these events, action after action,
to what the query service answers.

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
| `units` | The built-in units: `code`, `letters`, `name`, `places`. About nobody, so answered without a sign-in. |
| `people(first, last, before, after)` | Your ties, by the unit's code and then account. |
| `tie(peer, unit)` | One tie, or null. |
| `settings` | `requestOnly`, `routingReady`, `serverTime`. |
| `newestEntry` | The number of your newest history entry (0: none yet). Asked in the same query as your ties or your history, it says which of your entries those already have in them: the plugin puts the events of later entries into what it holds, each once, by this number. |
| `history(first, last, before, after)` | What was recorded for you, oldest first. An entry's `id` is its number among your own (1, 2, 3, no gap): a number, as every 64-bit number here. |
| `requests(first, last, before, after)` | Your requests that are still there (usable, or run out and not withdrawn), by name (`hash`, 32 bytes): `hash`, `unit`, `amount`, `expiresAt`, `from`. |
| `quote(payee, unit, amount, reference, requestSecret)` | A sealed way to record a favor. `reference` is 16 bytes and `requestSecret` 32: bytes, as an entry's `kind` is a number. |

A `unit` is its code and an amount a whole number in every argument and
every answer (`tie(peer: "bob", unit: 840)`,
`quote(payee: "carol", unit: 840, amount: 2000, ...)`); a quote's
`encodedRoute` is a list of bytes.

The answer is pssz. A host that writes it out as a GraphQL answer for a
client plugin (`clpsi`, the Supervisor) writes every 64-bit number as a JSON
NUMBER, whatever its size, and that one form is what Favor's plugin reads: a
number's digits in a string are refused, as a fraction or a sign is.

An account is named as people write it. A name too long for its number to
spell (the number is then a hash of the name) is spelled by its row in
Accounts. Every account a row of Favor names was an account when the row was
written, and Accounts removes none, so such a row is always there; were it
not, the field fails with "A record of Favor names an account the network
has no name for". No answer names anybody by an empty name.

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
parameter name. A unit is its code and an amount a whole number of the unit's
smallest steps, both JSON numbers; times are seconds since 1970, account
names are plain (`alice`). A refused call fails with one plain sentence to
show.

`units({})` → the built-in units, by code, from the table the plugin is built
with (no node is asked):

```json
[{"code": 840, "letters": "USD", "name": "US Dollar", "places": 2}, {"code": 1003, "letters": "HOUR", "name": "hour", "places": 2}]
```

A view writes an amount with its unit's `places` and `letters` (`shown`, which
the interface crate hands on from `favor-core`: 150 of `USD` is `1.50`, 20000
is `200`), and turns what
a person typed into a code and a whole number itself, before any call: the
plugin takes numbers only. A code that is not in the list is refused with
"That is not one of Favor's units."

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

These are single reads of the query service, each asked when it is called.
They stay for the page, which still calls them, and go with the page's part
(stage C): the terminal view reads through `live` (see "Live queries") and
calls none of them.

`people({"page": Page})` → a connection of `Tie`:

```json
{
  "peer": "bob", "unit": 840,
  "shown_to_you": 2020, "shown_by_you": 0,
  "you_extend": 10000, "they_extend": 10000,
  "can_flow_to_you": 7980, "can_flow_to_them": 12020,
  "your_fee_ppm": 0, "their_fee_ppm": 10000,
  "your_forwarding": true, "their_forwarding": true
}
```

(In `USD`, of two places: 20.20 shown to you, good will of 100 each way.)
Of `shown_to_you` and `shown_by_you` at most one is not zero.
`can_flow_to_them` is what "Can flow back to @bob" shows.

`tie({"peer": "bob", "unit": 840})` → a `Tie`, or `null`.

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
  "id": 42, "kind": 1, "unit": 840,
  "peer": "carol", "amount": 2000,
  "from": "", "to": "bob",
  "received": 2000, "sent": 2020, "earned": 0,
  "memo": "Helped me move", "time": 1796860800
}
```

| `kind` | Meaning | `peer` |
| --- | --- | --- |
| 1 | You recorded a favor `peer` showed you. | who showed it |
| 2 | `peer` recorded a favor you showed them. | who recorded it |
| 3 | A favor between two others went by way of you (`from`, `to`; `earned` is what you kept). | empty |
| 4 | You recorded that `peer` returned a favor. | who returned it |
| 5 | `peer` recorded that you returned a favor. | who recorded it |
| 6 | Your inviter's favor. | your inviter |
| 7 | The favor you showed an account you invited. | the newcomer |

`id` is the entry's number among YOUR OWN entries (1, 2, 3 in the order they
were recorded for you, with no gap), a JSON number; the other person's entry
of the same favor has their own number.
`kind` is a number (the interface names them: `kind::SHOWN_TO_YOU` is 1); it
is the one the service stored. `from` and `to` are empty where there is
none. `amount` is THE FAVOR'S SIZE, the same for both whom a favor is
about. For a favor shown to you (kinds 1 and 6) `received` is that size too
and `sent` is what was put on your side for it: the favor and what those who
passed it on kept (`sent - received`; a view says "… was kept on the way"
where it is not zero). An invite's entry (6, 7) has no note.

`requests({"page": Page})` → a connection of `Request`:

```json
{
  "hash": <32 bytes>,
  "unit": 840, "amount": 500, "expires_at": 1796864400,
  "from": "",
  "secret": <32 bytes, or null>
}
```

A request is listed while it can be used, and after it ran out (its
`expires_at` is behind `settings`' `server_time`) until it is withdrawn. One
that was used or withdrawn is on no list: the chain deletes it, and what is
left of a used one is the favor's entry in `history`.

`hash` is the request's name and `secret` its secret: 32 bytes each, in the
form the host gives a page bytes, never text of the plugin's making. A view
that shows one to a person writes it as hex digits, and reads a secret a
person pastes into its bytes before it calls. `amount` `0` is any amount;
`from` empty is whoever holds the secret. `secret` is set only where this
device made the request and it has not run out by the chain's time; the
chain never has it (see "The kept secret: when it is erased").

### Recording a favor somebody showed you

`quote({"payee": "carol", "unit": 840, "amount": 2000, "request_secret": null})` →

```json
{
  "payee": "carol", "unit": 840, "amount": 2000, "fee": 20, "total": 2020,
  "expires_at": 1796860860, "reference": <16 bytes>, "encoded_route": <bytes>
}
```

`encoded_route` is the sealed way: 491 bytes, in the form the host gives a
page bytes. It is opaque to a view.

`reference` is the plugin's: 16 bytes of its host's randomness, made when the
quote is asked for and given with it. A view gives none and makes none.
`request_secret` is the secret (32 bytes) of a request of the payee's, or
null. Show `amount`, `fee` and `total`, then hand the quote back as it was
given:

`record_favor({"quote": Quote, "memo": "Helped me move"})` → `Done`:

```json
{"text": "Recorded: a favor of 20.00 USD that @carol showed you.", "block": 0, "transaction": "a3f1...", "reference": <16 bytes>}
```

A quote is good for about a minute. `memo` is at most 256 bytes; no note is
reserved. Handing the same quote back a second time records nothing more: the
service refuses a reference its sender has used, and the plugin says "This
was recorded already: the same record is not made twice."

### The other commands

Each is one transaction and answers `Done` (as above; `reference` is null
except for `record_return`).

- `extend({"peer": "bob", "unit": 840, "amount": 10000, "fee_ppm": 0, "forwarding": true})`:
  sets your side of your tie with `bob`: the good will you extend (`0` ends
  it; what stands on record stays), what you keep (`fee_ppm`, at most
  1000000) and whether favors between others may go by way of you toward
  `bob`. Their side is theirs: on a tie you make it is not yet set, and
  `their_forwarding` is false until they set it.
- `reference()` → 16 bytes of the host's randomness: a reference for ONE
  thing a person means to record. A view asks for one when the person
  begins a return, and hands it back with every try of that return.
- `record_return({"peer": "bob", "unit": 840, "amount": 500, "reference": <16 bytes>})`:
  records that `bob` returned `amount` of the favors you have shown them (at
  most the tie's `shown_by_you`), under a reference the plugin gave
  (`reference()`). The same reference records once: a second try is
  refused, and nothing is recorded twice.
- `set_receiving({"request_only": true})`.
- `revoke_request({"hash": <32 bytes>})`: withdraws your request of this
  name, one that can still be used or one that ran out. The chain deletes
  it. One that is not there any more (used, or withdrawn already) is refused
  with "You have no such request: it may have been used or withdrawn
  already."
- `create_request({"unit": 840, "amount": 500, "valid_seconds": 3600, "from": ""})`
  → `Made`. `valid_seconds` is at most 30 days. The plugin makes the secret
  (32 bytes of the host's randomness), keeps it on this device and puts only
  its hash, the request's name, on chain:

```json
{
  "done": {"text": "Request made.", "block": 0, "transaction": "a3f1...", "reference": null},
  "hash": <32 bytes>, "secret": <32 bytes>, "expires_at": 1796864400
}
```

The `text` of a `Done` is a sentence to show; the examples above show its
kind, not its exact words.

#### The kept secret: when it is erased

The plugin keeps a request's secret on the device (the host's table
`RequestSecret`: the name, the secret, and the request's expiry, which is
the chain time the action was given). It is kept BEFORE the transaction is
sent, since a request whose secret was lost could be used by nobody, and the
person may take their time signing. So a kept secret whose request the chain
does not list may be on its way; and a request that is gone from the list
was used or withdrawn, which the list cannot tell apart from that. The
secret is therefore erased by two things only:

- this account's own `revoke_request` of it, when that is applied;
- a chain answer's own time being past the kept expiry, whether or not the
  chain lists the request: after that time it can be neither made nor used.
  Whatever reads the requests from the node asks for `settings`'
  `serverTime` in the same query as the list, and looks at every kept
  secret, not only the listed ones: the call `requests`, and the plugin's
  picture each time it reads its requests (which is what a live query's
  `requests` is answered from: when a query first selects them, and when
  they may have missed a change). While the chain's events are followed
  the picture does not read again as time passes, so a secret that ran out
  meanwhile goes at the next such read.

NEVER THE DEVICE'S CLOCK, and never that the request is not listed. A used
request's secret opens nothing and stays on the device until its expiry.

When `create_request`'s transaction FAILS, the secret is erased only where
the failure says nothing was applied: the chain refused (`chain`), the
person declined (`declined`), nobody is signed in (`not-signed-in`), the
account's key was replaced (`key-replaced`), or there is no fuel
(`out-of-fuel`): the kinds whose own meaning says so. After any other
failure (`unknown-outcome`: no reply came; `instance-ended`; `host`;
`plugin`; a kind this plugin does not know) the transaction is taken as one
that may have applied all the same: the secret STAYS and the failure is
passed on as it is. If the request is there after all, the next `requests`
gives it with its secret (while the events are not followed the open
queries read their requests once for it); if it never appears, the secret
goes when the
chain's time is past its expiry. (Keeping a secret too long costs nothing;
erasing the secret of a request that was made cannot be undone.)

### Live queries

`live({"query": bytes})` is a stream (the plugin's contract is 2): a view
sends a query prepared against the plugin's schema
(`client-plugin/api/schema.bin`, as text `schema.graphql`; its types are
`favor_client_api::live`) and is answered at once, and again whenever what
that query selects changed. It is for the app's own views; with nobody
signed in every field but `notFollowed` fails with `not-signed-in`.

| Field | Answers |
| --- | --- |
| `ties` | The people the account has a tie with, by unit and then account: the rows (at most 500) and whether there are more. |
| `tie(peer, unit)` | One of them, or null. One beyond the 500 held is asked of the node by itself, once, and held (at most 64 such; a query that asks for more at once fails with words). |
| `settings` | Requests only or not, and whether favors can be recorded on this network. |
| `history(first)` | What was recorded, the newest first: the newest 50, or as many as `first` asks for (at most 200), and whether there are older ones. An entry's `id` is the account's own number of it. |
| `requests` | The account's requests that the chain lists (at most 200): one that can be used, or one that ran out and was not withdrawn. Each with its secret where this device made it and still keeps it. One that was used or withdrawn is not listed. `chainTime` is the chain's own time the list was read at: a request whose `expiresAt` is before it has run out; of the others it does not say. |
| `notFollowed` | Null while the service's events are followed. Otherwise why what is answered does not follow the chain by itself now: the kind and the words of what the subscription ended with, as the host said it (`lost`, `too-slow`, `reset`, `no-place`, or another), or that another account signed in and its own subscription has not begun. It is about nobody's records, and is answered signed in or not. |

A kind is a number (`favor_client_api::live::kind`), a unit its code, an
amount a whole number and a request's name its bytes. An account is its
name, because a view shows it: the plugin holds numbers and asks the host
for a name only to word an answer.

A FIELD THAT COULD NOT BE ANSWERED NOW (the node refused the read it needs,
the host could not say what an account is called, the device's table could
not be read) fails with the words of that failure, and THE QUERY STAYS
OPEN: it is answered again when something it selects changes, which is when
it asks again. No failure is dropped, and none is answered as an empty list
or a name left out.

WHAT AN ANSWER IS MADE FROM. The plugin holds the signed-in account's
picture of the service (`client-plugin/src/held.rs`, which asks nothing of
anybody; `picture.rs` does the reading). A part (the ties, the settings, the
requests, the history) is read from the query service when a query first
selects it; from then on the service's UI events keep it current. An
`Extended` replaces the tie or begins it; a `Recorded` or `Returned` adds
what moved to a tie that is held and is dropped for one that is not; an
event of a block a part was already read at is not added a second time; an
event that arrives while a part is being read waits for that read.
WHAT MOVED IS ADDED ONCE, BY THE ACCOUNT'S OWN ENTRY NUMBER: the ties and
the history are read with `newestEntry` in the same answer; of the events
that carry an entry's number (`Recorded`, `Returned`, `Invited`: every entry
that takes a number is said to its account in one of them) the next is
folded, one that is not newer is dropped (an event given twice changes
nothing), and a gap, which means an event was missed, marks the part as to
be read. An `Extended` has no number and is held against the block the tie
was read at. AN ANSWER OF THE NODE SAYS ITS BLOCK: one the host did not
stamp is a failure, and nothing of it is held; one of an earlier block than
an event already folded, or, while the events are followed, than the
subscription's answer (the events come from the block after it), is not
taken, and the node is asked again. An event
that is an entry of a history (`Recorded`, `Returned`, `Invited`) is folded
only by the account it names, under that account's own number; a request
that was used (the `Recorded` of the one it was for names it) or withdrawn
(`Withdrawn`) is taken out of what is held, as the chain deleted its row. No event
makes the plugin read again, it has no timer, it does not sleep and it
never reads "to be sure". While the chain's events do not arrive
(`followed` is false in the answer, and `notFollowed` says why) a part is
read again when it is asked about. When another account signs in, its
picture carries nothing of the subscription made as the account before: it
is not followed until the node sends the events of its own.

WHAT THE PERSON JUST DID. `extend`, `set_receiving`, `create_request`,
`revoke_request` and `record_return` change what a query is answered at
once: the row or the setting has `pending` true (and so has the answer)
until the chain's own word of it arrives, which is the service's event or a
read made after the block it was applied in; a refused one is taken back.
NO OUTCOME IS GUESSED: one whose failure does not say that nothing was
applied (no reply came), or that the host says was applied in no block it
names, shows no more, and what it shows in is the chain's to say: by the
service's event while the events are followed, and otherwise by one read
of the parts it shows in, made by the queries that select them.
A request withdrawn here is not listed from that moment (the answer has
`pending` true until the chain's word), and is listed again if the chain
refuses.
Good will extended to somebody the account has no tie with yet is not shown
as a row before the chain's word (the other side of a tie is the service's
to say). `record_favor` shows nothing early: what a favor moves along its
way is the service's to say.

### Signing in and events

`login({"user": ..., "service": ..., "chain": ...})` is the host's.
`favor.events` has one event, `changed()`: something of the signed-in
account's changed by a command made here, so read again what is shown.

## The terminal view

`clpsi` opens the app's `/cli/cli.wasm`; the web terminal runs the same
file. It is a view of the client plugin and nothing else.

| Screen | Keys |
| --- | --- |
| People (opens here) | Up, Down; Enter: one tie; `e` extend good will; `f` record a favor; `t` a favor returned; `h` history; `q` requests; `s` settings; Esc leave |
| One tie | `e` change good will; `x` end it (asks `y`); `f` record a favor they showed you; `t` record a favor returned; Esc back |
| History | Up, Down; `m` older; Esc back |
| Requests | Up, Down; `n` new request; `v` revoke (asks `y`); Esc back |
| Settings | `o` request only on or off; Esc back |
| A form | type; Tab next; Enter go on; Esc back |
| A quote | `y` record it; Esc back |

WHAT IT SHOWS IT READS THROUGH LIVE QUERIES on the plugin (see "Live
queries"), prepared when the view is built (`cli-view/src/queries.rs`,
`pql_query!` against `client-plugin/api/schema.bin`: a query that no longer
fits the schema does not build). One, of the people and the settings, is
open for as long as the view is; the history's and the requests' are open
while their screen is. Every answer is drawn as it comes, so a tie the other
side changed, or a favor somebody recorded, is on the screen with no key
pressed. The view reads nothing itself: not after a command (it says the
command's sentence, and the open query's next answer has what changed), and
not on a timer.

- What the person just did and the chain has not yet said is drawn with
  `(waiting for the chain)` after its row, and as it stands once the chain
  says it.
- The people and the requests come whole in one answer (the plugin's bounds:
  500 and 200) and are scrolled. The history is the newest 50; `m` asks for
  50 more (the query is opened for more, at most 200).
- There is no "read again" while the plugin follows the chain. While it does
  not, the view says "Not updating by itself right now. r reads again." and,
  after it, why in the plugin's words (`notFollowed`); `r` opens the view's
  queries anew, which is when the plugin reads.
- NO CLOCK OF THIS DEVICE IS ASKED. Whether a request ran out is said by the
  chain's own time its list was read at (`chainTime`), and by nothing else.

The Requests screen lists the requests that are still there, each with when
it runs out. "ran out" stands before that only where the chain's own time
the list was read at, which the heading says, is past it; of the others the
screen says when, and nothing of whether (the chain's time now is that or
later, and whether a request can still be used is the chain's to decide). A
used or withdrawn request is not listed
(the chain deletes it; a used one's trace is the favor in History), and `v`
withdraws whichever is chosen, run out or not.

An amount is shown by ONE RULE (`shown` of `favor-core`, which every
sentence of the plugin and every row of the view calls): at least two
decimal places where the unit has two or more, all of the unit's places
where it has fewer, and beyond that no trailing zeros (`3.50 HOUR`,
`200.00 PSI`, `1.2345 PSI`, `0.001 BTC`, `7 JPY`); exact, never rounded.
The unit's letters and places come from the plugin's list of units, which
the view reads once. A form's fields are THE ONE PLACE WHERE TYPED WORDS BECOME A
UNIT AND AN AMOUNT: the unit by its letters (`USD`, in either case), the
amount as digits with at most the unit's places after a point (`1.5` of
`USD` is 150 steps; `JPY` takes no point). It is exact: no floating-point
number is made and nothing is rounded (`typed` of `favor-core`: the rule is
there, and the view calls it).
What is not a unit, or not an amount of it, is said before anything is
asked of the plugin.

## The page

`ui/` is the web view: a React page that is a view of the client plugin and
nothing else (`clientPlugin()` of the host's library). It asks no service,
no other app's host and no GraphQL; names and pictures come through
`profiles` above, and a picture's file through the page's own host.

It is people-centred. It opens on everyone you have a tie with, in every
denomination at once (a unit's letters are a label on a figure, never a
choice that could hide somebody), so an invite's favor shows to both people
the moment it is accepted.

EVERY CALL IT MAKES IS TYPED BY THE PLUGIN'S INTERFACE (`ui/src/plugin.ts`:
each method's arguments and result, as `client-plugin/api/src/lib.rs`
declares them), and nothing is handed on untyped: a call the plugin does
not have, or an argument it does not take, stops the page's build (`tsc`).
A unit goes to the plugin by its code and an amount as a whole number of
the unit's smallest steps, sent as its digits. What the plugin gives is
read in one place (`ui/src/record.ts`) into what the page holds: every
amount a BigInt, each record with its unit's letters and places, taken from
the plugin's `units()` (read once). A person types a unit by its letters
(`usd`, `PSI`) and an amount as they would write it (`19.5`); the page
looks the unit up among the plugin's and reads the amount by THAT unit's
places (`ui/src/money.mjs`), and says what is not a unit of Favor's, or not
an amount of it, before anything is asked of the plugin. Nothing is a
floating-point number and nothing is rounded.

| Place | Path | What it has |
| --- | --- | --- |
| People | `/` | Each person (picture or identicon, name, account, "Invited you" / "You invited") with, for each denomination: favors they have shown you, favors you have shown them, good will you extend, good will they extend, can flow to you, can flow (back) to them. "Extend good will" to anyone by account name; "Record a favor" from anyone. |
| A person | `/person/<account>` | The same figures larger, how favors pass through, the history with them, and: extend, change or end good will; record a favor they showed you (a quote is shown first); record a favor they returned (only where you have shown them favors); good will in another denomination. |
| History | `/history` | Everything recorded for you, the newest first, a page at a time; an invite's entry is marked. |
| Requests | `/requests` | Ask someone to record a favor: make a request, share its link (also as a code to scan) or its secret, revoke it. One that ran out stays listed, marked so, until it is revoked (the service keeps it until then). |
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
1002)`: PSI, by its code), and "Extend 200 PSI" (`extend`) or "Not now".

A request's link is `https://favor.<network>/#record?from=<account>&unit=<code>&amount=<steps>&request=<secret>`:
the unit by its code and the amount in whole steps of it, as the plugin has
them (`unit=1002&amount=50000` is 5 PSI; no `amount`: any amount), and the
secret as its 64 hex digits. All of it is in the fragment, which is sent to
no server. It opens "Record a favor @account showed you", filled in, once
the plugin's units are read (the form writes the amount by the unit's
places). A link of the earlier form (`symbol=`, a decimal amount) opens
nothing.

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
Neighbours are read lazily from the account-and-unit indexes; a search
looks at no more than 20,000 directed ties and 50,000 work labels and
otherwise answers that no way was found.

A quote holds the whole way in a sealed envelope: 491 bytes of one fixed
layout (`service/src/crypto.rs`), whatever the way is. First what it says of
the favor, 99 bytes of numbers and bytes at fixed places (the two accounts,
the unit's code, the amount and the total in the unit's steps, when it runs
out, a request's name, the 16 bytes of the reference); then a fresh 192-bit
nonce, seven fixed-size encrypted slots (unused
ones are random padding) and an outer HMAC over all of it. Each used slot
names a tie, an amount and the tie's revision, under XChaCha20-Poly1305 with
a key derived from the service's secret, the record's context, the account
and the position. Bytes that are not exactly such an envelope are refused.

`pay` carries the envelope and the summary the person approved. It
authenticates the envelope, walks at most seven rows, checks room, parts
kept, revisions, the receiving setting and the request, and changes every tie
in one transaction. It never searches. A used `(payer, reference)` records
once: the second is refused (see "The reference, and what a repeated one
does"). Changing a tie's settings ends the quotes that used it.

The key is 32 random bytes in the service's state, provisioned by the
account `favor`. It is in no wasm, page or query answer. IT IS IN THE CHAIN:
as a row of the service's state, and as the argument of the `rotate_key`
transaction that set it, in that transaction's block. Rotating it ends
outstanding quotes. Validators and node operators who can read that state
or that block are inside the trust boundary: this is not privacy from them.

### What the key and a request's secret protect

Whoever can read the key (anybody who runs a full node can) is able to:

- read the way of every favor: each step of a quote's envelope is sealed
  under a key made from it, and the envelope is an argument of `pay`;
- seal an envelope of their own that `pay` accepts, with themselves as the
  one who records: a way that is valid but not the cheapest, good for up to
  300 seconds where a quote gives 60;
- USE A REQUEST FROM ITS NAME ALONE. `pay` never sees a request's secret: it
  checks that the envelope names a request that fits and that the
  envelope's tag is the key's. That a quote was given only to somebody who
  showed the secret is the query service's doing, and the key is the only
  thing on chain that says so.

A request's secret is also SENT TO THE NODE when a quote is asked for under
it (the plugin puts it in the query; the query service hashes it and looks
the request up). The chain's state never has it; the node that answers the
quote does, and so does whoever runs that node.

So a request that names nobody ("for whoever holds its secret") can be used
up by somebody its maker never gave the secret to: by a reader of the key,
or by the node a quote went through. They record, as themselves, a favor
the payee showed THEM, once, also where the payee takes only favors asked
for; the request's row is then gone and the person it was meant for is
refused. A request made for a named account can be used by that account
only, in either case.

What neither a reader of the key nor of a secret can do, because `pay`
checks these from the ties' rows and not from the envelope: record a favor
beyond a tie's room, pass one on over a side that does not pass favors on,
keep another part than a side set, go twice through one account, or record
as another account. This is as the code is today; whether it should stay so
is gofractally/psibase#3162.

Queries answer only about the caller's own ties and history. Somebody who
passed a favor on sees the two people next to them, the amounts and what they
kept, and never the note. There is no public graph.

Nobody passes a favor on over a tie they have not set their own side of.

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

# native
cargo test -p favor-core
cargo test -p favor --lib
cargo test -p r-favor -p favor-client-plugin -p favor-client-api
cargo test -p favor-cli-view
```

`favor-cli-view`'s `tests/wasm.rs` reads the BUILT view
(`client-plugin/dist/cli/cli.wasm`): build the view first, as above. Without
the file the test fails, and says how it is built.

(On a Mac, where the workspace's default target is wasm, add
`--target aarch64-apple-darwin` to the native ones.)

### The tests that read what the real invite service passed

Seven chain tests of `service/src/invite_tests.rs` read an amount the REAL
invite service passed or printed. They expect the token's own number (200 PSI
is 2,000,000; the preview says `200.0000`, a host's invite `0.0000`), which is
what the invite service passes since its `favorDecimals` became the 4 places
of `PSI`. They take `InviteService` from the tools folder's packages
(`PSIBASE_DATADIR`), so that package has to be one built from a tree with that
change: with an older one, six read an amount 10,000 times too large and the
seventh `0.00000000`.

- `a_gift_invite_creates_a_funded_account_and_records_the_favor`
- `an_inviter_uses_its_own_invite_at_once`
- `an_inviter_makes_and_uses_an_invite_in_one_transaction`
- `after_an_invite_both_are_told_the_favor_and_good_will_flows_back`
- `a_chain_booted_from_prod_default_signs_up_by_invite`
- `a_chain_booted_from_priv_default_signs_up_by_invite`
- `a_host_invite_creates_a_funded_account_and_records_no_favor`

Nothing in Favor scales to suit Invite, and nothing here is skipped.

The other twelve tests with the real invite service read no such amount and
pass, and so does every test of an invite's favor that sends what the invite
service would send (`contract_tests.rs`: the line it makes, that it is in
`PSI`, who may send it, the newcomer's good will after it).

`test/live.py` and `test/seed_demo.py` are from before the queries moved to
pql and before units: they ask for fields that are gone, send symbols and
decimal text, and have not been brought over.

## What changed from the earlier Favor

Before, and still: ties with good will each way, favors recorded directly or
by way of others, parts kept for passing on, returns, one-use requests,
request-only receiving, sealed quotes.

- The query service held a GraphQL server; it answers pql only now.
- The plugin was a component with WIT bindings (and a second build for older
  chains); it is one client plugin on the current model, and both old ones
  are gone.
- New: a terminal view.
- New: an invite's favor is told to both people in favor words, by kinds of
  its own.
- Nothing that is bytes or a number is text any more: a request's name and
  its secret are 32 bytes, a reference is 16 bytes of the host's randomness,
  a receipt's kind is a number. No note is reserved.
- New: lists page both ways with cursors, each page reading only its rows.
- Units are built in and typed: a tie was in a SYMBOL the two made up (2 to
  12 letters) and an amount was decimal text with eight places; a unit is now
  one of the built-in ones, by its code, and an amount a whole number of its
  smallest steps, in every table, action, query, quote and plugin call. A
  sealed quote was JSON text; it is bytes of one fixed layout. There is no
  migration: a chain that has the earlier Favor boots fresh.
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
| A note and a reference could be given. | Note in the form; a request's secret under "More options". The reference is the plugin's own (16 bytes of its host's randomness), and nobody types one. |
| Returns were recorded from the tie. | "Record a favor @x returned", offered where you have shown them favors. |
| Requests: made, listed, shared as a link and a code to scan, revoked. The page made and kept the secret. | The same four; the plugin makes and keeps the secret. The link's form changed (see "The page"). |
| "Request only" was a setting. | Settings: "Only favors I asked to be recorded". |
| The page kept its own names for people. | Names and pictures are Profiles', asked through the plugin; none are kept here. |
| A demonstration mode with made-up people (`?demo=1`). | Gone. |
| Its own header, layout, fonts and palette; reached the chain by the older supervisor. | No header in the dock, the dock's scheme, the system's fonts; a view of the client plugin. |
