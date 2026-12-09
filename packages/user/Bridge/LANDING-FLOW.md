# The bridge's landing page: the target flow, and what stands between it and today

gofractally/psibase#2449. A NOTE, nothing built for it. It follows
`.claude/skills/psibase-app/SKILL.md` ("Asking another app for
something", "Who navigates", "Under the home dock") and
`../Tokens/APP-REQUESTS.md`. Facts were read from the tree at
`ce5fd917da` (head `b6e6226882` merged) and from the frame measurements
in `~/agents/app/two-chain-frames/out`.

## The owner's words (2026-12-08), in full

> Bridge Landing Page:
> - ask supervisor to ask user for permission to see (read only) a users
>   token balances, wallet shows the request and selects the token
>   balances it wants to disclose or all.
> - after we get back a list of their balances, then we can provide a
>   more helpful interface for the usr.
>
> Select Token Type: [Icon + Symbol] ... for each balance in their wallet.
>
> Send:
> Ammount: 100 PSI [max: $curbal]
> To: receiver@provider.otherchain
> Memo: For User from Me
> [send now]
>
> -> create iframe for bridge.provider.otherchain/embed
>    - if no login, then user is redirected to vault.provider.otherchain
>      exports the key to the inner vault.provider.otherchain..
> -> sender is now logged and so can Contact
>    bridge.provider.otherchain...make sure it has a relay and bridge and
>    that the bridge accepts PSI... (sender must have an account on both
>    chains to publish proof)
> -> ask bridge to verify the receiver account exists (and/or) the bridge
>    is willing to custody tokens for receiver
> -> at this point we are ready to send..
>    a. ask tokens to transfer 100 PSI to
>       bridge(sender):bridge/provider.otherchange(beneficiary) - wallet
>       may auto approve or may prompt..
> -> b. ask bridge to claim the transfer above, and forward to other
>       chain (emit the merkle proof)
>       merkle event: from bridge@sender_chain on behalf of
>       sender@sender_chain to bridge@otherchain chain on behalf of
>       receiver@otherchain 100 PSI
> -> [submit tranasction]
> -> observer mekrle event when next block comes in (~2 seconds)
> -> ask iframe relay.provider.otherchain to post message with the merkle
>    proof, and notify bridge of message in a single tranasction.
> -> tokens.otherchain emits a UI event for receiver because bridge
>    (trustee) has funds for (receiver) which receiver can claim.

Added by the owner the same day: "sender must select a 'from: ' [drop
down with their sub accounts / beneficiary accounts they can claim
from]". It is arrow 3a below.

Also ruled the same day: under the home dock no app page navigates and
home does all message passing and networking for framed apps; on a
page of its own a page navigates only because the supervisor told it
to; a movement out of what an app holds for a user is asked about by
the wallet unless the app is trusted; accepting a token is asked once;
relay messages are to get a trustee and a beneficiary, the sender
cross-posts the proof, relay notifies the receiver, and the receiver
asks the bridge to issue on the available claim.

## Each arrow

"Path" is whose code it is: bridge (mine), wallet (mine by assignment,
after the host's rule), relay, host (supervisor and broker), vault,
dock.

### 1. Ask to see the user's balances; the wallet shows the request and the user chooses which, or all

| | |
|---|---|
| Exists | The whole request flow: the bridge's plugin calls the wallet's `request_read`; `needs-user` with an id; the wallet's `approve.html` reads the request by id; the grant is kept per (user, app) and taken back in the wallet's Settings. The bridge's page does it today (`ui/src/lib/ask.ts`; e2e step 1e passes in a browser) |
| Missing | **Choosing which balances.** The grant is one yes or no for ALL own balances and all acceptances: `Reader { user, app, allowed }` (`Tokens/client-plugin/src/state.rs:145`); `request_read()` takes no argument; the approval screen has no selection |
| Missing | **Who makes the browser go.** Today the bridge's page builds the approval address and navigates itself, and the wallet's page navigates back itself. The rule is that the supervisor tells the top-level page; nothing in the client host does that yet |
| Path | wallet (a grant with a list of tokens, or all; the approval screen's selection; reads filtered by it); host (the redirect message); bridge (obey it) |
| Depends on | The host's redirect message for the navigation; nothing for the selection |

### 2. Select the token: icon and symbol, for each balance

| | |
|---|---|
| Exists | The bridge's `sendable()` lists each held token with its name, the wallet's balance and why one cannot be sent; the page shows it as a choice. Symbol: in the wallet's `balances_of_user` rows and in `token(id)`. Icon: `TokenInfo.icon_hash` from `token(id)`; the bytes at `https://tokens.<root>/icon/<token>?v=<hash>` |
| Missing | The icon on the bridge's page: `Sendable` carries no icon hash, and the bridge's content policy allows images from itself, profiles and branding only, not `tokens.<root>` (`service/Cargo.toml:31`) |
| Path | bridge (the field, the policy line, the image) |
| Depends on | Nothing. Under the dock, home fetches for a framed app: the image address then goes through home |

### 3. Amount, with the most being the current balance

| | |
|---|---|
| Exists | The balance is on the token's row; the plugin refuses more than is held (the wallet's and the service's words) |
| Missing | "max" beside the field, filling it |
| Path | bridge |

### 3a. From: the balance, one of the sender's sub-accounts, or a holding they can claim from

| | |
|---|---|
| Exists, for the wallet's own view only | `sub_accounts(page)` / `sub_accounts_of(token, page)`: the user's own named accounts (`SubAccount { token_id, token, name, tag, amount, … }`); `held_for_me(page)`: what others hold for the user (`Held { token_id, custodian, amount, kind, tag, withdrawable, whole_only, frozen }`). Both refuse another app's plugin (`own_view_only`) |
| Exists, for another app | Under the read grant only the user's OWN main balances (`balances_of_user`), not sub-accounts and not holdings (`APP-READ-GRANT.md`: "not what others hold for you") |
| Missing | The grant and its reads covering sources: a read for another app, under the grant, of "where this token can be paid from": the main balance, each sub-account of the token, and each holding of it where the user is beneficiary and `withdrawable` is true, with the amount and the wallet's own label for each. The approval screen must say that these are disclosed too, and (arrow 1) let the user choose which |
| Step a with such a source | The same call: the wallet's `request_payment` already takes `from`, and its one rule is that `from.beneficiary` is the user (`Tokens/client-plugin/src/plugin.rs:3059-3062`). A sub-account is `{user, user, kind, tag}`; a holding is `{trustee, user, kind, tag}`. The page hands back the address the wallet listed; it does not build one |
| Whose action is a claim from a trustee's holding | THE WALLET'S, and it stays ONE transaction, where the holding's terms let the beneficiary withdraw (`withdrawable`): it is a tokens transfer the user signs, added by the wallet's plugin to the bridge's open transaction, straight from the holding to where step a's destination is. Where only the trustee may move it, it is the TRUSTEE'S action: the bridge would have to ask that app's plugin (its own request flow), which nothing does today, so such a holding is listed as not available here, with why |
| Standing permission | Today refused for any source but the main balance (`plugin.rs:2989-2990`, `3137`). So a payment from a sub-account or a holding is approved once each time until the wallet's permissions gain a source (the same change as the homeward permission of `APP-REQUESTS.md` section 2) |
| Path | wallet (the read and the grant's scope; the permission's source); bridge (the choice on the page; `send` passes the chosen source) |
| Depends on | The wallet's build; nothing in the host beyond what step a needs anyway |

### 4. To: `receiver@provider.otherchain`

| | |
|---|---|
| Exists | Chain id to {proven name, provider}: relay's plugin `described(chain, channel)`. A provider is kept per (app, chain id) on the device (`Relay/client-plugin/src/lib.rs:36`). relay+1 lists the channels this chain holds with their names and whether endorsed (`chains { … }`) |
| Missing | **Any way from a provider's DNS name to a chain and a channel.** No call takes a provider or a name. A provider can only be kept once the chain id is known. No plugin call lists the chains this chain has registered or endorsed. The page asks for a 64-digit chain id today |
| Needed | Relay's plugin: `resolve(provider) -> { chain, channel, name, name_time, endorsed }`: ask `relay.<provider>` which chain it is (it already asks `chainId` there to check, `other.rs:103`), find the channel this chain holds for that id, refuse if none is endorsed; and `known() -> [Described]` for a list. The answer of the provider is untrusted: it only selects a channel this chain already holds and its producers endorsed |
| Path | relay (the two calls); bridge (parse `account@provider`, show "calls itself …" beside the provider) |
| Depends on | The outside-host allowance for `relay.<provider>` (a page cannot ask for it today; under the dock, home does the networking) |

### 5. Memo

| | |
|---|---|
| Exists | Nothing in the transfer: `Lock` and `Return` have no memo (`core/src/payload.rs:20-42`). The bridge's own transfers into and out of the deposit carry fixed memos. A tokens memo is at most 80 bytes; a transfer's body at most 255 bytes of dynamic data |
| Missing | Where a memo travels and where it is shown |
| Proposal | A trailing optional `memo` (at most 80 bytes, the token ledger's own bound) in `Lock` and `Return`; the receiving bridge puts it on its transfer into the receiver's holding, so the wallet's "bridge now holds 100 more for you" notice carries it. It is in the body, so it is in the sender's `sent` event and under the hash relay proves; never in objective state of its own |
| Path | bridge (payload, service, plugin, page) |
| Depends on | Nothing; it changes the body's bytes, so it goes with the next change of the body (the relay beneficiary) |

### 6. Create a frame of `bridge.provider.otherchain/embed`; no login there: the vault exports the key to the inner vault

| | |
|---|---|
| Exists | Nothing serves `/embed` on this tree. The bridge's policy says `frame-ancestors 'self'`: no other origin can frame it. The supervisor accepts a page only of its own network and may be framed only by `{{root}} *.{{root}}` |
| Measured (`two-chain-frames`) | A frame of site B under a page of site A: its localStorage and IndexedDB are a separate store per top-level site in Chromium (WebKit: IndexedDB; Firefox build measured: not partitioned). The node's in-transit cookie (`__Host-`, SameSite=Strict) reaches B's frame under A in NO browser: "the vault's cookie leg does not cross sites". What works in all three: a CLICK inside B's frame opens the vault's own page as a top-level window, which sees that its opener is the vault's own framed origin and answers that frame directly; the embedding page hears nothing. If the EMBEDDING page opens the window instead, it can substitute its own key and read the answer: so the frame must open it, on a click. A non-extractable key made in the frame survives a restart |
| Missing | The `/embed` document; a framing policy that names who may frame it (the other chains this chain's producers endorsed? any https origin, since the frame decides nothing on the embedder's word?): **a question for the owner**; the sign-in inside the frame by the click-opened vault page; the supervisor accepting to run under a foreign top-level page for that document |
| Path | bridge (`/embed`, its messages); vault and host (the key export into the frame, the supervisor under a foreign ancestor); dock (under home, home makes the frame and carries the messages) |
| Depends on | The vault's framed sign-in (`project two-chain frames`); the owner's answer on who may frame |

### 7. In the frame: make sure the other chain has a relay and a bridge, and that the bridge accepts the token

| | |
|---|---|
| Exists | Public queries on the other chain: relay+1 `chainId`, `endorsed(chain)`, `listening(service, chain)`; bridge+1 `wrapped(homeChain, homeToken)`, `endorsed(chain)`, `judged(fromChain, fromService, body)` which says what `receive` would do with exactly this transfer and why not. Tested on chains |
| Missing | Asking them from the sender's page: today only through relay's outside call (which a page cannot be allowed), not through a frame |
| In the frame | `check(fromChain, body) -> { would, why }` = the frame's own bridge+1 `judged`, plus "this chain's producers endorsed a channel for fromChain" (without it the transfer can be neither received nor voided: the open point in `MOCK.md`) |
| Path | bridge (`/embed`) |
| Depends on | 6 |

### 8. Verify the receiver exists, or that the bridge will hold for them

| | |
|---|---|
| Exists | `judged` already refuses "its receiver is not an account here" |
| Missing | Nothing new once 7 exists; "will hold for an account that does not exist yet" is not a thing today (the token ledger holds only for known accounts) |
| Path | bridge |
| Depends on | 7. **Open for the owner:** whether the bridge should hold for a name that is not yet an account |

### 9. a. Ask tokens to transfer 100 PSI to `bridge(sender):bridge/provider.otherchain(beneficiary)`; the wallet may approve by itself or ask

| | |
|---|---|
| Exists | The bridge's plugin asks the wallet's `request_payment(tx, token, amount, from the user's balance, to, memo, standing proposal, back)`; one-time approval or `needs-user`; in a browser the wallet's approval page shows and the person approves (e2e step 2, up to the host's limit) |
| In the ledger's terms | An address is `{trustee, beneficiary, kind, tag}` and BOTH accounts are accounts of this chain; the tag is 16 bytes. Today: the sender's deposit `{bridge, sender, 16}`; the vault `{bridge, bridge, 17, tag = first 16 bytes of the other chain's id}`; the pool `{bridge, bridge, 18}`. "bridge/provider.otherchain" cannot be a beneficiary as written. Read as intended, it is **`{trustee: bridge, beneficiary: sender, kind: a new kind, tag: the other chain}`**: held by the bridge, still the sender's, earmarked for that chain. Expressible; nothing uses it |
| Can the vault be the direct destination | The wallet's plugin would accept any `to`. The token SERVICE would refuse: a third party deposits only where the row's terms allow anyone to, and the vault's do not; a row that does not exist opens only under the trustee's offer, which the bridge makes for kind 16 only. So the wallet's transfer goes into a holding that is the sender's, and the bridge's own action moves it on, as today |
| Missing | The host signing a transaction two plugins added to (the host builder's `add_allowed`); the standing permission on the wallet's page ("may auto approve"); the earmarked holding if the owner wants it instead of the plain deposit |
| Path | host; wallet; bridge (the address) |
| Depends on | The host's rule, then the wallet's build (`APP-REQUESTS.md`) |

### 10. b. Ask the bridge to claim that transfer and forward it; the merkle event

| | |
|---|---|
| Exists | `bridge.send`: takes the amount out of the sender's deposit into the vault for that chain (or a wrapped token into the pool), gives relay the hash of the body, emits the body in its `sent` event. Relay emits the record as a merkle event: from chain, to chain, number, from service, to service, expiry, body hash |
| Missing | **"on behalf of sender … on behalf of receiver" in the record.** Today the receiver and the sender are in the BODY, which relay does not read; the record names services only. The coming relay change (a trustee and a beneficiary on a message) puts the receiving account in the record |
| Path | relay (the record); bridge (send with a beneficiary; the body loses what the record now says) |
| Depends on | The relay change, not started; do not act before it is specified |

### 11. Submit the transaction

| | |
|---|---|
| Exists | One transaction of [bridge.open if needed, the wallet's transfer, bridge.send]; signed in the terminal client today |
| Missing | In a browser: refused at the host ("this needs your confirmation, which this client cannot ask for yet") |
| Path | host |

### 12. Observe the merkle event when the next block comes in (about 2 seconds)

| | |
|---|---|
| Exists | The plugin reads the transfer's number and body from the bridge's `sent` event after the transaction; relay's plugin says `waiting` with `ready_at_block`, then `ready` |
| The owner's design | A RECENT message is proven by its own block's finality commits, within about two seconds. The 128-block range checkpoint is only for OLD proofs |
| Built today | Only the checkpoint proof: a message is provable from the first multiple of the range length above its block, once the sending chain's irreversible block has reached it (`Relay/client-plugin/src/other.rs:127`, `Merkle/core/src/range.rs:37`). Block time 1 s. Range 128 (the default): 1 to 128 s, about 64 s typical, plus finality. Range 8 (the demo pairs): 1 to 8 s, about 4 s typical, plus finality. The finality lag for one producer under BFT was not measured |
| Missing | The recent proof. The relay's builder is working it out (`packages/user/Relay/RECENT-PROOF.md`, to come). **The page's wait depends on it**: until it lands the page says how long from `ready_at_block`, not "about two seconds" |
| Path | relay, merkle |

### 13. Ask the frame of `relay.provider.otherchain` to post the message with its proof and notify the bridge, in one transaction

| | |
|---|---|
| Exists | The other direction of the same thing: on the RECEIVING chain's own page, relay's plugin `prove_into(tx, from_chain, seq, channel)` attaches the evidence to the bridge's transaction, which holds `bridge.receive` alone; signed unasked; done for real through the terminal client and in the e2e's carrier step. The carrier program does it without a browser |
| Missing | Doing it from the SENDER's page: the frame of the other chain (6) signed in as the sender there, fetching the proof from the sending chain (the embedding page hands it down, or the frame's relay plugin asks the sending chain's provider), and submitting. "The sender must have an account on both chains" stands: the frame's transaction is the sender's on the other chain, and pays there |
| With the relay change | It becomes relay's own action (post the proven record for a beneficiary) and relay notifies; the bridge issues when the receiver claims |
| Path | bridge and relay (`/embed` of each, or one frame that holds both plugins); host and vault (6) |
| Depends on | 6, 12; the relay change decides its final form |

### 14. Tokens on the other chain emits a UI event for the receiver: the bridge (trustee) holds funds for them

| | |
|---|---|
| Exists | The token service's `Transferred` event is read by the parties of both addresses, so the beneficiary of `{bridge, receiver, 16}` is a reader when the bridge pays in. The wallet's plugin folds it in and raises its own notice "bridge now holds <amount> more for you", with the memo; the wallet's home lists "Held for you" |
| Missing | It is a history event today, not a UI event (the UI event work is on its own branch); it is live only while the wallet's plugin runs for that user |
| Path | wallet, events |

### 15. The receiver claims

| | |
|---|---|
| Exists | From the bridge's page or view: `take` (accept, and out of the deposit); from the wallet alone: its own withdraw of a holding |
| Ruled | The wallet asks, unless the bridge is trusted (a standing permission for that direction); accepting a token is asked once per token |
| Missing | All of `APP-REQUESTS.md` sections 2 to 4; and, with the relay change, "the receiver asks the bridge to issue on the available claim" replaces the bridge issuing at receive |
| Path | wallet; bridge; relay |

## Order of building

Nothing here starts before its line's dependency has landed.

1. **Bridge only, no dependency:** the token's icon on the page and
   the policy line; "max"; `account@provider` parsed once relay can
   resolve it (the field first accepts both forms).
2. **Host (its builder):** a shared transaction two plugins added to is
   signed (`add_allowed`); the supervisor tells a top-level page to
   redirect, and to return. Then the bridge's page and the wallet's
   approval page obey instead of navigating themselves.
3. **Wallet (`APP-REQUESTS.md`), after 2:** the payment out of an
   app's holding; the `accept` request; `deposit_into` and
   `withdraw_from` removed, the bridge, the exchange and the symbol
   market moved over; the standing permission with the user's limits,
   an end date and the Settings card. With it: the balances grant by
   token, and the "From" sources (3a): the read under the grant, and a
   permission that can name a source. The bridge's page gains the
   "From" choice in the same step; until then it sends from the main
   balance only.
4. **Relay:** `resolve(provider)` and `known()`; the recent proof
   (12, `Relay/RECENT-PROOF.md`), on which the page's two seconds
   depend.
5. **The relay beneficiary change** (to be specified): the record
   names the receiving account; the sender cross-posts; relay
   notifies; the receiver claims through the bridge. The bridge's
   body, service, rules and tests change with it; the memo (5) and the
   earmarked holding (9) go in the same change of the body.
6. **Framing another chain:** the owner's answer on who may frame
   `/embed`; the vault's sign-in inside the frame; the supervisor under
   a foreign page; then the bridge's `/embed` (checks 7 and 8, the
   post of 13) and, under the dock, home carrying its messages.
7. The page's e2e walks the whole of it between two chains, with the
   stated limits removed one by one as each piece lands.

## Questions this note leaves with the owner

- Who may frame `bridge.<network>/embed` (6).
- The destination of step a: the sender's plain holding at the bridge
  as today, or a holding earmarked for the other chain (9).
- Whether the bridge holds for a name that is not yet an account (8).
