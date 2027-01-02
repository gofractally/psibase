# The services that work with tokens

What stands beside `tokens` today, and what each has to do with it. This file was first a review of `nft` and `symbol` made before either was changed, with a plan for a symbol market priced by `diff-adjust`. That story is over: the `symbol` service and its package are removed, a token has no symbol, and nothing about a token is an NFT. What follows is what is true now.

- [What a token needs from other services](#what-a-token-needs-from-other-services)
- [There is no symbol service](#there-is-no-symbol-service)
- [The network's token: genesis and psi](#the-networks-token-genesis-and-psi)
- [The content store: icons](#the-content-store-icons)
- [The terms service](#the-terms-service)
- [nft](#nft)
- [diff-adjust](#diff-adjust)
- [Who else works with tokens](#who-else-works-with-tokens)

## What a token needs from other services

Little. The action service calls `accounts` (does an account exist), the content store's query service (the size of an icon's file, where an icon is set), `merkle` (a proven transfer) and, for a proxied action, the token's issuer (`service/src/chain.rs`). It no longer calls `transact` or `events`: a transfer's number, which is also the tag of a transfer that waits, is the chain's sequence (the native `getSequence`), and history is the service's own log. It calls neither `nft` nor `sites`, and no service has a say over a token but its issuer's.

| A token's | Where it is | Who sets it |
|---|---|---|
| Issuer | The token's record: the account that created it, for good. No NFT stands for it | Nobody, after creation |
| Name | `NameTable`, in `tokens`: one 64-bit number, the code of a text of at most 18 characters | The issuer, once (`setName`, `createNamed`) |
| Icon | `IconTable`, in `tokens`: the 36 bytes of a content id. The image itself is a file in the content store | The issuer (`setIcon`, `removeIcon`) |
| Terms page | The issuer's own host, at `/token/<name or number>/terms` | The issuer's service, or the `terms` service for a plain account |

## There is no symbol service

The package `Symbol` is deleted. With it went `tokens.setSymbol`, the event `SymbolSet` (the events after it were renumbered, so that no number is left unused), the `symbol` member of the token's record and its second index, the query `tokenBySymbol`, and the wallet's symbol methods and forms (`symbols`, `symbol_price`, `buy_symbol`, `name_token`, `unname_token`).

What a symbol did is done by the token's name, which costs nothing and needs no other service:

- A token is `issuer.name` (`mybank.usd-savings`, `bridge-a.btc-main`); the issuer gives the name once and it never changes.
- A token whose name is its issuer's account name is called by the name alone: the token `psi` of the account `psi` is `psi`. So a short name is held by owning the account of that name; accounts are what is scarce, and the name market that symbols were is the market in account names.
- A token its issuer has not named is `issuer.#number` (`alice.#7`).
- Nothing is put in capitals, and no unit is stored.

The rule is one function everywhere (`psibase::services::token_types::label`; a service that shows a token calls `psibase::services::tokens::label_of(token, issuer)`, one `getName`). The README's "Names" has the rest.

Nothing prices a name, so nothing of `tokens` used `diff-adjust` any more (below), and that service is gone.

## The network's token: genesis and psi

The Genesis package makes a plain account, `psi`, with no code and no key (`accounts = ["psi"]` in `packages/user/Genesis/Cargo.toml`), and the service `genesis`.

- `genesis.create_token` creates the network's token AS `psi`, named `psi` (`createNamed`), so its issuer is `psi` and its label is `psi`. This is the one place `genesis` acts as `psi`.
- All of it is issued to the `genesis` service, which holds what is given to nobody and releases it (`release`, `get_remaining`, `get_token`).
- The issuer gives up taking, freezing and cancelling for the token, for good, and the token can never be proxied: billing takes no token whose issuer kept one of these.
- `psi` names the `terms` service as the server of its host, and its text is a file of its site: the network token's terms are at `https://psi.<network>/token/psi/terms`. `genesis` serves no terms page and no site.
- Billing finds the token by its number (`get_token`), never by a name. No product code may spell the network token's name: it reads the label from the token.

## The content store: icons

A token's icon is a file in the content store (the Files app, service `ipfs`). `tokens` keeps only its handle and never sees the image.

- The wallet's plugin stores the image in the wallet's folder of the user's own files (`apps/tokens/icons/<token>`, through the Files app's client plugin, `ipfs.apps`: `app_usage`, `app_request` where room was not granted yet, `app_write`), then sends `setIcon(token, handle)`.
- `tokens` checks that the 36 bytes are a content id's, and asks the store's query service for the file's size in the transaction (`ipfs+1`: `fileSize(handle)`): a handle the store has no file under, or a file over 32 KiB, is refused.
- A page asks for the image through its own host, at `/proxy/ipfs/ipfs/<content id text>`; anything outside a page reads it from the Files app's host, `https://ipfs.<network>/ipfs/<content id text>`.
- The file is the issuer's own: if they delete it, the token shows no icon. Nothing in `tokens` keeps it stored. (Before, an icon was a file in `sites` that `tokens` linked on its own site as `/icon/<token>`; that link and the icon type are gone; the 32 KiB limit is held on the stored file's size.)

## The terms service

`terms` (`terms-service/`) is a service of this package whose whole code is one call of the terms library (`terms/`, `tokens-terms`). An issuer that is a plain account names it as the server of its host (`http-server.registerServer("terms")`), and its host then answers the terms pages of its tokens. An issuer whose account runs a service calls the library from its own `serveSys`. Either issuer says that its host has a page at its own address (`http-server.setOwnAddress(true)`): the terms page is framed by nobody, and a browser tab at any other app's address is sent into the dock. `TERMS-PAGE.md` has the convention.

## nft

An NFT is a number with an issuer (who minted it) and an owner. It carries nothing else: other services give it meaning by storing its number.

**`tokens` does not use it.** A token's issuer is an account named in the token's record; there is no NFT of a token and none of a name. `nft` is listed here because it was once how a token and a symbol were owned, and how billing held its three pricing records (below; billing holds no NFT now).

| Feature | Action | Notes |
|---|---|---|
| Mint | `mint(nftId?)` | The sender becomes issuer and owner |
| Burn | `burn(nftId)` | Owner only |
| Offer | `credit(nftId, debitor, memo)` | Owner only. The NFT waits; the owner still owns it until it is accepted |
| Accept | `debit(nftId, memo)` | The account it was offered to |
| Take back | `uncredit(nftId, memo)` | The owner who offered it |
| Offer, accepted at once if the receiver allows | `transfer(nftId, debitor, memo)` | |
| Accept automatically | `setAutoDebit(on?)` | Per account |
| Be told of movements | `setNotify(mask)`, `getNotify(issuer)` | An issuer's service is called (`nftMoved`) inside the action that moves an NFT it issued, and may refuse it |
| Reads for services | `getNft`, `exists`, `getNftHolder`, `getCredRecord` | |

Its events have readers (`packages/user/Nft/service/src/events.rs`): a change is told to the accounts it is to or from and to nobody else. The stored `ownerChange` event is still written beside them, for history.

## diff-adjust

THE SERVICE IS GONE FROM THE TREE (gofractally/psibase#2599); this section says what it was. A price that adjusted itself: per NFT, a counter of how often something happened in a time window, a target range, and a figure that stepped up when demand was above the range and down when below, with a floor. Actions: `create`, `increment`, `set_targets`, `set_window`, `set_floor`, `set_ppm`, `delete`, and reads (`get`, `get_diff`, `get_targets`). Only the owner of the NFT could change its settings.

It priced symbols by length. That use went with `symbol`. The billing service was its user after that, and its last: billing now keeps its three price adjusters as records in its own rows, moved by the same arithmetic (`packages/system/VirtualServer/service/src/adjuster.rs`), and calls no service for a price. With no caller left, the package (`DiffAdjust`), its place in the default sets of a chain and the library's view of it (`psibase::services::diff_adjust`) were removed. `packages/deprecated/NameMarket`, which is in no workspace and is not built, still names it.

## Who else works with tokens

Packages with Rust code that calls the service, uses its types or calls its client plugin (found by searching for `services::tokens`, `token_types` and `tokens-client-api`).

| Package | For |
|---|---|
| VirtualServer (system) | Billing in the network's token: each account's prepaid fuel is an escrow it holds for the account |
| MultiAuth (system) | Its billing tests |
| Genesis | Creates the network's token as `psi`, holds and releases it (above) |
| Invite | Paying for an invited account |
| Favor | Its invite tests |
| Escrow | Holding a deal's funds |
| Bridge | Tokens between chains: a wrapped token is named `<network>-<home name>` by the bridge, its issuer |
| Hosts, Mining | Prices and payments in a token |
| Explorer | Showing the billing token and balances |

The apps that worked only with the service that had this name before (TokenSwap, TokenStream, NameMarket, Fractals, Guilds, the older bridges) are in `packages/deprecated`.
