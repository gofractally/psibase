# Tokens2

A token ledger whose pages stay current without asking again: a page runs one query, then applies the events the node streams to it. It is installed on the account `tokens2`, beside the existing `tokens` service, which it does not touch.

This file is the specification. Where something is designed but not built, it says so.

- [What it keeps from the existing token service, and what changes](#what-it-keeps-and-what-changes)
- [Layout](#layout)
- [Custody balances](#custody-balances)
- [Tables](#tables)
- [Actions](#actions)
- [Events](#events)
- [The live view](#the-live-view)
- [Policies: extending a token](#policies-extending-a-token)
- [Icons](#icons)
- [Payment requests](#payment-requests)
- [Testing](#testing)
- [The one-page target](#the-one-page-target)
- [Not built yet](#not-built-yet)

## What it keeps, and what changes

Kept: create, mint, burn, recall; credit with a pending balance that the receiver accepts (`debit`), the sender takes back (`uncredit`) or the receiver sends back (`reject`); settings per account and per token; token ownership held as an NFT; untransferable and unrecallable tokens; token icons; a system token. A credit still waits to be accepted unless the receiver has chosen to receive directly.

Changed:

| | `tokens` | `tokens2` |
|---|---|---|
| A direct transfer (receiver accepts automatically) | Creates and deletes a pending row and two index rows | Two balance writes |
| Pending balances | Keyed by a counter, with a separate index table per party | Keyed by (creditor, debitor, token), second index by debitor |
| Sub-accounts | An account's own named pockets, keyed by a counter and a free-text name | Gone. In their place are [custody balances](#custody-balances): what one account holds for another, keyed by (custodian, account, token). The key is account numbers; no table has a free-text name in it |
| Amounts in events | Decimal strings | Integers |
| Events | Three, told apart by an `action` string; several actions emit nothing | Twenty, one per kind of change, each with its readers; every change a query can show is reported |
| A recall | Does not say which balance it took from | Names the source |
| Icons | The image passes through the service (32 KiB) | The service is given the file's hash |
| Symbol mapping | In `symbol` | Not in this service; a token is known by its number |
| Extending a token | Not possible | A token can name a policy service that is asked before its actions |

Absent means zero. A balance, a pending amount or an amount held that is not stored is 0, and reaching 0 removes the row. No query and no event shows whether a row exists. (An account can ask that its emptied balances keep their rows, which saves the cost of creating them again; that changes storage and nothing else.)

## Layout

| Crate | What it is |
|---|---|
| `core/` (`tokens2-core`) | The rules, the events and the view, with no dependency on the chain. Everything else is a binding of this. |
| `service/` (`tokens2`) | The service on chain: tables, calls to `accounts`, `nft`, `sites` and policies, and events. |
| `query-service/` (`r-tokens2`) | GraphQL on `tokens2+1`: the query that starts a view, public token details, stored history. |
| `plugin/` (`tokens2-plugin`) | The app's logic in the browser: transactions, the live view, amounts as people write them. |
| `ui/` | The wallet. |

The rules are written once, in `core/src/actions.rs`, against a trait (`core/src/ledger.rs`) that stands for storage and for the other services. On chain the trait is the database; in tests it is a few maps. That is what makes the invariant below testable without a node.

## Custody balances

A custody balance is tokens that one account holds for another, recorded by the token service itself.

A service that takes deposits, such as an exchange, would otherwise keep one pooled balance and its own private table of who is owed what. Nothing ties that table to the tokens: a bug can credit a depositor with money that is not there, or spend one depositor's funds on another's withdrawal, and nobody outside the service can check.

With custody balances the service moves each deposit into a balance named for the depositor. The amounts owed are then real token balances:

- they cannot add up to more than the service holds;
- the service has to name whose funds it is using each time it moves any;
- an issuer can recall one depositor's funds without touching the rest;
- the depositor can see, from the token service, what is held for them.

The custodian controls the balance. The depositor has no authority over it here: to get funds out they ask the custodian, which releases the amount to its own balance and sends it.

How it works:

- `hold(token, account, amount)`: the sender, as custodian, sets `amount` of its own balance aside as held for `account`. The account must exist and cannot be the sender.
- `release(token, account, amount)`: the custodian takes `amount` of what it holds for `account` back into its own balance. Only the custodian can do this.
- `recallHeld(token, custodian, account, amount, memo)`: the token's owner destroys part of what `custodian` holds for `account`.
- `getHeld(token, custodian, account)`: what is held, for other services to read.

A custody balance is keyed by (custodian, account, token): three numbers. There are no names to choose, check or compare, and no free-text string anywhere in the service's tables.

Holding and releasing are done by services in their own code. The wallet has no buttons for them: it shows a person what is held for them and by whom ("Held for you"), and, for an account that is itself a custodian, a read-only list of what it holds for others.

## Tables

| Table | Key | Holds | Who may read it |
|---|---|---|---|
| `SettingsTable` | one row | the newest token's number, the system token | everybody |
| `TokenTable` | token | precision, flags, owner NFT, issued, burned, max issued, policy, hooks | everybody |
| `IconTable` | token | the hash of the icon file | everybody |
| `BalanceTable` | (account, token) | amount | the account |
| `PendingTable` | (creditor, debitor, token); also by (debitor, creditor, token) | amount | the two accounts |
| `UserConfTable` | account | settings for every token | the account |
| `BalConfTable` | (account, token) | settings for one token, replacing the general ones | the account |
| `HeldTable` | (custodian, account, token); also by (account, custodian, token) | amount the custodian holds for the account | the two accounts |
| `AgreedTable` | (account, token) | nothing: the row is the fact that the account agreed to the token's terms | the account |

Every key is made of account numbers and token numbers. No table holds a free-text name.

In circulation is `issued - burned`. A burn and a recall both add to `burned`.

Token flags: untransferable (only the owner may credit it), unrecallable, policy locked. The last two cannot be turned off.

Account settings: emptied balances keep their rows (for every token, or for one). Credits of a token arrive directly only if the account has said so for that token: accepting a token is agreeing to its terms, so there is no setting, and no action, that accepts every token. In the wallet the switch is on the token's page ("Accept this token automatically"), and it is offered once more right after a token is accepted for the first time; Settings lists the tokens accepted automatically and has no switch for it. Keeping emptied balances is under Settings, Advanced.

**Agreeing and accepting are two things.** An account agrees to a token's terms once, by its own act: the first time it accepts the token (`debit`), or by making its supply (`mint`). That is recorded in `AgreedTable` and never changed. Being sent a token is not agreeing to it, and nobody agrees for somebody else. After that the account either accepts each transfer itself, which accepts that payment and says nothing more about the terms, or turns on accepting the token automatically, which is refused (`accept this token once before accepting it automatically`) for a token it has not agreed to. Removing an account's settings for a token does not remove its agreement. When a token's terms are a stored file (see [Not built yet](#not-built-yet)), the version agreed to belongs in the same row.

## Actions

Amounts are integers in the token's smallest unit. A memo is at most 80 bytes.

| Action | Who | Does |
|---|---|---|
| `create(precision, max_issued)` | anyone | A token owned by the sender, through an NFT. The NFT goes straight to the sender unless the sender has asked to accept NFTs by hand, in which case it waits and the wallet offers "Accept ownership". Gives the token's number |
| `mint(token, amount, memo)` | owner | New tokens into the owner's balance |
| `burn(token, amount, memo)` | holder | Destroys the sender's own tokens |
| `recall`, `recallHeld`, `recallPend` | owner | Destroys tokens in someone's balance, in what a custodian holds for an account, or in a pending amount; refused once unrecallable |
| `credit(token, debitor, amount, memo)` | holder | Sends; waits to be accepted unless the receiver receives directly |
| `debit(token, creditor, amount, memo)` | receiver | Accepts |
| `uncredit(token, debitor, amount, memo)` | sender | Takes back up to `amount` of what is waiting |
| `reject(token, creditor, memo)` | receiver | Sends back everything that is waiting |
| `hold(token, account, amount)` | custodian | Sets part of the sender's own balance aside as held for `account` |
| `release(token, account, amount)` | custodian | Takes part of what the sender holds for `account` back into the sender's balance |
| `setUserConf`, `setBalConf`, `delBalConf` | account | Settings |
| `setTokenConf(token, index, enabled)` | owner | Token flags |
| `setIcon(token, hash, kind)`, `removeIcon` | owner | The icon |
| `setSysToken(token)` | the service | Once |
| `setPolicy(token, policy)` | owner | Until the policy is locked |
| `polMove`, `polMint`, `polBurn` | the token's overriding policy | See [Policies](#policies-extending-a-token) |
| `getToken`, `getBalance`, `getPending`, `getHeld`, `getSysToken` | other services | Reads |

An action first checks what needs no balance, then asks the token's policy, then reads, changes and reports. Nothing read before the policy is asked is used after it.

## Events

Every event states who may read it. An event carries only what every one of its readers may see, so an action that changes things with different readers emits one event per group of readers: a burn tells the account how much left its balance, and tells everybody the token's new totals. An event shared by two parties carries the amount moved, never a balance.

History events are the record a page shows and pages through. UI events only tell a live page that something already in a table changed; they are streamed and never stored, and nothing depends on reading one later.

| # | Event | Kind | Readers | Changes |
|---|---|---|---|---|
| 0 | `TokenCreated(token, precision, max_issued, nft)` | history | everybody | a new token |
| 1 | `TokenFlagsSet(token, flags)` | history | everybody | the token's flags |
| 2 | `TokenPolicySet(token, policy, hooks)` | history | everybody | the token's policy |
| 3 | `Minted(token, to, amount, memo)` | history | `to` | balance up |
| 4 | `Burned(token, account, amount, memo)` | history | `account` | balance down |
| 5 | `Recalled(token, from, source, amount, memo)` | history | `from`, the owner, and the other account of the source: the account the tokens were held for, or the debitor of a pending amount | the named source down |
| 6 | `Transferred(token, from, to, amount, memo)` | history | both | `from` down, `to` up |
| 7 | `Credited(token, creditor, debitor, amount, memo)` | history | both | creditor down, pending up |
| 8 | `Debited(…)` | history | both | pending down, debitor up |
| 9 | `Uncredited(…)` | history | both | pending down, creditor up |
| 10 | `Rejected(…)` | history | both | pending down, creditor up |
| 11 | `Held(token, custodian, account, amount)` | history | both | custodian's balance down, held up |
| 12 | `Released(token, custodian, account, amount)` | history | both | held down, custodian's balance up |
| 13 | `Supply(token, issued, burned)` | UI | everybody | the token's totals; with every mint, burn and recall |
| 14 | `IconSet(token, hash)` | UI | everybody | the icon |
| 15 | `IconRemoved(token)` | UI | everybody | the icon |
| 16 | `SysTokenSet(token)` | UI | everybody | the system token |
| 17 | `UserConfSet(account, flags)` | UI | `account` | settings |
| 18 | `BalConfSet(account, token, flags)` | UI | `account` | settings for one token |
| 19 | `BalConfDeleted(account, token)` | UI | `account` | settings for one token |
| 20 | `Agreed(account, token)` | UI | `account` | the account has agreed to the token's terms; once per account and token |

The number is the event's bit in a subscription mask and is part of the interface. There are twenty-one, 0 to 20. `source` is the account's balance (`Balance`), what the account holds as custodian for a named account (`Held(account)`), or its pending amount to a named debitor (`Pending(debitor)`).

The account that tokens are held for reads `Held` and `Released`: it is told when what is held for it changes. Being told gives it no authority over the tokens.

**Bytes.** An event is given to the node's `emitEvent` in the layout of `psibase/UiEvent.hpp` (gofractally/psibase#2311): the readers, then a body of service, type and data. The data of each event is its fields in order, little-endian, a string as one length byte and its bytes, a hash as 32 bytes (`core/src/events.rs`, `core/src/wire.rs`). This is not yet the packed format the node's history index will read by schema; it changes with the SDK's event helper.

**Stored history.** Until the node indexes history events itself, each history event is also written through the `events` service: `activity(token_id, kind, a, b, amount, memo)` for events 3 to 12 (for 11 and 12, `a` is the custodian and `b` the account the tokens are held for) and `tokenLog(token_id, kind, value, account)` for 0 to 2. That is the only thing the history page reads. It costs a second emit per history event and goes when the index exists.

## The live view

A view (`core/src/view.rs`) is one reader's picture of the ledger: the reader's own balances, pending amounts and settings, the amounts held where the reader is either side (what others hold for it, and what it holds for others), and the public details of every token those mention, plus any token the reader asked to watch.

- The query (`view::snapshot`, served as `wallet(user)` by the query service) returns the view. It does not say as of which block: whoever runs it knows. The node's event socket runs it at the head block and says which with the answer.
- `View::apply_block` applies the events of one later block, in the order they were emitted. It only adds, subtracts, replaces and removes; it never decides anything the service decided.
- The view holds a token's details only while something of the reader's mentions the token. When an event brings in a token the view does not hold, `missing_tokens` names it, and the caller reads that token as of the same block.
- If an event takes more than the view holds, the view was not complete; `apply_block` says so and the page starts again from the query.

The invariant, which the tests hold for every account and for a reader who is not signed in:

> `query(block n+1) == apply(query(block n), events(n+1))`

The query and the events are one request on one socket. The client sends a query (`sub`, `service`, `body`) on the WebSocket at `/subscribe` on `x-events`, as a binary message holding the packed `EventSocketRequest` (nothing on the socket is JSON; what the node sends is the packed `EventSocketMessage`); the node runs the query as the signed-in account, answers on the socket with the block it read at (`result`), and then sends that service's events from the next block on under the same number (`events`). There is nothing between the answer and the first event to lose or to skip: no head block is looked up, no block is waited for, and no event has to be compared with the answer. If the node cannot send from that block (`gap`), or the chain switched forks (`reset`), or the socket closes, the client asks again.

The page does not open the socket to the node; the supervisor does. A page has no credential of its own, so a socket it opened would be sent public events only. The supervisor holds the user's query token for the app, so it opens the socket, signs it in with that token, and sends the query to one service: the app of the page that asked, taken from the page's origin and never from the request, which carries the query's text and nothing else. It passes the answer and each block of events on to that page alone. The wallet gets the query's text from the plugin (`live.query`), hands it to the supervisor (`queryOwnService`, common-lib), gives the answer and its block to the plugin (`live.open`), and from then on hands each block's events to `live.apply` (`ui/src/hooks/use-live-wallet.ts`). Nothing is polled and nothing is read again after a write. One read is still the plugin's own, over HTTP: the details of a token that an event brings into the view (`missing_tokens`).

**This relay is a stopgap** for gofractally/psibase#2311 phase 4 (`Supervisor/ui/src/own-events.ts`). In the end state the events do not reach the page: the view is held by the plugin, under the supervisor, and the page is told only that it changed. Plugin instances do not yet stay alive between calls, so for now the view is handed back and forth as bytes. One gap is known: the supervisor learns that the user signed out or changed only at the page's next plugin call, so the wallet also stops and asks again whenever its own current user changes.

## Policies: extending a token

A token's owner can name a **policy**: a service that is asked before the token's actions. This is how a new kind of token is built without replacing the ledger, and it still works with every app that knows only the basic interface.

**What a policy implements** (`service/src/lib.rs`, `policy_iface`):

- `tokHooks(token) -> u32`: which actions it wants to be asked about, one bit each (mint, burn, recall, credit, debit, uncredit, reject, hold, release), and bit 31 if it overrides. Asked once, when the policy is set. The policy's author decides this, so an owner cannot attach a policy with its checks left out.
- `tokHook(hook, token, sender, other, amount, text) -> u8`: an action is about to happen. The answer is one of:

| Answer | Meaning |
|---|---|
| 0 continue | Do the action as usual |
| 1 abort | Refuse the action |
| 2 skip | Do nothing more: the policy has done what it wanted done |

**Rules.**

- The policy is asked before any balance is read or changed.
- An action the policy itself sends is never asked about. That ends recursion, and it is what lets a policy act from inside its own answer. (The token service is declared recursive for this: a service otherwise refuses to be entered while it is running.)
- Only this service writes balances and emits token events. A policy acts through this service's actions, so live views stay correct whatever the policy does.
- A direct transfer is a credit and a debit, and the policy is asked about both.

**Overriding.** A policy that declares bit 31 may answer "skip", and may use three actions no one else may: `polMove`, `polMint` and `polBurn`, on its own token. With those it can do the action differently (take a fee, split a payment, mint on a schedule) and they emit the ordinary events. Such a policy is trusted with every balance of the token. So:

- "Skip" from a policy that did not declare the bit fails the action.
- A token cannot both be unrecallable and have an overriding policy, in either order.
- The policy, its hooks and the override bit are public fields of the token, so a wallet can tell a plain token from an extended one and say so.

**An example.** `packages/user/TokFee` is a complete policy in about forty lines: it asks to be told of credits, takes a tenth of each for its own account, sends the rest straight to the receiver, and answers "skip".

**Locking.** The owner can lock the policy (a token flag that cannot be turned off). After that the policy, its hooks and the override bit cannot change. Whether the policy's own code can change is a matter for the policy's account: a policy whose account can no longer be changed, on a token whose policy is locked, is final.

**Designed, not built: a policy with its own storage.** A policy could keep the balances itself (a rebasing token, where one change alters every balance). That needs the read actions (`getBalance` and the rest) to be hookable too, a way for the policy to have this service emit events for it, and a way to list an account's holdings. Its balances cannot be kept current by applying amounts, so a page holding such a token would be told only that the token changed and would ask again. None of this is built.

**Open.** A policy that hooks `uncredit`, `reject` or `burn` can keep an account from getting out of a pending transfer or destroying its own tokens. Today all nine are hookable.

## Icons

An icon is a file in `sites`, named by its hash.

1. The owner's plugin, in one transaction: stores the image at a temporary path on the owner's own site; calls `setIcon(token, hash, kind)`; removes the temporary path.
2. `setIcon` asks `sites.getSize(hash)` (added for this) and refuses a missing file or one over 32 KiB, then links the file as `/icon/<token>` on the `tokens2` site. That link is what keeps the file stored: only this service can remove it.
3. The hash is in `IconTable`, and `IconSet` reports it.

The image never enters this service.

## Payment requests

Nothing about a request is on chain.

- **From an app.** Another app's plugin calls this plugin's `transfer.send`. The user is shown the request and may approve it once or always for that app, by the same permission mechanism every plugin call across apps uses.
- **From a person.** The wallet builds a link, `/send?to=…&token=…&amount=…&memo=…`, that opens the payer's wallet with the transfer filled in.

Not built: a request page that shows the requesting app's own description of what the payment is for.

## Testing

| Level | What runs | What it shows |
|---|---|---|
| Rules | `core/src/tests.rs`, natively | Each rule and each refusal. Custody: `a_custodian_holds_tokens_for_others` (what is held for one depositor cannot be taken as another's; only the custodian releases; both sides are told; the depositor's query shows it) |
| The invariant | `query_plus_events_is_the_next_query`, natively | Over about 60,000 blocks of random actions (half chosen from the ledger's state so that they succeed), for each account twice and for two readers who are not signed in: the events are packed, checked against their readers as a node checks them, unpacked, applied, and the result compared with a fresh query. Also: every reader of a private event is someone the event is about, everyone it is about is a reader, no UI event is to nobody, supply equals what is held, and every kind of action succeeded. |
| The bytes | `packed_events_match_the_node_layout`, `malformed_bodies_are_refused` | The layout against the example in `psibase/UiEvent.hpp`; truncated and over-long bodies |
| On chain | `service/src/tests.rs` (`cargo psibase test`) | One random sequence of 800 actions is played to the chain and to the model. The outcome of every action agrees (success, or the same refusal), and the stored rows of every table agree throughout. |
| A policy on chain | `packages/user/TokFee` (`cargo psibase test`) | The example policy overrides a transfer on a chain; a failing override fails the whole action; the policy-only actions are refused to everyone else; the lock holds |
| Plugin | native tests in `plugin/` | The query's answer to a view, a view to what is shown; amounts held, released and recalled, as the custodian sees them and as the depositor does |
| On a node | `programs/psinode/tests/test_tokens2_live.py` | A node, the socket service, and connections signed in as two accounts and as nobody. Who is sent what: a connection that is not signed in is sent only public events; each party of a transfer is sent it; tokens held and released are sent to the custodian and to the account they are held for, and to nobody else; an account's settings are its alone; a recall is sent to the account, the owner and the account the tokens were held for or waiting for. Each connection sends its query on the socket and nothing else; the test records, for each, the socket's answer with its block, every block of events after it, and a query made over HTTP once the chain is quiet. |
| In a browser | `ui/e2e/wallet.mjs` (Chromium, two people with passkeys, a local chain) | Sign-up through the sign-in framework, create and mint, send and accept, receiving one token directly while another still waits, history by page, a request link, that there is no sub-account page, a custodian (an account driven from the command line) holding tokens for one of the two and releasing them, shown live under "Held for you", and that nothing private is shown signed out |
| The recording, through the plugin | `plugin/tests/replay.rs` | For every recorded connection, the first query with the recorded events applied by the plugin's own code is the last query |

Together the last two cover the path from the service to what the page would show, without a browser: service, `emitEvent`, the node's filter by reader, the socket, the plugin's decoding and reducer, and the query.

Run the native tests from `packages/user` with the host target, since the workspace builds for wasm by default:

```sh
cargo test --release --target "$(rustc -vV | sed -n 's/host: //p')" -p tokens2-core -p tokens2-plugin
```

The node test writes its recording to `/tmp/tokens2-recording.json` (or `TOKENS2_RECORDING`), and the replay test reads it from there; without a recording the replay test passes and says that it checked nothing.

The invariant test was checked against four deliberate faults (a reader left out, a supply event left out, a settings event left out, a party left out of a credit); it failed on each.

## The one-page target

The service is meant to run in one 64 KiB page of memory. The rules allocate only the action's own arguments and one event at a time; every string is at most 80 bytes; no table is collected into a list; error messages are short and fixed.

Measured once, outside the normal build: with an 8 KiB stack and memory fixed at one page the service links, with 15 KiB of constants and about 42 KiB left for the heap. It has not been run that way, and the build has no setting for it yet. The service's wasm is about 200 KiB; most of that is the table and action machinery, not the rules.

## Not built yet

- Own-storage policies and the hooks on read actions.
- History events through the node's own index (they are stored through the `events` service for now), and their packed format.
- A view kept in a plugin instance that stays alive, in place of the supervisor's relay of events to the page (see [The live view](#the-live-view)).
- Restricted tokens (details visible only to holders), group readers.
- Symbols.
- A token's terms as a stored file (its hash beside the icon's), shown when the token is first accepted, with the version agreed to recorded in `AgreedTable` and the agreement reported as a history event. Today the agreement is recorded and reported (`Agreed`, a UI event that keeps the view current) but there is no text to agree to.
