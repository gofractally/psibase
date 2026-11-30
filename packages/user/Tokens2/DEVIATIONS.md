# How tokens2 differs from tokens

Every difference between the `tokens2` service and the `tokens` service it is meant to replace, found by going through the old service's actions, queries, plugin and callers one by one. Each is marked:

- **Approved**: the owner asked for it or agreed to it.
- **Unapproved**: it was changed or left out without being asked for. These need a decision: restore, or approve.
- **Addition**: something tokens2 has that tokens does not.

Nothing in the tree calls `tokens2`. Every other service still uses `tokens`.

## Left out or changed without approval

| # | What tokens has | What tokens2 does | Effect |
|---|---|---|---|
| 1 | **Symbols.** A token query returns the token's symbol; a token can be named by its symbol wherever its number is accepted (`token("btc")`, plugin functions); `symbol.mapSymbol` attaches a symbol to a token by reading `tokens.getToken(id).nft_id`. | No symbol anywhere. The wallet shows "Token #3". The symbol service reads `tokens`, so a symbol cannot be mapped to a tokens2 token. | People cannot tell tokens apart. |
| 2 | **Precision at most 8.** | At most 18. | A tokens2 token can have a precision other code assumes is impossible. |
| 3 | **`Quantity`, `Precision`, `Memo` types** in action arguments, with their schema bounds and JSON forms. | Plain `u64`, `u8`, `String`; the memo's length is checked by the rules. | The published interface differs for every action; tools that build actions from the schema see different types. |
| 4 | **Read actions for other services:** `getBalConf`, `getUserConf`, `getTokenConf`; `getSysToken` returns the token record or nothing; `getToken` aborts on a token that does not exist; `getBalance` aborts on a token that does not exist. | `getBalConf`, `getUserConf`, `getTokenConf` do not exist. `getSysToken` returns a number (0 for none). `getToken` returns nothing for a missing token, with different field names (`nft`, `issued`, `burned`, `max_issued`). `getBalance` returns 0 for a missing token. | Callers written for `tokens` do not compile or behave differently. |
| 5 | **Mirrors for other code:** a C++ header (`services/user/Tokens.hpp`) and a Rust mirror in `rust/psibase`, each with a schema test. | None. | C++ services and system code cannot call tokens2. |
| 6 | **Public history of a token:** anyone can list a token's mints, burns and recalls with who did them (`supplyChanges`), and its settings changes (`configurations`). | Mint, burn and recall are told to the account concerned only; everybody is told the new totals. Settings changes are stored (`tokenLog`) but no query returns them. | A token's public record is gone. |
| 7 | **History filters:** by counterparty (include or exclude lists), by kind of change, by amount range, by memo text. | By token only. | The wallet cannot search history. |
| 8 | **Queries:** `config`, `userSettings` (public), `userBalance(user, token)`, `userTokensWithActivity`, `userPending` as a paged list, sub-account lists. | One `wallet(user)` answer with everything, not paged; `token`, `tokens`, `ownedTokens`, `history`. No public `userSettings`. | Other UIs written against the old queries do not work; a wallet with very many rows is returned whole. |
| 9 | **An account's auto-debit setting is public** (anyone can ask whether a transfer to X will arrive directly). | Private to the account. | A sender cannot be told beforehand that the receiver must accept. |
| 10 | **Plugin for other apps:** `helpers` (`get-user-balances`, `get-system-token`, `fetch-network-token`, decimal conversion), `admin.set-sys-token`. | Not present. | Apps that read balances or the system token through the tokens plugin (Homepage, Config, Fractals, Guilds, TokenSwap and others) have nothing to call. |
| 11 | **Transfer confirmation:** another app's request to move the user's tokens opens Tokens' own page showing who asks, how much and why, with "approve" and "always approve for this app" and a way to revoke (`transfer`, `transfer-admin`, `transfer_policy.rs`, the prompt page); a check before the transaction is published (`hook-pre-publish`). | Another app's call to `transfer.send` gets the general permission prompt only. | Weaker protection where it matters most; the owner asked for exactly this flow for payment requests. |
| 12 | **Named sub-accounts:** an account can have many sub-accounts, each a free-text key up to 80 bytes; the resource market uses keys of the form `account` and `account.tag` (one per credential). `createSub` / `deleteSub` keep an empty one alive. | One custody balance per (custodian, account, token), keyed by account number. No tag, so a custodian cannot hold two separate amounts for the same account. No create or delete. | The resource market's per-credential balances cannot be expressed. See [Custody](#custody-the-approved-part). |
| 13 | **`getSubBal`** answers only for the sender's own sub-accounts. | `getHeld` answers for any custodian and account, to any caller. | A service can read what any custodian holds for anyone. |
| 14 | **A new token's ownership NFT is offered** (`nft.credit`) and the creator accepts it. | Sent with `nft.transfer`, so a creator who accepts NFTs automatically owns the token at once. | Simpler for people; a service that creates a token still has to accept. |
| 15 | **The stored history record** is one of three event tables (`configured`, `supplyChanged`, `balChanged`) with decimal-string amounts, which `r-events` SQL and other tools already read. | Two tables (`activity`, `tokenLog`) with integer amounts and a numeric kind. | Anything that reads the old event tables does not see tokens2. |

## Approved changes

| What | Decided |
|---|---|
| Icons: the service is given the hash of a file in `sites` (checked with the new `sites.getSize`), not the image | Yes |
| No migration of existing data | Yes |
| Events: typed, integer amounts, one per kind of change, each with its readers; UI events never stored | Yes |
| Transfers wait to be accepted unless the receiver chose otherwise | Yes (same as tokens) |
| Payment requests are not on chain | Yes |
| Deployed as `tokens2` beside `tokens` | Yes |
| Policies: continue, abort, skip; policy-only move, mint and burn | Yes |

### Custody (the approved part)

Sub-accounts became custody balances keyed by account number, with no free-text names, and the account tokens are held for can see them. That was asked for. The loss of the tag (row 12 above) was not discussed.

## Additions

- A token's policy and the policy-only actions; the `policy_locked` flag; the service may be entered again while running, which policies need.
- `recallPend` (as `recallShared`) and `recallHeld` name where a recall takes from; the recall event says so.
- The depositor is told when a custodian holds or releases tokens for them.
- The live view: one query, then events.
- `sites.getSize`.
- Agreeing to a token's terms is recorded per account and token (`AgreedTable`, event `Agreed`), apart from accepting it automatically, which is possible only after agreeing. In `tokens` the two are one setting, and it can be turned on for every token at once.

## Internal differences with no effect on callers

Keys of the pending table (natural key instead of a counter), no separate per-party index table, no counters on the transfer path, a direct transfer writes two balances, the rules live in a crate with no dependency on the chain.
