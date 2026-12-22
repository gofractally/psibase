# Tokens

A token ledger whose pages stay current without asking again: a page runs one query, then applies the events the node streams to it. Every amount of a token is at an address, where one account holds it for another (an account's own balance is the address it holds for itself), and one rule moves funds between any two addresses. The design is gofractally/psibase#2404 (`ONE-TRANSFER-DESIGN.md`).

It is installed on the account `tokens`. The service that had the name before it is in `packages/deprecated/Tokens`, out of the build (gofractally/psibase#2428).

This file says what is built. Where something is designed but not built, it says so.

- [Addresses](#addresses)
- [One rule moves funds](#one-rule-moves-funds)
- [Memo and data](#memo-and-data)
- [Numbers and the history log](#numbers-and-the-history-log)
- [Layout](#layout)
- [Tables](#tables)
- [Actions](#actions)
- [Events](#events)
- [The live view](#the-live-view)
- [Names](#names)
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

The service knows no caller: it has no kind, rule or name for an exchange, a billing service or anybody else. In an action an address is `{trustee, beneficiary, kind, tag}`: two accounts, one byte (`Kind`) and one 64-bit number (`Tag`), 25 bytes, fixed for good. The tag is a number and never text: 0 is no tag, and a tag needs a kind other than 0. Written as text (a query sent as text, a cursor) it is its decimal digits; shown to a person it is nothing for 0, a name only at the user's own sub-account (where the tag is a name's code), and otherwise the number in decimal digits. The tag of a transfer that waits is made by the service: it is the transfer's own number (`Seq`, one value of the chain's sequence), so two transfers alike in everything wait as two rows.

An address has one row: `amount`, `terms` (what the address is, fixed when it opens) and `orders` (bits that change during its life). Absent means zero. Memo and data are in no address row: they are in the transfer's entry in the history log.

| `terms` bit | Set means |
|---|---|
| 1 | The trustee may withdraw |
| 2 | The beneficiary may withdraw |
| 4 | Somebody other than the two may deposit. On an own balance: accept |
| 8 | The trustee links the row's transfers by counterparty: each is on the chain of the trustee and each other account of the transfer (`transfersIn`). A trustee service's choice when the row opens |
| 16 | Own balance only: a deposit by anybody else is refused. Reject |
| 32 | The row stays when it is empty |
| 64 | All or nothing: funds leave only as the whole amount |

| `orders` bit | Whose |
|---|---|
| 1 | The trustee's standing order: every transfer out of the address emits a merkle event |
| 2 | The beneficiary's, likewise |
| 4 | Frozen, by the token's issuer: nothing arrives and nothing leaves, for everybody but the issuer |

## One rule moves funds

`transfer(token, from, to, amount, memo, data, flags, terms)`. There is no separate `deposit`: `terms` is the terms the sender expects of the escrow it pays into, 0 for nothing stated (no row has the terms 0); stated, a transfer into an escrow of somebody else's namespace is refused unless the row's terms, or those it would open with under the trustee's offer, are exactly these. Mint is that transfer from the issuer's unissued address, burn that transfer to its retired address; accepting, refusing and cancelling a transfer that waits are that transfer out of its temporary escrow. There is no recall: the issuer makes an ordinary transfer from the address, by a right it has on every address of its token unless the token has given it up (`setTokenConf` with the bit 1, unrecallable).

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

**Only the trustee creates an escrow in its namespace**, an own balance included: a row is made by its trustee's own transfer, by its `setOrder`, or under its standing offer. So the first payment of a token to an account waits under its sender until the receiver takes it; an account opens its balance by accepting the token (`accept`).

`flags`: 1 a merkle event for this transfer; 2 wait for the receiver's acknowledgement. A merkle event is also emitted for every transfer out of an address with a standing order.

## Memo and data

A memo is text of at most 80 bytes, for people. `data` is at most 256 bytes of pjson, for the services involved; the service checks that it is well formed (`psio::pjson::lazy::validate`) and does not check that it is the one canonical encoding. Both are in the transfer's entry in the history log (a row of the service, under the transfer's number, kept 18 months) and in its UI event, and nowhere else. A transfer that waits and is then accepted is two transfers, each with its own memo and its own log entry; the entry that ended it names the one that sent it (`Transfer.waited`), and a waiting row is read with its sender's memo (`AddressRow.transfer`: the row's tag is the transfer's number).

## Numbers and the history log

Every transfer takes one number from the chain's sequence (`psibase::get_sequence`): `(the block's time in seconds << 32) | count in the block`. `transfer`, `baseTransfer`, `mint`, `burn` and `issuerEvent` return it (`Seq`). It is the transfer's id, the order of history and the cursor of every list of history; a later transfer has a larger one.

Under its number each transfer has one entry in the history log (`core/src/log.rs`, `service/src/history.rs`): token, both addresses, amount, flags, the acting account, memo and data. A change to a token (created, a setting, proxies, cancelled, named, icon, history on or off, record removed, described, its halves said) and a swept row that held funds are entries too. Each account of a transfer's two addresses has the entry in its own list and in its list of that token; the token's issuer has it in the token's list only where the token lets its issuer see all and the issuer turned its history on (`setHistory`).

The rows are in the service's main state, written by the transfer (phase 1 of gofractally/psibase#2582; phase 2 moves them to an index service). A transfer between two own balances with no memo and no data writes 5 rows of 211 bytes, billed to the transaction's payer as 316. An entry is kept 18 months (548 days): each new entry removes up to two expired ones, and `cleanLog(n)`, which anyone may call, up to 64 more; the bytes freed are credited to the transaction that removes them. A waiting transfer older than that keeps its row and its funds and loses its memo.

The query service reads the log: `transfer(user, seq)`, `transfers(user, seqs)`, `history`, `tokenHistory`, and for a party's own services the actions `transfersOf(party, seqs)` and `transfersIn(party, token_id, counterparty, before, limit)` (newest first; with a counterparty it walks the pair's chain, which holds the transfers of rows whose terms have bit 8, from the pair's head row and then record by record, with no scan; a pair with no chain is answered an empty page). `history` takes no filter: a row's Details and the Activity view keep what they show from the pages they read, and can show fewer rows per page. A transfer is read by its parties, and by the issuer of a token that lets its issuer see all; nobody else.

## Layout

| Crate | What it is |
|---|---|
| `core/` (`tokens-core`) | The rules, the events and the view, with no dependency on the chain. Everything else is a binding of this. |
| `service/` (`tokens`) | The service on chain: tables, calls to `accounts`, `transact` and (for a proxied action) the token's issuer, and events. It calls neither `nft` nor `sites`, and there is no `symbol` service. |
| `query-service/` (`r-tokens`) | GraphQL on `tokens+1`: the query that starts a view, public token details, the history log. |
| `plugin/` (`tokens-plugin`) | The legacy wit plugin, kept compiling for the plugins and pages that still import it (Config, Explorer, Invite, Escrow, VirtualServer; the terms page). It has no function that changes a token's icon: that is the client plugin's alone. Its `src/logic.rs` is shared with the client plugin. |
| `client-plugin/` (`tokens-client-plugin`, API crate `tokens-client-api`) | The wallet's plugin: transactions, the live view, amounts and tokens as people write them (`client-plugin/README.md`). |
| `cli-view/` | The wallet on a terminal. |
| `terms/`, `terms-service/` | A token's terms page, and the service that serves it for an issuer that is a plain account (`TERMS-PAGE.md`). |
| `ui/` | The wallet. |

The rules are written once, in `core/src/actions.rs`, against a trait (`core/src/ledger.rs`) that stands for storage and for the other services. On chain the trait is the database; in tests it is a few maps.

## Tables

| Table | Key | Holds |
|---|---|---|
| Settings | | The last token number |
| Token | id | The token's record, which every action reads once, first: precision, settings, `proxies` and `may_proxy`, the issuer (the account that created it, for good), the most that may be issued, whether the issuance is cancelled (the time from which anyone may sweep it), and the token's public totals (transfers and custody moves, each with its volume as one 128-bit number, holders, the day of the last counted movement). Written when a setting changes and by a movement that changes those totals |
| Totals | token | issued and retired: a row of their own, so that a mint or a burn does not rewrite the record |
| Icon | token | The icon's handle: the 36 bytes of the content id of an image in the content store (the Files app, `ipfs`) |
| Name | token (also by issuer and name) | The name the issuer gave the token: one 64-bit number. A row of its own, of fixed size, so that the record every transfer reads is no larger for it |
| Words | token | What the issuer says the token is (`describe`): a display name (at most 32 bytes), a description (at most 60 characters) and the words on its coin's rim (at most 16 bytes), each one line. Text shown beside the token's unique name, never in its place. No transfer reads or writes it |
| Mark | account | An account's mark (`setMark`): the 36 bytes of the content id of an image in the content store, shown as the back of the coins of the tokens the account issues. No transfer reads or writes it |
| KindName | (trustee, kind) | What a trustee calls a kind of account it keeps (`nameKind`): at most 24 bytes, one line, for a kind from 16 up, across every token. No transfer reads or writes it |
| Halves | token | The two tokens a token stands for (`setHalves`: a pool's share). The issuer's word; the service does not hold it true. No transfer reads or writes it |
| Address | (beneficiary, token, trustee, kind, tag) | amount, terms, orders: every balance, every escrow, every transfer that waits. A stored key of 40 bytes and a value of 40, whatever the address: 117 billed bytes (`service/src/tests.rs`, `the_disk_a_transfer_uses_is_what_it_was`) |
| Offer | (trustee, token, kind) | The terms the trustee offers |
| Holder | (token, account) | What the issuer recorded for an account in advance of its accepting the token: approved or rejected |
| Issued | (issuer, token) | Nothing. A display index in the write-only database: the tokens an account issues, written once at creation |
| Accepted | (token, account) | Nothing. A display index in the write-only database: who accepted a token whose issuer sees all |
| ByTrustee | (trustee, token, beneficiary, kind, tag) | Nothing. A display index in the write-only database, written when an address row with trustee and beneficiary different is made or removed; read by queries, never by an action |
| Day | (token, day) | The token's totals at the close of a day on which it moved; kept 18 months |
| Log (100) | seq | One entry of the history log: a transfer with its memo and data, a change to a token, or a swept row. Written raw (`service/src/history.rs`); 19 bytes of key and 76 of value for a transfer with no memo and no data |
| PairHead (104) | (a, b), a < b | The number of the newest transfer that links the two accounts: the head of the pair's chain. Written only by a transfer that touches a row whose terms have bit 8 (billed 51 once for a pair; a linked transfer is 339 billed bytes for 316); removed with the record it names |
| ByAccount (101), ByAccountToken (102), ByToken (103) | (account, seq); (account, token, seq); (token, seq) | Nothing: the log's indexes. One of each of the first two for every account of the entry's addresses; the third only where the token's issuer keeps a history |

No per-account totals are stored: a reader sums the rows it has read. The token's totals (authorized, issued, retired) are the only totals in objective state, and the transfer rule reads them.

For every token, at every moment: the sum of every address row equals issued less retired, and unissued is authorized less issued. The tests check this after every action.

## Actions

| Action | Who | What |
|---|---|---|
| `create(precision, max_issued)` | Anyone | A new token. The sender is its issuer, for good; it starts with no setting and can never be proxied, so it is open to all |
| `createWith(precision, max_issued, settings, may_proxy)` | Anyone | The same, with its settings (`TokenSettings`: 1 unrecallable, 2 unfreezable, 4 uncancellable, 16 the issuer sees all, which is given here or never) and the groups of actions its issuer may come to proxy (1 transfer, 2 accept, 4 set-up, 8 read; given here or never). A token that may be proxied keeps the issuer's rights to take, freeze and cancel and lets its issuer see all |
| `createNamed(precision, max_issued, settings, may_proxy, name)` | Anyone | `createWith` and `setName` as one action: a token that has its issuer's name from the start |
| `transfer(token, from, to, amount, memo, data, flags, terms) -> Seq` | See above | The one rule. Returns the transfer's number. Proxied where the token proxies transfers |
| `mint(token, amount, memo) -> Seq` | The issuer | The same as a transfer from its unissued address to its balance. Never proxied |
| `burn(token, amount, memo) -> Seq` | A holder | The same as a transfer from its balance to the retired address |
| `accept(token)` | Any account, for itself | Accepting the token: agreeing to its issuer's terms. Opens the sender's balance, which is the record of it and is never removed. Refused where the issuer rejected the account in advance; where accept is proxied and nothing is recorded, the issuer's service is asked |
| `allowHolder(token, account)`, `denyHolder(token, account)`, `forgetHolder(token, account)` | The issuer | Records, in advance, that an account is approved or rejected, or takes the record away. The first two only while accept is among what the token may proxy; `forgetHolder` is never refused for an open token |
| `setState(token, state)` | An account that has accepted the token | 0 ask, 1 accept, 2 reject: the arrival bits of its own balance |
| `setOffer(token, kind, terms)` | A trustee | Offers a kind of escrow; no terms withdraws the offer |
| `setOrder(token, address, on, terms)` | A party of the address | Sets or clears its own standing order. Where there is no row, its trustee's call opens it, empty: an escrow set up before it is funded. With `on` false and terms that keep the row at zero (32), it opens empty with no order on it |
| `freeze(token, address, frozen)` | The issuer | Sets or clears the freeze bit. Setting is refused once the token is unfreezable |
| `setTokenConf(token, setting)` | The issuer | Turns settings on, for good: `setting` is the bits to turn on, any of 1 unrecallable, 2 unfreezable, 4 uncancellable (the values `createWith` takes). Nothing turns one off; 16 is fixed at creation and refused here; 8 (the issuer's history) is refused here and goes on and off with `setHistory`; none can be set while the token may still proxy anything |
| `setHistory(token, on)` | The issuer of a token whose issuer sees all | Turns the issuer's list of every transfer of the token on or off (setting 8; read with the query `tokenHistory`) |
| `cleanLog(n) -> u32` | Anyone | Removes up to `n` (at most 64) entries of the history log older than 18 months; answers how many. The caller's transaction is credited the bytes |
| `setProxies(token, proxies)`, `giveUpProxy(token, bits)` | The issuer | Which groups of actions ask the issuer's service first, within what the token may proxy; and giving that right up, for good |
| `baseTransfer`, `baseSetOrder`, `baseSetOffer`, `baseGetEscrow` | The issuer, while the group is proxied | The built-in rule, never proxied: how an issuer's service acts on this service's ledger |
| `issuerEvent(token, from, to, amount, memo, data)` | The issuer, while transfers are proxied | The issuer's own account of a movement in books it keeps: this service's transfer event with flag 128, and one log entry so marked; it returns the entry's number. Changes no address row; never a merkle event |
| `cancel(token, days)` | The issuer, unless uncancellable | Cancels the issuance, for good: every action of the token is refused from then on, for everybody |
| `sweep(token, rows, offers, holders, record)` | The issuer; anyone after the deadline | Removes what is stored of a cancelled token, at most 32 things a call; the record last, when no funds are left |
| `setIcon(token, handle)`, `removeIcon(token)` | The issuer | The token's icon: the 36 bytes of the content id of an image in the content store. The service checks that the bytes are a content id's ("not a content id"), and asks the content store for the file's size: a file the store does not have, or one over 32 KiB, is refused |
| `describe(token, display_name, description, rim)` | The issuer | What the token is, in its issuer's words: three short texts given together (at most 32 bytes, 60 characters, 16 bytes; each one line, a control character is refused). An empty one is none; three empty take the row away; the same words again change nothing. They are text beside the token's unique name: none is unique, none is its identity |
| `setMark(handle)`, `removeMark()` | Any account, for itself | The sender's mark: the 36 bytes of the content id of an image in the content store, under `setIcon`'s rule (a content id, a file the store has, at most 32 KiB) |
| `nameKind(kind, name)` | Any account, for the kinds of account it keeps | The sender's name for a kind of account it keeps, 16 to 255 ("Trading balance"): at most 24 bytes, one line; empty takes it away. Across every token |
| `setHalves(token, a, b)` | The issuer | The two tokens the token stands for: two other tokens that exist, different from each other. `setHalves(token, 0, 0)` takes them away |
| `setName(token, name)` | The issuer | Names the token, once and for good; the name is unique for the issuer. The service refuses the number 0 and a number that is no text's exact code ("not a token name") |
| `getName(token)`, `getNamed(issuer, name)` | Other services | A token's issuer and name, or nothing; the token an issuer gave a name to, or nothing. Public |
| `getToken`, `getBalance`, `getEscrow`, `getOffer`, `canReceive` | Other services | `getBalance` and `getEscrow` answer the address's trustee, its beneficiary and the issuer of a token that lets its issuer see all, and are proxied where the token proxies reads; `getToken` (never proxied) and `getOffer` are public; `canReceive` says whether a transfer would fail, land or wait on arriving, changes nothing and answers anyone |

Other services call this one through its declarations: `rust/psibase/src/services/tokens.rs` and `include/services/user/Tokens.hpp`, each checked against the service's schema by a test. A trustee that needs what it holds without entering the service reads the row by its key (`psibase::services::tokens::held`).

## Events

| # | Event | Sent to |
|---|---|---|
| 0 | `TokenCreated`: precision, the most that may be issued, the issuer, the settings | Everybody |
| 1 | `TokenFlagsSet`: the token's settings from now on | Everybody |
| 2 | `Transferred`: both addresses, the amount, the flags, memo, data, the acting account, and the terms of each row that is an escrow | The accounts of both addresses |
| 3 | `Supply`: issued and retired | Everybody |
| 4, 5 | `IconSet` (the handle), `IconRemoved` | Everybody |
| 6 | `OfferSet`: a trustee's offer set or withdrawn | Everybody |
| 7 | `StateSet`: an account's state for a token | That account |
| 8 | `HolderSet`: what the issuer recorded for an account | That account and the token's issuer |
| 9 | `OrdersSet`: an address's orders (frozen, a standing order), with its terms | The accounts of the address |
| 10 | `Accepted`: an account accepted the token | That account, and the issuer of a token whose issuer sees all |
| 11 | `ProxiesSet`: what the token routes to its issuer's service, and what it may still come to route | Everybody |
| 12 | `Cancelled`: the issuance is cancelled, with the deadline | Everybody |
| 13 | `Swept`: a row of a cancelled token was removed | The accounts of the address |
| 14 | `TokenRemoved`: the record of a cancelled token was removed | Everybody |
| 15 | `NameSet`: the issuer named the token | Everybody |
| 16 | `DayClosed`: the token's totals at the close of a day on which it moved | Everybody |
| 17 | `Described`: the token's number alone; its issuer changed what it says of it, and a reader that shows the words asks for them | Everybody |
| 18, 19 | `MarkSet` (the account, the handle), `MarkRemoved` (the account) | Everybody |
| 20 | `KindNamed`: the trustee, the kind and the name (empty: taken away) | Everybody |
| 21 | `HalvesSet`: the token and its two halves (both 0: taken away) | Everybody |

The numbers are part of the interface (`core/src/events.rs`, `Event::index`): 0 to 21, with none left out (a test holds each event to its number). Every event is a UI event: streamed to its readers and stored nowhere. The service emits no history event; what is kept of a movement and of a change to a token is its entry in the history log, written in the same action. `Transferred` carries the transfer's number (`seq`). The events are still packed by hand (`core/src/events.rs`); a declared, bounded form of them is not built. `Accepted` is streamed only: who accepted a token whose issuer sees all is the display index `Accepted`, read by the query `holders`. Every movement of funds is one `Transferred`, whatever it was. The history query can leave out what one trustee did by itself with what it holds for the account under one kind (`withoutTrustee`, `withoutKind`), which is how a wallet hides the billing service's per-transaction charges.

## The live view

A view (`core/src/view.rs`) is one reader's picture of the ledger: the rows of the addresses it is a party of (its own balances, what is held for it, what waits for it, and what it holds for others, the transfers it sent that wait among them), and the public details of every token those mention, plus any token the reader asked to watch. Totals are derived in the view, not stored: what the reader holds for others and what is held for it are sums over the rows the view holds.

- The query that starts a view (`view::snapshot`) reads the first hundred rows of each of the account's two lists. The query service serves each list as a root field that is a connection (`first` and `after`, or `last` and `before`; at most a hundred rows; a cursor is the row's key as text, `token/account/kind/tag` with the tag in decimal digits, for example `7/alice/16/0`): `mine` (the rows the account is the beneficiary of: its own balances, what is held for it, and the transfers that wait for it; by token, trustee, kind, tag) and `heldByMe` (the rows it is the trustee of for somebody else: what it holds for others, and the transfers it sent that still wait; by token, beneficiary, kind, tag; read from a display index). Both take `tokenId` for one token's rows; `mine` with a `tokenId` also takes a `trustee` for that trustee's rows only (with the account itself as the trustee: its own balance and its own pockets). `address(tokenId, trustee, beneficiary, kind, tag)` is one row by its address, for its trustee, its beneficiary and the issuer of a token whose issuer sees all; `addresses(tokenId, keys)` is the same for up to a hundred addresses, each answered or refused by that same rule. A token's details are `token(tokenId)`, `tokens(ids)`, `tokenByName(issuer, name)` and `tokensByName(names)`; its totals `tokenStats(tokenId)` and `tokensStats(ids)`; what its issuer recorded for accounts `holder(tokenId, account)` and `holderStates(tokenId, accounts)`. The schema's values have named scalars (`TokenId`, `Amount`, `Volume`, `Day`, `Tag`, `Kind`, `Terms`, `Orders`, `TransferFlags`, `TokenSettings`, `Proxies`, `HolderState`, `TransferData`, `TokenName`, `ContentId`), and a token's `cancelled` is null while it is live, else the time from which anyone may sweep it. The plugin asks for the first page of both lists and the watched tokens in one query, so that they are read at one block. The answer does not say which block: whoever runs the query knows. The node's event socket runs it at the head block and says which with the answer.
- No list has a count: a count is a read of every row. `pageInfo.hasNextPage` says there is more, and the wallet then says "and more" in place of a number.
- A view knows how far each of its lists reaches (`View::reach`): to the end of the list, or through the key of the last row it read. An event about a row inside that stretch is applied; a row absent there was absent, so a new one starts from nothing. An event about a row past it changes nothing in the view. For that, `Transferred` says of each escrow it names what its terms are (`from_terms`, `to_terms`), so a row the view did not hold can be started from the event. `moves` counts every movement that names the reader, inside the view's reach or not.
- Today a view is only ever started from the first page of each list and does not read further: an account with more than a hundred rows in a list sees the first hundred, kept current, and "and more". Reading on (a further stretch of a list, read later than the first, with its own block so that no event is applied to it twice) is not built.
- Who is given it: the account itself, and nobody else. The query service takes the session of its own host for the user; a request made on another account's host that reuses this server, and one that came through another app's host (the node's `/proxy/tokens/...`), are answered as for somebody who is not signed in. Another app reads a user's wallet through this service's plugin, which asks the user first.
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

## The issuer, proxied tokens and cancelling

A token's issuer is the account that created it, for good: the token's record names it, no action changes it, and there is no NFT of a token. Who controls that account is its own auth service's business. The design and its reasons are in `ONE-TRANSFER-DESIGN.md` ("The issuer is an account", "Issuer overrides", "Cancelling an issuance"); what follows is the built state.

- **The tokens an account issues** are listed by a display index written at creation and read by the query `issuedTokens`, for the account itself.
- **Accepting a token** (`accept`) is agreeing to its issuer's terms and is what lets an account hold the token at all. What is sent to an account that has not accepted waits, held under its sender.
- **Issuer overrides.** A token created with `may_proxy` can route groups of its actions to its issuer's service (`setProxies`): transfer and burn; accept; setOrder and setOffer; getBalance and getEscrow. Every call of a proxied action asks the issuer's handler first (`onTransfer`, `onAccept`, `onSetOrder`, `onSetOffer`, `onRead` on the issuer's account, with the token's number), the issuer's own calls included. The handler aborts (refused, with its message), returns "continue" (the built-in then runs for the original sender, from its first read) or returns "handled" (the built-in does not run). The issuer reaches the built-in by the base actions, which only it may call and only while the group is proxied. A proxied token promises only its interface: it must keep the issuer's rights to take, to freeze and to cancel, and let its issuer see all; what a handler or a base action can change is confined to that one token. `getToken` is never proxied, so a caller reads what a token proxies before touching it. The wallet says of such a token: "this token is run by its issuer's contract; the network guarantees only its interface".
- **Cancelling.** The issuer of a token that is not uncancellable can cancel the issuance (`cancel(token, days)`, 0 to 30). From then on every action of the token is refused, for everybody, the issuer included, and holders have lost what they held. What is stored is removed by `sweep`: by the issuer at once, by anyone from the deadline; the record goes when no funds are left, and anything still stored under the number of a token whose record is gone is swept by anyone. A token's number is never used again.

## Names

A token is known by its number, and by the name its issuer gave it, if it gave one.

- **The name** is ONE 64-bit number: the code of a text of at most 18 characters `a`-`z`, `0`-`9` and `-`, a letter first, no two hyphens together (`psio::compress_name::name_to_number`). It is not an account's number: an account's name has another coder, so the same text is two different numbers, and where a token's name is compared with an account's the texts are compared. An issuer groups its tokens with a hyphen inside the name: `bridge-a.btc-main`, `mybank.usd-savings`. There are no capital letters, and nothing is put in capitals anywhere.
- **Given once.** The issuer names a token when it creates it (`createNamed`) or later (`setName`); the name is unique for the issuer, is never changed, and is never given again: also after the token is cancelled and its record swept, the issuer can give that name to no other token ("the issuer has used this name before"), and the name's row stays (68 stored bytes with its second-key entry, paid for when the name was given). It is a row of its own (`NameTable`: token, issuer, name; second key issuer and name), and `NameSet` reports it to everybody.
- **The service checks only that the number is not 0** ("not a token name"). It does not check that the number is a text's code: the coder's tables do not fit the action service's data limit (see The action service's memory). Whoever sends a name makes it from text (`TokenName::from_exact` in the SDK, `tokens_core::name::TokenName::parse` here), which gives a name's exact code or nothing. A token named with a number that is no name's code is shown as an unnamed token is. Where the bare number is written as text (a `TokenName` in an action's JSON, the `NameSet` event, a schema-driven reader), a number that is no name's code is written as the number, `#<decimal digits>` (`#1099522116011`), never as the text it would decode to, which is another name's; that form is not read back as a name.
- **What a token is called** is one rule everywhere a token is shown or typed (`psibase::services::token_types::label`; inside this package `tokens_core::name::label`): the name alone where the name's text is its issuer's account name (the token `psi` of the account `psi` is `psi`), so a short name is held by owning the account of that name; `issuer.name` for any other name (`mybank.usd-savings`); and `issuer.#number` for a token its issuer has not named (`alice.#7`).
- **What a person types** is read by the same rule backwards (`tokens_core::name::typed`): a number (`7`, `#7`), a number with its issuer (`alice.#7`), `issuer.name`, or one word (`psi`: the token of that name issued by the account of that name). A number written with an issuer names the token of that number only where that account is its issuer; written with another account it is refused in words ("bob.#7 is not a token: token 7 is alice.gold."): `typed` gives the issuer with the number, and whoever looks the token up checks it (`logic::number_is_of`). The plugin puts what was typed in small letters before reading it.
- The query service gives each token's `name` (null while unnamed) and `label` (the rule above), and finds a token by `tokenByName(issuer, name)`. The client plugin gives `TokenInfo.name` (text, empty for none) and `TokenInfo.label`, takes a label or a number wherever a person names a token (`find_token`, every token field of a form), and names a token with `create_named` and `set_issuer_name`. Its two refusals of a name: "A token's name is 1 to 18 letters, digits and hyphens, starting with a letter, with no two hyphens together." and "That name is too long to store: a name is kept in 64 bits, and this one needs more. Try a shorter one."
- **The network's token** is issued by the account `psi`, a plain account the Genesis package makes, and is named `psi`: its label is `psi`. All of it is issued to the `genesis` service, which holds and releases it.

There is no `symbol` service: a token has no symbol, nothing is sold, and no NFT stands for a name.

## Icons

An icon is a file in the content store (the Files app, `ipfs`), named by its content id.

1. The issuer's plugin (`set_icon(token, image, mime)`) checks the image by the wallet's own rule (PNG, JPEG or WebP, at most 32 KiB), refuses before anything is stored where the user is not the token's issuer or the token is cancelled, and stores it in the wallet's folder of the user's own files, as `apps/tokens/icons/<token>`, in place of the image stored there before. The first time, the Files app asks the user once to let the wallet keep files for them, and the call ends `needs-user` until they answer.
2. Then one action, `setIcon(token, handle)`: the handle is the 36 bytes of the stored file's content id. The service checks that the bytes are a content id's ("not a content id") and asks the store for the file's size (`ipfs+1`: `fileSize`, answered in the transaction): a handle the store has no file under is refused ("the icon's file is not in the file store: store it first"), and so is a file of more than 32 KiB ("an icon's file is at most 32,768 bytes"). It does not know the image's type. If the action is not applied, the plugin puts the user's files back as they were (the image taken out again, or the image before it written back).
3. The handle is in `IconTable`, and `IconSet` reports it where it changed. `removeIcon` takes it away (`IconRemoved`); the plugin's `remove_icon` then takes the image out of the user's files too, where the file there is still that image.

A page asks for the image through its own host, at `/proxy/ipfs/ipfs/<content id text>` (the node refuses a page that asks another app's host); anything outside a page (a script, the command line) reads it from the Files app's host, `https://ipfs.<network>/ipfs/<content id text>`. The query service gives the handle as `Token.icon` (the content id's text in JSON and GraphQL, 36 bytes in PSSZ and pql; null for none). The image is the issuer's own file: if they delete it, the token shows no icon.

## Display data

What a wallet shows of a token beside its unique name is data registered here, so that no code of an issuer's or a keeper's is asked for it (gofractally/psibase#2848, gofractally/psibase#2987). Four tables, each written by an action of its own; **no transfer and no other action reads or writes any of them** (`core/src/rules.rs`, `only_its_own_actions_and_the_sweep_of_a_record_touch_the_display_data`; on a chain, `service/src/display_tests.rs`).

- **A token's words** (`describe`): a display name, a description and the words on its coin's rim. The service holds each to its bound and to one line (no control character, no line or paragraph separator) and judges nothing else of the text. They are the issuer's words and are shown as TEXT beside the token's unique name (`issuer.name`): two tokens may say the same, so a view never uses one as the token's identity and never draws one as an account. `Described` names the token only: a reader that shows the words asks for them (`tokensDisplay`).
- **An account's mark** (`setMark`, `removeMark`): an image in the content store, under an icon's rule. Keyed by the account, so nobody sets another's. What kind of image the file is, is not known here: whoever draws it checks it, as for an icon.
- **A trustee's names for its kinds of account** (`nameKind`): keyed by (trustee, kind), so an account names only the kinds of the accounts it keeps, and only those from 16 up (the kinds below are the token rule's own). Shown as text under the trustee's account name.
- **A token's halves** (`setHalves`): the two tokens a pool's share stands for. The issuer's word: nothing here knows what a share is redeemed for. A half whose record is swept later is still named; a reader that finds no such token shows that half plain.
- A token's words and its halves go with its record when a cancelled token is swept. A mark and a kind's name are an account's and stay.
- The query service: `tokensDisplay(ids)` (the words and the halves; null where the issuer said nothing), `marks(issuers)` (null where there is none) and `kindNames(trustees)` (each trustee's names, by kind), each for at most 64 keys and in the order asked. They are not members of `Token`: a view keeps every member of `Token` current by folding events, and `Described` does not carry the words.

## Payment requests

Nothing about a request is on chain, and nothing about a permission either.

- **From a person.** The wallet builds a link, `/send?to=…&token=…&amount=…&memo=…`, that opens the payer's wallet with the transfer filled in.
- **From an app, one payment.** The app sends the visitor to the wallet's own page, `/invoice?to=…&token=…&amount=…&memo=…&return=…`. The wallet shows who is to be paid, how much and what for; the user pays or declines there, and the page then has one plain link back to `return` with `status=paid` or `status=declined` (Decline is that link). The page moves nobody by itself: the wallet is shown in Home, and the link is the payee's app shown by Home at the user's own press (for a site that is not one of Home's apps, Home asks once more before opening it in a tab of its own). `return` is offered only if it is a page of the payee's own site. What comes back in the address proves nothing: the app learns that it was paid from the chain.
- **From an app, without asking each time: a standing permission.** The app sends the visitor to `/permission-request?app=…&token=…&each=…&total=…&days=…&user=…&return=…`. The wallet shows the app, the token, the most one payment may be and the most the app may take in any stretch of that many days; the user allows or declines on the wallet's page, which then has the same one link back (`status=allowed` or `status=declined`). From then on the app's page calls the plugin's `standing.pay(token, amount, memo, expected-user)` and nobody is asked.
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

To try both ways as a visitor: `tools/tokens-demo/demo-chain.sh` makes a local chain (its boot makes the network's token, `psi`, bills in it, and gives whoever signs up fuel and sends them 100.0000 of it, which waits in their wallet until they accept `psi` and claim it), and `tools/tokens-demo/store.sh` puts a small store on it (`storeapp/`, about 150 lines an app can be read from: one link to `/invoice`, one to `/permission-request`, one call of `standing.pay`). `store-check.mjs` walks it in a browser.

## The action service's memory

The rule for the action service, in its owner's words: "the tokens goal of staying under 64k with no growth... the tokens query service can grow, but the core contract needs limits so we can enforce strict 16 bit address space in the future. That means minimizing dynamic memory allocs whenever possible. If something risks breaking that guarantee then we need to carefully justify it."

- The 64 KiB is the service's **linear memory** while it runs: its data (copied in at every start), its stack and its heap, together one wasm page. It is not the size of the code, which is not in that memory.
- The service does not meet it yet. It declares 17 pages, 16 of them the linker's default stack of a megabyte; its data is not limited (the owner removed the limit of 23,000 bytes on 2026-12-18); and its allocator can grow the memory (one `memory.grow` in the code). Making it meet the rule is its own piece of work.
- Until then a chain test, `the_action_service_uses_no_more_memory_than_it_did` (`service/src/tests.rs`), reads the wasm that is installed and fails if the pages it declares or the places that can grow the memory went up. A limit there is only ever lowered. Neither the bytes of its data nor the size of the wasm itself is limited (the owner, 2026-12-18 and 2026-12-06); the test prints the bytes of data, of code and of the module.
- What an action holds in memory at once is bounded by what a stored record may hold, not by how much an account has: a record's escrows without a tag and its offers are at most 16 each, and a record of an account's list of tokens at most 128 entries of four bytes, read into one buffer, changed in it and written from it. Reading a list is the query service's work.
- The service library adds to that, for every Rust service and so for this one (since `e88c6ccd5`): during an action it keeps up to sixteen table handles in a fixed array in the instance's zeroed memory, each with its prefix in place (20 bytes; a table's is 11), so that a table opened again in the same action is not opened through the `db` service again. It allocates nothing for this; a prefix longer than 20 bytes is not kept and is opened through `db` each time. The `db` service's `open` call still copies the prefix into a `Vec` for its argument, once per table per action. The first form of this cache used vectors and cost this service 748 bytes; the fixed array gave 330 of them back and all of the data.

## Testing

| Level | What runs | What it shows |
|---|---|---|
| Rules | `core/src/rules.rs` and `core/src/tests.rs`, natively | The rule tables, each cell of them (`the_rule_table_who_may_take`, `the_rule_table_who_may_deposit_and_what_arrival_does`), and directed tests of the rows (`a_first_payment_is_held_by_its_sender_until_the_receiver_accepts_the_token_and_claims_it`, …); who may move funds out; a waiting transfer accepted, cancelled, sent back and passed on; offers; states; memo and data; mint and burn; icons (`an_icon_is_a_content_id_the_issuer_sets_replaces_and_removes`); names (`an_issuer_names_its_token_once_and_no_two_of_its_tokens_alike`) |
| The invariant | `query_plus_events_is_the_next_query`, natively | Over random actions (most chosen from the ledger's state so that they succeed), for each account and for readers who are not signed in: the events are packed, checked against their readers as a node checks them, unpacked, applied, and the result compared with a fresh query. Also: supply equals what is held, each account's totals equal the escrows they describe, and every way of moving funds happened at least 300 times |
| The bytes | `packed_events_carry_their_readers_and_read_back` | Each event packed and read back, with its readers |
| On chain | `service/src/tests.rs` (`cargo psibase test`) | One random sequence of 900 actions is played to the chain and to the model. The outcome of every action agrees (success, or the same refusal), and the stored rows of every table agree throughout |
| On chain, its memory | `the_action_service_uses_no_more_memory_than_it_did` | The installed wasm declares no more pages and has no more places that grow the memory than the limits in the test; the bytes of data, code and module are printed, not limited (see The action service's memory) |
| Plugin | native tests in `plugin/` | The query's answer to a view, a view to what is shown; history entries named by where the funds went and their effect on the reader's own balance; a token named by number or by what it is called. A standing permission (`standing.rs`): both limits; that no stretch of the days holds more than the total, over a year of an app taking all it can; a clock set back; asking again; who may ask |
| The page's own logic | `ui/src/lib/*.test.ts` (vitest) | Amounts, payment links, the wording of every kind of history entry from each side, which tokens are listed and which can be sent |
| On a node | `programs/psinode/tests/test_tokens_live.py` | A node, the socket service, and connections signed in as two accounts and as nobody. Who is sent what: a connection that is not signed in is sent only public events; every movement is sent to the accounts of both addresses; an account's state is its alone; the issuer's taking is sent to the accounts of the address. Each connection sends its query on the socket and nothing else; the test records, for each, the socket's answer with its block, every block of events after it, and a query made over HTTP once the chain is quiet |
| The recording, through the plugin | `plugin/tests/replay.rs` | For every recorded connection, the first query with the recorded events applied by the plugin's own code is the last query |
| In a browser | `ui/e2e/wallet.mjs` (Chromium, two people with passkeys, a local chain) | Sign-up, create and mint, send and accept with its memo shown, always accept or just this once, a transfer that asks for acknowledgement, a token refused, history by page, a request link, a trustee (an account driven from the command line) holding funds for one of the two in an escrow they withdraw from and in one they cannot, and that nothing private is shown signed out |
| In a browser, one token's addresses | `ui/e2e/addresses.mjs` (the same set-up) | A payment held under its sender until the receiver accepts the token; recall; both memos; fuel; an escrow set up, funded and withdrawn from; freeze and the issuer's taking; the issuer's say over who holds a token. Written on this branch and marked `[NEW]` in the script: a fee token and an own-books token (two example issuer services) through the ordinary wallet pages, and a token cancelled and swept |
| From another app (no browser walk at present) | `client-plugin/tests/payment.rs`; the legacy plugin's limits in `plugin/src/standing.rs` | A standing permission, in native unit tests: `in_future_gives_a_permission_for_that_app_token_and_destination_with_the_users_limits`, `a_permission_to_the_apps_own_balance_is_todays_and_pay_takes_under_the_same_one`, `a_plugin_that_sends_for_another_apps_view_asks_for_no_payment`, and the limits and what was taken in `standing.rs` (`a_payment_is_within_both_limits`, `limits_must_make_sense`, `asking_again_does_not_start_the_app_afresh`). The browser steps that walked it (s1 to s4 of `Www/ui/e2e/home.mjs`, where www stood for the app that is paid) asked the legacy plugin and were taken out, and that walk is removed: nothing walks a standing permission in a browser now |

Run the native tests from `packages/user` with the host target, since the workspace builds for wasm by default:

```sh
cargo test --release --target "$(rustc -vV | sed -n 's/host: //p')" -p tokens-core -p tokens-plugin
```

The node test writes its recording to `TOKENS_RECORDING`, and the replay test reads it from there (default `/tmp/t2-proxies/tokens-recording.json`; name a path of your own, since `/tmp` is shared between sessions); without a recording the replay test passes and says that it checked nothing.

## Not built yet

- The history log written by an index service in place of the transfer (phase 2), and the UI events declared and bounded (a `tokens-events` crate) in place of the hand packing.
- The dependents of `tokens` ported (the resource service, credentials, invites, the boot recipe), and the rename to `tokens`.
- A standing permission that follows the user between browsers (it is kept in the browser where it was given; see Payment requests).
- A view kept in a plugin instance that stays alive, in place of the supervisor's relay of events to the page.
- Reading past the first page of a list in a live view, and the wallet's pages paging through to it (see The live view). The plugin's `user-balances` for another app is likewise the first hundred.
