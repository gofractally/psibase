# NFTs on the address model

The design of the `nft` service after gofractally/psibase#2411. It replaces the
owner, credit and debit rows with the address, acceptance and issuer rules of the
token service (`packages/user/Tokens/ONE-TRANSFER-DESIGN.md`), so that an NFT and
a token are one concept of asset, ownership and transfer. An NFT differs in one
thing: it is not divisible.

Every statement below is marked by where it comes from:

- **Decided**: the direction of #2411 (the owner, 2026-12-05) and his ruling of
  2026-12-20 that the NFT service is brought up to date and reserved names are
  its NFTs.
- **Proposed**: this document's, to be put to the owner. Section 14 lists them.

## 1. In short

| | Today | After |
|---|---|---|
| Where an NFT is | one `owner`, and at most one open offer in a second table | one address `{trustee, beneficiary, kind, tag}` on the NFT's own row |
| Sent to a plain account | lands at once, without that account doing anything | waits under the sender until the receiver claims it |
| Held by a third party (a market, an escrow) | cannot be said | `{T, B, kind, tag}` with the terms a token escrow has |
| An NFT's name | one 32-bit number for the whole chain | `{issuer, id}`: each issuer numbers its own |
| Who mints | any account | an issuer that registered; only an account with a service registers |
| Who burns | the owner | only the issuer; a holder gives an NFT back by an ordinary transfer |
| Who may read | anybody | the parties of its address, an issuer that sees all, and anybody once its trustee says so |
| Rows a transfer writes | two to four (NFT, credit, pending, holder) | one |
| Tables in objective state | seven | three |

## 2. Objective state

Three tables. Nothing else is kept: no count per owner, no list per account, no
record of burned ids, no history.

| Table | Key | Row | Bytes |
|---|---|---|---|
| `Nft` | `(issuer, id)` | `issuer, id, trustee, beneficiary, kind, tag, terms, orders` | 39 |
| `Issuer` | `issuer` | `issuer, next_id, settings, proxies, may_proxy` | 15 |
| `Accepted` | `(account, issuer)` | `account, issuer, state` | 17 |

- The `Nft` key gives "all of an issuer's NFTs" as a range with no secondary
  index, and an issuer that divides its 32 bits reads a group as a range.
- A burned NFT's row is deleted, with an event. Its id is free again.
- `proxies` and `may_proxy` are the token's two bytes. They are stored from the
  first version and must be 0 until issuer overrides are built (section 13), so
  that no stored row changes then.

## 3. The address of an NFT

The token's address, unchanged: 25 bytes, the SDK's
`psibase::services::tokens::Address`.

| Address | Meaning |
|---|---|
| `{a, a, 0, 0}` | owned by `a` |
| `{a, a, kind >= 16, tag}` | owned by `a`, grouped by `a` under that kind and tag (a pocket) |
| `{s, r, WAITING, 0}` | offered by `s` to `r` and not yet taken |
| `{T, B, kind, tag}`, `T != B`, kind 0 or `>= 16` | held by `T` for `B` |
| `{issuer, issuer, RETIRED, 0}` | taken back by its issuer and kept |

- `UNISSUED` is no place of an NFT. In events a mint is a move from
  `{issuer, issuer, UNISSUED}` so that one shape describes every move.
- A waiting NFT has no tag. A token's waiting escrow is tagged with the transfer's
  number because two transfers alike in everything must wait as two rows; an NFT
  is one thing, so no number is read or written for it.
- The well-formedness rule is the token's (`check_addr`): no empty account, a tag
  needs a kind, kinds 4 to 15 are refused, the token's own kinds name the issuer.

**Terms** are on the NFT's row and are set by the transfer that places it
(*proposed* in #2411). Kept: `TRUSTEE_WITHDRAWS` 0x01, `BENEFICIARY_WITHDRAWS`
0x02. Dropped, as they are about amounts or about strangers: `ANYONE_DEPOSITS`,
`LINKS`, `KEEP_ZERO`, `ALL_OR_NOTHING`, and with them the table of offers by
address.

**Orders** are the bits of the row that change during its life, each by one
party: `TRUSTEE_PROVES` 0x01, `BENEFICIARY_PROVES` 0x02, `FROZEN` 0x04 (the
issuer's), and for an NFT `PUBLIC` 0x08 (the trustee's, section 8). A move to an
address with another trustee clears `PUBLIC` and both proof orders: they were the
previous parties' say. `FROZEN` stays: it is about the NFT.

## 4. The rule

One action moves an NFT: `transfer(nft, to, memo, data, flags, terms)`. There is
no `from`: an NFT is in exactly one place and the service reads it.

### Leaving

The token's rule without its amounts.

| Sender | May take the NFT from where it is |
|---|---|
| the address's trustee | where the terms have `TRUSTEE_WITHDRAWS` |
| the address's beneficiary | where the terms have `BENEFICIARY_WITHDRAWS` |
| the issuer, by its right | anywhere, unless it gave the right up (`UNRECALLABLE`) |
| anybody else | never |

A frozen NFT is moved by nobody but an issuer that kept its right.

### Arriving

| `to` | Sender | Outcome |
|---|---|---|
| own, `{a, a, 0, 0}` | `a` itself (a claim, or out of a pocket) | lands; `a` must have accepted the issuer |
| | the trustee of where it was, going back to itself (`from.trustee == a`: taken back, refused, released) | lands; nothing is asked, the trustee does not change |
| | anybody else, `a` refuses this issuer | refused |
| | anybody else, `a` set "lands", the issuer does not require the claim, no `WAIT` flag | lands |
| | anybody else, otherwise | waits at `{sender, a, WAITING, 0}`; `a` must be an account |
| a pocket, `{a, a, kind, tag}` | `a` | lands |
| held for another, `{T, B, kind, tag}` | `T` | lands with the stated terms, or either party may take it where none are stated; `B` must be an account and must not refuse this issuer where it could take the NFT |
| | anybody else | refused: an NFT comes under a trustee only by the trustee's own act |
| `{issuer, issuer, RETIRED}` | the issuer | lands |
| `WAITING` or `UNISSUED`, named by the caller | anybody | refused |

- **A trustee holds only what it accepted.** Whoever becomes the trustee of an
  NFT's address (an owner, the sender of a waiting transfer, a market) must have
  accepted its issuer. The issuer is taken to have accepted its own.
- `WAIT` is refused toward anything but an account's own address, as for a token.
- A waiting NFT has three exits, each the ordinary transfer: the receiver claims
  it (to its own address), the receiver sends it back (to the sender's own), the
  sender takes it back.

### Where this differs from the token rule

| Difference | Why |
|---|---|
| Nobody but the trustee places an NFT at an address it is trustee of; no offers are stored | *Proposed* in #2411. A trustee claims an NFT from where the sender placed it under the sender's own trusteeship, as the escrow moves tokens. |
| A waiting NFT has no tag | Section 3. It saves the read and the write of a counter. |
| Only the issuer burns, and `RETIRED` is a place | *Decided.* For a token anybody who may take funds may retire them. |
| An issuer may require the claim | *Decided.* |
| A refusal also covers being named beneficiary of an NFT one could take | *Proposed.* Otherwise "refused" leaves a way to fill an account's list. |

## 5. Acceptance

Per issuer, as a token's is per token (*decided*).

- `accept(issuer)` records that the account accepts that issuer's NFTs. The row's
  existence is the record. It is never removed.
- `setState(issuer, state)`: what an NFT of that issuer does when somebody else
  sends it to the account's own address. 0 waits (the default), 1 lands, 2 is
  refused. Only for an issuer the account accepted.
- An account that accepted nothing of an issuer is offered its NFTs only as
  waiting transfers under their senders. Nothing of the account changes and
  nothing is written under its name.
- There is no setting for every issuer at once.
- Claiming does not accept. Where the receiver signs the transaction, the client
  plugin puts `accept` (if it is the first time) and the claim in the same
  transaction (*proposed* in #2411).

## 6. The issuer

- **Registering** (*decided*): `register(settings, may_proxy)`, once, by an
  account that has a service. A plain account does not register and so does not
  mint. The check is made when registering and not again: it is a convention that
  an issuer's host explains its NFTs, not consensus.
- **Settings**: the token's bits with the token's numbers, and one of the NFT's
  own.

  | Bit | Setting | |
  |---|---|---|
  | 1 | `UNRECALLABLE` | the issuer gives up taking by its right; one way |
  | 2 | `UNFREEZABLE` | the issuer gives up freezing; one way |
  | 4 | `UNCANCELLABLE` | the issuer gives up cancelling its set; one way |
  | 16 | `ISSUER_SEES_ALL` | fixed when registering |
  | 32 | `CLAIM_REQUIRED` | every NFT sent to an account's own address waits for its claim; fixed when registering |

- **Minting**: `mint(id) -> id`, by the issuer. With an id, that id (not 0, not
  in use); without, the issuer's next number, which is refused if the issuer
  already used it as a chosen id. The NFT lands at the issuer's own address.
  Chosen ids stay (*decided*): an issuer's id can be the key of its own table.
- **Burning** (*decided*): `burn(id)`, by the issuer, of an NFT it could take
  now. A holder gives an NFT back by placing it at `{holder, issuer}` and calling
  the issuer's own action, which refuses, or claims and burns, or claims and
  keeps it at `{issuer, issuer, RETIRED}`.
- **Taking and freezing**: a transfer by the issuer under its right, and
  `freeze(id, frozen)`, each unless given up.

## 7. Actions

Every argument is typed and bounded. The largest action is `transfer`: 12 bytes
of name, 25 of address, a memo of at most 80, data of at most 256, two bytes of
flags and terms.

| Action | Sender | Reads | Writes | Event |
|---|---|---|---|---|
| `register(settings, may_proxy)` | an account with a service | issuer, code | issuer | `Registered` |
| `setConf(settings)` | the issuer | issuer | issuer | `ConfSet` |
| `mint(id?) -> id` | the issuer | issuer, NFT | NFT, issuer when it numbers | `Moved` |
| `transfer(nft, to, memo, data, flags, terms)`, lands | who may take it | NFT, issuer, receiver's acceptance | NFT | `Moved` |
| ..., waits for an account that accepted nothing | | NFT, issuer, acceptance, whether the account exists | NFT | `Moved` |
| ..., taken back by its sender | | NFT, issuer | NFT | `Moved` |
| `burn(id)` | the issuer | NFT, issuer | NFT (deleted) | `Moved` |
| `freeze(id, frozen)` | the issuer | NFT, issuer | NFT | `OrdersSet` |
| `setPublic(nft, public)` | the trustee | NFT | NFT | `OrdersSet` |
| `accept(issuer)` | any account | issuer, acceptance | acceptance | `Accepted` |
| `setState(issuer, state)` | an account that accepted | acceptance | acceptance | `StateSet` |
| `getNft(nft)`, `getIssuer(issuer)` | another service | one row | | |

A transfer that lands is three reads and one write (*decided* as the target),
against a token's three and two.

## 8. Reading

**The rule** (*proposed* in #2411): a private NFT is answered to the parties of
its address, to a sub-account of its trustee, and to its issuer where the issuer
registered as seeing all. To anybody else it is answered as an NFT that does not
exist. A public NFT is read by anybody.

**Public** is one bit on the row, clear when minted, set and cleared by the
trustee of the NFT's address, and cleared whenever the NFT comes under another
trustee.

**On chain**: `getNft(nft)` answers the calling service under the rule above. An
issuer whose service must know who holds its NFT (the admin of a rate limiter)
registers as seeing all.

**The query service** (`nft+1`) keeps the two lists of #2411 in the write-only
database, as the token service keeps its list by trustee: the service writes them
in the action that moves the NFT, only queries read them, and no rule depends on
them.

```
by trustee:      (trustee,     issuer, kind, beneficiary, tag, id) -> terms, orders
by beneficiary:  (beneficiary, issuer, kind, trustee,     tag, id) -> terms, orders
```

An owned NFT has the first entry only. A move removes the entries of the old
address, which the service has just read, and puts the new ones. The entry
carries the terms and orders so that a list is answered from the index alone.

The schema has one list field, `nfts(trustee, beneficiary, issuer, kind, tag)`,
every argument optional, paged by a typed cursor, and each of an issuer's pages
is that query with some arguments fixed. Every lookup by key has a capped list
form. Every read is a get or a bounded range: no query walks a table.

## 9. Events

The UI events are one enum under `#[psibase::ui_events]`, and `Moved` is the
service's one history event, with its readers as its first argument (as the
transaction service's `applied` has). The data of each is the PSSZ record of its
fields and is under 500 bytes.

| Event | Fields | Readers |
|---|---|---|
| `Registered` | `issuer, settings` | everybody |
| `ConfSet` | `issuer, settings` | everybody |
| `Moved` | `issuer, id, from, to, terms, orders, flags, memo, data, by` | the parties of both addresses, and the issuer where it sees all |
| `OrdersSet` | `issuer, id, at, orders` | the parties of the address, and the issuer where it sees all |
| `Shown` | `issuer, id, at, terms, orders` | everybody: a public NFT, where it is now |
| `Hidden` | `issuer, id` | everybody: it is public no more |
| `Accepted` | `account, issuer` | the account, and the issuer where it sees all |
| `StateSet` | `account, issuer, state` | the account |

- A mint is `Moved` from `{issuer, issuer, UNISSUED}`; a burn is `Moved` to
  nowhere (`to` with kind `UNISSUED`), so that a reader applies one operation for
  every change of place.
- `Moved` is the record of the transfer as well as its notice: the node stores a
  history event where it keeps history, and streams one that names its readers
  to those readers as it happens. Memo and data are nowhere else.
- A public NFT that moves is reported twice, to two reader sets: `Moved` to its
  parties with the memo, `Shown` or `Hidden` to everybody without it.

## 10. One rule for tokens and NFTs

#2411 asks for one shape of address, terms, orders, flags, acceptance and
settings for both services, one piece of code for who may take from an address,
and a token transfer that is not touched.

- **One shape.** The service's interface uses the SDK's token types (`Address`,
  `Kind`, `Tag`, `Terms`, `Orders`, `TransferFlags`, `Memo`). A new crate with no
  dependency on the chain, `packages/user/Nft/core`, holds the NFT rule and
  depends on `tokens-core` for `Addr` and the constants, as the escrow's and the
  bridge's cores do. The NFT service calls the token service nowhere.
- **One piece of code.** The token rule's two decisions are private functions
  that also read amounts, totals and the token's record, so they cannot be called
  for an NFT as they are. Three small pure functions carry the part that is the
  same, and would be lifted out of `tokens-core`'s `leave`, `arrive_at` and
  `check_addr` without a change of behaviour or of the bytes of a transfer:

  ```rust
  /// Whether an address is one an action may name.
  pub const fn well_formed(a: &Addr) -> bool;
  /// Whether `sender` is a party of `from` whose terms let it take.
  pub const fn withdraws(sender: Account, from: &Addr, terms: u8) -> bool;
  /// What a deposit by somebody else does at an own address whose arrival
  /// bits are `arrival`: lands, waits or is refused.
  pub const fn arrival(arrival: u8, wait: bool) -> Arrival;
  ```

  That move is in the token service's code and is its owner's to make. Until it
  is made the NFT core holds the same three expressions in one file.
- **Held to the token rule by a test.** Whatever is shared, the NFT core's tests
  run each case of sections 4 and 5 through the token service's real rule as
  well (its in-memory ledger, a token of one indivisible unit) and compare the
  outcomes. The differences of section 4 are listed in that test by name, and
  any other difference fails it.

## 11. Composing

- **A listing.** The seller places the NFT at `{seller, market, kind, tag}` with
  both parties able to take it. It stays the seller's to take back, which is
  unlisting. The market's `buy` takes it as beneficiary, in the transaction that
  pays the seller.
- **A sale to a buyer who signs.** The market sends the NFT to the buyer; the
  buyer's plugin has put `accept` and the claim in the same transaction.
- **Giving back.** Section 6.
- **A reserved name** is an NFT whose issuer is the name market's service and
  whose id is the key of the market's record of that name. Making an account
  from it is giving it back: the holder places it at `{holder, market}` and
  calls the market's action, which claims it, burns it and makes the account.

## 12. Who can do what, and who pays

Every action is paid for by the account that sends it. Nothing in this service
is paid for by an account that did not act.

| | Can | Cannot | Pays |
|---|---|---|---|
| Owner (`{a, a}`) | send, offer, place it for another under its own trusteeship, group it, show or hide it, give it back | burn it, hold an NFT of an issuer it has not accepted | its own transfers; its one acceptance row for each issuer |
| Receiver of an offer | claim, send back, leave it | be made its owner without acting | only its claim |
| Trustee for another | take it where the terms say so, show or hide it | change the terms it was placed on | its transfers |
| Beneficiary | take it where the terms say so | place it under a trustee other than itself | its transfers |
| Issuer | mint, burn what it may take, take and freeze unless given up, read every holder where it registered so | read a private NFT's place otherwise, mint under another issuer's id | the NFT's row (39 bytes, at the mint) and its own record |

### Before, after, and a hostile app

| A hostile app | Today | After |
|---|---|---|
| sends an NFT to a person | it lands; the person owns it at once, with whatever it carries | it waits under the sender; the person's state is untouched and the sender paid |
| sends thousands | thousands of rows under the person's name, each a row they must burn | nothing under the person's name; one `setState(issuer, 2)` ends that issuer, and each issuer is an account with a service that somebody paid for |
| mints under the id another issuer uses | ids are one sequence, so a chosen id can be taken first | not possible: an id is under its issuer |
| asks who owns an NFT | answered | answered only to a party, to an issuer that sees all, or where the trustee made it public |
| names a person as the trustee of an NFT | not expressible | refused: only the trustee places an NFT under itself |
| takes back what it sold | the owner alone moves an NFT | the issuer may, unless it gave that up; the setting is shown when the issuer is accepted |
| burns a person's NFT | only the owner burns | only the issuer, and only what it may take |

## 13. What is built first, and what follows

**First** (this change): the three tables, the rule, acceptance, the issuer's
record and settings, minting, burning, freezing, the public bit, the events, the
query service with its two lists, the client plugin with live queries, the page
(Nifty) and the terminal view, the SDK and C++ mirrors with their schema tests,
and the services that follow.

**Then**, each on its own:

1. Issuer overrides (`proxies`, `may_proxy`: the issuer's service asked about a
   transfer, an acceptance or a read), which replace today's `nftMoved` call.
   Nothing implements `nftMoved` and nothing sets its mask, so it goes now.
2. Proof: the `PROVE` flag and the standing orders, as merkle events.
3. Cancelling an issuer's whole set.
4. The market: listing and buying, a second service over this one and the token
   service, shown in the same page.

Until 1 and 2 are built, a `may_proxy` other than 0 and the `PROVE` flag are
refused, in words that say so.

### Services that use the NFT service today

Found by a search of the tree at `1a5a44bcba`. Nothing under
`packages/deprecated` is built, and none of it is carried over.

| Service | Uses | After |
|---|---|---|
| DiffAdjust | mints the admin NFT of a rate limiter, sends it to its creator, reads its owner | **follows**: registers as an issuer that sees all; the limiter's key stays a 32-bit id, now its own; declares the dependency it lacks today |
| VirtualServer | turns automatic taking off, takes DiffAdjust's NFTs | **follows**: accepts DiffAdjust as an issuer and lets its NFTs land; the first call goes |
| Credentials | turns automatic taking off, twice | **removed**: the calls go |
| Invite (service) | turns automatic taking off | **removed**: the call and both package dependencies go |
| Supervisor | a package dependency, and `nft` as the stock app of its tests | dependency kept; **tests follow** |
| StagedTx, MultiAuth, UnionVote, AuthSig, AuthDelegate, Producers | `mint` from a plain account as "any action whose effect shows who sent it" | **tests follow**: `accept(issuer)` is such an action; the one test that swaps two NFTs needs an issuer |
| The SDK's and the C++ library's twin tests | the names and wire bytes of `nft`'s actions | **follow** with the mirrors |
| clpsi, the roles demo, the broker's list of allowed sites, the schema-docs line pins, the client-state audit lists | `mint`, the old queries, the client plugin's `accept` and `offer` | **follow** |
| NameMarket, TokenStream, TokenSwap, Fractals, the old Tokens, FaucetTok, BtcBridge, EthBridge, FractalGen (all deprecated) | | not carried over |

Also removed: the old `plugin/` crate (nothing imports it), the tables of
credits, pending offers, burned ids, holders and notify masks.

## 14. For the owner

1. **Terms on the NFT's row**: the two withdraw bits kept, the rest dropped.
2. **No stranger places an NFT under a trustee**, so no offers are stored.
3. **Who may read**, and **one public bit** that the trustee sets and that
   clears under a new trustee.
4. **A refusal** also covers being named the beneficiary of an NFT one could
   take.
5. **The claim in the receiver's own transaction**: `accept` and the claim are
   added by the plugin where the receiver signs.
6. **A plain account does not mint.** It is in #2411's direction and it changes
   the stock action of six services' tests. Recommended: keep it, and let those
   tests send `accept`.
7. **The market is a second service**, not part of this one.
8. **The standard schema's fields** for one NFT, as #2411 lists them.

## 15. Checks

- The core's tests on an in-memory model, with the comparison against the token
  rule of section 10.
- `cargo psibase test` for each action, with the wrong sender refused.
- For each query, a replay: its answer, the actions that change it, the events
  applied by a function that reads nothing else, compared with a fresh answer.
- The service's memory, constants and stack, and its largest action.
- The client-state audit's row, the plugin's and the terminal view's tests, the
  page's tests on recorded bytes, and a live walk both ways.
