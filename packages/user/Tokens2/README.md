# Tokens2

A token ledger whose pages stay current without asking again: a page runs one query, then applies the events the node streams to it. Funds are in an account's own balance or in an **escrow**, where one account holds them for another, and one action moves them between any two such places. The design is gofractally/psibase#2325.

It is installed on the account `tokens2`. It replaces the `tokens` service and takes its name once everything that calls `tokens` has been ported; until then both are installed and nothing in the tree calls `tokens2` but `symbol`.

This file says what is built. Where something is designed but not built, it says so.

- [Addresses](#addresses)
- [One action moves funds](#one-action-moves-funds)
- [An escrow's settings, and offers](#an-escrows-settings-and-offers)
- [Transfers that wait](#transfers-that-wait)
- [Accept, ask, reject](#accept-ask-reject)
- [Memo and data](#memo-and-data)
- [Layout](#layout)
- [Tables](#tables)
- [Actions](#actions)
- [Events](#events)
- [The live view](#the-live-view)
- [Symbols](#symbols)
- [Icons](#icons)
- [Payment requests](#payment-requests)
- [Testing](#testing)
- [Not built yet](#not-built-yet)

## Addresses

Where funds are is written `trustee.beneficiary[.type[.tag]]`: the trustee holds them for the beneficiary.

| Address | What it is |
|---|---|
| `alice.alice` | Alice's own balance: what she can spend |
| `exchange.alice.16` | What the exchange holds for alice, in an escrow of the exchange's type 16 |
| `vserver.alice.2` | Alice's fuel, held by the resource service |
| `alice.bob.1.<tag>` | A transfer alice sent bob that waits for him to accept it |
| `cred-sys.cred-sys.2.<tag>` | One of many escrows between the same two accounts, told apart by a 16-byte tag |

Types 0 (none), 1 (a transfer that waits) and 2 (fuel) are the service's; from 16 up a trustee gives them its own meaning. In an action an address is `{trustee, beneficiary, kind, tag}`, the tag empty or 32 hex digits.

Absent means zero. A balance or an escrow that is not stored is 0, and reaching 0 removes it (an escrow can be set to stay, which changes storage and nothing else).

## One action moves funds

`transfer(token, from, to, amount, memo, data, requireAck)`.

**Leaving `from`.** The trustee can always move what it holds. The beneficiary can where the escrow lets it withdraw. Nobody else can. An escrow that moves only in full gives up all of itself or nothing.

**Arriving at `to`.**

| `to` is | It |
|---|---|
| The sender's own balance, or the balance of the account that already held the funds as trustee | Lands. This is how a waiting transfer is accepted, cancelled or sent back, and how an escrow is released |
| A balance that accepts the token, and `requireAck` is false | Lands |
| A balance that accepts the token, and `requireAck` is true | Waits |
| A balance that asks (the default) | Waits |
| A balance that rejects the token | Fails, even if it would only have waited |
| An escrow that exists, from its trustee | Lands |
| An escrow that exists and takes deposits, from its beneficiary; or from anyone if it takes third-party deposits | Lands. A third party is refused if the beneficiary rejects the token and could withdraw from the escrow |
| An escrow that does not exist, of a type its trustee offers | Opens with the trustee's settings, under the same rules as the row above |
| An escrow that does not exist and is not offered, from its trustee | Opens with the default settings |
| An escrow, with `requireAck` | Fails: an escrow cannot acknowledge |
| A transfer that waits (type 1) | Fails: one is made only by a transfer that waits |
| Anything else | Fails |

"Waits" means the funds go to `sender.receiver.1.<tag>`: the sender holds them for the receiver until the receiver takes them or either sends them back.

## An escrow's settings, and offers

Five bits; an escrow with none of them is the default.

| Bit | Set | Clear (the default) |
|---|---|---|
| 1 one-way | Only the trustee moves funds out | The beneficiary may withdraw |
| 2 auto-deposit | Deposits land | Only the trustee adds to it |
| 4 third-party | Anyone may deposit (needs auto-deposit) | Only the beneficiary and the trustee |
| 8 keep at zero | The escrow and its settings stay when it is empty | It goes when it is empty |
| 16 partial | Funds may leave in part | Only all at once |

An escrow's settings are fixed when it opens. A trustee **offers** a type (`setOffer(token, type, settings)`): then anybody may open an escrow of that type with that trustee, for any beneficiary, and it gets the trustee's settings, never the depositor's. Without an offer only the trustee opens an escrow. Withdrawing an offer leaves open escrows as they are.

Fuel is all five bits; an exchange's deposits are auto-deposit, keep at zero and partial.

## Transfers that wait

A transfer that waits is an escrow of type 1 with the default settings, held by its sender for its receiver, so it is accepted, cancelled or sent back by the same `transfer`, and only whole. Its tag is the first 16 bytes of `sha256(sha256(transaction) ‖ from ‖ to ‖ token ‖ amount ‖ memo ‖ data)`: two transfers alike in everything within one transaction, the amount included, wait as one, and any others are separate. The escrow keeps the memo and data of the transfer that made it.

The receiver need not accept it to use it: it can send the waiting funds on to another address.

## Accept, ask, reject

Each account says, for each token, what happens to deposits to its own balance: they wait (ask, the default), they land (accept), or they fail (reject). `setState(token, state)`. It is the account's own and nobody else is told. Accepting a token is agreeing to its terms; there is no setting for all tokens at once.

Changing it does not touch what the account holds or what already waits: an account that now rejects a token can still accept or send back what was waiting.

## Memo and data

A memo is text of at most 80 bytes, for people. `data` is at most 256 bytes of pjson, for the services involved (an order, a bill); the service checks that it is well formed (`psio::pjson::lazy::validate`: tags, sizes, counts, offsets, depth) and stores nothing of it but what an escrow's opening transfer carried. It does not check that a frame is the one canonical encoding of its value: psio's encoders (`to_pjson`, `from_json`, the JS `pjsonEncode`) write that form, and the check for it re-encodes the frame, which brought 75 KB of code and tables into this service, a third of it, to judge a blob the service never reads (measured with the psio pin of 2026-12-01: 230,291 bytes before, 305,112 with the strict check). A reader that needs the canonical form checks it. A chain test (`a_transfers_data_is_well_formed_pjson`) holds the rule with examples of what is taken and what is refused.

## Layout

| Crate | What it is |
|---|---|
| `core/` (`tokens2-core`) | The rules, the events and the view, with no dependency on the chain. Everything else is a binding of this. |
| `service/` (`tokens2`) | The service on chain: tables, calls to `accounts`, `nft`, `sites` and `transact`, and events. |
| `query-service/` (`r-tokens2`) | GraphQL on `tokens2+1`: the query that starts a view, public token details, stored history. |
| `plugin/` (`tokens2-plugin`) | The app's logic in the browser: transactions, the live view, amounts as people write them. |
| `ui/` | The wallet. |

The rules are written once, in `core/src/actions.rs`, against a trait (`core/src/ledger.rs`) that stands for storage and for the other services. On chain the trait is the database; in tests it is a few maps. That is what makes the invariant below testable without a node.

## Tables

| Table | Key | Holds |
|---|---|---|
| Settings | | The last token number |
| Token | id (also by NFT, and by symbol) | Precision, flags, the ownership NFT, issued, burned, the most that may be issued, and the symbol the symbol service has put on it |
| Icon | token | The icon's hash and type |
| Record | (account, token) | What the account can spend; the totals it holds for others and others hold for it that it could withdraw; accept, ask or reject; the escrows it may withdraw from that have no tag (up to 16, kept in the record so that a deposit at an exchange or a savings pocket costs no extra row; one opened when the record is full has a row instead, so that nobody can fill an account's record to shut it out); its offers as a trustee (at most 16) |
| Escrow | (beneficiary, token, trustee, type, tag) | Every other escrow: those the beneficiary cannot withdraw from (fuel), and those with a tag |
| Pending | (beneficiary, token, trustee, tag), also by (trustee, token, beneficiary, tag) | Transfers that wait, with their memo and data |
| Owned | (account, lowest token number) | A stretch of the account's list of the tokens it controls and those offered to it: at most 128 entries in the order of the tokens' numbers, each one number (twice the token's, plus one if it is only offered; so a token's number has 31 bits). One record for most accounts |

A record with nothing in it is not stored.

Every key starts with the account whose list the rows are, then the token. So each of an account's lists, of all its tokens or of one, is a range of one key, read a page at a time from either end, and no list is ever read whole or filtered to find some of its rows. A list can be asked for in the order of its key and in no other; anything else would be a read of all of it.

For every token, at every moment: what was issued less what was burned equals the sum of every balance and every escrow, and each account's two totals equal the sums of the escrows they describe. The tests check this after every action.

## Actions

| Action | Who | What |
|---|---|---|
| `create(precision, max_issued)` | Anyone | A new token; its ownership NFT goes to the sender |
| `mint(token, amount, memo)` | The owner | Into the owner's balance |
| `burn(token, amount, memo)` | A holder | From the sender's balance |
| `recall(token, from, amount, memo)` | The owner | Destroys funds at any address, a balance or an escrow, in part if it likes. Refused once the token is unrecallable |
| `transfer(token, from, to, amount, memo, data, requireAck)` | See above | |
| `setState(token, state)` | Any account, for itself | 0 ask, 1 accept, 2 reject |
| `setOffer(token, type, settings)` | A trustee | Offers a type of escrow; no settings withdraws the offer |
| `setTokenConf(token, index, enabled)` | The owner | 0: unrecallable, which cannot be turned off |
| `setIcon`, `removeIcon` | The owner | |
| `setSymbol(token, symbol)` | The `symbol` service | Which symbol the token has; none takes it off |
| `getToken`, `getBalance`, `getEscrow`, `getOffer` | Other services | `getBalance` answers the account itself and the token's owner; `getEscrow` the escrow's trustee, its beneficiary and the token's owner; anybody else is refused both. `getToken` and `getOffer` are public |

An amount is a `Quantity`, a token's precision a `Precision` (at most 8 decimal places, which is what a 64-bit amount can use) and a memo a `Memo` (at most 80 bytes): the types of the service this one replaces, in the actions and in what the reads return. An argument outside its type is refused before the action runs.

There is no token of the network's. A service that takes payment says which token it takes in its own settings (the symbol service: `symbol.setSaleToken`); nothing here names one for everybody.

Other services call this one through its declarations: `rust/psibase/src/services/tokens2.rs` and `include/services/user/Tokens2.hpp`, each checked against the service's schema by a test (`rs-tests`, `Tokens2-test`).

## Events

Thirteen, numbered as below. The first six are also stored as history; the rest only keep views current.

| # | Event | Sent to |
|---|---|---|
| 0 | Token created | Everybody |
| 1 | Token flags set | Everybody |
| 2 | Minted | The owner |
| 3 | Burned | The account |
| 4 | Recalled, with the address it was taken from, and that address's settings and whether it has a row | The owner and the accounts of that address |
| 5 | Transferred: `from`, the address the funds are at now (which is the waiting escrow if it waits), the amount, memo, data, and for each of the two addresses its settings and whether it has a row of its own | The accounts of both addresses |
| 6 | Supply: issued and burned | Everybody |
| 7, 8 | Icon set, icon removed | Everybody |
| 9 | A trustee's offer set or withdrawn | Everybody |
| 10 | An account's state for a token set | That account |
| 11 | A token's symbol set or taken off | Everybody |
| 12 | What a token is in an account's list of the tokens it controls from now on: not in it, offered to it, controlled by it | That account |

Every movement of funds is one `Transferred`, whatever it was: a payment, a transfer that waits, its acceptance, a deposit, a withdrawal, a fill. The ledger records where funds went, not who moved them. History is kept by the node: `activity` and `tokenLog` are this service's history events, which the node's indexer thread stores and indexes beside the chain's thread, as part of the block (gofractally/psibase#2311), and the wallet pages through them with the query service. On a network that bills, every transaction an account sends also moves its price out of the account's fuel (and sometimes part of it back): the query leaves those movements out of the account's own history unless asked for them (`fuelUse`), and fuel bought, given or taken out is always listed. An entry can be read once its block is the head (a block's history is adopted with the block), which is after the event of its transaction reached the page: so a read made because of the event is usually a block short. (What tells the wallet to read: its view has taken a movement that names the user, or was read anew. The view counts the first and says when it was read, `moves` and `since` on the wallet the plugin returns; whether anything the wallet shows changed is no guide, since funds moved between two holdings of one trustee change no figure and are an entry in history all the same.) The query says which block it was answered at (`headBlock`, asked beside `history`; the plugin's page carries it as `block`), and the wallet, which knows the block its view has come to, reads the lists it shows again while the first is before the second (`ui/src/hooks/use-history.ts`); the supervisor answers none of those reads from what it remembers. The query asks the events reader for the rows that name the account in any of the event's four account columns (`any_account = ?`), which the reader takes from those columns' indexes and merges in row order; an OR of the four columns is not planned over the indexes and reads the whole table. With one token asked for, the reader takes the rows from indexes over each account column together with the token (`any_account = ? AND token_id = ?`; `init` declares both sets with `addIndex` and `addCompositeIndex`), so an account's history in a token it has rarely touched costs what is returned, however much it did in others. Leaving out the account's own fuel use filters those rows afterwards. The reader stops a query that has visited 5,000 rows. (`init` declares the indexes when the service is first installed. A chain that had the service before the second set existed has to have those four `addCompositeIndex` calls pushed to it by `tokens2`; an index declared over rows that are already there is built in the background, and queries use the older plan until it is done.) Two cases the rule does not cover, both the node's: an event whose service had no schema listing it when its block began is indexed with a later block, and a block whose indexer could not run has no history (it is logged). For now a movement goes out twice, once as that history event (kept, streamed to nobody) and once in the compact form the live view applies (a UI event, kept nowhere). Next: the movement declared once, as a history event whose first argument is its audience, kept and streamed by the one call.

## The live view

A view (`core/src/view.rs`) is one reader's picture of the ledger: for each token the reader has a record of, what it can spend, the totals it holds for others and others hold for it, and whether it accepts, asks or rejects; the escrows the reader is the beneficiary of and the waiting transfers it sent; and the public details of every token those mention, plus any token the reader asked to watch.

- The query that starts a view (`view::snapshot`) reads the first hundred rows of each of the account's four lists. The query service serves each list as a root field that is a connection (`first` and `after`, or `last` and `before`; at most a hundred rows; a cursor is the row's key): `holdings` (the records, by token, each with the escrows kept in it), `heldForMe` (escrows with rows of their own: token, trustee, type, tag), `waitingForMe` (token, sender, tag) and `waitingFromMe` (token, receiver, tag); the last three take `tokenId` for one token's rows, `heldForMe` with a `tokenId` also takes a `trustee` for that trustee's escrows only (an account's own pockets are those it holds for itself), `holding(user, tokenId)` is one record by its key, and `escrow(tokenId, trustee, beneficiary, kind, tag)` is one escrow by its address, for its trustee, its beneficiary and whoever controls the token. Each row carries its token's details (`token`), a lookup by number. The plugin asks for the first page of all four and the watched tokens (`tokens(ids)`) in one query, so that they are read at one block. The answer does not say which block: whoever runs the query knows. The node's event socket runs it at the head block and says which with the answer.
- No list has a count: a count is a read of every row. `pageInfo.hasNextPage` says there is more, and the wallet then says "and more" in place of a number.
- A view knows how far each of its lists reaches (`View::reach`): to the end of the list, or through the key of the last row it read. An event about a row inside that stretch is applied; a row absent there was absent, so a new one starts from nothing. An event about a row past it changes nothing in the view. For that, `Transferred` and `Recalled` say of each escrow they name what its settings are and whether it has a row of its own (an escrow that may be withdrawn from and has no tag is in its beneficiary's record while the record has room, and in a row once it is full: only the service knows which). So the record's totals stay right when the view holds the record and not the escrow, and the view always knows which list a movement is in. `moves` counts every movement that names the reader, inside the view's reach or not.
- Today a view is only ever started from the first page of each list and does not read further: an account with more than a hundred rows in a list sees the first hundred, kept current, and "and more". Reading on (a further stretch of a list, read later than the first, with its own block so that no event is applied to it twice) is not built.
- Who is given it: the account itself, and nobody else. The query service takes the session of its own host for the user; a request made on another account's host that reuses this server, and one that came through another app's host (the node's `/proxy/tokens2/...`), are answered as for somebody who is not signed in. Another app reads a user's wallet through this service's plugin, which asks the user first.
- `View::apply_block` applies events of one later block, in the order they were emitted. It only adds, subtracts, replaces and removes; it never decides anything the service decided.
- A block's events come in one message or in several: the node sends them a transaction at a time while the block is being built, and the block's own event last. So the view keeps two block numbers, the block it was read at (`since`, which is in it whole) and the block it has come to (`block`, which it may be part of the way through), and `View::takes` says which events are still to be applied: those of a block after the first and not before the second. A further part of the block it has come to is applied like the first part; the node never sends a part twice. A block that is given up after part of it was sent arrives as a reset, and the page starts again from the query.
- The view holds a token's details only while something of the reader's mentions the token. When an event brings in a token the view does not hold, `missing_tokens` names it, and the caller reads that token as of the same block.
- If an event takes more than the view holds, the view was not complete; `apply_block` says so and the page starts again from the query.

The invariant, which the tests hold for every account and for a reader who is not signed in:

> `query(block n+1) == apply(query(block n), events(n+1))`, with the events of a block given in parts

where the query on the left is of the same stretch of each list as the view on the right holds (`view::snapshot_within`). It is held for views that hold everything and for views started with pages of one row and of two, which hold part.

The query and the events are one request on one socket. The client sends a query (`sub`, `service`, `body`) on the WebSocket at `/subscribe` on `x-events`, as a binary message holding the packed `EventSocketRequest` (nothing on the socket is JSON; what the node sends is the packed `EventSocketMessage`); the node runs the query as the signed-in account, answers on the socket with the block it read at (`result`), and then sends that service's events from the next block on under the same number (`events`). There is nothing between the answer and the first event to lose or to skip: no head block is looked up, no block is waited for, and no event has to be compared with the answer. If the node cannot send from that block (`gap`), or the chain switched forks (`reset`), or the socket closes, the client asks again. A node sends events to a limited number of sockets; past that it still answers the query, sends no events, and closes the socket with code 1013 a moment later. The wallet then shows what was answered, says it is not live, and asks again 30 to 60 seconds later until the node has a place.

The wallet's web page does not open the socket to the node, and since the first slice of its port (see The web page, below) it does not follow the stream at all: it reads the wallet from the wallet's CLIENT PLUGIN (`client-plugin/`), which holds the view under the supervisor's host, makes this one request itself, applies the events, and tells its views only that something changed. A page has no credential of its own; the host holds the user's query token and opens the socket for the plugin.

The legacy plugin still has `live.query`, `live.open` and `live.apply`, and the supervisor still has the relay they were used through (`queryOwnService`, `Supervisor/ui/src/own-events.ts`: the page was handed the answer and each block of events and gave them to the plugin, the view going back and forth as bytes). The wallet's page no longer calls any of them; they are not removed here (the legacy plugin leaves the page in a later slice, and other apps' legacy plugins call it).

## The web page

`ui/` is a React page (shared-ui, react-query). It is being moved from the legacy plugin onto the client plugin in slices; the terminal wallet (`cli-view/`) is a view of the same plugin, and both are held to one generated file of cases (`client-plugin/tests/view-cases.json`).

**Slice 1 (done): the reads and the live stream.**

- `ui/src/lib/store.ts` is the page's one store. It subscribes to the plugin's events first (`synced`, `stale`, `answered`, `liveness_changed`, `balance_changed`, `escrow_changed`, `token_changed`, `history_changed`, `owned_changed`, and the session changing) and then reads `home`, `accounts(0)` and `waiting_rows(page, false)` (every page the plugin's tables hold). When the plugin says something changed it reads those again (the plugin answers from its own tables): one read at a time, one more for whatever came meanwhile. Nothing is polled, there is no timer, and the tab is never reloaded.
- What the page draws of the wallet is the plugin's, as given: the head of the first screen (`Home`: "3 tokens", what waits, the newest transfer to decide), each of the user's accounts (`AccountRow.shown`: what, detail, amount, status, and what can be done), each waiting transfer (`WaitingRow.shown`), each movement (`ActivityRow`: its sentence, memo, amount and sign), and whether the wallet is kept current (`Liveness`: the pill is its `label`, with its `title` and `text` behind it). The history is `activity(token, address, fuel_use, page)`, of one token or of all, a page at a time going back; on `history_changed` the first page is read again and what is new is put in front.
- An account's name inside one of the plugin's sentences is written `@name`, and the page marks it (class `account-name`, `data-account`, one colour and weight, never broken across lines; a link where it is an app, as a keeper is) only where the record's `names` lists it. A memo is shown as written and never searched.
- The page no longer computes: which tokens are listed and in what order, the sums on a token's row, the words of a waiting transfer and whether accepting it is a first time, the sentence of a movement and its effect, the token's name where a row gives it, the words of the liveness pill, the sequencing of the stream and its retry schedule, and the catching up of the history after an event. Gone with them: `hooks/use-live-wallet.ts`, `lib/live-socket.ts`, `lib/activity.ts`, `hooks/use-history.ts`, `hooks/use-after-paint.ts` (it held a component's first question back until its first paint, because a legacy call holds the browser's thread; the two components that used it ask the client plugin now), most of `lib/history-merge.ts` and the plugin-answer schemas of `lib/schemas.ts`.
- **A visitor's page loads no client plugin.** The store is made (and with it the page connected to the client plugin's host) only once the legacy side says somebody is signed in (`hooks/use-wallet.ts` `useWalletStore(signedIn)`, `components/layout.tsx`). For nobody the page attaches to no host and `client-plugin.wasm` is not started or fetched for it: it loads what it loaded before the port. The sign-in card's sentence for nobody is the page's own constant (`NOT_SIGNED_IN`), which the shared cases hold to the plugin's text.
- **The account can change in the tab without a reload**, and the pages of the account that was stay on screen for a moment. The lists the page keeps per account beside the store (a history, the owned tokens) are kept under the account's name and are never answered for another: the store does not tell their listeners that a session ended, each read is made only while the store's wallet is that account's and its answer is kept only if it still is (`lib/account-reads.ts`), and a history's new head is merged only into a list that is there (it never makes one).
- **When the two views of who is signed in differ** (the legacy side says an account, the plugin's host runs as another or as nobody), the page asks BOTH once more (the legacy side who is signed in; the store whose wallet the plugin answers for, `WalletStore.asked`, which answers for the session that is current then); if they still differ after both answers it says so, "Your wallet could not be opened as @alice here. Sign in again to continue.", with a "Sign in again" button (the page's sign-in action), until they agree. The words are never drawn while either side is still being asked (a session that has not answered, the re-ask of both, the legacy side being asked again for any reason): the page shows the skeleton then, so an account switched in the tab does not flash them (`standing` in `components/layout.tsx`). It never shows another account's wallet.
- **How far the lists are read.** The store reads every list page after page as far as the PLUGIN'S TABLES hold it, for the legacy forms' checks as for what is drawn (`lib/plugin.ts` `all`; at most 1,000 rows of a list, ten pages of a hundred). The tables are not capped at a hundred: they START from the first 100 rows of each of the node's four lists (`core/src/view.rs:73` `PAGE`; `plugin/src/logic.rs:216`) and then grow with every row that appears within what they hold (`core/src/view.rs` `Reach`; a list held whole grows without limit), and the plugin's `Waiting` table joins two of those lists and its held table joins the escrows with rows of their own with those kept in the records. What the tables do not hold (a list that had more than 100 rows at the start, past its hundredth) is at the node: the plugin's lists go on there with a cursor that begins `n:` (`client-plugin/src/pages.rs:18`, `src/plugin.rs` `beyond`, one request per page), and the store does NOT follow it: for such an account a legacy form sees no balance of a token past the first hundred, as on the page before the port, and the first screen says "and more".
- Other reads that moved: a token's details and a token by name (`token`, `find_token`), the tokens the user issues (`owned_tokens`, read again on `owned_changed`), a keeper's terms (`custody`).
- **Every write is still the legacy plugin's, unchanged**: the same calls with the same arguments and the same toasts. A row's button takes its label and its arguments from the plugin's row and calls the legacy function. So the page loads both: the legacy supervisor's frame (asked for first) and, through that one frame, the host of the client plugin. A change now shows when its transaction is applied (the plugin's events), and the toast comes when the legacy call returns, which can be a moment later.
- What stays in the page until its forms are the plugin's (slice 2), and why: `lib/decimal.ts` (the forms' amounts), `lib/request-link.ts` (the forms' links, and `/invoice` and `/permission-request`), `lib/wallet.ts` (a token's name from its number, which tokens a form offers), `lib/schemas.ts` (the shapes those forms read), the offer made after a first accept ("Always accept ... from now on?"), and two raw reads the store makes for the forms' own checks only (`balances`, `held_for_me`). Standing permissions (`hooks/use-standing.ts`, Settings) stay on the legacy plugin.
- Not drawn yet, though the plugin's rows offer them: the forms of the user's own sub-accounts ("New account", "Put in", "Take out", "Say its name"). A sub-account is listed, and keeps the one action the page always had for it: "Withdraw" takes all of it back into the balance, now, with the legacy write (`ownWithdrawal` in `components/held-row.tsx`, from the raw row the forms' data has).
- **A token's figures on a wide window** are the three the page always drew, each a bold figure over what it is a figure of and only where there is some: "waiting for you", "waiting for others to accept", "held for you by others" (`AccountRow.totals`, in that order), then how what the user is sent arrives, with "Change". A balance row's status is what waits for the user and nothing else. What the account holds for others is said in one place, a token's Details, with its explanation. A token the plugin does not list (the user holds none of it) has no figures and still has the arrival chip with "Change", from the record the forms' data has of it and the default without one (the page's own copy of the plugin's three sentences, `ARRIVAL`, held to the plugin's by the shared cases).
- The user's own name (the head of the first screen, the empty wallet) is written as every account's name: `@name`, in the one style.
- Chromium first. On Safari the page still reaches the host through the legacy supervisor's frame; that own-app calls work there is not shown by anything in this slice.

**Words that changed with it** (the plugin's, the same in the terminal): every account's name carries `@`; a waiting transfer the user sent is taken back with "Take back" (was "Cancel"); a token's row says "25.5000 waiting for you" (was "+25.5000 waiting") and lists what is kept elsewhere as "5.0000 Kept by @exchange" (was "5.0000 held by exchange"); what a keeper holds reads "5.0000 · Kept by @exchange" (fuel: "· fuel") with the plugin's sentence under it; the plugin's line "account type 16" is NOT drawn, a type's number being no words for a person (they are still to be chosen) (was "5.0000 more is held for you by exchange."); the banner's hint is "Open it to accept or decline" (was "Tap to accept or decline"), followed as before by the count of the others (". 1 more is waiting."); an empty wallet says "You hold no tokens yet."; signed out, the card also says "Sign in to see what you hold.".

## Testing

| Level | What runs | What it shows |
|---|---|---|
| Rules | `core/src/tests.rs`, natively | The arrival table above, one test for each row, named after it (`to_a_balance_that_asks_it_waits_and_the_default_is_to_ask`, …); who may move funds out; a waiting transfer accepted, cancelled, sent back and passed on; offers; states; memo and data; mint, burn, recall; icons |
| The invariant | `query_plus_events_is_the_next_query`, natively | Over random actions (most chosen from the ledger's state so that they succeed), for each account and for readers who are not signed in: the events are packed, checked against their readers as a node checks them, unpacked, applied, and the result compared with a fresh query. Also: supply equals what is held, each account's totals equal the escrows they describe, and every way of moving funds happened at least 300 times |
| The bytes | `packed_events_carry_their_readers_and_read_back` | Each event packed and read back, with its readers |
| On chain | `service/src/tests.rs` (`cargo psibase test`) | One random sequence of 900 actions is played to the chain and to the model. The outcome of every action agrees (success, or the same refusal), and the stored rows of every table agree throughout |
| On chain, its size | `the_action_service_is_no_larger_than_it_was` | The installed wasm declares no more pages, has no more places that grow the memory, and no more bytes of code and data than the limits in the test (see The action service's memory) |
| Plugin | native tests in `plugin/` | The query's answer to a view, a view to what is shown; history entries named by where the funds went and their effect on the reader's own balance; a token named by number or symbol. A standing permission (`standing.rs`): both limits; that no stretch of the days holds more than the total, over a year of an app taking all it can; a clock set back; asking again; who may ask |
| The page's own logic | `ui/src/lib/*.test.ts` (vitest) | What the legacy write forms still compute: amounts, payment links. The store against a stand-in plugin (`store.test.ts`): it subscribes before it reads, reads again on a change (one read at a time, one more for what came meanwhile), voids everything when the session is another (and does not tell the per-account lists), keeps what it shows when a read fails, reads every list as far as the tables hold it and never on at the node. The per-account lists (`account-reads.test.ts`): with the account changing around a read of the history and of the owned tokens, nothing of the new account is ever kept or shown under the old one's name. The layout (`components/layout.test.tsx`): for a visitor the store is not started and the page does not connect to the client plugin; a lasting difference between the two views of who is signed in is said in words |
| The page against the plugin's cases | `ui/src/view-cases.test.tsx` (vitest) | Each case of `client-plugin/tests/view-cases.json` (`rows`, `waiting`, `activity`, and of `said` the first screen and the liveness) drawn with the page's own components: every text of its `says` is there, the names its record lists are marked and no other (a name inside a memo is not), each action the page can do is a button or a link. Not held yet: `forms`, `links`, receipts (the writes are the legacy plugin's), and the sub-account forms |
| On a node | `programs/psinode/tests/test_tokens2_live.py` | A node, the socket service, and connections signed in as two accounts and as nobody. Who is sent what: a connection that is not signed in is sent only public events; every movement is sent to the accounts of both addresses; an account's state is its alone; a recall is sent to the owner and the accounts of the address. Each connection sends its query on the socket and nothing else; the test records, for each, the socket's answer with its block, every block of events after it, and a query made over HTTP once the chain is quiet |
| The recording, through the plugin | `plugin/tests/replay.rs` | For every recorded connection, the first query with the recorded events applied by the plugin's own code is the last query |
| In a browser | `ui/e2e/wallet.mjs` (Chromium, two people with passkeys, a local chain) | Sign-up, create and mint, send and accept with its memo shown, always accept or just this once, a transfer that asks for acknowledgement, a token refused, history by page, a request link, a trustee (an account driven from the command line) holding funds for one of the two in an escrow they withdraw from and in one they cannot, a token with a symbol named by it everywhere and found by it, an owner putting a symbol on their own token and taking it off while another holder's open wallet follows, an owner buying a symbol onto a token with the network's token, and that nothing private is shown signed out |
| In a browser, from another app | `Www/ui/e2e/home.mjs`, steps s1 to s4 (the home page's app stands for the app that is paid) | A standing permission: an app with none is refused and can neither allow itself one nor read the user's; the wallet's page refuses a request that does not say everything, one made as another account, and limits that make no sense; allowed, the app takes payments with nobody asked and no visit to the wallet; more than one payment may be, more than is left, and a page that shows another account are refused and count for nothing; Settings lists what was taken with each memo; asked again, what was taken stays counted; taken back, the app is refused at once |

Run the native tests from `packages/user` with the host target, since the workspace builds for wasm by default:

```sh
cargo test --release --target "$(rustc -vV | sed -n 's/host: //p')" -p tokens2-core -p tokens2-plugin
```

The node test writes its recording to `/tmp/tokens2-recording.json` (or `TOKENS2_RECORDING`), and the replay test reads it from there; without a recording the replay test passes and says that it checked nothing.

## Not built yet

- **Policies** (section 11 of the design): a token naming a service that extends or overrides the token service's actions for that token, the mask, re-entry, and `policyEvent`. The earlier hook mechanism and its example (`TokFee`) were removed with the old design. Until this is built there are no untransferable tokens: the design makes them a policy. When it is built, `setSymbol` joins the actions a policy cannot touch: a token's name is not the token's to forge.
- The movement as one history event with its audience as its first argument, in place of a kept copy and a streamed copy.
- The dependents of `tokens` ported (the resource service, credentials, invites, the boot recipe), and the rename to `tokens`.
- A standing permission that follows the user between browsers (it is kept in the browser where it was given; see Payment requests).
- A view kept in a plugin instance that stays alive, in place of the supervisor's relay of events to the page.
- Reading past the first page of a list in a live view, and the wallet's pages paging through to it (see The live view). The plugin's `user-balances` for another app is likewise the first hundred.
