# The bridge service's interface

gofractally/psibase#2449. What a caller, a carrier's script and a page
need. The specification is the design book's `services/bridge.md`; the
rules are `core/src/lib.rs`, whose head comment is their statement.

`bridge` moves a token from the chain it was created on to another
psibase chain and back. At home the token is LOCKED in a vault; on the
other chain an equal amount of a WRAPPED token is given out. It trusts
`relay` (`../Relay/INTERFACE.md`) for what the other chain's `bridge`
said, and nothing else.

**Relay proves a hash, not a body.** `bridge` gives `relay` the SHA-256
of a transfer's body and puts the body in its own `sent` event. Whoever
carries the transfer brings the body beside the proven record; `bridge`
checks it against the record's hash before it reads a byte of it.

## Behaviours that are the owner's to confirm

| | As built | The switch |
|---|---|---|
| (a) A transfer not received before it expires | It can be VOIDED on the receiving chain (relay's `void`, by anyone, in the 7 days after expiry). The notice comes home, and `refund` gives the amount back to the account that sent it | `bridge_core::REFUNDS_VOIDED`. Off: a notice is refused and nothing is given back |
| (b) A transfer to an account that does not exist on the receiving chain, or into an address the token's issuer has frozen | `receive` is REFUSED (reasons 15, 14) and nothing is kept: the same record can be received later, until it expires; after that it is voided and refunded as in (a) | None |
| (c) A message that breaks a rule, and a Return for more than the vault holds | REFUSED (reasons 1 to 13). It expires, and its void and refund follow the same rules: a refund is paid only for a transfer this chain's bridge could have sent, and only out of the vault for that chain or the pool | None |

**Open with the owner.** A transfer to a chain whose producers have not
endorsed a channel back to this one can be neither received nor voided
there: its amount stays locked for good. The page is to ask the other
chain before sending; nothing in the service can.

## Actions

| Action | Who | Does |
|---|---|---|
| `open(token: u32)` | Anyone | Once for a token of this chain, before its first deposit: `bridge` accepts the token and offers the deposit `bridge.<account>` (kind 16). Refused for a token its issuer can still take back or cancel. Nothing for a wrapped token; nothing the second time |
| `send(token: u32, amount: Quantity, toChain: Checksum256, receiver: AccountNumber, days: u16) -> u64` | The account whose deposit is drawn on | Out of the sender's deposit: a token of this chain is locked in the vault for `toChain`; a wrapped token is taken back into the pool and goes only to its home chain. Gives `relay.send` the body's hash; the body, with the sender in it, is in the `sent` event. `days`, 1 to 22: how long it can be received. Answers the message's number |
| `receive(channel: Checksum256, checkpoint: Option<CheckpointClaim>, events: EventsClaim, record: Record, body: Vec<u8>) -> bool` | Anyone, in a transaction that carries the claims' proofs | The one shape every service that receives over relay has. Has `relay.accept` the record, requires `sha256(body) == record.bodyHash`, then: a transfer goes into its receiver's deposit; a notice of a void is recorded. Only on the channel this chain's producers endorsed for the sending chain. False: relay had processed the record already. A refusal fails the transaction and keeps nothing |
| `refund(channel: Checksum256, seq: u64, body: Vec<u8>) -> bool` | Anyone | Gives a voided transfer back into its sender's deposit: `channel` and `seq` name the void recorded from a notice, `body` is the transfer's body and must hash to what the notice named. False: given back before |
| `listen(chain: Checksum256) -> Checksum256` | Anyone | Declares to relay the channel `bridge` listens on for `chain`: the endorsed one. Nobody needs to call it to send or to receive: `send` declares it, and so does the first `receive` from a chain (a carrier proves for the endorsed channel until then). It is for one case: relay voids an expired transfer only on a channel the receiving service has declared, so on a chain whose bridge has never sent to nor received from the sending chain, somebody calls `listen` before the void |

`relay` calls no service and keeps no body. One transaction receives:
`relay.checkpoint` (if needed) and `bridge.receive`, with the proofs as
claims. The receiver's own `tokens.accept` and the transfer out of its
deposit go in a second transaction: a page's plugin puts evidence only
in a transaction whose actions are all its own app's.

## Where a body comes from

| Who needs it | Where it is |
|---|---|
| A carrier | `bridge+1`'s `relayBody(toChain, seq)`: from the node's stored `sent` event |
| The sender, for a refund | The same; or rebuilt from what the sender knows (token, amount, receiver, its own account); or from a link that carries it |
| A notice | Anybody rebuilds it: `relay::Voided { seq, bodyHash }.body()`, 40 bytes |

History can be pruned by a node. A body that nobody has and nobody can
rebuild means its transfer can be neither received nor refunded.

## Every reason, with its number

`receive` and `refund` refuse with these words (`bridge_core::reason::words`).

| Number | Words |
|---|---|
| 1 | it was not sent by the bridge of the chain it came from |
| 2 | this chain accepts transfers from that chain only on the channel its producers endorsed, and this came on another |
| 3 | this is not a transfer |
| 4 | its amount is nothing |
| 5 | it names no receiver |
| 6 | a token arrives only from its home chain |
| 7 | a wrapped token returns only to its home chain, and this is not it |
| 8 | this chain is not the home of that token |
| 9 | its token has more decimal places than a token can |
| 10 | it is for more than the token can ever be issued |
| 11 | another chain already uses this vault |
| 12 | this version of the bridge cannot read it |
| 13 | the vault for that chain holds too little |
| 14 | the token's issuer has frozen it |
| 15 | its receiver is not an account here |
| 16 | this bridge does not take voided transfers back |
| 17 | the voided transfer does not say who sent it |
| 18 | the voided transfer is not one this chain's bridge sent to that chain |
| 19 | this is not the transfer that was sent |
| 20 | that transfer cannot be given back yet: this chain has not been told that it was not received |
| 21 | the one who sent the voided transfer is not an account here |

## What bridge holds

Everything is in `tokens`, at addresses `trustee.beneficiary.kind.tag`.

| Address | Name | Holds | Who moves it |
|---|---|---|---|
| `bridge.<account>`, kind 16 | Deposit | What an account put in before sending; what arrived for it, or was given back to it, before it takes it | The account, in or out; `bridge` |
| `bridge.bridge`, kind 17, tag = the first 8 bytes of a chain id, as a 64-bit number (big-endian: `vault_tag`) | Vault | On a token's home chain: what is locked for one foreign chain. The whole chain id is recorded the first time a tag is used, and another chain with the same 8 bytes is refused | `bridge` only |
| `bridge.bridge`, kind 18 | Pool | On a foreign chain: the wrapped tokens `bridge` took back when they were sent home | `bridge` only |

**The pool's rule.** A wrapped token sent home is NOT burned: it goes
into the pool. An arriving `Lock`, and the refund of a voided `Return`,
are paid from the pool first, and only what the pool lacks is minted. A
token's issued total only grows in the token ledger, so burning on every
send home and minting on every arrival would use a wrapped token's
issuance up for good (gofractally/psibase#2457). A wrapped token's
SUPPLY, as the invariant and the pages mean it, is issued less retired
less the pool: the query `supply`.

| Table | Key | Value |
|---|---|---|
| Wrapped | The local token; and (home chain, home token) | Which local token stands for which token of another chain |
| Vault | The vault's tag | The chain it is for |
| Opened | A token of this chain | That `open` was called for it |
| Voided | (channel, `seq`) | A transfer of this chain voided where it was for: the chain, the body hash the notice named, and whether it was given back. Kept: relay can send a notice again at any time |

## Events (history)

| Event | When |
|---|---|
| `sent(seq, toChain, token, amount, sender, receiver, locked, body)` | A transfer left. `locked`: a token of this chain was locked (false: a wrapped one was taken back). `body`: the message's body |
| `arrived(fromChain, token, amount, receiver, minted)` | A transfer was received. `minted`: a wrapped token was given out (false: a token of this chain released) |
| `wrappedCreated(homeChain, homeToken, token)` | The first arrival of a token made its wrapped token |
| `voided(channel, seq, toChain)` | A notice was received: this chain's transfer `seq` to `toChain` was voided there |
| `refunded(channel, seq, toChain, token, amount, sender)` | A voided transfer went back into its sender's deposit |

## Queries

`bridge+1`, at host `bridge.<root>`, path `/graphql`. Public unless
marked. Chain and channel ids and bodies are hex; amounts and numbers
are decimal text.

| Query | Gives |
|---|---|
| `relayBody(toChain, seq)` | The body of a message `bridge` sent, or null: the name and arguments every service that sends over relay answers |
| `wrapped(homeChain, homeToken)` | The local token that stands for a token of another chain, if one has arrived |
| `home(localToken) { homeChain homeToken token }` | Where a wrapped token comes from; null for a token of this chain |
| `wrappedTokens(first?, after?) { homeChain homeToken token }` | The wrapped tokens here, in the order of their numbers: those with a number above `after`, as many as `first` is read as. `first` is read as 101 where none is given and where more than 101 is asked for, and as 1 where 0 is asked for; else as it is. An answer of fewer rows than that is the end of the list (so a reader that asks for more than 101 compares with 101, not with what it asked). A reader that wants pages of 100 asks for 101: a 101st row says there is a next page, asked with `after`: the number of the 100th. The bound is of one `wrappedTokens` field: a request that names the field several times is given so much for each |
| `supply(localToken)` | A wrapped token's supply: issued less retired less the pool. Null for a token that is not wrapped |
| `vault(token, chain)` | What is locked of a token of this chain for a chain |
| `opened(token)` | Whether deposits of a token are open at `bridge` |
| `endorsed(chain)` | Whether this chain's producers endorsed a channel for a chain |
| `channel(chain)` | That channel's id; null if none |
| `voided(channel?, first?) { channel toChain seq bodyHash refunded }` | The transfers of this chain voided where they were for, on one channel or on all, the lowest first, at most 50 |
| `judged(fromChain, fromService, body) { would reason why kind homeChain homeToken token amount receiver sender }` | What `receive` WOULD do now with that body from that chain's service: "received", "recorded" (a notice), "refused" with the reason, or "no-channel". The rules' reads, nothing moved. It says nothing of the record's proof, expiry or whether relay has processed it |
| `deposit(user, token)` | What `bridge` holds of one token for an account. The account only, on bridge's own host |
| `deposits(user, first?, after?) { rows { token amount wrapped } hasNextPage endCursor }` | What `bridge` holds for an account, ONE PAGE of it, in the order of the tokens' numbers: the tokens with a number above `after`, as many rows as `first` is read as at most. `first` is read as 100 where none is given and where more than 100 is asked for, and as 1 where 0 is asked for; else as it is. There is no list of deposits by account: one `deposits` field asks about each token `bridge` can hold, at most 400 of them, and then stops (a request that names the field several times asks about so many for each). So a page may hold fewer rows than were asked for, or none, and still say `hasNextPage`; the next page is asked with `after: endCursor`, the token the next page goes on after (the last one this page settled, a row or a token with nothing: it need not be a row's). `hasNextPage` false is the end. A token opened to deposits, or a deposit that arrives, below the cursor between two pages is not on the pages still to come: a read from the start has it. The account only, on bridge's own host |
| `sentBy(user, first)` | The transfers an account sent from this chain, the newest first, with their bodies, from the stored `sent` events. The account only |

## The invariant

For a token of this chain and one foreign chain B:

**vault for B = wrapped supply on B + on its way to B + on its way from B**

A transfer is on its way from when it is sent until the receiving bridge
has received it or the sending bridge has given it back: one not yet
carried, one that expired, one voided whose notice is not home, and one
whose void is recorded and not yet refunded, are all on their way. The
tests hold it after every step (`core/src/tests.rs`,
`service/src/tests.rs`, `service/src/real_tests.rs`).
