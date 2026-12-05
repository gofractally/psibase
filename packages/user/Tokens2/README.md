# Tokens2

A token ledger whose pages stay current without asking again: a page runs one query, then applies the events the node streams to it. Every amount of a token is at an address, where one account holds it for another (an account's own balance is the address it holds for itself), and one rule moves funds between any two addresses. The design is gofractally/psibase#2404 (`ONE-TRANSFER-DESIGN.md`).

It is installed on the account `tokens2`. It replaces the `tokens` service and takes its name once everything that calls `tokens` has been ported; until then both are installed and nothing in the tree calls `tokens2` but `symbol`.

This file says what is built. Where something is designed but not built, it says so.

- [Addresses](#addresses)
- [One rule moves funds](#one-rule-moves-funds)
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

Every amount of a token is at exactly one address, `{trustee, beneficiary, kind, tag}`: the trustee holds it for the beneficiary. The design, with its rule table, is `ONE-TRANSFER-DESIGN.md` (gofractally/psibase#2404); this is a summary of what is built.

| Address | What it is |
|---|---|
| `{alice, alice, 0}` | Alice's own balance. For a token's issuer this is its treasury |
| `{sender, receiver, 1, <tag>}` | The temporary escrow of a transfer that waits for its receiver |
| `{issuer, issuer, 2}` | Unissued: authorized less issued. A mint takes from it |
| `{issuer, issuer, 3}` | Retired: what was destroyed. A burn deposits into it; nothing leaves |
| `{exchange, alice, 16}` | What a trustee holds for alice under a kind of its own (16 up), on the terms it offers |

The service knows no caller: it has no kind, rule or name for an exchange, a billing service or anybody else. In an action an address is `{trustee, beneficiary, kind, tag}`, the tag empty or 32 hex digits.

An address has one row: `amount`, `terms` (what the address is, fixed when it opens) and `orders` (bits that change during its life). Absent means zero. Memo and data are in no row.

| `terms` bit | Set means |
|---|---|
| 1 | The trustee may withdraw |
| 2 | The beneficiary may withdraw |
| 4 | Somebody other than the two may deposit. On an own balance: accept |
| 16 | Own balance only: a deposit by anybody else is refused. Reject |
| 32 | The row stays when it is empty |
| 64 | All or nothing: funds leave only as the whole amount |

| `orders` bit | Whose |
|---|---|
| 1 | The trustee's standing order: every transfer out of the address emits a merkle event |
| 2 | The beneficiary's, likewise |
| 4 | Frozen, by the token's issuer: nothing arrives and nothing leaves, for everybody but the issuer |

## One rule moves funds

`transfer(token, from, to, amount, memo, data, flags)`. Mint is that transfer from the issuer's unissued address, burn that transfer to its retired address; accepting, refusing and cancelling a transfer that waits are that transfer out of its temporary escrow. There is no recall: the issuer makes an ordinary transfer from the address, by a right it has on every address of its token unless the token has given it up (`setTokenConf` 0, unrecallable).

**Leaving `from`.** The sender is its trustee and the row lets the trustee withdraw, or its beneficiary and it lets the beneficiary withdraw; an all-or-nothing row gives up all of itself or nothing; a frozen row gives up nothing. The issuer is bound by none of the three.

**Arriving at `to`.**

| `to` is | It |
|---|---|
| Frozen | Fails, for anybody but the issuer |
| The sender's own balance, or the balance of the account that held the funds as trustee | Lands |
| A balance that accepts the token, and `flags` does not ask to wait | Lands |
| A balance that rejects the token | Fails |
| Any other balance (ask, which is what an account with no balance row has) | Waits: the funds go to `{sender, receiver, 1, <tag>}` |
| The retired address | Lands |
| An escrow that exists, from its trustee or its beneficiary; or from anyone if it takes strangers' deposits | Lands. A stranger is refused if the beneficiary rejects the token and could withdraw from the escrow |
| An escrow that does not exist, of a kind its trustee offers | Opens under the trustee's offer, with the trustee's terms |
| An escrow that does not exist and is not offered, from its trustee | Opens with both withdraw bits |
| An escrow, asked to wait; a waiting escrow or unissued named as the destination; anything else | Fails |

**Only the trustee creates an escrow in its namespace**, an own balance included: a row is made by its trustee's own transfer, by its `setOrder`, or under its standing offer. So the first payment of a token to an account waits under its sender until the receiver takes it; an account opens its balance by accepting the token (`setState`).

`flags`: 1 a merkle event for this transfer; 2 wait for the receiver's acknowledgement. A merkle event is also emitted for every transfer out of an address with a standing order.

## Memo and data

A memo is text of at most 80 bytes, for people. `data` is at most 256 bytes of pjson, for the services involved; the service checks that it is well formed (`psio::pjson::lazy::validate`) and does not check that it is the one canonical encoding. Both are in the transfer's history event and UI event and nowhere else. A transfer that waits and is then accepted is two transfers, each with its own memo and its own history event; the two are found together as the activity of the temporary escrow's address.

## Layout

| Crate | What it is |
|---|---|
| `core/` (`tokens2-core`) | The rules, the events and the view, with no dependency on the chain. Everything else is a binding of this. |
| `service/` (`tokens2`) | The service on chain: tables, calls to `accounts`, `nft`, `sites` and `transact`, and events. |
| `query-service/` (`r-tokens2`) | GraphQL on `tokens2+1`: the query that starts a view, public token details, stored history. |
| `plugin/` (`tokens2-plugin`) | The app's logic in the browser: transactions, the live view, amounts as people write them. |
| `ui/` | The wallet. |

The rules are written once, in `core/src/actions.rs`, against a trait (`core/src/ledger.rs`) that stands for storage and for the other services. On chain the trait is the database; in tests it is a few maps.

## Tables

| Table | Key | Holds |
|---|---|---|
| Settings | | The last token number |
| Token | id (also by NFT, and by symbol) | Precision, flags, the ownership NFT, the issuer (the account that holds the NFT, written when `nft` says it moved), issued, retired, the most that may be issued, the symbol |
| Icon | token | The icon's hash |
| Address | (beneficiary, token, trustee, kind, tag) | amount, terms, orders: every balance, every escrow, every transfer that waits |
| Offer | (trustee, token, kind) | The terms the trustee offers |
| Owned | (account, lowest token number) | A stretch of the account's list of the tokens it controls and is offered |
| ByTrustee | (trustee, token, beneficiary, kind, tag) | Nothing. A display index in the write-only database, written when an address row with trustee and beneficiary different is made or removed; read by queries, never by an action |

No per-account totals are stored: a reader sums the rows it has read. The token's totals (authorized, issued, retired) are the only totals in objective state, and the transfer rule reads them.

For every token, at every moment: the sum of every address row equals issued less retired, and unissued is authorized less issued. The tests check this after every action.

## Actions

| Action | Who | What |
|---|---|---|
| `create(precision, max_issued)` | Anyone | A new token; its ownership NFT goes to the sender |
| `transfer(token, from, to, amount, memo, data, flags)` | See above | The one rule |
| `mint(token, amount, memo)` | The issuer | The same as a transfer from its unissued address to its balance |
| `burn(token, amount, memo)` | A holder | The same as a transfer from its balance to the retired address |
| `setState(token, state)` | Any account, for itself | 0 ask, 1 accept, 2 reject: the arrival bits of its own balance |
| `setOffer(token, kind, terms)` | A trustee | Offers a kind of escrow; no terms withdraws the offer |
| `setOrder(token, address, on, terms)` | A party of the address | Sets or clears its own standing order. Where there is no row, its trustee's call opens it, empty: an escrow set up before it is funded |
| `freeze(token, address, frozen)` | The issuer | Sets or clears the freeze bit. Setting is refused once the token is unfreezable |
| `setTokenConf(token, index, enabled)` | The issuer | 0 unrecallable, 1 unfreezable; neither can be turned off |
| `setIcon`, `removeIcon` | The issuer | |
| `setSymbol(token, symbol)` | The `symbol` service | Which symbol the token has; none takes it off |
| `getToken`, `getBalance`, `getEscrow`, `getOffer` | Other services | `getBalance` and `getEscrow` answer the address's trustee, its beneficiary and the token's issuer; `getToken` and `getOffer` are public |

Other services call this one through its declarations: `rust/psibase/src/services/tokens2.rs` and `include/services/user/Tokens2.hpp`, each checked against the service's schema by a test. A trustee that needs what it holds without entering the service reads the row by its key (`psibase::services::tokens2::held`).

## Events

| # | Event | Sent to |
|---|---|---|
| 0 | Token created | Everybody |
| 1 | Token flags set | Everybody |
| 2 | Transferred: both addresses, the amount, the flags, memo, data, the acting account, and the terms of each row that is an escrow | The accounts of both addresses |
| 3 | Supply: issued and retired | Everybody |
| 4, 5 | Icon set, icon removed | Everybody |
| 6 | A trustee's offer set or withdrawn | Everybody |
| 7 | An account's state for a token set | That account |
| 8 | A token's symbol set or taken off | Everybody |
| 9 | What a token is in an account's list of the tokens it controls | That account |
| 10 | An address's orders set (frozen, a standing order), with its terms | The accounts of the address |

The first three are also stored as history (`transferred`, `tokenLog`), which the node's indexer thread stores and indexes and the wallet pages through with the query service; the rest only keep views current. Every movement of funds is one `Transferred`, whatever it was. The history query can leave out what one trustee did by itself with what it holds for the account under one kind (`withoutTrustee`, `withoutKind`), which is how a wallet hides the billing service's per-transaction charges.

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

The page does not open the socket to the node; the supervisor does. A page has no credential of its own, so a socket it opened would be sent public events only. The supervisor holds the user's query token for the app, so it opens the socket, signs it in with that token, and sends the query to one service: the app of the page that asked, taken from the page's origin and never from the request, which carries the query's text and nothing else. It passes the answer and each block of events on to that page alone. The wallet gets the query's text from the plugin (`live.query`), hands it to the supervisor (`queryOwnService`, common-lib), gives the answer and its block to the plugin (`live.open`), and from then on hands each block's events to `live.apply` (`ui/src/hooks/use-live-wallet.ts`). Nothing is polled and nothing is read again after a write. One read is still the plugin's own, over HTTP: the details of a token that an event brings into the view (`missing_tokens`).

**This relay is a stopgap** for gofractally/psibase#2311 phase 4 (`Supervisor/ui/src/own-events.ts`). In the end state the events do not reach the page: the view is held by the plugin, under the supervisor, and the page is told only that it changed. Plugin instances do not yet stay alive between calls, so for now the view is handed back and forth as bytes. One gap is known: the supervisor learns that the user signed out or changed only at the page's next plugin call, so the wallet also stops and asks again whenever its own current user changes.

## Who controls a token

A token is controlled by whoever holds its NFT, which the `nft` service keeps and moves (offer, take back, take, burn): this service decides nothing about it and asks `nft` who the holder is whenever an owner's action comes. What this service adds is each account's list of the tokens it controls and the tokens offered to it, so that the list can be read without searching anything.

- `nft` tells an issuer of its NFTs' movements if the issuer asked: an issuer sets a mask (`nft.setNotify`), one bit for each kind of movement, and for each kind whose bit is set `nft` calls `nftMoved(nft, what, from, to)` on the issuer inside the action that made the movement. The call failing fails the movement: an issuer may refuse one. This service sets all four bits at its install and refuses none.
- An issuer is not told of what it does itself: it knows, and a service is not entered again while it runs (the rule for a policy asked about its own act: skip). The one movement this service makes is sending a new token's NFT to its creator; it records that as it makes it, as taken if the creator takes NFTs as they come and as offered otherwise.
- The list is in the order of the tokens' numbers, cut into records of at most 128 entries (`core/src/owned.rs`). A record's key is the account and the lowest number it may hold, 0 for the first; an entry goes into the record with the greatest such number not above its token's; a record that would pass 128 is cut in two. So a cursor is a token's number and stays good as entries come and go, a change touches at most two records, and there is no limit to refuse anybody at.
- `ownedTokens(user, first, after, last, before)` reads those records, for the account itself only.
- Each change of a list is said to its account as it happens, in an event only that account is sent (number 12): the token, and what it is in the list from now on (not in it, offered, controlled). A reader that holds the list applies it; whose act changed the list makes no difference.

## Symbols

A token is known by its number, and by a symbol if the `symbol` service has put one on it (`symbol.assign`; `symbol.newToken` creates a token with one). A symbol is 3 to 7 letters and never all digits, so the two cannot be confused.

- The `symbol` service owns symbols: it sells them, and decides which token each is on. When it puts one on a token or takes it off it tells this service (`setSymbol`, which only it may call). This service keeps the symbol with the token and reports the change to everybody (event 12), so a symbol is read with the token and a page that shows the token follows it live. A service reads only its own data: nothing here reads `symbol`'s tables, and this package does not need `symbol` installed. `setSymbol` trusts the account named `symbol`, whoever has it: where the Symbol package is not installed the name has to be one nobody can register, which the ReservedNames package of every default network sees to.
- The query service gives each token's symbol with its details, and finds a token by symbol (`tokenBySymbol`).
- The plugin gives the symbol with every token (`token-info.symbol`), names tokens by it in notices and on the home page's card, and takes either form wherever a person names a token (`queries.find-token`: `3`, `#3`, `cfe`).
- The wallet shows the symbol in capitals wherever it names a token, and "Token #3" for one that has none. It takes a symbol on Receive, in the address `/token/<symbol>`, and in a payment link (`token=cfe`). Links it makes carry the number, which never changes.

- A token's owner puts a symbol they hold on the token, and takes it off, on the wallet's Create & manage page. That is the symbol service's act, so the page calls the symbol service's plugin (`assign`, `unassign`, `free-symbols`), which hands the symbol's NFT over through the NFT app's plugin. The first time, the user is asked twice: whether the wallet may use the symbol app for them, and whether the symbol app may use the NFT app. Only the app the user is in, or an app it names, may ask such a question, so the wallet names the symbol app (`perms`' `set-allowed-callers`).

- A token's owner buys a symbol where the token is, on Issue: type a name, see whether it is free and what it costs, and buy it onto the token. The price is in the token the symbol service has named for its sales (`symbol.setSaleToken`). That token cannot be changed while any length of symbol is on sale, since their prices are amounts of it; with none on sale another may be named, and the service then stops taking payment in the earlier one (what buyers had paid in stays theirs to take back). Nothing is pulled from a balance: the wallet pays the price in to the symbol service (a deposit into what `symbol` holds for the buyer, `transfer.deposit` in the plugin), and then asks the symbol service to take the price from there and put the symbol on the token (`symbol.buyFor`). What is not spent stays the buyer's, shown as held for them, to withdraw. The two steps are two transactions; if the second does not happen, what was paid in counts toward the next try.

Not built: a symbol app of its own, and a screen for buying a symbol without a token to put it on (the service does it, `symbol.create`, paid like every other purchase from what the buyer paid in to the symbol service in the token it sells for; the wallet has no page for it). The boot names the network's token as the one symbols are sold for and puts symbols of 3 to 7 letters on sale (the Genesis package), so on a booted chain a symbol can be bought at once; `tools/tokens2-demo/sell-symbols.sh` is for a chain where a length is not on sale.

## Icons

An icon is a file in `sites`, named by its hash.

1. The owner's plugin, in one transaction: stores the image at a temporary path on the owner's own site; calls `setIcon(token, hash, kind)`; removes the temporary path.
2. `setIcon` asks `sites.getSize(hash)` (added for this) and refuses a missing file or one over 32 KiB, then links the file as `/icon/<token>` on the `tokens2` site. That link is what keeps the file stored: only this service can remove it.
3. The hash is in `IconTable`, and `IconSet` reports it.

The image never enters this service.

## Payment requests

Nothing about a request is on chain, and nothing about a permission either.

- **From a person.** The wallet builds a link, `/send?to=…&token=…&amount=…&memo=…`, that opens the payer's wallet with the transfer filled in.
- **From an app, one payment.** The app sends the visitor to the wallet's own page, `/invoice?to=…&token=…&amount=…&memo=…&return=…`. The wallet shows who is to be paid, how much and what for; the user pays or declines there and is sent back to `return` with `status=paid` or `status=declined`. `return` is followed only if it is a page of the payee's own site. What comes back in the address proves nothing: the app learns that it was paid from the chain.
- **From an app, without asking each time: a standing permission.** The app sends the visitor to `/permission-request?app=…&token=…&each=…&total=…&days=…&user=…&return=…`. The wallet shows the app, the token, the most one payment may be and the most the app may take in any stretch of that many days; the user allows or declines on the wallet's page and is sent back (`status=allowed` or `status=declined`). From then on the app's page calls the plugin's `standing.pay(token, amount, memo, expected-user)` and nobody is asked.
- **From a custodian's app: a deposit, or taking one back.** An app that holds funds for its users (an exchange, a bridge) sends the visitor to `/deposit?custodian=…&kind=…&token=…&amount=…&return=…`, or to `/withdraw?` with the same parts; the wallet's own list of what is held links to the same two pages. `amount` and `return` may be left out, and nothing else is read from the address: no memo, no tag, nobody else to hold it for. The address names the holding and suggests an amount. What the page says about the holding is read from the chain (the plugin's `queries.custody`): whether a deposit would be taken, whether the user can take back what is held and whether only all at once, and what is held now. A type below 16, a custodian that has not opened the holding to deposits, and a holding only its custodian moves are said before any button is offered. Nothing moves until the user presses the wallet's button, and the amount is theirs to change. Afterwards the wallet offers the way back: `return` with `status=deposited`, `withdrawn` or `cancelled` if it is a page of the custodian's own site, and otherwise that site's first page.
- **An app the user trusts with everything.** Another app's plugin calls this plugin's `transfer.send`. The user is asked once, by the permission app, whether to trust that app, and after that it sends without limit.

A standing permission, in full (`plugin/src/standing.rs`, the plugin's `standing` interface):

| | |
|---|---|
| Where it is | In the plugin's own store in the user's browser, for this network, by user, app and token. The chain holds nothing: the limits are nobody else's to read, and the user takes it back in the wallet's Settings with no transaction. In another browser the app asks again |
| Who is paid | The app's own account and no other |
| When | Only while the user is in that app: the caller must be the app whose page the user has open, not a plugin another app's page called on the way |
| From whom | The account the app is signed in as, which must be the account the app's page showed when it asked (`expected-user`): a page left open across a change of account charges nobody else |
| How much | One payment at most `each`; all payments in any `days` × 24 hours at most `total`. Payments are counted by day (UTC), and a day counts for `days` more days, so that the limit holds for every such stretch and not only for calendar days |
| Counting | A payment is counted before its transaction is sent and stays counted whatever becomes of it. Otherwise an app could keep its count low by closing its page between the node taking the payment and the browser hearing of it. A payment that fails therefore still uses up its part |
| Asked again | New limits replace the old; what the app has taken stays counted. The wallet's page says what the app already may take and has taken |
| What the user sees | Settings lists each app with its limits, what it has taken, what is left for now and its latest 32 payments with their memos, and takes a permission back |
| What the app sees | `standing.mine(token)`: its own permission and what is left; `standing.give-up(token)` |

Not built: a permission that follows the user to another browser. It would need a place to keep it that the user's devices share and nobody else reads.

To try both ways as a visitor: `tools/tokens2-demo/demo-chain.sh` makes a local chain (its boot makes the network's token, PSI, bills in it, and starts whoever signs up with 100.0000 of it and fuel), and `tools/tokens2-demo/store.sh` puts a small store on it (`storeapp/`, about 150 lines an app can be read from: one link to `/invoice`, one to `/permission-request`, one call of `standing.pay`). `store-check.mjs` walks it in a browser.

## The action service's memory

The rule for the action service, in its owner's words: "the tokens goal of staying under 64k with no growth... the tokens query service can grow, but the core contract needs limits so we can enforce strict 16 bit address space in the future. That means minimizing dynamic memory allocs whenever possible. If something risks breaking that guarantee then we need to carefully justify it."

- The 64 KiB is the service's **linear memory** while it runs: its data (copied in at every start), its stack and its heap, together one wasm page. It is not the size of the code, which is not in that memory.
- The service does not meet it yet. It declares 17 pages, 16 of them the linker's default stack of a megabyte; its data is about 23 KB; and its allocator can grow the memory (one `memory.grow` in the code). Making it meet the rule is its own piece of work.
- Until then a chain test, `the_action_service_is_no_larger_than_it_was` (`service/src/tests.rs`), reads the wasm that is installed and fails if the pages it declares, the places that can grow the memory, or the bytes of its code, its data or the whole module went up. A limit there is only ever lowered; raising one takes a commit that says what the bytes are for.
- What an action holds in memory at once is bounded by what a stored record may hold, not by how much an account has: a record's escrows without a tag and its offers are at most 16 each, and a record of an account's list of tokens at most 128 entries of four bytes, read into one buffer, changed in it and written from it. Reading a list is the query service's work.
- The service library adds to that, for every Rust service and so for this one (since `e88c6ccd5`): during an action it keeps up to sixteen table handles in a fixed array in the instance's zeroed memory, each with its prefix in place (20 bytes; a table's is 11), so that a table opened again in the same action is not opened through the `db` service again. It allocates nothing for this; a prefix longer than 20 bytes is not kept and is opened through `db` each time. The `db` service's `open` call still copies the prefix into a `Vec` for its argument, once per table per action. The first form of this cache used vectors and cost this service 748 bytes; the fixed array gave 330 of them back and all of the data.

## Testing

| Level | What runs | What it shows |
|---|---|---|
| Rules | `core/src/tests.rs`, natively | The arrival table above, one test for each row, named after it (`to_a_balance_that_asks_it_waits_and_the_default_is_to_ask`, …); who may move funds out; a waiting transfer accepted, cancelled, sent back and passed on; offers; states; memo and data; mint, burn, recall; icons |
| The invariant | `query_plus_events_is_the_next_query`, natively | Over random actions (most chosen from the ledger's state so that they succeed), for each account and for readers who are not signed in: the events are packed, checked against their readers as a node checks them, unpacked, applied, and the result compared with a fresh query. Also: supply equals what is held, each account's totals equal the escrows they describe, and every way of moving funds happened at least 300 times |
| The bytes | `packed_events_carry_their_readers_and_read_back` | Each event packed and read back, with its readers |
| On chain | `service/src/tests.rs` (`cargo psibase test`) | One random sequence of 900 actions is played to the chain and to the model. The outcome of every action agrees (success, or the same refusal), and the stored rows of every table agree throughout |
| On chain, its size | `the_action_service_is_no_larger_than_it_was` | The installed wasm declares no more pages, has no more places that grow the memory, and no more bytes of code and data than the limits in the test (see The action service's memory) |
| Plugin | native tests in `plugin/` | The query's answer to a view, a view to what is shown; history entries named by where the funds went and their effect on the reader's own balance; a token named by number or symbol. A standing permission (`standing.rs`): both limits; that no stretch of the days holds more than the total, over a year of an app taking all it can; a clock set back; asking again; who may ask |
| The page's own logic | `ui/src/lib/*.test.ts` (vitest) | Amounts, payment links, the wording of every kind of history entry from each side, which tokens are listed and which can be sent |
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
