# The bridge service's interface

gofractally/psibase#2449. What a caller, a carrier's script and a page
need. The specification is the design book's `services/bridge.md`; the
rules are `core/src/lib.rs`, whose head comment is their statement.

`bridge` moves a token from the chain it was created on to another
psibase chain and back. At home the token is LOCKED in a vault; on the
other chain an equal amount of a WRAPPED token is given out. It trusts
`relay` (`../Relay/INTERFACE.md`) for what the other chain's `bridge`
said, and nothing else.

## Three behaviours that are the owner's to confirm

| | As built | The switch |
|---|---|---|
| (a) A transfer to an account that does not exist on the receiving chain | It is SENT BACK: the bridge there mints or releases nothing and answers with a message of the same amount to the account that sent it. An answer names no sender, so it is never answered in turn | `bridge_core::SENDS_BACK`. Off: such a message is held (reason 36) until an account of that name exists |
| (b) The token's issuer has frozen the vault, or the receiver's deposit | The message is HELD (reason 35) and applied by `apply` once it is unfrozen. A token that can be frozen can still be sent: there is no "must be unfreezable" rule | None |
| (c) A message that breaks a rule, and a Return for more than the vault holds | A rule-breaking message (reasons 1 to 11) is DROPPED: it can never be valid. A Return for more than the vault for that chain holds is HELD (reason 33), as is an alternative this version cannot read (32) | None |

## Actions

| Action | Who | Does |
|---|---|---|
| `open(token: u32)` | Anyone | Once for a token of this chain, before its first deposit: `bridge` accepts the token and offers the deposit `bridge.<account>` (kind 16). Refused for a token its issuer can still take back or cancel. Nothing for a wrapped token; nothing the second time |
| `send(token: u32, amount: Quantity, toChain: Checksum256, receiver: AccountNumber, days: u16) -> u64` | The account whose deposit is drawn on | Out of the sender's deposit: a token of this chain is locked in the vault for `toChain`; a wrapped token is taken back into the pool and goes only to its home chain. Sends the message through `relay.send`, with the sender in it. Answers the message's number |
| `receive(channel: Checksum256, seq: u64) -> u8` | Anyone, any number of times | Takes message `seq` that waits for `bridge` in relay's inbox on `channel` (`relay.take`) and deals with it. Answers the outcome's number. It does not fail for a message it takes |
| `apply(channel: Checksum256, seq: u64) -> u8` | Anyone | Tries a held message again, by the same rules. Answers the outcome's number: 0 if no such message is held |

`relay` calls no service: there is no `onMessage`. A delivered message
waits in relay's inbox, which holds at most 256 for `bridge` on a channel.
A row `bridge` never took would in time hold back every other, so
`receive` ends without failing for every row it takes. What it does
depends only on what relay hands over, never on who calls.

One transaction can deliver and receive: `relay.checkpoint` (if needed),
`relay.deliver`, `bridge.receive`, and the receiver's own `tokens.accept`
and `tokens.transfer` out of its deposit, with the proofs as claims. That
is a script's to build (`live/demo.sh`, `service/src/real_tests.rs`); a
page's plugin cannot put another service's actions beside a proof.

## What `receive` and `apply` answer

| Number | Outcome | |
|---|---|---|
| 0 | Nothing | No such message waits for `bridge` there (not delivered, or taken already); or no channel of that chain is endorsed yet, and the message is left where it is. For `apply`: no such message is held |
| 1 | Applied | A wrapped token was given out, or a token of this chain released, into the receiver's deposit (`bridge.<receiver>`, kind 16). The receiver takes it into its balance itself |
| 2 | Held | Kept in the bridge's own table with a reason. `apply` tries again |
| 3 | Dropped | Thrown away, with a reason: it could never be valid |
| 4 | Sent back | Its receiver is not an account here: the amount is on its way back to the account that sent it |

## Every reason, with its number

| Number | Drops or holds | Words (`bridge_core::reason::words`) |
|---|---|---|
| 1 | Drops | it is not from the bridge of the sending chain |
| 2 | Drops | it came on a channel that is not the one this chain's producers endorsed for that chain |
| 3 | Drops | it is not a bridge message |
| 4 | Drops | its amount is nothing |
| 5 | Drops | it names no receiver |
| 6 | Drops | a token arrives only from its home chain |
| 7 | Drops | a wrapped token returns only to its home chain, and this is not it |
| 8 | Drops | this chain is not the home of that token |
| 9 | Drops | its token has more decimal places than a token can |
| 10 | Drops | it is for more than the token can ever be issued |
| 11 | Drops | another chain already uses this vault |
| 32 | Holds | this version of the bridge cannot read it |
| 33 | Holds | the vault for that chain holds too little |
| 34 | Holds | its receiver is not an account here, and it cannot be sent back |
| 35 | Holds | the token's issuer has frozen it |
| 36 | Holds | its receiver is not an account here (only where sending back is switched off) |

A held row's reason is rewritten when the reason changes (a `held` event
each time, once). The held table has no limit: rows enter it only from
the endorsed channel of a chain, from that chain's `bridge`.

## What bridge holds

Everything is in `tokens`, at addresses `trustee.beneficiary.kind.tag`.

| Address | Name | Holds | Who moves it |
|---|---|---|---|
| `bridge.<account>`, kind 16 | Deposit | What an account put in before sending; what arrived for it before it takes it | The account, in or out; `bridge` |
| `bridge.bridge`, kind 17, tag = the first 16 bytes of a chain id | Vault | On a token's home chain: what is locked for one foreign chain. The whole chain id is recorded the first time a tag is used, and another chain with the same 16 bytes is refused | `bridge` only |
| `bridge.bridge`, kind 18 | Pool | On a foreign chain: the wrapped tokens `bridge` took back when they were sent home | `bridge` only |

**The pool's rule.** A wrapped token sent home is NOT burned: it goes
into the pool. An arriving `Lock` is paid from the pool first, and only
what the pool lacks is minted. A token's issued total only grows in the
token ledger, so burning on every send home and minting on every arrival
would use a wrapped token's issuance up for good
(gofractally/psibase#2457). With the pool, issued = what circulates + the
pool, which never exceeds the most that was on that chain at once. A
wrapped token's SUPPLY, as the invariant and the pages mean it, is issued
less retired less the pool: the query `supply`.

| Table | Key | Value |
|---|---|---|
| Wrapped | The local token; and (home chain, home token) | Which local token stands for which token of another chain |
| Vault | The vault's tag | The chain it is for |
| Opened | A token of this chain | That `open` was called for it |
| Held | (channel, `seq`) | The message's bytes as delivered, and the reason's number |

## Events (history)

| Event | When |
|---|---|
| `sent(seq, toChain, token, amount, sender, receiver, locked)` | A message left. `locked`: a token of this chain was locked (false: a wrapped one was taken back) |
| `arrived(fromChain, token, amount, receiver, minted)` | A message was applied. `minted`: a wrapped token was given out (false: a token of this chain released) |
| `wrappedCreated(homeChain, homeToken, token)` | The first arrival of a token made its wrapped token |
| `held(channel, seq, reason)` | A message was taken and is held, or is held for another reason now |
| `dropped(channel, seq, reason)` | A message was taken and dropped |
| `sentBack(channel, seq, toChain, answer, amount, receiver)` | A message's receiver is not an account here: its amount is on its way back to `receiver` on `toChain`, as this chain's message `answer` |

## Queries

`bridge+1`, at host `bridge.<root>`, path `/graphql`. Public unless
marked. Chain and channel ids are hex; amounts and numbers are decimal
text.

| Query | Gives |
|---|---|
| `wrapped(homeChain, homeToken)` | The local token that stands for a token of another chain, if one has arrived |
| `home(localToken) { homeChain homeToken token }` | Where a wrapped token comes from; null for a token of this chain |
| `wrappedTokens { homeChain homeToken token }` | Every wrapped token here |
| `supply(localToken)` | A wrapped token's supply: issued less retired less the pool. Null for a token that is not wrapped |
| `vault(token, chain)` | What is locked of a token of this chain for a chain |
| `opened(token)` | Whether deposits of a token are open at `bridge` |
| `endorsed(chain)` | Whether this chain's producers endorsed a channel for a chain |
| `channel(chain)` | That channel's id; null if none |
| `held(channel?, first?) { channel fromChain seq reason why kind homeChain homeToken token amount receiver sender }` | The messages `bridge` holds, on one channel or on all, the lowest first, at most 50: why, and what each says where it can be read |
| `judged(channel, fromService, payload) { would reason why kind homeChain homeToken token amount receiver sender }` | What `receive` WOULD do now with a message that waits on `channel`: "applied", "sent-back", "held", "dropped" or "not-taken", with the reason. The caller brings the message (relay+1's `inbox` lists them): the rules' reads, and nothing moved |
| `deposit(user, token)`, `deposits(user)` | What `bridge` holds for an account. The account only, on bridge's own host |
| `sentBy(user, first)` | The transfers an account sent from this chain, the newest first, from the stored `sent` events. The account only |

**What is not there, and why.** `bridge+1` cannot list what waits for
`bridge` in relay's inbox: a service (and its query service) reads only
its own account's rows, and `relay` has no action that reads a message
without taking it. relay+1's public query `inbox(channel, service)` lists
it; a script reads that and asks `judged` for each row.

## The invariant

For a token of this chain and one foreign chain B:

**vault for B = wrapped supply on B + on its way to B + on its way from B**

A message is on its way from when it is sent until the receiving bridge
has applied it, sent it back or dropped it: one that relay has not
delivered, one that waits in relay's inbox, and one that `bridge` holds,
are on their way. A message sent back stops counting, and its answer
counts from then on. The tests hold it after every step
(`core/src/tests.rs`, `service/src/real_tests.rs`, `service/src/tests.rs`).
