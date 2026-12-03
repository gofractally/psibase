# The services that work with tokens

A review of `nft` and `symbol`, and of what else works with `tokens`, made before changing any of them. It establishes what each did then, so that moving them to the event model (events with readers that keep a query current; see the README) changes how they report, not what they do. Since it was written, `nft` and `symbol` emit events with readers, and `symbol` puts a symbol on a `tokens2` token (`assign`, `unassign`, `newToken`, below); the rest stands as written.

- [nft](#nft)
- [symbol](#symbol)
- [diff-adjust](#diff-adjust)
- [Who else works with tokens](#who-else-works-with-tokens)
- [What the event model asks of each](#what-the-event-model-asks-of-each)
- [Order of work](#order-of-work)

## nft

An NFT is a number with an issuer (who minted it) and an owner. It carries nothing else: other services give it meaning by storing its number. A token's owner, a symbol's owner and a symbol length's price controller are all "whoever owns NFT n".

**Feature set**

| Feature | Action | Notes |
|---|---|---|
| Mint | `mint(nftId?)` | The sender becomes issuer and owner. The sender may choose the number; a number that was burned cannot be used again (`BurnedTable`). `firstAvailableId` (query) finds a free one. |
| Burn | `burn(nftId)` | Owner only. |
| Offer | `credit(nftId, debitor, memo)` | Owner only. The NFT waits; the owner still owns it until it is accepted. |
| Accept | `debit(nftId, memo)` | The account it was offered to. |
| Take back | `uncredit(nftId, memo)` | The owner who offered it. |
| Offer, accepted at once if the receiver allows | `transfer(nftId, debitor, memo)` | Accepted at once when the receiver accepts automatically. |
| Accept automatically | `setAutoDebit(on?)` | Per account. The default depends on the account: on for an account with no code, off for a service. `None` goes back to the default. |
| Reads for services | `getNft`, `exists`, `getNftHolder`, `getCredRecord` | `getNft` and `exists` answer anybody (who owns an NFT is how services authorize). `getNftHolder` answers the account itself. `getCredRecord` answers the NFT's owner, the account it is offered to and the NFT's issuer. Anybody else is refused. |

**Tables:** config (next number); NFT by number, also by (owner, issuer, number) and (issuer, owner, number); holder settings by account; offers by NFT, also by creditor and by debitor; a per-account list of offers either way; burned numbers.

**Events:** one stored history event, `ownerChange(nftId, action, account, counter_party, memo)`, where `action` is a number: minted, burned, credited, debited, uncredited. Indexed by NFT, account and counterparty.

**Queries:** `nfts` (by owner or issuer), `nftDetails`, `nftStatus` (free, burned, or held), `userConf`, `userPending`, `userCredits`, `userDebits`, `ownerChanges`, `firstAvailableId`.

**Plugin:** mint, credit, transfer, uncredit, debit, burn, the auto-accept setting, and the query pass-through.

## symbol

A symbol is a short lowercase name (stored as an account-shaped number) that can be attached to one token, once, for good.

**Feature set**

| Feature | Action | Notes |
|---|---|---|
| Buy a symbol | `create(symbol)` | Lowercase letters only. The length must be for sale. The price is taken from what the buyer has paid in to `symbol` (their escrow there of type `PAYMENT`, in the `tokens2` token that `symbol` sells for); what is not spent stays theirs to withdraw. (It was billed in the old `tokens` service's system token until gofractally/psibase#2375.) The buyer is offered an NFT that carries ownership of the symbol. |
| Create one without paying | `admin_create(symbol, recipient)` | The symbol service itself only. |
| Attach to a token of the old `tokens` service | `mapSymbol(token_id, symbol)` | The sender must own both the token's NFT and the symbol's NFT. The symbol's NFT is burned: the mapping is permanent, one symbol per token, one token per symbol. |
| Put on a `tokens2` token | `assign(token_id, symbol)` | The sender owns the token and has offered the symbol's NFT to `symbol` (`nft.credit`) in the same transaction. `symbol` holds the NFT while the symbol is in use. One symbol per token, one token per symbol. |
| Take off a `tokens2` token | `unassign(token_id)` | The token's owner. The symbol's NFT is offered back. |
| Create a `tokens2` token with a symbol | `newToken(symbol, precision, max_issued)` | One action, through `transact.runAs` with `tokens2.create`, `nft.debit` and `nft.credit` allowed. |
| Reads for `tokens2` | `getAssigned(token_id)`, `getTokenOf(symbol)` | The token service's query service reads the table itself. |
| Put a length up for sale | `sellLength(length, initial_price, target, floor_price)` | The symbol service only. Each length has its own price, which rises with demand and falls without it (see diff-adjust), and its own NFT whose owner controls that pricing. |
| Withdraw a length | `delLength(length)` | The symbol service only. |
| Reads for services | `getPrice`, `getSymbolType`, `getSymbol`, `getTokenSym`, `getByToken`, `getMapBySym`, `exists` | |

**Tables:** symbol lengths (length, its pricing NFT); symbols (name, owner NFT), also by owner NFT; mappings by token, also by symbol; symbols on `tokens2` tokens by token, also by symbol; who holds which symbol (account, owned or offered, symbol), kept as the NFTs move: by `symbol` where it moves one and from `nft`'s `nftMoved` where somebody else does.

**Events:** one stored history event, `symEvent(symbol, actor, action)`, where `action` is created or mapped. It does not say which token a symbol was mapped to.

**Queries:** `symbolLength`, `symbol`, `mapping(tokenId)`, `symbolEvents`.

**Depends on:** `tokens` (the system token, `debit`, `reject`, `getToken(id).nft_id`, and it turns its own auto-debit off at install), `nft`, `diff-adjust`.

## diff-adjust

A price that adjusts itself: per NFT, a counter of how often something happened in a time window, a target range, and a price that steps up when demand is above the range and down when below, with a floor. `symbol` uses one per symbol length. Actions: `create`, `increment` (count a use and return the price), `set_targets`, `set_window`, `set_floor`, `set_ppm`, `delete`, and reads. It emits no events. Only the owner of the NFT may change its settings.

## Who else works with tokens

Counted by files that call the service or import its plugin.

| Package | Uses | For |
|---|---|---|
| VirtualServer (system) | tokens, nft | Billing in the system token: holds each account's reserve in a sub-account keyed `account` or `account.tag` |
| Credentials (system) | tokens (through VirtualServer) | Per-credential reserves |
| AuthSig (system) | tokens, nft | |
| Symbol | tokens, nft | See above |
| TokenSwap | tokens, nft, symbol | Pools |
| TokenStream | tokens, nft | Streams of payments |
| NameMarket | tokens, nft | Buying names |
| Fractals, Guilds | tokens, nft | Rewards, membership |
| Invite | tokens, nft | Paying for an invited account |
| FaucetTok | tokens | The test system token |
| BtcBridge, EthBridge, Exchange | tokens | Deposits and withdrawals |
| Homepage, Config, Host, Explorer | tokens (plugin or queries) | Showing balances and the system token; settings |

`tokens2` is used by `symbol` only (see DEVIATIONS.md). The rest are ported before `tokens2` takes the name `tokens`.

## What the event model asks of each

The rule: a page that has a query's answer and then receives the service's events, in order, can compute what the query would answer now; every event says who may read it; an action that changes things with different readers emits one event per group of readers.

**nft**

- One event with a numeric `action` becomes one event per kind of change: minted, burned, offered, accepted, taken back.
- Readers. Who may know who owns an NFT? Today every query is public. If ownership stays public the events are public, and anyone watching sees every NFT move. If it becomes private to the parties, then "who owns token 7" is no longer a public fact, which the token service relies on being readable. This needs a decision before any code.
- `setAutoDebit` emits nothing; it needs an event to the account.
- The default for accepting automatically is read from whether the account has code, which no event reports: a page cannot know it changed when code is installed on an account. Either store the setting when it is first needed, or accept that this one field is re-read.
- Services that give an NFT meaning (tokens, symbol) want to know when "their" NFT changes owner. Today they ask each time. With events, an owner change of a token's NFT should reach the people watching that token, which means the token service has to be told (a call from nft to the issuer on owner change) or a page has to combine two services' views.

**symbol**

- `symEvent` becomes: symbol created (with its owner NFT), symbol mapped (with the token, which is missing today).
- `sellLength` and `delLength` emit nothing; they change what `symbolLength` returns.
- The price of a length changes on every purchase and with time (it falls when unused). A query returns it; no event can report "time passed". The price has to be either computed by the page from the stored counter and the rule, or treated as something the page asks for when it is about to buy.
- A token's symbol is the piece every wallet needs. It is public and changes at most once per token, so it suits a public event keyed by token; the token service's view can hold it if the event carries the token.

**diff-adjust**

- No events at all. Its state feeds a price that `symbol` shows. The same question as above: which parts of a price a page computes and which it is told.

**The pattern across all three:** one service's query shows a field that another service owns (a token's owner is in nft, its symbol is in symbol, a symbol's price is in diff-adjust). The token work already met this and left the fields out. The choices are the same each time:

1. the owning service emits a public event that carries the other service's key (the token), and the page combines the views;
2. the owning service calls the dependent one when the field changes, and the dependent one stores it and reports it itself;
3. the field is not live: the page asks when it needs it.

A token's symbol and a token's owner are wanted on every wallet screen, so they should be 1 or 2. A price is wanted only at the moment of buying, so 3 is fine.

## Order of work

1. Decide who may read NFT ownership, and which of the three choices above applies to a token's symbol and owner.
2. `nft`: events per kind with readers, the setting's event; keep every action and query.
3. `symbol`: events with the token in them, events for lengths; keep every action and query; have it work with `tokens2` (it reads the token's owner NFT and takes payment in the system token).
4. `tokens2`: symbols restored (shown, and accepted wherever a token number is), and the other items in DEVIATIONS.md.
5. `diff-adjust`: only what `symbol`'s page needs.

Each of these services is used by others that are not being changed (see the table above), so each keeps its existing actions and stored events working until its callers have moved.

## How creating a token and choosing its symbol fit together

Decided for this round:

- **The symbol app owns buying and selling symbols.** The token wallet does not reimplement it. When creating a token the wallet offers the symbols the user already owns and has not assigned, and otherwise sends the user to the symbol app to get one, then back.
- **A token needs no symbol.** Without one it is known by its number. A symbol cannot be all digits, so the two never clash. A symbol can be assigned after the token exists, and can be taken off again: the symbol service holds the symbol's NFT while it is assigned (it used to burn it) and offers it back when it is unassigned.
- **Creating a token with a symbol the user owns is one signed transaction.** The numbers involved (the token's, the NFTs') are produced and used inside the call tree and never travel to the browser. Every acceptance is still the receiver's act: a service accepts in its own code; for the user, the service accepts under authority the user's signature gives it for named actions and for the length of that one call (`transact.runAs` with `allowedActions`):

```
user signs:
  transact.runAs( tokens2.create(precision, max, "cfe") as user,
                  allowed: [ nft.debit, nft.credit, symbol.mapSymbol ] )
    tokens2.create
      ├─ N = nft.mint()                              tokens2 owns N
      ├─ T = the new token, owner NFT N
      ├─ nft.credit(N, user)                         offer ownership
      ├─ runAs( nft.debit(N) as user )               accepted for the caller
      ├─ runAs( nft.credit(S, symbol) as user )      the user offers the symbol's NFT S
      └─ runAs( symbol.mapSymbol(T, "cfe") as user )
            └─ nft.debit(S)                          symbol accepts S and holds it
```

- A service that creates a token gets the numbers back as return values and accepts for itself. Creating for someone else stops at the offer: nobody can be made an owner without their act.

Later, not this round: **one app showing another app's UI.** The symbol chooser could be the symbol app's own component shown inside the wallet, which would then put the purchase into the wallet's transaction. That needs a way for apps to share visible components safely: the host page could cover or imitate the guest's UI and mislead the user about what the guest is showing, so the user would have to allow that host to embed that guest, and the two must not be able to act as each other. Until that is designed, the wallet links to the symbol app.

