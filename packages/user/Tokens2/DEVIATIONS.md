# How tokens2 differs from tokens

Every difference between the `tokens2` service and the `tokens` service it replaces, found by going through the old service's actions, queries, plugin and callers one by one. Each is marked:

- **Design**: it is what gofractally/psibase#2325 specifies.
- **Approved**: the owner asked for it or agreed to it apart from that design.
- **Open**: it was changed or left out without being asked for, or the design left it open and a default was taken. These need a decision: restore, or approve.
- **Not built**: the design has it and the code does not yet.

Nothing in the tree calls `tokens2` but `symbol`. Every other service still uses `tokens`.

## What the design replaces

| What tokens has | What tokens2 does | Status |
|---|---|---|
| `credit`, `debit`, `uncredit`, `reject`: a shared pending balance per (creditor, debitor, token) | One `transfer` between addresses. A transfer that waits is an escrow the sender holds for the receiver, one per transfer, with its memo | Design |
| A pending balance can be accepted or taken back in part | A waiting transfer moves only whole | Design (its open question 4, taken as proposed) |
| Named sub-accounts: an account's own pockets, each a free-text key up to 80 bytes; `createSub`, `deleteSub`, `toSub`, `fromSub` | Escrows: `trustee.beneficiary.type.tag`, with a one-byte type and a 16-byte tag in place of the text, and settings that say who may deposit and withdraw. The resource market's per-credential balances are tagged fuel escrows. An escrow that should outlive an empty balance is set to keep at zero | Design |
| `getSubBal` answers the sender's own sub-accounts only | `getEscrow` answers the escrow's trustee, its beneficiary and the token's owner | Design left it open (question 3); **Open**: the two parties and the owner was the default taken |
| One auto-debit setting for every token, and one per token; both public | Per token only: ask (the default), accept, or reject. Private to the account | Design. That it is private is **Open**: a sender cannot be told beforehand that the receiver must accept |
| No way to refuse a token | Reject: a transfer to the account's balance fails | Design |
| The untransferable flag | No flag. A token that cannot be passed on is a policy | Design; the policy mechanism is **Not built**, so today every token is transferable |
| A setting to keep an emptied balance's row | None for balances: a record with nothing in it is not stored | **Open** (storage cost only) |
| Three stored events told apart by an `action` string | One event per kind of change; every movement of funds is one `Transferred` naming the two addresses | Design |

## Left out or changed, apart from the design

| # | What tokens has | What tokens2 does | Status |
|---|---|---|---|
| 1 | **Symbols.** A token query returns the symbol; a token can be named by its symbol wherever its number is accepted; `symbol.mapSymbol` attaches one | A symbol is put on a tokens2 token with `symbol.assign` or `symbol.newToken`; `symbol` tells tokens2 (`setSymbol`), which keeps it with the token and reports it to everybody. The query service returns each token's symbol and finds a token by it; the plugin and the wallet show it and take it wherever a person names a token. The service's other actions take numbers only | Restored: on the wallet's Issue screen an owner buys a symbol onto their token, paid in the network's token of tokens2, or puts on one they already hold. Except: buying a symbol without a token for it still bills in the old `tokens`. **Not built** |
| 2 | **Precision at most 8** | The same. (It was 18, which a 64-bit amount cannot use.) | Same as tokens, by the owner's question of 2026-11-30 |
| 3 | **`Quantity`, `Precision`, `Memo` types** in action arguments, with their schema bounds and JSON forms | The same types, in the actions and in what `getBalance` and `getEscrow` return. Stored rows and events keep plain numbers and text | Same as tokens, by the owner's question of 2026-11-30 |
| 4 | **Read actions for other services:** `getBalConf`, `getUserConf`, `getTokenConf`; `getSysToken` returns the token record or nothing; `getToken` and `getBalance` abort on a token that does not exist | `getToken` returns nothing for a missing token, with different field names; `getBalance` returns 0; `getEscrow`, `getOffer`. No settings reads, and no `getSysToken` (see "No system token" below) | **Open** |
| 5 | **Mirrors for other code:** a C++ header and a Rust mirror in `rust/psibase`, each with a schema test | `include/services/user/Tokens2.hpp` (test `Tokens2-test`) and `rust/psibase/src/services/tokens2.rs` (its `verify_schema`) | Built |
| 6 | **Public history of a token:** anyone can list a token's mints, burns and recalls with who did them, and its settings changes | Mint, burn and recall are told to the accounts concerned only; everybody is told the new totals. Settings changes are stored (`tokenLog`) but no query returns them | **Open** |
| 7 | **History filters:** by counterparty, by kind of change, by amount range, by memo text | By token only | **Open** |
| 8 | **Queries:** `config`, `userSettings`, `userBalance(user, token)`, `userTokensWithActivity`, `userPending` as a paged list, sub-account lists | One `wallet(user)` answer with everything, not paged; `token`, `tokenBySymbol`, `tokens`, `ownedTokens`, `history` | **Open** |
| 9 | **Plugin for other apps:** `helpers` (`get-user-balances`, `get-system-token`, `fetch-network-token`, decimal conversion), `admin.set-sys-token` | `helpers.get-user-balances` (the signed-in user's own, since balances are private; the user is asked before another app reads them), `decimal-to-u64`, `u64-to-decimal`; a token by number or symbol is `queries.token` and `queries.find-token`. Nothing about a system token, which does not exist | Built, except what went with the system token |
| 10 | **Transfer confirmation:** another app's request to move the user's tokens opens Tokens' own page showing who asks, how much and why, with "approve" and "always approve for this app" and a way to revoke. Only between the wallet and the app that asks. The app can ask what it was allowed, give it up, and read its own history with the user | One payment: `/invoice` on the wallet. The app sends the visitor there with who is paid, the token, the amount and what for; the user pays or declines on the wallet's page and is returned to the payee's own site with what they did. Always: a standing permission, asked for at `/permission-request`, with limits the old one did not have (the most in one payment, the most in any stretch of days), kept in the browser, listed with its payments and taken back in Settings; the app pays with `standing.pay`, asks with `standing.mine`, gives up with `standing.give-up`. Paid to the app's own account only, as before. Different: the wallet sends the single payment itself, so the app does not repeat its call after approval and there is no approval to expire; an app's withdrawal to the user needs no call of the user's (what a trustee releases lands); the app's own history with the user is **not built** (it needs the history filter of row 7) | Built, except the app's history |
| 11 | **A new token's ownership NFT is offered** (`nft.credit`) and the creator accepts it | Sent with `nft.transfer`, so a creator who accepts NFTs automatically owns the token at once | **Open** |
| 12 | **The stored history record** is one of three event tables with decimal-string amounts, which `r-events` SQL and other tools already read | Two tables (`activity`, `tokenLog`) with integer amounts and a numeric kind; these move to the node's own index | **Open** until that lands |
| 13 | **The network's own apps act without a question:** the plugin's functions for other apps name the apps that need not be trusted by the user first (`credit` and the like: homepage, vserver, invite, token-swap, namemarket, fractals, host, config) | The home page (`www`) for everything that only reads; the resource service's app (`vserver`) for `transfer.deposit` and `transfer.deposit-for`, with which it refills a user's fuel and buys fuel for another account. `deposit-for` is new: the old `credit` could pay anybody, `deposit` only into what is held for the user. The other apps are named as each is moved over to this service | Partly built |

## Approved changes

| What | Decided |
|---|---|
| Icons: the service is given the hash of a file in `sites` (checked with `sites.getSize`), not the image | Yes |
| No migration of existing data | Yes |
| Events: typed, integer amounts, each with its readers; UI events never stored | Yes |
| Transfers wait to be accepted unless the receiver chose otherwise | Yes (same as tokens) |
| Payment requests are not on chain | Yes |
| Deployed as `tokens2` beside `tokens` until its dependents are ported, then renamed | Yes |
| No setting that accepts every token at once | Yes |
| No system token: `setSysToken`, `getSysToken` and their event are gone; each service that takes payment names the token it takes in its own settings | The owner, 2026-11-30: "every app must decide for itself what token it accepts" |

## What an earlier tokens2 had that this one does not

The first tokens2 was built before the design above. These went with it:

- **Policy hooks** (a token naming a service asked before its actions, with continue, abort and skip; policy-only move, mint and burn; the `policy_locked` flag) and the example policy `TokFee`. The design's policies (its section 11: a mask of skip, extend or override for each action, re-entry, `policyEvent`) replace them and are **not built**.
- **A record that an account agreed to a token's terms** (`AgreedTable`, the `Agreed` event), kept apart from accepting it automatically. The design has no such record: an account's state is ask, accept or reject. The wallet still says that accepting a token one holds none of is agreeing to its terms, and still asks separately whether to accept it automatically from then on, but nothing on chain says the account agreed. **Open**: the owner asked for the two to be separate things.
- `hold` and `release` by account number, `recallHeld`, `recallPend`: now `transfer` and `recall` with an address.

## Additions

- Escrow settings and a trustee's offers; reject; `requireAck`; `data` on a transfer.
- A recall names the address it takes from, and the event says so.
- Both parties of an escrow are told of every movement in or out of it.
- The live view: one query, then events.
- The web wallet reads through the client plugin (the first slice of its port; README, The web page): the page's lists, sentences and liveness are the plugin's, the same as the terminal wallet's, and every account's name is written `@name`. The page's writes are still the legacy plugin's. The legacy plugin's `live` interface and the supervisor's relay are no longer used by the page and are not removed.
- The web wallet keeps the page's features through the port: the count of the others beside the banner, a token's three figures on a wide window (waiting for you; sent and waiting for others; held by others), a sub-account's "Withdraw", and no empty holding of a keeper on the lists are the client plugin's answers (`Home.banner_more`, `AccountRow.totals`, `held_is_listed`). A balance's row no longer says "you hold X for others", on the page or in the terminal: that figure overlaps the others and stays in one place, a token's Details on the page. Two things differ from the page before the port. "held for you by others" no longer counts the user's own sub-accounts (they are listed under "Yours"). And a list longer than the plugin's tables hold (they start from the first 100 rows of each of the node's lists, `core/src/view.rs:73`, and grow from there) is not read on at the node by the page: a legacy form sees no balance of a token past them, as before the port. A visitor's page loads no client plugin (README, The web page).
- `sites.getSize`.

## Internal differences with no effect on callers

An escrow its beneficiary may withdraw from, with no tag, lives in the beneficiary's balance record instead of a row of its own; a direct transfer writes two records; no counters on the transfer path; the rules live in a crate with no dependency on the chain.
